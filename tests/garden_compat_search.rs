use mother::{
    access::ClientAccess,
    contracts::Auth,
    embedding::EmbeddingProfile,
    error::Result,
    garden::{
        store::GardenStore,
        v1_search::{EncodedPassage, EncodedPassages, Encoder, NativeSearch},
    },
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

/// Reopen the database file directly and change derived vector rows.
fn edit_vectors(dir: &tempfile::TempDir, edit: impl FnOnce(&mut redb::Table<(&str, &str), &[u8]>)) {
    let path = dir.path().join("native.redb");
    let db = redb::Database::open(&path).unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut table = tx
            .open_table(redb::TableDefinition::<(&str, &str), &[u8]>::new(
                "garden_v1_vectors_v3",
            ))
            .unwrap();
        edit(&mut table);
    }
    tx.commit().unwrap();
}

/// Overwrite every vector row with bytes that do not decode.
fn corrupt_every_vector_row(dir: &tempfile::TempDir) {
    edit_vectors(dir, |table| {
        use redb::ReadableTable;
        let keys: Vec<(String, String)> = table
            .iter()
            .unwrap()
            .map(|row| {
                let (key, _) = row.unwrap();
                let (scope, id) = key.value();
                (scope.to_owned(), id.to_owned())
            })
            .collect();
        assert!(!keys.is_empty());
        for (scope, id) in &keys {
            table
                .insert((scope.as_str(), id.as_str()), b"{}".as_slice())
                .unwrap();
        }
    });
}

