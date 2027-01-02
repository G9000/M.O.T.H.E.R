//! Context retrieval, pagination, filtering and semantic indexing lifecycle over a
//! synthetic native workspace. No real records, models or network are used.
use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    embedding::EmbeddingProfile,
    error::{Error, Result},
    garden::{
        store::GardenStore,
        v1_search::{
            EncodedPassage, EncodedPassages, Encoder, LocalModel, NativeSearch, index_status,
            index_with, reset_index,
        },
    },
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
use uuid::Uuid;

struct Fixture {
    dir: tempfile::TempDir,
    store: GardenStore,
    workspace: String,
    generation: String,
    chatgpt: Auth,
    codex: Auth,
}

impl Fixture {
    fn new() -> Self {
        let dir =
            tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        let workspace = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store =
            GardenStore::initialize(dir.path().join("native.redb"), &workspace, &generation)
                .unwrap();
        store
            .v1_initialize(&"Synthetic persona paragraph. ".repeat(300))
            .unwrap();
        let scopes = ["read".to_owned(), "memory:write".to_owned()];
        let chatgpt = store
            .v1_grant("synthetic-chatgpt", &scopes, &ClientAccess::default(), None)
            .unwrap();
        let codex = store
            .v1_grant("synthetic-codex", &scopes, &ClientAccess::default(), None)
            .unwrap();
        Self {
            dir,
            store,
            workspace,
            generation,
            chatgpt,
            codex,
        }
    }
    fn write(&self, auth: &Auth, title: &str, basis: &str) -> Value {
        let request = json!({"workspaceId":self.workspace,"generation":self.generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","title":title,"content":format!("{title} happened in a synthetic story."),
                "status":"active","basis":basis}});
        self.store
            .v1_call(auth, "mother_write_record", request)
            .unwrap()["record"]
            .clone()
    }
    fn revise(&self, auth: &Auth, record: &Value, content: &str, status: &str) -> Value {
        let request = json!({"workspaceId":self.workspace,"generation":self.generation,
            "operationId":Uuid::new_v4().to_string(),"id":record["id"],"expectedRevision":record["revision"],
            "record":{"kind":"memory","title":record["title"],"content":content,"status":status,"basis":record["basis"]}});
        self.store
            .v1_call(auth, "mother_write_record", request)
            .unwrap()["record"]
            .clone()
    }
    fn context(&self, auth: &Auth, args: Value) -> Result<Value> {
        self.store.v1_call(auth, "mother_get_context", args)
    }
}

fn ids(page: &Value) -> Vec<String> {
    page["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn reviewed_project_correction_invalidates_only_linked_summaries() {
    let f = Fixture::new();
    let original = f.write(&f.chatgpt, "Lantern launch on Tuesday", "owner_statement");
    let other = f.write(
        &f.codex,
        "Lantern team recalls Wednesday",
        "owner_statement",
    );
    let derive = |source: &Value, title: &str| {
        f.store.v1_call(&f.codex,"mother_write_record",json!({"workspaceId":f.workspace,"generation":f.generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory",
            "title":title,"content":"Tuesday is the planned launch.","status":"active","basis":"model_inference","references":[source["id"]]}})).unwrap()["record"].clone()
    };
    let summary = derive(&original, "Lantern launch summary");
    let recap = derive(&summary, "Lantern weekly recap");
    let read_original = || {
        f.store
            .v1_call(
                &f.codex,
                "mother_read_original",
                json!({"source":"record","id":summary["id"],"maxResponseBytes":4096}),
            )
            .unwrap()
    };
    let canonical = read_original();
    assert_eq!(
        serde_json::from_str::<Value>(canonical["fragment"].as_str().unwrap()).unwrap(),
        summary
    );
    let encoder = Synthetic::default();
    assert_eq!(index_with(&f.store, &encoder, 8).unwrap().indexed, 4);
    f.store
        .v1_call(
            &f.codex,
            "mother_pin_record",
            json!({"id":summary["id"],"pinned":true}),
        )
        .unwrap();
    let review = |action: &str, content: &str| {
        let proposal = f.store.v1_call(&f.chatgpt,"mother_propose_memory",json!({"workspaceId":f.workspace,"generation":f.generation,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":1,"id":original["id"],
            "source":"Synthetic planning minutes","basis":"owner_statement","record":{"kind":"memory","title":"Lantern launch schedule",
            "content":content,"basis":"owner_statement","status":"active","sources":[{"label":"Synthetic planning minutes","uri":"https://example.test/lantern"}]}})).unwrap()["proposal"].clone();
        assert_eq!(proposal["actor"], "synthetic-chatgpt");
        assert_eq!(proposal["targetId"], original["id"]);
        f.store.v1_review_proposal(json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
            "proposalId":proposal["id"],"expectedRevision":1,"action":action})).unwrap()
    };
    let fetch = |auth: &Auth, r: &Value| {
        f.store
            .v1_call(auth, "mother_get_record", json!({"id":r["id"]}))
            .unwrap()
    };
    assert_eq!(review("dismiss", "Proposed Friday")["status"], "dismissed");
    assert!(fetch(&f.codex, &recap).get("sourceReview").is_none());
    let saved = review("save", "Launch on Thursday");
    assert_eq!(read_original(), canonical);
    let status = index_status(&f.store, Some(&f.codex), &encoder.profile()).unwrap();
    assert_eq!(status["eligibleRecords"], 2);
    assert_eq!(index_with(&f.store, &encoder, 8).unwrap().pruned, 3);
    assert_eq!(saved["receipt"]["record"]["revision"], 2);
    assert_eq!(saved["receipt"]["record"]["actor"], "@owner-review");
    let search = NativeSearch::new(f.dir.path().join("missing-model"));
    for auth in [&f.codex, &f.chatgpt] {
        let current = fetch(auth, &original);
        assert_eq!(current["content"], "Launch on Thursday");
        assert_eq!(current["sources"][0]["label"], "Synthetic planning minutes");
        let context = f.context(auth, json!({"order":"recent"})).unwrap();
        assert!(
            !context["pinned"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == summary["id"])
        );
        let found = search
            .search(&f.store, auth, json!({"mode":"literal","query":"Lantern"}))
            .unwrap();
        for page in [&context, &found] {
            let matched = ids(page);
            for r in [&other, &original] {
                assert!(matched.contains(&r["id"].as_str().unwrap().to_owned()));
            }
            for r in [&summary, &recap] {
                assert!(!matched.contains(&r["id"].as_str().unwrap().to_owned()));
            }
        }
        for r in [&summary, &recap] {
            let inspected = fetch(auth, r);
            assert_eq!(inspected["content"], r["content"]);
            assert_eq!(inspected["sourceReview"]["reason"], "revised_reference");
            assert_eq!(inspected["sourceReview"]["sourceId"], original["id"]);
        }
    }
    let past = f
        .store
        .v1_call(
            &f.codex,
            "mother_get_record_history",
            json!({"id":original["id"],"revision":1}),
        )
        .unwrap();
    assert_eq!(past["current"], false);
    assert_eq!(past["record"], original);
    assert_eq!(
        f.store
            .v1_garden_reader(summary["id"].as_str().unwrap())
            .unwrap()["sourceReview"]["sourceRevision"],
        2
    );
    let access = ClientAccess {
        mode: AccessMode::Shared,
        subject: Some("summary-guest".into()),
        records: vec![summary["id"].as_str().unwrap().to_owned()],
    };
    let guest = f
        .store
        .v1_grant("summary-guest", &["read".into()], &access, None)
        .unwrap();
    let shared = fetch(&guest, &summary);
    assert_eq!(
        shared["sourceReview"],
        json!({"state":"needs_review","reason":"unverified_reference"})
    );
    assert!(
        !shared
            .to_string()
            .contains(original["id"].as_str().unwrap())
    );
}

