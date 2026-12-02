//! Mutation retries must not become a route to historical out-of-context text.
use mother::{access::ClientAccess, contracts::Auth, garden::store::GardenStore};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    _root: tempfile::TempDir,
    store: GardenStore,
    auth: Auth,
    workspace: String,
    generation: String,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let workspace = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store =
            GardenStore::initialize(root.path().join("garden.redb"), &workspace, &generation)
                .unwrap();
        store.v1_initialize("SYNTHETIC_PRIVATE_PERSONA").unwrap();
        let mut auth = store
            .v1_grant(
                "receipt-reader",
                &[
                    "read".into(),
                    "memory:write".into(),
                    "context:propose".into(),
                ],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        auth.conversation_id = Some("conversation:one".into());
        Self {
            _root: root,
            store,
            auth,
            workspace,
            generation,
        }
    }

    fn choose(&self, use_context: &str) {
        let revision = self.store.memory_controls_overview().unwrap()["revision"].clone();
        self.store.set_memory_controls(json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
            "action":"preferences","clientId":self.auth.client_id,"preferences":{"personalSaving":"automatic","workSaving":"off","workspaces":[],"activeConversation":"conversation:one",
                "conversations":{"conversation:one":{"useContext":use_context,"saveMemories":"automatic","destination":{"area":"personal"}}}}})).unwrap();
    }

    fn request(&self, marker: &str) -> Value {
        json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","status":"active","title":marker,"content":marker,"basis":"owner_statement"}})
    }
}

