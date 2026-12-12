//! An interrupted read must never turn into an empty search or advance the cursor.
use super::*;
use std::collections::BTreeMap;

const SEARCH: &str = "mother_search_context";

#[derive(Default)]
struct Counts {
    first: usize,
    unavailable: usize,
    retries: usize,
}

fn read(
    bridge: &mut Harness,
    request: &Value,
    counts: &mut Counts,
    retry: bool,
) -> Result<Value, String> {
    if retry {
        counts.retries += 1;
    } else {
        counts.first += 1;
    }
    let reply = bridge.rpc("tools/call", json!({"name":SEARCH,"arguments":request}));
    let result = &reply["result"];
    let body = &result["structuredContent"];
    if result["isError"] == true {
        assert!(body.get("records").is_none());
        assert!(body.get("pagination").is_none());
        let code = body["error"]["code"].as_str().unwrap();
        counts.unavailable += usize::from(code == "STORE_UNAVAILABLE");
        return Err(code.to_owned());
    }
    assert!(body["records"].is_array(), "{reply}");
    Ok(body.clone())
}

#[test]
fn interrupted_project_search_resumes_at_the_same_revision_and_respects_kind() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let endpoint = dir.path().join("owner.json");
    let config = dir.path().join("reader.json");
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace, &generation).unwrap();
    store.v1_initialize("Fictional archive").unwrap();
    let writer = store
        .v1_grant(
            "author",
            &["read", "memory:write", "decision:write", "task:write"].map(str::to_owned),
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let reader = store
        .v1_grant("reader", &["read".into()], &ClientAccess::default(), None)
        .unwrap();
    let write = |record: Value, previous: &Value| {
        let mut args = json!({"workspaceId":workspace,"generation":generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":previous["revision"].as_u64().unwrap_or(0),
            "record":record});
        if !previous.is_null() {
            args["id"] = previous["id"].clone();
        }
        store.v1_call(&writer, "mother_write_record", args).unwrap()["record"].clone()
    };
    let mut expected = BTreeMap::new();
    let mut memories = BTreeMap::new();
    for mut record in [
        json!({"kind":"memory","title":"Kestrel sketches","content":"A graphite study.","status":"active","basis":"owner_statement"}),
        json!({"kind":"memory","title":"Kestrel colours","content":"Indigo and gold.","status":"active","basis":"owner_statement"}),
        json!({"kind":"decision","title":"Kestrel venue","content":"Choose the hall.","status":"confirmed"}),
        json!({"kind":"task","title":"Kestrel framing","content":"Measure the prints.","status":"todo"}),
    ] {
        let mut saved = write(record.clone(), &Value::Null);
        if saved["kind"] == "memory" {
            record["content"] = json!("Corrected account of the exhibition.");
            saved = write(record, &saved);
            memories.insert(saved["id"].as_str().unwrap().to_owned(), 2);
        }
        expected.insert(
            saved["id"].as_str().unwrap().to_owned(),
            saved["revision"].as_u64().unwrap(),
        );
    }
    drop(store);
    let credential = ServiceClientConfig {
        version: 3,
        backend: "garden_service".into(),
        endpoint_path: endpoint.clone(),
        workspace_id: workspace,
        generation,
        client_id: reader.client_id,
        token: reader.token,
        conversation_id: None,
    };
    serde_json::to_writer(
        mother::config::create_private_file(&config).unwrap(),
        &credential,
    )
    .unwrap();
    let start = || {
        let mut owner = Process(
            Command::new(env!("CARGO_BIN_EXE_mother"))
                .args(["garden", "service", "--db"])
                .arg(&db)
                .arg("--endpoint")
                .arg(&endpoint)
                .env("MOTHER_HOME", dir.path())
                .env("MOTHER_MODEL_DIR", dir.path().join("absent"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap(),
        );
        let until = Instant::now() + Duration::from_secs(10);
        while mother::service::LocalClient::new(credential.clone()).is_err() {
            assert!(owner.0.try_wait().unwrap().is_none());
            assert!(Instant::now() < until, "synthetic owner did not start");
            thread::sleep(Duration::from_millis(20));
        }
        owner
    };
    let mut owner = start();
    let mut bridge = Harness::new(&config);
    let mut counts = Counts::default();
    let broad = json!({"query":"Kestrel","mode":"literal","limit":1,"includePersona":false});
    for (only_memories, wanted) in [(false, &expected), (true, &memories)] {
        let mut args = broad.clone();
        if only_memories {
            args["kind"] = json!("memory");
        }
        let mut seen = BTreeMap::new();
        for page_number in 0..wanted.len() {
            let page = if page_number == 1 {
                drop(owner);
                let failure = read(&mut bridge, &args, &mut counts, false).unwrap_err();
                assert_eq!(failure, "STORE_UNAVAILABLE");
                owner = start();
                read(&mut bridge, &args, &mut counts, true).unwrap()
            } else {
                read(&mut bridge, &args, &mut counts, false).unwrap()
            };
            assert_eq!(page["pagination"]["matchingRecords"], wanted.len());
            assert_eq!(page["records"].as_array().unwrap().len(), 1);
            let hit = &page["records"][0];
            let id = hit["id"].as_str().unwrap().to_owned();
            let full = bridge.call("mother_get_record", json!({"id":id}));
            assert_eq!(full["id"], hit["id"]);
            assert_eq!(full["revision"], hit["revision"]);
            assert!(
                seen.insert(id, full["revision"].as_u64().unwrap())
                    .is_none()
            );
            let more = page_number + 1 < wanted.len();
            assert_eq!(page["pagination"]["hasMore"], more);
            if more {
                args["cursor"] = page["pagination"]["nextCursor"].clone();
                assert!(args["cursor"].is_string());
            }
        }
        assert_eq!(&seen, wanted);
    }
    let empty = read(
        &mut bridge,
        &json!({"query":"nohit738402","mode":"literal"}),
        &mut counts,
        false,
    )
    .unwrap();
    assert_eq!(empty["records"], json!([]));
    assert_eq!(empty["pagination"]["matchingRecords"], 0);
    assert_eq!(
        (counts.first, counts.unavailable, counts.retries),
        (7, 2, 2)
    );
}
