//! The read-only memory garden explorer: owner snapshot and loopback serving, on synthetic data.
use mother::{
    access::ClientAccess,
    contracts::Auth,
    garden::store::GardenStore,
    service::{LocalClient, ServiceClientConfig},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
};
use uuid::Uuid;

struct Garden {
    store: GardenStore,
    auth: Auth,
    workspace: String,
    generation: String,
}
impl Garden {
    fn new(path: &Path) -> Self {
        let workspace = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store = GardenStore::initialize(path, &workspace, &generation).unwrap();
        store.v1_initialize("Synthetic owner persona.").unwrap();
        let scopes = [
            "read",
            "memory:write",
            "decision:write",
            "task:write",
            "checkpoint:write",
            "artifact:write",
            "action:write",
        ]
        .map(String::from);
        let auth = store
            .v1_grant("synthetic-harness", &scopes, &ClientAccess::default(), None)
            .unwrap();
        Self {
            store,
            auth,
            workspace,
            generation,
        }
    }
    fn write(&self, id: Option<(&str, u64)>, record: Value) -> Value {
        let mut request = json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":0,"record":record});
        if let Some((id, revision)) = id {
            request["id"] = json!(id);
            request["expectedRevision"] = json!(revision);
        }
        self.store
            .v1_call(&self.auth, "mother_write_record", request)
            .unwrap()["record"]
            .clone()
    }
    fn call(&self, tool: &str, args: Value) {
        self.store.v1_call(&self.auth, tool, args).unwrap();
    }
}
fn memory(title: &str, content: &str) -> Value {
    json!({"kind":"memory","title":title,"content":content,"status":"active","basis":"owner_statement"})
}
fn id(record: &Value) -> &str {
    record["id"].as_str().unwrap()
}
fn find<'a>(view: &'a Value, id: &str) -> &'a Value {
    view["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap()
}

#[test]
fn snapshot_carries_pins_handoffs_links_and_history_without_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let tea = garden.write(None, memory("Synthetic tea", "Green tea."));
    let tea = garden.write(Some((id(&tea), 1)), memory("Synthetic tea", "Oolong tea."));
    let task = garden.write(
        None,
        json!({"kind":"task","title":"Synthetic errand","content":"Water the test bed.","status":"doing","references":[id(&tea)]}),
    );
    let note = garden.write(
        None,
        json!({"kind":"checkpoint","title":"Synthetic handoff","content":"Bed watered.","status":"active","nextStep":"Check tomorrow."}),
    );
    garden.call("mother_pin_record", json!({"id":id(&tea),"pinned":true}));
    garden.call(
        "mother_assign_task",
        json!({"id":id(&task),"assignee":"synthetic-harness"}),
    );

    let view = garden.store.v1_garden_view(500).unwrap();
    assert_eq!(
        (view["total"].clone(), view["shown"].clone()),
        (json!(3), json!(3))
    );
    assert_eq!(view["workspaceId"], json!(garden.workspace));
    assert_eq!(view["records"][0]["id"], tea["id"], "pinned records lead");

    let shown = find(&view, id(&tea));
    assert_eq!(shown["content"], "Oolong tea.");
    assert_eq!(shown["pinned"]["actor"], "synthetic-harness");
    let history = shown["history"].as_array().unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0]["changed"], Value::Null);
    assert_eq!(history[0]["excerpt"], "Green tea.");
    assert_eq!(history[1]["changed"], json!(["content"]));
    assert_eq!(history[1]["actor"], "synthetic-harness");

    let shown = find(&view, id(&task));
    assert_eq!(shown["references"], json!([id(&tea)]));
    assert_eq!(shown["assignment"]["assignee"], "synthetic-harness");
    assert_eq!(find(&view, id(&note))["nextStep"], "Check tomorrow.");

    let text = view.to_string();
    assert!(!text.contains(&garden.auth.token));
    assert!(!text.contains("Synthetic owner persona"));
}

#[test]
fn snapshot_is_bounded_and_requires_the_enabled_view() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let first = garden.write(None, memory("Synthetic first", "Oldest."));
    garden.call("mother_pin_record", json!({"id":id(&first),"pinned":true}));
    for n in 0..4 {
        garden.write(
            None,
            memory(&format!("Synthetic {n}"), &"long ".repeat(1_000)),
        );
    }
    let view = garden.store.v1_garden_view(2).unwrap();
    assert_eq!(
        (view["total"].clone(), view["shown"].clone()),
        (json!(5), json!(2))
    );
    assert_eq!(view["records"][0]["id"], first["id"]);
    let long = &view["records"][1];
    assert_eq!(long["truncated"], true);
    assert_eq!(long["content"].as_str().unwrap().len(), 4_000);
    for limit in [0, 2_001] {
        assert_eq!(
            garden.store.v1_garden_view(limit).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }

    let bare = GardenStore::initialize(
        dir.path().join("bare.redb"),
        &Uuid::new_v4().to_string(),
        &Uuid::new_v4().to_string(),
    )
    .unwrap();
    assert_eq!(
        bare.v1_garden_view(10).unwrap_err().code(),
        "COMPAT_NOT_INITIALIZED"
    );
}

fn query(clue: &str, area: &str) -> Value {
    json!({"clue":clue,"area":area,"includeKeepsakes":false,"offset":0})
}