#[test]
fn a_corrupt_vector_row_falls_back_only_when_a_search_reads_it() {
    let (dir, store, auth, req) = fixture();
    let saved = store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Synthetic::default();
    search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    drop(store);
    edit_vectors(&dir, |table| {
        table
            .insert(("unselected-scope", "unselected-record"), b"{}".as_slice())
            .unwrap();
    });
    let store = GardenStore::open(dir.path().join("native.redb")).unwrap();
    let fresh = NativeSearch::new(dir.path().join("missing-local-model"));
    let result = fresh
        .search_with(
            &store,
            &auth,
            json!({"query":"automobile","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(result["search"]["semanticUsed"], true, "{result}");
    drop(store);
    corrupt_every_vector_row(&dir);
    let store = GardenStore::open(dir.path().join("native.redb")).unwrap();
    let fresh = NativeSearch::new(dir.path().join("missing-local-model"));
    let result = fresh
        .search_with(
            &store,
            &auth,
            json!({"query":"automobile","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(result["search"]["effectiveMode"], "literal");
    assert_eq!(result["search"]["reason"], "cache_unavailable");
    assert_eq!(result["records"][0]["id"], saved["record"]["id"]);
    assert_eq!(
        store
            .v1_call(
                &auth,
                "mother_get_record",
                json!({"id":saved["record"]["id"]})
            )
            .unwrap(),
        saved["record"]
    );
}

#[test]
fn a_second_search_reads_no_vector_rows_from_disk() {
    let (dir, store, auth, req) = fixture();
    store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Synthetic::default();
    let semantic = |search: &NativeSearch, store: &GardenStore| {
        search
            .search_with(
                store,
                &auth,
                json!({"query":"automobile","mode":"semantic"}),
                &encoder,
            )
            .unwrap()
    };
    for _ in 0..2 {
        assert_eq!(semantic(&search, &store)["search"]["semanticUsed"], true);
    }
    drop(store);
    corrupt_every_vector_row(&dir);
    let store = GardenStore::open(dir.path().join("native.redb")).unwrap();
    let third = semantic(&search, &store);
    assert_eq!(third["search"]["semanticUsed"], true, "{third}");
    let fresh = NativeSearch::new(dir.path().join("missing-local-model"));
    let fallback = semantic(&fresh, &store);
    assert_eq!(
        fallback["search"]["reason"], "cache_unavailable",
        "{fallback}"
    );
}

#[test]
fn a_search_with_nothing_to_index_takes_no_write_transaction() {
    let (dir, store, auth, req) = fixture();
    store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Synthetic::default();
    let hybrid = || {
        search
            .search_with(
                &store,
                &auth,
                json!({"query":"automobile","mode":"hybrid"}),
                &encoder,
            )
            .unwrap()
    };
    assert_eq!(hybrid()["search"]["semanticUsed"], true);
    let writes = search.write_transactions();
    assert!(writes >= 1, "the first search indexed the record");
    for _ in 0..2 {
        assert_eq!(hybrid()["search"]["semanticUsed"], true);
    }
    assert_eq!(search.write_transactions(), writes);
    assert_eq!(
        search.index_status(&store, Some(&auth)).unwrap()["searchWriteTransactions"],
        writes
    );
}

fn fixture() -> (tempfile::TempDir, GardenStore, Auth, Value) {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let store =
        GardenStore::initialize(dir.path().join("native.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic semantic persona").unwrap();
    let auth = store
        .v1_grant(
            "searcher",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let req = json!({"workspaceId":workspace,"generation":generation,"operationId":Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":"Vehicle","content":"An automobile carries passengers.","status":"active","basis":"source"}});
    (dir, store, auth, req)
}
#[derive(Default)]
struct Synthetic {
    queries: AtomicUsize,
    passages: AtomicUsize,
}
impl Encoder for Synthetic {
    fn profile(&self) -> EmbeddingProfile {
        EmbeddingProfile {
            version: 1,
            model: "test:deterministic-v1".into(),
            profile: "test:passages-v1".into(),
            dimensions: 2,
        }
    }
    fn query(&self, _: &str) -> Result<Vec<f32>> {
        self.queries.fetch_add(1, Ordering::SeqCst);
        Ok(vec![1., 0.])
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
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
fn cached_vectors_cannot_surface_an_archived_record_without_explicit_inclusion() {
    let (dir, store, auth, request) = fixture();
    let saved = store
        .v1_call(&auth, "mother_write_record", request.clone())
        .unwrap();
    let id = &saved["record"]["id"];
    let search = NativeSearch::new(dir.path().join("missing-model"));
    let encoder = Synthetic::default();
    let find = |mode: &str, historical: bool| {
        let mut args = json!({"query":"transport","mode":mode});
        if historical {
            args["includeArchived"] = json!(true);
        }
        search.search_with(&store, &auth, args, &encoder).unwrap()
    };
    let change = |tool: &str, revision: u64| {
        let mut args = json!({"workspaceId":request["workspaceId"], "generation":request["generation"],
            "operationId":Uuid::new_v4().to_string(),"id":id,"expectedRevision":1,"expectedCurationRevision":revision});
        if revision == 0 {
            args["reason"] = json!("For historical use");
        }
        store.v1_call(&auth, tool, args).unwrap()
    };
    assert_eq!(find("semantic", false)["records"][0]["id"], *id);
    assert_eq!(encoder.passages.load(Ordering::SeqCst), 1);
    change("mother_archive_memory", 0);
    for mode in ["semantic", "hybrid"] {
        assert_eq!(find(mode, false)["records"], json!([]));
        let page = find(mode, true);
        assert_eq!(page["records"][0]["id"], *id);
        assert_eq!(page["records"][0]["lifecycle"]["state"], "archived");
        assert_eq!(find(mode, false)["records"], json!([]));
    }
    change("mother_restore_memory", 1);
    assert_eq!(find("semantic", false)["records"][0]["id"], *id);
}

#[test]
fn learned_native_candidates_cache_and_literal_mode_use_current_canonical_text() {
    let (dir, store, auth, req) = fixture();
    let saved = store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Synthetic::default();
    let literal = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"literal"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(literal["records"], json!([]));
    assert_eq!(encoder.queries.load(Ordering::SeqCst), 0);
    assert_eq!(encoder.passages.load(Ordering::SeqCst), 0);
    let semantic = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(semantic["records"][0]["id"], saved["record"]["id"]);
    assert_eq!(semantic["search"]["semanticUsed"], true);
    assert_eq!(semantic["search"]["indexedRecords"], 1);
    assert_eq!(semantic["search"]["newlyIndexedRecords"], 1);
    assert_eq!(semantic["search"]["model"], "test:deterministic-v1");
    assert!(
        semantic["records"][0]["match"]["text"]
            .as_str()
            .unwrap()
            .contains("automobile")
    );
    let cached = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"hybrid"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(cached["search"]["newlyIndexedRecords"], 0);
    assert_eq!(encoder.passages.load(Ordering::SeqCst), 1);
    let missing = search
        .search(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
        )
        .unwrap();
    assert_eq!(missing["search"]["reason"], "model_unavailable");
    assert_eq!(missing["search"]["semanticUsed"], false);
}

struct Revoking<'a> {
    store: &'a GardenStore,
}
impl Encoder for Revoking<'_> {
    fn profile(&self) -> EmbeddingProfile {
        Synthetic::default().profile()
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        self.store.revoke("searcher").unwrap();
        Synthetic::default().query(text)
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        Synthetic::default().passages(text)
    }
}
#[test]
fn native_semantic_response_rechecks_revocation_after_embedding() {
    let (dir, store, auth, req) = fixture();
    store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let error = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &Revoking { store: &store },
        )
        .unwrap_err();
    assert_eq!(error.code(), "UNAUTHORIZED");
}

struct Retracting<'a> {
    store: &'a GardenStore,
    auth: &'a Auth,
    request: Value,
}
impl Encoder for Retracting<'_> {
    fn profile(&self) -> EmbeddingProfile {
        Synthetic::default().profile()
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        Synthetic::default().query(text)
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        self.store
            .v1_call(self.auth, "mother_write_record", self.request.clone())
            .unwrap();
        Synthetic::default().passages(text)
    }
}
#[test]
fn native_semantic_response_does_not_resurrect_version_changed_during_embedding() {
    let (dir, store, auth, req) = fixture();
    let saved = store
        .v1_call(&auth, "mother_write_record", req.clone())
        .unwrap();
    let mut retract = req;
    retract["operationId"] = json!(Uuid::new_v4().to_string());
    retract["id"] = saved["record"]["id"].clone();
    retract["expectedRevision"] = json!(1);
    retract["record"]["status"] = json!("retracted");
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let response = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &Retracting {
                store: &store,
                auth: &auth,
                request: retract,
            },
        )
        .unwrap();
    assert_eq!(response["records"], json!([]));
    assert_eq!(response["search"]["reason"], "workspace_changed");
    let response = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &Synthetic::default(),
        )
        .unwrap();
    assert_eq!(response["records"], json!([]));
    assert_eq!(response["search"]["eligibleRecords"], 0);
}

struct Reentrant<'a> {
    search: &'a NativeSearch,
    store: &'a GardenStore,
    auth: &'a Auth,
    observed: std::sync::Mutex<Option<Value>>,
}
impl Encoder for Reentrant<'_> {
    fn profile(&self) -> EmbeddingProfile {
        Synthetic::default().profile()
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        let response = self.search.search_with(
            self.store,
            self.auth,
            json!({"query":"transport","mode":"semantic"}),
            &Synthetic::default(),
        )?;
        *self.observed.lock().unwrap() = Some(response);
        Synthetic::default().query(text)
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        Synthetic::default().passages(text)
    }
}
#[test]
fn concurrent_native_model_use_reports_truthful_busy_fallback() {
    let (dir, store, auth, req) = fixture();
    store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Reentrant {
        search: &search,
        store: &store,
        auth: &auth,
        observed: std::sync::Mutex::new(None),
    };
    let outer = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(outer["search"]["semanticUsed"], true);
    let inner = encoder.observed.lock().unwrap();
    assert_eq!(inner.as_ref().unwrap()["search"]["reason"], "model_busy");
    assert_eq!(inner.as_ref().unwrap()["search"]["semanticUsed"], false);
}

#[test]
fn native_cached_vectors_cannot_cross_visibility_shrink_or_profile_identity() {
    let (dir, store, auth, req) = fixture();
    let saved = store.v1_call(&auth, "mother_write_record", req).unwrap();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let encoder = Synthetic::default();
    let shared = store
        .v1_grant(
            "shared",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("synthetic-shared".into()),
                records: vec![saved["record"]["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        search
            .search_with(
                &store,
                &shared,
                json!({"query":"transport","mode":"semantic"}),
                &encoder
            )
            .unwrap()["search"]["indexedRecords"],
        1
    );
    let narrowed = store
        .v1_grant(
            "shared",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("synthetic-shared".into()),
                records: vec![],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        search
            .search_with(
                &store,
                &shared,
                json!({"query":"transport","mode":"semantic"}),
                &encoder
            )
            .unwrap_err()
            .code(),
        "UNAUTHORIZED"
    );
    let result = search
        .search_with(
            &store,
            &narrowed,
            json!({"query":"transport","mode":"semantic"}),
            &encoder,
        )
        .unwrap();
    assert_eq!(result["records"], json!([]));
    assert_eq!(result["search"]["eligibleRecords"], 0);
    assert!(result.get("persona").is_none());
    struct OtherProfile;
    impl Encoder for OtherProfile {
        fn profile(&self) -> EmbeddingProfile {
            let mut p = Synthetic::default().profile();
            p.profile = "test:independent-v2".into();
            p
        }
        fn query(&self, text: &str) -> Result<Vec<f32>> {
            Synthetic::default().query(text)
        }
        fn passages(&self, text: &str) -> Result<EncodedPassages> {
            Synthetic::default().passages(text)
        }
    }
    let result = search
        .search_with(
            &store,
            &auth,
            json!({"query":"transport","mode":"semantic"}),
            &OtherProfile,
        )
        .unwrap();
    assert_eq!(result["search"]["newlyIndexedRecords"], 1);
    assert_eq!(result["search"]["profile"], "test:independent-v2");
}

fn write(store: &GardenStore, auth: &Auth, template: &Value, title: &str, content: &str) -> String {
    let mut request = template.clone();
    request["operationId"] = json!(Uuid::new_v4().to_string());
    request["record"]["title"] = json!(title);
    request["record"]["content"] = json!(content);
    store.v1_call(auth, "mother_write_record", request).unwrap()["record"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn found(
    search: &NativeSearch,
    store: &GardenStore,
    auth: &Auth,
    query: &str,
    mode: &str,
) -> Value {
    search
        .search(store, auth, json!({"query":query,"mode":mode}))
        .unwrap()
}
fn evidence(page: &Value) -> &Value {
    &page["search"]["answerEvidence"]["ids"]
}

fn ids(reply: &Value) -> Vec<String> {
    reply["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn selected_conversation_search_matches_evidence_without_matching_envelope_keys() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let preview = mother::capture::suggest(
        json!({"originals":[{"speaker":"user","author":"Nora","text":"Thanks! I prefer handwritten postcards."}]})
        .to_string().as_bytes()
    ).unwrap();
    let selection = &preview["suggestions"][0]["selection"];
    let content = json!({
        "format":"mother.selected-conversation.v1","capturedAt":"2026-01-03T00:00:00Z",
        "originals":selection["originals"],"whyItMattered":selection["whyItMattered"],
        "summary":{"author":"Editor","text":"Correspondence on paper."}
    })
    .to_string();
    let id = write(&store, &auth, &template, "Letters", &content);
    let when = found(
        &search,
        &store,
        &auth,
        "When did Nora prefer postcards?",
        "hybrid",
    );
    assert_eq!(when["records"][0]["leadOnly"], "missing_time");
    for (query, expected) in [
        ("handwritten postcards", vec![id.clone()]),
        ("Nora postcards", vec![id.clone()]),
        ("correspondence paper", vec![id.clone()]),
        ("selected conversation", vec![]),
        ("capturedAt speaker", vec![]),
        ("future help", vec![]),
    ] {
        let args = json!({"query":query});
        assert_eq!(
            ids(&found(&search, &store, &auth, query, "literal")),
            expected,
            "{query}"
        );
        assert_eq!(
            ids(&store
                .v1_context(&auth, args.clone(), &Default::default())
                .unwrap()),
            expected,
            "{query}"
        );
        assert_eq!(
            ids(&search
                .context(&store, &auth, args, &Default::default())
                .unwrap()),
            expected,
            "{query}"
        );
        let garden = store
            .v1_garden_search(
                json!({"clue":query,"area":"all","includeKeepsakes":false,"offset":0}),
            )
            .unwrap();
        assert_eq!(ids(&garden), expected, "{query}");
        let moments = store
            .v1_call(&auth, "mother_find_moment", json!({"clue":query}))
            .unwrap();
        assert_eq!(ids(&moments), expected, "{query}");
        if !expected.is_empty() {
            for excerpt in [
                &garden["records"][0]["matchExcerpt"],
                &moments["records"][0]["excerpt"],
            ] {
                let text = excerpt.as_str().unwrap();
                assert!(text.contains("handwritten postcards") && !text.contains("capturedAt"));
            }
        }
    }
    let original = store
        .v1_call(&auth, "mother_get_record", json!({"id":id}))
        .unwrap();
    assert_eq!(original["content"], content);
    let ordinary = write(
        &store,
        &auth,
        &template,
        "Example",
        r#"{"speaker":"capturedAt"}"#,
    );
    assert_eq!(
        ids(&found(
            &search,
            &store,
            &auth,
            "capturedAt speaker",
            "literal"
        )),
        [ordinary]
    );
}

#[test]
fn hybrid_combines_both_rankings_without_moving_exact_phrases_or_breaking_paging() {
    struct Rankings;
    impl Encoder for Rankings {
        fn profile(&self) -> EmbeddingProfile {
            EmbeddingProfile {
                version: 1,
                model: "test:fusion".into(),
                profile: "test:fusion".into(),
                dimensions: 2,
            }
        }
        fn query(&self, _: &str) -> Result<Vec<f32>> {
            Ok(vec![1., 0.])
        }
        fn passages(&self, text: &str) -> Result<EncodedPassages> {
            let values = if text.contains("relocated") {
                vec![1., 0.]
            } else if text.contains("apartment") {
                vec![0.8, 0.6]
            } else {
                vec![0., 1.]
            };
            Ok(EncodedPassages {
                partial: false,
                passages: vec![EncodedPassage {
                    start: 0,
                    end: text.len(),
                    values,
                }],
            })
        }
    }
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("no-model"));
    let both = write(&store, &auth, &template, "Move", "Kai relocated to Lisbon.");
    let words = write(
        &store,
        &auth,
        &template,
        "Keys",
        "Kai packed the flat keys for Lisbon.",
    );
    let meaning = write(
        &store,
        &auth,
        &template,
        "Home",
        "The new apartment overlooks the river.",
    );
    let ask = |args| search.search_with(&store, &auth, args, &Rankings).unwrap();
    let query = "Kai Lisbon flat";
    let first = ask(json!({"query":query,"limit":1}));
    assert_eq!(ids(&first), [both]);
    assert_eq!(
        first["search"]["fusion"],
        json!({"method":"rrf","k":60,"wordWeight":2,"meaningWeight":1})
    );
    let next = ask(json!({"query":query,"cursor":first["pagination"]["nextCursor"]}));
    assert_eq!(first["search"]["answerEvidence"]["ids"], json!(ids(&first)));
    assert_eq!(next["search"]["answerEvidence"]["ids"], json!([words]));
    assert_eq!(next["records"][1]["leadOnly"], "meaning_only");
    assert_eq!(ids(&next), [words, meaning]);
    let phrase = write(&store, &auth, &template, "Exact lookup", "Kai Lisbon flat");
    assert_eq!(ids(&ask(json!({"query":query})))[0], phrase);
    assert_eq!(
        ask(json!({"query":query,"mode":"semantic"}))["search"]["stages"],
        json!(["meaning"])
    );
    assert_eq!(
        ask(json!({"query":query,"mode":"literal"}))["search"]["stages"],
        json!(["words"])
    );
    for code in ["cedar-ticket", "cedar_ticket", "Cedar-47"] {
        let missing = ask(json!({"query":code}));
        assert_eq!(
            missing["search"]["answerEvidence"],
            json!({"ids":[],"abstainedAt":"retrieval"})
        );
        assert_eq!(missing["search"]["identifierRequiresText"], true);
        assert!(ids(&missing).is_empty());
        assert!(!ids(&ask(json!({"query":code,"mode":"semantic"}))).is_empty());
    }
    let code = write(
        &store,
        &auth,
        &template,
        "Packing",
        "Cedar-47 goes to Lisbon.",
    );
    assert_eq!(ids(&ask(json!({"query":"Cedar-47"}))), [code]);
    assert!(!ids(&ask(json!({"query":"Which long-term rental?"}))).is_empty());
}

#[test]
fn name_alone_remains_discoverable_but_is_flagged_for_verification() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("no-model"));
    write(
        &store,
        &auth,
        &template,
        "Dinner",
        "Emilia Raine hosted the potluck.",
    );
    for (query, flagged) in [
        ("Where is Emilia Raine's office?", true),
        ("where is emilia raine's office?", true),
        ("Emilia Raine", false),
        ("Who hosted Emilia Raine's potluck?", false),
        ("Emilia Raine hosted the potluck.", false),
    ] {
        let reply = found(&search, &store, &auth, query, "hybrid");
        assert_eq!(ids(&reply).len(), 1);
        let evidence = &reply["search"]["answerEvidence"];
        if flagged {
            assert_eq!(reply["records"][0]["leadOnly"], "name_only");
            assert_eq!(evidence, &json!({"ids":[],"abstainedAt":"evidence_check"}));
        } else {
            assert_eq!(evidence, &json!({"ids":ids(&reply),"abstainedAt":null}));
        }
        let literal = found(&search, &store, &auth, query, "literal");
        assert_eq!(ids(&literal), ids(&reply));
        assert!(literal["search"].get("answerEvidence").is_none());
        assert_eq!(
            reply["records"][0]["recallReason"]["possibleNameOnly"] == true,
            flagged,
            "{query}"
        );
    }
    let other = found(
        &search,
        &store,
        &auth,
        "Did Santiago host the dinner potluck?",
        "hybrid",
    );
    assert_eq!(other["records"][0]["leadOnly"], "missing_name");
    assert_eq!(other["search"]["answerEvidence"]["ids"], json!([]));
    let when = "When was Emilia Raine's potluck?";
    let undated = found(&search, &store, &auth, when, "hybrid");
    assert_eq!(undated["records"][0]["leadOnly"], "missing_time");
    let dated = write(
        &store,
        &auth,
        &template,
        "Invitation",
        "Emilia Raine hosted the potluck on Friday.",
    );
    let dated_page = found(&search, &store, &auth, when, "hybrid");
    assert_eq!(ids(&dated_page).len(), 2);
    assert_eq!(
        dated_page["search"]["answerEvidence"]["ids"],
        json!([dated])
    );
}

#[test]
fn corroboration_requires_the_person_event_and_time_and_points_to_the_source() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("no-model"));
    let encoder = Synthetic::default();
    let ask = |query| {
        search
            .search_with(&store, &auth, json!({"query":query}), &encoder)
            .unwrap()
    };
    let note = "Renée Cruz dejó una nota. La mudanza será el 19 de abril.";
    let correct = write(&store, &auth, &template, "Nota de Renée Cruz", note);
    for (title, text) in [
        ("Renée Cruz", "Renée Cruz confirmó una cita el 12 de abril."),
        (
            "Renée Costa",
            "Renée Costa prepara la mudanza el 3 de marzo.",
        ),
        (
            "Renée Cruz",
            "Renée Cruz llamó. Bianca prepara la mudanza el 3 de marzo.",
        ),
        ("Renée Cruz", "Renée Cruz y la mudanza sin fecha."),
    ] {
        write(&store, &auth, &template, title, text);
    }
    let answer = ask("When is Renée Cruz moving?");
    assert_eq!(answer["records"].as_array().unwrap().len(), 5);
    assert_eq!(answer["search"]["answerEvidence"]["ids"], json!([correct]));
    let record = answer["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == correct)
        .unwrap();
    let span = &record["recallReason"]["corroboration"];
    assert_eq!(span["kind"], "relocation");
    let bytes = |key: &str| span[key].as_u64().unwrap() as usize;
    assert_eq!(
        note[bytes("startByte")..bytes("endByte")].trim(),
        "La mudanza será el 19 de abril."
    );
    let unrelated = ask("When is Renée Cruz graduating?");
    assert_eq!(unrelated["search"]["answerEvidence"]["ids"], json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "小明的校园",
        "小明在课堂上画了风车。",
    );
    assert_eq!(
        ask("小明画了什么？")["search"]["answerEvidence"]["ids"],
        json!([id])
    );
    assert_eq!(
        ask("小明的 phone number？")["search"]["answerEvidence"]["ids"],
        json!([])
    );
    write(
        &store,
        &auth,
        &template,
        "音楽の予定",
        "バイオリンの曜日は金曜です。",
    );
    assert_eq!(
        ask("リンカーンの合唱は何曜日？")["search"]["answerEvidence"]["ids"],
        json!([])
    );
}

#[test]
fn questions_rank_by_shared_words_and_unrelated_questions_stay_empty() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let trip = write(
        &store,
        &auth,
        &template,
        "Trip plans",
        "Kai moved to Lisbon in March and adopted a grey cat.",
    );
    write(
        &store,
        &auth,
        &template,
        "Kai's bike",
        "Kai repaired the bike chain.",
    );
    write(
        &store,
        &auth,
        &template,
        "Lisbon weather",
        "Lisbon is mild in March.",
    );
    write(
        &store,
        &auth,
        &template,
        "Photo task",
        "Resize the cat photo.",
    );
    let literal = |query: &str| found(&search, &store, &auth, query, "literal");

    assert_eq!(
        ids(&literal("moved to Lisbon")),
        std::slice::from_ref(&trip)
    );
    assert_eq!(
        ids(&literal("Where did Kai move in Lisbon?")),
        std::slice::from_ref(&trip)
    );
    assert_eq!(ids(&literal("Kai Lisbon March"))[0], trip);
    assert_eq!(
        literal("Kai Lisbon March")["pagination"]["matchingRecords"],
        2
    );
    assert!(ids(&literal("Kai's passport number")).is_empty());
    assert!(ids(&literal("what is it")).is_empty());
    let stop = literal("the");
    assert_eq!(stop["pagination"]["matchingRecords"], 3);
    assert!(
        stop["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["recallReason"]["lexical"] == "query phrase")
    );

    let words = literal("Kai Lisbon");
    assert_eq!(
        words["records"][0]["recallReason"],
        json!({"lexical":{"queryWords":["kai","lisbon"]},"semantic":false})
    );
    assert_eq!(words["search"]["lexicalRanking"], "bm25-v6");
    assert_eq!(words["search"]["minimumMatchedUnits"], 2);
    assert_eq!(
        literal("moved to Lisbon")["records"][0]["recallReason"]["lexical"],
        "query phrase"
    );
    let hybrid = found(&search, &store, &auth, "Kai Lisbon", "hybrid");
    assert_eq!(hybrid["search"]["effectiveMode"], "literal");
    assert_eq!(ids(&hybrid), [trip]);
}

#[path = "garden_compat_search/citation_audit.rs"]
mod citation_audit;
#[path = "garden_compat_search/compound.rs"]
mod compound;
#[path = "garden_compat_search/conversational.rs"]
mod conversational;
#[path = "garden_compat_search/evidence_selection.rs"]
mod evidence_selection;
#[path = "garden_compat_search/grounding.rs"]
mod grounding;
#[path = "garden_compat_search/multilingual.rs"]
mod multilingual;
#[path = "garden_compat_search/pairs.rs"]
mod pairs;
#[path = "garden_compat_search/translated_events.rs"]
mod translated_events;
#[path = "garden_compat_search/verifier.rs"]
mod verifier;
#[path = "garden_compat_search/working.rs"]
mod working;

#[test]
fn an_identifier_ranks_first_even_when_other_records_share_its_words() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let code = write(
        &store,
        &auth,
        &template,
        "Note",
        "The codeword is glass-orchid, kept in a long sentence about nothing else at all.",
    );
    write(
        &store,
        &auth,
        &template,
        "Glass orchid shelf",
        "A glass orchid sits on the glass shelf beside another orchid.",
    );
    let setting = write(
        &store,
        &auth,
        &template,
        "Settings",
        "Set noise_budget to 3 before the long evening rehearsal begins.",
    );
    write(
        &store,
        &auth,
        &template,
        "Budget noise",
        "The budget meeting had a lot of noise about the budget.",
    );
    for (query, first) in [("glass-orchid", &code), ("noise_budget", &setting)] {
        let reply = found(&search, &store, &auth, query, "literal");
        assert_eq!(&ids(&reply)[0], first, "{query}");
        assert_eq!(reply["pagination"]["matchingRecords"], 2, "{query}");
        assert_eq!(
            reply["records"][0]["recallReason"]["lexical"],
            "query phrase"
        );
    }
}

#[test]
fn records_a_client_cannot_read_never_change_its_ranking() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let lamp = write(
        &store,
        &auth,
        &template,
        "Amber lamp",
        "The lamp stands beside the door.",
    );
    let garden = write(
        &store,
        &auth,
        &template,
        "Garden lamp",
        "The door sticks every winter morning.",
    );
    let shared = store
        .v1_grant(
            "shared",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("synthetic-shared".into()),
                records: vec![lamp.clone(), garden.clone()],
            },
            None,
        )
        .unwrap();
    let before = found(&search, &store, &shared, "amber door winter", "literal");
    assert_eq!(ids(&before), [lamp.clone(), garden.clone()]);
    for n in 0..10 {
        write(
            &store,
            &auth,
            &template,
            &format!("Amber bead {n}"),
            "An amber bead sits on the shelf by the door.",
        );
    }
    let after = found(&search, &store, &shared, "amber door winter", "literal");
    let restricted = found(&search, &store, &shared, "amber bead", "hybrid");
    assert_eq!(
        restricted["search"]["answerEvidence"],
        json!({"ids":[],"abstainedAt":"retrieval"})
    );
    assert_eq!(ids(&after), [lamp, garden]);
    assert_eq!(after["pagination"]["matchingRecords"], 2);
}

