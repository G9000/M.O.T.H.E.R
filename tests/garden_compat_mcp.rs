//! Synthetic graph-only stdio host acceptance; no installed harness is touched.
use mother::{
    access::ClientAccess,
    garden::{access::GardenAccess, contracts::BatchRequest, store::GardenStore},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

#[path = "support/mcp_discovery.rs"]
mod discovery;

struct Client {
    child: Child,
    input: ChildStdin,
    responses: mpsc::Receiver<Value>,
    reader: Option<thread::JoinHandle<()>>,
    next: u64,
    instructions: String,
}
impl Client {
    fn connect(path: &Path) -> Self {
        Self::with_profile(path, None, &path.parent().unwrap().join("missing-model"))
    }
    fn with_profile(path: &Path, profile: Option<&str>, model: &Path) -> Self {
        Self::with_assets(path, profile, model, None)
    }
    fn with_assets(
        path: &Path,
        profile: Option<&str>,
        model: &Path,
        reader: Option<&Path>,
    ) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mother"));
        command.env_remove("MOTHER_SEARCH_PROFILE");
        command.env_remove("MOTHER_READER_DIR");
        if let Some(dir) = reader {
            command.env("MOTHER_READER_DIR", dir);
        }
        if let Some(value) = profile {
            command.env("MOTHER_SEARCH_PROFILE", value);
        }
        let mut child = command
            .args(["mcp", "--config"])
            .arg(path)
            .env("MOTHER_HOME", path.parent().unwrap())
            .env("MOTHER_MODEL_DIR", model)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, responses) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(value) = serde_json::from_str(&line) else {
                    break;
                };
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            input,
            responses,
            reader: Some(reader),
            next: 0,
            instructions: String::new(),
        };
        let result=client.rpc("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"synthetic-garden","version":"1"}}));
        assert_eq!(result["result"]["serverInfo"]["name"], "mother-garden");
        client.instructions = result["result"]["instructions"].as_str().unwrap().into();
        client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        client
    }
    fn send(&mut self, value: Value) {
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        loop {
            let value = self
                .responses
                .recv_timeout(Duration::from_secs(15))
                .expect("bounded graph MCP reply");
            if value["id"] == id {
                return value;
            }
        }
    }
    fn result(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name":name,"arguments":args}))["result"].clone()
    }
    fn tools(&mut self) -> Vec<Value> {
        discovery::collect(|params| self.rpc("tools/list", params))
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        let result = self.result(name, args);
        assert_ne!(result["isError"], true, "{result}");
        result["structuredContent"].clone()
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn configured(
    dir: &Path,
    initialize_v1: bool,
    graph: bool,
) -> (std::path::PathBuf, String, String) {
    configured_for(dir, initialize_v1, graph, false)
}
fn configured_for(
    dir: &Path,
    initialize_v1: bool,
    graph: bool,
    work: bool,
) -> (std::path::PathBuf, String, String) {
    let workspace = uuid::Uuid::new_v4().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let database = dir.join("native.redb");
    let store = GardenStore::initialize(&database, &workspace, &generation).unwrap();
    let auth = if initialize_v1 {
        store.v1_initialize("Synthetic owner persona").unwrap();
        let mut scopes = vec!["read".into(), "memory:write".into()];
        if work {
            scopes.push("checkpoint:write".into());
        }
        if graph {
            scopes.extend([
                "garden:read".into(),
                "garden:write".into(),
                "garden:propose".into(),
            ]);
        }
        store
            .v1_grant(
                "native-client",
                &scopes,
                &ClientAccess::default(),
                Some(&GardenAccess::All {}),
            )
            .unwrap()
    } else {
        store
            .grant(
                "native-client",
                &["garden:read".into(), "garden:write".into()],
                &ClientAccess::default(),
                &GardenAccess::All {},
            )
            .unwrap()
    };
    let config = dir.join("native.private.json");
    std::fs::write(&config,serde_json::to_vec(&json!({"version":2,"backend":"garden_redb","databasePath":database,"clientId":auth.client_id,"token":auth.token})).unwrap()).unwrap();
    (config, workspace, generation)
}
#[test]
fn large_originals_supply_the_archival_revision_without_changing_default_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    let request = |mut v: Value| {
        v["workspaceId"] = json!(workspace);
        v["generation"] = json!(generation);
        v["operationId"] = json!(uuid::Uuid::new_v4().to_string());
        v
    };
    let record = client.call(
        "mother_write_record",
        request(json!({
            "expectedRevision":0, "record":{
                "kind":"memory", "status":"active", "basis":"source",
                "title":"Postcards", "content":"港の灯り".repeat(2500)
            }
        })),
    )["record"]
        .clone();
    let id = &record["id"];
    let large = client.result(
        "mother_get_record",
        json!({"id":id,"includeLifecycle":true}),
    );
    assert_eq!(
        large["structuredContent"]["error"]["code"],
        "READ_RESULT_TOO_LARGE"
    );
    let mut args = json!({"id":id,"source":"record","maxResponseBytes":4096});
    let unmodified = client.call("mother_read_original", args.clone());
    args["includeLifecycle"] = json!(true);
    let read = |client: &mut Client| {
        let mut query = args.clone();
        let mut assembled = String::new();
        let mut first = None;
        loop {
            let page = client.call("mother_read_original", query.clone());
            assert_eq!(page["startByte"], assembled.len());
            assembled.push_str(page["fragment"].as_str().unwrap());
            if page["nextCursor"].is_null() {
                break;
            }
            query["cursor"] = page["nextCursor"].clone();
            first.get_or_insert(query.clone());
        }
        (
            serde_json::from_str::<Value>(&assembled).unwrap(),
            first.unwrap(),
        )
    };
    let (current, next) = read(&mut client);
    assert_eq!(current["lifecycle"]["curationRevision"], 0);
    client.call(
        "mother_archive_memory",
        request(json!({
            "id":id,"expectedRevision":current["revision"],
            "expectedCurationRevision":current["lifecycle"]["curationRevision"],
            "reason":"Earlier account."
        })),
    );
    let stale = client.result("mother_read_original", next);
    assert_eq!(stale["structuredContent"]["error"]["code"], "CURSOR_STALE");
    let (mut archived, _) = read(&mut client);
    assert_eq!(archived["lifecycle"]["state"], "archived");
    assert_eq!(archived["lifecycle"]["reason"], "Earlier account.");
    assert_eq!(archived["lifecycle"]["curationRevision"], 1);
    archived.as_object_mut().unwrap().remove("lifecycle");
    assert_eq!(archived, record);
    args.as_object_mut().unwrap().remove("includeLifecycle");
    assert_eq!(client.call("mother_read_original", args), unmodified);
}

