use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    store: GardenStore,
    auth: Auth,
    workspace: String,
    generation: String,
    _dir: tempfile::TempDir,
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, generation) = (uuid(), uuid());
        let store = GardenStore::initialize(dir.path().join("query.redb"), &workspace, &generation)
            .unwrap();
        store.v1_initialize("Private synthetic persona").unwrap();
        let auth = store
            .v1_grant(
                "writer",
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        Self {
            store,
            auth,
            workspace,
            generation,
            _dir: dir,
        }
    }

    fn save(&self, title: &str, content: &str, basis: &str, references: &[&str]) -> String {
        let request = json!({"operationId":uuid(), "workspaceId":self.workspace,
            "generation":self.generation, "expectedRevision":0, "record":{
                "kind":"memory", "basis":basis, "title":title, "content":content,
                "status":"active","references":references}});
        let saved = self
            .store
            .v1_call(&self.auth, "mother_write_record", request)
            .unwrap();
        saved["record"]["id"].as_str().unwrap().into()
    }

    fn query(&self, args: Value) -> Value {
        self.store
            .v1_call(&self.auth, "mother_query", args)
            .unwrap()
    }

    fn dated(&self, date: &str) -> String {
        let id = self.save("Orchard rehearsal", date, "owner_statement", &[]);
        self.store.set_event_date(&id, Some(date)).unwrap();
        id
    }
}

#[test]
#[ignore = "requires the pinned local MiniLM assets"]
fn compare_question_ranks_with_local_minilm() {
    let f = Fixture::new();
    let cases = [
        (
            "H.A.R.B.O.R field diary",
            "Preserve the birdsong at dawn.",
            "What did I want H.A.R.B.O.R to preserve?",
        ),
        (
            "Cookbook",
            "I want to preserve peaches.",
            "Which fruit did I want to preserve?",
        ),
        (
            "Transit log",
            "I took the train to the winter festival.",
            "How did I get to the festival?",
        ),
        (
            "New studio",
            "Nora designed a window for the pottery workshop.",
            "What did Nora design for the workshop?",
        ),
        (
            "Rehearsal",
            "Nora sang a lullaby on stage.",
            "Which song did Nora sing on stage?",
        ),
        (
            "Ceramics",
            "My favorite glaze is cobalt blue.",
            "What is my favorite glaze?",
        ),
    ];
    let ids = cases.map(|(title, text, _)| f.save(title, text, "owner_statement", &[]));
    let search = mother::garden::v1_search::NativeSearch::from_environment();
    let mut ranks = Vec::new();
    for ((_, _, question), id) in cases.iter().zip(&ids) {
        let proposed = search
            .query(&f.store, &f.auth, json!({"question":question}))
            .unwrap();
        let baseline = search
            .search(&f.store, &f.auth, json!({"query":question,"kind":"memory"}))
            .unwrap();
        let rank = |reply: &Value| {
            assert_eq!(reply["search"]["semanticUsed"], true, "{}", reply["search"]);
            reply["records"]
                .as_array()
                .unwrap()
                .iter()
                .position(|r| r["id"] == *id)
                .map(|n| n + 1)
        };
        ranks.push((rank(&baseline), rank(&proposed)));
    }
    println!("Synthetic record ranks (search, query) {ranks:?}");
    assert_eq!(ranks[0].1, Some(1));
    assert!(ranks.iter().all(|(_, rank)| rank.is_some_and(|r| r <= 3)));
}

#[test]
fn natural_question_recovers_an_acronym_and_an_intent_without_an_encoder() {
    let f = Fixture::new();
    let target = f.save(
        "H.A.R.B.O.R field diary",
        "Preserve the birdsong at dawn.",
        "owner_statement",
        &[],
    );
    f.save(
        "Cookbook",
        "I want to preserve peaches.",
        "owner_statement",
        &[],
    );
    f.save(
        "H.A.R.B.O.R",
        "I want to preserve this.",
        "model_inference",
        &[],
    );
    let question = "What did I want H.A.R.B.O.R to preserve?";
    let baseline = f
        .store
        .v1_call(
            &f.auth,
            "mother_search_context",
            json!({"query":question,"mode":"literal","basis":"owner_statement"}),
        )
        .unwrap();
    assert_ne!(baseline["records"][0]["id"], target);
    let result = f.query(json!({"question":question,"mode":"literal","basis":"owner_statement"}));
    let first = &result["records"][0];
    assert_eq!(first["id"], target, "{result}");
    assert_eq!(first["revision"], 1);
    assert_eq!(first["actor"], "writer");
    assert_eq!(first["basis"], "owner_statement");
    assert_eq!(first["recallReason"]["focused"], true);
    assert_eq!(result["plan"]["focus"], "H.A.R.B.O.R preserve");
    assert_eq!(result["search"]["semanticUsed"], false);
    assert!(result.get("persona").is_none());
    assert_eq!(result["pagination"]["matchingRecords"], 2);
    assert_eq!(
        f.query(
            json!({"question":"H.A.R.B.O.R preserve","mode":"literal","basis":"owner_statement"})
        )["records"][0]["id"],
        target
    );
}

