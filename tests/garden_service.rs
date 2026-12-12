use mother::{
    access::ClientAccess,
    garden::{access::GardenAccess, store::GardenStore},
    service::{LocalClient, LocalService, ServiceClientConfig},
};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

struct Owner(Child);
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Fixture {
    _directory: tempfile::TempDir,
    db: PathBuf,
    endpoint: PathBuf,
    config: ServiceClientConfig,
}
impl Fixture {
    fn new() -> Self {
        let directory =
            tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        let parent = directory.path().to_owned();
        Self::in_directory(directory, &parent)
    }
    fn in_directory(directory: tempfile::TempDir, parent: &Path) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db = parent.join("garden.redb");
        let endpoint = parent.join("service.json");
        let workspace_id = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store = GardenStore::initialize(&db, &workspace_id, &generation).unwrap();
        let auth = store
            .grant(
                "service-test",
                &["garden:read".into(), "garden:write".into()],
                &ClientAccess::default(),
                &GardenAccess::All {},
            )
            .unwrap();
        drop(store);
        let config = ServiceClientConfig {
            version: 3,
            backend: "garden_service".into(),
            endpoint_path: endpoint.clone(),
            workspace_id,
            generation,
            client_id: auth.client_id,
            token: auth.token,
            conversation_id: None,
        };
        Self {
            _directory: directory,
            db,
            endpoint,
            config,
        }
    }
    fn start(&self) -> Owner {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "service_child", "--nocapture"])
            .env("MOTHER_TEST_SERVICE_DB", &self.db)
            .env("MOTHER_TEST_SERVICE_ENDPOINT", &self.endpoint)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut owner = Owner(child);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last_error = String::new();
        while Instant::now() < deadline {
            match LocalClient::new(self.config.clone()) {
                Ok(_) => return owner,
                Err(error) => last_error = error.to_string(),
            }
            assert!(
                owner.0.try_wait().unwrap().is_none(),
                "synthetic owner exited before readiness"
            );
            thread::sleep(Duration::from_millis(20));
        }
        panic!("synthetic service owner did not become ready: {last_error}");
    }
    fn batch(&self) -> Value {
        json!({"version":2,"workspaceId":self.config.workspace_id,"generation":self.config.generation,
            "operationId":Uuid::new_v4().to_string(),"requiredExtensions":{},"items":[{
                "itemKey":"entity","mutation":"create","expectedRevision":0,
                "draft":{"kind":"entity","entityType":"test:person","displayName":"synthetic",
                    "aliases":[],"extensions":{}}}]})
    }
}

#[cfg(unix)]
fn fixture_with_private_parent_length(length: usize) -> Fixture {
    use std::os::unix::ffi::OsStrExt;
    let directory =
        tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let padding = length
        .checked_sub(directory.path().as_os_str().as_bytes().len() + 1)
        .filter(|padding| *padding > 0)
        .expect("synthetic temporary root must leave room for the test parent");
    let parent = directory.path().join("p".repeat(padding));
    std::fs::create_dir(&parent).unwrap();
    Fixture::in_directory(directory, &parent)
}

#[cfg(unix)]
#[test]
fn unix_service_authenticates_under_a_long_private_parent() {
    let fixture = fixture_with_private_parent_length(72);
    let _owner = fixture.start();
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    let info = client.info();
    assert_eq!(
        Uuid::parse_str(&info.service_id).unwrap().to_string(),
        info.service_id
    );
    assert_eq!(Path::new(&info.address).parent(), fixture.endpoint.parent());
    assert!(
        info.address.len() <= 103,
        "address must also fit macOS sun_path"
    );
    assert_eq!(
        client.call("mother_get_capabilities", &json!({})).unwrap()["workspace"]["workspaceId"],
        fixture.config.workspace_id
    );

    let mut redirected = info.clone();
    redirected.address = fixture
        .endpoint
        .with_file_name("unrelated.sock")
        .to_str()
        .unwrap()
        .into();
    std::fs::write(&fixture.endpoint, serde_json::to_vec(&redirected).unwrap()).unwrap();
    assert_eq!(
        LocalClient::new(fixture.config.clone()).unwrap_err().code(),
        "INVALID_INPUT"
    );
}