#[test]
fn archive_pages_resume_after_budget_trimming_and_review_receipts_remain_readable() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    assert_eq!(
        client.call("mother_get_capabilities", json!({}))["v1"]["memoryArchive"],
        1
    );
    let request = |mut v: Value| {
        v["workspaceId"] = json!(workspace);
        v["generation"] = json!(generation);
        v["operationId"] = json!(uuid::Uuid::new_v4().to_string());
        v
    };
    let mut ids = std::collections::BTreeSet::new();
    let mut changes = vec![];
    for i in 0..14 {
        let saved=client.call("mother_write_record",request(json!({"expectedRevision":0,"record":{
            "kind":"memory","title":format!("Letter {i}"),"basis":"source","content":"sapphire","status":"active"}})));
        let id = &saved["record"]["id"];
        ids.insert(id.as_str().unwrap().to_owned());
        changes.push(json!({"id":id,"expectedRevision":1,"expectedCurationRevision":0,"reason":"桜".repeat(500)}));
    }
    let proposal = request(json!({"action":"archive","items":changes}));
    let admitted = client.call("mother_propose_memory_archive", proposal.clone());
    assert_eq!(admitted["proposal"]["itemCount"], 14);
    assert_eq!(
        client.call(
            "mother_get_receipt",
            json!({"operationId":proposal["operationId"]})
        ),
        admitted
    );
    assert_eq!(
        client.call(
            "mother_get_proposal",
            json!({"id":admitted["proposal"]["id"]})
        )["status"],
        "pending"
    );
    assert_eq!(
        client.call("mother_list_archived_memories", json!({}))["total"],
        0
    );
    for item in changes {
        client.call("mother_archive_memory", request(item));
    }
    let mut args = json!({"limit":20});
    let mut pages = 0;
    loop {
        let reply = client.call("mother_list_archived_memories", args.clone());
        let rows = reply["records"].as_array().unwrap();
        assert_eq!(reply["total"], 14);
        assert_eq!(reply["pagination"]["returnedRecords"], rows.len());
        assert!(!rows.is_empty());
        for row in rows {
            assert_eq!(row["lifecycle"]["state"], "archived");
            assert!(ids.remove(row["id"].as_str().unwrap()));
        }
        pages += 1;
        if reply["pagination"]["hasMore"] == false {
            break;
        }
        args["cursor"] = reply["pagination"]["nextCursor"].clone();
    }
    assert!(pages > 1 && ids.is_empty());
    let id = &proposal["items"][0]["id"];
    let restored = client.call(
        "mother_restore_memory",
        request(json!({"id":id,"expectedRevision":1,"expectedCurationRevision":1})),
    );
    assert_eq!(restored["lifecycle"]["items"][0]["state"], "active");
    let visible = client.call(
        "mother_search_context",
        json!({"query":"sapphire","mode":"literal"}),
    );
    assert_eq!(visible["records"].as_array().unwrap().len(), 1);
    assert_eq!(visible["records"][0]["id"], *id);
}