#[test]
fn question_phrases_respect_word_boundaries_without_changing_legacy_search() {
    let f = Fixture::new();
    let target = f.save("Sketchbook", "Red ink and art.", "owner_statement", &[]);
    f.save("Prepared", "I will start tomorrow.", "owner_statement", &[]);
    for question in ["art", "What is my art?", "red", "When did I remember red?"] {
        let hits = f.query(json!({"question":question,"mode":"literal"}));
        assert_eq!(
            hits["pagination"]["matchingRecords"], 1,
            "{question}: {hits}"
        );
        assert_eq!(hits["records"][0]["id"], target);
    }
    let old = f
        .store
        .v1_call(
            &f.auth,
            "mother_search_context",
            json!({"query":"art","mode":"literal"}),
        )
        .unwrap();
    assert_eq!(old["pagination"]["matchingRecords"], 2);
    let chinese = f.save("去年夏天", "我们爬山看星星。", "owner_statement", &[]);
    assert_eq!(
        f.query(json!({"question":"爬山","mode":"literal"}))["records"][0]["id"],
        chinese
    );
}

#[test]
fn a_dotted_name_must_match_the_whole_acronym() {
    let f = Fixture::new();
    let target = f.save(
        "P.A.R.K. notes",
        "Preserve the trails.",
        "owner_statement",
        &[],
    );
    f.save("S.P.A.R.K", "Preserve the records.", "owner_statement", &[]);
    f.save("Preserve P.A.R.K.S", "The map.", "owner_statement", &[]);
    for question in ["P.A.R.K", "What did I want P.A.R.K to preserve?"] {
        let hits = f.query(json!({"question":question,"mode":"literal"}));
        assert_eq!(
            hits["pagination"]["matchingRecords"], 1,
            "{question}: {hits}"
        );
        assert_eq!(hits["records"][0]["id"], target);
    }
    // Other records may match the word "preserve", but a longer name
    // must not collect the exact phrase bonus at either end.
    for question in ["P.A.R.K preserve", "Preserve P.A.R.K"] {
        let hits = f.query(json!({"question":question,"mode":"literal"}));
        assert_eq!(hits["records"][0]["id"], target, "{question}: {hits}");
    }
}