#[test]
fn a_revised_record_is_found_by_its_new_words_and_not_its_old_ones() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let id = write(
        &store,
        &auth,
        &template,
        "Harbor notes",
        "The lantern on the north pier is painted teal.",
    );
    write(
        &store,
        &auth,
        &template,
        "Garden notes",
        "The gate by the shed is painted white.",
    );
    for mode in ["literal", "hybrid"] {
        assert_eq!(
            ids(&found(&search, &store, &auth, "lantern teal", mode)),
            std::slice::from_ref(&id)
        );
        assert!(ids(&found(&search, &store, &auth, "beacon crimson", mode)).is_empty());
    }
    let mut revise = template.clone();
    revise["operationId"] = json!(Uuid::new_v4().to_string());
    revise["id"] = json!(id);
    revise["expectedRevision"] = json!(1);
    revise["record"]["title"] = json!("Harbor notes");
    revise["record"]["content"] = json!("The beacon on the north pier is painted crimson.");
    store.v1_call(&auth, "mother_write_record", revise).unwrap();
    for mode in ["literal", "hybrid"] {
        assert!(
            ids(&found(&search, &store, &auth, "lantern teal", mode)).is_empty(),
            "{mode}"
        );
        assert_eq!(
            ids(&found(&search, &store, &auth, "beacon crimson", mode)),
            std::slice::from_ref(&id),
            "{mode}"
        );
    }
    let mut retitle = template.clone();
    retitle["operationId"] = json!(Uuid::new_v4().to_string());
    retitle["id"] = json!(id);
    retitle["expectedRevision"] = json!(2);
    retitle["record"]["title"] = json!("Lighthouse log");
    retitle["record"]["content"] = json!("The beacon on the north pier is painted crimson.");
    store
        .v1_call(&auth, "mother_write_record", retitle)
        .unwrap();
    assert!(ids(&found(&search, &store, &auth, "harbor beacon", "literal")).is_empty());
    assert_eq!(
        found(&search, &store, &auth, "lighthouse log", "literal")["records"][0]["recallReason"]["lexical"],
        "query phrase"
    );
    assert_eq!(
        found(&search, &store, &auth, "lighthouse crimson", "literal")["records"][0]["recallReason"]
            ["lexical"],
        json!({"queryWords":["lighthouse","crimson"]})
    );
    assert!(ids(&found(&search, &store, &auth, "harbor teal", "literal")).is_empty());
}

