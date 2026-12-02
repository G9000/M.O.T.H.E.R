use super::*;
use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::{config::GardenClientConfig, store::GardenStore},
};
use std::path::{Path, PathBuf};

fn config(root: &Path, db: &Path, auth: Auth) -> PathBuf {
    let path = root.join(format!("{}.json", auth.client_id));
    let conf = GardenClientConfig {
        version: 2,
        backend: "garden_redb".into(),
        database_path: db.to_owned(),
        client_id: auth.client_id,
        token: auth.token,
        conversation_id: None,
    };
    serde_json::to_writer(mother::config::create_private_file(&path).unwrap(), &conf).unwrap();
    path
}

#[test]
fn conflicting_dates_remain_attributed_through_keep_dismiss_save_and_reopen() {
    let root = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = root.path().join("accounts.redb");
    let workspace = uuid::Uuid::new_v4().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic account comparison").unwrap();
    let write = |actor: &str, words: &str, label: &str, uri: &str| {
        let auth = store
            .v1_grant(
                actor,
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        store.v1_call(&auth,"mother_write_record",json!({
            "workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
            "expectedRevision":0,"record":{"kind":"memory","status":"active","basis":"source",
            "title":"Rehearsal date","content":words,"sources":[{"label":label,"uri":uri}]}
        })).unwrap()["record"].clone()
    };
    let selected = json!({
        "format":"mother.selected-conversation.v1", "capturedAt":"2035-04-09T12:01:00Z",
        "sourceRef":"https://example.test/room", "eventDate":"2035-05-04",
        "originals":[{"speaker":"other","author":"Venue clerk","text":"The rehearsal is on 2035-05-04.",
        "spokenAt":"2035-04-09T12:00:00Z"}]
    });
    let first = write(
        "venue-clerk",
        &selected.to_string(),
        "Room log",
        "https://example.test/room",
    );
    let second = write(
        "cast-clerk",
        "The rehearsal is on 2035-05-06.",
        "Cast minutes",
        "https://example.test/cast",
    );
    let left = first["id"].as_str().unwrap();
    let right = second["id"].as_str().unwrap();
    let grant = |id: &str, access: ClientAccess| {
        config(
            root.path(),
            &db,
            store
                .v1_grant(
                    id,
                    &["read".into(), "context:propose".into()],
                    &access,
                    None,
                )
                .unwrap(),
        )
    };
    let full = grant("date-reviewer", ClientAccess::default());
    let shared = |ids: &[&str]| ClientAccess {
        mode: AccessMode::Shared,
        subject: Some("date-reader".into()),
        records: ids.iter().map(|s| s.to_string()).collect(),
    };
    let scoped_both = grant("both-sources", shared(&[left, right]));
    let scoped_one = grant("one-source", shared(&[left]));
    drop(store);

    let reader = Connection::open(&scoped_both).unwrap();
    let report = compare(&reader, left, right).unwrap();
    for (side, original) in [("left", &first), ("right", &second)] {
        assert_eq!(report[side]["record"], *original);
        assert_eq!(report[side]["historyStatus"], "restricted");
        assert!(report[side]["history"].is_null());
    }
    drop(reader);
    let limited = Connection::open(&scoped_one).unwrap();
    for (a, b) in [(left, right), (right, left)] {
        let error = compare(&limited, a, b).unwrap_err();
        assert!(!error.to_string().contains("2035-05-06"));
        assert!(!error.to_string().contains("cast-clerk"));
        assert!(!error.to_string().contains("https://example.test/cast"));
    }
    drop(limited);
    let reviewer = Connection::open(&full).unwrap();
    let report = compare(&reviewer, left, right).unwrap();
    assert_eq!(report["reviewer"], "date-reviewer");
    for (side, original) in [("left", &first), ("right", &second)] {
        assert_eq!(report[side]["record"], *original);
        assert_eq!(report[side]["historyStatus"], "available");
        assert_eq!(report[side]["history"]["returnedRevisions"], 1);
        assert!(
            chrono::DateTime::parse_from_rfc3339(original["createdAt"].as_str().unwrap()).is_ok()
        );
    }
    drop(reviewer);
    let store = GardenStore::open_active(&db).unwrap();
    assert_eq!(store.v1_inbox_list().unwrap()["proposals"], json!([]));
    drop(store);

    for (target, other, text, decision) in [
        (
            &second,
            &first,
            "The cast log lists May 6 as a dress rehearsal.",
            "dismiss",
        ),
        (&first, &second, "The venue confirmed 2035-05-06.", "save"),
    ] {
        let reviewer = Connection::open(&full).unwrap();
        let reopened = compare(&reviewer, left, right).unwrap();
        assert_eq!(reopened["left"]["record"], first);
        assert_eq!(reopened["right"]["record"], second);
        let target_id = target["id"].as_str().unwrap();
        let submitted = propose(&reviewer, &reopened, target_id, text).unwrap();
        let receipt_args = json!({"operationId":submitted["operationId"]});
        let proposal_args = json!({"id":submitted["proposalId"]});
        let admitted = reviewer
            .call("mother_get_receipt", receipt_args.clone())
            .unwrap();
        assert_eq!(admitted["proposal"]["before"], *target);
        assert_eq!(
            propose(&reviewer, &reopened, target_id, text).unwrap(),
            submitted
        );
        assert_eq!(
            reviewer
                .call("mother_get_record", json!({"id":target_id}))
                .unwrap(),
            *target
        );
        drop(reviewer);
        let store = GardenStore::open_active(&db).unwrap();
        let pending = store.v1_inbox_list().unwrap();
        let rows = pending["proposals"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        let proposal = store.v1_inbox_get(rows[0]["id"].as_str().unwrap()).unwrap();
        assert_eq!(proposal["actor"], "date-reviewer");
        assert_eq!(proposal["targetId"], target["id"]);
        assert_eq!(proposal["before"], *target);
        let annotated = proposal["record"]["content"].as_str().unwrap();
        if target == &first {
            let mut updated: Value = serde_json::from_str(annotated).unwrap();
            let corrections = updated
                .as_object_mut()
                .unwrap()
                .remove("corrections")
                .unwrap();
            assert_eq!(corrections, json!([{"author":"date-reviewer","text":text}]));
            assert_eq!(updated, selected);
        } else {
            for preserved in [
                target["content"].as_str().unwrap(),
                "Correction from date-reviewer:",
                text,
            ] {
                assert!(
                    annotated.contains(preserved),
                    "Missing {preserved} in {annotated}"
                );
            }
        }
        let receipt = store.v1_review_proposal(json!({
            "workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
            "proposalId":proposal["id"],"expectedRevision":proposal["revision"],"action":decision
        })).unwrap();
        drop(store);
        let reviewer = Connection::open(&full).unwrap();
        let closed = reviewer
            .call("mother_get_proposal", proposal_args.clone())
            .unwrap();
        assert_eq!(closed["actor"], "date-reviewer");
        assert_eq!(closed["status"], receipt["status"]);
        assert_eq!(closed["source"], proposal["source"]);
        assert_eq!(closed["before"], *target);
        assert_eq!(closed["receipt"], receipt);
        assert_eq!(
            reviewer
                .call("mother_get_receipt", receipt_args.clone())
                .unwrap(),
            admitted
        );
        let recovered = propose(&reviewer, &reopened, target_id, text).unwrap();
        assert_eq!(recovered["operationId"], submitted["operationId"]);
        assert_eq!(recovered["proposalId"], submitted["proposalId"]);
        assert_eq!(recovered["status"], closed["status"]);
        assert_eq!(
            reviewer
                .call("mother_get_record", json!({"id":other["id"]}))
                .unwrap(),
            *other
        );
        let past = reviewer
            .call(
                "mother_get_record_history",
                json!({"id":target_id,"revision":1}),
            )
            .unwrap();
        assert_eq!(past["record"], *target);
        let current = reviewer
            .call("mother_get_record", json!({"id":target_id}))
            .unwrap();
        if decision == "save" {
            assert_eq!(receipt["receipt"]["record"]["revision"], 2);
            assert_eq!(current["content"], annotated);
            assert_eq!(current["actor"], "@owner-review");
            assert_eq!(current["sources"], target["sources"]);
            assert_eq!(
                compare(&reviewer, left, right).unwrap()["left"]["history"]["returnedRevisions"],
                2
            );
            drop(reviewer);
            let store = GardenStore::open_active(&db).unwrap();
            let editor = store
                .v1_grant(
                    "later-editor",
                    &["read".into(), "memory:write".into()],
                    &ClientAccess::default(),
                    None,
                )
                .unwrap();
            let mut later = proposal["record"].clone();
            later["title"] = json!("Rehearsal date with updated venue label");
            let third = store.v1_call(&editor,"mother_write_record",json!({
                "id":target_id,"workspaceId":workspace,"generation":generation,
                "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":2,"record":later
            })).unwrap();
            assert_eq!(third["record"]["revision"], 3);
            drop(store);
            let reviewer = Connection::open(&full).unwrap();
            let archived = reviewer
                .call("mother_get_proposal", proposal_args.clone())
                .unwrap();
            assert_eq!(archived["before"], *target);
            assert_eq!(archived["receipt"]["receipt"]["record"], current);
            assert_eq!(
                reviewer
                    .call("mother_get_receipt", receipt_args.clone())
                    .unwrap(),
                admitted
            );
            drop(reviewer);
            let store = GardenStore::open_active(&db).unwrap();
            let reduced = store
                .v1_grant(
                    "date-reviewer",
                    &["read".into(), "context:propose".into()],
                    &shared(&[left]),
                    None,
                )
                .unwrap();
            for (tool, args) in [
                ("mother_get_proposal", proposal_args),
                ("mother_get_receipt", receipt_args),
            ] {
                match store.v1_call(&reduced, tool, args) {
                    Ok(redacted) => {
                        let visible = redacted.to_string();
                        for hidden in [right, "cast-clerk", "https://example.test/cast"] {
                            assert!(
                                !visible.contains(hidden),
                                "{tool} included unavailable source data"
                            );
                        }
                    }
                    Err(error) => {
                        assert!(matches!(error.code(), "FORBIDDEN" | "NOT_FOUND"), "{error}")
                    }
                }
            }
        } else {
            assert_eq!(receipt["status"], "dismissed");
            assert_eq!(current, *target);
        }
    }
}
