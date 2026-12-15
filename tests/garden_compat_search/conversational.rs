use super::*;

#[test]
fn explicit_property_questions_bridge_languages_without_guessing_a_name() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let preface = "午後。";
    let claim = "El gato de Iris se llama Sombra.";
    let note = format!("{preface}{claim}");
    let id = write(&store, &auth, &template, "El gato de Iris", &note);
    let ask = |q| found(&search, &store, &auth, q, "hybrid");
    for q in [
        "Iris 的猫叫什么名字？",
        "What is Iris’s cat called?",
        "What's Iris's cat's name?",
        "Can you remind me what’s Iris’s cat called?",
        "Comment s’appelle le chat de Iris ?",
    ] {
        let page = ask(q);
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]), "{q}");
        let hit = &page["records"][0];
        assert_eq!(hit["revision"], 1);
        assert_eq!(
            hit["recallReason"]["corroboration"],
            json!({"kind":"name","source":"content","startByte":preface.len(),"endByte":note.len()})
        );
    }
    let q = "Iris 的猫叫什么名字？";
    let query_page = search.query(&store, &auth, json!({"question":q})).unwrap();
    assert_eq!(query_page["search"]["answerEvidence"]["ids"], json!([id]));
    assert!(!ids(&found(&search, &store, &auth, q, "literal")).contains(&id));
    for other in [
        "Iris 的狗叫什么名字？",
        "Iris 的猫在哪里？",
        "Ira 的猫叫什么名字？",
    ] {
        assert_eq!(
            ask(other)["search"]["answerEvidence"]["ids"],
            json!([]),
            "{other}"
        );
    }
    store.set_keepsake(&id, true).unwrap();
    assert!(ids(&ask(q)).is_empty());
    store.set_keepsake(&id, false).unwrap();
    let second = write(
        &store,
        &auth,
        &template,
        "Iris's notebook",
        "Iris's cat is called Sand.",
    );
    let page = ask(q);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(ids(&page).len(), 2);
    let one = search
        .search(&store, &auth, json!({"query":q,"limit":1}))
        .unwrap();
    assert_eq!(one["records"][0]["leadOnly"], "multiple_accounts");
    assert_eq!(one["search"]["answerEvidence"]["ids"], json!([]));
    assert!(
        page["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["leadOnly"] == "multiple_accounts")
    );
    let viewer = store
        .v1_grant(
            "viewer",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("viewer".into()),
                records: vec![id.clone()],
            },
            None,
        )
        .unwrap();
    let granted = found(&search, &store, &viewer, q, "hybrid");
    assert_eq!(granted["search"]["answerEvidence"]["ids"], json!([id]));
    assert_eq!(granted["pagination"]["matchingRecords"], 1);
    store.set_keepsake(&second, true).unwrap();
    assert_eq!(ask(q)["search"]["answerEvidence"]["ids"], json!([id]));
}