#[test]
fn tag_tools_propose_without_replacing_the_memory_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    let request = json!({
        "workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
        "expectedRevision":0,"record":{"kind":"memory","title":"Lanterns","content":"A workshop",
        "status":"active","basis":"owner_statement","tags":["craft","night"]}
    });
    let saved = client.call("mother_write_record", request);
    let id = &saved["record"]["id"];
    for (name, mut args) in [
        (
            "mother_create_tag",
            json!({"tag":"community","aliases":["neighbors"]}),
        ),
        (
            "mother_tag_record",
            json!({"add":["workshop"],"remove":["night"]}),
        ),
        (
            "mother_merge_tags",
            json!({"from":"craft","into":"workshop"}),
        ),
    ] {
        args["workspaceId"] = json!(workspace);
        args["generation"] = json!(generation);
        args["operationId"] = json!(uuid::Uuid::new_v4().to_string());
        args["id"] = id.clone();
        args["expectedRevision"] = json!(1);
        let result = client.call(name, args.clone());
        assert_eq!(result["proposal"]["status"], "pending");
        assert_eq!(result["proposal"]["targetId"], *id);
        assert_eq!(result["proposal"]["record"]["content"], "A workshop");
        assert_eq!(client.call(name, args), result);
    }
    assert_eq!(client.call("mother_list_tags", json!({}))["total"], 2);
    assert_eq!(
        client.call("mother_get_record", json!({"id":id})),
        saved["record"]
    );
}

#[test]
fn native_discovery_pages_fit_host_frames_without_losing_tools() {
    let dir = tempfile::tempdir().unwrap();
    let (config, _, _) = configured(dir.path(), true, true);
    let mut client = Client::connect(&config);
    let tools = client.tools();
    assert_eq!(tools.len(), 40);
    assert!(
        tools
            .iter()
            .any(|t| t["name"] == "mother_prepare_relationship")
    );
    let names: std::collections::BTreeSet<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names.len(),
        tools.len(),
        "discovery must not duplicate tools"
    );
}

