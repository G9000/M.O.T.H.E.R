//! The shipped native executable must reject conversion and legacy credentials
//! before opening any legacy path, while keeping its owner command tree usable.
use serde_json::json;
use std::process::Command;

#[test]
fn native_help_and_legacy_refusals_never_initialize_a_store() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(args)
            .env("MOTHER_HOME", dir.path())
            .current_dir(dir.path())
            .output()
            .unwrap()
    };
    for args in [vec![], vec!["--help"], vec!["garden", "--help"]] {
        let output = run(&args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let db = dir.path().join("never-opened.sqlite");
    let config = dir.path().join("legacy.json");
    std::fs::write(
        &config,
        serde_json::to_vec(
            &json!({"version":1,"databasePath":db,"clientId":"synthetic","token":"a".repeat(64)}),
        )
        .unwrap(),
    )
    .unwrap();
    let rejected = run(&["mcp", "--config", config.to_str().unwrap()]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("LEGACY_UNAVAILABLE"));
    let rejected = run(&[
        "garden",
        "migrate",
        "prepare",
        "--source",
        db.to_str().unwrap(),
        "--db",
        dir.path().join("never-created.redb").to_str().unwrap(),
        "--journal",
        dir.path().join("never-created-journal").to_str().unwrap(),
        "--operation-id",
        &uuid::Uuid::new_v4().to_string(),
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("unrecognized subcommand"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(!db.exists());
}

#[test]
fn every_cargo_run_shortcut_names_a_current_command() {
    let aliases = include_str!("../.cargo/config.toml");
    let mut checked = 0;
    for line in aliases.lines() {
        let Some((_, run)) = line.split_once("= \"run ") else {
            continue;
        };
        let (_, command) = run.split_once(" -- ").expect("missing mother arguments");
        let output = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(command.trim_end_matches('"').split_whitespace())
            .arg("--help")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{line}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_missing_persona_file_names_the_current_command() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("garden.redb");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(args)
            .env("MOTHER_HOME", dir.path())
            .current_dir(dir.path())
            .output()
            .unwrap()
    };
    let db_arg = db.to_str().unwrap();
    assert!(run(&["garden", "init", "--db", db_arg]).status.success());
    let missing = dir.path().join("SOUL.md");
    let output = run(&[
        "garden",
        "compat-init",
        "--db",
        db_arg,
        "--soul",
        missing.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("compat-init --soul"), "{stderr}");
    assert!(!stderr.contains("soul update"), "{stderr}");
}