#[test]
fn an_earlier_working_note_stays_out_of_story_history_but_remains_in_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let selected = json!({"format":"mother.selected-conversation.v1",
        "capturedAt":"2026-01-01T00:00:00Z",
        "originals":[{"speaker":"user","text":"Order the lanterns."}],
        "memorySpace":"working"});
    let note = garden.write(None, memory("Reminder", &selected.to_string()));
    let id = id(&note);
    garden.write(
        Some((id, 1)),
        memory("The parade", "We watched the lights together."),
    );
    let view = Some(mother::garden::MemoryView::Memories);
    let snapshot = garden.store.v1_garden_view_for(10, view).unwrap();
    let readings = garden.store.v1_garden_readers_for(&[id], view).unwrap();
    for row in [&snapshot["records"][0], &readings[0]] {
        assert_eq!(row["historyOmitted"], 1);
        assert_eq!(row["history"].as_array().unwrap().len(), 1);
        assert_eq!(row["history"][0]["revision"], 2);
        assert!(!row.to_string().contains("Order the lanterns"));
    }
    let original = garden.store.v1_garden_reader(id).unwrap();
    assert!(
        original["history"][0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("Order the lanterns")
    );
}

#[test]
fn memory_views_select_before_paging_without_reclassifying_or_widening_recall() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let story = garden.write(
        None,
        memory("Lantern release", "I felt proud of our first PR #42."),
    );
    let selected = json!({"format":"mother.selected-conversation.v1",
        "capturedAt":"2026-01-01T00:00:00Z",
        "originals":[{"speaker":"user","text":"Lantern errands. ".repeat(260)}],
        "memorySpace":"working"});
    let note = garden.write(None, memory("Lantern reminder", &selected.to_string()));
    let handoff = garden.write(
        None,
        json!({"kind":"checkpoint","title":"SDK-22 lantern",
        "content":"Restarted the MCP bridge.","status":"active","nextStep":"Run tests.",
        "references":[id(&story)]}),
    );
    let task = garden.write(
        None,
        json!({"kind":"task","title":"Lantern repair",
        "content":"Find tape.","status":"blocked"}),
    );
    garden.write(
        None,
        json!({"kind":"task","title":"Lantern painting",
        "content":"Finished.","status":"done"}),
    );
    garden.write(
        None,
        json!({"kind":"action","title":"Lantern order",
        "content":"Waiting.","status":"pending","destination":"synthetic"}),
    );
    let log = garden.write(None, memory("Lantern PR #42 merged", "Cargo check passed."));
    garden.call("mother_pin_record", json!({"id":id(&note),"pinned":true}));
    let search = |view: &str, offset, limit| {
        let mut args = query("lantern", "all");
        args["memoryView"] = json!(view);
        args["offset"] = json!(offset);
        args["limit"] = json!(limit);
        garden.store.v1_garden_search(args).unwrap()
    };
    let normal = search("memories", 0, 1);
    assert_eq!(normal["total"], 1);
    assert_eq!(normal["records"][0]["id"], story["id"]);
    assert!(normal["nextOffset"].is_null());
    let first = search("working", 0, 1);
    assert_eq!(first["total"], 4);
    assert_eq!(first["nextOffset"], 1);
    assert_eq!(first["records"][0]["id"], note["id"]);
    assert_eq!(first["records"][0]["truncated"], true);
    assert_eq!(first["records"][0]["memorySpace"], "working");
    let remaining = search("working", 1, 10);
    assert_eq!(remaining["shown"], 3);
    assert_eq!(find(&remaining, id(&handoff))["memorySpace"], "working");
    assert_eq!(find(&remaining, id(&task))["memorySpace"], "working");
    assert_eq!(search("all", 0, 20)["total"], 7);
    assert_eq!(find(&search("all", 0, 20), id(&log))["revision"], 1);
    let engine = mother::garden::v1_search::NativeSearch::new(dir.path().join("no-model"));
    let ask =
        |view: &str| json!({"question":"lantern","mode":"literal","memoryView":view,"limit":1});
    for (view, count) in [("memories", 1), ("working", 4), ("all", 7)] {
        let answer = engine.owner_query(&garden.store, ask(view)).unwrap();
        assert_eq!(answer["access"]["memoryView"], view);
        assert_eq!(answer["pagination"]["matchingRecords"], count);
    }
    let mut notes_only = ask("working");
    notes_only["kind"] = json!("memory");
    let answer = engine.owner_query(&garden.store, notes_only).unwrap();
    assert_eq!(answer["pagination"]["matchingRecords"], 1);
    assert_eq!(answer["records"][0]["id"], note["id"]);
    assert_eq!(answer["records"][0]["memorySpace"], "working");
    assert_eq!(answer["records"][0]["truncated"], true);
    let mut next = ask("working");
    next["cursor"] =
        engine.owner_query(&garden.store, next.clone()).unwrap()["pagination"]["nextCursor"]
            .clone();
    assert!(engine.owner_query(&garden.store, next.clone()).is_ok());
    next["memoryView"] = json!("all");
    assert!(engine.owner_query(&garden.store, next).is_err());
    assert!(
        engine
            .query(&garden.store, &garden.auth, ask("all"))
            .is_err()
    );
    assert_eq!(
        garden
            .store
            .v1_call(&garden.auth, "mother_get_record", json!({"id":id(&note)}))
            .unwrap(),
        note
    );
    garden.store.set_keepsake(id(&story), true).unwrap();
    assert_eq!(search("memories", 0, 10)["total"], 0);
    assert_eq!(
        search("working", 0, 10)["total"],
        3,
        "the dependent handoff stays hidden"
    );
    assert_eq!(
        engine.owner_query(&garden.store, ask("all")).unwrap()["pagination"]["matchingRecords"],
        5
    );
    for invalid in [json!("other"), Value::Null, json!(true)] {
        let mut q = query("", "all");
        q["memoryView"] = invalid.clone();
        assert_eq!(
            garden.store.v1_garden_search(q).unwrap_err().code(),
            "INVALID_INPUT"
        );
        let mut q = ask("all");
        q["memoryView"] = invalid;
        assert_eq!(
            engine.owner_query(&garden.store, q).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }
}

