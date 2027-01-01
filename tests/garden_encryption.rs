//! Encrypted owner workflow through the real executable, with synthetic stores only.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const PERSONA: &str = "Synthetic persona sentence for encryption.";

struct Home {
    dir: tempfile::TempDir,
}
impl Home {
    fn new() -> Self {
        let root = fs::canonicalize(std::env::temp_dir()).unwrap();
        let home = Self {
            dir: tempfile::tempdir_in(root).unwrap(),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(home.dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        }
        home.secret("words", "synthetic garden words\n");
        home.secret("wrong", "some other garden words\n");
        fs::write(home.path("SOUL.md"), PERSONA).unwrap();
        home
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn secret(&self, name: &str, text: &str) {
        let mut file = mother::config::create_private_file(&self.path(name)).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }
    /// Words starting with `@` name files in this home.
    fn command(&self, passphrase: Option<&str>, arguments: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mother"));
        command
            .env("MOTHER_HOME", self.dir.path())
            .env_remove("MOTHER_PASSPHRASE_FILE")
            .env_remove("MOTHER_NEW_PASSPHRASE_FILE")
            .stdin(Stdio::null())
            .arg("garden");
        for word in arguments.split_whitespace() {
            match word.strip_prefix('@') {
                Some(name) => command.arg(self.path(name)),
                None => command.arg(word),
            };
        }
        if let Some(name) = passphrase {
            command.env("MOTHER_PASSPHRASE_FILE", self.path(name));
        }
        command
    }
    fn output(&self, passphrase: Option<&str>, arguments: &str) -> Output {
        self.command(passphrase, arguments).output().unwrap()
    }
    fn run(&self, passphrase: Option<&str>, arguments: &str) -> Value {
        let output = self.output(passphrase, arguments);
        assert!(
            output.status.success(),
            "{arguments}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
    fn refuse(&self, passphrase: Option<&str>, arguments: &str) -> String {
        let output = self.output(passphrase, arguments);
        assert!(!output.status.success(), "{arguments} must fail");
        String::from_utf8(output.stderr).unwrap()
    }
}
fn readable(path: &Path) -> bool {
    if path.is_dir() {
        return fs::read_dir(path)
            .unwrap()
            .any(|entry| readable(&entry.unwrap().path()));
    }
    let bytes = fs::read(path).unwrap();
    // Backup rows hold values as hexadecimal text.
    let hex: String = PERSONA.bytes().map(|b| format!("{b:02x}")).collect();
    [PERSONA.as_bytes(), hex.as_bytes()]
        .iter()
        .any(|text| bytes.windows(text.len()).any(|window| window == *text))
}

#[test]
fn a_new_encrypted_garden_stays_locked_without_its_passphrase() {
    let home = Home::new();
    let created = home.run(
        Some("words"),
        "init --db @garden.redb --encrypt --recovery-out @recovery.txt",
    );
    assert_eq!(created["encrypted"], true);
    home.run(
        Some("words"),
        "compat-init --db @garden.redb --soul @SOUL.md",
    );
    assert!(!readable(&home.path("garden.redb")));

    let locked = home.refuse(None, "inbox --db @garden.redb");
    assert!(locked.contains("encrypted and locked"), "{locked}");
    let wrong = home.refuse(Some("wrong"), "inbox --db @garden.redb");
    assert!(wrong.contains("UNAUTHORIZED"), "{wrong}");
    let unlocked = home.run(Some("recovery.txt"), "inbox --db @garden.redb");
    assert_eq!(unlocked["workspace"], created["workspace"]);
}

#[test]
fn a_recovery_code_is_never_lost_to_a_redirected_command() {
    let home = Home::new();
    let refused = home.refuse(Some("words"), "init --db @garden.redb --encrypt");
    assert!(refused.contains("--recovery-out"), "{refused}");
    assert!(!home.path("garden.redb").exists());
    home.secret("short", "short\n");
    home.refuse(
        Some("short"),
        "init --db @garden.redb --encrypt --recovery-out @recovery.txt",
    );
    assert!(!home.path("garden.redb").exists() && !home.path("recovery.txt").exists());
}

#[test]
fn encrypted_backups_restore_only_with_the_passphrase() {
    let home = Home::new();
    home.run(
        Some("words"),
        "init --db @garden.redb --encrypt --recovery-out @recovery.txt",
    );
    home.run(
        Some("words"),
        "compat-init --db @garden.redb --soul @SOUL.md",
    );
    let report = home.run(Some("words"), "backup --db @garden.redb --out @bundle");
    assert!(!readable(&home.path("bundle")));
    assert_eq!(home.run(Some("words"), "verify --backup @bundle"), report);
    assert_eq!(
        home.run(Some("recovery.txt"), "verify --backup @bundle"),
        report
    );
    assert!(
        home.refuse(None, "verify --backup @bundle")
            .contains("encrypted and locked")
    );
    home.refuse(Some("wrong"), "restore --backup @bundle --db @no.redb");
    assert!(!home.path("no.redb").exists());

    home.run(
        Some("words"),
        "restore --backup @bundle --db @restored.redb",
    );
    assert!(!readable(&home.path("restored.redb")));
    home.refuse(None, "inbox --db @restored.redb");
    home.run(Some("words"), "inbox --db @restored.redb");

    home.run(
        Some("words"),
        "backup --db @garden.redb --out @open --unencrypted",
    );
    assert!(readable(&home.path("open")));
    home.run(None, "verify --backup @open");

    let chunk = home.path("bundle").join("chunk-00000000.jsonl.sealed");
    let mut bytes = fs::read(&chunk).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&chunk, bytes).unwrap();
    assert!(
        home.refuse(Some("words"), "verify --backup @bundle")
            .contains("failed authentication")
    );
}

#[test]
fn an_existing_garden_moves_to_encryption_with_its_connections() {
    let home = Home::new();
    let created = home.run(None, "init --db @garden.redb");
    home.run(None, "compat-init --db @garden.redb --soul @SOUL.md");
    home.run(
        None,
        "grant-v1 synthetic --db @garden.redb --out @client.native.json",
    );
    let copied = home.run(
        Some("words"),
        "encrypt --db @garden.redb --out @sealed.redb --recovery-out @recovery.txt",
    );
    assert_eq!(copied["workspace"], created["workspace"]);
    assert!(readable(&home.path("garden.redb")) && !readable(&home.path("sealed.redb")));
    fs::rename(home.path("garden.redb"), home.path("old.redb")).unwrap();
    fs::rename(home.path("sealed.redb"), home.path("garden.redb")).unwrap();

    let refused = home.refuse(None, "service --db @garden.redb --endpoint @service.json");
    assert!(refused.contains("encrypted and locked"), "{refused}");
    let mut owner = home
        .command(
            Some("words"),
            "service --db @garden.redb --endpoint @service.json",
        )
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(owner.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    // The credential issued before encryption works, and its bridge needs no passphrase.
    let bridged = home.output(
        None,
        "service-config --config @client.native.json --endpoint @service.json --out @client.service.json",
    );
    let checked = home.output(None, "connection-check --config @client.service.json");
    owner.kill().unwrap();
    owner.wait().unwrap();
    for output in [&bridged, &checked] {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    // The owner was killed rather than stopped; the next start must still recover the file.
    home.run(Some("words"), "inbox --db @garden.redb");
    home.refuse(None, "compact --db @garden.redb");
    home.run(Some("words"), "compact --db @garden.redb");
    assert!(!readable(&home.path("garden.redb")));
    home.run(Some("words"), "inbox --db @garden.redb");
}

#[test]
fn the_passphrase_can_be_changed() {
    let home = Home::new();
    home.run(
        Some("words"),
        "init --db @garden.redb --encrypt --recovery-out @recovery.txt",
    );
    let change = |current: &str, next: &str, arguments: &str| {
        let output = home
            .command(Some(current), arguments)
            .env("MOTHER_NEW_PASSPHRASE_FILE", home.path(next))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let changed = change("words", "wrong", "passphrase --db @garden.redb");
    assert_eq!(changed["recoveryCodeChanged"], json!(false));
    home.refuse(Some("words"), "inbox --db @garden.redb");
    home.run(Some("wrong"), "inbox --db @garden.redb");
    change(
        "recovery.txt",
        "words",
        "passphrase --db @garden.redb --new-recovery --recovery-out @recovery-2.txt",
    );
    home.refuse(Some("recovery.txt"), "inbox --db @garden.redb");
    home.run(Some("recovery-2.txt"), "inbox --db @garden.redb");
}
