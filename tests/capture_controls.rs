use mother::{
    access::ClientAccess,
    capture::{CaptureRequest, initialize_policy, recovery, run},
    config::create_private_file,
    garden::store::GardenStore,
    service::{LocalService, ServiceClientConfig},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

struct MustNotRead;
impl Read for MustNotRead {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        panic!("Saving off must be checked before reading selected conversation text")
    }
}

fn private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(windows)]
    assert!(path.is_dir());
}

fn write(path: &Path, value: &Value) {
    serde_json::to_writer(create_private_file(path).unwrap(), value).unwrap();
}

#[test]
fn new_setup_can_continue_without_saving_and_never_overwrites_owner_choices() {
    let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    private(root.path());
    let path = root.path().join("capture.json");
    let response = initialize_policy(
        &path,
        br#"{"enabled":false,"save_memories":"off"}"#.as_slice(),
    )
    .unwrap();
    assert_eq!(response["enabled"], false);
    let original = fs::read(&path).unwrap();
    assert!(
        initialize_policy(
            &path,
            br#"{"enabled":false,"save_memories":"ask"}"#.as_slice()
        )
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    let result = run(&path, CaptureRequest::Select, MustNotRead).unwrap();
    assert_eq!(serde_json::to_value(result).unwrap()["submitted"], 0);
    let missing = root.path().join("unbound.json");
    assert!(initialize_policy(&missing, br#"{"enabled":true}"#.as_slice()).is_err());
    assert!(!missing.exists());
}

struct Stop<'a>(&'a AtomicBool);
impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

#[test]
fn bound_capture_uses_current_consent_and_off_blocks_source_reads_journals_and_retries() {
    let root = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    private(root.path());
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    private(&state);
    let ws = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let db = root.path().join("garden.redb");
    let store = GardenStore::initialize(&db, &ws, &generation).unwrap();
    store.v1_initialize("Synthetic owner").unwrap();
    let auth = store
        .v1_grant(
            "capture-controls",
            &["read".into(), "context:propose".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let preferences = |save: &str| {
        json!({"personalSaving":"ask","workSaving":"off","workspaces":[],
        "conversations":{"capture:test":{"useContext":"none","saveMemories":save,"destination":{"area":"personal"}}}})
    };
    store.set_memory_controls(json!({"workspaceId":ws,"generation":generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":0,"action":"preferences","clientId":auth.client_id,"preferences":preferences("ask")})).unwrap();
    drop(store);
    let endpoint = root.path().join("service.json");
    let service = LocalService::bind(&db, &endpoint).unwrap();
    let config = ServiceClientConfig {
        version: 3,
        backend: "garden_service".into(),
        endpoint_path: endpoint,
        workspace_id: ws.clone(),
        generation: generation.clone(),
        client_id: auth.client_id.clone(),
        token: auth.token,
        conversation_id: Some("capture:test".into()),
    };
    let config_path = root.path().join("client.json");
    write(&config_path, &serde_json::to_value(config).unwrap());
    let policy_path = root.path().join("policy.json");
    // The private client binding cannot be bypassed by omitting it from adapter policy.
    write(
        &policy_path,
        &json!({"enabled":true,"state_dir":state,"service_config":config_path}),
    );
    let operation = Uuid::new_v4();
    let input = json!({"operationId":operation.to_string(),"title":"Selected personal moment",
        "originals":[{"speaker":"user","text":"I felt proud of my first presentation."}]})
    .to_string();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| service.serve(&stop).unwrap());
        let _stop = Stop(&stop);
        let report = run(&policy_path, CaptureRequest::Select, input.as_bytes()).unwrap();
        let report = serde_json::to_value(report).unwrap();
        assert_eq!(report["submitted"], 1);
        assert_eq!(report["reviewRequired"], true);
        assert_eq!(report["destination"]["area"], "personal");
        let journal = fs::read(state.join(format!("{operation}.json"))).unwrap();
        assert_eq!(
            service.store().v1_inbox_list().unwrap()["proposals"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        service.store().set_memory_controls(json!({"workspaceId":ws,"generation":generation,"operationId":Uuid::new_v4().to_string(),
            "expectedRevision":1,"action":"preferences","clientId":auth.client_id,"preferences":preferences("off")})).unwrap();
        let stopped =
            serde_json::to_value(run(&policy_path, CaptureRequest::Select, MustNotRead).unwrap())
                .unwrap();
        assert_eq!(stopped["enabled"], false);
        assert_eq!(stopped["submitted"], 0);
        assert!(recovery(&policy_path, Some(operation), true).is_err());
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
        assert_eq!(
            fs::read(state.join(format!("{operation}.json"))).unwrap(),
            journal
        );
        assert_eq!(
            service.store().v1_inbox_list().unwrap()["proposals"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let mut unbound: Value = serde_json::from_slice(&fs::read(&config_path).unwrap()).unwrap();
        unbound.as_object_mut().unwrap().remove("conversationId");
        fs::write(&config_path, serde_json::to_vec(&unbound).unwrap()).unwrap();
        assert!(run(&policy_path, CaptureRequest::Select, MustNotRead).is_err());
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    });
}