#[test]
fn clues_find_other_word_forms_and_unspaced_text_after_exact_spellings() {
    let (dir, store, auth, template) = fixture();
    let ticket = write(
        &store,
        &auth,
        &template,
        "The pier",
        "We kept one blue ticket from the ferry.",
    );
    let tickets = write(
        &store,
        &auth,
        &template,
        "A drawer",
        "It holds tickets for two ferries.",
    );
    let news = write(
        &store,
        &auth,
        &template,
        "Radio",
        "We heard the news about a new bridge.",
    );
    let tree = write(
        &store,
        &auth,
        &template,
        "外婆的花园",
        "我们在外婆的花园里种了一棵柠檬树。",
    );
    let garden = |clue: &str| {
        store
            .v1_garden_search(json!({"clue":clue,"area":"all","includeKeepsakes":false,"offset":0}))
            .unwrap()
    };
    let moment = |clue: &str| {
        store
            .v1_call(&auth, "mother_find_moment", json!({"clue":clue}))
            .unwrap()
    };
    for (clue, first, second) in [
        ("tickets", &tickets, &ticket),
        ("ticket", &ticket, &tickets),
        ("ferries", &tickets, &ticket),
    ] {
        assert_eq!(
            ids(&garden(clue)),
            [first.clone(), second.clone()],
            "{clue}"
        );
        assert_eq!(
            ids(&moment(clue)),
            [first.clone(), second.clone()],
            "{clue}"
        );
    }
    assert_eq!(
        garden("ferries")["records"][1]["matchedWords"],
        json!(["ferry"])
    );
    assert_eq!(
        moment("ferries")["records"][1]["recallReason"]["matchedWords"],
        json!(["ferry"])
    );
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    for mode in ["literal", "hybrid"] {
        for (clue, first, second) in [
            ("tickets", &tickets, &ticket),
            ("ticket", &ticket, &tickets),
        ] {
            let page = found(&search, &store, &auth, clue, mode);
            assert_eq!(ids(&page), [first.clone(), second.clone()], "{mode} {clue}");
            if mode == "hybrid" {
                assert_eq!(page["search"]["answerEvidence"]["ids"], json!([first]));
                assert_eq!(page["records"][1]["leadOnly"], "word_form");
            }
        }
        assert!(ids(&found(&search, &store, &auth, "newest", mode)).is_empty());
    }
    let context = store
        .v1_context(&auth, json!({"query":"tickets"}), &Default::default())
        .unwrap();
    assert_eq!(ids(&context).len(), 2);
    assert!(ids(&garden("newest")).is_empty() && ids(&garden("ticketless")).is_empty());
    assert_eq!(ids(&garden("news")), [news]);
    for clue in ["柠檬树", "外婆的花园里种了什么？"] {
        assert_eq!(ids(&moment(clue)), std::slice::from_ref(&tree), "{clue}");
    }
}

