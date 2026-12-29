use super::*;

#[test]
fn short_possessives_must_match_the_entire_name_and_right_object() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let add = |body| write(&store, &auth, &template, "日記", body);
    let pet = add("蓮の猫の名前はユキです。");
    let colour = add("桜の自転車は赤色です。");
    add("桜と蓮は猫を見ました。");
    add("小蓮の猫の名前はクロです。");
    add("夜桜の自転車は黄色です。");
    let lookup = |q: &str| found(&search, &store, &auth, q, "hybrid");
    let pair = lookup("蓮の猫の名前は何ですか？桜の自転車は何色ですか？");
    assert_eq!(pair["records"].as_array().unwrap().len(), 5);
    for r in pair["records"].as_array().unwrap() {
        let expected = if r["id"] == pet {
            json!(1)
        } else if r["id"] == colour {
            json!(2)
        } else {
            Value::Null
        };
        assert_eq!(r["recallReason"]["corroboration"]["questionPart"], expected);
    }
    let reversed = lookup("桜の猫の名前は何ですか？蓮の自転車は何色ですか？");
    assert!(
        reversed["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["recallReason"]["corroboration"]["questionPart"].is_null())
    );
}

#[test]
fn a_confirmed_price_or_colour_does_not_label_shared_words_as_a_match() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let add = |body| write(&store, &auth, &template, "Gestern", body);
    let colour = add("Die Kamera von Lara ist blau.");
    let price = add("Silvia hat 72 Euro für das Fahrrad bezahlt.");
    add("Silvia hat die Kamera von Lara im Laden gesehen.");
    let lookup = |q: &str| found(&search, &store, &auth, q, "hybrid");
    let page = lookup(
        "Welche Farbe hat die Kamera von Lara und wie viel hat Silvia für das Fahrrad bezahlt?",
    );
    let hits = page["records"].as_array().unwrap();
    assert_eq!(hits.len(), 3);
    for r in hits {
        let expected = if r["id"] == colour {
            json!(1)
        } else if r["id"] == price {
            json!(2)
        } else {
            Value::Null
        };
        assert_eq!(
            r["recallReason"]["corroboration"]["questionPart"], expected,
            "{page}"
        );
    }
}

#[test]
fn verified_late_sentences_get_a_bounded_original_passage() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let first = "🌿 Après la pluie. ".repeat(130);
    let sentence = "Le chien de Marc s’appelle Brûlé.";
    let story = format!("{first}{sentence}");
    let id = write(&store, &auth, &template, "Carnet", &story);
    for limit in [0, 13, 64] {
        let page = search
            .search(
                &store,
                &auth,
                json!({
                    "query":"What is Marc's dog called?", "previewMaxChars":limit
                }),
            )
            .unwrap();
        assert_eq!(evidence(&page), &json!([id]), "{page}");
        let hit = &page["records"][0];
        if limit == 0 {
            assert!(hit.get("passage").is_none());
            continue;
        }
        let passage = &hit["passage"];
        assert_eq!(passage["source"], "content");
        assert_eq!(passage["startByte"], first.len());
        assert_eq!(passage["endByte"], story.len());
        assert_eq!(
            passage["text"],
            sentence.chars().take(limit).collect::<String>()
        );
        assert_eq!(passage["truncated"], limit < sentence.chars().count());
    }
}

#[test]
fn an_unrecognized_journal_sentence_does_not_veto_an_independent_match() {
    let prefix = "A walk under a cloudy sky. ".repeat(103);
    let paragraph = "down the path, past the bridge, ".repeat(85) + "and up the hill. ";
    for (query, text, intro) in [
        (
            "Where did Reina put the binoculars?",
            "Reina put the binoculars atop the highest shelf.",
            &prefix,
        ),
        (
            "How did Edwin get to the museum?",
            "On a wet day Edwin got to the museum by taking the subway.",
            &paragraph,
        ),
    ] {
        let (dir, store, auth, template) = fixture();
        let search = NativeSearch::new(dir.path().join("absent"));
        let id = write(
            &store,
            &auth,
            &template,
            "Journal",
            &format!("{intro}{text}"),
        );
        let page = found(&search, &store, &auth, query, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{page}");
        assert!(page["records"][0]["recallReason"]["corroboration"].is_null());
    }
}

#[test]
fn a_first_person_journal_quote_still_needs_the_writers_own_statement() {
    let (dir, store, auth, mut template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let question = "Where did I put the camera and how much did Silvia pay for the bike?";
    let text = "The water shimmered. ".repeat(130)
        + "Silvia brought a bike. I put the camera on the shelf.";
    let lookup = || found(&search, &store, &auth, question, "hybrid");
    let other = write(&store, &auth, &template, "Journal", &text);
    template["record"]["basis"] = json!("owner_statement");
    let mine = write(&store, &auth, &template, "Diary", &text);
    let page = lookup();
    let hits = page["records"].as_array().unwrap();
    assert!(
        hits.iter()
            .filter(|r| r["id"] == other)
            .all(|r| r["recallReason"]["corroboration"]["questionPart"].is_null())
    );
    let hit = hits
        .iter()
        .find(|r| r["id"] == mine)
        .unwrap_or_else(|| panic!("{page}"));
    assert_eq!(
        hit["recallReason"]["corroboration"]["questionPart"], 1,
        "{page}"
    );
}

#[test]
fn a_price_must_not_come_from_the_source_credit_or_details() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "How much did Ada pay for her train ticket?";
    let note = "Ada bought her train ticket at the station.";
    let id = write(
        &store,
        &auth,
        &template,
        "Train ticket",
        &format!("Source: 2026\n{note}\n\n## Details\n- Source: 42"),
    );
    let page = found(&search, &store, &auth, q, "hybrid");
    assert!(ids(&page).contains(&id));
    assert_eq!(evidence(&page), &json!([]));
    let answer = write(
        &store,
        &auth,
        &template,
        "Train ticket",
        "Ada paid 18 euros for her train ticket.",
    );
    assert_eq!(
        evidence(&found(&search, &store, &auth, q, "hybrid")),
        &json!([answer])
    );
}

#[test]
fn two_answers_in_one_note_keep_the_complete_original_quote() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What is Dario's dog called and what is Lucia's cat called?";
    let story = "Dario's dog is called Brío. Lucia's cat is named Lima.";
    let id = write(&store, &auth, &template, "Pets", story);
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&page), &json!([id]));
    let span = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(span["kind"], "multiple_properties");
    assert_eq!(span["startByte"], 0);
    assert_eq!(span["endByte"], story.len());
}

