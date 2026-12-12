use super::*;

// Supply a known winning encoder passage in the original title + newline +
// content coordinates. Exercise the same hybrid page as a meaning-only hit.
fn hybrid_passage(title: &str, content: &str, question: &str, passage: &str) -> Value {
    let text = format!("{title}\n{content}");
    let start = text.rfind(passage).unwrap();
    let query = Query::parse(json!({"query": question, "previewMaxChars": 0})).unwrap();
    Snapshot {
        records: vec![Record {
            id: "note".into(),
            revision: 1,
            digest: "synthetic".into(),
            text,
            value: json!({"title": title, "content": content}),
            literal: false,
            phrase: false,
            focused: false,
            lexical: None,
            alias: None,
        }],
        access_binding: json!({}),
        fingerprint: "synthetic".into(),
        base: json!({}),
    }
    .response(
        &query,
        vec![Hit {
            ordinal: 0,
            exact_identifier: false,
            similarity: Some(0.8),
            span: Some((start, start + passage.len())),
        }],
        json!({"effectiveMode":"hybrid"}),
    )
    .unwrap()
}

#[test]
fn late_passage_cites_the_complete_matching_sentence_in_content_bytes() {
    let title = "🌊 Léa Park — itinerary";
    let question = "When does Léa Park arrive?";
    let sentence = "Léa Park arrives on July 24.";
    for opening in ["", "Léa Park arrives on May 12.\n"] {
        let prefix = format!("{opening}{}\n", "波🌐".repeat(450));
        let content = format!("{prefix}{sentence} More notes.{}", "🌱".repeat(400));
        let page = hybrid_passage(title, &content, question, "arrives on July");
        let clue = &page["records"][0]["recallReason"]["corroboration"];
        assert_eq!(
            clue,
            &json!({"kind":"arrival","source":"content",
                "startByte":prefix.len(),"endByte":prefix.len() + sentence.len()})
        );
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!(["note"]));
        assert!(page["records"][0].get("leadOnly").is_none());
    }
}

#[test]
fn late_passage_cannot_borrow_another_sentence_subject_date_or_status() {
    let title = "Léa Park — itinerary";
    let question = "When does Léa Park arrive?";
    let padding = "🗺".repeat(700);
    for (detail, passage) in [
        ("Léa Park arrives on July 24. Rui is travelling.", "Rui"),
        ("Léa Park travels. The guide arrives on July 24.", "guide"),
        ("Léa Park arrives. Rui leaves on July 24.", "July"),
        ("Léa Park says Rui arrives on July 24.", "arrives"),
        ("Rui arrives to meet Léa Park on July 24.", "arrives"),
        ("Léa Park arrives late; Rui leaves on July 24.", "arrives"),
        ("Léa Park arrives after Rui departs on July 24.", "July"),
        ("Léa Park's arrival on July 24 was cancelled.", "arrival"),
        ("Léa Park arrives on July 24?", "July"),
        ("Léa Park departs on July 24.", "departs"),
    ] {
        let content = format!("{padding}\n{detail}");
        let page = hybrid_passage(title, &content, question, passage);
        assert_eq!(page["records"][0]["leadOnly"], "meaning_only", "{detail}");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
}

#[test]
fn late_passage_abstains_on_conflicting_dates_and_names_that_sound_like_dates() {
    for detail in [
        "May Bell arrives on June 2. May Bell arrives on June 9.",
        "May Bell arrives at gate 4.",
    ] {
        let content = format!("{}\n{detail}", "🌌".repeat(600));
        let page = hybrid_passage("May Bell", &content, "When does May Bell arrive?", detail);
        assert_eq!(page["records"][0]["leadOnly"], "meaning_only", "{detail}");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
}

#[test]
fn late_passage_preserves_multibyte_and_ordinal_dates_across_the_cutoff() {
    let prefix = format!("{}\n", "🌳".repeat(511));
    for (title, question, sentence, passage, kind) in [
        (
            "Mikas Abgabefrist",
            "Wann ist Mikas Abgabefrist?",
            "Mika muss den Bericht bis 19. Oktober einreichen.",
            "Oktober",
            "deadline",
        ),
        (
            "夏雨的笔记",
            "夏雨的背包是什么颜色？",
            "夏雨的背包是蓝色的。",
            "夏雨的背包",
            "subject_and_detail",
        ),
    ] {
        let content = format!("{prefix}{sentence}");
        let page = hybrid_passage(title, &content, question, passage);
        assert_eq!(
            page["records"][0]["recallReason"]["corroboration"],
            json!({"kind": kind, "source":"content",
                "startByte":prefix.len(), "endByte":content.len()})
        );
    }
}

#[test]
fn late_passage_skips_structured_capture_and_incomplete_sentences() {
    let detail = "Léa Park arrives on July 24";
    let padding = "海".repeat(900);
    for content in [
        format!(r#"  {{"metadata":"{padding}. {detail}."}}"#),
        format!("{}[\"{padding}. {detail}.\"]", " ".repeat(2200)),
        format!("Never {padding} {detail}."),
        format!("{padding}\n{detail} {padding} was cancelled."),
    ] {
        let page = hybrid_passage("Léa Park", &content, "When does Léa Park arrive?", detail);
        assert_eq!(page["records"][0]["leadOnly"], "meaning_only");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
}

#[test]
fn semantic_codes_page_recent_exact_hits_before_strong_alternatives() {
    let ranked = |args: Value, profile: &EmbeddingProfile| {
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
            profile,
        )
        .unwrap()
    };
    let run = |args| ranked(args, &crate::embedding::profile());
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
    let multilingual = |q: &str| {
        ranked(
            json!({"query":q, "mode":"semantic"}),
            &crate::embedding::e5_profile(),
        )
    };
    let exact = multilingual("sky-7");
    assert_eq!(exact["search"]["identifierPolicy"]["exactOnly"], true);
    assert_eq!(exact["search"]["model"], crate::embedding::E5_ID);
    assert_eq!(exact["records"].as_array().unwrap().len(), 2);
    assert_eq!(exact["records"][0]["id"], "new");
    assert_eq!(exact["records"][1]["id"], "old");
    assert_eq!(multilingual("x_90")["records"], json!([]));
    assert_eq!(
        multilingual("What about sky-7?")["records"][0]["id"],
        "alternative"
    );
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