#[test]
fn direct_matches_skip_inferences_and_incomplete_accounts() {
    let (dir, store, auth, mut template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "Where’s Talia’s library?";
    let claim = "La biblioteca de Talia está en Quito.";
    let title = "La biblioteca de Talia";
    write(
        &store,
        &auth,
        &template,
        title,
        &format!("{claim} {}", "x".repeat(2048)),
    );
    template["record"]["basis"] = json!("model_inference");
    write(&store, &auth, &template, title, claim);
    let selected =
        || found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone();
    assert_eq!(selected(), json!([]));
    template["record"]["basis"] = json!("owner_statement");
    let id = write(&store, &auth, &template, title, claim);
    assert_eq!(selected(), json!([id]));
}

#[test]
fn a_word_match_cannot_override_a_withdrawal_or_an_inference() {
    let (dir, store, auth, mut template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let question = "What is Jules's boat called?";
    let title = "Jules's boat";
    for body in [
        "Jules's boat is called Wren. That was incorrect.",
        "Jules's boat is called Tide if the name is available.",
        "Jules's boat is called Sea. Jules's boat is called Bay.",
        "Jules's boat is called Fern, but I am not sure.",
    ] {
        write(&store, &auth, &template, title, body);
    }
    template["record"]["basis"] = json!("model_inference");
    write(
        &store,
        &auth,
        &template,
        title,
        "Jules's boat is called Gull.",
    );
    let page = found(&search, &store, &auth, question, "hybrid");
    assert_eq!(ids(&page).len(), 5);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    let hits = page["records"].as_array().unwrap();
    assert_eq!(
        hits.iter()
            .filter(|r| r["leadOnly"] == "uncertain_account")
            .count(),
        4
    );
    assert_eq!(
        hits.iter()
            .filter(|r| r["leadOnly"] == "inferred_account")
            .count(),
        1
    );
    let words = found(&search, &store, &auth, "Jules's boat", "literal");
    assert_eq!(ids(&words).len(), 5);
}

#[test]
fn direct_location_must_belong_to_the_requested_person_and_thing() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "Where is Talia's library?";
    for body in [
        "La biblioteca de Dalia está en Quito.",
        "La escuela de Talia está en Quito.",
        "La biblioteca de Talia no está en Quito.",
        "¿La biblioteca de Talia está en Quito?",
        "La biblioteca de Talia está en Quito. La biblioteca de Talia está en Lima.",
        "La biblioteca de Talia está en Quito, pero es un error.",
        "La biblioteca de Talia está en Quito, maybe.",
        "La biblioteca de Talia está en Quito, si llega el permiso.",
        "La biblioteca de Talia está en Quito. That was incorrect.",
    ] {
        write(&store, &auth, &template, "La biblioteca de Talia", body);
    }
    let id = write(
        &store,
        &auth,
        &template,
        "La biblioteca de Talia",
        "La biblioteca de Talia está en Lima.",
    );
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]));
    assert_eq!(
        page["records"][0]["recallReason"]["corroboration"]["kind"],
        "location"
    );
}

#[test]
fn dates_in_source_credits_do_not_establish_when_an_event_happened() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let when = "When did we paint the hallway?";
    let unknown = write(
        &store,
        &auth,
        &template,
        "Hallway",
        "We did paint the hallway.\n\n## Details\n- Source: Notebook transcribed 2026-04-10",
    );
    let known = write(
        &store,
        &auth,
        &template,
        "Hallway",
        "We did paint the hallway.\r\n\r\n## Details\r\n- When: June 2024\r\n- Source: Notebook",
    );
    let page = found(&search, &store, &auth, when, "hybrid");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([known]));
    assert!(
        page["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|hit| hit["id"] == unknown && hit["leadOnly"] == "missing_time")
    );
}

#[test]
fn conversational_questions_use_the_approved_project_name_and_requested_subject() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let good = write(
        &store,
        &auth,
        &template,
        "Cloud Lark",
        "Our decision was to use local backups.",
    );
    let no_subject = write(
        &store,
        &auth,
        &template,
        "Old Port",
        "We decided to replace the backups.",
    );
    write(
        &store,
        &auth,
        &template,
        "Cloud Lark",
        "The website is online again.",
    );
    let question = "Can you remind me what we decided about backups for Fern?";
    let ask = |cursor: Option<Value>| {
        let mut args = json!({"query":question,"limit":1});
        if let Some(cursor) = cursor {
            args["cursor"] = cursor;
        }
        search.search(&store, &auth, args)
    };
    store.project_alias("Cloud Lark", "Fern", false).unwrap();
    let first = ask(None).unwrap();
    assert_eq!(ids(&first), std::slice::from_ref(&good));
    assert_eq!(first["search"]["answerEvidence"]["ids"], json!([good]));
    assert_eq!(
        first["records"][0]["recallReason"]["lexical"]["projectName"],
        "cloud lark"
    );
    let cursor = first["pagination"]["nextCursor"].clone();
    let second = ask(Some(cursor.clone())).unwrap();
    assert_eq!(ids(&second), [no_subject]);
    assert_eq!(second["search"]["answerEvidence"]["ids"], json!([]));
    let specific = search
        .query(&store, &auth, json!({"question":question}))
        .unwrap();
    assert_eq!(specific["records"][0]["id"], good);
    for paraphrase in [
        "Do you remember what we decided about backups for Fern?",
        "What's our backup decision for Fern?",
        "What’s our backup decision for Fern again",
    ] {
        let page = found(&search, &store, &auth, paraphrase, "hybrid");
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([good]),
            "{paraphrase}: {page}"
        );
    }
    store.project_alias("Cloud Lark", "Fern", true).unwrap();
    assert_eq!(ask(Some(cursor)).unwrap_err().code(), "CURSOR_STALE");
    assert_eq!(
        ask(None).unwrap()["search"]["answerEvidence"]["ids"],
        json!([])
    );
}

