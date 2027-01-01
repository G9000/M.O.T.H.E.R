use super::*;
use crate::garden::vault::StoreKey;
use rand::{Rng, SeedableRng, rngs::StdRng};
use redb::{Database, ReadableDatabase, TableDefinition};
use std::sync::OnceLock;

const ROWS: TableDefinition<u64, &[u8]> = TableDefinition::new("rows");
const ROW_COUNT: u64 = 24;
const MARKER: &[u8] = b"synthetic private sentence";

fn key() -> &'static StoreKey {
    static KEY: OnceLock<StoreKey> = OnceLock::new();
    KEY.get_or_init(|| StoreKey::create("synthetic passphrase").unwrap().0)
}

#[derive(Debug, Clone)]
enum Event {
    Write(u64, Vec<u8>),
    Length(u64),
    Sync,
}
/// Storage that remembers every change, so a power cut can be replayed at any point.
#[derive(Debug, Default)]
struct DiskState {
    bytes: Vec<u8>,
    log: Vec<Event>,
}
#[derive(Debug, Clone, Default)]
struct Disk(Arc<Mutex<DiskState>>);
fn apply(bytes: &mut Vec<u8>, offset: u64, data: &[u8]) {
    let start = usize::try_from(offset).unwrap();
    if bytes.len() < start + data.len() {
        bytes.resize(start + data.len(), 0);
    }
    bytes[start..start + data.len()].copy_from_slice(data);
}
impl Disk {
    fn holding(bytes: Vec<u8>) -> Self {
        Self(Arc::new(Mutex::new(DiskState {
            bytes,
            log: Vec::new(),
        })))
    }
    fn events(&self) -> usize {
        guard(&self.0).log.len()
    }
    /// What survives when power fails after `cut` events: everything synced, and an arbitrary,
    /// possibly torn part of the rest.
    fn after_power_cut(&self, start: &[u8], cut: usize, random: &mut StdRng) -> Vec<u8> {
        let state = guard(&self.0);
        let log = &state.log[..cut];
        let synced = log
            .iter()
            .rposition(|event| matches!(event, Event::Sync))
            .map_or(0, |at| at + 1);
        let mut bytes = start.to_vec();
        for (index, event) in log.iter().enumerate() {
            let certain = index < synced;
            match event {
                Event::Sync => {}
                Event::Length(length) if certain || random.random_bool(0.7) => {
                    bytes.resize(usize::try_from(*length).unwrap(), 0);
                }
                Event::Length(_) => {}
                Event::Write(offset, data) if certain => apply(&mut bytes, *offset, data),
                Event::Write(offset, data) => match random.random_range(0..4) {
                    0 => {}
                    1 => apply(&mut bytes, *offset, data),
                    2 => {
                        let kept = random.random_range(0..data.len());
                        apply(&mut bytes, *offset, &data[..kept]);
                    }
                    _ => {
                        for (sector, part) in data.chunks(512).enumerate() {
                            if random.random_bool(0.5) {
                                apply(&mut bytes, offset + sector as u64 * 512, part);
                            }
                        }
                    }
                },
            }
        }
        bytes
    }
}
impl StorageBackend for Disk {
    fn len(&self) -> io::Result<u64> {
        Ok(guard(&self.0).bytes.len() as u64)
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        let state = guard(&self.0);
        let start = usize::try_from(offset).unwrap();
        let bytes = state
            .bytes
            .get(start..start + out.len())
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        out.copy_from_slice(bytes);
        Ok(())
    }
    fn set_len(&self, length: u64) -> io::Result<()> {
        let mut state = guard(&self.0);
        state.bytes.resize(usize::try_from(length).unwrap(), 0);
        state.log.push(Event::Length(length));
        Ok(())
    }
    fn sync_data(&self) -> io::Result<()> {
        guard(&self.0).log.push(Event::Sync);
        Ok(())
    }
    fn write(&self, offset: u64, data: &[u8]) -> io::Result<()> {
        let mut state = guard(&self.0);
        apply(&mut state.bytes, offset, data);
        state.log.push(Event::Write(offset, data.to_vec()));
        Ok(())
    }
    fn try_lock_range(
        &self,
        _: Bound<u64>,
        _: Bound<u64>,
    ) -> std::result::Result<bool, BackendError> {
        Ok(true)
    }
    fn try_lock_shared_range(
        &self,
        _: Bound<u64>,
        _: Bound<u64>,
    ) -> std::result::Result<bool, BackendError> {
        Ok(true)
    }
    fn unlock_range(&self, _: Bound<u64>, _: Bound<u64>) -> std::result::Result<(), BackendError> {
        Ok(())
    }
}