#[test]
fn hybrid_search_keeps_legacy_fragments_as_leads_after_whole_words() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing-local-model"));
    let right = write(&store, &auth, &template, "Visit", "We kept a red ticket.");
    let related = write(&store, &auth, &template, "Drawer", "Two red tickets.");
    let partial = write(
        &store,
        &auth,
        &template,
        "Departure",
        "Prepared ticketless travel.",
    );
    for query in ["red", "red ticket", "ticket"] {
        let reply = found(&search, &store, &auth, query, "hybrid");
        assert_eq!(reply["pagination"]["matchingRecords"], 3, "{query}");
        assert_eq!(reply["records"][2]["id"], partial, "{query}");
        assert_eq!(reply["records"][2]["leadOnly"], "fragment_only");
        assert_eq!(
            reply["records"][2]["recallReason"]["lexical"],
            "query fragment"
        );
        let context = store
            .v1_context(&auth, json!({"query":query}), &Default::default())
            .unwrap();
        for legacy in [context, found(&search, &store, &auth, query, "literal")] {
            assert_eq!(ids(&legacy).len(), 3, "{query}");
            assert!(ids(&legacy).contains(&partial));
        }
        if query == "red" {
            assert_eq!(
                reply["search"]["answerEvidence"]["ids"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        } else {
            assert_eq!(reply["records"][0]["id"], right);
            assert_eq!(reply["records"][1]["id"], related);
            assert_eq!(reply["search"]["answerEvidence"]["ids"], json!([right]));
            assert_eq!(reply["records"][1]["leadOnly"], "word_form");
        }
    }
    let page = search
        .search_with(
            &store,
            &auth,
            json!({"query":"ticket","mode":"hybrid"}),
            &Synthetic::default(),
        )
        .unwrap();
    assert_eq!(page["search"]["semanticUsed"], true);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([right]));
    assert_eq!(page["records"][0]["id"], right);
}