#[test]
fn engineering_logs_do_not_crowd_out_personal_stories_or_change_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let story = garden.write(
        None,
        memory(
            "My first pull request",
            "I felt proud when the Rust compiler finally accepted it.",
        ),
    );
    let milestone = garden.write(
        None,
        memory(
            "Fixed a Rust compiler error",
            "We celebrated over dinner. I was so proud.",
        ),
    );
    let mut report = memory("Fixed a Rust compiler error", "Cargo check passed.");
    report["tags"] = json!(["compiler-log"]);
    let log = garden.write(None, report);
    garden.call("mother_pin_record", json!({"id":id(&log),"pinned":true}));
    garden.write(
        None,
        json!({"kind":"checkpoint","title":"SDK-32 reconnect",
        "content":"Restarted the MCP bridge.","status":"active","nextStep":"Run tests.",
        "references":[id(&story)]}),
    );
    garden.write(None, memory("Merged PR #42", "CI passed."));

    let view = garden.store.v1_garden_view(2).unwrap();
    assert_eq!(view["total"], 2);
    assert_eq!(find(&view, id(&story))["title"], story["title"]);
    assert_eq!(find(&view, id(&milestone))["title"], milestone["title"]);
    let mut search = query("compiler", "all");
    search["limit"] = json!(1);
    let first = garden.store.v1_garden_search(search).unwrap();
    assert_eq!(first["total"], 2);
    assert_eq!(first["nextOffset"], 1);
    let reading = garden.store.v1_garden_reader(id(&story)).unwrap();
    assert_eq!(reading["referencedBy"], json!([]));
    assert!(garden.store.v1_garden_reader(id(&log)).is_err());

    let engine = mother::garden::v1_search::NativeSearch::new(dir.path().join("missing-model"));
    let question = json!({"question":"compiler","mode":"literal"});
    for result in [
        engine.owner_query(&garden.store, question.clone()).unwrap(),
        engine.query(&garden.store, &garden.auth, question).unwrap(),
    ] {
        assert_eq!(result["pagination"]["matchingRecords"], 2);
    }
    let call = |tool, args| garden.store.v1_call(&garden.auth, tool, args).unwrap();
    let overview = call("mother_get_context", json!({}));
    assert_eq!(overview["records"].as_array().unwrap().len(), 2);
    assert_eq!(overview["pinned"][0]["id"], id(&log));
    assert_eq!(overview["pinnedSummary"]["inactive"], 0);
    assert_eq!(call("mother_list_tags", json!({}))["total"], 0);
    assert_eq!(
        call("mother_find_moment", json!({"clue":"compiler"}))["records"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(call("mother_get_record", json!({"id":id(&log)})), log);
    assert_eq!(
        call("mother_get_context", json!({"kind":"checkpoint"}))["records"][0]["title"],
        "SDK-32 reconnect"
    );

    garden
        .store
        .set_memory_controls(json!({
            "workspaceId":garden.workspace,"generation":garden.generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "action":"classify","id":id(&log),"recordRevision":1,"destination":{"area":"personal"}
        }))
        .unwrap();
    assert_eq!(garden.store.v1_garden_view(2).unwrap()["total"], 3);
    assert_eq!(
        garden.store.v1_garden_reader(id(&log)).unwrap()["revision"],
        1
    );
}

#[test]
fn reading_filters_only_change_previews_not_inventory_pins_or_unsettled_work() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let log = garden.write(None, memory("GitHub deployment failed", "CI failed."));
    garden.call("mother_pin_record", json!({"id":id(&log),"pinned":true}));
    let task = garden.write(
        None,
        json!({"kind":"task","title":"Fix GitHub deployment","content":"Check CI.","status":"blocked"}),
    );
    let action = garden.write(
        None,
        json!({"kind":"action","title":"Restart MCP bridge","content":"Awaiting a reply.",
            "status":"pending","destination":"synthetic destination"}),
    );
    let context = |args| {
        garden
            .store
            .v1_call(&garden.auth, "mother_get_context", args)
            .unwrap()
    };
    let targeted = context(json!({"query":"GitHub"}));
    assert_eq!(targeted["inventory"]["totalRecords"], 3);
    assert_eq!(targeted["selection"]["matchingRecords"], 2);
    assert_eq!(targeted["unsettledWorkSummary"]["total"], 2);
    assert_eq!(find(&targeted, id(&log))["title"], log["title"]);
    for query in [json!({}), json!({"kind":"memory","query":"GitHub"})] {
        let filtered = context(query);
        assert_eq!(filtered["records"], json!([]));
        assert_eq!(filtered["pagination"]["matchingRecords"], 0);
        assert_eq!(filtered["inventory"], targeted["inventory"]);
        assert_eq!(filtered["pinned"][0]["id"], id(&log));
        assert_eq!(filtered["unsettledWorkSummary"]["total"], 2);
        let work = filtered["unsettledWork"].as_array().unwrap();
        for record in [&task, &action] {
            assert!(work.iter().any(|item| item["id"] == id(record)));
        }
    }
}