#[test]
fn context_only_native_discovery_preserves_v1_without_graph_descriptors() {
    let dir = tempfile::tempdir().unwrap();
    let (config, _, _) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    let tools = client.tools();
    assert_eq!(tools.len(), 32);
    assert!(
        !tools
            .iter()
            .any(|t| t["name"] == "mother_prepare_relationship")
    );
    assert!(
        tools
            .iter()
            .all(|tool| !tool["name"].as_str().unwrap().starts_with("mother_garden_"))
    );
    let capabilities = client.call("mother_get_capabilities", json!({}));
    assert_eq!(capabilities["garden"]["available"], false);
    assert_eq!(capabilities["garden"]["availableTools"], json!([]));
    assert_eq!(capabilities["v1"]["available"], true);
    assert_eq!(capabilities["v1"]["memorySpaces"], 1);
    assert_eq!(capabilities["v1"]["memoryReflection"], 1);
    let reflect = tools
        .iter()
        .find(|t| t["name"] == "mother_reflect")
        .unwrap();
    assert_eq!(reflect["annotations"]["readOnlyHint"], true);
    assert!(jsonschema::is_valid(
        &reflect["inputSchema"],
        &json!({"topic":"pottery","focus":"change"})
    ));
    assert_eq!(client.call("mother_reflect", json!({}))["items"], json!([]));
    assert_eq!(capabilities["v1"]["memoryQuery"], 1);
    let query = tools.iter().find(|t| t["name"] == "mother_query").unwrap();
    assert_eq!(query["annotations"]["readOnlyHint"], true);
    assert!(jsonschema::is_valid(
        &query["inputSchema"],
        &json!({"question":"test"})
    ));
    assert_eq!(
        client.call("mother_query", json!({"question":"test","mode":"literal"}))["records"],
        json!([])
    );
    let drafts = client.call(
        "mother_extract_memories",
        json!({"originals":[{"speaker":"user","text":"My sister is Nora Chen."}]}),
    );
    assert_eq!(drafts["suggestions"][0]["person"]["name"], "Nora Chen");
    assert_eq!(
        client.call("mother_recall_memories", json!({"space":"person"}))["records"],
        json!([])
    );
}

#[test]
fn query_pages_keep_every_match_when_the_bridge_shortens_a_large_result() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    let mut expected = std::collections::BTreeSet::new();
    for n in 0..14 {
        let saved = client.call(
            "mother_write_record",
            json!({
            "operationId":uuid::Uuid::new_v4().to_string(),"workspaceId":workspace,
            "generation":generation,"expectedRevision":0,"record":{
                "kind":"memory","status":"active","basis":"source",
                "title":format!("Lantern {n} {}","桜".repeat(190)),
                "content":"meadow".repeat(500)}}),
        );
        expected.insert(saved["record"]["id"].as_str().unwrap().to_owned());
    }
    let mut args = json!({"question":"lantern","mode":"literal","previewMaxChars":2000,"limit":20});
    for _ in 0..14 {
        let reply = client.result("mother_query", args.clone());
        assert_ne!(reply["isError"], true, "{reply}");
        assert!(serde_json::to_vec(&reply).unwrap().len() <= 48 * 1024);
        let value = &reply["structuredContent"];
        let rows = value["records"].as_array().unwrap();
        assert!(!rows.is_empty() && rows.len() < 14);
        for card in rows {
            assert!(expected.remove(card["id"].as_str().unwrap()));
        }
        assert_eq!(value["pagination"]["remainingAfterPage"], expected.len());
        if value["pagination"]["hasMore"] == false {
            break;
        }
        args["cursor"] = value["pagination"]["nextCursor"].clone();
    }
    assert!(expected.is_empty());
}

#[test]
fn native_graph_descriptors_have_mcp_object_roots_without_losing_constraints() {
    let dir = tempfile::tempdir().unwrap();
    let (config, _, _) = configured(dir.path(), true, true);
    let mut client = Client::connect(&config);
    let tools = client.tools();
    let contracts: Value =
        serde_json::from_str(include_str!("../contracts/garden-tools-v2.json")).unwrap();
    for expected in contracts["tools"].as_array().unwrap() {
        let actual = tools
            .iter()
            .find(|tool| tool["name"] == expected["name"])
            .unwrap();
        for field in ["inputSchema", "outputSchema"] {
            assert_eq!(actual[field]["type"], "object");
            let mut schema = actual[field].clone();
            schema.as_object_mut().unwrap().remove("type");
            assert_eq!(schema, expected[field]);
        }
    }
}