#[test]
fn gardening_summary_uses_the_reviewed_revision_even_with_identical_timestamps() {
    #[derive(Debug)]
    struct FixedClock;
    impl mother::garden::store::Clock for FixedClock {
        fn now(&self) -> chrono::DateTime<chrono::Utc> {
            "2090-01-01T12:00:00Z".parse().unwrap()
        }
    }
    let mut f = Fixture::new();
    drop(f.store);
    f.store = GardenStore::open_with_clock(
        f.dir.path().join("native.redb"),
        std::sync::Arc::new(FixedClock),
    )
    .unwrap();
    let first = f.write(&f.codex, "Lantern timetable", "owner_statement");
    let source = f.revise(&f.codex, &first, "Launch on Thursday", "active");
    let id = source["id"].as_str().unwrap();
    let evidence = mother::gardening::source([(id, 2)]);
    let proposal=f.store.v1_call(&f.chatgpt,"mother_propose_memory",json!({
        "workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":0,"source":evidence,"basis":"model_inference",
        "record":{"kind":"memory","title":"Lantern schedule summary","content":"Launch is scheduled for Thursday.",
            "status":"active","basis":"model_inference","references":[id]}
    })).unwrap();
    let saved=f.store.v1_review_proposal(json!({"workspaceId":f.workspace,"generation":f.generation,
        "operationId":Uuid::new_v4().to_string(),"proposalId":proposal["proposal"]["id"],"expectedRevision":1,"action":"save"})).unwrap();
    let summary = &saved["receipt"]["record"];
    assert_eq!(source["updatedAt"], summary["updatedAt"]);
    let fetch = || {
        f.store
            .v1_call(&f.codex, "mother_get_record", json!({"id":summary["id"]}))
            .unwrap()
    };
    assert!(fetch().get("sourceReview").is_none());
    f.revise(&f.codex, &source, "Archived timetable", "retracted");
    assert_eq!(
        fetch()["sourceReview"],
        json!({"state":"needs_review","reason":"retired_reference","sourceId":id,"sourceRevision":3})
    );
}

#[test]
fn explicit_budget_requires_valid_size_and_pageable_order() {
    let f = Fixture::new();
    let auth = &f.codex;
    assert_eq!(
        f.context(auth, json!({})).unwrap()["pagination"]["order"],
        "balanced"
    );
    assert_eq!(
        f.context(auth, json!({"maxResponseBytes":4096})).unwrap()["pagination"]["order"],
        "recent"
    );
    assert_eq!(
        f.context(auth, json!({"maxResponseBytes":12288,"order":"created"}))
            .unwrap()["pagination"]["order"],
        "created"
    );
    assert_eq!(
        f.context(auth, json!({"maxResponseBytes":4096,"order":"balanced"}))
            .unwrap_err()
            .code(),
        "INVALID_INPUT"
    );
    for invalid in [
        json!(4095),
        json!(12289),
        json!(4096.5),
        json!("6000"),
        Value::Null,
    ] {
        for (tool, mut args) in [
            ("mother_get_context", json!({})),
            (
                "mother_search_context",
                json!({"query":"sample","mode":"literal"}),
            ),
        ] {
            args["maxResponseBytes"] = invalid.clone();
            assert_eq!(
                f.store.v1_call(auth, tool, args).unwrap_err().code(),
                "INVALID_INPUT"
            );
        }
    }
}

