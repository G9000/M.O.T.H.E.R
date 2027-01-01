//! Owner keys for an encrypted Garden: the passphrase envelope, unlocking and sealed files.
//! See `docs/garden-encryption.md` for the format and its limits.
use super::{
    contracts::{GardenError, GardenErrorCode},
    sealed::{BLOCK, SealedBackend},
    store::{
        Result,
        backup::{safe_path, sync_dir},
        failure, storage_error,
    },
};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use hmac::{Hmac, Mac};
use rand::{TryRngCore, rngs::OsRng};
use redb::{StorageBackend, backends::FileBackend};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    ops::Bound,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

/// Names a file holding the current passphrase or recovery code.
pub const PASSPHRASE_FILE: &str = "MOTHER_PASSPHRASE_FILE";
/// Names a file holding the replacement passphrase while it is being changed.
pub const NEW_PASSPHRASE_FILE: &str = "MOTHER_NEW_PASSPHRASE_FILE";

const MIN_PASSPHRASE_CHARS: usize = 12;
const MAGIC: &[u8; 16] = b"MOTHER-SEALED-1\n";
const REDB_MAGIC: &[u8] = b"redb";
const COPY: usize = 4096;
/// Two envelope copies precede the sealed pages, so replacing one cannot lose the key.
pub(super) const ENVELOPE_BYTES: u64 = 2 * COPY as u64;
const NONCE: usize = 24;
const TAG: usize = 16;
/// Bytes that sealing adds to a payload.
pub(crate) const OVERHEAD: usize = NONCE + TAG;
const MAX_SECRET: u64 = 4096;
const PROMPT_ATTEMPTS: usize = 3;
const PASSPHRASE: &str = "passphrase";
const RECOVERY: &str = "recovery";
// RFC 9106's recommendation for memory-constrained hosts.
const MEMORY_KIB: u32 = 64 * 1024;
const ITERATIONS: u32 = 3;
const LANES: u32 = 4;

type Secret = Zeroizing<[u8; 32]>;
type Prompt = fn(&str) -> io::Result<Zeroizing<String>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Slot {
    name: String,
    memory_kib: u32,
    iterations: u32,
    lanes: u32,
    salt: String,
    wrapped: String,
}
/// Public key-derivation data stored beside the ciphertext. It contains no usable key.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Envelope {
    format: u32,
    revision: u64,
    key_id: String,
    file_id: String,
    slots: Vec<Slot>,
}
/// An unlocked key together with the envelope that can unlock it again.
#[derive(Clone)]
pub struct StoreKey {
    master: Secret,
    envelope: Envelope,
}
impl fmt::Debug for StoreKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreKey").finish_non_exhaustive()
    }
}
/// A cipher bound to one file; its key is never shared with another file.
pub(crate) struct FileCipher(XChaCha20Poly1305);

fn bad(message: &str) -> GardenError {
    failure(GardenErrorCode::InvalidInput, message)
}
fn damaged() -> GardenError {
    failure(
        GardenErrorCode::StoreUnavailable,
        "The Garden's encryption header is damaged. Restore from a backup.",
    )
}
fn wrong_secret() -> GardenError {
    failure(
        GardenErrorCode::Unauthorized,
        "That passphrase or recovery code does not unlock this Garden.",
    )
}
fn locked() -> GardenError {
    failure(
        GardenErrorCode::StoreUnavailable,
        "This Garden is encrypted and locked. Start it from a terminal to enter the passphrase, or set MOTHER_PASSPHRASE_FILE.",
    )
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    OsRng.try_fill_bytes(&mut bytes).map_err(storage_error)?;
    Ok(bytes)
}
fn hex(bytes: &[u8]) -> String {
    use fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}
fn unhex(text: &str) -> Result<Vec<u8>> {
    let digit = |byte: &u8| {
        char::from(*byte)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return Err(damaged());
    }
    pairs
        .iter()
        .map(|[high, low]| Some(digit(high)? << 4 | digit(low)?))
        .collect::<Option<_>>()
        .ok_or_else(damaged)
}