#[test]
fn two_explicit_questions_keep_separate_sources_and_conflicts() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What is Emilia's dog called and where is Arun's bicycle?";
    let pet = write(
        &store,
        &auth,
        &template,
        "El perro de Emilia",
        "El perro de Emilia se llama Coco.",
    );
    let bike = write(
        &store,
        &auth,
        &template,
        "Arun's bicycle",
        "Arun's bicycle is in the garage.",
    );
    let page = found(&search, &store, &auth, q, "hybrid");
    let selected = evidence(&page).as_array().unwrap();
    assert_eq!(selected.len(), 2, "{page}");
    assert!(selected.contains(&json!(pet)) && selected.contains(&json!(bike)));
    let conflict = write(
        &store,
        &auth,
        &template,
        "Emilia's dog",
        "Emilia's dog is named Max.",
    );
    assert_eq!(
        evidence(&found(&search, &store, &auth, q, "hybrid")),
        &json!([bike])
    );
    store.set_keepsake(&conflict, true).unwrap();
    let journal = write(
        &store,
        &auth,
        &template,
        "Journal",
        &format!("{}Emilia's dog is named Mira.", "A sunny day. ".repeat(240)),
    );
    assert_eq!(
        evidence(&found(&search, &store, &auth, q, "hybrid")),
        &json!([bike])
    );
    assert_eq!(
        evidence(&found(
            &search,
            &store,
            &auth,
            "What is Emilia's dog called?",
            "hybrid"
        )),
        &json!([])
    );
    store.set_keepsake(&journal, true).unwrap();
    store.set_keepsake(&bike, true).unwrap();
    let visible = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&visible), &json!([pet]));
    assert!(!ids(&visible).contains(&bike));
}

#[test]
fn a_late_translated_claim_needs_one_uncontested_statement() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What is Paloma's cat called?";
    let padding = "Anoté unas ideas. ".repeat(300);
    let fact = "El gato de Paloma se llama Nube.";
    let body = format!("{padding}{fact}");
    let id = write(&store, &auth, &template, "Fin de semana", &body);
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&page), &json!([id]));
    let span = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(span["startByte"], padding.len());
    assert_eq!(span["endByte"], body.len());
    store.set_keepsake(&id, true).unwrap();
    for tail in [" El gato de Paloma se llama Sol.", " That was incorrect."] {
        let id = write(
            &store,
            &auth,
            &template,
            "Otra nota",
            &format!("{body}{tail}"),
        );
        assert_eq!(
            evidence(&found(&search, &store, &auth, q, "hybrid")),
            &json!([])
        );
        store.set_keepsake(&id, true).unwrap();
    }
}

#[test]
fn pet_names_survive_every_pair_of_question_and_source_languages() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let facts = [
        ("Jade", "Jade's dog", "Jade's dog is called Sunny."),
        (
            "Emilio",
            "El perro de Emilio",
            "El perro de Emilio se llama Luna.",
        ),
        (
            "Camille",
            "Le chien de Camille",
            "Le chien de Camille s’appelle Givre.",
        ),
        (
            "Lotte",
            "Der Hund von Lotte",
            "Der Hund von Lotte heißt Frida.",
        ),
        (
            "Rafael",
            "O cão de Rafael",
            "O cão de Rafael se chama Figo.",
        ),
        ("Kaito", "Kaitoの犬", "Kaitoの犬の名前はソラ。"),
        ("Lixing", "Lixing的狗", "Lixing的狗叫小白。"),
        ("Yuna", "Yuna의 강아지", "Yuna의 강아지의 이름은 두리."),
        (
            "Irfan",
            "Anjing milik Irfan",
            "Anjing milik Irfan bernama Awan.",
        ),
        ("Mali", "สุนัขของMali", "สุนัขของMaliชื่อดาว"),
    ];
    let ids = facts.map(|(_, title, body)| write(&store, &auth, &template, title, body));
    for ((name, _, body), id) in facts.into_iter().zip(&ids) {
        let questions = [
            format!("What is {name}'s dog called?"),
            format!("¿Cómo se llama el perro de {name}?"),
            format!("Comment s’appelle le chien de {name} ?"),
            format!("Wie heißt der Hund von {name}?"),
            format!("Como se chama o cão de {name}?"),
            format!("{name}の犬の名前は何ですか？"),
            format!("{name}的狗叫什麼名字？"),
            format!("{name}의 강아지의 이름은 뭐야?"),
            format!("Siapa nama anjing milik {name}?"),
            format!("สุนัขของ{name}ชื่ออะไร"),
        ];
        for hidden in [false, true] {
            if hidden {
                store.set_keepsake(id, true).unwrap();
            }
            for q in &questions {
                let page = found(&search, &store, &auth, q, "hybrid");
                if hidden {
                    assert_eq!(evidence(&page), &json!([]), "{q}");
                } else {
                    assert_eq!(evidence(&page), &json!([id]), "{q}");
                    let span = &page["records"][0]["recallReason"]["corroboration"];
                    assert_eq!(span["startByte"], 0);
                    assert_eq!(span["endByte"], body.len());
                }
            }
        }
        store.set_keepsake(id, false).unwrap();
    }
}

#[test]
fn a_shared_name_can_anchor_a_translated_topic_in_an_ordinary_story() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (story, question) in [
        (
            "Al volver del trabajo, Inés arregló la cámara.",
            "What happened with Inés and the camera?",
        ),
        (
            "家に着く前に、Sorayaと図書館に寄った。",
            "When did I visit the library with Soraya?",
        ),
        (
            "Ming helped me fix the violin after dinner.",
            "Mingはバイオリンをどう直した？",
        ),
        (
            "그날 Pascal은 동네 공원에서 그림을 그렸다.",
            "Was Pascal at the park?",
        ),
        (
            "Farah membaiki komputer itu selepas makan.",
            "¿Quién arregló el ordenador con Farah?",
        ),
    ] {
        let id = write(&store, &auth, &template, "An ordinary afternoon", story);
        for page in [
            found(&search, &store, &auth, question, "hybrid"),
            search
                .query(&store, &auth, json!({"question":question}))
                .unwrap(),
        ] {
            assert_eq!(ids(&page), std::slice::from_ref(&id), "{question}");
            assert_eq!(evidence(&page), &json!([]), "{question}");
            assert_eq!(page["records"][0]["leadOnly"], "translated_terms");
            assert_eq!(
                page["records"][0]["recallReason"]["lexical"]["translatedTerms"][1],
                "shared_name"
            );
        }
        assert!(!ids(&found(&search, &store, &auth, question, "literal")).contains(&id));
        store.set_keepsake(&id, true).unwrap();
        assert!(!ids(&found(&search, &store, &auth, question, "hybrid")).contains(&id));
    }
}