fn open(disk: &Disk, sealed: bool) -> std::result::Result<Database, redb::DatabaseError> {
    let builder = Database::builder();
    if !sealed {
        return builder.create_with_backend(disk.clone());
    }
    let backend = SealedBackend::new(disk.clone(), key()).unwrap();
    let recovery = backend.recovery();
    let db = builder.create_with_backend(backend)?;
    recovery.finish();
    Ok(db)
}
fn fresh(sealed: bool) -> Disk {
    Disk::holding(vec![
        0;
        if sealed {
            usize::try_from(ENVELOPE_BYTES).unwrap()
        } else {
            0
        }
    ])
}
/// Rewrite every row with one version number; sizes vary so pages are split, freed and reused.
fn commit(db: &Database, version: u64) {
    let tx = db.begin_write().unwrap();
    {
        let mut table = tx.open_table(ROWS).unwrap();
        for row in 0..ROW_COUNT {
            let size = usize::try_from((row * 977 + version * 1301) % 9000).unwrap();
            let mut value = version.to_le_bytes().to_vec();
            value.extend(MARKER);
            value.resize(value.len() + size, version as u8);
            table.insert(row, value.as_slice()).unwrap();
        }
    }
    tx.commit().unwrap();
}
/// Return the one version held by every row, or zero before the first commit.
fn version(db: &Database) -> u64 {
    let tx = db.begin_read().unwrap();
    let Ok(table) = tx.open_table(ROWS) else {
        return 0;
    };
    let versions: Vec<_> = (0..ROW_COUNT)
        .map(|row| {
            let value = table.get(row).unwrap().unwrap();
            let (version, rest) = value.value().split_first_chunk::<8>().unwrap();
            assert!(rest.starts_with(MARKER));
            u64::from_le_bytes(*version)
        })
        .collect();
    assert!(versions.iter().all(|v| *v == versions[0]), "{versions:?}");
    versions[0]
}

fn survive_power_cuts(sealed: bool, seed: u64) {
    let disk = fresh(sealed);
    drop(open(&disk, sealed).unwrap());
    let start = guard(&disk.0).bytes.clone();
    let disk = Disk::holding(start.clone());
    let mut finished = Vec::new();
    for session in 0..3 {
        let mut db = open(&disk, sealed).unwrap();
        for round in 0..5 {
            commit(&db, session * 5 + round + 1);
            finished.push(disk.events());
        }
        // Compaction moves pages and shortens the file without changing any row.
        db.compact().unwrap();
    }
    let mut random = StdRng::seed_from_u64(seed);
    for _ in 0..cuts() {
        let cut = random.random_range(0..=disk.events());
        let committed = finished.iter().filter(|at| **at <= cut).count() as u64;
        let image = disk.after_power_cut(&start, cut, &mut random);
        let damaged = Disk::holding(image.clone());
        let found = version(&open(&damaged, sealed).unwrap());
        assert!(
            (committed..=committed + 1).contains(&found),
            "cut {cut}: {committed} commits finished but version {found} was found"
        );
        // Power can fail again during the recovery itself.
        let second = random.random_range(0..=damaged.events());
        let image = damaged.after_power_cut(&image, second, &mut random);
        let db = open(&Disk::holding(image), sealed).unwrap();
        let again = version(&db);
        assert!((committed..=committed + 1).contains(&again));
        commit(&db, 99);
        assert_eq!(version(&db), 99);
    }
}
fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |text| text.parse().unwrap())
}
fn cuts() -> u64 {
    setting("MOTHER_POWER_CUTS", 120)
}
fn seed() -> u64 {
    setting("MOTHER_POWER_SEED", 1)
}
#[test]
fn committed_data_survives_power_cuts_with_torn_writes() {
    survive_power_cuts(true, seed());
}
/// The same faults against plain redb, showing the simulated disk is no harsher than it allows.
#[test]
fn simulated_power_cuts_stay_within_what_redb_tolerates() {
    survive_power_cuts(false, seed());
}
/// redb clears its recovery flag before its rollback is complete. A second cut at that moment
/// makes the next open examine the torn commit again.
#[test]
fn a_cut_during_every_step_of_a_rollback_is_recoverable() {
    let disk = fresh(true);
    let db = open(&disk, true).unwrap();
    commit(&db, 1);
    let start = guard(&disk.0).bytes.clone();
    guard(&disk.0).log.clear();
    commit(&db, 2);
    // Keep only the header of the second commit, as if its pages never reached the disk.
    let mut torn = start.clone();
    for event in &guard(&disk.0).log {
        if let Event::Write(offset, data) = event {
            if *offset < DATA_AT {
                apply(&mut torn, *offset, data);
            } else {
                apply(&mut torn, *offset, &vec![0xa5; data.len()]);
            }
        }
    }
    let damaged = Disk::holding(torn.clone());
    assert_eq!(version(&open(&damaged, true).unwrap()), 1);
    let mut image = torn;
    for event in &guard(&damaged.0).log {
        match event {
            Event::Write(offset, data) => apply(&mut image, *offset, data),
            Event::Length(length) => image.resize(usize::try_from(*length).unwrap(), 0),
            Event::Sync => {}
        }
        let again = open(&Disk::holding(image.clone()), true).unwrap();
        assert_eq!(version(&again), 1);
    }
}