#[test]
fn ordinary_mcp_selects_native_v1_and_preserves_legacy_schemas() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    assert!(client.instructions.contains("## Details"));
    let tools = client.tools();
    assert_eq!(tools.len(), 32);
    let legacy: Vec<Value> =
        serde_json::from_str(include_str!("../contracts/mcp-tools.json")).unwrap();
    for mut expected in legacy {
        expected["inputSchema"]["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
        let actual = tools
            .iter()
            .find(|tool| tool["name"] == expected["name"])
            .unwrap();
        assert_eq!(actual["inputSchema"], expected["inputSchema"]);
    }
    let cap = client.call("mother_get_capabilities", json!({}));
    assert_eq!(cap["v1"]["available"], true);
    assert_eq!(cap["workspace"]["workspaceId"], workspace);
    let write = json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"Synthetic v1","tags":["Field notes"],"content":"Native legacy content","status":"active","basis":"owner_statement"}});
    let receipt = client.call("mother_write_record", write);
    assert_eq!(cap["v1"]["memoryTags"], 1);
    assert_eq!(
        client.call("mother_search_tags", json!({"query":"field"}))["tags"][0]["tag"],
        "field-notes"
    );
    assert_eq!(
        client.call("mother_get_record", json!({"id":receipt["record"]["id"]}))["title"],
        "Synthetic v1"
    );
    let graph:BatchRequest=serde_json::from_value(json!({"version":2,"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"requiredExtensions":{},"items":[{"itemKey":"entity","mutation":"create","expectedRevision":0,"draft":{"kind":"entity","entityType":"test:item","displayName":"private graph","aliases":[],"extensions":{}}}]})).unwrap();
    assert_eq!(
        client.rpc(
            "tools/call",
            json!({"name":"mother_garden_apply","arguments":serde_json::to_value(graph).unwrap()})
        )["error"]["code"],
        -32602
    );
}
#[test]
fn native_v1_and_graph_authority_remain_separate_views() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, true);
    let mut client = Client::connect(&config);
    let batch = json!({"version":2,"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"requiredExtensions":{},"items":[{"itemKey":"entity","mutation":"create","expectedRevision":0,"draft":{"kind":"entity","entityType":"test:item","displayName":"graph only","aliases":[],"extensions":{}}}]});
    let applied = client.call("mother_garden_apply", batch);
    let id = applied["receipt"]["results"][0]["reference"]["id"].clone();
    assert_eq!(
        client.result("mother_get_record", json!({"id":id}))["structuredContent"]["error"]["code"],
        "NOT_FOUND"
    );
    assert_eq!(
        client.call("mother_get_context", json!({}))["inventory"]["totalRecords"],
        0
    );
}
#[test]
fn selected_passages_reach_graph_review_through_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, true);
    let mut client = Client::connect(&config);
    let preview = client.call(
        "mother_extract_memories",
        json!({"originals":[{
            "speaker":"user","text":"Nora Chen works at Maple Studio."
        }]}),
    );
    let receipt = client.call(
        "mother_write_record",
        json!({"workspaceId":workspace,
        "generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),
        "expectedRevision":0,"record":preview["suggestions"][0]["proposal"]["record"]}),
    );
    let recall = client.call("mother_recall_memories", json!({"person":"Nora Chen"}));
    let memory = &recall["records"][0];
    assert_eq!(memory["id"], receipt["record"]["id"]);
    let batch = client.call(
        "mother_prepare_relationship",
        json!({"memoryId":memory["id"],
        "expectedRevision":memory["revision"],"createPerson":true,"createTarget":true}),
    );
    assert_eq!(
        batch["proposal"]["items"][3]["draft"]["predicate"],
        "mother:works_at"
    );
    let admission = client.call("mother_garden_propose", batch["proposal"].clone());
    assert_eq!(admission["status"], "pending");
}

#[test]
fn explicit_graph_store_without_v1_retains_eight_tools_on_ordinary_entrypoint() {
    let dir = tempfile::tempdir().unwrap();
    let (config, _, _) = configured(dir.path(), false, true);
    let mut client = Client::connect(&config);
    assert_eq!(client.tools().len(), 8);
    assert_eq!(
        client.call("mother_get_capabilities", json!({}))["v1"]["available"],
        false
    );
}
#[test]
fn unknown_backend_is_rejected_without_creating_a_database() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("absent.redb");
    let config = dir.path().join("unknown.private.json");
    std::fs::write(&config,serde_json::to_vec(&json!({"version":2,"backend":"unknown_engine","databasePath":database,"clientId":"synthetic","token":"ab".repeat(32)})).unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["mcp", "--config"])
        .arg(config)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!database.exists());
}

