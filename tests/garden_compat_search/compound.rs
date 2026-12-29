use super::*;
use mother::garden::v1_search::LocalModel;

fn labels(page: &Value) -> Vec<(Value, u64)> {
    page["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|hit| {
            hit["recallReason"]["corroboration"]["questionPart"]
                .as_u64()
                .map(|part| (hit["id"].clone(), part))
        })
        .collect::<Vec<_>>()
}

#[test]
fn source_order_and_visibility_are_independent_for_both_parts() {
    let empty = tempfile::tempdir().unwrap();
    check_question_parts(NativeSearch::new(empty.path().join("absent")), None);
}

#[test]
#[ignore = "requires an explicit verified local MiniLM directory"]
fn question_parts_with_minilm() {
    check_with_model(LocalModel::MiniLm);
}

#[test]
#[ignore = "requires an explicit verified local E5 directory"]
fn question_parts_with_e5() {
    check_with_model(LocalModel::MultilingualE5);
}

fn check_with_model(profile: LocalModel) {
    let dir = std::env::var_os("MOTHER_EVAL_MODEL_DIR").expect("provide pinned model assets");
    check_question_parts(NativeSearch::with_model(dir.into(), profile), Some(profile));
}

fn check_question_parts(search: NativeSearch, model: Option<LocalModel>) {
    #[derive(serde::Deserialize)]
    struct Story {
        #[serde(default)]
        reversed: bool,
        records: [[String; 4]; 2],
        questions: [String; 6],
        distractor: [String; 2],
    }

    let stories: Vec<Story> = serde_json::from_str(include_str!(
        "../../experiments/multilingual-recall/compound-questions.json"
    ))
    .unwrap();
    let mut selected = 0;
    let mut labelled = 0;
    let mut queries = 0;
    for story in stories {
        let (_dir, store, auth, template) = fixture();
        let add = |title: &str, text: &str| write(&store, &auth, &template, title, text);
        let records = story
            .records
            .each_ref()
            .map(|[title, _, text, _]| add(title, text));
        let [title, text] = story.distractor;
        let other = add(&title, &text);
        if model.is_some() {
            for _ in 0..=3 {
                let step = search.index_next(&store).unwrap().unwrap();
                assert_eq!(step.failed + step.skipped_changed, 0);
                if step.pending == 0 {
                    break;
                }
            }
            assert_eq!(search.index_status(&store, None).unwrap()["complete"], true);
        }
        let [a, b, translated, both, absent, swapped] = story.questions;
        for question in [absent, swapped] {
            let page = found(&search, &store, &auth, &question, "hybrid");
            assert!(labels(&page).is_empty(), "{question}");
            assert!(
                page["records"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|r| r["recallReason"]["corroboration"]["parts"].is_null()),
                "{question}"
            );
        }
        let questions = [
            (format!("{a} {b}"), 0),
            (format!("{b} {a}"), 1),
            (format!("{translated} {b}"), 0),
            (format!("{b} {translated}"), 1),
            (both, usize::from(story.reversed)),
        ];
        for visible in [[true, true], [false, true], [true, false], [false, false]] {
            for (id, show) in records.iter().zip(visible) {
                store.set_keepsake(id, !show).unwrap();
            }
            for (question, first) in &questions {
                let page = found(&search, &store, &auth, question, "hybrid");
                if let Some(profile) = model {
                    assert_eq!(page["search"]["semanticUsed"], true);
                    assert_eq!(page["search"]["model"], profile.id());
                } else {
                    assert_eq!(page["search"]["semanticUsed"], false);
                }
                queries += 1;
                let suggestions = evidence(&page).as_array().unwrap();
                let hits = page["records"].as_array().unwrap();
                for (index, id) in records.iter().enumerate() {
                    if !visible[index] {
                        assert!(!hits.iter().any(|r| r["id"] == *id), "{question}");
                        assert!(!suggestions.contains(&json!(id)), "{question}");
                    }
                }
                for hit in hits {
                    let proof = &hit["recallReason"]["corroboration"];
                    let part = &proof["questionPart"];
                    if hit["id"] == other || !suggestions.contains(&hit["id"]) {
                        assert!(part.is_null(), "{question}");
                        continue;
                    }
                    selected += 1;
                    let index = records.iter().position(|id| hit["id"] == *id).unwrap();
                    if !part.is_null() {
                        labelled += 1;
                        assert_eq!(*part, if *first == index { 1 } else { 2 }, "{question}");
                        assert_eq!(proof["source"], "content");
                        assert_eq!(proof["startByte"], 0);
                        assert_eq!(proof["endByte"], story.records[index][2].len());
                    }
                }
            }
        }
    }
    eprintln!("Question parts: {labelled} labelled, {selected} suggested, {queries} questions.");
    assert_eq!(queries, 240);
    // Reference counts for the same 240 searches on 8aa143d.
    let baseline = match model {
        Some(LocalModel::MultilingualE5) => 154,
        Some(LocalModel::MiniLm) | None => 162,
    };
    assert!(selected >= baseline);
    assert_eq!(labelled, selected);
}