#[cfg(unix)]
#[test]
fn unix_service_replaces_only_an_exact_legacy_descriptor() {
    let directory = tempfile::tempdir_in(std::fs::canonicalize("/tmp").unwrap()).unwrap();
    let parent = directory.path().to_owned();
    let fixture = Fixture::in_directory(directory, &parent);
    let service_id = Uuid::new_v4().to_string();
    let legacy_address = parent.join(format!(".mother-{service_id}.sock"));
    std::os::unix::net::SocketAddr::from_pathname(&legacy_address).unwrap();
    let mut descriptor = json!({
        "version":1, "serviceId":service_id, "address":legacy_address,
        "workspaceId":fixture.config.workspace_id, "generation":fixture.config.generation,
        "v1Available":false
    });
    descriptor["address"] = json!(parent.join("unrelated.sock"));
    let unrelated = serde_json::to_vec(&descriptor).unwrap();
    std::fs::write(&fixture.endpoint, &unrelated).unwrap();
    assert_eq!(
        LocalService::bind(&fixture.db, &fixture.endpoint)
            .unwrap_err()
            .code(),
        "INVALID_INPUT"
    );
    assert_eq!(std::fs::read(&fixture.endpoint).unwrap(), unrelated);

    descriptor["address"] = json!(legacy_address);
    std::fs::write(&fixture.endpoint, serde_json::to_vec(&descriptor).unwrap()).unwrap();
    let service = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap();
    assert_ne!(service.info().service_id, service_id);
    assert_ne!(service.info().address, legacy_address.to_str().unwrap());
    assert!(service.info().address.len() < legacy_address.as_os_str().len());
}

#[cfg(unix)]
#[test]
fn unix_service_rejects_an_overlong_address_before_creating_owner_state() {
    let fixture = fixture_with_private_parent_length(160);
    let before = std::fs::read_dir(fixture.endpoint.parent().unwrap())
        .unwrap()
        .count();
    let error = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap_err();
    assert_eq!(error.code(), "INVALID_INPUT");
    assert!(
        error
            .to_string()
            .contains("shorter owner-private directory")
    );
    assert!(!fixture.endpoint.exists());
    assert!(
        !fixture
            .db
            .with_added_extension("service-owner.lock")
            .exists()
    );
    assert_eq!(
        std::fs::read_dir(fixture.endpoint.parent().unwrap())
            .unwrap()
            .count(),
        before
    );
    let store = GardenStore::open(&fixture.db).expect("rejected bind must release the database");
    drop(store);
}

#[test]
#[ignore = "synthetic child process entry point"]
fn service_child() {
    let db = std::env::var_os("MOTHER_TEST_SERVICE_DB").expect("synthetic child database");
    let endpoint =
        std::env::var_os("MOTHER_TEST_SERVICE_ENDPOINT").expect("synthetic child endpoint");
    LocalService::bind(Path::new(&db), Path::new(&endpoint))
        .unwrap()
        .run()
        .unwrap();
}

