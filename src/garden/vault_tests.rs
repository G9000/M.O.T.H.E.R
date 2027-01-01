use super::*;
use crate::garden::store::GardenStore;

const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
const GENERATION: &str = "22222222-2222-4222-8222-222222222222";
const WORDS: &str = "synthetic garden words";

fn temporary() -> tempfile::TempDir {
    tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap()
}
fn envelope(path: &Path) -> Envelope {
    let file = FileBackend::new(File::open(path).unwrap()).unwrap();
    Envelope::read(&file).unwrap().unwrap()
}
fn code(outcome: Result<StoreKey>) -> GardenErrorCode {
    outcome.unwrap_err().code
}

#[test]
fn the_passphrase_and_the_recovery_code_each_unlock_the_same_key() {
    let (key, recovery) = StoreKey::create("caf\u{e9} by the harbour").unwrap();
    let envelope = Envelope::parse(&key.envelope_json().unwrap()).unwrap();
    // Another keyboard can type the same accent as two characters.
    for secret in [
        "cafe\u{301} by the harbour".to_owned(),
        recovery.to_string(),
        recovery.to_uppercase().replace('-', " "),
    ] {
        assert_eq!(envelope.unlock(&secret).unwrap().master, key.master);
    }
    assert_eq!(
        code(envelope.unlock("cafe by the harbour")),
        GardenErrorCode::Unauthorized
    );
    assert_eq!(
        code(StoreKey::create("too short").map(|(key, _)| key)),
        GardenErrorCode::InvalidInput
    );
    let text = String::from_utf8(key.envelope_json().unwrap()).unwrap();
    assert!(!text.contains(&hex(key.master.as_slice())) && !text.contains("harbour"));
}

#[test]
fn an_altered_envelope_cannot_weaken_or_exhaust_key_derivation() {
    let (key, _) = StoreKey::create(WORDS).unwrap();
    let mut weaker = key.envelope.clone();
    weaker.slots[0].iterations = 1;
    weaker.slots.truncate(1);
    assert_eq!(code(weaker.unlock(WORDS)), GardenErrorCode::Unauthorized);
    let mut costly = key.envelope.clone();
    costly.slots[0].memory_kib = u32::MAX;
    assert_eq!(
        code(costly.unlock(WORDS)),
        GardenErrorCode::StoreUnavailable
    );
}

#[test]
fn encrypting_a_copy_keeps_the_store_and_leaves_the_source_alone() {
    let dir = temporary();
    let (plain, sealed) = (dir.path().join("plain.redb"), dir.path().join("new.redb"));
    let store = GardenStore::initialize(&plain, WORKSPACE, GENERATION).unwrap();
    store.v1_initialize("Synthetic persona sentence").unwrap();
    let expected = store.migration_fingerprint().unwrap();
    let (key, _) = StoreKey::create(WORDS).unwrap();
    assert_eq!(
        encrypt_copy(&plain, &sealed, &key).unwrap_err().code,
        GardenErrorCode::Conflict,
        "a busy source must be refused"
    );
    assert!(!sealed.exists());
    drop(store);
    let before = fs::read(&plain).unwrap();
    encrypt_copy(&plain, &sealed, &key).unwrap();
    assert_eq!(fs::read(&plain).unwrap(), before);
    assert!(encrypt_copy(&plain, &sealed, &key).is_err());
    assert!(encrypt_copy(&sealed, &dir.path().join("twice.redb"), &key).is_err());

    let store = GardenStore::open_active(&sealed).unwrap();
    assert_eq!(store.migration_fingerprint().unwrap(), expected);
    drop(store);
    let bytes = fs::read(&sealed).unwrap();
    let text = b"Synthetic persona sentence";
    let contains = |bytes: &[u8]| bytes.windows(text.len()).any(|window| window == text);
    assert!(contains(&before) && !contains(&bytes));
}

#[test]
fn changing_the_passphrase_retires_the_old_one_and_survives_interruption() {
    let dir = temporary();
    let path = dir.path().join("garden.redb");
    let (key, recovery) = StoreKey::create(WORDS).unwrap();
    let store = GardenStore::initialize_encrypted(&path, WORKSPACE, GENERATION, &key).unwrap();
    assert!(change_passphrase(&path, "another set of words", false).is_err());
    drop(store);

    assert!(change_passphrase(&path, "short", false).is_err());
    assert!(
        change_passphrase(&path, "another set of words", false)
            .unwrap()
            .is_none()
    );
    let current = envelope(&path);
    assert!(current.unlock("another set of words").is_ok());
    assert!(current.unlock(&recovery).is_ok());
    assert_eq!(code(current.unlock(WORDS)), GardenErrorCode::Unauthorized);

    let replaced = change_passphrase(&path, "a third set of words", true)
        .unwrap()
        .unwrap();
    let current = envelope(&path);
    assert!(current.unlock(&replaced).is_ok());
    assert!(current.unlock(&recovery).is_err());

    for torn in 0..2 {
        let mut bytes = fs::read(&path).unwrap();
        bytes[torn * COPY + 100..(torn + 1) * COPY].fill(0);
        let damaged = dir.path().join(format!("torn-{torn}.redb"));
        fs::write(&damaged, bytes).unwrap();
        assert!(envelope(&damaged).unlock("a third set of words").is_ok());
        GardenStore::open_active(&damaged).unwrap();
    }
}

#[test]
fn a_plain_database_holding_the_marker_is_still_plain() {
    let dir = temporary();
    let path = dir.path().join("plain");
    let mut bytes = vec![0; 2 * COPY];
    bytes[..4].copy_from_slice(REDB_MAGIC);
    bytes[COPY..COPY + MAGIC.len()].copy_from_slice(MAGIC);
    fs::write(&path, bytes).unwrap();
    let file = FileBackend::new(File::open(&path).unwrap()).unwrap();
    assert!(Envelope::read(&file).unwrap().is_none());
}

#[test]
fn passphrase_files_drop_only_the_final_line_break() {
    let dir = temporary();
    let path = dir.path().join("secret");
    let write = |text: &str| {
        let _ = fs::remove_file(&path);
        let mut file = crate::config::create_private_file(&path).unwrap();
        io::Write::write_all(&mut file, text.as_bytes()).unwrap();
    };
    write(" spaced words \r\n");
    assert_eq!(read_secret(&path).unwrap().as_str(), " spaced words ");
    write("\n");
    assert!(read_secret(&path).is_err());
    write(&"x".repeat(5000));
    assert!(read_secret(&path).is_err());
    assert!(read_secret(&dir.path().join("missing")).is_err());
}