#[test]
fn compares_two_event_windows_before_paging_and_rejects_changed_dates() {
    let f = Fixture::new();
    let a = f.dated("2024-01-01");
    let b = f.dated("2024-12-31");
    let c = f.dated("2025-01-01");
    f.dated("2026-01-01");
    f.save("Orchard rehearsal", "Undated note", "owner_statement", &[]);
    let mut args = json!({"question":"orchard","mode":"literal","limit":2,"order":"earliest",
        "compare":{"earlier":{"since":"2024-01-01","before":"2025-01-01"},
                   "later":{"since":"2025-01-01","before":"2026-01-01"}}});
    let first = f.query(args.clone());
    assert_eq!(first["comparison"]["earlier"], 2);
    assert_eq!(first["comparison"]["later"], 1);
    assert_eq!(first["dateCoverage"]["undated"], 1);
    assert_eq!(first["dateCoverage"]["outsideWindows"], 1);
    assert_eq!(first["dateCoverage"]["insideWindows"], 3);
    assert_eq!(first["records"][0]["id"], a);
    assert_eq!(first["records"][0]["period"], "earlier");
    assert_eq!(first["records"][1]["id"], c);
    assert_eq!(first["records"][1]["period"], "later");
    assert_eq!(
        first["records"][1]["eventDate"],
        json!({"source":"owner","value":"2025-01-01"})
    );
    args["cursor"] = first["pagination"]["nextCursor"].clone();
    let second = f.query(args.clone());
    assert_eq!(second["records"][0]["id"], b);
    assert_eq!(second["pagination"]["hasMore"], false);
    let mut changed = args.clone();
    changed["order"] = json!("latest");
    assert!(f.store.v1_call(&f.auth, "mother_query", changed).is_err());
    f.store.set_event_date(&b, Some("2024-06-02")).unwrap();
    assert_eq!(
        f.store
            .v1_call(&f.auth, "mother_query", args)
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
    let hits = f.query(json!({"question":"orchard","mode":"literal","eventSince":"2024-06-02","eventBefore":"2026-01-01","order":"latest"}));
    assert_eq!(hits["pagination"]["matchingRecords"], 2);
    assert_eq!(hits["records"][0]["id"], c);
    assert_eq!(hits["records"][1]["id"], b);
}

#[test]
fn linked_records_and_people_respect_grants_and_keepsakes() {
    let f = Fixture::new();
    let anchor = f.save("Nora Chen", "Sketchbook", "owner_statement", &[]);
    let linked = f.save(
        "Rehearsal",
        "Nora Chen sang at dawn.",
        "owner_statement",
        &[&anchor],
    );
    f.save("Rehearsal", "Nora Chen arrived.", "owner_statement", &[]);
    f.save(
        "Rehearsal",
        "Nora Cheng arrived.",
        "owner_statement",
        &[&anchor],
    );
    let args = json!({"question":"rehearsal","mode":"literal","relatedTo":anchor,"person":"Nora Chen","space":"general","actor":"writer"});
    let hits = f.query(args.clone());
    assert_eq!(hits["pagination"]["matchingRecords"], 1);
    assert_eq!(hits["records"][0]["id"], linked);
    assert_eq!(hits["records"][0]["memorySpace"], "general");
    let shared = f
        .store
        .v1_grant(
            "reader",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("guest".into()),
                records: vec![linked.clone()],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        f.store
            .v1_call(&shared, "mother_query", args.clone())
            .unwrap_err()
            .code(),
        "NOT_FOUND"
    );
    let visible = f
        .store
        .v1_call(
            &shared,
            "mother_query",
            json!({"question":"rehearsal","mode":"literal"}),
        )
        .unwrap();
    assert_eq!(visible["pagination"]["matchingRecords"], 1);
    assert!(!visible.to_string().contains(&anchor));
    f.store.set_keepsake(&linked, true).unwrap();
    assert_eq!(f.query(args)["records"], json!([]));
}

#[test]
fn event_dates_come_from_selected_evidence_until_the_owner_corrects_them() {
    let f = Fixture::new();
    let preview = f
        .store
        .v1_call(
            &f.auth,
            "mother_extract_memories",
            json!({
                "originals":[{"speaker":"user","text":"I prefer jasmine tea."}],
                "eventDate":"2024-07-08"
            }),
        )
        .unwrap();
    let draft = &preview["suggestions"][0]["proposal"]["record"];
    let id = f.save(
        "Tea",
        draft["content"].as_str().unwrap(),
        "owner_statement",
        &[],
    );
    let args = json!({"question":"jasmine","mode":"literal","eventBefore":"2025-01-01","space":"preference"});
    let original = f.query(args.clone());
    assert_eq!(
        original["records"][0]["eventDate"],
        json!({"source":"selection","value":"2024-07-08"}),
        "{original}"
    );
    assert!(
        !original["records"][0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("originals")
    );
    f.store.set_event_date(&id, Some("2026-01-01")).unwrap();
    assert_eq!(f.query(args)["records"], json!([]));
    assert_eq!(
        f.query(json!({"question":"tea","mode":"literal","eventSince":"2026-01-01"}))["records"][0]
            ["eventDate"]["source"],
        "owner"
    );
}

#[test]
fn invalid_requests_never_relax_filters() {
    let f = Fixture::new();
    for args in [
        json!({"question":"  "}),
        json!({"query":"orchard"}),
        json!({"question":"orchard","clientId":"other"}),
        json!({"question":"orchard","focus":"broaden"}),
        json!({"question":"orchard","compare":[["2024-01-01","2025-01-01"],["2025-01-01","2026-01-01"]]}),
        json!({"question":"orchard","compare":{"earlier":["2024-01-01","2025-01-01"],"later":["2025-01-01","2026-01-01"]}}),
        json!({"question":"orchard","includePersona":true}),
        json!({"question":"orchard","order":"random"}),
        json!({"question":"orchard","eventSince":"2025-02-29"}),
        json!({"question":"orchard","eventSince":"2025-01-01","eventBefore":"2025-01-01"}),
        json!({"question":"orchard","compare":{"earlier":{"since":"2024-01-01","before":"2025-01-02"},
            "later":{"since":"2025-01-01","before":"2026-01-01"}}}),
        json!({"question":"orchard","compare":null}),
        json!({"question":"orchard","person":" "}),
        json!({"question":"orchard","basis":"all"}),
        json!({"question":"orchard","status":"retracted"}),
    ] {
        assert_eq!(
            f.store
                .v1_call(&f.auth, "mother_query", args.clone())
                .unwrap_err()
                .code(),
            "INVALID_INPUT",
            "{args}"
        );
    }
}