impl FileCipher {
    fn new(key: &Secret) -> Self {
        Self(XChaCha20Poly1305::new((&**key).into()))
    }
    /// Encrypt with a fresh operating-system nonce. A virtual machine resumed twice from one
    /// snapshot could repeat a nonce drawn from process memory, so none is buffered here.
    pub(crate) fn seal(&self, label: &[u8], plain: &[u8]) -> io::Result<Vec<u8>> {
        let mut nonce = [0; NONCE];
        OsRng.try_fill_bytes(&mut nonce).map_err(io::Error::other)?;
        let payload = Payload {
            msg: plain,
            aad: label,
        };
        let sealed = self
            .0
            .encrypt(XNonce::from_slice(&nonce), payload)
            .map_err(|_| io::Error::other("Encryption failed"))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }
    /// Return the payload only when this cipher sealed it under the same label.
    pub(crate) fn unseal(&self, label: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, sealed) = sealed.split_at_checked(NONCE)?;
        let payload = Payload {
            msg: sealed,
            aad: label,
        };
        self.0.decrypt(XNonce::from_slice(nonce), payload).ok()
    }
}

impl Slot {
    fn label(&self, key_id: &str) -> Vec<u8> {
        format!(
            "mother slot 1|{key_id}|{}|{}|{}|{}|{}",
            self.name, self.memory_kib, self.iterations, self.lanes, self.salt
        )
        .into_bytes()
    }
    fn cipher(&self, secret: &[u8]) -> Result<FileCipher> {
        // The envelope is untrusted until a secret opens it, so bound the work it can request.
        if self.memory_kib > 1024 * 1024 || self.iterations > 16 || self.lanes > 16 {
            return Err(damaged());
        }
        let params = Params::new(self.memory_kib, self.iterations, self.lanes, Some(32))
            .map_err(|_| damaged())?;
        let mut key = Secret::default();
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(secret, &unhex(&self.salt)?, key.as_mut())
            .map_err(|_| damaged())?;
        Ok(FileCipher::new(&key))
    }
    fn create(name: &str, key_id: &str, secret: &[u8], master: &Secret) -> Result<Self> {
        let mut slot = Self {
            name: name.into(),
            memory_kib: MEMORY_KIB,
            iterations: ITERATIONS,
            lanes: LANES,
            salt: hex(&random::<16>()?),
            wrapped: String::new(),
        };
        let sealed = slot
            .cipher(secret)?
            .seal(&slot.label(key_id), master.as_slice())
            .map_err(storage_error)?;
        slot.wrapped = hex(&sealed);
        Ok(slot)
    }
    fn open(&self, key_id: &str, secret: &[u8]) -> Result<Option<Secret>> {
        let sealed = unhex(&self.wrapped)?;
        Ok(self
            .cipher(secret)?
            .unseal(&self.label(key_id), &sealed)
            .map(Zeroizing::new)
            .and_then(|plain| <[u8; 32]>::try_from(plain.as_slice()).ok())
            .map(Zeroizing::new))
    }
}

/// Spell a passphrase the same way on every keyboard and platform.
fn passphrase_bytes(text: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(text.nfkc().collect::<String>().into_bytes())
}
/// Recognize a recovery code regardless of its grouping and letter case.
fn recovery_bytes(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    let digits: Zeroizing<Vec<u8>> = Zeroizing::new(
        text.bytes()
            .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
            .map(|b| b.to_ascii_lowercase())
            .collect(),
    );
    (digits.len() == 64 && digits.iter().all(u8::is_ascii_hexdigit)).then_some(digits)
}
fn recovery_slot(key_id: &str, master: &Secret) -> Result<(Slot, Zeroizing<String>)> {
    let digits = Zeroizing::new(hex(Zeroizing::new(random::<32>()?).as_slice()));
    let slot = Slot::create(RECOVERY, key_id, digits.as_bytes(), master)?;
    let mut code = Zeroizing::new(String::with_capacity(72));
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 8 == 0 {
            code.push('-');
        }
        code.push(digit);
    }
    Ok((slot, code))
}
fn passphrase_slot(key_id: &str, passphrase: &str, master: &Secret) -> Result<Slot> {
    if passphrase.chars().count() < MIN_PASSPHRASE_CHARS {
        return Err(bad("Choose a passphrase of at least 12 characters."));
    }
    Slot::create(PASSPHRASE, key_id, &passphrase_bytes(passphrase), master)
}

