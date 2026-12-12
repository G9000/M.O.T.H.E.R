use super::*;

#[test]
fn semantic_codes_page_recent_exact_hits_before_strong_alternatives() {
    let run = |args: Value| {
        let query = Query::parse(args).unwrap();
        let mut cached = HashMap::new();
        let mut snapshot = Snapshot {
            records: Vec::new(),
            access_binding: json!(crate::access::ClientAccess::default()),
            fingerprint: "synthetic".into(),
            base: json!({}),
        };
        for (index, (id, note, similarity)) in [
            ("old", "First SKY-7.", 0.85_f32),
            ("new", "See (sky-7).", 0.4),
            ("alternative", "Skies over the ridge", 0.9),
            ("suffix", "SKY-78", 0.4),
            ("prefix", "sub_SKY-7", 0.4),
            ("weak", "Skyline", 0.4),
            ("below", "SKY-7", 0.2),
        ]
        .into_iter()
        .enumerate()
        {
            let text = format!("Memo\n{note}");
            let phrase = crate::lexical::contains_phrase("Memo", note, &query.text);
            cached.insert(
                id.to_owned(),
                std::sync::Arc::new(Entry {
                    partial: false,
                    vectors: vec![cache::Vector {
                        start: 0,
                        end: text.len(),
                        values: vec![similarity, (1. - similarity * similarity).sqrt()],
                    }],
                }),
            );
            snapshot.records.push(Record {
                id: id.into(),
                revision: 1,
                digest: "synthetic".into(),
                text,
                value: json!({"title":"Memo", "content":note, "updatedAt":format!("2026-01-0{}T00:00:00Z", index+1)}),
                literal: phrase,
                phrase,
                focused: false,
                lexical: None,
                alias: None,
            });
        }
        semantic_response_validated(
            snapshot,
            &query,
            &cached,
            &[vec![1., 0.]],
            &Progress::default(),
        )
        .unwrap()
    };
    let page = run(json!({"query":"sky-7", "mode":"semantic", "limit":1}));
    assert_eq!(page["search"]["semanticUsed"], true);
    assert_eq!(
        page["search"]["identifierPolicy"]["alternativeSimilarityFloor"],
        0.5
    );
    assert_eq!(page["records"][0]["id"], "new");
    assert_eq!(page["records"][0]["recallReason"]["exactIdentifier"], true);
    assert_eq!(page["omitted"], 2);
    let tail =
        run(json!({"query":"sky-7", "mode":"semantic", "cursor":page["pagination"]["nextCursor"]}));
    assert_eq!(tail["records"][0]["id"], "old");
    assert_eq!(tail["records"][1]["id"], "alternative");
    assert!(tail["records"][1]["recallReason"]["exactIdentifier"].is_null());
    assert_eq!(tail["pagination"]["hasMore"], false);
    let question = run(json!({"query":"What about sky-7?", "mode":"semantic"}));
    assert!(question["search"].get("identifierPolicy").is_none());
    assert_eq!(question["records"][0]["id"], "alternative");
    assert_eq!(question["records"].as_array().unwrap().len(), 6);
}

#[test]
fn short_match_keeps_bounded_neighbouring_sentence_context() {
    let text =
        "Header\nMembership may be terminated by written notice. Further monthly fees then cease.";
    let start = text.find("Further").unwrap();
    let (from, to) = context_span(text, start, text.len());
    assert!(text[from..to].contains("written notice"));
    assert!(from <= start);
    assert_eq!(to, text.len());
    let long = format!("{} End.", "a".repeat(500));
    let start = long.find("End").unwrap();
    let (from, to) = context_span(&long, start, long.len());
    assert_eq!(&long[from..to], "End.");
}

#[test]
fn neighbouring_context_survives_line_breaks_and_repeated_punctuation() {
    for separator in [".\n", ".\r\n", ".\n\n", "?! ", "... "] {
        let text = format!(
            "Header\nMembership may be terminated by written notice{separator}Further monthly fees then cease."
        );
        let start = text.find("Further").unwrap();
        let (from, to) = context_span(&text, start, text.len());
        assert!(
            text[from..to].contains("written notice"),
            "{separator:?} lost the previous sentence"
        );
        assert_eq!(to, text.len());
        let end = text.find("notice").unwrap() + "notice".len() + 1;
        let start = text.find("Membership").unwrap();
        let (from, to) = context_span(&text, start, end);
        assert!(
            text[from..to].ends_with("then cease."),
            "{separator:?} lost the next sentence"
        );
        assert!(text[from..to].starts_with("Header"));
    }
    let text = "Is it done?! Yes it is... Then stop.";
    let start = text.find("Yes").unwrap();
    let (from, to) = context_span(text, start, text.find(" Then").unwrap());
    assert_eq!(&text[from..to], text);
    // Text without any words still yields an in-bounds span.
    for text in ["!!!", "\n\n", "... ?"] {
        let (from, to) = context_span(text, 0, text.len());
        assert!(from <= to && to <= text.len());
        let (from, to) = context_span(text, text.len(), text.len());
        assert!(from <= to && to <= text.len());
    }
}