#[test]
fn connections_check_each_private_config_without_recording_host_activity() {
    let fixture = Fixture::new();
    let _owner = fixture.start();
    let root = fixture.endpoint.parent().unwrap();
    let config = root.join("a.service.json");
    std::fs::write(&config, serde_json::to_vec(&fixture.config).unwrap()).unwrap();
    std::fs::write(root.join("not-a-credential.json"), b"{}").unwrap();
    std::fs::write(root.join("backup.service.json.old"), b"{}").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "connections"])
            .args(args)
            .output()
            .unwrap();
        let raw = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        for secret in [
            &fixture.config.token,
            &root.display().to_string(),
            "sensitive-name",
        ] {
            assert!(!raw.contains(secret) && !err.contains(secret));
        }
        let report: Value =
            serde_json::from_str(&raw).unwrap_or_else(|_| panic!("missing report: {err}"));
        (output.status.success(), report)
    };
    let args = ["--dir", root.to_str().unwrap()];
    let (ok, report) = run(&args);
    assert!(ok, "{report}");
    assert_eq!(report["total"], 1);
    assert_eq!(report["ready"], 1);
    let first = &report["connections"][0];
    assert_eq!(first["client"], "service-test");
    assert_eq!(first["probe"], "empty");
    assert_eq!(first["hostActivity"], json!({}));
    assert!(first["elapsedMs"].is_number());

    let bad = root.join("sensitive-name.service.json");
    std::fs::write(&bad, b"invalid data").unwrap();
    let (ok, report) = run(&args);
    assert!(!ok);
    assert_eq!(report["total"], 2);
    assert_eq!(report["ready"], 1);
    assert_eq!(report["connections"][1]["stage"], "configuration");
    assert_eq!(report["connections"][1]["error"], "INVALID_INPUT");
    assert_eq!(report["connections"][1]["slot"], 2);
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    assert_eq!(
        client.call("local_bridge_activity", &json!({})).unwrap(),
        json!({})
    );
    client
        .call("local_bridge_observe", &json!({"event":"too_large"}))
        .unwrap();
    let (ok, report) = run(&["--config", config.to_str().unwrap(), "--json"]);
    assert!(ok);
    assert_eq!(
        report["connections"][0]["hostActivity"]["lastRead"]["outcome"],
        "too_large"
    );
    assert!(
        report["connections"][0]["nextStep"]
            .as_str()
            .unwrap()
            .contains("smaller")
    );
    let other = root.join("other.service.json");
    let mut stale = fixture.config.clone();
    stale.generation = Uuid::new_v4().to_string();
    std::fs::write(&other, serde_json::to_vec(&stale).unwrap()).unwrap();
    let (ok, report) = run(&[
        "--config",
        other.to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
    ]);
    assert!(!ok);
    assert_eq!(report["ready"], 1);
    assert_eq!(report["total"], 2);
    assert_eq!(report["connections"][0]["stage"], "owner_connection");
    assert_eq!(report["connections"][0]["error"], "GENERATION_MISMATCH");
    assert_eq!(report["connections"][1]["stage"], "complete");

    // Never treat a second link to a private credential as an independent agent.
    std::fs::hard_link(&config, root.join("alias.service.json")).unwrap();
    let (ok, report) = run(&args);
    assert!(!ok);
    assert_eq!(report["connections"][0]["error"], "MIGRATION_FENCED");
    assert_eq!(report["connections"][1]["error"], "MIGRATION_FENCED");
    assert_eq!(report["ready"], 0);

    let (ok, report) = run(&["--config", config.to_str().unwrap()]);
    assert!(!ok);
    assert_eq!(report["connections"][0]["error"], "MIGRATION_FENCED");
}

#[cfg(unix)]
#[test]
fn explicit_read_only_config_need_not_live_in_the_runtime_directory() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let _owner = fixture.start();
    let clients = fixture.endpoint.with_file_name("clients");
    std::fs::create_dir(&clients).unwrap();
    std::fs::set_permissions(&clients, std::fs::Permissions::from_mode(0o750)).unwrap();
    let config = clients.join("host.service.json");
    serde_json::to_writer(
        mother::config::create_private_file(&config).unwrap(),
        &fixture.config,
    )
    .unwrap();
    assert!(mother::config::service_config_paths(&clients).is_err());
    let single = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["garden", "connection-check", "--config"])
        .arg(&config)
        .output()
        .unwrap();
    assert!(single.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&single.stdout).unwrap()["stage"],
        "complete"
    );
}

#[test]
fn two_real_clients_share_one_writer_and_durable_retry_survives_owner_restart() {
    let fixture = Fixture::new();
    let owner = fixture.start();
    assert!(
        LocalService::bind(&fixture.db, &fixture.endpoint).is_err(),
        "second owner must fail"
    );
    assert!(
        GardenStore::open(&fixture.db).is_err(),
        "service must retain its database handle"
    );
    let first = LocalClient::new(fixture.config.clone()).unwrap();
    let second = LocalClient::new(fixture.config.clone()).unwrap();
    let request = fixture.batch();
    let original = first.call("mother_garden_apply", &request).unwrap();
    assert_eq!(
        second.call("mother_garden_apply", &request).unwrap(),
        original
    );
    assert!(
        !std::fs::read_to_string(&fixture.endpoint)
            .unwrap()
            .contains(&fixture.config.token)
    );
    first
        .call_on_original_instance("mother_get_capabilities", &json!({}))
        .unwrap();
    drop(owner);
    let _owner = fixture.start();
    assert_eq!(
        first
            .call_on_original_instance("mother_get_capabilities", &json!({}))
            .unwrap_err()
            .code(),
        "OWNER_CHANGED"
    );
    assert_eq!(
        first.call("mother_garden_apply", &request).unwrap(),
        original
    );
    let mut changed = request;
    changed["items"][0]["draft"]["displayName"] = json!("changed");
    assert_eq!(
        second
            .call("mother_garden_apply", &changed)
            .unwrap_err()
            .code(),
        "OPERATION_REUSED"
    );
}