#[test]
fn personal_colour_and_price_questions_need_the_writers_own_accounts() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let question = "What colour is my bike and how much did I pay for it?";
    let ask = || found(&search, &store, &auth, question, "hybrid");
    let mut mine = template.clone();
    mine["record"]["basis"] = json!("owner_statement");
    for (record, text) in [
        (&template, "My bike is green. I paid £50 for my bike."),
        (
            &mine,
            "My bike helmet is yellow. I paid £18 for the bike helmet.",
        ),
        (
            &mine,
            "My brother's bike is blue. I paid £30 for my brother's bike.",
        ),
        (&mine, "My bike is outside. I might pay £95 for the bike."),
    ] {
        write(&store, &auth, record, "Bike", text);
    }
    assert!(labels(&ask()).is_empty());
    let paint = write(
        &store,
        &auth,
        &mine,
        "Bike colour and cost",
        "My bike is red.",
    );
    let receipt = write(
        &store,
        &auth,
        &mine,
        "How to pay for my bike",
        "I paid 84 euros for my bike.",
    );
    let page = ask();
    let parts = labels(&page);
    assert_eq!(parts.len(), 2, "{page}");
    assert!(parts.contains(&(json!(paint), 1)) && parts.contains(&(json!(receipt), 2)));
    store.set_keepsake(&paint, true).unwrap();
    let partial = ask();
    assert!(!ids(&partial).contains(&paint));
    assert_eq!(labels(&partial), vec![(json!(receipt), 2)]);
}

#[test]
fn two_purchases_in_one_account_keep_the_price_of_each_item_separate() {
    let (dir, store, auth, mut mine) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    mine["record"]["basis"] = json!("owner_statement");
    let body = "I paid $19.50 for my umbrella. I spent RM240 on the camera.";
    let id = write(&store, &auth, &mine, "Receipts", body);
    let q = "How much did I pay for my camera and how much did I spend on the umbrella?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&page), &json!([id]), "{page}");
    let parts = &page["records"][0]["recallReason"]["corroboration"]["parts"];
    for (i, expected) in [
        "I spent RM240 on the camera.",
        "I paid $19.50 for my umbrella.",
    ]
    .iter()
    .enumerate()
    {
        let start = parts[i]["startByte"].as_u64().unwrap() as usize;
        let end = parts[i]["endByte"].as_u64().unwrap() as usize;
        assert_eq!(&body[start..end], *expected);
    }
}