#[test]
fn recent_memories_use_save_dates_and_filter_before_paging() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let first = garden.write(None, memory("Pin", "Earlier"));
    garden.call("mother_pin_record", json!({"id":id(&first),"pinned":true}));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let latest = garden.write(None, memory("Later", "Recent"));
    let mut source = memory("Letter", "From a letter");
    source["basis"] = json!("source");
    garden.write(None, source);
    assert_eq!(
        garden.store.v1_garden_view(1).unwrap()["records"][0]["id"],
        first["id"]
    );
    let mut q = json!({"clue":"","area":"all","includeKeepsakes":false,"offset":0,
        "kind":"memory","basis":"owner_statement","order":"saved","limit":1});
    let recent = garden.store.v1_garden_search(q.clone()).unwrap();
    assert_eq!(recent["total"], 2);
    assert_eq!(recent["records"][0]["id"], latest["id"]);
    q["order"] = json!("unknown");
    assert!(garden.store.v1_garden_search(q).is_err());
}

#[test]
fn garden_search_reads_beyond_500_records_and_4000_utf16_units() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let planted: Vec<_> = (0..501)
        .map(|i| {
            garden.write(
                None,
                memory(&format!("Lantern {i}"), "A synthetic evening."),
            )
        })
        .collect();
    let content = json!({
        "format":"mother.selected-conversation.v1",
        "eventDate":"2016-02-29",
        "originals":[{"speaker":"user","author":"Writer","text":format!("{} Blue ticket at the pier. 我在海邊散步。","İ🚢".repeat(1500))}]
    }).to_string();
    let long = garden.write(None, memory("Journal", &content));
    garden.call("mother_pin_record", json!({"id":id(&long),"pinned":true}));
    garden
        .store
        .set_event_date(id(&long), Some("2016-03-01"))
        .unwrap();
    let snapshot = garden.store.v1_garden_view(500).unwrap();
    let preview = find(&snapshot, id(&long));
    assert_eq!(preview["areaSafe"], true);
    assert_eq!(preview["keepsakeSafe"], true);
    assert_eq!(preview["truncated"], true);
    assert!(!preview["content"].as_str().unwrap().contains("Blue"));
    assert_eq!(preview["capturedEventDate"], "2016-02-29");
    assert_eq!(preview["eventDate"]["value"], "2016-03-01");
    let absent = planted
        .iter()
        .find(|r| {
            !snapshot["records"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["id"] == r["id"])
        })
        .unwrap();
    let search = |clue: &str| garden.store.v1_garden_search(query(clue, "all")).unwrap();
    let old = search(absent["title"].as_str().unwrap());
    assert_eq!(old["total"], 1);
    let hit = &old["records"][0];
    assert_eq!(hit["id"], absent["id"]);
    assert_eq!(
        garden.store.v1_garden_reader(id(hit)).unwrap()["content"],
        absent["content"]
    );
    let page = search("show me the BLUE ticket");
    assert_eq!(page["generation"], garden.generation);
    assert_eq!(page["workspaceId"], garden.workspace);
    assert_eq!(page["total"], 1);
    let hit = find(&page, id(&long));
    assert_eq!(hit["matchedWords"], json!(["blue", "ticket"]));
    assert_eq!(hit["capturedEventDate"], "2016-02-29");
    assert!(
        hit["matchExcerpt"]
            .as_str()
            .unwrap()
            .contains("Blue ticket")
    );
    assert_eq!(hit["area"], "unclassified");
    assert_eq!(hit["content"], preview["content"]);
    assert_eq!(
        garden.store.v1_garden_reader(id(hit)).unwrap()["content"],
        content
    );
    assert_eq!(search("海邊")["records"][0]["id"], long["id"]);
    assert_eq!(search("blue accordion")["total"], 0);
    assert_eq!(search("show me")["total"], 0);
    assert_eq!(search("ante")["total"], 0);
    let first = search("lantern");
    assert_eq!(first["total"], 501);
    assert_eq!(first["shown"], 50);
    assert_eq!(first["nextOffset"], 50);
    let browse = search("");
    assert_eq!(browse["records"][0]["id"], long["id"]);
    assert_eq!(browse["records"][0]["matchedWords"], json!([]));
    let mut filtered = query("lantern", "all");
    filtered["kind"] = json!("memory");
    filtered["actor"] = json!("synthetic-harness");
    filtered["limit"] = json!(1);
    let selected = garden.store.v1_garden_search(filtered.clone()).unwrap();
    assert_eq!(selected["total"], 501);
    assert_eq!(selected["nextOffset"], 1);
    filtered["actor"] = json!("Synthetic-Harness");
    assert_eq!(
        garden.store.v1_garden_search(filtered.clone()).unwrap()["total"],
        0
    );
    filtered["actor"] = json!("synthetic-harness");
    filtered["kind"] = json!("checkpoint");
    assert_eq!(garden.store.v1_garden_search(filtered).unwrap()["total"], 0);
    let mut last = query("lantern", "all");
    last["offset"] = json!(500);
    let last = garden.store.v1_garden_search(last).unwrap();
    assert_eq!(last["shown"], 1);
    assert_eq!(last["nextOffset"], Value::Null);
    assert!(
        !first["records"]
            .as_array()
            .unwrap()
            .contains(&last["records"][0])
    );
    assert!(!page.to_string().contains(&garden.auth.token));
}