#[test]
fn replay_after_recall_restriction_confirms_write_without_recalling_its_personal_snapshot() {
    let f = Fixture::new();
    f.choose("personal");
    let request = f.request("PERSONAL_HISTORICAL_WRITE_MARKER");
    f.store
        .v1_call(&f.auth, "mother_write_record", request.clone())
        .unwrap();
    for use_context in ["work", "none"] {
        f.choose(use_context);
        let replay = f
            .store
            .v1_call(&f.auth, "mother_write_record", request.clone())
            .unwrap();
        assert!(
            !replay
                .to_string()
                .contains("PERSONAL_HISTORICAL_WRITE_MARKER"),
            "{use_context} leaked through mutation replay: {replay}"
        );
        assert_eq!(replay["operationId"], request["operationId"]);
        let receipt = f
            .store
            .v1_call(
                &f.auth,
                "mother_get_receipt",
                json!({"operationId":request["operationId"]}),
            )
            .unwrap();
        assert!(
            !receipt
                .to_string()
                .contains("PERSONAL_HISTORICAL_WRITE_MARKER")
        );
        assert!(
            f.store
                .v1_call(&f.auth, "mother_get_context", json!({}))
                .unwrap()["records"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn replay_after_recall_restriction_does_not_return_an_old_pending_draft() {
    let f = Fixture::new();
    f.choose("personal");
    let mut request = f.request("PERSONAL_PENDING_DRAFT_MARKER");
    request["source"] = json!("Synthetic explicit selection");
    request["basis"] = json!("owner_statement");
    f.store
        .v1_call(&f.auth, "mother_propose_memory", request.clone())
        .unwrap();
    for use_context in ["work", "none"] {
        f.choose(use_context);
        let replay = f
            .store
            .v1_call(&f.auth, "mother_propose_memory", request.clone())
            .unwrap();
        assert!(
            !replay.to_string().contains("PERSONAL_PENDING_DRAFT_MARKER"),
            "{use_context} leaked through proposal replay: {replay}"
        );
        assert_eq!(replay["operationId"], request["operationId"]);
        let receipt = f
            .store
            .v1_call(
                &f.auth,
                "mother_get_receipt",
                json!({"operationId":request["operationId"]}),
            )
            .unwrap();
        assert!(
            !receipt
                .to_string()
                .contains("PERSONAL_PENDING_DRAFT_MARKER")
        );
    }
}

#[test]
fn replay_preserves_a_later_owner_classification() {
    let f = Fixture::new();
    f.choose("personal");
    let request = f.request("Owner classified this later");
    let written = f
        .store
        .v1_call(&f.auth, "mother_write_record", request.clone())
        .unwrap();
    let revision = f.store.memory_controls_overview().unwrap()["revision"].clone();
    f.store.set_memory_controls(json!({
        "workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
        "action":"classify","id":written["record"]["id"],"recordRevision":written["record"]["revision"],"destination":{"area":"work","workspace":"Atlas"}
    })).unwrap();
    let before = f.store.memory_controls_overview().unwrap();
    f.store
        .v1_call(&f.auth, "mother_write_record", request)
        .unwrap();
    assert_eq!(
        f.store.memory_controls_overview().unwrap(),
        before,
        "An idempotent mutation replay must not replace the owner's later classification."
    );
}

#[test]
fn changing_capture_destination_cannot_move_an_existing_personal_original_into_work() {
    let f = Fixture::new();
    f.choose("personal");
    let written = f
        .store
        .v1_call(
            &f.auth,
            "mother_write_record",
            f.request("PERSONAL_ORIGINAL"),
        )
        .unwrap();
    let revision = f.store.memory_controls_overview().unwrap()["revision"].clone();
    f.store.set_memory_controls(json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
        "action":"preferences","clientId":f.auth.client_id,"preferences":{"personalSaving":"automatic","workSaving":"automatic","workspaces":["Atlas"],"activeConversation":"conversation:one",
            "conversations":{"conversation:one":{"useContext":"both","saveMemories":"automatic","destination":{"area":"work","workspace":"Atlas"}}}}})).unwrap();
    let before = f.store.memory_controls_overview().unwrap();
    let mut update = f.request("PERSONAL_ORIGINAL updated");
    update["id"] = written["record"]["id"].clone();
    update["expectedRevision"] = written["record"]["revision"].clone();
    assert_eq!(
        f.store
            .v1_call(&f.auth, "mother_write_record", update)
            .unwrap_err()
            .code(),
        "DESTINATION_REQUIRED"
    );
    assert_eq!(f.store.memory_controls_overview().unwrap(), before);
    let original = f
        .store
        .v1_call(
            &f.auth,
            "mother_get_record",
            json!({"id":written["record"]["id"]}),
        )
        .unwrap();
    assert_eq!(original["revision"], written["record"]["revision"]);
    assert_eq!(original["content"], "PERSONAL_ORIGINAL");
}

#[test]
fn updating_an_approved_work_extract_preserves_its_boundary_and_rejects_original_links() {
    let f = Fixture::new();
    f.choose("personal");
    let original = f
        .store
        .v1_call(
            &f.auth,
            "mother_write_record",
            f.request("PERSONAL_ORIGINAL"),
        )
        .unwrap();
    let extract = f
        .store
        .v1_call(
            &f.auth,
            "mother_write_record",
            f.request("A standalone work lesson"),
        )
        .unwrap();
    let revision = f.store.memory_controls_overview().unwrap()["revision"].clone();
    f.store.set_memory_controls(json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
        "action":"classify","id":extract["record"]["id"],"recordRevision":1,"destination":{"area":"work","workspace":"Atlas"},"workExtract":true})).unwrap();
    let revision = f.store.memory_controls_overview().unwrap()["revision"].clone();
    f.store.set_memory_controls(json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
        "action":"preferences","clientId":f.auth.client_id,"preferences":{"personalSaving":"automatic","workSaving":"automatic","workspaces":["Atlas"],"activeConversation":"conversation:one",
            "conversations":{"conversation:one":{"useContext":"both","saveMemories":"automatic","destination":{"area":"work","workspace":"Atlas"}}}}})).unwrap();
    let mut update = f.request("A clearer standalone work lesson");
    update["id"] = extract["record"]["id"].clone();
    update["expectedRevision"] = json!(1);
    f.store
        .v1_call(&f.auth, "mother_write_record", update)
        .unwrap();
    let before = f.store.memory_controls_overview().unwrap();
    let id = extract["record"]["id"].as_str().unwrap();
    assert_eq!(before["classifications"][id]["workExtract"], true);
    assert_eq!(before["classifications"][id]["recordRevision"], 2);
    for field in ["references", "sources", "content"] {
        let mut update = f.request("A clearer standalone work lesson");
        update["id"] = json!(id);
        update["expectedRevision"] = json!(2);
        update["record"][field] = match field {
            "references" => json!([original["record"]["id"]]),
            "sources" => {
                json!([{"label":"Original","uri":format!("https://example.test/{}",original["record"]["id"].as_str().unwrap())}])
            }
            _ => json!(format!(
                "See original {}",
                original["record"]["id"].as_str().unwrap()
            )),
        };
        assert!(
            f.store
                .v1_call(&f.auth, "mother_write_record", update)
                .is_err(),
            "accepted {field} linking an original"
        );
        assert_eq!(f.store.memory_controls_overview().unwrap(), before);
    }
    let current = f
        .store
        .v1_call(&f.auth, "mother_get_record", json!({"id":id}))
        .unwrap();
    assert_eq!(current["revision"], 2);
    assert_eq!(current["content"], "A clearer standalone work lesson");
}
