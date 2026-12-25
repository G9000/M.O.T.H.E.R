use super::*;

#[test]
fn dates_in_credits_and_story_dates_stay_separate() {
    for note in [
        "Source: A note from May 2024\nThe stage was painted.",
        "Source: A conversation on June 1, 2025, Asia/Tokyo. The stage was painted.",
        "The stage was painted.\n\n## Details\n- Time zone: UTC+02:00\n- Source: May 2024",
    ] {
        assert!(!time_clue(note), "{note}");
    }
    for note in [
        "Source: A letter. We painted on Tuesday.",
        "Source: Old diary, Asia/Tokyo. We painted on Tuesday.",
        "The stage was painted.\n\n## Details\nWe finished on Tuesday.",
        "The stage was painted.\n\n## Details\n- When: Tuesday\n- Source: Letter",
    ] {
        assert!(time_clue(note), "{note}");
    }
}

fn screen(title: &str, content: &str, question: &str, model: &EmbeddingProfile) -> Value {
    let query = Query::parse(json!({"query":question})).unwrap();
    let text = format!("{title}\n{content}");
    let document = crate::lexical::Document::new(title, content);
    let words = crate::lexical::Query::new(question);
    let lexical = crate::lexical::Statistics::new([&document], &words).score(&document, &words);
    let cache = HashMap::from([(
        "ref".into(),
        std::sync::Arc::new(Entry {
            partial: false,
            vectors: vec![cache::Vector {
                start: 0,
                end: text.len(),
                values: vec![1., 0.],
            }],
        }),
    )]);
    let snapshot = Snapshot {
        records: vec![Record {
            id: "ref".into(),
            revision: 3,
            digest: "synthetic".into(),
            text,
            value: json!({"title":title,"content":content}),
            literal: lexical.is_some(),
            lexical,
            phrase: false,
            focused: false,
            alias: None,
            other_form: None,
            support: None,
        }],
        access_binding: json!({}),
        fingerprint: "same".into(),
        base: json!({}),
    };
    semantic_response_validated(
        snapshot,
        &query,
        &cache,
        &[vec![1., 0.]],
        &Progress::default(),
        model,
        None,
    )
    .unwrap()
}