#[test]
fn multilingual_search_is_an_explicit_host_choice_and_fails_to_literal() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let model = dir.path().join("missing-e5");
    {
        let mut client = Client::with_profile(&config, Some("multilingual-e5-small"), &model);
        client.call("mother_write_record",json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"Teatime","content":"Green tea","status":"active","basis":"owner_statement"}}));
        let result = client.call("mother_search_context", json!({"query":"tea"}));
        assert_eq!(result["search"]["effectiveMode"], "literal");
        assert_eq!(result["records"].as_array().unwrap().len(), 1);
        let caps = client.call("mother_get_capabilities", json!({}));
        assert_eq!(
            caps["semanticIndex"]["model"]["id"],
            mother::embedding::E5_ID
        );
        assert_eq!(caps["semanticIndex"]["model"]["state"], "unavailable");
        assert!(!model.exists());
    }
    let mut client = Client::connect(&config);
    let caps = client.call("mother_get_capabilities", json!({}));
    assert_eq!(
        caps["semanticIndex"]["model"]["id"],
        mother::embedding::MODEL_ID
    );
    let result = client.result(
        "mother_search_context",
        json!({"query":"tea","profile":"multilingual-e5-small"}),
    );
    assert_eq!(result["isError"], true);
    drop(client);
    let mut invalid = Client::with_profile(&config, Some("not-a-profile"), &model);
    let caps = invalid.call("mother_get_capabilities", json!({}));
    assert_eq!(caps["semanticIndex"]["model"]["state"], "not_configured");
    assert!(
        caps["semanticIndex"]["model"]["error"]
            .as_str()
            .unwrap()
            .contains("MOTHER_SEARCH_PROFILE")
    );
}

fn check_cross_language_sources(client: &mut Client, workspace: &str, generation: &str) {
    let prefix = "Source: synthetic diary\n\n先週。";
    let sentence = "ユリカの犬の名前はモモ。";
    let content = format!("{prefix}{sentence}\n\n## Details\n- When: Friday");
    let saved = client.call(
        "mother_write_record",
        json!({
            "workspaceId":workspace, "generation":generation,
            "operationId":uuid::Uuid::new_v4().to_string(), "expectedRevision":0,
            "record":{"kind":"memory","title":"ユリカの犬","content":content,
                "status":"active","basis":"owner_statement"}
        }),
    );
    let id = &saved["record"]["id"];
    for (tool, field) in [
        ("mother_search_context", "query"),
        ("mother_query", "question"),
    ] {
        let page = client.call(tool, json!({(field):"Siapa nama anjing milik Yurika?"}));
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([id]),
            "{tool}"
        );
        let reason = &page["records"][0]["recallReason"];
        assert_eq!(reason["lexical"]["nameMatch"], "transcription");
        let proof = &reason["corroboration"];
        assert_eq!(proof["source"], "content");
        assert_eq!(proof["startByte"], prefix.len());
        assert_eq!(proof["endByte"], prefix.len() + sentence.len());
        let different = client.call(tool, json!({(field):"Siapa nama anjing milik Yuriko?"}));
        assert_eq!(different["search"]["answerEvidence"]["ids"], json!([]));
    }
    let current = client.call("mother_get_record", json!({"id":id}));
    assert_eq!(current["content"], content);
    assert_eq!(current["revision"], 1);
}

#[test]
fn paired_questions_quote_both_late_sentences_through_stdio_without_changing_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    let colour = "El paraguas de Alma es amarillo.";
    let price = "Luc a payé 28 euros pour le vélo.";
    let content = format!(
        "{}{price} {}{colour}",
        "🪴 Journal. ".repeat(200),
        "A quiet hour. ".repeat(25)
    );
    let saved = client.call("mother_write_record", json!({
        "workspaceId":workspace,"generation":generation,"expectedRevision":0,
        "operationId":uuid::Uuid::new_v4().to_string(),
        "record":{"kind":"memory","title":"Town square","content":content,"basis":"source","status":"active"}
    }));
    let id = &saved["record"]["id"];
    let question = "What colour is Alma's umbrella and how much did Luc pay for the bike?";
    for (tool, key) in [
        ("mother_search_context", "query"),
        ("mother_query", "question"),
    ] {
        let page = client.call(tool, json!({(key):question,"previewMaxChars":100}));
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([id]),
            "{tool}"
        );
        let row = &page["records"][0];
        assert_eq!(row["passages"][0]["text"], colour);
        assert_eq!(row["passages"][1]["text"], price);
        let hidden = client.call(tool, json!({(key):question,"previewMaxChars":0}));
        assert!(!hidden.to_string().contains("amarillo"));
        assert!(!hidden.to_string().contains("28 euros"));
    }
    let current = client.call("mother_get_record", json!({"id":id}));
    assert_eq!(current["content"], content);
    assert_eq!(current["revision"], 1);
}