#[test]
fn shared_names_need_complete_spelling_and_the_same_sentence() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for story in [
        "Valentina fue a ver una guitarra.",
        "Tina fue a dormir. Pablo trajo su guitarra.",
        "¿Tina tiene una guitarra?",
        "Una canción.\n\n## Details\n- Source: Tina y su guitarra.",
        "Tina fue a la biblioteca.",
        "Pablo y su guitarra.",
    ] {
        write(&store, &auth, &template, "Una tarde", story);
    }
    let query = "What happened with Tina and the guitar?";
    let page = found(&search, &store, &auth, query, "hybrid");
    assert!(ids(&page).is_empty(), "{:?}", ids(&page));
    let id = write(
        &store,
        &auth,
        &template,
        "Una canción",
        "Tina trajo una guitarra.",
    );
    let page = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(ids(&page), [id]);
    assert_eq!(evidence(&page), &json!([]));
}

#[test]
fn cancelled_events_and_a_different_family_member_cannot_become_answers() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, story, question) in [
        (
            "Evan's meeting",
            "Evan's meeting is on Thursday. It has been cancelled.",
            "Quel jour a lieu la réunion de Evan ?",
        ),
        (
            "Rika的音乐会",
            "Rika的音乐会在星期日。已改期。",
            "What day is Rika's concert?",
        ),
        (
            "Kian's school",
            "Kian's school is in Paris.",
            "What did Kian’s sister learn at school?",
        ),
        (
            "Mervin's library",
            "Mervin's library is in Lille.",
            "What did Mervin's father borrow at the library?",
        ),
    ] {
        write(&store, &auth, &template, title, story);
        assert_eq!(
            evidence(&found(&search, &store, &auth, question, "hybrid")),
            &json!([]),
            "{question}"
        );
    }
}

#[test]
fn a_location_can_include_an_article_and_an_ordinary_place() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "La cámara de Rosa";
    let body = "La cámara de Rosa está en la oficina.";
    let id = write(&store, &auth, &template, title, body);
    for wrong in [
        "La cámara de Rosa está en la oficina o en el parque.",
        "La cámara de Rosa está en la casa de Martín.",
        "La cámara de Rosa está en la oficina, pero no estoy segura.",
        "La cámara de Rosa está en algún lugar.",
        "La cámara de Rosa está en la oficina. Eso fue un error.",
    ] {
        write(&store, &auth, &template, title, wrong);
    }
    for question in ["Where is Rosa's camera?", "Rosaのカメラはどこですか？"] {
        let page = found(&search, &store, &auth, question, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{question}");
    }
}

#[test]
fn weekday_questions_bind_the_day_to_the_named_event() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "La clase de yoga de Nisha";
    let sentence = "La clase de yoga de Nisha es el jueves.";
    let id = write(&store, &auth, &template, title, sentence);
    for (topic, claim) in [
        ("Emiの音楽のレッスン", "Emiの音楽のレッスンは土曜日です。"),
        ("Maya的绘画课", "Maya的绘画课在星期三。"),
        (
            "Nishaの水泳のレッスン",
            "Nishaの水泳のレッスンは月曜日かもしれません。",
        ),
        (
            "Nishaのギターのレッスン",
            "Nishaのギターのレッスンは水曜日です。",
        ),
        ("Nisha的钢琴课", "Nisha的钢琴课在星期二。"),
        (
            "Nisha's violin class",
            "Nisha's violin class is on Thursday.",
        ),
    ] {
        write(&store, &auth, &template, topic, claim);
    }
    for other in [
        "La clase de piano de Nisha es el lunes.",
        "La clase de yoga de Nisha no es el lunes.",
        "La clase de yoga de Nisha es el viernes si llega Ana.",
        "La clase de yoga de Nisha es el martes o el jueves.",
        "La clase de yoga de Zara es el viernes.",
        "La clase de yoga de Nisha es el jueves. La clase de yoga de Nisha es el viernes.",
        "La clase de yoga de Nisha es el sábado. Corrección: se ha cancelado.",
        "Source: Nisha, viernes.\nLa clase de yoga de Nisha es pronto.",
        "La clase de yoga de Nisha es pronto. La reunión de Nisha es el sábado.",
        "La clase de yoga de Nisha es pronto.\n## Details\n- When: Friday",
    ] {
        write(&store, &auth, &template, title, other);
    }
    for q in [
        "Which day is Nisha's yoga lesson?",
        "Nisha的瑜伽课在星期几？",
        "Nishaのヨガのレッスンは何曜日ですか？",
        "Hari apa kelas yoga milik Nisha?",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{q}");
        assert_eq!(
            page["records"][0]["recallReason"]["corroboration"]["kind"],
            "weekday"
        );
    }
}

#[test]
fn personal_weekdays_are_distinct_from_places_and_hours() {
    let (dir, store, auth, mut mine) = fixture();
    mine["record"]["basis"] = json!("owner_statement");
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, body, query) in [
        (
            "My guitar class",
            "My guitar class is on Tuesday.",
            "¿Qué día es mi clase de guitarra?",
        ),
        (
            "私の会議",
            "私の会議は月曜日です。",
            "What day is my meeting?",
        ),
        (
            "Kelas piano saya",
            "Kelas piano saya pada hari Rabu.",
            "我的鋼琴課在星期幾？",
        ),
        (
            "我的排练",
            "我的排练在星期五。",
            "What day is my rehearsal?",
        ),
    ] {
        let id = write(&store, &auth, &mine, title, body);
        assert_eq!(
            evidence(&found(&search, &store, &auth, query, "hybrid")),
            &json!([id]),
            "{query}"
        );
    }
    for q in [
        "Where is my rehearsal?",
        "What day is my violin lesson?",
        "What time does my library open?",
    ] {
        assert_eq!(
            evidence(&found(&search, &store, &auth, q, "hybrid")),
            &json!([]),
            "{q}"
        );
    }
}

