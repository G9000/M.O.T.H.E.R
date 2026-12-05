//! Conversation policy is enforced inside graph transactions, beyond MCP routing.
use mother::{
    access::ClientAccess,
    contracts::Auth,
    garden::{access::GardenAccess, contracts::*, store::GardenStore},
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    _root: tempfile::TempDir,
    store: GardenStore,
    auth: Auth,
    observer: Auth,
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
        store.v1_initialize("SYNTHETIC_PERSONA").unwrap();
        let auth = store
            .grant(
                "scoped-client",
                &[
                    "garden:read".into(),
                    "garden:write".into(),
                    "garden:propose".into(),
                ],
                &ClientAccess::default(),
                &GardenAccess::All {},
            )
            .unwrap();
        let observer = store
            .grant(
                "synthetic-observer",
                &["garden:read".into()],
                &ClientAccess::default(),
                &GardenAccess::All {},
            )
            .unwrap();
        Self {
            _root: root,
            store,
            auth,
            observer,
            workspace,
            generation,
        }
    }

    fn batch(&self) -> BatchRequest {
        serde_json::from_value(json!({"version":2,"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"requiredExtensions":{},"items":[{"itemKey":"item","mutation":"create","expectedRevision":0,"draft":{"kind":"entity","entityType":"test:person","displayName":"Synthetic graph record","aliases":[],"extensions":{}}}]})).unwrap()
    }

    fn off(&self) {
        let revision = self.store.memory_controls_overview().unwrap()["revision"].clone();
        self.store.set_memory_controls(json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,"action":"preferences","clientId":self.auth.client_id,"preferences":{"personalSaving":"off","workSaving":"off","workspaces":[],"activeConversation":"conversation:off","conversations":{"conversation:off":{"useContext":"none","saveMemories":"off","destination":null}}}})).unwrap();
    }

    fn review(&self, proposal: &str, action: &str) -> Value {
        json!({"version":2,"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"proposalId":proposal,"expectedRevision":1,"action":action})
    }

    fn lookup(&self, operation: &str) -> OutcomeRequest {
        serde_json::from_value(json!({"version":2,"workspaceId":self.workspace,"generation":self.generation,"operationId":operation,"operationGeneration":self.generation,"requiredExtensions":{}})).unwrap()
    }
}

#[test]
fn queued_graph_approval_rechecks_new_off_policy_without_committing_or_dismissing() {
    let f = Fixture::new();
    let proposal = f.store.propose(&f.auth, &f.batch()).unwrap();
    assert_eq!(proposal.status, OutcomeStatus::Pending);
    let before = f.store.owner_inbox_get(&proposal.proposal_id).unwrap();
    f.off();
    assert_eq!(
        f.store
            .review_proposal(f.review(&proposal.proposal_id, "approve"))
            .unwrap_err()
            .code,
        GardenErrorCode::Forbidden
    );
    assert_eq!(f.store.audit(&f.observer).unwrap().sequence, 0);
    assert_eq!(
        f.store.owner_inbox_get(&proposal.proposal_id).unwrap(),
        before
    );
    let dismissed = f
        .store
        .review_proposal(f.review(&proposal.proposal_id, "dismiss"))
        .unwrap();
    assert_eq!(dismissed.receipt.status, OutcomeStatus::Dismissed);
    assert_eq!(f.store.audit(&f.observer).unwrap().sequence, 0);
}

#[test]
fn direct_graph_transactions_refuse_reads_writes_and_replays_after_scope_is_enabled() {
    let f = Fixture::new();
    let batch = f.batch();
    let created = f.store.apply(&f.auth, &batch).unwrap();
    let pending_batch = f.batch();
    f.store.propose(&f.auth, &pending_batch).unwrap();
    let get: GetRequest = serde_json::from_value(json!({"version":2,"workspaceId":f.workspace,"generation":f.generation,"requiredExtensions":{},"reference":created.receipt.results[0].reference})).unwrap();
    let query: QueryRequest = serde_json::from_value(json!({"version":2,"workspaceId":f.workspace,"generation":f.generation,"requiredExtensions":{},"ids":[],"kinds":[],"limit":10})).unwrap();
    let changes: ChangesRequest = serde_json::from_value(json!({"version":2,"workspaceId":f.workspace,"generation":f.generation,"requiredExtensions":{},"limit":10})).unwrap();
    f.off();
    // Missing or model-selected conversation IDs cannot bypass the graph gate.
    for conversation in [None, Some("conversation:off"), Some("conversation:other")] {
        let mut auth = f.auth.clone();
        auth.conversation_id = conversation.map(str::to_owned);
        assert_eq!(
            f.store.get(&auth, &get).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.query(&auth, &query).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.changes(&auth, &changes).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.audit(&auth).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store
                .receipt(&auth, &f.lookup(&batch.operation_id))
                .unwrap_err()
                .code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store
                .get_proposal(&auth, &f.lookup(&pending_batch.operation_id))
                .unwrap_err()
                .code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.apply(&auth, &batch).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.apply(&auth, &f.batch()).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.propose(&auth, &pending_batch).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
        assert_eq!(
            f.store.propose(&auth, &f.batch()).unwrap_err().code,
            GardenErrorCode::Forbidden
        );
    }
    assert_eq!(f.store.audit(&f.observer).unwrap().sequence, 1);
}