#[test]
fn natural_language_separates_project_evaluation_from_language_support() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let target = write(
        &store,
        &auth,
        &template,
        "S.K.Y. — test report",
        "Cross-language retrieval scored 63 percent in the last evaluation.",
    );
    write(
        &store,
        &auth,
        &template,
        "Sky — release",
        "I remember things went well. Another language is now available.",
    );
    write(
        &store,
        &auth,
        &template,
        "Other project",
        "Another language test measured retrieval accuracy and recall.",
    );
    let question = "How well does Sky remember things when I ask in another language?";
    for page in [
        found(&search, &store, &auth, question, "hybrid"),
        search
            .search_with(
                &store,
                &auth,
                json!({"query":question}),
                &Synthetic::default(),
            )
            .unwrap(),
    ] {
        assert_eq!(page["records"][0]["id"], target, "{page}");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([target]));
    }
}

#[test]
fn hybrid_questions_keep_incomplete_or_unknown_facts_as_leads() {
    for (question, irrelevant, correct) in [
        (
            "What is Ava Reed's office address?",
            "Ava Reed's office address is unknown.",
            "Ava Reed’s office address is 14 East Street.",
        ),
        (
            "What is Ava Reed's office address?",
            "Ava Reed works here. Ava Stone's office address is 14 East Street.",
            "Ava Reed's office address is 9 Elm Lane.",
        ),
        (
            "Where is Mina Cruz's studio?",
            "Mina Cruz studies here. Lin's studio is in Málaga.",
            "Mina Cruz's studio is in Kyoto.",
        ),
        (
            "What time is Arun's meeting?",
            "Arun's meeting was postponed. The café opens at 9:00.",
            "Arun's meeting is at noon.",
        ),
        (
            "When is Gemma's rehearsal?",
            "Gemma's rehearsal is pending. Ana returns on Thursday.",
            "Gemma's rehearsal is on Tuesday.",
        ),
        (
            "Could you remind me when Gemma's rehearsal is?",
            "Gemma's rehearsal is pending. Ana returns on Thursday.",
            "Gemma's rehearsal is on Tuesday.",
        ),
        (
            "What is Rami's jersey number?",
            "I checked Rami's jersey number.",
            "Rami's jersey number is 22.",
        ),
        (
            "How many seats does Luisa's van have?",
            "Luisa's van has new seats. Lucy's van has 6 seats.",
            "Luisa's van has six seats.",
        ),
    ] {
        let (dir, store, auth, template) = fixture();
        let search = NativeSearch::new(dir.path().join("absent"));
        let right = write(&store, &auth, &template, "Notes", correct);
        let wrong = write(&store, &auth, &template, "Recent update", irrelevant);
        let page = found(&search, &store, &auth, question, "hybrid");
        assert_eq!(ids(&page), [right.clone(), wrong]);
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([right]),
            "{question}: {page}"
        );
    }
}

#[test]
fn questions_reuse_the_english_glossary_and_respect_compound_names() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let first = write(
        &store,
        &auth,
        &template,
        "Transport",
        "Sam Lee's bicycle is beside the bridge.",
    );
    write(
        &store,
        &auth,
        &template,
        "Travel",
        "Sam Li's bike is in the garage.",
    );
    write(
        &store,
        &auth,
        &template,
        "Film",
        "Sam Lee's bike was in the film but the location is unknown.",
    );
    let q = "Where is Sam Lee’s bike?";
    let reply = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(
        reply["search"]["answerEvidence"]["ids"],
        json!([first]),
        "{reply}"
    );
}