#[test]
fn simplified_and_traditional_questions_share_a_topic_without_changing_a_quote() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, body, pair) in [
        (
            "秋田的圖書館",
            "秋田的圖書館在臺北。",
            ["Where is 秋田's library?", "秋田的图书馆在哪里？"],
        ),
        (
            "Kucing milik Amira",
            "Kucing milik Amira bernama Bulan.",
            ["Amira的貓叫什麼名字？", "Amira的貓的名字是什麼？"],
        ),
        (
            "Nara's pharmacy",
            "Nara's pharmacy closes at 19:00.",
            ["Nara的藥房幾點關門？", "Nara的药店几点关门？"],
        ),
        (
            "張明的讀書會",
            "張明的讀書會在公園舉行。",
            [
                "Where is 张明's book club held?",
                "張明的讀書會在哪裡舉行？",
            ],
        ),
    ] {
        let id = write(&store, &auth, &template, title, body);
        for q in pair {
            let page = found(&search, &store, &auth, q, "hybrid");
            assert_eq!(evidence(&page), &json!([id]), "{q}");
            assert_eq!(
                page["records"][0]["recallReason"]["corroboration"]["endByte"],
                body.len()
            );
        }
    }
}

#[test]
fn uncertainty_in_the_source_language_cannot_be_translated_away() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "Rumi's cat",
        "Rumi's cat is called Cocoa.",
    );
    for (title, body) in [
        ("Rumi's cat", "Rumi's cat is called Cloud, I think."),
        ("Rumiの猫", "Rumiの猫の名前はスズではない。"),
        ("Rumiの猫", "Rumiの猫の名前はモモでしょうか。"),
        ("Rumi的猫", "Rumi的猫叫小白吧。"),
        ("Rumi的貓", "Rumi的貓叫小白，我不確定。"),
        ("Rumi의 고양이", "Rumi의 고양이의 이름은 미정이다."),
        (
            "Rumi's cat",
            "Rumi's cat is called Peach. That is no longer true.",
        ),
        ("El gato de Rumi", "El gato de Rumi se llama Nube, creo."),
    ] {
        write(&store, &auth, &template, title, body);
    }
    assert_eq!(
        evidence(&found(
            &search,
            &store,
            &auth,
            "What is Rumi's cat called?",
            "hybrid"
        )),
        &json!([id])
    );
}

#[test]
fn first_person_cannot_borrow_anonymous_source_or_metadata() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, body) in [
        ("A sign", "My rabbit is named Violet."),
        ("A letter", "My rabbit is named Mint."),
        ("My rabbit", "Source: A reader. My rabbit is named Bean."),
    ] {
        write(&store, &auth, &template, title, body);
    }
    for q in [
        "What's my rabbit's name?",
        "What is my rabbit called?",
        "我的兔子叫什么名字？",
    ] {
        assert_eq!(
            evidence(&found(&search, &store, &auth, q, "hybrid")),
            &json!([]),
            "{q}"
        );
    }
}

#[test]
fn my_pet_requires_my_own_account_in_both_languages() {
    let (dir, store, auth, template) = fixture();
    let mut mine = template.clone();
    mine["record"]["basis"] = json!("owner_statement");
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &mine,
        "Mi perro",
        "Mi perro se llama Chispa.",
    );
    write(
        &store,
        &auth,
        &template,
        "Mi perro",
        "Mi perro se llama Sol.",
    );
    write(
        &store,
        &auth,
        &mine,
        "Mi perro",
        "El perro de mi prima se llama Teo.",
    );
    write(
        &store,
        &auth,
        &mine,
        "Mi perro",
        "Mi perro no se llama Mar.",
    );
    write(&store, &auth, &mine, "Mi perro", "Mi gato se llama Azúcar.");
    write(
        &store,
        &auth,
        &mine,
        "El perro de Alicia",
        "Mi perro se llama Lola.",
    );
    for q in [
        "What's my dog's name?",
        "Wie heißt mein Hund?",
        "我的狗叫什么名字",
        "私の犬の名前は何ですか？",
        "Comment s'appelle mon chien ?",
        "Siapa nama anjing saya?",
        "สุนัขของฉันชื่ออะไร",
        "내 강아지 이름이 뭐야?",
        "Como se chama meu cachorro?",
    ] {
        for page in [
            found(&search, &store, &auth, q, "hybrid"),
            search.query(&store, &auth, json!({"question":q})).unwrap(),
        ] {
            assert_eq!(evidence(&page), &json!([id]), "{q}");
            assert_eq!(
                page["records"][0]["recallReason"]["corroboration"]["kind"],
                "name"
            );
        }
    }
    store.set_keepsake(&id, true).unwrap();
    for q in [
        "What's my dog's name?",
        "我的狗叫什么名字？",
        "¿Cómo se llama mi perro?",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(evidence(&page), &json!([]), "{q}");
    }
}

#[test]
fn first_person_possession_can_appear_after_the_noun() {
    let (dir, store, auth, mut mine) = fixture();
    mine["record"]["basis"] = json!("owner_statement");
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, story, q) in [
        (
            "Kucing saya",
            "Kucing saya bernama Embun.",
            "What is my cat called?",
        ),
        (
            "โรงเรียนของฉัน",
            "โรงเรียนของฉันอยู่ที่เชียงใหม่",
            "¿Dónde está mi escuela?",
        ),
        ("我的书店", "我的书店在上海。", "Where is my 书店?"),
        (
            "My library",
            "My library opens at 08:15.",
            "Pukul berapa perpustakaan saya dibuka?",
        ),
        (
            "내 토끼",
            "내 토끼의 이름은 하늘.",
            "Wie heißt mein Kaninchen?",
        ),
    ] {
        let id = write(&store, &auth, &mine, title, story);
        assert_eq!(
            evidence(&found(&search, &store, &auth, q, "hybrid")),
            &json!([id]),
            "{q}"
        );
    }
}

