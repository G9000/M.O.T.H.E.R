use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct FakeRun {
    entries: BTreeMap<String, String>,
    changes: usize,
}

impl Run for FakeRun {
    fn entries(&self) -> io::Result<Vec<(String, String)>> {
        Ok(self.entries.clone().into_iter().collect())
    }

    fn change(&mut self, name: &str, value: Option<&str>) -> io::Result<()> {
        self.changes += 1;
        if let Some(value) = value {
            self.entries.insert(name.to_owned(), value.to_owned());
        } else {
            self.entries.remove(name);
        }
        Ok(())
    }
}

fn install() -> Install {
    let local = Path::new(r"C:\Private test\Local");
    let home = local.join("MOTHER");
    Install::from_paths(
        &home.join("native-runtime"),
        &home.join("bin").join("mother.exe"),
        local,
    )
    .unwrap()
    .unwrap()
}

#[test]
fn only_the_installed_copy_can_register() {
    let root = Path::new(r"C:\Private test\Local");
    let dir = root.join(r"MOTHER\native-runtime");
    for exe in [
        r"C:\checkout\target\debug\mother.exe",
        r"C:\other\bin\mother.exe",
    ] {
        assert!(
            Install::from_paths(&dir, Path::new(exe), root)
                .unwrap()
                .is_none()
        );
    }
    assert!(
        Install::from_paths(
            Path::new(r"C:\scratch\native-runtime"),
            &root.join(r"MOTHER\bin\mother.exe"),
            root
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(
        install().command,
        r#""C:\Private test\Local\MOTHER\bin\mother.exe" garden recovery sign-in"#
    );
}

#[test]
fn first_open_registers_once_and_preserves_manual_removal() {
    let dir = tempfile::tempdir().unwrap();
    let app = install();
    let mut run = FakeRun::default();
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert_eq!(run.entries[NAME], app.command);
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert_eq!(run.changes, 1);
    run.entries.clear();
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert!(run.entries.is_empty());
    assert_eq!(run.changes, 1);
}

#[test]
fn opt_out_survives_reopening_and_can_be_reversed() {
    let dir = tempfile::tempdir().unwrap();
    let app = install();
    let mut run = FakeRun::default();
    app.first_open(dir.path(), true, &mut run).unwrap();
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert!(run.entries.is_empty());
    assert_eq!(run.changes, 0);
    assert!(app.apply(Action::Enable, &mut run).unwrap());
    assert!(app.apply(Action::Status, &mut run).unwrap());
    assert!(!app.apply(Action::Disable, &mut run).unwrap());
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert!(run.entries.is_empty());
    assert_eq!(run.changes, 2);
}

#[test]
fn an_existing_supervisor_is_never_duplicated_or_replaced() {
    let app = install();
    let mut run = FakeRun::default();
    run.entries
        .insert("MotherNativeGarden-12345678".into(), app.legacy.clone());
    run.entries.insert("Other".into(), "unrelated.exe".into());
    assert!(app.apply(Action::Enable, &mut run).unwrap());
    assert_eq!(run.changes, 0);
    assert!(!app.apply(Action::Disable, &mut run).unwrap());
    assert_eq!(run.entries.len(), 1);
    assert_eq!(run.entries["Other"], "unrelated.exe");
    run.entries.insert(NAME.into(), "different command".into());
    for action in [Action::Enable, Action::Disable] {
        assert!(app.apply(action, &mut run).is_err());
    }
    assert_eq!(run.changes, 1);
}

#[test]
fn a_failed_disable_never_turns_into_a_later_automatic_enable() {
    let dir = tempfile::tempdir().unwrap();
    let app = install();
    let mut run = FakeRun::default();
    run.entries.insert(NAME.into(), "another command".into());
    assert!(app.first_open(dir.path(), true, &mut run).is_err());
    run.entries.clear();
    app.first_open(dir.path(), false, &mut run).unwrap();
    assert!(run.entries.is_empty());
    assert_eq!(run.changes, 0);
}
