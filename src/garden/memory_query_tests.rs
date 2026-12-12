use super::*;
use crate::access::ClientAccess;
use uuid::Uuid;

struct Directions;

#[test]
fn background_index_capacity_preserves_prior_rows_and_defers_retries() {
    for bytes_full in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let id = || Uuid::new_v4().to_string();
        let (ws, generation) = (id(), id());
        let store =
            GardenStore::initialize(dir.path().join("capacity.redb"), &ws, &generation).unwrap();
        store.v1_initialize("Test").unwrap();
        let auth = store
            .v1_grant(
                "agent",
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        let save = |title: &str| {
            let result = store
                .v1_call(
                    &auth,
                    "mother_write_record",
                    json!({"operationId":id(),"workspaceId":ws,"generation":generation,
                        "expectedRevision":0,"record":{"kind":"memory","title":title,
                        "content":"Travel","status":"active","basis":"source"}}),
                )
                .unwrap();
            result["record"]["id"].as_str().unwrap().to_owned()
        };
        let first = save("train");
        let profile = Directions.profile();
        let scope = scope(&profile);
        let limits = cache::limits(profile.dimensions);
        assert_eq!(index_with(&store, &Directions, 1).unwrap().indexed, 1);
        let second = save("bike");

        // Simulate the remaining profile's rows with counters instead of 32,000 vectors.
        let tx = store.db.begin_write().unwrap();
        let original = read_usage(&tx, &scope).unwrap();
        let full = if bytes_full {
            Usage {
                bytes: limits.bytes - original.bytes + 1,
                ..original
            }
        } else {
            Usage {
                passages: limits.passages,
                ..original
            }
        };
        write_usage(&tx, &scope, full).unwrap();
        tx.commit().unwrap();
        let step = index_with(&store, &Directions, 1).unwrap();
        assert_eq!((step.failed, step.indexed, step.pending), (1, 0, 0));
        let idle = index_with(&store, &Directions, 1).unwrap();
        assert_eq!((idle.failed, idle.indexed, idle.pending), (0, 0, 0));
        let status = index_status(&store, None, &profile).unwrap();
        assert_eq!(status["complete"], false);
        assert_eq!(status["failures"][0]["id"], second);
        assert_eq!(status["failures"][0]["error"], "INDEX_CAPACITY");
        let mut state = {
            let tx = store.db.begin_read().unwrap();
            let rows = cached_rows(&tx, &scope, profile.dimensions).unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[&first].is_some());
            read_state(&tx, &profile).unwrap()
        };

        // Make the failure due and leave exactly one row free under both caps.
        state.failures.get_mut(&second).unwrap().at = "2000-01-01T00:00:00Z".into();
        let tx = store.db.begin_write().unwrap();
        let usage = read_usage(&tx, &scope).unwrap();
        assert_eq!((usage.bytes, usage.passages), (full.bytes, full.passages));
        write_usage(
            &tx,
            &scope,
            Usage {
                bytes: limits.bytes - original.bytes,
                passages: limits.passages - original.passages,
            },
        )
        .unwrap();
        write_state(&tx, &profile, &state).unwrap();
        tx.commit().unwrap();
        assert_eq!(index_with(&store, &Directions, 1).unwrap().indexed, 1);
        let status = index_status(&store, None, &profile).unwrap();
        assert_eq!(status["indexedRecords"], 2);
        assert_eq!(status["failedRecords"], 0);
        assert_eq!(status["complete"], true);
    }
}

impl Encoder for Directions {
    fn profile(&self) -> EmbeddingProfile {
        EmbeddingProfile {
            version: 1,
            model: "test:questions".into(),
            profile: "test:questions-v1".into(),
            dimensions: 2,
        }
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        Ok(if text == "travel" {
            vec![1., 0.]
        } else {
            vec![0., 1.]
        })
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        Ok(EncodedPassages {
            partial: false,
            passages: vec![EncodedPassage {
                start: 0,
                end: text.len(),
                values: if text.contains("train") {
                    vec![1., 0.]
                } else {
                    vec![0., 1.]
                },
            }],
        })
    }
}

#[test]
fn hybrid_questions_use_both_phrasings_without_publishing_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let id = || Uuid::new_v4().to_string();
    let (ws, generation) = (id(), id());
    let store =
        GardenStore::initialize(dir.path().join("synthetic.redb"), &ws, &generation).unwrap();
    store.v1_initialize("Test").unwrap();
    let auth = store
        .v1_grant(
            "agent",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let passage = "I cycled home. 🚲";
    let selected = json!({
        "format":"mother.selected-conversation.v1",
        "capturedAt":"2026-01-03T00:00:00Z",
        "sourceRef":"claude-code://session/private-marker",
        "originals":[{"speaker":"user","text":passage}]
    })
    .to_string();
    for (title, content) in [("train", "Journey"), ("bicycle", selected.as_str())] {
        store
            .v1_call(
                &auth,
                "mother_write_record",
                json!({"operationId":id(),"workspaceId":ws,
            "generation":generation,"expectedRevision":0,"record":{"kind":"memory","title":title,
            "content":content,"status":"active","basis":"source"}}),
            )
            .unwrap();
    }
    let search = NativeSearch::new(dir.path().join("missing"));
    let args = json!({"question":"How did I travel?"});
    let query = Query::question(args.clone()).unwrap();
    let snapshot = capture(&store, Audience::Client(&auth), &query, &search.terms).unwrap();
    let result = run(
        &search,
        &store,
        Audience::Client(&auth),
        &query,
        snapshot,
        &Directions,
    )
    .unwrap();
    assert_eq!(result["pagination"]["matchingRecords"], 2, "{result}");
    assert_eq!(result["search"]["semanticUsed"], true);
    assert_eq!(result["search"]["newlyIndexedRecords"], 0);
    let bike = result["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["title"] == "bicycle")
        .unwrap();
    // A similar passage is useful for navigation, but cannot on its own
    // enter the hybrid answer evidence passed to an assistant.
    assert_eq!(bike["leadOnly"], "meaning_only");
    assert_eq!(result["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(
        result["search"]["answerEvidence"]["abstainedAt"],
        "evidence_check"
    );
    assert_eq!(bike["excerpt"], passage);
    assert_eq!(bike["match"]["text"], passage);
    assert_eq!(bike["match"]["source"], "selected-conversation-preview");
    assert_eq!(bike["match"]["startByte"], 0);
    assert_eq!(bike["match"]["endByte"], passage.len());
    assert_eq!(bike["match"]["embeddingSource"], "title+newline+content");
    assert_eq!(
        bike["match"]["embeddingEndByte"],
        "bicycle\n".len() + selected.len()
    );
    assert!(!bike.to_string().contains("private-marker"));
    let train = result["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["title"] == "train")
        .unwrap();
    assert_eq!(train["match"]["source"], "title+newline+content");
    assert_eq!(search.write_transactions(), 0);
    let fallback = search.query(&store, &auth, args).unwrap();
    assert_eq!(fallback["search"]["reason"], "model_unavailable");
    assert_eq!(fallback["search"]["semanticUsed"], false);
    assert_eq!(fallback["records"], json!([]));
}