#[test]
fn mixed_questions_verify_each_source_and_reject_unrelated_detail() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let first = "Inés's umbrella is purple.";
    let second = "Émile paid 42 euros for the bicycle.";
    let add = |text| write(&store, &auth, &template, "Excursion", text);
    let colour = add(first);
    let price = add(second);
    let other = add("Inés bought an umbrella. Émile planned to pay for the bicycle.");
    let lookup = |q: &str| found(&search, &store, &auth, q, "hybrid");
    let a = "What color is Inés's umbrella";
    let b = "how much did Émile pay for the bicycle";
    for (q, order) in [
        (format!("{a}, and {b}?"), [1, 2]),
        (format!("{b}? {a}?"), [2, 1]),
    ] {
        let page = lookup(&q);
        let hits = page["records"].as_array().unwrap();
        for (id, fact, part) in [(&colour, first, order[0]), (&price, second, order[1])] {
            let hit = hits
                .iter()
                .find(|r| r["id"] == *id)
                .unwrap_or_else(|| panic!("{page}"));
            let quote = &hit["recallReason"]["corroboration"];
            assert_eq!(quote["questionPart"], part, "{page}");
            assert_eq!(quote["startByte"], 0);
            assert_eq!(quote["endByte"], fact.len());
        }
        assert!(
            hits.iter()
                .filter(|r| r["id"] == other)
                .all(|r| r["recallReason"]["corroboration"]["questionPart"].is_null())
        );
    }
    let duplicate = add("Émile paid £80 for the bicycle.");
    let q = format!("{a} and {b}?");
    let partial = lookup(&q);
    assert!(ids(&partial).contains(&price) && ids(&partial).contains(&duplicate));
    for hit in partial["records"].as_array().unwrap() {
        let part = &hit["recallReason"]["corroboration"]["questionPart"];
        if hit["id"] == colour {
            assert_eq!(*part, 1);
        } else {
            assert!(part.is_null());
        }
    }
    store.set_keepsake(&duplicate, true).unwrap();
    store.set_keepsake(&colour, true).unwrap();
    let remaining = lookup(&q);
    assert!(!ids(&remaining).contains(&colour) && !ids(&remaining).contains(&duplicate));
    let receipt = remaining["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == price)
        .unwrap();
    assert_eq!(receipt["recallReason"]["corroboration"]["questionPart"], 2);
}

#[test]
fn multi_part_questions_keep_the_speaker_and_transfer_direction() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "Where did I store the camera and who lent the bike to Pablo?";
    let lookup = || found(&search, &store, &auth, q, "hybrid");
    let lending = write(
        &store,
        &auth,
        &template,
        "Loan",
        "Anne lent the bike to Pablo.",
    );
    write(
        &store,
        &auth,
        &template,
        "Other loan",
        "Pablo lent the bike to Martin.",
    );
    write(
        &store,
        &auth,
        &template,
        "Pablo and the borrowed bike",
        "I stored the camera in the kitchen.",
    );
    let mut inferred = template.clone();
    inferred["record"]["basis"] = json!("model_inference");
    write(
        &store,
        &auth,
        &inferred,
        "Pablo and the borrowed bike",
        "I stored the camera in the desk.",
    );
    let page = lookup();
    assert_eq!(labels(&page), vec![(json!(lending), 2)], "{page}");
    let mut owner = template;
    owner["record"]["basis"] = json!("owner_statement");
    let location = write(
        &store,
        &auth,
        &owner,
        "Pablo and the borrowed bike",
        "I stored the camera in the attic.",
    );
    let page = lookup();
    let parts = labels(&page);
    assert_eq!(parts.len(), 2, "{page}");
    assert!(parts.contains(&(json!(location), 1)) && parts.contains(&(json!(lending), 2)));
}

#[test]
fn each_page_identifies_its_part_of_the_question_even_without_the_other_source() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let question = "What is Milo's cat called and how much did Elisa pay for the guitar?";
    let prefix = "🗒️ Notes de voyage. ".repeat(138);
    let fact = "Elisa paid 220 euros for the guitar.";
    let receipt = write(
        &store,
        &auth,
        &template,
        "Notebook",
        &format!("{prefix}{fact}"),
    );

    let args = json!({"query":question,"limit":1,"previewMaxChars":80});
    let lookup = |args| search.search(&store, &auth, args).unwrap();
    let page = lookup(args.clone());
    assert_eq!(evidence(&page), &json!([receipt]), "{page}");
    let hit = &page["records"][0];
    assert_eq!(hit["passage"]["text"], fact);
    assert_eq!(hit["recallReason"]["corroboration"]["questionPart"], 2);

    let cat = write(
        &store,
        &auth,
        &template,
        "Cat",
        "Milo's cat is called Lino.",
    );
    let first = lookup(args.clone());
    let mut more = args;
    more["cursor"] = first["pagination"]["nextCursor"].clone();
    let second = lookup(more);
    let parts = [first, second].map(|page| {
        let hit = &page["records"][0];
        assert_eq!(evidence(&page), &json!([hit["id"]]));
        let part = hit["recallReason"]["corroboration"]["questionPart"]
            .as_u64()
            .unwrap();
        assert_eq!(
            hit["id"],
            if part == 1 {
                cat.as_str()
            } else {
                receipt.as_str()
            }
        );
        part
    });
    assert!(parts == [1, 2] || parts == [2, 1]);
}