#[test]
fn native_stdio_cites_original_cross_language_passages_without_an_encoder() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    check_cross_language_sources(&mut Client::connect(&config), &workspace, &generation);
}

#[test]
#[ignore = "requires an explicit verified local MiniLM directory"]
fn minilm_cites_original_cross_language_passages_through_native_stdio() {
    let model = std::env::var_os("MOTHER_EVAL_MODEL_DIR").expect("provide pinned MiniLM assets");
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::with_profile(&config, Some("minilm"), Path::new(&model));
    check_cross_language_sources(&mut client, &workspace, &generation);
    let page = client.call(
        "mother_query",
        json!({"question":"What is Yurika's dog called?"}),
    );
    assert_eq!(page["search"]["semanticUsed"], true);
}

#[test]
#[ignore = "requires an explicit verified local E5 directory"]
fn opt_in_e5_answers_through_the_native_stdio_host() {
    let model = std::env::var_os("MOTHER_EVAL_MODEL_DIR").expect("provide pinned E5 assets");
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client =
        Client::with_profile(&config, Some("multilingual-e5-small"), Path::new(&model));
    let saved = client.call("mother_write_record",json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"Lina's cat","content":"Lina's cat is named Pebble.","status":"active","basis":"owner_statement"}}));
    let answer = client.call(
        "mother_search_context",
        json!({"query":"Lina的猫叫什么名字？"}),
    );
    assert_eq!(answer["search"]["model"], mother::embedding::E5_ID);
    assert_eq!(answer["search"]["semanticUsed"], true);
    assert_eq!(
        answer["search"]["answerEvidence"]["ids"],
        json!([saved["record"]["id"]])
    );
    check_cross_language_sources(&mut client, &workspace, &generation);
}

#[test]
fn hosted_native_search_has_truthful_local_model_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let mut client = Client::connect(&config);
    client.call("mother_write_record",json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"Synthetic tea","content":"Green tea","status":"active","basis":"owner_statement"}}));
    let result = client.call(
        "mother_search_context",
        json!({"query":"tea","mode":"semantic"}),
    );
    assert_eq!(result["search"]["requestedMode"], "semantic");
    assert_eq!(result["search"]["effectiveMode"], "literal");
    assert_eq!(result["search"]["semanticUsed"], false);
    assert_eq!(result["records"].as_array().unwrap().len(), 1);
    assert!(!dir.path().join("semantic.sqlite").exists());
}

#[test]
fn multilingual_work_is_scoped_and_distinct_from_answers_over_stdio() {
    check_work(None);
}

#[test]
#[ignore = "requires the pinned local passage reader in MOTHER_EVAL_READER_DIR"]
fn opt_in_reader_cites_one_completed_step_through_stdio() {
    let dir = std::env::var_os("MOTHER_EVAL_READER_DIR").expect("provide pinned assets");
    check_work(Some(Path::new(&dir)));
}