impl Envelope {
    fn new(key_id: String, slots: Vec<Slot>) -> Result<Self> {
        Ok(Self {
            format: 1,
            revision: 1,
            key_id,
            file_id: hex(&random::<16>()?),
            slots,
        })
    }
    /// Parse the public header stored with an encrypted backup.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        let envelope: Self = serde_json::from_slice(bytes).map_err(|_| damaged())?;
        let id = |text: &str| text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
        if envelope.format != 1
            || !id(&envelope.key_id)
            || !id(&envelope.file_id)
            || envelope.slots.len() > 2
        {
            return Err(damaged());
        }
        Ok(envelope)
    }
    fn unlock(&self, secret: &str) -> Result<StoreKey> {
        for slot in &self.slots {
            let bytes = if slot.name == RECOVERY {
                recovery_bytes(secret)
            } else {
                Some(passphrase_bytes(secret))
            };
            if let Some(bytes) = bytes
                && let Some(master) = slot.open(&self.key_id, &bytes)?
            {
                return Ok(StoreKey {
                    master,
                    envelope: self.clone(),
                });
            }
        }
        Err(wrong_secret())
    }
    fn page(&self) -> Result<Vec<u8>> {
        let json = serde_json::to_vec(self).map_err(storage_error)?;
        let length = u32::try_from(json.len()).map_err(storage_error)?;
        let mut page = [MAGIC.as_slice(), &length.to_le_bytes(), &json].concat();
        page.extend(Sha256::digest(&page));
        if page.len() > COPY {
            return Err(damaged());
        }
        page.resize(COPY, 0);
        Ok(page)
    }
    fn from_page(page: &[u8]) -> Option<Self> {
        let (length, rest) = page.strip_prefix(MAGIC)?.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        let (json, rest) = rest.split_at_checked(length)?;
        let covered = page.get(..MAGIC.len() + 4 + length)?;
        if !rest.starts_with(&Sha256::digest(covered)) {
            return None;
        }
        Self::parse(json).ok()
    }
    /// Replace one copy at a time, so an interrupted change leaves a usable envelope.
    fn write(&self, file: &impl StorageBackend) -> Result<()> {
        let page = self.page()?;
        for copy in 0..2 {
            file.write(copy * COPY as u64, &page)
                .map_err(storage_error)?;
            file.sync_data().map_err(storage_error)?;
        }
        Ok(())
    }
    /// Return `None` for a file that is not encrypted or cannot be read at all.
    fn read(file: &impl StorageBackend) -> Result<Option<Self>> {
        let mut pages = Vec::new();
        for copy in 0..2 {
            let mut page = vec![0; COPY];
            if file.read(copy * COPY as u64, &mut page).is_ok() {
                pages.push(page);
            }
        }
        // A plain database can hold any bytes in its second page, including this magic.
        if pages
            .first()
            .is_none_or(|page| page.starts_with(REDB_MAGIC))
            || !pages.iter().any(|page| page.starts_with(MAGIC))
        {
            return Ok(None);
        }
        pages
            .iter()
            .filter_map(|page| Self::from_page(page))
            .max_by_key(|envelope| envelope.revision)
            .map(Some)
            .ok_or_else(damaged)
    }
}