#[test]
fn two_part_questions_must_check_long_narratives_through_the_last_statement() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "Where did Tessa leave the camera and what colour is Tessa's bike?";
    let lookup = || found(&search, &store, &auth, q, "hybrid");
    let fact = "Tessa left the camera under the table.";
    let prefix = "A quiet afternoon. ".repeat(137);
    for body in [
        format!("{fact} {prefix}That was incorrect."),
        format!("{prefix}{fact} Tessa left the camera in the attic."),
        format!("{fact} {}", "x".repeat(2100)),
        format!("{prefix}\n## Details\n{fact}"),
        format!("{prefix}\n## Details\nTessa left the camera in the attic."),
    ] {
        write(&store, &auth, &template, "Journal", &body);
    }
    assert!(
        lookup()["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["recallReason"]["corroboration"]["questionPart"].is_null())
    );
    let valid = write(
        &store,
        &auth,
        &template,
        "Diary",
        &format!("{prefix}{fact}"),
    );
    let page = lookup();
    let hit = page["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == valid)
        .unwrap();
    let proof = &hit["recallReason"]["corroboration"];
    assert_eq!(proof["kind"], "storage_location");
    assert_eq!(proof["questionPart"], 1);
    assert_eq!(proof["startByte"], prefix.len());
}

#[test]
fn distant_answers_share_one_preview_budget_in_question_order() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "How much did Sylvie pay for the bike and what is Louis's dog called?";
    let dog = "Le chien de Louis s'appelle Nuage.";
    let cost = "Sylvie a payé 51 euros pour le vélo.";
    let intro = "☀️ Carnet de voyage. ".repeat(22);
    let gap = " Another part of the journey. ".repeat(84);
    let story = format!("{intro}{dog}{gap}{cost}");
    let id = write(&store, &auth, &template, "Journal", &story);
    for limit in [0, 11, 120, 900] {
        let page = search
            .search(&store, &auth, json!({"query":q,"previewMaxChars":limit}))
            .unwrap();
        assert_eq!(evidence(&page), &json!([id]));
        let hit = &page["records"][0];
        let proof = &hit["recallReason"]["corroboration"];
        assert_eq!(proof["kind"], "multiple_properties");
        assert_eq!(proof["startByte"], intro.len());
        assert_eq!(proof["endByte"], story.len());
        assert!(hit.get("passage").is_none());
        let quotes = hit["passages"].as_array().map_or(&[][..], Vec::as_slice);
        assert_eq!(
            quotes.len(),
            match limit {
                0 => 0,
                900 => 1,
                _ => 2,
            }
        );
        let mut units = 0;
        for (i, expected) in [cost, dog].into_iter().enumerate() {
            let part = &proof["parts"][i];
            let start = part["startByte"].as_u64().unwrap() as usize;
            let end = part["endByte"].as_u64().unwrap() as usize;
            assert_eq!(&story[start..end], expected);
            assert_eq!(part["questionPart"], i + 1);
            if let Some(quote) = quotes.get(i) {
                let text = quote["text"].as_str().unwrap();
                assert_eq!(quote["source"], "content");
                assert_eq!(quote["startByte"], start);
                assert_eq!(quote["endByte"], end);
                assert_eq!(quote["questionPart"], i + 1);
                assert!(!text.is_empty() && expected.starts_with(text));
                assert_eq!(quote["truncated"], limit == 11);
                units += text.encode_utf16().count();
            }
        }
        assert!(units <= limit.min(400));
    }
}