#[test]
fn qualified_named_questions_compete_before_the_bounded_question_pass() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    store.project_alias("Moon Gate", "Orchid", false).unwrap();
    let good = write(
        &store,
        &auth,
        &template,
        "Moon Gate",
        "We decided to keep all recordings local.",
    );
    for n in 0..24 {
        write(
            &store,
            &auth,
            &template,
            &format!("Other project {n}"),
            "We chose what to do about recordings.",
        );
    }
    let q = "Remind me what we chose about recordings for Orchid?";
    for reply in [
        found(&search, &store, &auth, q, "hybrid"),
        search
            .search_with(
                &store,
                &auth,
                json!({"query":q,"limit":2}),
                &Synthetic::default(),
            )
            .unwrap(),
    ] {
        assert_eq!(reply["records"][0]["id"], good);
        assert_eq!(reply["search"]["answerEvidence"]["ids"], json!([good]));
        assert_eq!(reply["pagination"]["matchingRecords"], 25);
        assert_eq!(reply["search"]["questionRanking"]["candidates"], 20);
    }
}

#[test]
fn conversational_filters_keep_stories_about_work_out_of_the_operational_answer() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let guide = write(
        &store,
        &auth,
        &template,
        "Reading without working memory",
        "The default view keeps personal memories and stories about work. It excludes technical handoffs.",
    );
    write(
        &store,
        &auth,
        &template,
        "I love my work",
        "I took notes at work. We make stories and memories together.",
    );
    for q in [
        "Can you tell me how to filter working notes?",
        "How can I leave out work logs from my memories?",
        "Could I hide technical handoffs and still see my stories about work?",
    ] {
        let reply = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(
            reply["search"]["answerEvidence"]["ids"],
            json!([guide]),
            "{q}: {reply}"
        );
    }
}

#[test]
fn unanswered_project_questions_are_leads_even_when_topic_and_alias_match() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    store.project_alias("Cloud Lark", "Fern", false).unwrap();
    let query = "Can you remind me what we decided about backups for Fern?";
    let add = |text| write(&store, &auth, &template, "Cloud Lark", text);
    let first = add("Did we choose local backups?");
    let only = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(ids(&only), std::slice::from_ref(&first));
    assert_eq!(only["records"][0]["leadOnly"], "question_only");
    assert_eq!(
        only["search"]["answerEvidence"],
        json!({"ids":[],"abstainedAt":"evidence_check"})
    );

    let answered = add("Did we decide on backups? We chose local backups.");
    let followed_up = add("We chose local backups. When do we start?");
    let second = add("Did we choose local backups？\nWho will run them?");
    let unrelated = add("Did we choose local backups? The workshop opened today.");
    for page in [
        found(&search, &store, &auth, query, "hybrid"),
        search
            .query(&store, &auth, json!({"question":query}))
            .unwrap(),
    ] {
        let evidence = page["search"]["answerEvidence"]["ids"].as_array().unwrap();
        assert_eq!(evidence.len(), 2, "{page}");
        for id in [&answered, &followed_up] {
            assert!(evidence.contains(&json!(id)), "{page}");
        }
        for id in [&first, &second, &unrelated] {
            assert!(
                page["records"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["id"] == *id && r["leadOnly"] == "question_only"),
                "{page}"
            );
        }
    }
}

#[test]
fn unanswered_topics_cannot_fill_the_ranking_window_ahead_of_a_decision() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    store.project_alias("Cloud Lark", "Fern", false).unwrap();
    let answer = write(
        &store,
        &auth,
        &template,
        "Cloud Lark",
        "We opted for local backups as our decision.",
    );
    for i in 0..24 {
        write(
            &store,
            &auth,
            &template,
            "Cloud Lark",
            &format!("Meeting {i}. Did we choose local backups?"),
        );
    }
    let page = search
        .search(
            &store,
            &auth,
            json!({"query":"What did we decide about backups for Fern?","limit":1}),
        )
        .unwrap();
    assert_eq!(page["pagination"]["matchingRecords"], 25);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([answer]));
}

#[test]
fn a_query_string_in_a_source_url_is_not_an_unanswered_question() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let answer = write(
        &store,
        &auth,
        &template,
        "Studio",
        "Talia chose paper invitations per https://example.invalid/plan?v=2.",
    );
    let page = found(
        &search,
        &store,
        &auth,
        "What did Talia decide about invitations?",
        "hybrid",
    );
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([answer]));
}