#[test]
fn garden_search_excludes_pending_retired_stale_and_out_of_area_records() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let home = garden.write(None, memory("Blue ticket", "Personal trip"));
    let job = garden.write(None, memory("Invoice", "The blue ticket was expensed."));
    let keepsake = garden.write(None, memory("Keepsake", "Blue ticket"));
    garden.call(
        "mother_propose_memory",
        json!({
            "workspaceId":garden.workspace,"generation":garden.generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "basis":"owner_statement","source":"Synthetic conversation",
            "record":memory("Pending","Blue ticket")
        }),
    );
    let retired = garden.write(None, memory("Withdrawn", "Blue ticket"));
    let reflection = |title: &str, source: &Value| {
        let mut draft = memory(title, "Blue ticket");
        draft["basis"] = json!("model_inference");
        draft["references"] = json!([id(source)]);
        garden.write(None, draft)
    };
    reflection("Summary", &retired);
    let mut draft = memory("Withdrawn", "Blue ticket");
    draft["status"] = json!("retracted");
    garden.write(Some((id(&retired), 1)), draft);
    let derived = reflection("Mixed reference", &home);
    garden.store.set_keepsake(id(&keepsake), true).unwrap();
    for (revision, (r, destination)) in [
        (&home, json!({"area":"personal"})),
        (&job, json!({"area":"work","workspace":"Ledger"})),
        (&derived, json!({"area":"work","workspace":"Ledger"})),
    ]
    .into_iter()
    .enumerate()
    {
        garden
            .store
            .set_memory_controls(json!({
                "workspaceId":garden.workspace,"generation":garden.generation,
                "operationId":Uuid::new_v4().to_string(),"expectedRevision":revision,
                "action":"classify","id":id(r),"recordRevision":1,"destination":destination
            }))
            .unwrap();
    }
    let view = garden.store.v1_garden_view(10).unwrap();
    assert_eq!(find(&view, id(&home))["area"], "personal");
    assert_eq!(find(&view, id(&job))["area"], "work");
    assert_eq!(find(&view, id(&home))["areaSafe"], true);
    assert_eq!(find(&view, id(&derived))["areaSafe"], false);
    assert_eq!(find(&view, id(&derived))["keepsakeSafe"], true);
    assert_eq!(find(&view, id(&retired))["areaSafe"], false);
    let reading = garden.store.v1_garden_reader(id(&home)).unwrap();
    assert_eq!(reading["area"], "personal");
    assert_eq!(reading["areaSafe"], true);
    assert_eq!(reading["witnessAccounts"][0]["area"], "work");
    assert_eq!(reading["witnessAccounts"][0]["areaSafe"], false);
    assert_eq!(reading["witnessAccounts"][0]["keepsakeSafe"], true);
    assert_eq!(reading["referencedBy"][0]["area"], "work");
    assert_eq!(reading["referencedBy"][0]["areaSafe"], false);
    assert_eq!(reading["referencedBy"][0]["keepsake"], false);
    let reading = garden.store.v1_garden_reader(id(&derived)).unwrap();
    assert_eq!(reading["areaSafe"], false);
    assert_eq!(reading["references"][0]["area"], "personal");
    assert_eq!(reading["references"][0]["areaSafe"], true);
    assert_eq!(reading["references"][0]["keepsake"], false);
    let search = |q| garden.store.v1_garden_search(q).unwrap();
    let before = garden.store.memory_controls_overview().unwrap();
    let page = search(query("blue ticket", "all"));
    assert_eq!(page["total"], 3);
    assert_eq!(page["records"][0]["id"], home["id"]);
    let work = search(query("", "work"));
    assert_eq!(work["total"], 1);
    assert_eq!(work["records"][0]["id"], job["id"]);
    let mut q = query("", "work");
    q["memoryView"] = json!("memories");
    let accounts = search(q.clone());
    assert_eq!(accounts["total"], 1);
    assert_eq!(accounts["records"][0]["id"], job["id"]);
    q["memoryView"] = json!("working");
    assert_eq!(search(q)["total"], 0);
    assert_eq!(search(query("", "personal"))["total"], 1);
    assert_eq!(search(query("", "mixed"))["total"], 0);
    assert_eq!(search(query("", "unclassified"))["total"], 0);
    let engine = mother::garden::v1_search::NativeSearch::new(dir.path().join("missing-model"));
    let ask = |area: &str| {
        engine
            .owner_query(&garden.store, json!({"question":"blue ticket","area":area}))
            .unwrap()
    };
    let result = ask("work");
    assert_eq!(result["search"]["reason"], "model_unavailable");
    assert_eq!(result["pagination"]["matchingRecords"], 1);
    assert_eq!(result["records"][0]["id"], job["id"]);
    assert_eq!(ask("personal")["records"][0]["id"], home["id"]);
    assert_eq!(ask("mixed")["records"], json!([]));
    assert_eq!(ask("unclassified")["records"], json!([]));
    assert_eq!(ask("all")["pagination"]["matchingRecords"], 3);
    assert_eq!(
        engine
            .owner_query(
                &garden.store,
                json!({"question":"blue ticket","area":"work","relatedTo":id(&home)})
            )
            .unwrap_err()
            .code(),
        "NOT_FOUND"
    );
    assert_eq!(engine.write_transactions(), 0);
    let mut explicit = query("blue ticket", "unclassified");
    explicit["includeKeepsakes"] = json!(true);
    let page = search(explicit);
    assert_eq!(page["total"], 1);
    assert_eq!(page["records"][0]["id"], keepsake["id"]);
    assert_eq!(garden.store.memory_controls_overview().unwrap(), before);
    garden.write(
        Some((id(&home), 1)),
        memory("Edited", "Blue ticket changed"),
    );
    assert_eq!(search(query("", "personal"))["total"], 0);
    assert_eq!(
        search(query("", "unclassified"))["records"][0]["id"],
        home["id"]
    );
    assert_eq!(search(query("", "all"))["total"], 2);
    for (key, value) in [
        ("limit", json!(0)),
        ("limit", json!(101)),
        ("offset", json!(-1)),
        ("clue", json!("é".repeat(161))),
        ("includeKeepsakes", json!("false")),
        ("area", json!("anything")),
        ("actor", json!("")),
        ("kind", json!("not-a-kind")),
        ("kind", Value::Null),
        ("unexpected", json!(true)),
    ] {
        let mut invalid = query("", "all");
        invalid[key] = value;
        assert_eq!(
            garden.store.v1_garden_search(invalid).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }
}