#[test]
fn service_checks_current_credential_workspace_generation_and_revoke_after_restart() {
    let fixture = Fixture::new();
    let owner = fixture.start();
    for (field, expected) in [
        ("token", "UNAUTHORIZED"),
        ("workspace", "WORKSPACE_MISMATCH"),
        ("generation", "GENERATION_MISMATCH"),
    ] {
        let mut config = fixture.config.clone();
        match field {
            "token" => config.token = "0".repeat(64),
            "workspace" => config.workspace_id = Uuid::new_v4().to_string(),
            _ => config.generation = Uuid::new_v4().to_string(),
        }
        assert_eq!(
            LocalClient::new(config).unwrap_err().code(),
            expected,
            "{field}"
        );
    }
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    for method in ["approve", "grant", "import", "restore", "shutdown"] {
        assert_eq!(
            client.call(method, &json!({})).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }
    drop(owner);
    let store = GardenStore::open(&fixture.db).unwrap();
    store.revoke(&fixture.config.client_id).unwrap();
    drop(store);
    // Start without waiting for credential readiness: the revoked client must stay revoked.
    let service = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap();
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let control = stopped.clone();
    let worker = thread::spawn(move || service.serve_until(control));
    assert_eq!(
        client
            .call("mother_get_capabilities", &json!({}))
            .unwrap_err()
            .code(),
        "UNAUTHORIZED"
    );
    stopped.store(true, std::sync::atomic::Ordering::Release);
    worker.join().unwrap().unwrap();
}

fn raw_connect(endpoint: &Path) -> interprocess::local_socket::Stream {
    use interprocess::local_socket::ConnectOptions;
    let info: Value = serde_json::from_slice(&std::fs::read(endpoint).unwrap()).unwrap();
    let address = info["address"].as_str().unwrap();
    #[cfg(windows)]
    let name = {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        address.to_ns_name::<GenericNamespaced>().unwrap()
    };
    #[cfg(unix)]
    let name = {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        address.to_fs_name::<GenericFilePath>().unwrap()
    };
    ConnectOptions::new().name(name).connect_sync().unwrap()
}

#[test]
fn incomplete_and_oversized_unauthenticated_peers_have_fixed_deadlines() {
    let fixture = Fixture::new();
    let _owner = fixture.start();
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    let mut peer = raw_connect(&fixture.endpoint);
    peer.write_all(&[0, 0]).unwrap();
    let started = Instant::now();
    client.call("mother_get_capabilities", &json!({})).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "partial unauthenticated peer blocked service"
    );
    drop(peer);
    let mut peer = raw_connect(&fixture.endpoint);
    peer.write_all(&(4_194_305_u32).to_be_bytes()).unwrap();
    let started = Instant::now();
    client.call("mother_get_capabilities", &json!({})).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "oversized unauthenticated peer blocked service"
    );
}

#[test]
fn v1_transport_reuses_native_contracts_and_preserves_independent_graph_authority() {
    let mut fixture = Fixture::new();
    let store = GardenStore::open(&fixture.db).unwrap();
    store
        .v1_initialize("Synthetic local service persona")
        .unwrap();
    let auth = store
        .v1_grant(
            "v1-client",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    fixture.config.client_id = auth.client_id.clone();
    fixture.config.token = auth.token.clone();
    let write = json!({"workspaceId":fixture.config.workspace_id,"generation":fixture.config.generation,
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"memory","title":"Synthetic IPC","content":"Local IPC carries synthetic context.",
            "status":"active","basis":"source"}});
    let expected = store
        .v1_call(&auth, "mother_write_record", write.clone())
        .unwrap();
    drop(store);
    let _owner = fixture.start();
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    let capabilities = client.call("mother_get_capabilities", &json!({})).unwrap();
    assert_eq!(capabilities["v1"]["available"], true);
    assert_eq!(capabilities["garden"]["available"], false);
    assert_eq!(capabilities["garden"]["availableTools"], json!([]));
    assert_eq!(
        client.call("mother_write_record", &write).unwrap(),
        expected
    );
    assert_eq!(
        client
            .call("mother_get_record", &json!({"id":expected["record"]["id"]}))
            .unwrap(),
        expected["record"]
    );
    let search = client
        .call(
            "mother_search_context",
            &json!({"query":"synthetic","mode":"literal"}),
        )
        .unwrap();
    assert_eq!(search["search"]["effectiveMode"], "literal");
    assert_eq!(search["records"][0]["id"], expected["record"]["id"]);
    assert_eq!(
        client
            .call("mother_garden_apply", &fixture.batch())
            .unwrap_err()
            .code(),
        "FORBIDDEN"
    );
    let mut wrong_generation = write;
    wrong_generation["generation"] = json!(Uuid::new_v4().to_string());
    wrong_generation["operationId"] = json!(Uuid::new_v4().to_string());
    assert_eq!(
        client
            .call("mother_write_record", &wrong_generation)
            .unwrap_err()
            .code(),
        "STALE_GENERATION"
    );
}