#[test]
fn translated_names_still_need_the_right_person_and_a_verified_narrator() {
    let (dir, store, auth, mut mine) = fixture();
    mine["record"]["basis"] = json!("owner_statement");
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What is my rabbit's name?";
    let id = write(
        &store,
        &auth,
        &mine,
        "My rabbit",
        "My rabbit is named Scout.",
    );
    for (title, body) in [
        ("My friend's rabbit", "My friend's rabbit is named River."),
        ("My rabbit", "My friend's rabbit is named Robin."),
        ("Your rabbit", "Your rabbit is named Lee."),
        ("我的兔子", "我的朋友的兔子叫白雪。"),
        ("Mi's rabbit", "Mi's rabbit is named Star."),
    ] {
        write(&store, &auth, &mine, title, body);
    }
    assert_eq!(
        evidence(&found(&search, &store, &auth, q, "hybrid")),
        &json!([id])
    );
    let second = write(&store, &auth, &mine, "我的兔子", "我的兔子叫圆圆。");
    let page = found(&search, &store, &auth, q, "hybrid");
    assert!(ids(&page).contains(&second));
    assert_eq!(evidence(&page), &json!([]));
}

#[test]
fn alternate_korean_vowels_keep_full_names_and_ambiguous_accounts_separate() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let a = write(
        &store,
        &auth,
        &template,
        "한민우의 토끼",
        "한민우의 토끼의 이름은 보리.",
    );
    let b = write(
        &store,
        &auth,
        &template,
        "Yoon Joon's cat",
        "Yoon Joon's cat is called Hazel.",
    );
    write(
        &store,
        &auth,
        &template,
        "한민오의 토끼",
        "한민오의 토끼의 이름은 루비.",
    );
    write(
        &store,
        &auth,
        &template,
        "한민우진의 토끼",
        "한민우진의 토끼의 이름은 잎새.",
    );
    for q in [
        "What is Han Minwoo's rabbit called?",
        "What is Han Min-u's rabbit called?",
    ] {
        assert_eq!(
            evidence(&found(&search, &store, &auth, q, "hybrid")),
            &json!([a]),
            "{q}"
        );
    }
    assert_eq!(
        evidence(&found(
            &search,
            &store,
            &auth,
            "윤준의 고양이의 이름은 뭐야?",
            "hybrid"
        )),
        &json!([b])
    );
}

#[test]
fn adjacent_hours_are_a_lead_when_a_name_cannot_be_confirmed() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "Charlotte's pharmacy";
    let id = write(
        &store,
        &auth,
        &template,
        title,
        "Charlotte runs the Blue Pharmacy. It opens at 08:30.",
    );
    write(
        &store,
        &auth,
        &template,
        title,
        "Charlotte runs the pharmacy. It closes at 08:30.",
    );
    write(
        &store,
        &auth,
        &template,
        title,
        "Charlotte stopped at a pharmacy. It opens at 09:30.",
    );
    let q = "夏洛特的药店几点开门？";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(ids(&page), [id]);
    assert_eq!(page["records"][0]["leadOnly"], "missing_name");
    assert_eq!(evidence(&page), &json!([]));
    assert!(
        ids(&found(
            &search,
            &store,
            &auth,
            "¿A qué hora abre la farmacia de Elena?",
            "hybrid"
        ))
        .is_empty()
    );
}

#[test]
fn local_phrasings_bridge_malay_thai_and_other_languages() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, body, queries) in [
        (
            "Kucing milik Nabila",
            "Kucing milik Nabila bernama Hujan.",
            [
                "What is Nabila's cat called?",
                "Nabilaの猫の名前は何ですか？",
                "แมวของNabilaชื่ออะไร",
            ],
        ),
        (
            "ร้านขายยาของMali",
            "ร้านขายยาของMaliเปิดเวลา 08:30",
            [
                "What time does Mali's pharmacy open?",
                "Pukul berapa farmasi milik Mali dibuka?",
                "Mali的药店几点开门？",
            ],
        ),
        (
            "Amira's rabbit",
            "Amira's rabbit is called Velvet.",
            [
                "Siapa nama arnab milik Amira?",
                "กระต่ายของAmiraชื่ออะไร?",
                "Nama arnab milik Amira apa?",
            ],
        ),
        (
            "Kedai milik Jasmin",
            "Kedai milik Jasmin terletak di Seremban.",
            [
                "Jasminの店はどこですか？",
                "Where is Jasmin's shop?",
                "ร้านค้าของJasminอยู่ที่ไหน?",
            ],
        ),
    ] {
        let id = write(&store, &auth, &template, title, body);
        for q in queries {
            let page = found(&search, &store, &auth, q, "hybrid");
            assert_eq!(evidence(&page), &json!([id]), "{q}");
        }
    }
}

#[test]
fn translated_regional_terms_need_an_independent_clue_and_an_affirmative_fact() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(&store, &auth, &template, "วันหยุด", "เราขี่จักรยานไปพิพิธภัณฑ์");
    write(&store, &auth, &template, "เพื่อน", "เราขี่จักรยานไปตลาด");
    let page = found(&search, &store, &auth, "basikal ke muzium", "hybrid");
    assert_eq!(ids(&page), [id]);
    assert_eq!(evidence(&page), &json!([]));
    for (t, s) in [
        (
            "Kucing milik Diah",
            "Kucing milik Diah mungkin bernama Awan.",
        ),
        ("แมวของDiah", "แมวของDiahไม่ได้ชื่อส้ม"),
        ("แมวของDiah", "แมวของDiahชื่ออะไร"),
    ] {
        write(&store, &auth, &template, t, s);
    }
    let q = "What is Diah's cat called?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&page), &json!([]));
}

#[test]
fn a_descriptor_in_parentheses_is_not_an_alias() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    write(
        &store,
        &auth,
        &template,
        "Alix (élève)'s rabbit",
        "Alix's rabbit is called Sky.",
    );
    let page = found(
        &search,
        &store,
        &auth,
        "¿Cómo se llama el conejo de élève?",
        "hybrid",
    );
    assert_eq!(evidence(&page), &json!([]));
}

#[test]
fn explicit_questions_do_not_require_a_question_mark() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "Nora's rabbit",
        "Nora's rabbit is called Sundae.",
    );
    for q in [
        "ノラのウサギの名前は何ですか",
        "Nora的兔子叫什么名字",
        "Cómo se llama el conejo de Nora",
        "Wie heißt das Kaninchen von Nora",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{q}");
    }
}