#[test]
fn nothing_readable_reaches_the_disk() {
    let disk = fresh(true);
    let db = open(&disk, true).unwrap();
    commit(&db, 1);
    drop(db);
    let state = guard(&disk.0);
    let contains = |bytes: &[u8], text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
    for event in &state.log {
        if let Event::Write(_, bytes) = event {
            assert!(!contains(bytes, MARKER));
            assert!(!contains(bytes, b"redb\x1a"));
            assert!(!contains(bytes, b"rows"));
        }
    }
}

#[test]
fn altered_moved_or_foreign_pages_are_refused() {
    let disk = fresh(true);
    drop(open(&disk, true).unwrap());
    let backend = SealedBackend::new(disk.clone(), key()).unwrap();
    backend.write(BLOCK as u64, &[1; 2 * BLOCK]).unwrap();
    let mut page = [0; BLOCK];
    let data = usize::try_from(DATA_AT).unwrap();
    let original = guard(&disk.0).bytes.clone();

    guard(&disk.0).bytes[data + 100] ^= 1;
    assert!(backend.read(BLOCK as u64, &mut page).is_err());

    guard(&disk.0).bytes.clone_from(&original);
    guard(&disk.0)
        .bytes
        .copy_within(data + SEALED..data + 2 * SEALED, data);
    assert!(backend.read(BLOCK as u64, &mut page).is_err());

    guard(&disk.0).bytes.clone_from(&original);
    backend.read(BLOCK as u64, &mut page).unwrap();
    assert_eq!(page, [1; BLOCK]);
    let other = SealedBackend::new(disk.clone(), &key().for_new_file().unwrap()).unwrap();
    assert!(other.read(0, &mut page).is_err());
}

#[test]
fn a_cleanly_closed_file_never_hides_a_damaged_page() {
    let disk = fresh(true);
    let db = open(&disk, true).unwrap();
    commit(&db, 1);
    drop(db);
    let backend = SealedBackend::new(disk.clone(), key()).unwrap();
    backend.len().unwrap();
    assert!(!backend.recovery.0.load(Ordering::Acquire));
    let length = guard(&disk.0).bytes.len();
    let data = usize::try_from(DATA_AT).unwrap();
    for at in (data..length).step_by(SEALED) {
        // Damage only pages in use; unused pages are still all zeros.
        if guard(&disk.0).bytes[at..at + SEALED]
            .iter()
            .any(|b| *b != 0)
        {
            guard(&disk.0).bytes[at + 50] ^= 1;
        }
    }
    let failed = open(&disk, true).map_or(true, |db| {
        let tx = db.begin_read().unwrap();
        tx.open_table(ROWS).is_err()
    });
    assert!(failed);
}

#[test]
fn arbitrary_ranges_match_plain_storage() {
    let disk = fresh(true);
    let backend = SealedBackend::new(disk, key()).unwrap();
    assert_eq!(backend.len().unwrap(), 0);
    let length = 6 * BLOCK;
    backend.set_len(length as u64).unwrap();
    assert_eq!(backend.len().unwrap(), length as u64);
    let mut plain = vec![0; length];
    let mut random = StdRng::seed_from_u64(7);
    for round in 0..300 {
        let start = random.random_range(0..length);
        let end = random.random_range(start..=length);
        if random.random_bool(0.5) {
            let data: Vec<u8> = (start..end).map(|_| random.random()).collect();
            backend.write(start as u64, &data).unwrap();
            plain[start..end].copy_from_slice(&data);
        }
        if round % 7 == 0 {
            backend.sync_data().unwrap();
        }
        let mut read = vec![0; end - start];
        backend.read(start as u64, &mut read).unwrap();
        assert_eq!(read, plain[start..end], "{start}..{end}");
    }
    assert!(backend.read(length as u64, &mut [0]).is_err());
    assert!(backend.set_len(BLOCK as u64 + 1).is_err());
}