#[test]
fn a_stale_read_cursor_keeps_its_code_across_the_service() {
    let mut fixture = Fixture::new();
    let store = GardenStore::open(&fixture.db).unwrap();
    store
        .v1_initialize("Synthetic local service persona")
        .unwrap();
    let auth = store
        .v1_grant(
            "v1-client",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    fixture.config.client_id = auth.client_id.clone();
    fixture.config.token = auth.token.clone();
    drop(store);
    let _owner = fixture.start();
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    let write = |title: &str| {
        client
            .call(
                "mother_write_record",
                &json!({"workspaceId":fixture.config.workspace_id,"generation":fixture.config.generation,
                    "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
                    "record":{"kind":"memory","title":title,"content":"Synthetic cursor context.",
                        "status":"active","basis":"source"}}),
            )
            .unwrap();
    };
    write("Synthetic cursor one");
    write("Synthetic cursor two");
    let search = json!({"query":"synthetic cursor","mode":"literal","limit":1});
    let first = client.call("mother_search_context", &search).unwrap();
    let mut next = search;
    next["cursor"] = first["pagination"]["nextCursor"].clone();
    assert!(next["cursor"].is_string(), "{first}");
    write("Synthetic cursor three");

    // A read that must restart is not an uncertain write.
    let error = client.call("mother_search_context", &next).unwrap_err();
    assert_eq!(error.code(), "CURSOR_STALE");
}

#[test]
fn strict_service_config_redacts_secrets_and_never_follows_unrelated_descriptors() {
    let fixture = Fixture::new();
    assert!(!format!("{:?}", fixture.config).contains(&fixture.config.token));
    let mut encoded = serde_json::to_value(&fixture.config).unwrap();
    encoded["databasePath"] = json!(fixture.db);
    assert!(serde_json::from_value::<ServiceClientConfig>(encoded).is_err());
    let mut encoded = serde_json::to_value(&fixture.config).unwrap();
    encoded["backend"] = json!("garden_redb");
    let config: ServiceClientConfig = serde_json::from_value(encoded).unwrap();
    assert!(config.validate().is_err());
    std::fs::write(&fixture.endpoint, b"unrelated owner text").unwrap();
    assert!(LocalService::bind(&fixture.db, &fixture.endpoint).is_err());
    assert_eq!(
        std::fs::read(&fixture.endpoint).unwrap(),
        b"unrelated owner text"
    );
}

#[test]
fn a_hard_link_cannot_create_an_unfenced_database_endpoint() {
    let fixture = Fixture::new();
    let alias = fixture.db.with_file_name("alias.redb");
    std::fs::hard_link(&fixture.db, &alias).unwrap();
    assert_eq!(
        LocalService::bind(&alias, &fixture.endpoint)
            .unwrap_err()
            .code(),
        "MIGRATION_FENCED"
    );
    assert!(!fixture.endpoint.exists());
}

#[test]
fn running_owner_revocation_is_checked_on_the_next_request() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let fixture = Fixture::new();
    let service = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap();
    let stopped = AtomicBool::new(false);
    struct StopOnDrop<'a>(&'a AtomicBool);
    impl Drop for StopOnDrop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    thread::scope(|scope| {
        let worker = scope.spawn(|| service.serve(&stopped));
        let guard = StopOnDrop(&stopped);
        let client = LocalClient::new(fixture.config.clone()).unwrap();
        client.call("mother_get_capabilities", &json!({})).unwrap();
        service.store().revoke(&fixture.config.client_id).unwrap();
        assert_eq!(
            client
                .call("mother_get_capabilities", &json!({}))
                .unwrap_err()
                .code(),
            "UNAUTHORIZED"
        );
        drop(guard);
        worker.join().unwrap().unwrap();
    });
}

