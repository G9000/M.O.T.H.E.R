//! The advertised bridge schema and actual owner must accept the same read contract.
use super::*;
use std::collections::BTreeSet;

#[test]
fn configured_bridge_enforces_recall_and_saving_independently() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let endpoint = dir.path().join("service.json");
    let store = GardenStore::initialize(&db, &workspace, &generation).unwrap();
    store.v1_initialize("Private synthetic persona").unwrap();
    let scopes = ["read", "memory:write", "context:propose"].map(str::to_owned);
    let author = store
        .v1_grant("fixture-author", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let write = |title| {
        json!({"workspaceId":workspace,"generation":generation,
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"memory","title":title,"content":"Synthetic account.","status":"active","basis":"owner_statement"}})
    };
    let mut ids = Vec::new();
    let mut revision = 0;
    for (title, destination) in [
        ("Initial private life", json!({"area":"personal"})),
        (
            "Initial work task",
            json!({"area":"work","workspace":"Orchard"}),
        ),
    ] {
        let saved = store
            .v1_call(&author, "mother_write_record", write(title))
            .unwrap();
        let id = saved["record"]["id"].clone();
        store.set_memory_controls(json!({"workspaceId":workspace,"generation":generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,"action":"classify",
            "id":id,"recordRevision":1,"destination":destination})).unwrap();
        revision += 1;
        ids.push(id);
    }
    let mut configurations = Vec::new();
    for (context, saving) in [
        ("work", "off"),
        ("work", "automatic"),
        ("none", "off"),
        ("none", "automatic"),
    ] {
        let name = format!("source-{context}-{saving}");
        let auth = store
            .v1_grant(&name, &scopes, &ClientAccess::default(), None)
            .unwrap();
        store.set_memory_controls(json!({"workspaceId":workspace,"generation":generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,"action":"preferences",
            "clientId":name,"preferences":{"personalSaving":"off","workSaving":"automatic",
                "workspaces":["Orchard"],"activeConversation":"selected","conversations":{"selected":{
                    "useContext":context,"saveMemories":saving,"workspace":"Orchard",
                    "destination":{"area":"work","workspace":"Orchard"}}}}})).unwrap();
        revision += 1;
        let config = dir.path().join(format!("{name}.json"));
        serde_json::to_writer(
            mother::config::create_private_file(&config).unwrap(),
            &ServiceClientConfig {
                version: 3,
                backend: "garden_service".into(),
                endpoint_path: endpoint.clone(),
                workspace_id: workspace.clone(),
                generation: generation.clone(),
                client_id: auth.client_id,
                token: auth.token,
                conversation_id: Some("selected".into()),
            },
        )
        .unwrap();
        configurations.push((context, saving, config));
    }
    drop(store);
    let mut owner = Process(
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
    );
    wait_for_endpoint(&mut owner, &endpoint);
    for (context, saving, config) in configurations {
        let mut client = Harness::new(&config);
        let tools = discovery::collect(|params| client.rpc("tools/list", params));
        let controls_tool = tools
            .iter()
            .find(|tool| tool["name"] == "mother_get_memory_controls")
            .unwrap();
        assert_eq!(
            controls_tool["inputSchema"]["properties"]["conversationId"]["type"],
            "string"
        );
        let controls = client.call("mother_get_memory_controls", json!({}));
        assert_eq!(controls["useContext"], context);
        assert_eq!(controls["saveMemories"], saving);
        let recall = client.call("mother_get_context", json!({"query":"Initial"}));
        assert!(recall.get("persona").is_none());
        if context == "none" {
            assert_eq!(recall["records"], json!([]));
        } else {
            assert_eq!(recall["records"].as_array().unwrap().len(), 1);
            assert_eq!(recall["records"][0]["id"], ids[1]);
        }
        let denied = client.rpc(
            "tools/call",
            json!({"name":"mother_get_record","arguments":{"id":ids[0]}}),
        );
        assert_eq!(denied["result"]["isError"], true);
        let switched = client.rpc(
            "tools/call",
            json!({"name":"mother_get_context","arguments":{"conversationId":"other"}}),
        );
        assert_eq!(switched["result"]["isError"], true);
        let result = client.rpc(
            "tools/call",
            json!({"name":"mother_write_record","arguments":write("Selected new work")}),
        );
        if saving == "off" {
            assert_eq!(
                result["result"]["structuredContent"]["error"]["code"],
                "MEMORY_SAVING_OFF"
            );
            let mut proposal = write("Do not queue this");
            proposal["source"] = json!("Synthetic source");
            proposal["basis"] = json!("owner_statement");
            let denied = client.rpc(
                "tools/call",
                json!({"name":"mother_propose_memory","arguments":proposal}),
            );
            assert_eq!(
                denied["result"]["structuredContent"]["error"]["code"],
                "MEMORY_SAVING_OFF"
            );
        } else {
            assert_ne!(result["result"]["isError"], true, "{result}");
            assert!(result["result"]["structuredContent"]["record"]["id"].is_string());
        }
    }
}