fn check_work(reader: Option<&Path>) {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured_for(dir.path(), true, false, true);
    let mut client = Client::with_assets(&config, None, &dir.path().join("absent"), reader);
    let step = "A.R.C.H. was deployed to the cedar-stable branch.";
    let saved = client.call(
        "mother_checkpoint",
        json!({
            "workspaceId":workspace,"generation":generation,
            "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"checkpoint","status":"active","title":"A.R.C.H. release",
                "content":"We archived the checks.","completed":["Checks passed.",step],
                "openQuestions":["Should we deploy Birch-99 as well?"],"nextStep":"Plan Birch-99."}
        }),
    );
    let id = &saved["record"]["id"];
    let question = "A.R.C.H. 最终部署到哪个分支？";
    for page in [
        client.call(
            "mother_query",
            json!({"question":question,"kind":"checkpoint"}),
        ),
        client.call(
            "mother_search_context",
            json!({"query":question,"kind":"checkpoint","mode":"hybrid"}),
        ),
    ] {
        assert_eq!(&page["records"][0]["id"], id);
        assert_eq!(page["records"][0]["passage"]["text"], step);
        assert_eq!(page["records"][0]["passage"]["completedIndex"], 1);
        if reader.is_some() {
            assert_eq!(page["search"]["reader"]["state"], "supported");
            assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]));
            let proof = &page["records"][0]["recallReason"]["corroboration"];
            assert_eq!(proof["completedIndex"], 1);
            assert_eq!(proof["source"], "completed");
            assert_eq!(proof["endByte"], step.len());
        } else {
            assert_eq!(page["records"][0]["leadOnly"], "working_context");
            assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
        }
    }
    let personal = client.call("mother_query", json!({"question":question}));
    assert_eq!(personal["records"], json!([]));
    let next = client.call(
        "mother_query",
        json!({"question":"Birch-99 最终部署到哪个分支？","kind":"checkpoint"}),
    );
    assert_eq!(next["search"]["answerEvidence"]["ids"], json!([]));
    let current = client.call("mother_get_record", json!({"id":id}));
    assert_eq!(current["revision"], 1);
    assert_eq!(current["completed"][1], step);
}

#[test]
fn native_gardening_advertises_authority_and_commits_without_review() {
    let dir = tempfile::tempdir().unwrap();
    let (config, workspace, generation) = configured(dir.path(), true, false);
    let op = || uuid::Uuid::new_v4().to_string();
    {
        let store = GardenStore::open_active(dir.path().join("native.redb")).unwrap();
        store
            .set_gardening_policy(json!({"workspaceId":workspace,"generation":generation,
            "operationId":op(),"expectedRevision":0,"clientId":"native-client","mode":"autonomous",
            "operations":["addTags","classify"],"suspended":false,"personal":false,
            "unclassified":true,"workspaces":[]}))
            .unwrap();
    }
    let mut client = Client::connect(&config);
    let capabilities = client.call("mother_get_capabilities", json!({}));
    assert_eq!(capabilities["v1"]["memoryGardening"], 1);
    assert_eq!(capabilities["gardeningPolicy"]["automatic"], true);
    let tools = client.tools();
    for name in ["mother_gardening_scan", "mother_organize_memory"] {
        assert!(tools.iter().any(|t| t["name"] == name));
    }
    assert!(
        !tools
            .iter()
            .any(|t| t["name"] == "mother_set_gardening_policy")
    );
    let saved = client.call(
        "mother_write_record",
        json!({"workspaceId":workspace,
        "generation":generation,"operationId":op(),"expectedRevision":0,"record":{
            "kind":"memory","status":"active","title":"Glaze","content":"A blue bowl",
            "basis":"owner_statement"}}),
    );
    let id = &saved["record"]["id"];
    let scan = client.call("mother_gardening_scan", json!({"focus":"untagged"}));
    assert_eq!(scan["items"][0]["id"], *id);
    let edit = json!({"workspaceId":workspace,"generation":generation,"operationId":op(),
        "id":id,"expectedRevision":1,"add":["Ceramics"]});
    let changed = client.call("mother_tag_record", edit.clone());
    assert_eq!(changed["gardening"]["status"], "committed");
    assert!(changed.get("proposal").is_none());
    assert_eq!(
        client.call(
            "mother_get_receipt",
            json!({"operationId":edit["operationId"]})
        ),
        changed
    );
    let organized = client.call(
        "mother_organize_memory",
        json!({"workspaceId":workspace,
        "generation":generation,"operationId":op(),"id":id,"expectedRevision":2,
        "expectedCurationRevision":0,"action":"classify","space":"episode"}),
    );
    assert_eq!(organized["gardening"]["status"], "committed");
    assert_eq!(
        client.call("mother_get_record", json!({"id":id}))["tags"],
        json!(["ceramics"])
    );
}