#[test]
fn redirected_fake_owner_never_receives_the_bearer_token() {
    fake_owner_attempt(BadProof::Invalid);
}

#[test]
fn replayed_owner_proof_cannot_authorize_a_fresh_client_challenge() {
    fake_owner_attempt(BadProof::PreviousChallenge);
}

#[test]
fn owner_proof_cannot_be_replayed_for_another_service_identity() {
    fake_owner_attempt(BadProof::OtherService);
}

enum BadProof {
    Invalid,
    PreviousChallenge,
    OtherService,
}

fn fake_owner_attempt(bad_proof: BadProof) {
    use interprocess::local_socket::{
        ListenerNonblockingMode, ListenerOptions, traits::Listener as _,
    };
    use std::io::Read;
    let fixture = Fixture::new();
    let service = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap();
    let info = service.info().clone();
    drop(service);
    #[cfg(windows)]
    let name = {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        info.address
            .as_str()
            .to_ns_name::<GenericNamespaced>()
            .unwrap()
    };
    #[cfg(unix)]
    let name = {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        info.address
            .as_str()
            .to_fs_name::<GenericFilePath>()
            .unwrap()
    };
    let listener = ListenerOptions::new()
        .name(name)
        .nonblocking(ListenerNonblockingMode::Both)
        .create_sync()
        .unwrap();
    std::fs::write(&fixture.endpoint, serde_json::to_vec(&info).unwrap()).unwrap();
    let database_path = fixture.db.clone();
    let client_id = fixture.config.client_id.clone();
    let fake = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut stream = loop {
            assert!(
                Instant::now() < deadline,
                "fake owner did not receive a connection"
            );
            match listener.accept() {
                Ok(stream) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2))
                }
                Err(error) => panic!("fake owner accept: {error}"),
            }
        };
        let mut captured = Vec::new();
        let mut buffer = [0; 8192];
        while Instant::now() < deadline {
            match stream.read(&mut buffer) {
                Ok(count) if count > 0 => {
                    captured.extend_from_slice(&buffer[..count]);
                    if captured.len() >= 4 {
                        let length = u32::from_be_bytes(captured[..4].try_into().unwrap()) as usize;
                        if captured.len() >= length + 4 {
                            break;
                        }
                    }
                }
                Ok(_) => thread::sleep(Duration::from_millis(2)),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2))
                }
                Err(_) => break,
            }
        }
        let invalid_mac = if !matches!(bad_proof, BadProof::Invalid) {
            let context = String::from_utf8(captured[4..].to_vec()).unwrap();
            let hello: Value = serde_json::from_str(&context).unwrap();
            let fresh = match bad_proof {
                BadProof::PreviousChallenge => hello["challenge"].as_str().unwrap(),
                _ => hello["serviceId"].as_str().unwrap(),
            };
            let previous_context = context.replace(fresh, &Uuid::new_v4().to_string());
            let store = GardenStore::open(&database_path).unwrap();
            store
                .local_service_proof(&client_id, previous_context.as_bytes())
                .unwrap()
        } else {
            [0_u8; 32]
        };
        let invalid =
            serde_json::to_vec(&json!({"status":"proof","version":1,"mac":invalid_mac})).unwrap();
        let _ = stream.write_all(&(invalid.len() as u32).to_be_bytes());
        let _ = stream.write_all(&invalid);
        let deadline = Instant::now() + Duration::from_millis(100);
        while Instant::now() < deadline {
            match stream.read(&mut buffer) {
                Ok(count) if count > 0 => captured.extend_from_slice(&buffer[..count]),
                _ => thread::sleep(Duration::from_millis(2)),
            }
        }
        #[cfg(windows)]
        {
            let interprocess::local_socket::Stream::NamedPipe(pipe) = &stream;
            pipe.inner().assume_flushed();
        }
        captured
    });
    let result = LocalClient::new(fixture.config.clone());
    let captured = fake.join().unwrap();
    assert!(
        !String::from_utf8_lossy(&captured).contains(&fixture.config.token),
        "fake owner received plaintext credential"
    );
    assert_eq!(result.unwrap_err().code(), "UNAUTHORIZED");
}

/// A protocol frame: a big-endian u32 length, then JSON bytes.
fn frame(value: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(value).unwrap();
    let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
    bytes.extend(body);
    bytes
}