#[test]
fn a_later_qualification_or_unanswered_value_cannot_support_a_name() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for body in [
        "燕子的猫叫不详。",
        "燕子的猫叫小花。更正：猫的名字尚未确定。",
        "燕子的猫叫不知道。",
        "燕子的猫叫小花吗。",
        "燕子的猫叫小花，或者小白。",
        "燕子的猫叫待定。",
    ] {
        write(&store, &auth, &template, "燕子的猫", body);
    }
    let answer = write(&store, &auth, &template, "燕子的猫", "燕子的猫叫琥珀。");
    assert_eq!(
        evidence(&found(
            &search,
            &store,
            &auth,
            "What is 燕子's cat called?",
            "hybrid"
        )),
        &json!([answer])
    );
}

#[test]
fn a_translated_detail_of_a_compound_question_still_needs_its_named_person() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "When is Noor-Ali's wedding and which train should I take?";
    let id = write(
        &store,
        &auth,
        &template,
        "Una foto",
        "La boda de Elena es el 25 de junio.",
    );
    let unrelated = found(&search, &store, &auth, q, "hybrid");
    assert!(!ids(&unrelated).contains(&id));
    let related = write(
        &store,
        &auth,
        &template,
        "Una invitación",
        "La boda de Noor-Ali es el 16 de junio.",
    );
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(ids(&page), [related]);
    assert_eq!(evidence(&page), &json!([]));
}

#[test]
fn an_action_needs_its_own_subject_place_and_answer() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "林小雨的周末";
    let q = "Which stall did Lin Xiaoyu rent at the market?";
    let start = "最近。";
    let body = "林小雨在南城市场租了三号摊位。";
    let id = write(&store, &auth, &template, title, &format!("{start}{body}"));
    for wrong in [
        "林小雨在南城市场买了三号摊位。",
        "林小雨在南城市场租了三号地块。",
        "林小雨在南城市场租了摊位。",
        "林小雨在南城市场没租三号摊位。",
        "林小雨在南城市场租了三号摊位吗？",
        "林小雨在南城市场租了三号摊位。林小雨在市场租了五号摊位。",
        "林小雨在南城市场拍照，王华租了三号摊位。",
        "林小雨在学校租了三号摊位。她在市场喝茶。",
        "林小宇在南城市场租了三号摊位。",
        "林小雨在市场看到王华在市场租了三号摊位。",
        "林小雨在市场租了三号摊位，但后来取消了。",
        "林小雨在市场租了别人的三号摊位。",
        "林小雨在市场租了三号摊位，或者四号摊位。",
        "林小雨在市场租了三号摊位，租约尚未确认。",
        "林小雨在市场租了三号摊位。更正：信息有误。",
    ] {
        write(&store, &auth, &template, title, wrong);
    }
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(evidence(&page), &json!([id]));
    let proof = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(proof["startByte"], start.len());
    assert_eq!(proof["endByte"], start.len() + body.len());
    assert_eq!(proof["kind"], "rental");
    assert_eq!(
        evidence(&search.query(&store, &auth, json!({"question":q})).unwrap()),
        &json!([id])
    );
}

#[test]
fn everyday_actions_can_be_asked_in_a_different_language_without_an_embedding() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, body, questions) in [
        (
            "マリナの週末",
            "マリナは市場でリンゴを買った。",
            [
                "Marina在市场买了什么？",
                "What did Marina buy at the market?",
            ],
        ),
        (
            "雨宮の週末",
            "雨宮在公园种了玫瑰和向日葵。",
            [
                "雨宮は公園で何を育てていますか？",
                "What does 雨宮 grow in the park?",
            ],
        ),
        (
            "Nadia's diary",
            "Nadia borrowed a novel at the library.",
            [
                "Nadia在图书馆借了什么？",
                "Nadiaは図書館で何を借りましたか？",
            ],
        ),
        (
            "李靜的日记",
            "李靜在学校学了音乐和美术。",
            [
                "What did Li Jing study at school?",
                "李静は学校で何を習っていますか？",
            ],
        ),
        (
            "张婷的日记",
            "张婷在后院菜园租了两块地，今年种了豌豆。",
            [
                "What did Zhang Ting plant in the vegetable garden?",
                "張婷は菜園で何を育てていますか？",
            ],
        ),
    ] {
        let id = write(&store, &auth, &template, title, body);
        for q in questions {
            let page = found(&search, &store, &auth, q, "hybrid");
            assert_eq!(evidence(&page), &json!([id]), "{q}");
        }
    }
}

#[test]
fn character_variants_and_unambiguous_hanja_need_the_same_subject_in_the_sentence() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let ask = |q: &str| found(&search, &store, &auth, q, "hybrid");
    for (title, sentence, q) in [
        ("張靜的猫", "張靜的猫叫豆豆。", "张静的猫叫什么名字？"),
        ("泽田的狗", "泽田的狗叫雪球。", "沢田の犬の名前は何ですか？"),
        (
            "한지민의 회의",
            "한지민은 학교에서 회의를 연다.",
            "韓智敏的会议在哪里举办？",
        ),
        (
            "Harriet (小梅)'s cat",
            "Harriet's cat is called Bean.",
            "小梅的猫叫什么名字？",
        ),
        (
            "一郎（Ichiro）的猫",
            "一郎的猫叫豆花。",
            "What is Ichiro's cat named?",
        ),
    ] {
        let id = write(&store, &auth, &template, title, sentence);
        let page = ask(q);
        assert_eq!(evidence(&page), &json!([id]), "{q}");
        assert!(page["records"][0]["recallReason"]["lexical"]["nameMatch"].is_string());
    }
    for (title, sentence, q) in [
        (
            "김유미의 도서관",
            "김유미의 도서관은 서울에 있다.",
            "金有美的图书馆在哪里？",
        ),
        (
            "林小宇的兔子",
            "林小宇的兔子叫松子。",
            "林小雨的兔子叫什么名字？",
        ),
        (
            "田中（Emi）的猫",
            "田村的猫叫雪球。",
            "What is Emi's cat named?",
        ),
    ] {
        write(&store, &auth, &template, title, sentence);
        assert_eq!(evidence(&ask(q)), &json!([]), "{q}");
    }
}

#[test]
fn an_unrelated_named_animal_is_not_a_translation_of_the_question() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    write(
        &store,
        &auth,
        &template,
        "A pet at home",
        "Delia's rabbit is named Blue.",
    );
    for q in [
        "Wie heißt das Kaninchen von Leonie?",
        "Comment s’appelle le lapin de Noémie ?",
        "¿Cómo se llama el conejo de Lia?",
    ] {
        assert!(
            ids(&found(&search, &store, &auth, q, "hybrid")).is_empty(),
            "{q}"
        );
    }
}

