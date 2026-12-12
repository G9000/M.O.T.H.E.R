use super::*;
use crate::access::ClientAccess;
use uuid::Uuid;

struct Directions;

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