/// A valid `Hello` for the running owner in `fixture`.
fn hello_for(fixture: &Fixture) -> Value {
    let info: Value = serde_json::from_slice(&std::fs::read(&fixture.endpoint).unwrap()).unwrap();
    json!({"version":1,"clientId":fixture.config.client_id,"challenge":Uuid::new_v4().to_string(),
        "serviceId":info["serviceId"],"workspaceId":info["workspaceId"],
        "generation":info["generation"],"address":info["address"]})
}

fn read_frame_raw(peer: &mut interprocess::local_socket::Stream) -> Value {
    use std::io::Read;
    let mut length = [0; 4];
    peer.read_exact(&mut length).unwrap();
    let mut body = vec![0; u32::from_be_bytes(length) as usize];
    peer.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn an_authenticated_client_that_stalls_does_not_block_another_client() {
    let fixture = Fixture::new();
    let _owner = fixture.start();
    // A raw peer completes Hello, reads the owner proof, then never sends its request.
    let mut peer = raw_connect(&fixture.endpoint);
    peer.write_all(&frame(&hello_for(&fixture))).unwrap();
    let proof = read_frame_raw(&mut peer);
    assert_eq!(proof["status"], "proof");
    // The stalled peer holds its connection until the 500 ms I/O deadline. Connecting,
    // checking the owner and making a call must all finish well inside that window.
    let started = Instant::now();
    let client = LocalClient::new(fixture.config.clone()).unwrap();
    client.call("mother_get_capabilities", &json!({})).unwrap();
    assert!(
        started.elapsed() < Duration::from_millis(400),
        "{:?}",
        started.elapsed()
    );
    drop(peer);
}

#[test]
fn an_owner_that_never_answers_the_proof_is_reported_busy_not_unauthorized() {
    use interprocess::local_socket::{
        ListenerNonblockingMode, ListenerOptions, traits::Listener as _,
    };
    let fixture = Fixture::new();
    let service = LocalService::bind(&fixture.db, &fixture.endpoint).unwrap();
    let info = service.info().clone();
    drop(service);
    #[cfg(windows)]
    let name = {
        use interprocess::local_socket::{GenericNamespaced, ToNsName};
        info.address
            .as_str()
            .to_ns_name::<GenericNamespaced>()
            .unwrap()
    };
    #[cfg(unix)]
    let name = {
        use interprocess::local_socket::{GenericFilePath, ToFsName};
        info.address
            .as_str()
            .to_fs_name::<GenericFilePath>()
            .unwrap()
    };
    let listener = ListenerOptions::new()
        .name(name)
        .nonblocking(ListenerNonblockingMode::Both)
        .create_sync()
        .unwrap();
    std::fs::write(&fixture.endpoint, serde_json::to_vec(&info).unwrap()).unwrap();
    // A silent owner: it accepts the connection and never answers.
    let silent = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match listener.accept() {
                Ok(stream) => {
                    thread::sleep(Duration::from_secs(3));
                    drop(stream);
                    return;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2))
                }
                Err(error) => panic!("silent owner accept: {error}"),
            }
        }
    });
    let error = LocalClient::new(fixture.config.clone()).unwrap_err();
    silent.join().unwrap();
    assert_eq!(error.code(), "OWNER_BUSY", "{error}");
}

#[test]
fn concurrent_writes_with_one_expected_revision_commit_exactly_once() {
    let fixture = Fixture::new();
    let _owner = fixture.start();
    let setup = LocalClient::new(fixture.config.clone()).unwrap();
    let created = setup.call("mother_garden_apply", &fixture.batch()).unwrap();
    let reference = created["receipt"]["results"][0]["reference"].clone();
    let updates: Vec<Value> = ["first", "second"]
        .into_iter()
        .map(|name| {
            let mut batch = fixture.batch();
            batch["items"][0]["mutation"] = json!("update");
            batch["items"][0]["expectedRevision"] = json!(1);
            batch["items"][0]["id"] = reference.clone();
            batch["items"][0]["draft"]["displayName"] = json!(name);
            batch
        })
        .collect();
    let barrier = std::sync::Barrier::new(2);
    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = updates
            .iter()
            .map(|update| {
                let client = LocalClient::new(fixture.config.clone()).unwrap();
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    client.call("mother_garden_apply", update)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    let failed = results.iter().find_map(|r| r.as_ref().err()).unwrap();
    assert_eq!(failed.code(), "CONFLICT", "{failed}");
}
