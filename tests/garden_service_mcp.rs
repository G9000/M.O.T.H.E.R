//! Real owner process and two stdio harness bridges; every store and key is synthetic.
use mother::{
    access::{AccessMode, ClientAccess},
    garden::{access::GardenAccess, store::GardenStore},
    service::ServiceClientConfig,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;
#[path = "garden_service_mcp/client_contract.rs"]
mod client_contract;
#[path = "garden_service_mcp/connector_recall.rs"]
mod connector_recall;
#[path = "support/mcp_discovery.rs"]
mod discovery;

fn browser_request(port: u16, method: &str, path: &str, token: &str, body: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(stream,"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let end = response
        .windows(4)
        .position(|part| part == b"\r\n\r\n")
        .unwrap();
    let status = std::str::from_utf8(&response[..end])
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, response.split_off(end + 4))
}

fn activity_time(value: &Value) -> chrono::DateTime<chrono::FixedOffset> {
    let time = chrono::DateTime::parse_from_rfc3339(value.as_str().unwrap()).unwrap();
    assert_eq!(time.offset().local_minus_utc(), 0);
    time
}

fn agent<'a>(overview: &'a Value, client_id: &str) -> &'a Value {
    overview["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["clientId"] == client_id)
        .unwrap()
}

fn explorer_session(endpoint: &Path) -> (u16, String) {
    let descriptor = mother::config::read_json(endpoint, 16_384).unwrap();
    let explorer_path = endpoint.with_added_extension(format!(
        "{}.explorer",
        descriptor["serviceId"].as_str().unwrap()
    ));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !explorer_path.exists() {
        assert!(Instant::now() < deadline, "live explorer startup timed out");
        thread::sleep(Duration::from_millis(10));
    }
    let explorer = mother::config::read_json(&explorer_path, 16_384).unwrap();
    let port = explorer["port"].as_u64().unwrap() as u16;
    let (status, body) = browser_request(
        port,
        "POST",
        "/api/session",
        explorer["token"].as_str().unwrap(),
        "",
    );
    assert_eq!(status, 200);
    let session: Value = serde_json::from_slice(&body).unwrap();
    (port, session["session"].as_str().unwrap().to_owned())
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_endpoint(owner: &mut Process, endpoint: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !endpoint.exists() {
        assert!(
            owner.0.try_wait().unwrap().is_none(),
            "owner exited before publishing local endpoint"
        );
        assert!(Instant::now() < deadline, "owner startup timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

struct Harness {
    _process: Process,
    input: ChildStdin,
    responses: mpsc::Receiver<Value>,
    next: u64,
    instructions: String,
}
impl Harness {
    fn new(config: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["mcp", "--config"])
            .arg(config)
            .env("MOTHER_HOME", config.parent().unwrap())
            .env(
                "MOTHER_MODEL_DIR",
                config.parent().unwrap().join("missing-model"),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (tx, responses) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                let Ok(value) = serde_json::from_str(&line) else {
                    break;
                };
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut harness = Self {
            _process: Process(child),
            input,
            responses,
            next: 0,
            instructions: String::new(),
        };
        let initialized=harness.rpc("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"synthetic-service-harness","version":"1"}}));
        assert!(initialized["result"]["serverInfo"]["name"].is_string());
        harness.instructions = initialized["result"]["instructions"]
            .as_str()
            .unwrap()
            .into();
        writeln!(
            harness.input,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        harness.input.flush().unwrap();
        harness
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        self.input.flush().unwrap();
        loop {
            let value = self
                .responses
                .recv_timeout(Duration::from_secs(10))
                .expect("bounded service MCP response");
            if value["id"] == id {
                return value;
            }
        }
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        let reply = self.rpc("tools/call", json!({"name":name,"arguments":args}));
        assert_ne!(reply["result"]["isError"], true, "{reply}");
        reply["result"]["structuredContent"].clone()
    }
}

#[test]
fn bridge_waits_for_a_late_owner_and_refreshes_its_catalog_after_restart() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let endpoint = dir.path().join("service.json");
    let config = dir.path().join("bridge.private.json");
    let workspace_id = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace_id, &generation).unwrap();
    let auth = store
        .grant(
            "late-owner",
            &["garden:read".into()],
            &ClientAccess::default(),
            &GardenAccess::All {},
        )
        .unwrap();
    drop(store);
    let credential = ServiceClientConfig {
        version: 3,
        backend: "garden_service".into(),
        endpoint_path: endpoint.clone(),
        workspace_id,
        generation,
        client_id: auth.client_id,
        token: auth.token,
        conversation_id: None,
    };
    serde_json::to_writer(
        mother::config::create_private_file(&config).unwrap(),
        &credential,
    )
    .unwrap();
    let start = || {
        Process(
            Command::new(env!("CARGO_BIN_EXE_mother"))
                .args(["garden", "service", "--db"])
                .arg(&db)
                .arg("--endpoint")
                .arg(&endpoint)
                .env("MOTHER_HOME", dir.path())
                .env("MOTHER_MODEL_DIR", dir.path().join("missing-model"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap(),
        )
    };
    let (mut bridge, owner) = thread::scope(|scope| {
        let bridge = scope.spawn(|| Harness::new(&config));
        thread::sleep(Duration::from_millis(350));
        let owner = start();
        (
            bridge.join().expect("the bridge must survive a late owner"),
            owner,
        )
    });
    let lists_context = |bridge: &mut Harness| {
        discovery::collect(|params| bridge.rpc("tools/list", params))
            .iter()
            .any(|tool| tool["name"] == "mother_get_context")
    };
    assert!(!lists_context(&mut bridge));
    assert!(!bridge.instructions.contains("## Details"));
    drop(owner);
    let unavailable = bridge.rpc(
        "tools/call",
        json!({"name":"mother_get_capabilities","arguments":{}}),
    );
    let error = &unavailable["result"]["structuredContent"]["error"];
    assert_eq!(error["code"], "STORE_UNAVAILABLE");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Retry this read")
    );
    let store = GardenStore::open(&db).unwrap();
    store.v1_initialize("Synthetic persona").unwrap();
    drop(store);
    let _owner = start();
    let deadline = Instant::now() + Duration::from_secs(10);
    while mother::service::LocalClient::new(credential.clone()).is_err() {
        assert!(Instant::now() < deadline, "replacement owner did not start");
        thread::sleep(Duration::from_millis(20));
    }
    let capabilities = bridge.call("mother_get_capabilities", json!({}));
    assert_eq!(capabilities["v1"]["available"], true);
    assert!(lists_context(&mut bridge), "stale bridge catalog");
}

#[test]
fn two_stdio_harnesses_share_one_local_owner_and_reconcile_the_same_write() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let ws = uuid::Uuid::new_v4().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &ws, &generation).unwrap();
    store.v1_initialize("Synthetic owner persona").unwrap();
    let direct = dir.path().join("direct.private.json");
    let other_direct = dir.path().join("attachment.private.json");
    store
        .v1_grant_to_file_with_access(
            "synthetic-client",
            &["read".into(), "memory:write".into(), "garden:read".into()],
            &direct,
            &db,
            &ClientAccess::default(),
            Some(&GardenAccess::All {}),
        )
        .unwrap();
    store
        .v1_grant_to_file_with_access(
            "attachment-client",
            &["read".into(), "media:attach".into()],
            &other_direct,
            &db,
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    drop(store);
    let endpoint = dir.path().join("service.json");
    let mut owner = Process(
        Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "service", "--db"])
            .arg(&db)
            .arg("--endpoint")
            .arg(&endpoint)
            .arg("--explore")
            .env("MOTHER_HOME", dir.path())
            .env("MOTHER_MODEL_DIR", dir.path().join("missing-model"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    wait_for_endpoint(&mut owner, &endpoint);
    let configure = |direct: &Path, config: &Path| {
        let configured = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "service-config", "--config"])
            .arg(direct)
            .arg("--endpoint")
            .arg(&endpoint)
            .arg("--out")
            .arg(config)
            .env("MOTHER_HOME", dir.path())
            .output()
            .unwrap();
        assert!(
            configured.status.success(),
            "{}",
            String::from_utf8_lossy(&configured.stderr)
        );
        let secret: Value = serde_json::from_slice(&std::fs::read(config).unwrap()).unwrap();
        assert_eq!(secret["backend"], "garden_service");
        assert!(
            !String::from_utf8_lossy(&configured.stdout)
                .contains(secret["token"].as_str().unwrap())
        );
    };
    let config = dir.path().join("service.private.json");
    let other_config = dir.path().join("attachment.service.json");
    configure(&direct, &config);
    configure(&other_direct, &other_config);
    let (port, session) = explorer_session(&endpoint);
    let bearer = session.as_str();
    assert_eq!(browser_request(port, "GET", "/api/trust", "", "").0, 401);
    let trust = || -> Value {
        let (status, body) = browser_request(port, "GET", "/api/trust", bearer, "");
        assert_eq!(status, 200);
        serde_json::from_slice(&body).unwrap()
    };
    let initial_trust = trust();
    assert_eq!(initial_trust["build"]["version"], env!("CARGO_PKG_VERSION"));
    let revision = env!("MOTHER_BUILD_REVISION");
    assert_eq!(
        initial_trust["build"].get("revision"),
        Some(&json!(Some(revision).filter(|value| !value.is_empty())))
    );
    let mut binary = std::fs::File::open(env!("CARGO_BIN_EXE_mother")).unwrap();
    let mut digest = Sha256::new();
    std::io::copy(&mut binary, &mut digest).unwrap();
    assert_eq!(
        initial_trust["build"]["binarySha256"],
        format!("{:x}", digest.finalize())
    );
    let observed_since = activity_time(&initial_trust["observedSince"]);
    for client in ["synthetic-client", "attachment-client"] {
        let row = agent(&initial_trust, client);
        assert_eq!(row.get("lastHostRequestAt"), Some(&Value::Null));
        assert_eq!(row.get("lastRecordReadAt"), Some(&Value::Null));
    }
    let connection_check = |path: &Path| {
        let result = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "connection-check", "--config"])
            .arg(path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let initial = connection_check(&config);
    assert_eq!(initial["probe"], "empty");
    assert_eq!(initial["relationships"]["state"], "enabled_not_queried");
    assert_eq!(initial["memoryUpdates"]["state"], "no_matches");
    assert_eq!(initial["memoryUpdates"]["capture"]["state"], "unknown");
    assert!(initial["indexing"]["state"].is_string());
    assert_eq!(initial["hostActivity"], json!({}));
    assert_eq!(
        agent(&trust(), "synthetic-client")["lastHostRequestAt"],
        Value::Null
    );
    let mut first = Harness::new(&config);
    let mut second = Harness::new(&config);
    let tools = discovery::collect(|params| first.rpc("tools/list", params));
    assert!(first.instructions.contains("## Details"));
    for name in ["mother_propose_memory", "mother_write_record"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        assert!(tool["description"].as_str().unwrap().contains("- When:"));
    }
    assert_eq!(tools.len(), 39);
    assert!(
        !tools
            .iter()
            .any(|t| t["name"] == "mother_prepare_relationship")
    );
    for name in [
        "mother_list_tags",
        "mother_search_tags",
        "mother_extract_memories",
        "mother_recall_memories",
        "mother_reflect",
        "mother_query",
    ] {
        assert!(
            tools
                .iter()
                .any(|t| t["name"] == name && t["annotations"]["readOnlyHint"] == true)
        );
    }
    assert!(connection_check(&config)["hostActivity"]["lastHostRequestAt"].is_string());
    let after_discovery = trust();
    let row = agent(&after_discovery, "synthetic-client");
    let discovered_at = activity_time(&row["lastHostRequestAt"]);
    assert!(discovered_at >= observed_since);
    assert_eq!(row["lastRecordReadAt"], Value::Null);
    let legacy: Value = serde_json::from_str(include_str!("../contracts/mcp-tools.json")).unwrap();
    for expected in legacy.as_array().unwrap() {
        let actual = tools
            .iter()
            .find(|tool| tool["name"] == expected["name"])
            .unwrap();
        let mut schema = actual["inputSchema"].clone();
        schema.as_object_mut().unwrap().remove("$schema");
        let mut expected_schema = expected["inputSchema"].clone();
        expected_schema.as_object_mut().unwrap().remove("$schema");
        assert_eq!(schema, expected_schema);
    }
    let request = json!({"workspaceId":ws,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"IPC continuity","tags":["IPC"],"content":"Synthetic selected memory","status":"active","basis":"owner_statement"}});
    let receipt = first.call("mother_write_record", request.clone());
    assert_eq!(second.call("mother_write_record", request), receipt);
    assert_eq!(
        second.call("mother_list_tags", json!({}))["tags"][0]["tag"],
        "ipc"
    );
    let missing = first.rpc(
        "tools/call",
        json!({"name":"mother_get_record","arguments":{"id":uuid::Uuid::new_v4().to_string()}}),
    );
    assert_eq!(missing["result"]["isError"], true);
    let record_id = receipt["record"]["id"].as_str().unwrap();
    let record_path = format!("/api/garden/records/{record_id}");
    assert_eq!(
        browser_request(port, "GET", &record_path, bearer, "").0,
        200
    );
    assert_eq!(
        agent(&trust(), "synthetic-client")["lastRecordReadAt"],
        Value::Null
    );
    assert_eq!(
        second.call("mother_get_record", json!({"id":receipt["record"]["id"]})),
        receipt["record"]
    );
    let after_read = trust();
    let row = agent(&after_read, "synthetic-client");
    let read_at = activity_time(&row["lastRecordReadAt"]);
    assert!(read_at >= discovered_at);
    assert!(activity_time(&row["lastHostRequestAt"]) >= read_at);
    assert_eq!(after_read["observedSince"], initial_trust["observedSince"]);
    let queried = second.call(
        "mother_query",
        json!({"question":"What did I select for IPC continuity?","mode":"literal"}),
    );
    assert_eq!(queried["records"][0]["id"], record_id, "{queried}");
    let hints = second.call(
        "mother_reflect",
        json!({"topic":"#ipc","focus":"reflection"}),
    );
    assert_eq!(hints["items"][0]["sources"][0]["id"], record_id);
    assert_eq!(hints["items"][0]["sources"][0]["revision"], 1);
    assert_eq!(
        connection_check(&config)["hostActivity"]["lastRead"]["outcome"],
        "record"
    );
    assert_eq!(
        agent(&after_read, "attachment-client"),
        agent(&initial_trust, "attachment-client")
    );
    let trust_json = after_read.to_string();
    let config_json = mother::config::read_json(&config, 16_384).unwrap();
    for private in [
        config_json["token"].as_str().unwrap(),
        bearer,
        record_id,
        "IPC continuity",
        "Synthetic selected memory",
    ] {
        assert!(!trust_json.contains(private));
    }
    assert_eq!(
        second.call("mother_get_context", json!({}))["inventory"]["totalRecords"],
        1
    );
    use mother::service::attachment::{CHUNK, PREPARE, STATUS, SUBMIT, UPLOAD};
    assert_eq!(
        second.call("mother_project_resume", json!({"project":"IPC continuity"}))["changes"][0]["current"]
            ["id"],
        receipt["record"]["id"]
    );
    let report = connection_check(&config);
    assert_eq!(report["hostActivity"]["lastRead"]["outcome"], "record");
    assert!(report["hostActivity"]["lastRecordReadAt"].is_string());
    assert_eq!(connection_check(&other_config)["hostActivity"], json!({}));
    assert!(tools.iter().all(|tool| tool["name"] != PREPARE));
    let mut transfer = Harness::new(&other_config);
    let catalog = discovery::collect(|params| transfer.rpc("tools/list", params));
    let expected: Value =
        serde_json::from_str(include_str!("../contracts/media-attachment-tools.json")).unwrap();
    for entry in expected.as_array().unwrap() {
        let actual = catalog
            .iter()
            .find(|tool| tool["name"] == entry["name"])
            .unwrap();
        assert_eq!(actual["inputSchema"], entry["inputSchema"]);
    }
    let host_file: Value =
        serde_json::from_str(include_str!("../contracts/media-host-file-tools.json")).unwrap();
    let import = catalog
        .iter()
        .find(|tool| tool["name"] == host_file[0]["name"])
        .unwrap();
    assert_eq!(import["inputSchema"], host_file[0]["inputSchema"]);
    assert_eq!(import["_meta"]["openai/fileParams"], json!(["file"]));
    assert_eq!(catalog.len(), 38);
    let mut bytes = include_bytes!("fixtures/attachment-sample.mp4").to_vec();
    let size = CHUNK + 1024;
    bytes.extend_from_slice(&((size - bytes.len()) as u32).to_be_bytes());
    bytes.extend_from_slice(b"free");
    bytes.resize(size, 0);
    let operation = uuid::Uuid::new_v4().to_string();
    let target = transfer.call("mother_get_record", json!({"id":receipt["record"]["id"]}));
    let input = json!({"operationId":operation,"memoryId":target["id"],"expectedRevision":target["revision"],
        "file":{"fileName":"fixture.mp4","sizeBytes":bytes.len(),"sha256":format!("{:x}",Sha256::digest(&bytes))}});
    let denied = second.rpc("tools/call", json!({"name":PREPARE,"arguments":input}));
    assert_eq!(denied["result"]["isError"], true);
    let prepared = transfer.call(PREPARE, input.clone());
    let token = prepared["transferToken"].clone();
    let first_chunk = json!({"operationId":operation,"transferToken":token,"offset":0,"contentBase64":base64::encode(&bytes[..CHUNK])});
    assert_eq!(transfer.call(UPLOAD, first_chunk)["receivedBytes"], CHUNK);
    drop(transfer);
    let mut transfer = Harness::new(&other_config);
    let query = json!({"operationId":operation});
    assert_eq!(transfer.call(STATUS, query.clone())["receivedBytes"], CHUNK);
    assert_eq!(transfer.call(PREPARE, input)["transferToken"], token);
    transfer.call(UPLOAD,json!({"operationId":operation,"transferToken":token,"offset":CHUNK,"contentBase64":base64::encode(&bytes[CHUNK..])}));
    let staged = transfer.call(
        SUBMIT,
        json!({"operationId":operation,"transferToken":token}),
    );
    assert_eq!(staged["status"], "pending_owner_review");
    let denied = transfer.rpc(
        "tools/call",
        json!({"name":"local_media_finish_review","arguments":query}),
    );
    assert!(denied["error"].is_object());
    let approval =
        json!({"action":"approve","operationId":operation,"reviewId":staged["originalReviewId"]});
    let (status, approved) = browser_request(
        port,
        "POST",
        "/api/attachments",
        bearer,
        &approval.to_string(),
    );
    assert_eq!(status, 200);
    let approved: Value = serde_json::from_slice(&approved).unwrap();
    assert_eq!(approved["verification"]["verified"], true);
    assert_eq!(approved["verification"]["link"]["memoryId"], target["id"]);
    assert_eq!(transfer.call(STATUS, query.clone()), approved);
    let media_path = format!(
        "/api/media/{}",
        approved["verification"]["sha256"].as_str().unwrap()
    );
    let reading = first.call(
        "mother_get_record",
        json!({"id":target["id"],"includeLifecycle":true}),
    );
    let archive = json!({"workspaceId":ws,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
        "id":target["id"],"expectedRevision":target["revision"],
        "expectedCurationRevision":reading["lifecycle"]["curationRevision"],"reason":"Keep the original video"});
    assert_eq!(
        transfer.rpc(
            "tools/call",
            json!({"name":"mother_archive_memory","arguments":archive})
        )["result"]["isError"],
        true
    );
    let archived = first.call("mother_archive_memory", archive.clone());
    assert_eq!(second.call("mother_archive_memory", archive), archived);
    assert_eq!(
        second.call("mother_list_archived_memories", json!({}))["records"][0]["id"],
        target["id"]
    );
    assert_eq!(
        second.call("mother_list_tags", json!({}))["tags"],
        json!([])
    );
    assert_eq!(transfer.call(STATUS, query.clone()), approved);
    assert_eq!(
        browser_request(port, "GET", &media_path, bearer, ""),
        (200, bytes.clone())
    );
    let (status, body) = browser_request(port, "GET", &record_path, bearer, "");
    assert_eq!(status, 200);
    let info: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(info["lifecycle"]["state"], "archived");
    let (status, media) = browser_request(port, "GET", "/api/media", bearer, "");
    assert_eq!(status, 200);
    let listing: Value = serde_json::from_slice(&media).unwrap();
    assert_eq!(
        listing["images"][0]["sha256"],
        approved["verification"]["sha256"]
    );
    assert_eq!(
        listing["images"][0]["memoryLinks"][0]["memoryId"],
        target["id"]
    );
    let restore = json!({"workspaceId":ws,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
        "recordId":target["id"],"expectedRecordRevision":target["revision"],
        "expectedCurationRevision":info["curation"]["revision"],"action":"restore"}).to_string();
    let owner_restore = || browser_request(port, "POST", "/api/garden/curation", bearer, &restore);
    let result = owner_restore();
    assert_eq!(result.0, 200);
    assert_eq!(owner_restore(), result);
    let restored: Value = serde_json::from_slice(&result.1).unwrap();
    assert_eq!(restored["saved"], true);
    assert_eq!(restored["lifecycle"]["items"][0]["state"], "active");
    assert_eq!(
        second.call("mother_get_record", json!({"id":target["id"]})),
        target
    );
    assert_eq!(transfer.call(STATUS, query.clone()), approved);
    assert_eq!(
        browser_request(port, "GET", &media_path, bearer, ""),
        (200, bytes)
    );
    assert_gardening_via_service(&mut first, &mut second, port, bearer, &ws, &generation);
    drop(transfer);
    drop(first);
    drop(second);
    drop(owner);
    let mut direct_host = Harness::new(&other_direct);
    let listed = discovery::collect(|params| direct_host.rpc("tools/list", params));
    assert!(listed.iter().any(|tool| tool["name"] == PREPARE));
    assert_eq!(direct_host.call(STATUS, query), approved);
    drop(direct_host);
    let reopened = GardenStore::open(&db).unwrap();
    assert!(reopened.v1_initialized().unwrap());
    assert!(!dir.path().join("context.sqlite").exists());
}

#[test]
fn owner_recall_preview_matches_the_restricted_harness_without_refreshing_it() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let endpoint = dir.path().join("owner.json");
    let workspace_id = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace_id, &generation).unwrap();
    store.v1_initialize("Synthetic private persona").unwrap();
    let writer = store
        .v1_grant(
            "preview-fixture-writer",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let memory = |label: &str| {
        let record = store
            .v1_call(&writer, "mother_write_record", json!({
                "workspaceId": workspace_id, "generation": generation,
                "expectedRevision": 0, "operationId": Uuid::new_v4().to_string(),
                "record": {"kind": "memory", "status": "active", "basis": "owner_statement",
                    "title": format!("Synthetic preview fixture {label}"), "content": format!("Synthetic content for {label}.")}
            }))
            .unwrap();
        let id = record["record"]["id"].as_str().unwrap().to_owned();
        store
            .v1_call(&writer, "mother_pin_record", json!({"id":id,"pinned":true}))
            .unwrap();
        id
    };
    let work = memory("work");
    let personal = memory("personal");
    let keepsake = memory("keepsake");
    let private = memory("outside grant");
    store.set_keepsake(&keepsake, true).unwrap();
    let reader = store
        .v1_grant(
            "preview-fixture-reader",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("synthetic-subject".into()),
                records: vec![work.clone(), personal.clone(), keepsake.clone()],
            },
            None,
        )
        .unwrap();
    let proposal_only = store
        .v1_grant(
            "preview-fixture-proposer",
            &["context:propose".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    drop(store);

    let policy = dir.path().join("recall.private.json");
    serde_json::to_writer(
        mother::config::create_private_file(&policy).unwrap(),
        &json!({"version":1,"workspaceId":workspace_id,"profiles":[
            {"name":"work","pins":[work,keepsake,private]},
            {"name":"personal","pins":[personal,keepsake,private]}
        ]}),
    )
    .unwrap();
    let config = dir.path().join("reader.private.json");
    serde_json::to_writer(
        mother::config::create_private_file(&config).unwrap(),
        &ServiceClientConfig {
            version: 3,
            backend: "garden_service".into(),
            endpoint_path: endpoint.clone(),
            workspace_id,
            generation,
            client_id: reader.client_id.clone(),
            token: reader.token,
            conversation_id: None,
        },
    )
    .unwrap();
    let mut owner = Process(
        Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "service", "--db"])
            .arg(&db)
            .arg("--endpoint")
            .arg(&endpoint)
            .arg("--recall-profiles")
            .arg(&policy)
            .arg("--explore")
            .env("MOTHER_HOME", dir.path())
            .env("MOTHER_MODEL_DIR", dir.path().join("missing-model"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    wait_for_endpoint(&mut owner, &endpoint);
    let (port, session) = explorer_session(&endpoint);
    let request = |method, bearer, body: &Value| {
        browser_request(port, method, "/api/trust", bearer, &body.to_string())
    };
    let ok = |(status, body): (u16, Vec<u8>)| -> Value {
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    };
    let overview = || ok(browser_request(port, "GET", "/api/trust", &session, ""));
    let recall = || agent(&overview(), &reader.client_id)["recall"].clone();
    let query = "Synthetic preview fixture";
    let args = json!({"action":"previewRecall","clientId":reader.client_id,"query":query});
    let preview = |args: &Value| ok(request("POST", &session, args));
    let sample = |profile: Value| {
        let mut args = args.clone();
        args["profile"] = profile;
        preview(&args)
    };
    assert_eq!(request("POST", "", &args).0, 401);
    assert_eq!(overview()["recallProfiles"], json!(["personal", "work"]));
    assert_eq!(
        agent(&overview(), &proposal_only.client_id)["recall"]["scope"],
        "unavailable"
    );
    let mut denied = args.clone();
    denied["clientId"] = json!(proposal_only.client_id);
    let (status, body) = request("POST", &session, &denied);
    assert_eq!(status, 403);
    let denied: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(denied["code"], "FORBIDDEN");
    assert!(denied.get("context").is_none());
    let initial = recall();
    assert_eq!(initial["scope"], "shared");
    assert_eq!(initial.get("selectedProfile"), Some(&Value::Null));
    assert_eq!(initial.get("lastSuccessfulRefreshAt"), Some(&Value::Null));
    let unprofiled = preview(&args);
    assert_eq!(unprofiled["recall"], initial);
    assert_eq!(unprofiled["context"]["inventory"]["totalRecords"], 2);
    assert_eq!(recall(), initial);

    let mut bridge = Harness::new(&config);
    let actual = |bridge: &mut Harness, profile: &str| {
        bridge.call(
            "mother_get_context",
            json!({"query":query,"profile":profile}),
        )
    };
    let compare = |sample: &Value, actual: &Value, profile: &str, expected: &str| {
        let context = &sample["context"];
        for field in ["access", "inventory", "records", "pinned", "pinnedSummary"] {
            assert_eq!(
                context[field], actual[field],
                "mismatch for {profile} {field}"
            );
        }
        assert_eq!(context["selection"]["profile"], profile);
        assert_eq!(context["selection"]["scope"], "profiled_granted_records");
        assert_eq!(context["records"].as_array().unwrap().len(), 1);
        assert_eq!(context["records"][0]["id"], expected);
        assert_eq!(context["pinned"].as_array().unwrap().len(), 1);
        assert_eq!(context["pinned"][0]["id"], expected);
        assert!(context.get("persona").is_none());
        let json = sample.to_string();
        assert!(!json.contains(&private));
        assert!(!json.contains(&keepsake));
    };
    let work_context = actual(&mut bridge, "work");
    let after_work = recall();
    assert_eq!(after_work["selectedProfile"], "work");
    let work_time = activity_time(&after_work["lastSuccessfulRefreshAt"]);
    compare(&preview(&args), &work_context, "work", &work);

    let personal_sample = sample(json!("personal"));
    assert_eq!(personal_sample["recall"], after_work);
    assert_eq!(recall(), after_work);
    let personal_context = actual(&mut bridge, "personal");
    compare(&personal_sample, &personal_context, "personal", &personal);
    let after_personal = recall();
    assert_eq!(after_personal["selectedProfile"], "personal");
    assert!(activity_time(&after_personal["lastSuccessfulRefreshAt"]) >= work_time);

    let failed = bridge.rpc(
        "tools/call",
        json!({"name":"mother_get_context","arguments":{"profile":"missing"}}),
    );
    assert_eq!(failed["result"]["isError"], true);
    assert_eq!(
        failed["result"]["structuredContent"]["error"]["code"],
        "RECALL_PROFILE_UNAVAILABLE"
    );
    let mut invalid = args.clone();
    invalid["profile"] = json!("missing");
    let (status, body) = request("POST", &session, &invalid);
    assert!((400..500).contains(&status));
    let error: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(error["code"], "RECALL_PROFILE_UNAVAILABLE");
    assert!(error.get("context").is_none());
    assert_eq!(recall(), after_personal);
    compare(&preview(&args), &personal_context, "personal", &personal);
    let mut no_match = args.clone();
    no_match["query"] = json!("No matching synthetic phrase");
    let no_match = preview(&no_match);
    assert_eq!(no_match["context"]["records"], json!([]));
    assert_eq!(no_match["recall"], after_personal);
    let unprofiled = sample(Value::Null);
    assert_eq!(unprofiled["recall"], after_personal);
    assert_eq!(unprofiled["context"]["inventory"]["totalRecords"], 2);
    assert!(unprofiled["context"]["selection"].get("profile").is_none());
    assert_eq!(recall(), after_personal);
    let actual_unprofiled = bridge.call("mother_get_context", json!({"query":query}));
    assert_eq!(
        unprofiled["context"]["records"],
        actual_unprofiled["records"]
    );
    let after_unprofiled = recall();
    assert_eq!(after_unprofiled["selectedProfile"], Value::Null);
    assert!(
        activity_time(&after_unprofiled["lastSuccessfulRefreshAt"])
            >= activity_time(&after_personal["lastSuccessfulRefreshAt"])
    );
}

#[test]
fn recall_tickets_keep_aliases_reasons_keepsakes_and_host_visits_across_restart() {
    let mut fixture = tempfile::Builder::new();
    fixture.prefix("g-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fixture.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let dir = fixture
        .tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap())
        .unwrap();
    let db = dir.path().join("recall.redb");
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace, &generation).unwrap();
    store
        .v1_initialize("Synthetic recall acceptance persona")
        .unwrap();
    let scopes = [
        "read",
        "memory:write",
        "decision:write",
        "task:write",
        "checkpoint:write",
    ]
    .map(String::from);
    let seed = store
        .v1_grant("seed-writer", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let write = |record| {
        store
            .v1_call(
                &seed,
                "mother_write_record",
                json!({
        "workspaceId":workspace,"generation":generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":0,"record":record}),
            )
            .unwrap()["record"]
            .clone()
    };
    let memory = write(
        json!({"kind":"memory","title":"Hearth lantern rehearsal","content":"We carried copper lanterns through the cedar corridor.","status":"active","basis":"source"}),
    );
    let decision = write(
        json!({"kind":"decision","title":"Hearth delivery decision","content":"Use the local package.","status":"confirmed"}),
    );
    let checkpoint = write(
        json!({"kind":"checkpoint","title":"Hearth progress","content":"Package ready.","status":"active","nextStep":"Inspect the parcel."}),
    );
    let task = write(
        json!({"kind":"task","title":"Hearth parcel inspection","content":"Inspect the package.","status":"blocked"}),
    );
    let hidden = write(
        json!({"kind":"memory","title":"Hearth private keepsake","content":"Violet keepsake rehearsal.","status":"active","basis":"owner_statement"}),
    );
    let unrelated = write(
        json!({"kind":"memory","title":"Paperweight inventory","content":"The blue paperweight stayed on the desk.","status":"active","basis":"source"}),
    );
    let letter = write(
        json!({"kind":"memory","title":"Witness account","content":"The lamps were lit.","status":"active","basis":"source","references":[memory["id"]]}),
    );
    let image=base64::decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/6e8AAAAASUVORK5CYII=").unwrap();
    std::fs::write(dir.path().join("pixel.png"), image).unwrap();
    let plan = store
        .plan_attachment(
            dir.path(),
            "pixel.png",
            memory["id"].as_str().unwrap(),
            None,
            false,
        )
        .unwrap();
    store
        .apply_attachment(dir.path(), &plan, &plan.operation_id)
        .unwrap();
    for record in [&memory, &hidden] {
        store
            .v1_call(
                &seed,
                "mother_pin_record",
                json!({"id":record["id"],"pinned":true}),
            )
            .unwrap();
    }
    store
        .set_keepsake(hidden["id"].as_str().unwrap(), true)
        .unwrap();
    store.project_alias("Ember", "Hearth", false).unwrap();
    let writer_direct = dir.path().join("writer.native.json");
    store
        .v1_grant_to_file_with_access(
            "transport-writer",
            &scopes,
            &writer_direct,
            &db,
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let readers = [
        dir.path().join("first.native.json"),
        dir.path().join("second.native.json"),
        dir.path().join("restricted.native.json"),
    ];
    for (index, path) in readers.iter().enumerate() {
        let access = if index == 2 {
            ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("restricted-reader".into()),
                records: vec![unrelated["id"].as_str().unwrap().into()],
            }
        } else {
            ClientAccess::default()
        };
        let scopes = if index == 0 {
            ["read", "garden:read", "media:meta"]
                .map(String::from)
                .to_vec()
        } else {
            vec!["read".into()]
        };
        let graph = (index == 0).then_some(GardenAccess::All {});
        store
            .v1_grant_to_file_with_access(
                &format!("reader-{index}"),
                &scopes,
                path,
                &db,
                &access,
                graph.as_ref(),
            )
            .unwrap();
    }
    drop(store);
    let endpoint = dir.path().join("service.json");
    let start = || {
        Process(
            Command::new(env!("CARGO_BIN_EXE_mother"))
                .args(["garden", "service", "--db"])
                .arg(&db)
                .arg("--endpoint")
                .arg(&endpoint)
                .env("MOTHER_HOME", dir.path())
                .env("MOTHER_MODEL_DIR", dir.path().join("missing-model"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap(),
        )
    };
    let mut owner = start();
    wait_for_endpoint(&mut owner, &endpoint);
    let configure = |direct: &Path, index| {
        let output = dir.path().join(format!("client-{index}.service.json"));
        let result = Command::new(env!("CARGO_BIN_EXE_mother"))
            .args(["garden", "service-config", "--config"])
            .arg(direct)
            .arg("--endpoint")
            .arg(&endpoint)
            .arg("--out")
            .arg(&output)
            .env("MOTHER_HOME", dir.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        output
    };
    let configs: Vec<_> = readers
        .iter()
        .enumerate()
        .map(|(i, p)| configure(p, i))
        .collect();
    let writer_config = configure(&writer_direct, 3);
    let mut first = Harness::new(&configs[0]);
    let mut second = Harness::new(&configs[1]);
    let mut restricted = Harness::new(&configs[2]);
    let mut writer = Harness::new(&writer_config);
    let preview = first.call(
        "mother_extract_memories",
        json!({"originals":[{"speaker":"user","text":"I prefer jasmine tea."}]}),
    );
    assert_eq!(preview["suggestions"][0]["memorySpace"], "preference");
    let media = first.call(
        "mother_recall_memories",
        json!({"space":"media","mediaType":"image"}),
    );
    assert_eq!(media["records"][0]["photos"][0]["sha256"], plan.sha256);
    let denied_media = second.call("mother_recall_memories", json!({"space":"media"}));
    assert_eq!(denied_media["mediaCoverage"], "unavailable");
    assert_eq!(denied_media["records"], json!([]));
    let resume = |h: &mut Harness, project: &str| {
        h.call("mother_project_resume", json!({"project":project}))
    };
    let ack = |h: &mut Harness, project: &str, page: &Value| {
        let seen: Vec<_> = page["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|change| change["seen"].clone())
            .collect();
        h.call(
            "mother_mark_project_seen",
            json!({"workspaceId":workspace,"generation":generation,"project":project,"seen":seen}),
        )
    };
    let initial = resume(&mut first, "Hearth");
    assert_eq!(initial["project"], "ember");
    assert_eq!(initial["matchingRecords"], 4);
    assert_eq!(initial["confirmedDecision"]["id"], decision["id"]);
    assert_eq!(initial["checkpoint"]["id"], checkpoint["id"]);
    assert_eq!(initial["checkpoint"]["nextStep"], "Inspect the parcel.");
    assert_eq!(initial["openTask"]["id"], task["id"]);
    ack(&mut first, "Hearth", &initial);
    let next = resume(&mut first, "Hearth");
    ack(&mut first, "Hearth", &next);
    assert_eq!(resume(&mut first, "Ember")["changes"], json!([]));
    assert_eq!(resume(&mut first, "Paperweight")["hasPreviousVisit"], false);
    assert_eq!(resume(&mut first, "Paperweight")["matchingRecords"], 1);
    assert_eq!(resume(&mut second, "Ember")["hasPreviousVisit"], false);
    let context = first.call("mother_get_context", json!({"order":"recent"}));
    assert!(!context.to_string().contains(hidden["id"].as_str().unwrap()));
    let pin = context["pinned"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == memory["id"])
        .unwrap();
    assert_eq!(pin["recallReason"], "pinned");
    assert_eq!(
        first.call("mother_get_record", json!({"id":pin["id"]})),
        memory
    );
    let literal = first.call(
        "mother_search_context",
        json!({"query":"copper lanterns","mode":"literal"}),
    );
    let hit = literal["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == memory["id"])
        .unwrap();
    assert_eq!(hit["recallReason"]["lexical"], "query phrase");
    assert_eq!(hit["recallReason"]["semantic"], false);
    assert_eq!(
        first.call("mother_get_record", json!({"id":hit["id"]})),
        memory
    );
    let alias = first.call(
        "mother_search_context",
        json!({"query":"Ember","mode":"literal"}),
    );
    assert!(alias["records"].as_array().unwrap().iter().any(
        |r| r["id"] == memory["id"] && r["recallReason"]["lexical"]["projectName"] == "hearth"
    ));
    let alias_hit = alias["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == memory["id"])
        .unwrap();
    assert_eq!(
        first.call("mother_get_record", json!({"id":alias_hit["id"]})),
        memory
    );
    assert_eq!(
        first.call(
            "mother_search_context",
            json!({"query":"violet keepsake","mode":"literal"})
        )["records"],
        json!([])
    );
    let ordinary = first.call(
        "mother_find_moment",
        json!({"clue":"violet keepsake rehearsal"}),
    );
    assert!(
        !ordinary
            .to_string()
            .contains(hidden["id"].as_str().unwrap())
    );
    let explicit = first.call(
        "mother_find_moment",
        json!({"clue":"violet keepsake rehearsal","includeKeepsakes":true}),
    );
    assert_eq!(explicit["records"][0]["id"], hidden["id"]);
    assert_eq!(
        first.call("mother_get_record", json!({"id":hidden["id"]})),
        hidden
    );
    let denied = restricted.call(
        "mother_find_moment",
        json!({"clue":"violet keepsake rehearsal","includeKeepsakes":true}),
    );
    assert_eq!(denied["records"], json!([]));
    let denied = restricted.rpc(
        "tools/call",
        json!({"name":"mother_get_record","arguments":{"id":hidden["id"]}}),
    );
    assert_eq!(denied["result"]["isError"], true);
    let clue = json!({"clue":"I remember carrying copper lanterns through the cedar corridor"});
    let moment = first.call("mother_find_moment", clue.clone());
    let account = &moment["records"][0];
    assert_eq!(account["id"], memory["id"]);
    assert!(account["eventDate"].is_null());
    assert_eq!(account["recordedAt"], memory["createdAt"]);
    assert_eq!(account["photos"][0]["sha256"], plan.sha256);
    assert!(
        account["linkedRecords"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == letter["id"])
    );
    assert_eq!(
        first.call("mother_get_record", json!({"id":account["id"]})),
        memory
    );
    let without_media = second.call("mother_find_moment", clue);
    assert_eq!(without_media["mediaCoverage"], "unavailable");
    assert!(!without_media.to_string().contains(&plan.sha256));
    assert!(
        without_media["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r.get("photos").is_none())
    );
    let mut revised = memory.clone();
    for field in ["id", "revision", "actor", "createdAt", "updatedAt"] {
        revised.as_object_mut().unwrap().remove(field);
    }
    revised["content"] = json!("We carried silver lanterns through the cedar corridor.");
    writer.call("mother_write_record",json!({"workspaceId":workspace,"generation":generation,
        "operationId":Uuid::new_v4().to_string(),"id":memory["id"],"expectedRevision":1,"record":revised}));
    let changed = resume(&mut first, "Ember");
    assert_eq!(changed["changes"].as_array().unwrap().len(), 1);
    assert_eq!(changed["changes"][0]["lastSeenRevision"], 1);
    assert_eq!(changed["changes"][0]["before"]["revision"], 1);
    assert_eq!(changed["changes"][0]["current"]["revision"], 2);
    assert!(
        changed["changes"][0]["wording"]["after"]
            .as_str()
            .unwrap()
            .contains("silver")
    );
    assert!(
        resume(&mut second, "Hearth")["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["lastSeenRevision"].is_null())
    );
    ack(&mut first, "Hearth", &changed);
    drop(first);
    let mut first = Harness::new(&configs[0]);
    assert_eq!(resume(&mut first, "Ember")["changes"], json!([]));
    let old_service = mother::config::read_json(&endpoint, 16_384).unwrap()["serviceId"].clone();
    drop(first);
    drop(second);
    drop(restricted);
    drop(writer);
    drop(owner);
    let mut owner = start();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(owner.0.try_wait().unwrap().is_none());
        if mother::config::read_json(&endpoint, 16_384).is_ok_and(|v| v["serviceId"] != old_service)
        {
            break;
        }
        assert!(Instant::now() < deadline, "new owner endpoint timed out");
        thread::sleep(Duration::from_millis(10));
    }
    let mut first = Harness::new(&configs[0]);
    let mut second = Harness::new(&configs[1]);
    let resumed = resume(&mut first, "Ember");
    assert_eq!(resumed["project"], "ember");
    assert_eq!(resumed["matchingRecords"], 4);
    assert_eq!(resumed["hasPreviousVisit"], true);
    assert_eq!(resumed["changes"], json!([]));
    assert_eq!(resume(&mut second, "Hearth")["matchingRecords"], 4);
    assert!(
        !first
            .call("mother_get_context", json!({}))
            .to_string()
            .contains(hidden["id"].as_str().unwrap())
    );
    assert_eq!(resume(&mut second, "Hearth")["hasPreviousVisit"], false);
    for original in [&decision, &checkpoint, &task, &hidden, &unrelated, &letter] {
        assert_eq!(
            first.call("mother_get_record", json!({"id":original["id"]})),
            *original
        );
    }
}

fn assert_gardening_via_service(
    first: &mut Harness,
    second: &mut Harness,
    port: u16,
    bearer: &str,
    workspace: &str,
    generation: &str,
) {
    let op = || uuid::Uuid::new_v4().to_string();
    let owner = |payload: Value| -> Value {
        let (status, body) =
            browser_request(port, "POST", "/api/trust", bearer, &payload.to_string());
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    };
    let mut policy = json!({"action":"gardeningPolicy","request":{
        "workspaceId":workspace,"generation":generation,"operationId":op(),"expectedRevision":0,
        "clientId":"synthetic-client","mode":"autonomous","operations":["addTags"],
        "suspended":false,"personal":false,"unclassified":true,"workspaces":[]}});
    assert_eq!(
        browser_request(port, "POST", "/api/trust", "", &policy.to_string()).0,
        401
    );
    assert_eq!(
        first.call("mother_get_capabilities", json!({}))["gardeningPolicy"]["configured"],
        false
    );
    assert_eq!(
        browser_request(port, "POST", "/api/trust", bearer, &policy.to_string()).0,
        400
    );
    let roster = owner(json!({"action":"gardeningOverview"}));
    let grant = roster["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["clientId"] == "synthetic-client")
        .unwrap();
    policy["request"]["grantVersion"] = grant["grantVersion"].clone();
    assert_eq!(owner(policy.clone())["revision"], 1);
    let caps = second.call("mother_get_capabilities", json!({}));
    assert_eq!(caps["v1"]["memoryGardening"], 1);
    assert_eq!(caps["gardeningPolicy"]["automatic"], true);
    let saved = first.call(
        "mother_write_record",
        json!({"workspaceId":workspace,"generation":generation,
        "operationId":op(),"expectedRevision":0,"record":{"kind":"memory","title":"Pattern",
        "content":"A synthetic weave","status":"active","basis":"owner_statement"}}),
    );
    let id = &saved["record"]["id"];
    let mut edit = json!({"workspaceId":workspace,"generation":generation,"operationId":op(),
        "id":id,"expectedRevision":1,"add":["Weaving"]});
    let receipt = first.call("mother_tag_record", edit.clone());
    assert_eq!(receipt["gardening"]["status"], "committed");
    assert_eq!(
        second.call(
            "mother_get_receipt",
            json!({"operationId":edit["operationId"]})
        ),
        receipt
    );
    let history = owner(json!({"action":"gardeningOverview"}));
    let event = &history["activity"][0];
    assert_eq!(event["activityId"], receipt["gardening"]["activityId"]);
    assert_eq!(event["canUndo"], true);
    let undo = json!({"action":"undoGardening","request":{"workspaceId":workspace,"generation":generation,
        "operationId":op(),"activityId":event["activityId"]}});
    let undone = owner(undo.clone());
    assert_eq!(undone["gardening"]["status"], "undone");
    assert_eq!(owner(undo), undone);
    let current = second.call("mother_get_record", json!({"id":id}));
    assert_eq!(current["revision"], 3);
    assert!(current.get("tags").is_none());
    let exception = first.call(
        "mother_organize_memory",
        json!({"workspaceId":workspace,"generation":generation,
        "operationId":op(),"id":id,"expectedRevision":3,"expectedCurationRevision":0,
        "action":"classify","space":"knowledge"}),
    );
    assert_eq!(exception["gardening"]["status"], "pending_review");
    let inspect =
        json!({"action":"gardeningException","activityId":exception["gardening"]["activityId"]});
    assert_eq!(
        browser_request(port, "POST", "/api/trust", "", &inspect.to_string()).0,
        401
    );
    let proposal = owner(inspect);
    assert_eq!(
        proposal["currentRecords"][0]["content"],
        "A synthetic weave"
    );
    assert_eq!(proposal["id"], exception["proposal"]["id"]);
    let dismiss = json!({"action":"review","request":{"workspaceId":workspace,"generation":generation,
        "operationId":op(),"proposalId":proposal["id"],"expectedRevision":proposal["revision"],"action":"dismiss"}});
    assert_eq!(
        browser_request(port, "POST", "/api/inbox", bearer, &dismiss.to_string()).0,
        200
    );
    assert_eq!(
        owner(json!({"action":"gardeningOverview"}))["activity"][0]["proposalStatus"],
        "dismissed"
    );
    policy["request"]["suspended"] = json!(true);
    policy["request"]["expectedRevision"] = json!(1);
    policy["request"]["operationId"] = json!(op());
    assert_eq!(owner(policy)["revision"], 2);
    edit["operationId"] = json!(op());
    edit["expectedRevision"] = json!(3);
    let denied = first.rpc(
        "tools/call",
        json!({"name":"mother_tag_record","arguments":edit}),
    );
    assert_eq!(denied["result"]["isError"], true, "{denied}");
    assert_eq!(second.call("mother_get_record", json!({"id":id})), current);
}
