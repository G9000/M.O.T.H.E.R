use super::*;

#[test]
fn piped_comparison_is_read_only_and_a_missing_grant_never_emits_a_partial_account() {
    let f = Fixture::new();
    let left = f.record(
        &f.owner,
        memory("Venue log", "The rehearsal is on 2035-05-04."),
    );
    let right = f.record(
        &f.witness,
        memory("Cast log", "The rehearsal is on 2035-05-06."),
    );
    let run = |first: &str, second: &str| {
        Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "compare", "--config"])
            .arg(&f.config)
            .args(["--left", first, "--right", second])
            .output()
            .unwrap()
    };
    let reviewer = f.reviewer(&[left.clone(), right.clone()]);
    let output = run(&left, &right);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["reviewer"], reviewer.client_id);
    assert_eq!(report["left"]["record"], f.get(&reviewer, &left));
    assert_eq!(report["right"]["record"], f.get(&reviewer, &right));
    for side in ["left", "right"] {
        assert_eq!(report[side]["historyStatus"], "restricted");
        assert!(report[side]["history"].is_null());
    }
    let restricted = f
        .store()
        .v1_grant(
            "one-visible-account",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("test-reader".into()),
                records: vec![left.clone()],
            },
            None,
        )
        .unwrap();
    fs::write(
        &f.config,
        json!({"version":2,"backend":"garden_redb","databasePath":f.db,
        "clientId":restricted.client_id,"token":restricted.token})
        .to_string(),
    )
    .unwrap();
    for (a, b) in [(&left, &right), (&right, &left)] {
        let rejected = run(a, b);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&rejected.stderr).contains("2035-05-06"));
    }
    assert_eq!(f.store().v1_inbox_list().unwrap()["proposals"], json!([]));
}