impl StoreKey {
    /// Create a random key locked by a passphrase, and by a recovery code returned only here.
    /// # Errors
    /// Rejects short passphrases and unavailable system randomness.
    pub fn create(passphrase: &str) -> Result<(Self, Zeroizing<String>)> {
        let master = Zeroizing::new(random::<32>()?);
        let key_id = hex(&random::<16>()?);
        let passphrase = passphrase_slot(&key_id, passphrase, &master)?;
        let (recovery, code) = recovery_slot(&key_id, &master)?;
        let key = Self {
            master,
            envelope: Envelope::new(key_id, vec![passphrase, recovery])?,
        };
        remember(&key);
        Ok((key, code))
    }
    /// The same passphrase and recovery code, bound to another file.
    pub(crate) fn for_new_file(&self) -> Result<Self> {
        let mut key = self.clone();
        key.envelope.file_id = hex(&random::<16>()?);
        Ok(key)
    }
    /// Derive the cipher for one file and purpose.
    pub(crate) fn cipher(&self, purpose: &str) -> Result<FileCipher> {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(self.master.as_slice()).map_err(storage_error)?;
        mac.update(format!("mother {purpose} 1|{}", self.envelope.file_id).as_bytes());
        let key: Secret = Zeroizing::new(mac.finalize().into_bytes().into());
        Ok(FileCipher::new(&key))
    }
    /// Serialize the public header for an encrypted backup.
    pub(crate) fn envelope_json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec_pretty(&self.envelope).map_err(storage_error)
    }
    /// Write this key's envelope to an empty private file.
    pub(super) fn format(&self, file: File) -> Result<FileBackend> {
        let file = FileBackend::new(file).map_err(storage_error)?;
        self.envelope.write(&file)?;
        Ok(file)
    }
}

static UNLOCKED: Mutex<BTreeMap<String, Secret>> = Mutex::new(BTreeMap::new());
static PROMPT: OnceLock<Prompt> = OnceLock::new();

fn remember(key: &StoreKey) {
    UNLOCKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key.envelope.key_id.clone(), key.master.clone());
}
/// Let an interactive owner command ask for the passphrase when a Garden is locked.
pub fn prompt_with(prompt: Prompt) {
    let _ = PROMPT.set(prompt);
}
/// Read a secret from the private file named by an environment variable, if it is set.
/// # Errors
/// Rejects unreadable, oversized, non-UTF-8 or empty files, and files others can read on Unix.
pub fn secret_file(variable: &str) -> Result<Option<Zeroizing<String>>> {
    let Some(path) = std::env::var_os(variable).map(PathBuf::from) else {
        return Ok(None);
    };
    read_secret(&path).map(Some)
}
fn read_secret(path: &Path) -> Result<Zeroizing<String>> {
    let unreadable = || bad("The passphrase file must be a readable UTF-8 file under 4 KiB.");
    let file = File::open(path).map_err(|_| unreadable())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.metadata().map_err(storage_error)?.mode() & 0o077 != 0 {
            return Err(bad(
                "Other accounts can access the passphrase file. Set its mode to 0600.",
            ));
        }
    }
    let mut text = Zeroizing::new(String::new());
    let size = file
        .take(MAX_SECRET + 1)
        .read_to_string(&mut text)
        .map_err(|_| unreadable())?;
    let secret = text.trim_end_matches(['\r', '\n']);
    if size as u64 > MAX_SECRET || secret.is_empty() {
        return Err(unreadable());
    }
    Ok(Zeroizing::new(secret.to_owned()))
}
/// Unlock with a key this process already used, the passphrase file or the owner's prompt.
pub(crate) fn resolve(envelope: &Envelope) -> Result<StoreKey> {
    let known = UNLOCKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&envelope.key_id)
        .cloned();
    if let Some(master) = known {
        return Ok(StoreKey {
            master,
            envelope: envelope.clone(),
        });
    }
    let key = if let Some(secret) = secret_file(PASSPHRASE_FILE)? {
        envelope.unlock(&secret)?
    } else {
        ask(envelope, *PROMPT.get().ok_or_else(locked)?)?
    };
    remember(&key);
    Ok(key)
}
fn ask(envelope: &Envelope, prompt: Prompt) -> Result<StoreKey> {
    let mut attempt = 1;
    loop {
        let secret = prompt("Garden passphrase or recovery code: ").map_err(|_| locked())?;
        match envelope.unlock(&secret) {
            Err(error)
                if error.code == GardenErrorCode::Unauthorized && attempt < PROMPT_ATTEMPTS =>
            {
                attempt += 1;
            }
            outcome => return outcome,
        }
    }
}
/// Return the key for an encrypted file, or `None` when the file is not encrypted.
pub(super) fn key_for(file: &impl StorageBackend) -> Result<Option<StoreKey>> {
    Envelope::read(file)?
        .map(|envelope| resolve(&envelope))
        .transpose()
}