#[test]
fn moments_show_a_late_match_in_the_original_text() {
    let (_dir, store, auth, template) = fixture();
    let story = format!(
        "{} The blue ticket was still in my pocket. {}",
        "İ🌱 ".repeat(260),
        "Afterwards. ".repeat(80)
    );
    write(&store, &auth, &template, "Boarding", &story);
    let reply = store
        .v1_call(&auth, "mother_find_moment", json!({"clue":"tickets"}))
        .unwrap();
    let excerpt = reply["records"][0]["excerpt"].as_str().unwrap();
    assert!(excerpt.contains("blue ticket was still in my pocket"));
    assert!(excerpt.starts_with('…') && excerpt.ends_with('…'));
    assert!(excerpt.encode_utf16().count() <= 180);
    assert!(story.contains(excerpt.trim_matches('…')));
}

#[test]
fn garden_clues_keep_combining_marks_with_their_letters() {
    let (_dir, store, auth, template) = fixture();
    let tree = write(&store, &auth, &template, "Garden", "เราปลูกต้นมะนาวในสวน");
    let coffee = write(&store, &auth, &template, "Lunch", "A cafe\u{301} table.");
    for (clue, expected) in [
        ("ต้นมะนาว", vec![tree]),
        ("ต้นไม้", vec![]),
        ("cafe\u{301}", vec![coffee]),
        ("cafe", vec![]),
    ] {
        let page = store
            .v1_garden_search(json!({"clue":clue,"area":"all","includeKeepsakes":false,"offset":0}))
            .unwrap();
        let moments = store
            .v1_call(&auth, "mother_find_moment", json!({"clue":clue}))
            .unwrap();
        assert_eq!(ids(&page), expected, "{clue}");
        assert_eq!(ids(&moments), expected, "{clue}");
        if !expected.is_empty() {
            assert_eq!(page["records"][0]["matchedWords"], json!([clue]));
            assert_eq!(
                moments["records"][0]["recallReason"]["matchedWords"],
                json!([clue])
            );
        }
    }
}