#[test]
fn checkpoint_questions_do_not_hide_a_later_answer_in_completed_steps() {
    let (dir, store, auth, mut template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let writer = store
        .v1_grant(
            "handoff",
            &["checkpoint:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let query = "What did Tavia decide about printing?";
    let pending = "Did Tavia choose double-sided printing?";
    let answer = "Tavia chose monochrome printing.";
    let mut add = |body: &str, notes: Value| {
        template["record"] = json!({"kind":"checkpoint","status":"active","completed":notes,"nextStep":"Print a sample."});
        write(&store, &writer, &template, "Schedule", body)
    };
    let question = add("We held a workshop.", json!([pending]));
    let resolved = add(pending, json!([pending, answer]));
    let page = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(
        page["search"]["answerEvidence"]["ids"],
        json!([resolved]),
        "{page}"
    );
    assert_eq!(ids(&page), [resolved.as_str(), question.as_str()]);
    assert_eq!(
        page["records"][0]["recallReason"]["lexical"]["completedIndex"],
        1
    );
    assert_eq!(page["records"][1]["leadOnly"], "question_only");

    let quoted = add(query, json!([answer]));
    let exact = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(exact["records"][0]["id"], quoted);
    assert_eq!(
        exact["records"][0]["recallReason"]["lexical"]["completedIndex"],
        0
    );
    assert_eq!(
        exact["search"]["answerEvidence"]["ids"],
        json!([quoted, resolved])
    );
}

#[test]
fn a_question_or_another_persons_answer_is_not_a_fact_about_the_subject() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What did Ava Reed choose for storage?";
    let good = write(
        &store,
        &auth,
        &template,
        "Ava Reed",
        "The storage decision was to use local files.",
    );
    write(&store, &auth, &template, "To discuss", q);
    write(
        &store,
        &auth,
        &template,
        "Daily log",
        "Ava Reed worked on billing. Clara chose local storage.",
    );
    write(
        &store,
        &auth,
        &template,
        "Another project",
        "Ava Park chose central storage.",
    );
    let reply = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(
        reply["search"]["answerEvidence"]["ids"],
        json!([good]),
        "{reply}"
    );
}

#[test]
fn hybrid_questions_find_checkpoint_results_without_treating_open_items_as_results() {
    let (dir, store, auth, template) = fixture();
    let writer = store
        .v1_grant(
            "work",
            &["checkpoint:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let search = NativeSearch::new(dir.path().join("absent"));
    let query = "How well does Orbit remember things in different languages?";
    let result = "Multilingual retrieval scored 73 percent on the open evaluation.";
    let save = |completed: &str| {
        let mut request = template.clone();
        request["record"] = json!({
            "kind":"checkpoint", "status":"active", "completed":["Finished packaging.", completed],
            "nextStep":result, "openQuestions":[result],
        });
        write(
            &store,
            &writer,
            &request,
            "O.R.B.I.T performance review",
            "We ran the full suite.",
        )
    };
    let right = save(result);
    let hidden = save("Checked store size.");
    let first = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(ids(&first), std::slice::from_ref(&right));
    assert_eq!(first["search"]["answerEvidence"]["ids"], json!([right]));
    assert_eq!(
        first["records"][0]["recallReason"]["lexical"]["completedIndex"],
        1
    );
    assert_eq!(first["records"][0]["excerpt"], "We ran the full suite.");
    let shared = store
        .v1_grant(
            "viewer",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("viewer".into()),
                records: vec![hidden],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        found(&search, &store, &shared, query, "hybrid")["records"],
        json!([])
    );
    store.set_keepsake(&right, true).unwrap();
    assert_eq!(
        found(&search, &store, &auth, query, "hybrid")["records"],
        json!([])
    );
}

#[test]
fn exact_code_spelling_prevents_substrings_and_shared_parts_becoming_evidence() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let exact = write(
        &store,
        &auth,
        &template,
        "Approval",
        "Case OSC-5 was approved.",
    );
    for value in ["OSC-55", "head_OSC-5", "OSC 5", "OSC-5_A"] {
        write(
            &store,
            &auth,
            &template,
            "Approval",
            &format!("Case {value} was approved."),
        );
    }
    for q in ["osc-5", "Was case OSC-5 approved?"] {
        let reply = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(reply["records"][0]["id"], exact, "{q}");
        assert_eq!(reply["search"]["answerEvidence"]["ids"], json!([exact]));
        assert!(reply["records"].as_array().unwrap().len() > 1);
    }
}
