//! Native backups retain owner choices and classification without restoring grants.
use mother::{access::ClientAccess, garden::store::GardenStore};
use serde_json::{Value, json};
use uuid::Uuid;

#[test]
fn stale_work_extract_classification_does_not_block_backup_of_an_authorized_edit() {
    // Backups refuse linked paths, and macOS links /var to /private/var.
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store =
        GardenStore::initialize(dir.path().join("source.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic backup persona").unwrap();
    let auth = store
        .v1_grant(
            "editor",
            &["read".to_owned(), "memory:write".to_owned()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let request = |text: &str| {
        json!({"workspaceId":workspace,"generation":generation,
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"memory","title":"Synthetic record","content":text,"status":"active","basis":"owner_statement"}})
    };
    let original = store
        .v1_call(&auth, "mother_write_record", request("Personal original"))
        .unwrap();
    let extract = store
        .v1_call(
            &auth,
            "mother_write_record",
            request("Standalone work extract"),
        )
        .unwrap();
    store.set_memory_controls(json!({"workspaceId":workspace,"generation":generation,
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,"action":"classify",
        "id":extract["record"]["id"],"recordRevision":1,"destination":{"area":"work","workspace":"Atlas"},"workExtract":true})).unwrap();
    let mut update = request(&format!(
        "Owner now references {}",
        original["record"]["id"].as_str().unwrap()
    ));
    update["id"] = extract["record"]["id"].clone();
    update["expectedRevision"] = json!(1);
    store
        .v1_call(&auth, "mother_write_record", update.clone())
        .unwrap();
    let current = store
        .v1_call(
            &auth,
            "mother_get_record",
            json!({"id":extract["record"]["id"]}),
        )
        .unwrap();
    assert_eq!(current["revision"], 2);
    assert_eq!(
        store.memory_controls_overview().unwrap()["classifications"]
            [extract["record"]["id"].as_str().unwrap()]["recordRevision"],
        1
    );
    let bundle = dir.path().join("bundle");
    store.backup_to(&bundle).unwrap();
    GardenStore::verify_backup(&bundle).unwrap();
    let restored = GardenStore::restore_backup(&bundle, &dir.path().join("restored.redb")).unwrap();
    let restored_auth = restored
        .v1_grant(
            "editor",
            &["read".to_owned()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let restored_record = restored
        .v1_call(
            &restored_auth,
            "mother_get_record",
            json!({"id":extract["record"]["id"]}),
        )
        .unwrap();
    assert_eq!(restored_record["content"], update["record"]["content"]);
    let restored_generation =
        restored.memory_controls_overview().unwrap()["workspace"]["generation"].clone();
    restored.set_memory_controls(json!({"workspaceId":workspace,"generation":restored_generation,
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":1,"action":"preferences","clientId":"editor",
        "preferences":{"personalSaving":"off","workSaving":"off","conversations":{"review":{"useContext":"work","saveMemories":"off","workspace":"Atlas"}}}})).unwrap();
    let work = restored
        .v1_call(
            &restored_auth,
            "mother_get_context",
            json!({"conversationId":"review"}),
        )
        .unwrap();
    assert_eq!(
        work["records"],
        json!([]),
        "stale work classification must not reveal the edited record"
    );
}

#[test]
fn consent_classification_and_capture_bindings_survive_native_backup_without_grants() {
    // Backups refuse linked paths, and macOS links /var to /private/var.
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store =
        GardenStore::initialize(dir.path().join("source.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic backup persona").unwrap();
    let scopes = ["read", "memory:write", "context:propose"].map(str::to_owned);
    let auth = store
        .v1_grant("backup-client", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let controls = |save| json!({"useContext":"personal","saveMemories":save,"destination":{"area":"personal"}});
    let preferences = |active| {
        json!({"personalSaving":"automatic","workSaving":"off","workspaces":[],
        "activeConversation":active,"conversations":{"auto":controls("automatic"),"review":controls("ask")}})
    };
    let select = |active, revision| {
        store.set_memory_controls(json!({
        "workspaceId":workspace,"generation":generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":revision,"action":"preferences","clientId":auth.client_id,
        "preferences":preferences(active)
    })).unwrap()
    };
    select("auto", 0);
    let request = |conversation, title| {
        json!({
            "conversationId":conversation,"workspaceId":workspace,"generation":generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","title":title,"content":"A synthetic personal memory.","status":"active","basis":"owner_statement"}
        })
    };
    let saved_request = request("auto", "A saved story");
    let saved = store
        .v1_call(&auth, "mother_write_record", saved_request.clone())
        .unwrap();
    select("review", 1);
    let mut proposal_request = request("review", "A story awaiting review");
    proposal_request["source"] = json!("Synthetic source");
    proposal_request["basis"] = json!("owner_statement");
    let proposal = store
        .v1_call(&auth, "mother_propose_memory", proposal_request)
        .unwrap();
    assert_eq!(proposal["proposal"]["status"], "pending");
    select("auto", 2);
    let before = store.memory_controls_overview().unwrap();
    assert_eq!(
        store.v1_export().unwrap_err().code(),
        "FULL_BACKUP_REQUIRED"
    );
    let bundle = dir.path().join("bundle");
    store.backup_to(&bundle).unwrap();
    GardenStore::verify_backup(&bundle).unwrap();
    let restored = GardenStore::restore_backup(&bundle, &dir.path().join("restored.redb")).unwrap();
    assert!(
        restored
            .v1_call(
                &auth,
                "mother_get_context",
                json!({"conversationId":"auto"})
            )
            .is_err()
    );
    let after = restored.memory_controls_overview().unwrap();
    for field in ["revision", "clients", "classifications"] {
        assert_eq!(after[field], before[field], "preserved {field}");
    }
    assert_ne!(after["workspace"]["generation"], generation);
    assert_eq!(after["connections"], json!([]));
    let new_auth = restored
        .v1_grant("backup-client", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let recalled = restored
        .v1_call(
            &new_auth,
            "mother_get_context",
            json!({"conversationId":"auto"}),
        )
        .unwrap();
    assert_eq!(recalled["records"].as_array().unwrap().len(), 1);
    assert_eq!(recalled["records"][0]["id"], saved["record"]["id"]);
    let actual = restored
        .v1_call(
            &new_auth,
            "mother_get_record",
            json!({"conversationId":"auto","id":saved["record"]["id"]}),
        )
        .unwrap();
    assert_eq!(actual["content"], saved_request["record"]["content"]);
    assert_eq!(actual["classification"], json!({"area":"personal"}));
    assert!(
        restored
            .v1_call(&new_auth, "mother_write_record", saved_request)
            .is_err(),
        "restored generations never replay old captures"
    );
    let proposals = restored.v1_inbox_list().unwrap();
    assert_eq!(proposals["proposals"].as_array().unwrap().len(), 1);
    assert_ne!(proposals["proposals"][0]["id"], Value::Null);
}