#[test]
fn garden_search_hides_keepsake_derivatives_in_all_areas_including_source_urls() {
    let dir = tempfile::tempdir().unwrap();
    let garden = Garden::new(&dir.path().join("garden.redb"));
    let keepsake = garden.write(None, memory("Journey", "An afternoon."));
    garden.store.set_keepsake(id(&keepsake), true).unwrap();
    let mut linked = memory("Journey extract", "The same afternoon.");
    linked["sources"] = json!([{
        "label":"Original", "uri":format!("https://example.test/records/{}", id(&keepsake))
    }]);
    let extract = garden.write(None, linked);
    for source in [&keepsake, &extract] {
        let mut reflection = memory("Journey reflection", "Travel notes.");
        reflection["basis"] = json!("model_inference");
        reflection["references"] = json!([id(source)]);
        let row = garden.write(None, reflection);
        let opened = garden.store.v1_garden_reader(id(&row)).unwrap();
        assert_eq!(opened["keepsakeSafe"], false);
        assert_eq!(opened["areaSafe"], true);
        assert_eq!(opened["references"][0]["keepsakeSafe"], false);
        assert_eq!(opened["witnessAccounts"][0]["keepsakeSafe"], false);
        assert_eq!(
            opened["references"][0]["keepsake"],
            id(source) == id(&keepsake)
        );
    }
    garden.call(
        "mother_pin_record",
        json!({"id":id(&extract),"pinned":true}),
    );
    let view = garden.store.v1_garden_view(1).unwrap();
    let preview = find(&view, id(&extract));
    assert_eq!(preview["keepsake"], false);
    assert_eq!(preview["keepsakeSafe"], false);
    assert_eq!(preview["areaSafe"], true);
    garden.write(None, memory("Journey", "An independent trip."));
    let engine = mother::garden::v1_search::NativeSearch::new(dir.path().join("missing-model"));
    for area in ["all", "unclassified"] {
        let answer = engine
            .owner_query(
                &garden.store,
                json!({"question":"journey","mode":"literal","area":area}),
            )
            .unwrap();
        assert_eq!(answer["pagination"]["matchingRecords"], 1);
        assert_eq!(answer["records"][0]["excerpt"], "An independent trip.");
        assert!(!answer.to_string().contains(id(&keepsake)));
        assert!(!answer.to_string().contains(id(&extract)));
        let mut scope = query("journey", area);
        let ordinary = garden.store.v1_garden_search(scope.clone()).unwrap();
        assert_eq!(ordinary["total"], 1);
        assert_eq!(ordinary["records"][0]["content"], "An independent trip.");
        scope["includeKeepsakes"] = json!(true);
        let explicit = garden.store.v1_garden_search(scope).unwrap();
        assert_eq!(explicit["total"], 5);
        assert_eq!(find(&explicit, id(&keepsake))["keepsake"], true);
    }
}

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn http(port: u16, request: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    let status = reply[9..12].parse().unwrap();
    (status, reply)
}