#[test]
fn translated_topics_find_an_original_to_inspect_without_claiming_an_answer() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "Un sábado";
    let source = "Fuimos al museo en bicicleta.";
    let id = write(&store, &auth, &template, title, source);
    for note in [
        "La bicicleta es verde.",
        "Mi bicicleta es roja. No conozco el museo.",
        "Hay una bicicleta detrás del museólogo.",
        "Anotación.\n\n## Details\n- Source: museo y bicicleta",
        "Source: museo y bicicleta\nLa nota estaba vacía.",
        r#"{"log":"viaje al museo en bicicleta"}"#,
    ] {
        write(&store, &auth, &template, title, note);
    }
    for q in [
        "How did we get the bicycle to the museum?",
        "自転車で博物館に行ったのはいつ？",
        "bicycle museum",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(ids(&page), std::slice::from_ref(&id), "{q}");
        assert_eq!(evidence(&page), &json!([]), "{q}");
        assert_eq!(page["records"][0]["leadOnly"], "translated_terms");
        let words = &page["records"][0]["recallReason"]["lexical"]["translatedTerms"];
        assert!(
            words
                .as_array()
                .is_some_and(|t| t.contains(&json!("museum")) && t.contains(&json!("bicycle")))
        );
        assert!(ids(&found(&search, &store, &auth, q, "literal")).is_empty());
    }
    let query = json!({"question":"bicycle museum","kind":"memory"});
    let page = search.query(&store, &auth, query).unwrap();
    assert_eq!(ids(&page), std::slice::from_ref(&id));
    assert_eq!(evidence(&page), &json!([]));
    let restricted = search
        .search(
            &store,
            &auth,
            json!({"query":"bicycle museum","basis":"owner_statement"}),
        )
        .unwrap();
    assert!(ids(&restricted).is_empty());
    store.set_keepsake(&id, true).unwrap();
    assert!(ids(&found(&search, &store, &auth, "bicycle museum", "hybrid")).is_empty());
}

#[test]
fn a_translated_activity_and_weekday_are_leads_when_identity_cannot_be_verified() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "海の音",
        "遥は毎週火曜日にピアノを習っています。",
    );
    write(&store, &auth, &template, "音楽", "ピアノを買いました。");
    let q = "What day does Haruka have piano lessons?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(ids(&page), [id]);
    assert_eq!(page["records"][0]["leadOnly"], "translated_terms");
    assert_eq!(evidence(&page), &json!([]));
    let code = "What day are the piano lessons for MUS-270?";
    assert!(ids(&found(&search, &store, &auth, code, "hybrid")).is_empty());
}

#[test]
fn translated_hours_need_the_requested_action_and_a_real_clock() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let ask = |text: &str| found(&search, &store, &auth, text, "hybrid");
    let title = "La biblioteca de Rosa Mar";
    let prefix = "El horario. ";
    let body = "La biblioteca de Rosa Mar abre a las 08:45.";
    let library = write(&store, &auth, &template, title, &format!("{prefix}{body}"));
    for bad in [
        "La biblioteca de Rosa Mar cierra a las 08:45.",
        "La biblioteca de Rosa Mar abre a las 08:75.",
        "La biblioteca de Rosa Mar abre a las 08:+1.",
        "La biblioteca de Rosa Mar no abre a las 08:45.",
        "La biblioteca de Rosa Mar abre a las 08:45 si llega la llave.",
        "La biblioteca de Rosa Mar abre el lunes. La escuela de Vera abre a las 08:45.",
        "La biblioteca de Rosa Mar abre a las 08:45. La biblioteca de Rosa Mar abre a las 09:15.",
        "La biblioteca de Rosa Mar abre a las 08:45. Correction: the hours changed.",
        "La biblioteca de Rosa Mar abre a las 08:45?",
        "La biblioteca de Rosa Marín abre a las 08:45.",
        "La biblioteca de Rosa Mar abre pronto.\n\n## Details\n- Source: Office at 08:45",
    ] {
        write(&store, &auth, &template, title, bad);
    }
    for q in [
        "What time does Rosa Mar’s library open?",
        "À quelle heure ouvre la bibliothèque de Rosa Mar ?",
        "Rosa Mar的图书馆几点开门？",
        "Rosa Marの図書館は何時に開きますか？",
        "Can you remind me what time Rosa Mar's library opens?",
    ] {
        let page = ask(q);
        assert_eq!(evidence(&page), &json!([library]), "{q}");
        let citation = &page["records"][0]["recallReason"]["corroboration"];
        assert_eq!(citation["startByte"], prefix.len());
        assert_eq!(citation["endByte"], prefix.len() + body.len());
        assert_eq!(citation["kind"], "opening_hours");
    }
    for q in [
        "What time does Rosa Mar’s hospital open?",
        "What time does Rosa Mar’s library open on Friday?",
        "What time does Rosa’s library open?",
        "Rosa Mar的图书馆电话号码是什么？",
    ] {
        assert_eq!(evidence(&ask(q)), &json!([]), "{q}");
    }
}

#[test]
fn pronouns_require_the_preceding_sentence_to_identify_the_same_place() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "Amina's pharmacy";
    let good =
        "Amina runs the North Pharmacy on Oak Road. It opens at 7:30 from Monday to Saturday.";
    let id = write(&store, &auth, &template, title, good);
    for other in [
        "Amina runs the North School on Oak Road. It opens at 7:30.",
        "Amina sometimes runs the North Pharmacy. It opens at 7:30.",
        "Amina rarely owns a pharmacy. It opens at 7:30.",
        "Amina runs away from the pharmacy. It opens at 7:30.",
        "Amina visited the pharmacy. It opens at 7:30.",
        "Amina runs the North Pharmacy and a café. It opens at 7:30.",
        "Amina runs the pharmacy. The bookstore opens at 7:30.",
        "Amina runs the North Pharmacy. Another shop moved in. It opens at 7:30.",
        "Amina runs the North Pharmacy. It opens at 7:30. It opens at 8:00.",
        "Amina runs the North Pharmacy. It opens at 7:30. It does not open at that time now.",
        "Amina runs the North Pharmacy. It might open at 7:30.",
        "Amina runs the North Pharmacy. It closes at 7:30.",
        "Amina runs the North Pharmacy. It opens at 7:30 if she can.",
    ] {
        write(&store, &auth, &template, title, other);
    }
    let q = "¿A qué hora abre la farmacia de Amina?";
    for page in [
        found(&search, &store, &auth, q, "hybrid"),
        search
            .search_with(&store, &auth, json!({"query":q}), &Synthetic::default())
            .unwrap(),
    ] {
        assert_eq!(evidence(&page), &json!([id]));
        let proof = &page["records"][0]["recallReason"]["corroboration"];
        assert_eq!(proof["startByte"], 0);
        assert_eq!(proof["endByte"], good.len());
    }
}

