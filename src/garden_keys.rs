//! Owner commands that create, encrypt or re-key a Garden, and the passphrase prompts they use.
use crate::garden_cli::{absolute, print_json, private_parent};
use mother::{
    config::create_private_file,
    error::{Error, Result},
    garden::{
        config::domain_error,
        store::GardenStore,
        vault::{self, StoreKey},
    },
};
use serde_json::json;
use std::{
    fs::{self, File},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

fn ask(question: &str) -> io::Result<Zeroizing<String>> {
    rpassword::prompt_password(question).map(Zeroizing::new)
}
/// Ask for a locked Garden's passphrase only when a person started this command. A background
/// owner has no terminal input and reports that the Garden is locked instead.
pub(crate) fn allow_prompt() {
    if io::stdin().is_terminal() {
        vault::prompt_with(ask);
    }
}
fn new_passphrase(variable: &str) -> Result<Zeroizing<String>> {
    if let Some(secret) = vault::secret_file(variable).map_err(domain_error)? {
        return Ok(secret);
    }
    if !io::stdin().is_terminal() {
        return Err(Error::domain(
            "TERMINAL_REQUIRED",
            format!("Run this in a terminal to choose a passphrase, or set {variable}."),
        ));
    }
    let chosen = ask("New passphrase (at least 12 characters): ")?;
    if *ask("Repeat the new passphrase: ")? != *chosen {
        return Err(Error::domain(
            "INVALID_INPUT",
            "The passphrases do not match. Nothing was changed.",
        ));
    }
    Ok(chosen)
}

/// Where the recovery code goes. Checked before any change, because it is available only once.
enum RecoveryOutput {
    Terminal,
    File(PathBuf, File),
}
impl RecoveryOutput {
    fn prepare(path: Option<PathBuf>) -> Result<Self> {
        if let Some(path) = path {
            let path = absolute(&path)?;
            private_parent(&path)?;
            let file = create_private_file(&path)?;
            return Ok(Self::File(path, file));
        }
        if io::stderr().is_terminal() {
            return Ok(Self::Terminal);
        }
        Err(Error::domain(
            "TERMINAL_REQUIRED",
            "Pass --recovery-out to save the recovery code, or run this in a terminal.",
        ))
    }
    /// Deliver the code, or remove the empty file when the operation failed.
    fn finish<T>(self, outcome: Result<(T, Option<Zeroizing<String>>)>) -> Result<T> {
        let delivered = outcome.and_then(|(value, code)| {
            if let Some(code) = code {
                match &self {
                    Self::Terminal => eprintln!(
                        "\nRecovery code:\n\n  {}\n\nWrite it down and keep it away from this computer. It is shown only once.\nWithout the passphrase or this code, nobody can open the Garden.\n",
                        *code
                    ),
                    Self::File(_, file) => {
                        let mut file = file;
                        writeln!(file, "{}", *code)?;
                        file.sync_all()?;
                    }
                }
            }
            Ok(value)
        });
        if delivered.is_err()
            && let Self::File(path, file) = self
        {
            drop(file);
            let _ = fs::remove_file(path);
        }
        delivered
    }
}

#[inline(never)]
pub(crate) fn initialize(db: &Path, recovery: Option<PathBuf>) -> Result<()> {
    private_parent(db)?;
    let recovery = RecoveryOutput::prepare(recovery)?;
    let identity = recovery.finish((|| {
        let passphrase = new_passphrase(vault::PASSPHRASE_FILE)?;
        let (key, code) = StoreKey::create(&passphrase).map_err(domain_error)?;
        let workspace = uuid::Uuid::new_v4().to_string();
        let generation = uuid::Uuid::new_v4().to_string();
        let store = GardenStore::initialize_encrypted(db, &workspace, &generation, &key)
            .map_err(domain_error)?;
        Ok((store.owner_inbox_list().map_err(domain_error)?, Some(code)))
    })())?;
    print_json(json!({"databasePath":db,"encrypted":true,"workspace":identity["workspace"]}))
}

#[inline(never)]
pub(crate) fn encrypt(source: &Path, out: &Path, recovery: Option<PathBuf>) -> Result<()> {
    private_parent(out)?;
    // A complete open also repairs a database left by a crash, so the copy starts clean.
    drop(GardenStore::open_active(source)?);
    let recovery = RecoveryOutput::prepare(recovery)?;
    let identity = recovery.finish((|| {
        let passphrase = new_passphrase(vault::PASSPHRASE_FILE)?;
        let (key, code) = StoreKey::create(&passphrase).map_err(domain_error)?;
        vault::encrypt_copy(source, out, &key).map_err(domain_error)?;
        let store = GardenStore::open_active(out)?;
        Ok((store.owner_inbox_list().map_err(domain_error)?, Some(code)))
    })())?;
    print_json(json!({
        "databasePath":out,"encrypted":true,"verified":true,
        "workspace":identity["workspace"],"unencryptedOriginal":source
    }))
}

#[inline(never)]
pub(crate) fn change(db: &Path, new_recovery: bool, recovery: Option<PathBuf>) -> Result<()> {
    // Unlock first, so the current passphrase is asked for before the new one.
    drop(GardenStore::open_active(db)?);
    let change = || {
        let passphrase = new_passphrase(vault::NEW_PASSPHRASE_FILE)?;
        vault::change_passphrase(db, &passphrase, new_recovery)
            .map(|code| ((), code))
            .map_err(domain_error)
    };
    if new_recovery {
        RecoveryOutput::prepare(recovery)?.finish(change())?;
    } else {
        change()?;
    }
    print_json(
        json!({"databasePath":db,"passphraseChanged":true,"recoveryCodeChanged":new_recovery}),
    )
}