#[test]
fn bridge_actor_filter_and_continuations_match_discovered_schema() {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store = GardenStore::initialize(&db, &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic contract persona").unwrap();
    let scopes = ["read".into(), "memory:write".into()];
    let author = store
        .v1_grant("contract-author", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let reader = store
        .v1_grant("contract-reader", &scopes, &ClientAccess::default(), None)
        .unwrap();
    let mut expected = BTreeSet::new();
    for index in 0..11 {
        let auth = if index % 3 == 0 { &reader } else { &author };
        let saved = store.v1_call(auth, "mother_write_record", json!({
            "workspaceId":workspace,"generation":generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","title":format!("Contract harbor {index}"),
                "content":"A synthetic harbor memory.","status":"active","basis":"owner_statement"}
        })).unwrap();
        if auth.client_id == author.client_id {
            expected.insert(saved["record"]["id"].as_str().unwrap().to_owned());
        }
    }
    drop(store);
    let endpoint = dir.path().join("service.json");
    let config = dir.path().join("reader.private.json");
    serde_json::to_writer(
        mother::config::create_private_file(&config).unwrap(),
        &ServiceClientConfig {
            version: 3,
            backend: "garden_service".into(),
            endpoint_path: endpoint.clone(),
            workspace_id: workspace,
            generation,
            client_id: reader.client_id,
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
            .env("MOTHER_HOME", dir.path())
            .env("MOTHER_MODEL_DIR", dir.path().join("missing-model"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    wait_for_endpoint(&mut owner, &endpoint);
    let mut client = Harness::new(&config);
    let tools = discovery::collect(|params| client.rpc("tools/list", params));
    for name in ["mother_get_context", "mother_search_context"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let schema = &tool["inputSchema"];
        for field in ["actor", "cursor"] {
            assert_eq!(
                schema["properties"][field]["type"], "string",
                "{name}: {field}"
            );
        }
        let validator = jsonschema::options().offline().build(schema).unwrap();
        let mut args = json!({"actor":"contract-author","limit":2,
            "includePersona":false,"includePinned":false,"previewMaxChars":40});
        if name == "mother_get_context" {
            args["order"] = json!("created");
        } else {
            args["query"] = json!("harbor");
            args["mode"] = json!("literal");
        }
        let initial_args = args.clone();
        let mut seen = BTreeSet::new();
        let mut first_cursor = Value::Null;
        for page_index in 0..10 {
            assert!(
                validator.is_valid(&args),
                "advertised {name} schema rejected {args}"
            );
            let reply = client.rpc("tools/call", json!({"name":name,"arguments":args}));
            assert_ne!(reply["result"]["isError"], true, "{reply}");
            assert!(serde_json::to_vec(&reply).unwrap().len() < 64 * 1024);
            let page = &reply["result"]["structuredContent"];
            assert_eq!(page["pagination"]["matchingRecords"], expected.len());
            assert!(page.get("persona").is_none());
            for record in page["records"].as_array().unwrap() {
                assert_eq!(record["actor"], "contract-author");
                assert!(
                    seen.insert(record["id"].as_str().unwrap().to_owned()),
                    "repeated record"
                );
            }
            if page_index == 0 {
                first_cursor = page["pagination"]["nextCursor"].clone();
            }
            if page["pagination"]["hasMore"] == false {
                break;
            }
            args["cursor"] = page["pagination"]["nextCursor"].clone();
        }
        assert_eq!(
            seen, expected,
            "{name}: every selected actor record returned"
        );
        for cursor in [first_cursor, json!("invalid-cursor")] {
            let mut changed = initial_args.clone();
            changed["actor"] = json!("contract-reader");
            changed["cursor"] = cursor;
            let reply = client.rpc("tools/call", json!({"name":name,"arguments":changed}));
            assert_eq!(reply["result"]["isError"], true);
            assert_eq!(
                reply["result"]["structuredContent"]["error"]["code"],
                "INVALID_INPUT"
            );
        }
        let mut empty_args = initial_args;
        empty_args["actor"] = json!("no-such-contributor");
        let empty = client.call(name, empty_args);
        assert_eq!(empty["records"], json!([]));
        assert_eq!(empty["pagination"]["hasMore"], false);
        assert_eq!(empty["pagination"]["matchingRecords"], 0);
    }
}