#[test]
fn project_visits_compare_exact_seen_revisions_and_respect_current_grants() {
    let f = Fixture::new();
    let writer = f
        .store
        .v1_grant(
            "work-writer",
            &["read", "decision:write", "task:write", "checkpoint:write"].map(String::from),
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let create = |record| {
        f.store.v1_call(&writer,"mother_write_record",json!({
        "workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":0,"record":record})).unwrap()["record"].clone()
    };
    let decision = create(
        json!({"kind":"decision","title":"North Star launch","content":"Use a local build","status":"confirmed"}),
    );
    create(
        json!({"kind":"decision","title":"North Star idea","content":"Switch the build","status":"proposed"}),
    );
    let checkpoint = create(
        json!({"kind":"checkpoint","title":"North-Star progress","content":"Build completed","status":"active","nextStep":"Test installation"}),
    );
    let task = create(
        json!({"kind":"task","title":"Inspect delivery","content":"North Star packaging","status":"blocked"}),
    );
    f.write(&f.codex, "North Starling excluded", "source");
    let memory = f.write(&f.chatgpt, "North Star meeting", "source");
    let resume = |auth| {
        f.store
            .v1_call(
                auth,
                "mother_project_resume",
                json!({"project":"NORTH star"}),
            )
            .unwrap()
    };
    let mark = |auth, seen| {
        f.store.v1_call(auth,"mother_mark_project_seen",json!({"project":"north-star","workspaceId":f.workspace,"generation":f.generation,"seen":seen}))
    };
    let first = resume(&f.codex);
    assert_eq!(first["matchingRecords"], 5);
    assert_eq!(first["confirmedDecision"]["id"], decision["id"]);
    assert_eq!(first["checkpoint"]["id"], checkpoint["id"]);
    assert_eq!(first["openTask"]["id"], task["id"]);
    assert_eq!(first["remaining"], 2);
    let ack = |page: &Value| {
        Value::Array(
            page["changes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["seen"].clone())
                .collect(),
        )
    };
    mark(&f.codex, ack(&first)).unwrap();
    mark(&f.codex, ack(&resume(&f.codex))).unwrap();
    assert_eq!(resume(&f.codex)["changes"], json!([]));
    assert_eq!(resume(&f.chatgpt)["hasPreviousVisit"], false);
    let second = f.revise(&f.chatgpt, &memory, "Intermediate wording", "active");
    f.revise(&f.chatgpt, &second, "Corrected account", "active");
    let diff = &resume(&f.codex)["changes"][0];
    assert_eq!(diff["before"]["revision"], 1);
    assert_eq!(diff["current"]["revision"], 3);
    assert_eq!(diff["wording"]["after"], "Corrected account");
    mark(&f.codex, json!([diff["seen"]])).unwrap();
    mark(&f.codex, json!([{"id":memory["id"],"revision":1}])).unwrap();
    assert_eq!(resume(&f.codex)["changes"], json!([]));
    let guest = f
        .store
        .v1_grant(
            "shared-visitor",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("sample-reader".into()),
                records: vec![memory["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    let restricted = resume(&guest);
    assert_eq!(restricted["matchingRecords"], 1);
    assert!(restricted["changes"][0]["before"].is_null());
    assert!(!restricted.to_string().contains("Intermediate wording"));
    assert!(
        mark(
            &guest,
            json!([{"id":memory["id"],"revision":3},{"id":task["id"],"revision":1}])
        )
        .is_err()
    );
    assert_eq!(resume(&guest)["hasPreviousVisit"], false);
}

#[test]
fn aliases_keepsakes_and_clues_follow_grants_and_saved_positions() {
    let f = Fixture::new();
    let r = f.write(&f.chatgpt, "Hearth lantern rehearsal", "owner_statement");
    let other = f.write(&f.chatgpt, "Paperweight rehearsal", "source");
    let id = r["id"].as_str().unwrap();
    let resume = |project| {
        f.store
            .v1_call(
                &f.codex,
                "mother_project_resume",
                json!({"project":project}),
            )
            .unwrap()
    };
    let seen = resume("hearth")["changes"][0]["seen"].clone();
    f.store.v1_call(&f.codex,"mother_mark_project_seen",json!({"workspaceId":f.workspace,"generation":f.generation,"project":"hearth","seen":[seen]})).unwrap();
    f.store.project_alias("Ember", "Hearth", false).unwrap();
    assert!(f.store.project_alias("Hearth", "Ember", false).is_err());
    assert_eq!(resume("ember")["changes"], json!([]));
    assert_eq!(resume("ember")["matchingRecords"], 1);
    let search = || {
        f.store
            .v1_call(
                &f.codex,
                "mother_search_context",
                json!({"query":"Ember","mode":"literal"}),
            )
            .unwrap()
    };
    assert_eq!(
        search()["records"][0]["recallReason"]["lexical"]["projectName"],
        "hearth"
    );
    assert_eq!(
        f.context(&f.codex, json!({"query":"Ember"})).unwrap()["records"][0]["id"],
        id
    );
    let guest = f
        .store
        .v1_grant(
            "visitor",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("visitor".into()),
                records: vec![other["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    let find = |auth: &Auth, include| {
        f.store.v1_call(auth,"mother_find_moment",json!({"clue":"show me the day of the lantern rehearsal","includeKeepsakes":include})).unwrap()
    };
    assert!(find(&f.codex, false)["records"][0]["eventDate"].is_null());
    f.store.set_event_date(id, Some("2024-02-29")).unwrap();
    assert!(f.store.set_event_date(id, Some("2023-02-29")).is_err());
    f.store.set_keepsake(id, true).unwrap();
    for auth in [&f.chatgpt, &f.codex] {
        assert!(!ids(&f.context(auth, json!({})).unwrap()).contains(&id.to_string()));
        assert!(!ids(&find(auth, false)).contains(&id.to_string()));
        let moment = &find(auth, true)["records"][0];
        assert_eq!(moment["id"], id);
        assert_eq!(moment["recordedAt"], r["createdAt"]);
        assert_eq!(moment["eventDate"]["value"], "2024-02-29");
    }
    assert!(!ids(&find(&guest, true)).contains(&id.to_string()));
    assert_eq!(resume("hearth")["matchingRecords"], 0);
    assert_eq!(search()["records"], json!([]));
    assert_eq!(f.store.v1_garden_reader(id).unwrap()["keepsake"], true);
    assert_eq!(
        f.store.v1_export().unwrap_err().code(),
        "FULL_BACKUP_REQUIRED"
    );
    f.store.set_keepsake(id, false).unwrap();
    assert_eq!(resume("ember")["matchingRecords"], 1);
    f.store.project_alias("Ember", "Hearth", true).unwrap();
    assert_eq!(resume("ember")["matchingRecords"], 0);
    assert_eq!(resume("hearth")["changes"], json!([]));
}

/// Follow `nextCursor` until `hasMore` is false, collecting every returned ID.
fn enumerate(f: &Fixture, auth: &Auth, mut args: Value) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..1000 {
        let page = f.context(auth, args.clone()).unwrap();
        seen.extend(ids(&page));
        if page["pagination"]["hasMore"] == false {
            return seen;
        }
        args["cursor"] = page["pagination"]["nextCursor"].clone();
    }
    panic!("pagination did not terminate");
}

#[test]
fn actor_filtered_pages_enumerate_every_record_once_in_stable_order() {
    let f = Fixture::new();
    let mut chatgpt = HashSet::new();
    for i in 0..140 {
        chatgpt.insert(
            f.write(
                &f.chatgpt,
                &format!("ChatGPT memory {i}"),
                "owner_statement",
            )["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
        if i % 2 == 0 {
            f.write(&f.codex, &format!("Codex memory {i}"), "model_inference");
        }
    }
    for order in ["created", "recent"] {
        let seen = enumerate(
            &f,
            &f.codex,
            json!({"kind":"memory","actor":"synthetic-chatgpt","limit":25,"order":order,
                "includePersona":false,"includePinned":false,"previewMaxChars":300}),
        );
        assert_eq!(seen.len(), 140, "{order}: no record skipped or repeated");
        assert_eq!(seen.iter().cloned().collect::<HashSet<_>>(), chatgpt);
    }
    let first = f
        .context(
            &f.chatgpt,
            json!({"kind":"memory","actor":"synthetic-chatgpt","limit":25,"includePersona":false,"includePinned":false,"previewMaxChars":300}),
        )
        .unwrap();
    assert_eq!(first["pagination"]["order"], "recent");
    assert_eq!(first["pagination"]["matchingRecords"], 140);
    assert_eq!(first["pagination"]["returnedRecords"], 25);
    assert_eq!(first["pagination"]["hasMore"], true);
    assert_eq!(first["contextSections"]["persona"], "excluded");
    assert_eq!(first["contextSections"]["pinned"], "excluded");
    assert!(first.get("persona").is_none());
    assert!(
        first["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["actor"] == "synthetic-chatgpt"
                && r["excerpt"].as_str().unwrap().encode_utf16().count() <= 300)
    );
    let inferred = enumerate(
        &f,
        &f.chatgpt,
        json!({"basis":"model_inference","order":"created","limit":100}),
    );
    assert_eq!(inferred.len(), 70);
    let repeat = f
        .context(
            &f.chatgpt,
            json!({"kind":"memory","actor":"synthetic-chatgpt","limit":25,"includePersona":false,"includePinned":false,"previewMaxChars":300}),
        )
        .unwrap();
    assert_eq!(ids(&first), ids(&repeat), "stable ordering");
}

#[test]
fn concurrent_changes_during_pagination_are_reported_not_skipped() {
    let f = Fixture::new();
    let mut records = Vec::new();
    for i in 0..30 {
        records.push(f.write(&f.chatgpt, &format!("Story {i}"), "owner_statement"));
    }
    for order in ["recent", "created"] {
        let args = json!({"kind":"memory","order":order,"limit":10});
        let first = f.context(&f.chatgpt, args.clone()).unwrap();
        let shown: HashSet<String> = ids(&first).into_iter().collect();
        let unseen = records
            .iter()
            .find(|r| !shown.contains(r["id"].as_str().unwrap()))
            .unwrap()
            .clone();
        let revised = f.revise(&f.chatgpt, &unseen, "Revised while paging", "active");
        let added = f.write(&f.chatgpt, &format!("Added during {order}"), "source");
        let retired = records
            .iter()
            .rev()
            .find(|r| !shown.contains(r["id"].as_str().unwrap()) && r["id"] != unseen["id"])
            .unwrap()
            .clone();
        let current = f
            .store
            .v1_call(&f.chatgpt, "mother_get_record", json!({"id":retired["id"]}))
            .unwrap();
        f.revise(&f.chatgpt, &current, "Retracted", "retracted");
        let mut seen: Vec<String> = ids(&first);
        let mut changed = Vec::new();
        let mut next = args.clone();
        next["cursor"] = first["pagination"]["nextCursor"].clone();
        loop {
            let page = f.context(&f.chatgpt, next.clone()).unwrap();
            seen.extend(ids(&page));
            for c in page["pagination"]["changed"].as_array().unwrap() {
                changed.push(c["id"].as_str().unwrap().to_owned());
            }
            if page["pagination"]["hasMore"] == false {
                break;
            }
            next["cursor"] = page["pagination"]["nextCursor"].clone();
        }
        let unique: HashSet<_> = seen.iter().cloned().collect();
        assert_eq!(unique.len(), seen.len(), "{order}: a record repeated");
        let revised_id = revised["id"].as_str().unwrap().to_owned();
        let added_id = added["id"].as_str().unwrap().to_owned();
        assert!(
            unique.contains(&revised_id) || changed.contains(&revised_id),
            "{order}: revised record lost"
        );
        assert!(
            unique.contains(&added_id) || changed.contains(&added_id),
            "{order}: added record lost"
        );
        assert!(!unique.contains(retired["id"].as_str().unwrap()));
        records.retain(|r| r["id"] != retired["id"]);
        records.push(added);
        for r in records.iter_mut() {
            *r = f
                .store
                .v1_call(&f.chatgpt, "mother_get_record", json!({"id":r["id"]}))
                .unwrap();
        }
    }
}

#[test]
fn cursors_are_bound_to_their_query_and_client() {
    let f = Fixture::new();
    for i in 0..5 {
        f.write(&f.chatgpt, &format!("Bound {i}"), "owner_statement");
    }
    let page = f
        .context(&f.chatgpt, json!({"order":"created","limit":2}))
        .unwrap();
    let cursor = page["pagination"]["nextCursor"].clone();
    let other_filter = f.context(
        &f.chatgpt,
        json!({"order":"created","limit":2,"actor":"synthetic-codex","cursor":cursor}),
    );
    assert_eq!(other_filter.unwrap_err().code(), "INVALID_INPUT");
    let other_client = f.context(
        &f.codex,
        json!({"order":"created","limit":2,"cursor":cursor}),
    );
    assert_eq!(other_client.unwrap_err().code(), "INVALID_INPUT");
    let tampered = f.context(
        &f.chatgpt,
        json!({"order":"created","limit":2,"cursor":"not-a-cursor"}),
    );
    assert_eq!(tampered.unwrap_err().code(), "INVALID_INPUT");
    let historical = f.context(&f.chatgpt, json!({"status":"retracted"}));
    assert_eq!(historical.unwrap_err().code(), "INVALID_INPUT");
    let balanced = f.context(&f.chatgpt, json!({})).unwrap();
    assert_eq!(balanced["pagination"]["order"], "balanced");
    assert!(balanced["pagination"]["nextCursor"].is_null());
    assert_eq!(balanced["contextSections"]["persona"], "included");
}

#[test]
fn shared_clients_paginate_only_their_granted_records() {
    let f = Fixture::new();
    let mut granted = Vec::new();
    for i in 0..12 {
        let r = f.write(&f.chatgpt, &format!("Shared {i}"), "owner_statement");
        if i % 3 == 0 {
            granted.push(r["id"].as_str().unwrap().to_owned());
        }
    }
    let access = ClientAccess {
        mode: AccessMode::Shared,
        subject: Some("synthetic-guest".into()),
        records: granted.clone(),
    };
    let guest = f
        .store
        .v1_grant("synthetic-guest", &["read".into()], &access, None)
        .unwrap();
    let seen = enumerate(
        &f,
        &guest,
        json!({"order":"created","limit":2,"actor":"synthetic-chatgpt"}),
    );
    assert_eq!(
        seen.into_iter().collect::<HashSet<_>>(),
        granted.into_iter().collect::<HashSet<_>>()
    );
    let page = f.context(&guest, json!({"order":"created"})).unwrap();
    assert!(page.get("persona").is_none());
    assert_eq!(page["pagination"]["matchingRecords"], 4);
}

#[derive(Default)]
struct Synthetic {
    passages: AtomicUsize,
    fail: AtomicBool,
    alternate: bool,
}
impl Encoder for Synthetic {
    fn profile(&self) -> EmbeddingProfile {
        EmbeddingProfile {
            version: 1,
            model: "test:deterministic-v1".into(),
            profile: if self.alternate {
                "test:passages-v2"
            } else {
                "test:passages-v1"
            }
            .into(),
            dimensions: 2,
        }
    }
    fn query(&self, _: &str) -> Result<Vec<f32>> {
        Ok(vec![1., 0.])
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Error::domain("MODEL_UNAVAILABLE", "synthetic failure"));
        }
        self.passages.fetch_add(1, Ordering::SeqCst);
        Ok(EncodedPassages {
            partial: false,
            passages: vec![EncodedPassage {
                start: 0,
                end: text.len(),
                values: vec![1., 0.],
            }],
        })
    }
}

#[test]
fn profiles_scope_retries_revisions_pruning_and_page_continuations() {
    let f = Fixture::new();
    let first = f.write(&f.codex, "Ochre weekend", "owner_statement");
    f.write(&f.chatgpt, "Copper weekend", "owner_statement");
    let a = Synthetic::default();
    let b = Synthetic {
        alternate: true,
        ..Synthetic::default()
    };
    b.fail.store(true, Ordering::SeqCst);
    let status = |encoder: &Synthetic| index_status(&f.store, None, &encoder.profile()).unwrap();
    assert_eq!(index_with(&f.store, &b, 8).unwrap().failed, 2);
    assert_eq!(status(&b)["failedRecords"], 2);
    assert!(status(&b)["lastError"].is_string());
    let scoped = index_status(&f.store, Some(&f.chatgpt), &b.profile()).unwrap();
    assert!(scoped["lastError"].is_null());
    assert_eq!(scoped["failures"][0]["error"], "MODEL_UNAVAILABLE");
    assert_eq!(status(&a)["failedRecords"], 0);
    assert_eq!(index_with(&f.store, &a, 8).unwrap().indexed, 2);
    assert_eq!(status(&b)["failedRecords"], 2);
    b.fail.store(false, Ordering::SeqCst);
    let updated = f.revise(&f.codex, &first, "Ochre Sunday", "active");
    assert_eq!(index_with(&f.store, &b, 8).unwrap().indexed, 1);
    assert_eq!(index_with(&f.store, &a, 8).unwrap().pruned, 1);
    assert_eq!(status(&b)["indexedRecords"], 1);
    assert_eq!(status(&b)["vectorPassages"], 1);
    assert!(status(&b)["vectorRowBytes"].as_u64().unwrap() > 0);
    let restricted = index_status(&f.store, Some(&f.codex), &b.profile()).unwrap();
    assert!(restricted.get("vectorRowBytes").is_none());
    assert!(restricted.get("vectorPassages").is_none());

    let search = NativeSearch::new(f.dir.path().join("absent"));
    let page = |encoder: &Synthetic, cursor: Option<&Value>| {
        let mut request = json!({"query":"weekend","mode":"semantic","limit":1});
        if let Some(cursor) = cursor {
            request["cursor"] = cursor.clone();
        }
        search.search_with(&f.store, &f.codex, request, encoder)
    };
    let left = page(&a, None).unwrap();
    let right = page(&b, None).unwrap();
    assert_eq!(left["search"]["indexedRecords"], 2);
    assert_eq!(right["search"]["indexedRecords"], 2);
    let cursor = &left["pagination"]["nextCursor"];
    assert!(cursor.is_string());
    assert_eq!(page(&b, Some(cursor)).unwrap_err().code(), "CURSOR_STALE");
    assert_eq!(ids(&page(&a, Some(cursor)).unwrap()).len(), 1);
    f.revise(&f.codex, &updated, "Withdrawn", "retracted");
    for encoder in [&a, &b] {
        assert_eq!(index_with(&f.store, encoder, 8).unwrap().pruned, 1);
        assert_eq!(status(encoder)["indexedRecords"], 1);
        assert!(
            !ids(&page(encoder, None).unwrap())
                .contains(&updated["id"].as_str().unwrap().to_owned())
        );
    }
}

#[test]
fn missing_explicit_profile_uses_literal_fallback_and_preserves_grants() {
    let f = Fixture::new();
    let visible = f.write(&f.codex, "Copper weekend", "owner_statement");
    f.write(&f.chatgpt, "Copper weekend plans", "owner_statement");
    let shared = f
        .store
        .v1_grant(
            "limited-agent",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("limited-agent".into()),
                records: vec![visible["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    for choice in [LocalModel::MiniLm, LocalModel::MultilingualE5] {
        let search = NativeSearch::with_model(f.dir.path().join("absent"), choice);
        let state = search.index_status(&f.store, Some(&shared)).unwrap();
        assert_eq!(state["model"]["id"], choice.id());
        assert_eq!(state["model"]["profile"], choice.profile().profile);
        assert_eq!(state["eligibleRecords"], 1);
        let page = search
            .search(
                &f.store,
                &shared,
                json!({"query":"Copper weekend","mode":"hybrid"}),
            )
            .unwrap();
        assert_eq!(page["search"]["effectiveMode"], "literal");
        assert_eq!(page["search"]["reason"], "model_unavailable");
        assert_eq!(page["search"]["semanticUsed"], false);
        assert_eq!(ids(&page), vec![visible["id"].as_str().unwrap()]);
        assert_eq!(
            search.index_next(&f.store).unwrap_err().code(),
            "MODEL_UNAVAILABLE"
        );
        assert_eq!(
            search.index_status(&f.store, None).unwrap()["model"]["state"],
            "unavailable"
        );
        assert!(
            search
                .search(
                    &f.store,
                    &shared,
                    json!({"query":"Copper weekend","model":"e5"})
                )
                .is_err()
        );
    }
}

#[test]
fn background_indexing_is_incremental_durable_and_independent_of_searches() {
    let mut f = Fixture::new();
    let mut records = Vec::new();
    for i in 0..20 {
        records.push(f.write(&f.chatgpt, &format!("Indexed {i}"), "owner_statement"));
    }
    let encoder = Synthetic::default();
    let profile = encoder.profile();
    let status = index_status(&f.store, None, &profile).unwrap();
    assert_eq!(status["eligibleRecords"], 20);
    assert_eq!(status["pendingRecords"], 20);
    let mut steps = 0;
    while index_with(&f.store, &encoder, 4).unwrap().indexed > 0 {
        steps += 1;
    }
    assert_eq!(steps, 5);
    let status = index_status(&f.store, None, &profile).unwrap();
    assert_eq!(status["indexedRecords"], 20);
    assert_eq!(status["complete"], true);
    assert!(status["lastSuccessAt"].is_string());
    let revised = f.revise(&f.chatgpt, &records[3], "A new chapter", "active");
    f.revise(&f.chatgpt, &records[4], "Retracted story", "retracted");
    let status = index_status(&f.store, None, &profile).unwrap();
    assert_eq!(status["eligibleRecords"], 19);
    assert_eq!(status["pendingRecords"], 1);
    assert_eq!(status["staleVectors"], 2);
    let report = index_with(&f.store, &encoder, 10).unwrap();
    assert_eq!(report.indexed, 1);
    assert_eq!(report.pruned, 2);
    let path = f.dir.path().join("native.redb");
    drop(std::mem::replace(
        &mut f.store,
        GardenStore::initialize(
            f.dir.path().join("scratch.redb"),
            &Uuid::new_v4().to_string(),
            &Uuid::new_v4().to_string(),
        )
        .unwrap(),
    ));
    f.store = GardenStore::open(&path).unwrap();
    let before = encoder.passages.load(Ordering::SeqCst);
    assert_eq!(index_with(&f.store, &encoder, 10).unwrap().indexed, 0);
    assert_eq!(encoder.passages.load(Ordering::SeqCst), before);
    let status = index_status(&f.store, None, &profile).unwrap();
    assert_eq!(status["indexedRecords"], 19);
    assert_eq!(status["staleVectors"], 0);
    let search = NativeSearch::new(f.dir.path().join("missing-local-model"));
    for auth in [&f.chatgpt, &f.codex] {
        let result = search
            .search_with(
                &f.store,
                auth,
                json!({"query":"chapter","mode":"semantic","includePersona":false}),
                &encoder,
            )
            .unwrap();
        assert_eq!(result["search"]["indexedRecords"], 19);
        assert_eq!(result["search"]["newlyIndexedRecords"], 0);
        assert!(result.get("persona").is_none());
    }
    assert_eq!(encoder.passages.load(Ordering::SeqCst), before);
    encoder.fail.store(true, Ordering::SeqCst);
    f.revise(&f.chatgpt, &revised, "Another revision", "active");
    let report = index_with(&f.store, &encoder, 10).unwrap();
    assert_eq!(report.failed, 1);
    let status = index_status(&f.store, Some(&f.codex), &profile).unwrap();
    assert_eq!(status["failedRecords"], 1);
    assert_eq!(status["complete"], false);
    assert_eq!(status["scope"], "authorized_records");
    let canonical = f
        .context(&f.chatgpt, json!({"order":"created","limit":100}))
        .unwrap();
    reset_index(&f.store).unwrap();
    let status = index_status(&f.store, None, &profile).unwrap();
    assert_eq!(status["indexedRecords"], 0);
    assert_eq!(status["pendingRecords"], 19);
    let after = f
        .context(&f.chatgpt, json!({"order":"created","limit":100}))
        .unwrap();
    assert_eq!(ids(&canonical), ids(&after));
}

#[test]
fn missing_local_model_keeps_literal_search_and_reports_the_limitation() {
    let f = Fixture::new();
    f.write(&f.chatgpt, "Lighthouse", "owner_statement");
    let search = NativeSearch::new(f.dir.path().join("missing-local-model"));
    assert_eq!(
        search.index_next(&f.store).unwrap_err().code(),
        "MODEL_UNAVAILABLE"
    );
    let status = search.index_status(&f.store, Some(&f.chatgpt)).unwrap();
    assert_eq!(status["model"]["state"], "unavailable");
    assert!(
        status["limitation"]
            .as_str()
            .unwrap()
            .contains("Literal search")
    );
    assert_eq!(status["localOnly"], true);
    let result = search
        .search(&f.store, &f.chatgpt, json!({"query":"lighthouse"}))
        .unwrap();
    assert_eq!(result["search"]["effectiveMode"], "literal");
    assert_eq!(result["records"].as_array().unwrap().len(), 1);
}

#[test]
fn search_pages_share_one_ranking_and_refuse_stale_cursors() {
    let f = Fixture::new();
    for i in 0..9 {
        f.write(&f.chatgpt, &format!("Harbor walk {i}"), "owner_statement");
    }
    let search = NativeSearch::new(f.dir.path().join("missing-local-model"));
    let args = json!({"query":"harbor","mode":"literal","limit":4,"actor":"synthetic-chatgpt","previewMaxChars":40});
    let unbudgeted_first = search.search(&f.store, &f.chatgpt, args.clone()).unwrap();
    let mut other_client = args.clone();
    other_client["cursor"] = unbudgeted_first["pagination"]["nextCursor"].clone();
    assert_eq!(
        search
            .search(&f.store, &f.codex, other_client)
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
    let mut budgeted = args.clone();
    budgeted["maxResponseBytes"] = json!(4096);
    let first = search
        .search(&f.store, &f.chatgpt, budgeted.clone())
        .unwrap();
    budgeted["cursor"] = first["pagination"]["nextCursor"].clone();
    assert_eq!(
        search
            .search(&f.store, &f.codex, budgeted)
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
    let mut seen = Vec::new();
    let mut next = args.clone();
    loop {
        let page = search.search(&f.store, &f.chatgpt, next.clone()).unwrap();
        assert_eq!(page["pagination"]["matchingRecords"], 9);
        seen.extend(ids(&page));
        if page["pagination"]["hasMore"] == false {
            break;
        }
        next["cursor"] = page["pagination"]["nextCursor"].clone();
    }
    assert_eq!(seen.iter().collect::<HashSet<_>>().len(), 9);
    assert_eq!(seen.len(), 9);
    let page = search.search(&f.store, &f.chatgpt, args.clone()).unwrap();
    f.write(&f.chatgpt, "Harbor walk late", "owner_statement");
    let mut stale = args.clone();
    stale["cursor"] = page["pagination"]["nextCursor"].clone();
    assert_eq!(
        search
            .search(&f.store, &f.chatgpt, stale)
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
    let none = search
        .search(
            &f.store,
            &f.chatgpt,
            json!({"query":"harbor","actor":"synthetic-codex"}),
        )
        .unwrap();
    assert_eq!(none["pagination"]["matchingRecords"], 0);
}

#[test]
fn privacy_is_revision_bound_and_only_narrows_shared_grants() {
    let f = Fixture::new();
    let create = |privacy: Value| {
        f.store.v1_call(&f.chatgpt,"mother_write_record",json!({
        "workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"memory","title":"Ferry","content":"The ferry arrived.","basis":"model_inference","status":"active","privacy":privacy}
    }))
    };
    assert!(create(json!({"visibility":"public","sensitivity":"non_sensitive"})).is_err());
    let private = json!({"visibility":"private","sensitivity":"sensitive"});
    let r = create(private.clone()).unwrap()["record"].clone();
    let id = r["id"].as_str().unwrap();
    let other = f.write(&f.codex, "Sunrise", "owner_statement");
    assert_eq!(
        f.store
            .v1_garden_reader(other["id"].as_str().unwrap())
            .unwrap()["privacyDefault"],
        true
    );
    let warning = f.store.v1_call(&f.codex,"mother_write_record",json!({
        "workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
        "record":{"kind":"memory","title":"Story","content":"Privacy: PRIVATE, SENSITIVE.\n\nA story.","basis":"owner_statement","status":"active"}
    })).unwrap()["record"].clone();
    assert_eq!(
        f.store
            .v1_garden_reader(warning["id"].as_str().unwrap())
            .unwrap()["privacy"],
        private
    );
    let guest = f
        .store
        .v1_grant(
            "viewer",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("reader".into()),
                records: vec![id.into()],
            },
            None,
        )
        .unwrap();
    let read = |id: &str| {
        f.store
            .v1_call(&guest, "mother_get_record", json!({"id":id}))
    };
    assert!(read(id).is_err());
    assert!(ids(&f.context(&guest, json!({})).unwrap()).is_empty());
    let mut req = json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "recordId":id,"expectedRecordRevision":1,"expectedCurationRevision":0,"keepsake":false,"eventDate":null,
        "privacy":{"visibility":"public","sensitivity":"non_sensitive"}});
    let mut bad = req.clone();
    bad["privacy"]["visibility"] = json!("world");
    assert!(f.store.v1_curate(bad).is_err());
    let receipt = f.store.v1_curate(req.clone()).unwrap();
    assert_eq!(receipt, f.store.v1_curate(req.clone()).unwrap());
    assert_eq!(
        f.store.v1_garden_reader(id).unwrap()["privacy"],
        req["privacy"]
    );
    assert_eq!(read(id).unwrap()["content"], r["content"]);
    assert!(read(other["id"].as_str().unwrap()).is_err());
    let page=f.store.v1_garden_search(json!({"area":"all","includeKeepsakes":true,"offset":0,"clue":"","privacy":{"visibility":"public"}})).unwrap();
    assert_eq!(ids(&page), vec![id]);
    req["privacy"] = private.clone();
    assert_eq!(
        f.store.v1_curate(req).unwrap_err().code(),
        "OPERATION_REUSED"
    );
    f.revise(&f.chatgpt, &r, "A different ferry.", "active");
    assert_eq!(f.store.v1_garden_reader(id).unwrap()["privacy"], private);
    assert!(read(id).is_err());
}

#[test]
fn reader_curation_is_atomic_recoverable_and_keeps_originals() {
    let f = Fixture::new();
    let original = f.write(&f.chatgpt, "The opening", "owner_statement");
    let id = original["id"].as_str().unwrap();
    let mut request = json!({"workspaceId":f.workspace,"generation":f.generation,
        "operationId":Uuid::new_v4().to_string(),"recordId":id,
        "expectedRecordRevision":1,"expectedCurationRevision":0,
        "keepsake":true,"eventDate":"2026-09-02"});
    let receipt = f.store.v1_curate(request.clone()).unwrap();
    assert_eq!(receipt["curation"]["revision"], 1);
    assert_eq!(f.store.v1_curate(request.clone()).unwrap(), receipt);
    let reading = f.store.v1_garden_reader(id).unwrap();
    assert_eq!(reading["keepsake"], true);
    assert_eq!(reading["eventDate"]["value"], "2026-09-02");
    assert_eq!(reading["createdAt"], original["createdAt"]);
    request["keepsake"] = json!(false);
    assert_eq!(
        f.store.v1_curate(request.clone()).unwrap_err().code(),
        "OPERATION_REUSED"
    );
    request["operationId"] = json!(Uuid::new_v4().to_string());
    assert_eq!(
        f.store.v1_curate(request.clone()).unwrap_err().code(),
        "CONFLICT"
    );
    request["expectedCurationRevision"] = json!(1);
    request["eventDate"] = Value::Null;
    let clear = f.store.v1_curate(request.clone()).unwrap();
    assert_eq!(clear["curation"]["revision"], 2);
    let reading = f.store.v1_garden_reader(id).unwrap();
    assert_eq!(reading["keepsake"], false);
    assert!(reading["eventDate"].is_null());
    f.store.set_keepsake(id, true).unwrap();
    request["operationId"] = json!(Uuid::new_v4().to_string());
    request["expectedCurationRevision"] = json!(2);
    assert_eq!(
        f.store.v1_curate(request.clone()).unwrap_err().code(),
        "CONFLICT"
    );
    request["expectedCurationRevision"] = json!(3);
    for (key, value, code) in [
        (
            "generation",
            json!(Uuid::new_v4().to_string()),
            "STALE_GENERATION",
        ),
        (
            "workspaceId",
            json!(Uuid::new_v4().to_string()),
            "WORKSPACE_MISMATCH",
        ),
        ("expectedRecordRevision", json!(0), "CONFLICT"),
        ("eventDate", json!("2026-02-30"), "INVALID_INPUT"),
        ("unexpected", json!(true), "INVALID_INPUT"),
    ] {
        let mut bad = request.clone();
        bad[key] = value;
        assert_eq!(f.store.v1_curate(bad).unwrap_err().code(), code, "{key}");
    }
    let path = f.dir.path().join("native.redb");
    drop(f.store);
    let store = GardenStore::open_active(path).unwrap();
    assert_eq!(store.v1_curate(request).unwrap()["curation"]["revision"], 4);
    assert_eq!(
        store
            .v1_curate(json!({"workspaceId":f.workspace,"generation":f.generation,
        "operationId":receipt["operationId"],"recordId":id,"expectedRecordRevision":1,
        "expectedCurationRevision":0,"keepsake":true,"eventDate":"2026-09-02"}))
            .unwrap(),
        receipt
    );
    assert_eq!(
        store
            .v1_call(&f.chatgpt, "mother_get_record", json!({"id":id}))
            .unwrap(),
        original
    );
}

#[test]
fn a_context_query_filters_by_shared_words_without_ranking() {
    let f = Fixture::new();
    let moved = f.write(
        &f.chatgpt,
        "Kai moved to Lisbon in March",
        "owner_statement",
    );
    let weather = f.write(&f.chatgpt, "Lisbon is mild in March", "owner_statement");
    f.write(&f.chatgpt, "Kai repaired the bike chain", "owner_statement");
    let reason = |page: &Value, record: &Value| {
        page["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == record["id"])
            .unwrap()["recallReason"]
            .clone()
    };

    let page = f
        .context(
            &f.chatgpt,
            json!({"query":"Kai Lisbon March","order":"recent"}),
        )
        .unwrap();
    let mut got = ids(&page);
    got.sort();
    let mut want = vec![
        moved["id"].as_str().unwrap().to_owned(),
        weather["id"].as_str().unwrap().to_owned(),
    ];
    want.sort();
    assert_eq!(got, want);
    assert_eq!(page["pagination"]["order"], "recent");
    assert_eq!(
        reason(&page, &moved),
        json!({"queryWords":["kai","lisbon","march"]})
    );
    assert_eq!(
        reason(&page, &weather),
        json!({"queryWords":["lisbon","march"]})
    );

    let phrase = f
        .context(&f.chatgpt, json!({"query":"moved to Lisbon"}))
        .unwrap();
    assert_eq!(ids(&phrase), [moved["id"].as_str().unwrap()]);
    assert_eq!(reason(&phrase, &moved), "query phrase");
    assert!(
        ids(&f
            .context(&f.chatgpt, json!({"query":"Kai's passport number"}))
            .unwrap())
        .is_empty()
    );
}

#[test]
fn a_context_query_through_the_search_service_reuses_cached_terms() {
    let f = Fixture::new();
    for n in 0..5 {
        f.write(
            &f.chatgpt,
            &format!("Kai moved to Lisbon {n}"),
            "owner_statement",
        );
    }
    let search = NativeSearch::new(f.dir.path().join("missing-local-model"));
    let args = json!({"query":"Kai Lisbon","order":"recent"});
    let first = search
        .context(&f.store, &f.chatgpt, args.clone(), &Default::default())
        .unwrap();
    let built = search.term_cache_stats().1;
    let second = search
        .context(&f.store, &f.chatgpt, args, &Default::default())
        .unwrap();
    assert_eq!(search.term_cache_stats().1, built);
    assert_eq!(ids(&first), ids(&second));
    assert_eq!(first["pagination"]["matchingRecords"], 5);
}

#[test]
fn an_idle_index_check_rewrites_nothing_until_its_run_time_is_old() {
    #[derive(Debug)]
    struct Ticking(AtomicUsize);
    impl mother::garden::store::Clock for Ticking {
        fn now(&self) -> chrono::DateTime<chrono::Utc> {
            let seconds = i64::try_from(self.0.load(Ordering::SeqCst)).unwrap();
            chrono::DateTime::from_timestamp(1_900_000_000 + seconds, 0).unwrap()
        }
    }
    let Fixture {
        dir,
        store,
        workspace,
        generation,
        chatgpt,
        codex,
    } = Fixture::new();
    let path = dir.path().join("native.redb");
    drop(store);
    // Rows in superseded layouts are never read again, whatever they hold.
    let superseded = ["garden_v1_vectors_v1", "garden_v1_vectors_v2"];
    {
        let db = redb::Database::open(&path).unwrap();
        let tx = db.begin_write().unwrap();
        for name in superseded {
            tx.open_table(redb::TableDefinition::<(&str, &str), &[u8]>::new(name))
                .unwrap()
                .insert(("old", "row"), b"{}".as_slice())
                .unwrap();
        }
        tx.commit().unwrap();
    }
    let clock = std::sync::Arc::new(Ticking(AtomicUsize::new(0)));
    let store = GardenStore::open_with_clock(&path, clock.clone()).unwrap();
    let f = Fixture {
        dir,
        store,
        workspace,
        generation,
        chatgpt,
        codex,
    };
    f.write(&f.chatgpt, "Harbor", "owner_statement");
    let encoder = Synthetic::default();
    let last_run =
        || index_status(&f.store, None, &encoder.profile()).unwrap()["lastRunAt"].clone();
    assert_eq!(index_with(&f.store, &encoder, 1).unwrap().indexed, 1);
    let first = last_run();
    assert!(first.is_string());
    clock.0.store(10, Ordering::SeqCst);
    assert_eq!(index_with(&f.store, &encoder, 1).unwrap().indexed, 0);
    assert_eq!(last_run(), first);
    // New work is still recorded at once.
    f.write(&f.chatgpt, "Lantern", "owner_statement");
    assert_eq!(index_with(&f.store, &encoder, 1).unwrap().indexed, 1);
    let second = last_run();
    assert_ne!(second, first);
    clock.0.store(10 + 600, Ordering::SeqCst);
    index_with(&f.store, &encoder, 1).unwrap();
    assert_ne!(last_run(), second);
    let Fixture { dir, store, .. } = f;
    drop(store);
    let db = redb::Database::open(dir.path().join("native.redb")).unwrap();
    let names: Vec<_> = redb::ReadableDatabase::begin_read(&db)
        .unwrap()
        .list_tables()
        .unwrap()
        .map(|table| redb::TableHandle::name(&table).to_owned())
        .collect();
    assert!(names.contains(&"garden_v1_vectors_v3".to_owned()));
    assert!(superseded.iter().all(|old| !names.iter().any(|n| n == old)));
}

#[test]
fn releasing_an_idle_model_is_a_no_op_when_none_is_loaded() {
    let f = Fixture::new();
    let search = NativeSearch::new(f.dir.path().join("missing-local-model"));
    assert!(!search.release_idle(std::time::Duration::ZERO));
}

#[test]
fn gardener_refreshes_only_the_requested_revision_and_can_cancel_before_publication() {
    let f = Fixture::new();
    let encoder = Synthetic::default();
    let status = || index_status(&f.store, Some(&f.codex), &encoder.profile()).unwrap();
    let op = || Uuid::new_v4().to_string();
    let policy = json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":op(),
        "expectedRevision":0,"clientId":f.codex.client_id,"mode":"autonomous","suspended":false,
        "operations":["reindex"],"personal":false,"unclassified":true,"workspaces":[]});
    let r = f.write(&f.chatgpt, "Blue pottery", "source");
    let other = f.write(&f.chatgpt, "Another story", "source");
    f.store.set_gardening_policy(policy).unwrap();
    encoder.fail.store(true, Ordering::SeqCst);
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().failed, 2);
    encoder.fail.store(false, Ordering::SeqCst);
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().indexed, 0);
    let request = |revision: u64| {
        json!({"workspaceId":f.workspace,"generation":f.generation,
        "operationId":op(),"id":r["id"],"expectedRevision":1,"expectedCurationRevision":revision,"action":"reindex"})
    };
    let refresh = |args| {
        f.store
            .v1_call(&f.codex, "mother_organize_memory", args)
            .unwrap()
    };
    let args = request(0);
    let receipt = refresh(args.clone());
    assert_eq!(receipt["gardening"]["status"], "committed");
    assert_eq!(receipt["lifecycle"]["indexRefresh"], "requested");
    assert_eq!(status()["requestedRefreshes"], 1);
    let undo = |receipt: &Value| {
        f.store.undo_gardening(json!({"workspaceId":f.workspace,
        "generation":f.generation,"operationId":op(),"activityId":receipt["gardening"]["activityId"]}))
    };
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().indexed, 1);
    assert_eq!(status()["requestedRefreshes"], 0);
    assert_eq!(status()["failures"][0]["id"], other["id"]);
    assert_eq!(refresh(args), receipt);
    assert_eq!(status()["requestedRefreshes"], 0);
    assert_eq!(undo(&receipt).unwrap_err().code(), "CONFLICT");
    let cancel = refresh(request(1));
    assert_eq!(undo(&cancel).unwrap()["gardening"]["status"], "undone");
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().indexed, 0);
    assert_eq!(status()["requestedRefreshes"], 0);
    refresh(request(3));
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().indexed, 1);
    refresh(request(4));
    f.revise(&f.chatgpt, &r, "No longer in ordinary recall.", "retracted");
    assert_eq!(index_with(&f.store, &encoder, 2).unwrap().indexed, 0);
    assert_eq!(status()["requestedRefreshes"], 0);
    assert_eq!(encoder.passages.load(Ordering::SeqCst), 2);
    let bundle = f.dir.path().join("backup");
    f.store.backup_to(&bundle).unwrap();
    GardenStore::verify_backup(&bundle).unwrap();
}