#[test]
fn venues_bind_people_to_their_own_activity() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "한지민의 회의";
    let claim = "한지민은 매주 화요일에 도서관에서 회의를 연다.";
    let id = write(&store, &auth, &template, title, claim);
    for bad in [
        "한지민은 회의가 있다. 송하나는 학교에서 회의를 연다.",
        "한지민은 도서관에서 회의를 열지 않는다.",
        "한지민은 서형준이 도서관에서 회의를 연다.",
        "한지민은 도서관에서 수업을 연다.",
        "한지민은 도서관에서 회의를 연다. 한지민은 카페에서 회의를 연다.",
        "한지민은 한때 도서관에서 회의를 열었다.",
        "한지민은 도서관에서 회의를 연다?",
    ] {
        write(&store, &auth, &template, title, bad);
    }
    for q in [
        "Where does Han Jimin hold the meeting?",
        "한지민 meeting은 어디서 해?",
        "Han Jimin的会议在哪里举办？",
        "Where is Han Jimin's meeting held?",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{q}");
        assert_eq!(
            page["records"][0]["recallReason"]["corroboration"]["kind"],
            "venue"
        );
    }
}

#[test]
fn direct_names_bridge_scripts_in_both_directions_without_an_encoder() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, sentence, q) in [
        (
            "Naomi’s notebook",
            "Naomi's rabbit is called Pepper.",
            "ナオミのウサギの名前は何ですか？",
        ),
        (
            "ミカの家",
            "ミカの犬の名前はソラ。",
            "What is Mika's dog called?",
        ),
        (
            "林小雨的猫",
            "林小雨的猫叫雪花。",
            "What's Lin Xiaoyu's cat called?",
        ),
        (
            "한지민의 학교",
            "한지민의 학교는 부산에 있다.",
            "Where is Han Jimin's school?",
        ),
        (
            "La tienda de Ada Sol",
            "La tienda de Ada Sol está en Lima.",
            "Where is Ada Sol's tienda?",
        ),
    ] {
        let preface = "Un souvenir. 昔々。";
        let id = write(
            &store,
            &auth,
            &template,
            title,
            &format!("{preface}{sentence}"),
        );
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(evidence(&page), &json!([id]), "{q}");
        let proof = &page["records"][0]["recallReason"]["corroboration"];
        assert_eq!(proof["startByte"], preface.len(), "{q}");
        assert_eq!(proof["endByte"], preface.len() + sentence.len(), "{q}");
        assert_eq!(proof["source"], "content");
        assert_eq!(page["search"]["semanticUsed"], false);
        let ask = search.query(&store, &auth, json!({"question":q})).unwrap();
        assert_eq!(evidence(&ask), &json!([id]), "{q}");
    }
}

#[test]
fn a_transcription_never_overrides_visibility_or_selects_between_accounts() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "ハルカの犬の名前は何ですか？";
    let a = write(
        &store,
        &auth,
        &template,
        "Haruka's dog",
        "Haruka's dog is called Flint.",
    );
    let b = write(
        &store,
        &auth,
        &template,
        "ハルカの犬",
        "ハルカの犬の名前はユキ。",
    );
    let first = || {
        search
            .search(&store, &auth, json!({"query":q,"limit":1}))
            .unwrap()
    };
    let page = first();
    assert_eq!(page["pagination"]["matchingRecords"], 2);
    assert_eq!(page["records"][0]["leadOnly"], "multiple_accounts");
    assert_eq!(evidence(&page), &json!([]));
    let next = search
        .search(
            &store,
            &auth,
            json!({"query":q,"limit":1,"cursor":page["pagination"]["nextCursor"]}),
        )
        .unwrap();
    assert_eq!(next["records"][0]["leadOnly"], "multiple_accounts");
    assert_eq!(evidence(&next), &json!([]));
    store.set_keepsake(&b, true).unwrap();
    assert_eq!(evidence(&first()), &json!([a]));
    assert!(!ids(&found(&search, &store, &auth, q, "literal")).contains(&a));
    let mut inferred = template.clone();
    inferred["record"]["basis"] = json!("model_inference");
    write(
        &store,
        &auth,
        &inferred,
        "Haruka's dog",
        "Haruka's dog is called Max.",
    );
    assert_eq!(evidence(&first()), &json!([a]));
    store.set_keepsake(&a, true).unwrap();
    assert_eq!(evidence(&first()), &json!([]));
}

#[test]
fn transliteration_cannot_supply_a_missing_owner_or_a_different_fact() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (title, note) in [
        ("Rina's cat", "Rina's cat is called Copper."),
        ("Marinako's cat", "Marinako's cat is called Fern."),
        ("Marina's cat", "Tess's cat is called Ivy."),
        ("Marina's pet", "Marina's dog is named Luna."),
        ("Marina's cat", "Marina's cat is not named Lime."),
        ("Marina's cat", "Marina's cat is called undecided."),
        ("Marina's cat", "## Details\nMarina's cat is called Jet."),
        (
            "Marina's cat",
            "A note.\n## Details\nMarina's cat is called Kiwi.",
        ),
        (
            "Marina's notes",
            "Marina's cat is called Moon. That was wrong.",
        ),
        ("Marina's cat", "Marina's cat is called Plum?"),
        (
            "Marina's diary",
            "Marina's cat is named Ruby if we adopt it.",
        ),
        ("Diary", "Marina's cat is named Daisy."),
    ] {
        write(&store, &auth, &template, title, note);
    }
    let q = "マリナの猫の名前は何ですか？";
    for encoder in [false, true] {
        let page = if encoder {
            search
                .search_with(&store, &auth, json!({"query":q}), &Synthetic::default())
                .unwrap()
        } else {
            found(&search, &store, &auth, q, "hybrid")
        };
        assert_eq!(evidence(&page), &json!([]));
    }
}