fn open_exclusive(path: &Path) -> Result<FileBackend> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(storage_error)?;
    let file = FileBackend::new(file).map_err(storage_error)?;
    if !file
        .try_lock_range(Bound::Unbounded, Bound::Unbounded)
        .map_err(storage_error)?
    {
        return Err(failure(
            GardenErrorCode::Conflict,
            "Another process is using this Garden. Stop its owner first.",
        ));
    }
    Ok(file)
}
/// Replace the passphrase, and optionally the recovery code, without rewriting the pages.
/// # Errors
/// Rejects plain or busy databases, short passphrases and a secret that does not unlock.
pub fn change_passphrase(
    path: &Path,
    passphrase: &str,
    replace_recovery: bool,
) -> Result<Option<Zeroizing<String>>> {
    let file = open_exclusive(path)?;
    let key = key_for(&file)?.ok_or_else(|| bad("This Garden is not encrypted."))?;
    let mut envelope = key.envelope;
    let mut slots = vec![passphrase_slot(&envelope.key_id, passphrase, &key.master)?];
    let code = if replace_recovery {
        let (slot, code) = recovery_slot(&envelope.key_id, &key.master)?;
        slots.push(slot);
        Some(code)
    } else {
        slots.extend(
            envelope
                .slots
                .drain(..)
                .filter(|slot| slot.name == RECOVERY),
        );
        None
    };
    envelope.slots = slots;
    envelope.revision += 1;
    envelope.write(&file)?;
    file.close().map_err(storage_error)?;
    Ok(code)
}
/// Copy a plain database into a new encrypted file and compare every byte read back.
/// The store, its generation and its grants are unchanged, and the source is only read.
/// # Errors
/// Rejects busy or encrypted sources and existing destinations. A failed copy is removed.
pub fn encrypt_copy(source: &Path, out: &Path, key: &StoreKey) -> Result<()> {
    safe_path(out)?;
    let plain = open_exclusive(source)?;
    if Envelope::read(&plain)?.is_some() {
        return Err(bad("This Garden is already encrypted."));
    }
    let file = crate::config::create_private_file(out).map_err(storage_error)?;
    let result = copy_sealed(&plain, file, key);
    if result.is_err() {
        let _ = fs::remove_file(out);
    }
    result?;
    sync_dir(out.parent().unwrap_or(Path::new(".")))
}
fn copy_sealed(plain: &FileBackend, file: File, key: &StoreKey) -> Result<()> {
    let target = SealedBackend::new(key.format(file)?, key)?;
    let length = plain.len().map_err(storage_error)?;
    target.set_len(length).map_err(storage_error)?;
    let mut bytes = vec![0; 256 * BLOCK];
    for verify in [false, true] {
        let mut offset = 0;
        while offset < length {
            let step = usize::try_from(length - offset).map_or(bytes.len(), |n| n.min(bytes.len()));
            let bytes = &mut bytes[..step];
            plain.read(offset, bytes).map_err(storage_error)?;
            if verify {
                let mut copied = vec![0; step];
                target.read(offset, &mut copied).map_err(storage_error)?;
                if copied != bytes {
                    return Err(storage_error("The encrypted copy does not match"));
                }
            } else {
                target.write(offset, bytes).map_err(storage_error)?;
            }
            offset += step as u64;
        }
        target.sync_data().map_err(storage_error)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