#[test]
fn command_serves_one_snapshot_on_loopback_and_releases_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("garden.redb");
    let garden = Garden::new(&db);
    let tea = garden.write(None, memory("Synthetic tea", "Green tea."));
    drop(garden);

    let mut child = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["garden", "explore", "--db"])
        .arg(&db)
        .env("MOTHER_HOME", dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let _running = Running(child);
    let started: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        (started["shown"].clone(), started["readOnly"].clone()),
        (json!(1), json!(true))
    );
    let url = started["url"].as_str().unwrap();
    let (address, launch) = url.split_once("/#").unwrap();
    let authority = address.strip_prefix("http://").unwrap();
    assert!(authority.starts_with("127.0.0.1:"));
    let port: u16 = authority.rsplit(':').next().unwrap().parse().unwrap();
    let get = |path: &str, extra: &str| {
        http(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\n{extra}\r\n"),
        )
    };

    GardenStore::open_active(&db).unwrap();

    let (status, page) = get("/", "");
    assert_eq!(status, 200);
    assert!(page.contains("Content-Security-Policy: default-src 'none'"));
    assert!(page.contains("Cache-Control: no-store"));
    assert!(
        !page.contains("https://"),
        "the page must not load anything from outside"
    );
    assert_eq!(get("/assets/index.js", "").0, 200);
    assert_eq!(get("/api/garden", "").0, 401);
    assert_eq!(
        get(
            "/api/garden",
            &format!("Authorization: Bearer {launch}\r\n")
        )
        .0,
        401
    );

    let post = |origin: &str| {
        http(
            port,
            &format!(
                "POST /api/session HTTP/1.1\r\nHost: {authority}\r\nOrigin: {origin}\r\nAuthorization: Bearer {launch}\r\nContent-Length: 0\r\n\r\n"
            ),
        )
    };
    assert_eq!(post("http://example.test").0, 403);
    let (status, reply) = post(address);
    assert_eq!(status, 200);
    let body: Value = serde_json::from_str(reply.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    let session = body["session"].as_str().unwrap();
    assert_eq!(post(address).0, 401, "the link works once");

    let (status, reply) = get(
        "/api/garden",
        &format!("Authorization: Bearer {session}\r\n"),
    );
    assert_eq!(status, 200);
    let view: Value = serde_json::from_str(reply.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(view["records"][0]["id"], tea["id"]);
    assert_eq!(
        http(
            port,
            &format!("GET /api/garden HTTP/1.1\r\nHost: other.example.test\r\nAuthorization: Bearer {session}\r\n\r\n")
        )
        .0,
        403
    );
}

#[test]
fn live_explorer_observes_writes_through_the_same_running_owner() {
    let parent = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let dir = tempfile::tempdir_in(parent).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let db = dir.path().join("garden.redb");
    let endpoint = dir.path().join("service.json");
    let garden = Garden::new(&db);
    let config = ServiceClientConfig {
        version: 3,
        backend: "garden_service".into(),
        endpoint_path: endpoint.clone(),
        workspace_id: garden.workspace,
        generation: garden.generation,
        client_id: garden.auth.client_id,
        token: garden.auth.token,
        conversation_id: None,
    };
    drop(garden.store);

    let mut child = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["garden", "service", "--db"])
        .arg(&db)
        .arg("--endpoint")
        .arg(&endpoint)
        .arg("--explore")
        .env("MOTHER_HOME", dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let _running = Running(child);
    let mut lines = (&mut stdout).lines();
    let owner: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let launch: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(launch["live"], true);
    let reopen = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["garden", "explore", "--endpoint"])
        .arg(&endpoint)
        .output()
        .unwrap();
    assert!(
        reopen.status.success(),
        "{}",
        String::from_utf8_lossy(&reopen.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&reopen.stdout).unwrap(),
        launch
    );
    assert!(GardenStore::open_active(&db).is_err());
    let (address, token) = launch["url"].as_str().unwrap().split_once("/#").unwrap();
    let authority = address.strip_prefix("http://").unwrap();
    let port = authority.rsplit(':').next().unwrap().parse().unwrap();

    let get = |path: &str, token: &str| {
        http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAuthorization: Bearer {token}\r\n\r\n"
            ),
        )
    };
    let parse = |(status, response): (u16, String)| -> Value {
        assert_eq!(status, 200);
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    assert_eq!(get("/api/garden", token).0, 401);
    let exchange = parse(http(
        port,
        &format!(
            "POST /api/session HTTP/1.1\r\nHost: {authority}\r\nOrigin: {address}\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n"
        ),
    ));
    let session = exchange["session"].as_str().unwrap();
    let initial = parse(get("/api/garden", session));
    let revision = initial["liveRevision"].as_str().unwrap();
    let poll = format!("/api/garden?since={revision}");
    assert_eq!(initial["shown"], 0);
    assert_eq!(parse(get(&poll, session)), json!({"unchanged":true}));

    let client = LocalClient::new(config).unwrap();
    let written = client
        .call(
            "mother_write_record",
            &json!({
                "workspaceId":owner["workspaceId"],"generation":owner["generation"],
                "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
                "record":memory("Live synthetic memory", "Written while the view is open.")
            }),
        )
        .unwrap();
    let after = parse(get(&poll, session));
    assert_eq!(after["records"][0]["id"], written["record"]["id"]);
    assert_ne!(after["liveRevision"], initial["liveRevision"]);
    let written_id = written["record"]["id"].as_str().unwrap();
    let search = |clue: &str| {
        let body = query(clue, "all").to_string();
        parse(http(
            port,
            &format!(
                "POST /api/garden/search HTTP/1.1\r\nHost: {authority}\r\nOrigin: {address}\r\nAuthorization: Bearer {session}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        ))
    };
    let results = search("synthetic open");
    assert_eq!(results["records"][0]["id"], written_id);
    assert_eq!(
        results["records"][0]["matchedWords"],
        json!(["synthetic", "open"])
    );
    assert_eq!(search("synthetic inaccessible")["total"], 0);
    let reading = parse(get(&format!("/api/garden/records/{written_id}"), session));
    assert_eq!(reading["content"], "Written while the view is open.");
    assert_eq!(reading["account"]["form"], "captured_paraphrase");
    assert_eq!(
        get(&format!("/api/garden/records/{}", Uuid::new_v4()), session).0,
        404
    );
    assert_eq!(
        get(&format!("/api/garden/records/{written_id}"), token).0,
        401
    );
    assert_eq!(after["liveMediaRevision"], initial["liveMediaRevision"]);
    assert_eq!(parse(get("/api/media", session))["images"], json!([]));
    let handoff = client.call("mother_write_record", &json!({
        "workspaceId":owner["workspaceId"],"generation":owner["generation"],
        "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"checkpoint","title":"SDK-22 reconnect","content":"Restarted the MCP bridge.",
        "status":"active","nextStep":"Check the next build.","references":[written_id]}
    })).unwrap();
    let handoff_id = id(&handoff["record"]);

    for suffix in ["", "?memoryView=memories"] {
        let normal = parse(get(&format!("/api/garden{suffix}"), session));
        assert_eq!(normal["records"][0]["id"], written_id);
        assert_eq!(normal["total"], 1);
        assert_eq!(normal["memoryView"], "memories");
        assert_eq!(
            get(
                &format!("/api/garden/records/{handoff_id}{suffix}"),
                session
            )
            .0,
            404
        );
        let story = parse(get(
            &format!("/api/garden/records/{written_id}{suffix}"),
            session,
        ));
        assert_eq!(story["referencedBy"], json!([]));
    }
    assert_eq!(search("reconnect")["total"], 0);
    for view in ["all", "working"] {
        assert_eq!(
            get(
                &format!("/api/garden/records/{handoff_id}?memoryView={view}"),
                session
            )
            .0,
            400
        );
        assert_eq!(
            get(&format!("/api/garden?memoryView={view}"), session).0,
            400
        );
    }
    for bad in [
        "memoryView=bogus",
        "memoryView=all&memoryView=working",
        "memoryView=",
    ] {
        assert_eq!(get(&format!("/api/garden?{bad}"), session).0, 400);
    }
    assert_eq!(
        client.info().service_id,
        owner["serviceId"].as_str().unwrap()
    );
}

/// Grow a synthetic garden for looking at the explorer by hand:
/// `MOTHER_EXPLORER_DEMO=<new file> cargo test --locked --test garden_explorer demo -- --ignored`
#[test]
#[ignore = "writes a synthetic demonstration garden to the path in MOTHER_EXPLORER_DEMO"]
fn demo_garden() {
    let path = std::env::var_os("MOTHER_EXPLORER_DEMO").expect("set MOTHER_EXPLORER_DEMO");
    let garden = Garden::new(Path::new(&path));
    let count: usize = std::env::var("MOTHER_EXPLORER_DEMO_RECORDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(60);
    let mut ids: Vec<String> = Vec::new();
    for n in 0..count {
        let link = if n % 3 == 0 && !ids.is_empty() {
            json!([ids[(n * 7) % ids.len()]])
        } else {
            json!([])
        };
        let title = format!("Synthetic record {n}");
        let content = format!(
            "Invented example text number {n}, written only to grow a demonstration garden."
        );
        let record = match n % 9 {
            0..=2 => {
                json!({"kind":"memory","title":title,"content":content,"status":if n % 27 == 2 {"retracted"} else {"active"},"basis":"owner_statement","references":link})
            }
            3 => {
                json!({"kind":"decision","title":title,"content":content,"status":(["proposed","confirmed","superseded"][n / 9 % 3]),"references":link})
            }
            4 | 5 => {
                json!({"kind":"task","title":title,"content":content,"status":(["todo","doing","blocked","done","cancelled"][n / 9 % 5]),"references":link})
            }
            6 => {
                json!({"kind":"checkpoint","title":title,"content":content,"status":"active","nextStep":"Invented next step.","references":link})
            }
            7 => {
                json!({"kind":"artifact","title":title,"content":content,"status":"active","mediaType":"text/plain","references":link})
            }
            _ => {
                json!({"kind":"action","title":title,"content":content,"status":(["pending","succeeded","failed","unknown"][n / 9 % 4]),"destination":"synthetic destination","references":link})
            }
        };
        let mut saved = garden.write(None, record.clone());
        for revision in 1..=(n % 4) as u64 {
            let mut next = record.clone();
            next["content"] = json!(format!("{content} Revised {revision}."));
            saved = garden.write(Some((id(&saved), revision)), next);
        }
        if n % 9 == 0 && n < 45 {
            garden.call("mother_pin_record", json!({"id":id(&saved),"pinned":true}));
        }
        if n % 9 == 4 && matches!(saved["status"].as_str(), Some("todo" | "doing" | "blocked")) {
            garden.call(
                "mother_assign_task",
                json!({"id":id(&saved),"assignee":"synthetic-harness"}),
            );
        }
        ids.push(id(&saved).to_owned());
    }
}