#[test]
fn e5_screen_reads_direct_clock_claims_and_rejects_uncertainty_and_competing_details() {
    let ask = |note, q| {
        screen(
            "Cora Díaz — travel",
            note,
            q,
            &crate::embedding::e5_profile(),
        )
    };
    let q = "What time does Cora Díaz arrive?";
    let detail = "Cora Díaz llega a las 18:05.";
    let page = ask(detail, q);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!(["ref"]));
    assert_eq!(
        page["records"][0]["recallReason"]["corroboration"],
        json!({"kind":"arrival","source":"content","startByte":0,"endByte":detail.len()})
    );
    assert_eq!(page["records"][0]["revision"], 3);
    for note in [
        "Cora Díaz llega a las 26:67.",
        "Cora Díaz llega el 23 de junio.",
        "Cora Díaz no llega a las 18:05.",
        "Cora Díaz sale a las 18:05.",
        "Cora Díaz llega a las 18:05?",
        "Cora Díaz llega a las 18:05. Cora Díaz llega a las 19:30.",
        "Cora Díaz dice que Rui llega a las 18:05.",
        "Cora Díaz llega mañana. Rui llega a las 18:05.",
        "Cora Díaz llega el 23 de junio; Rui viaja a las 18:05.",
        "Cora Díaz llega a las 18:05 y quizá más tarde.",
        r#"{"text":"Cora Díaz llega a las 18:05."}"#,
    ] {
        assert_eq!(
            ask(note, q)["search"]["answerEvidence"]["ids"],
            json!([]),
            "{note}"
        );
    }
    let modified = "What time does Cora Díaz arrive for work?";
    assert_eq!(
        ask(detail, modified)["search"]["answerEvidence"]["ids"],
        json!([])
    );
    let default = screen(
        "Cora Díaz — travel",
        detail,
        q,
        &crate::embedding::profile(),
    );
    assert!(default["search"].get("evidencePolicy").is_none());
    assert_eq!(default["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn e5_reconciles_an_exact_transcription_only_when_both_object_and_attribute_match() {
    let q = "ナオミの犬の名前は何ですか？";
    let note = "Naomi’s dog is named Pebble.";
    let e5 = crate::embedding::e5_profile();
    let ask = |body| screen("Naomi’s notes", body, q, &e5);
    let page = ask(note);
    assert_eq!(
        page["records"][0]["recallReason"]["corroboration"],
        json!({"kind":"name","source":"content","startByte":0,"endByte":note.len()})
    );
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!(["ref"]));
    for body in [
        "Naomi’s cat is named Pebble.",
        "Naomi’s dog lives nearby.",
        "Naomi’s dog is not called Pebble.",
        "Naomi’s dog is called Pebble. Naomi’s dog is named Sky.",
        "Nao’s dog is named Pebble.",
        r#"{"content":"Naomi’s dog is named Pebble."}"#,
    ] {
        assert_eq!(
            ask(body)["search"]["answerEvidence"]["ids"],
            json!([]),
            "{body}"
        );
    }
    let mini = screen("Naomi’s notes", note, q, &crate::embedding::profile());
    assert_eq!(mini["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn e5_does_not_substitute_a_shared_object_for_a_requested_action() {
    let ask = |note| {
        screen(
            "リナの自転車",
            note,
            "リナの自転車はどこで購入しましたか？",
            &crate::embedding::e5_profile(),
        )
    };
    assert_eq!(
        ask("リナの自転車は駅で保管しています。")["search"]["answerEvidence"]["ids"],
        json!([])
    );
    assert_eq!(
        ask("リナの自転車は東京で購入しました。")["search"]["answerEvidence"]["ids"],
        json!(["ref"])
    );
}

#[test]
fn e5_allows_an_establishment_to_repeat_its_name_before_a_copula() {
    let ask = |body| {
        screen(
            "Nadia Voss — studio",
            body,
            "Which days is Nadia Voss's workshop open?",
            &crate::embedding::e5_profile(),
        )
    };
    let ok = "Nadia Voss travaille au studio. Le studio est ouvert lundi.";
    assert_eq!(ask(ok)["search"]["answerEvidence"]["ids"], json!(["ref"]));
    for wrong in [
        "Nadia Voss travaille au studio. Le musée est ouvert lundi.",
        "Nadia Voss is travelling. The studio is open Monday.",
        "Nadia Voss travaille au studio. Le studio de Jules est ouvert lundi.",
    ] {
        assert_eq!(
            ask(wrong)["search"]["answerEvidence"]["ids"],
            json!([]),
            "{wrong}"
        );
    }
}

#[test]
fn e5_does_not_borrow_the_event_or_attribute_from_another_subject() {
    let ask = |body, q| screen("Nora Vale", body, q, &crate::embedding::e5_profile());
    for (q, note) in [
        (
            "When does Nora Vale arrive?",
            "Nora Vale is away. The courier arrives on June 9.",
        ),
        (
            "What time does Nora Vale open?",
            "Nora Vale is on leave. The kiosk opens at 10:30.",
        ),
        (
            "What is Nora's studio address?",
            "Nora's studio rent is high. Lin has a new address.",
        ),
        (
            "What time is Nora's appointment?",
            "Nora's appointment on Monday is cancelled.",
        ),
    ] {
        assert_eq!(
            ask(note, q)["search"]["answerEvidence"]["ids"],
            json!([]),
            "{q}"
        );
    }
    let q = "What time is Nora's appointment?";
    assert_eq!(
        ask("Nora's appointment is at 18:15.", q)["search"]["answerEvidence"]["ids"],
        json!(["ref"])
    );
}

#[test]
fn hybrid_lexical_screen_keeps_fragmentary_matches_as_leads() {
    for (q, weak, reason, strong) in [
        (
            "Where is Jo’s studio located?",
            "Maya's studio is located nearby. Jo runs the school.",
            "fragment_only",
            "Jo’s studio is located by the river.",
        ),
        (
            "マルコは何曜日に料理をしますか？",
            "リサは月曜日に料理をします。",
            "missing_name",
            "マルコは火曜日に料理をします。",
        ),
        (
            "明子が泳ぐのは何曜日ですか？",
            "明子が泳ぐ曜日は未定です。",
            "missing_time",
            "明子が泳ぐのは木曜です。",
        ),
    ] {
        for profile in [crate::embedding::profile(), crate::embedding::e5_profile()] {
            let ask = |note| screen("Notes", note, q, &profile);
            let lead = ask(weak);
            assert_eq!(lead["records"][0]["leadOnly"], reason, "{q}");
            assert_eq!(lead["search"]["answerEvidence"]["ids"], json!([]));
            assert_eq!(
                ask(strong)["search"]["answerEvidence"]["ids"],
                json!(["ref"]),
                "{q}"
            );
        }
    }
}

fn contrast_page(mode: &str, cursor: Option<&Value>, profile: &EmbeddingProfile) -> Result<Value> {
    let mut args = json!({"query":"North School","mode":mode,"limit":5});
    if let Some(c) = cursor {
        args["cursor"] = c.clone();
    }
    let query = Query::parse(args)?;
    let mut snapshot = Snapshot {
        records: vec![],
        access_binding: json!({}),
        fingerprint: "same".into(),
        base: json!({}),
    };
    let mut cache = HashMap::new();
    for i in 0..22 {
        let id = format!("note{i}");
        let title = match i {
            1 => "North Schoolhouse",
            6 => "North School",
            _ => "Route",
        };
        let text = format!("{title}\nLocal bus routes");
        let score = 0.85_f32 - i as f32 / 1000.;
        let sign = if matches!(i, 5 | 20) { -1. } else { 1. };
        let vector = cache::Vector {
            start: 0,
            end: text.len(),
            values: vec![score, sign * (1. - score * score).sqrt()],
        };
        cache.insert(
            id.clone(),
            std::sync::Arc::new(Entry {
                partial: false,
                vectors: vec![vector],
            }),
        );
        if i == 21 {
            continue;
        }
        let phrase = title.contains(&query.text);
        snapshot.records.push(Record {
            id,
            revision: 1,
            digest: "synthetic".into(),
            text,
            value: json!({"title":title,"content":"Local bus routes"}),
            literal: phrase,
            phrase,
            focused: false,
            lexical: None,
            alias: None,
            other_form: None,
            support: None,
        });
    }
    semantic_response_validated(
        snapshot,
        &query,
        &cache,
        &[vec![1., 0.]],
        &Progress::default(),
        profile,
        None,
    )
}

#[test]
fn e5_local_contrast_protects_phrases_leaders_and_the_tail_across_pages() {
    let e5 = crate::embedding::e5_profile();
    for mode in ["semantic", "hybrid"] {
        let mut page = contrast_page(mode, None, &e5).unwrap();
        assert_eq!(page["search"]["reranking"]["vectors"], 20);
        assert_eq!(page["search"]["reranking"]["budget"], 20);
        let (leader, distinct) = if mode == "hybrid" { (2, 3) } else { (1, 2) };
        assert_eq!(page["records"][leader - 1]["id"], "note6");
        assert_eq!(page["records"][leader]["id"], "note0");
        assert_eq!(page["records"][distinct]["id"], "note5");
        assert!(
            page["records"][distinct]["match"]["similarity"]
                .as_f64()
                .unwrap()
                < 0.85
        );
        if mode == "hybrid" {
            assert_eq!(
                page["search"]["answerEvidence"]["ids"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        }
        let mut ids = Vec::new();
        loop {
            ids.extend(
                page["records"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["id"].as_str().unwrap().to_owned()),
            );
            if page["pagination"]["hasMore"] == false {
                break;
            }
            page = contrast_page(mode, Some(&page["pagination"]["nextCursor"]), &e5).unwrap();
        }
        assert_eq!(ids.last().unwrap(), "note20");
        assert_eq!(ids.len(), 21);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 21);
    }
    let old = contrast_page("semantic", None, &crate::embedding::profile()).unwrap();
    assert!(old["search"].get("reranking").is_none());
    assert_eq!(old["records"][0]["id"], "note0");
    assert_eq!(
        contrast_page("semantic", Some(&old["pagination"]["nextCursor"]), &e5)
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
}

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
            other_form: None,
            support: None,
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
            reader_step: None,
        }],
        json!({"effectiveMode":"hybrid"}),
        None,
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
                other_form: None,
                support: None,
            });
        }
        semantic_response_validated(
            snapshot,
            &query,
            &cached,
            &[vec![1., 0.]],
            &Progress::default(),
            profile,
            None,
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
    for text in ["!!!", "\n\n", "... ?"] {
        let (from, to) = context_span(text, 0, text.len());
        assert!(from <= to && to <= text.len());
        let (from, to) = context_span(text, text.len(), text.len());
        assert!(from <= to && to <= text.len());
    }
}
