use super::{NativeSearch, fixture, found, ids, json, write};

#[test]
fn a_spelled_out_first_component_cannot_choose_between_people() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let query = "Anika の concert は何月何日ですか？";
    let ask = || found(&search, &store, &auth, query, "hybrid");
    for (label, who) in [
        ("Anika Rose", "Anika"),
        ("Anika Stone", "Ada Stone"),
        ("Anikah Hall", "Anikah Hall"),
        ("Anika from school", "Anika from school"),
    ] {
        write(
            &store,
            &auth,
            &template,
            &format!("{label}'s concert"),
            &format!("{who}'s concert is on April 6."),
        );
    }
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([]));
    let first = write(
        &store,
        &auth,
        &template,
        "Anika Lake's concert",
        "Anika Lake has a concert. The concert is on April 5.",
    );
    let page = ask();
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([first]));
    assert_eq!(
        page["records"][0]["recallReason"]["lexical"]["nameMatch"],
        "heading_component"
    );
    write(
        &store,
        &auth,
        &template,
        "Anika Moss's concert",
        "Anika Moss's concert is on 9 October.",
    );
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(
        found(
            &search,
            &store,
            &auth,
            "When is Anika Lake's concert?",
            "hybrid"
        )["search"]["answerEvidence"]["ids"],
        json!([first])
    );
}

#[test]
fn an_unsettled_fact_with_two_translated_clues_remains_a_lead() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "En ville",
        "Le mariage de Farida aura lieu le 12 décembre. Cette date reste provisoire.",
    );
    let q = "What date is Farida's wedding?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(page["records"][0]["id"], id);
    assert_eq!(page["records"][0]["leadOnly"], "uncertain_account");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn an_event_date_needs_one_current_account_and_a_complete_passage() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "When is Anita's concert?";
    let title = "El concierto de Anita";
    let insert = |text: &str| write(&store, &auth, &template, title, text);
    let answers =
        |mode| found(&search, &store, &auth, q, mode)["search"]["answerEvidence"]["ids"].clone();
    for note in [
        "El concierto de Julia será el 12 de noviembre.",
        "La boda de Anita será el 12 de noviembre.",
        "Anita tiene un concierto. El concierto de Julia será el 12 de noviembre.",
        "Anita tiene un concierto. El concierto será el 31 de noviembre.",
        "El concierto de Anita será el 12 de noviembre. Se ha cancelado.",
        "El concierto de Anita será el 12 de noviembre o el 13 de noviembre.",
        "Anita tiene un concierto.\n## Details\nEl concierto será el 12 de noviembre.",
    ] {
        insert(note);
        assert_eq!(answers("hybrid"), json!([]), "{note}");
    }
    let prefix = "🎶 Música.\n";
    let passage = "Anita tiene un concierto. El concierto será el 12 de noviembre.";
    let first = insert(&format!("{prefix}{passage} Las entradas están agotadas."));
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([first]));
    assert_eq!(page["records"][0]["id"], first);
    let proof = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(proof["kind"], "event_date");
    assert_eq!(proof["startByte"], prefix.len());
    assert_eq!(proof["endByte"], prefix.len() + passage.len());
    assert!(answers("literal").is_null());
    let second = insert("El concierto de Anita es el 7 de agosto.");
    let page = search
        .search(&store, &auth, json!({"query":q,"limit":1}))
        .unwrap();
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(page["records"][0]["leadOnly"], "multiple_accounts");
    store.set_keepsake(&second, true).unwrap();
    assert_eq!(answers("hybrid"), json!([first]));
}

#[test]
fn whole_readings_link_an_assertion_across_writing_systems() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let cases = [
        ("索菲亚", "Sofia"),
        ("Михаил", "Mikhail"),
        ("Νικόλαος", "Nikolaos"),
        ("سارة", "Sarah"),
        ("モニカ", "Monica"),
    ];
    for (name, local) in cases {
        let statement = format!("{local}'s rabbit is named Flint.");
        let prefix = "🪴\n";
        let id = write(
            &store,
            &auth,
            &template,
            &format!("{local}'s rabbit"),
            &format!("{prefix}{statement}"),
        );
        let question = format!("What is {name}'s rabbit called?");
        let page = found(&search, &store, &auth, &question, "hybrid");
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([id]),
            "{name}"
        );
        let first = &page["records"][0];
        assert_eq!(first["id"], id, "{name}");
        let proof = &first["recallReason"]["corroboration"];
        assert_eq!(proof["startByte"], prefix.len());
        assert_eq!(proof["endByte"], prefix.len() + statement.len());
        assert_eq!(
            first["recallReason"]["lexical"]["nameMatch"],
            "learned_reading"
        );
        assert!(!ids(&found(&search, &store, &auth, &question, "literal")).contains(&id));
    }
}

#[test]
fn pronunciation_does_not_override_missing_or_conflicting_facts() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (heading, note) in [
        ("Monica's dog", "Diana's dog is called Moss."),
        ("Monica's cat", "Monica's cat is called Poppy."),
        (
            "Monica's dog",
            "Monica's dog is called River. That was wrong.",
        ),
        ("Monica's dog", "Monica's dog is called Skye?"),
        ("Monica's dog", "## Details\nMonica's dog is called Snow."),
        ("Monique's dog", "Monique's dog is called Dawn."),
        ("Monica Reed's dog", "Monica Reed's dog is called Autumn."),
    ] {
        write(&store, &auth, &template, heading, note);
    }
    let ask = |q: &str| {
        found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone()
    };
    let q = "莫妮卡的狗叫什么？";
    assert_eq!(ask(q), json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "Monica's dog",
        "Monica's dog is called Leaf.",
    );
    assert_eq!(ask(q), json!([id]));
    for other in [
        "莫妮的狗叫什么？",
        "莫妮卡儿的狗叫什么？",
        "莫妮娜的狗叫什么？",
        "莫妮k的狗叫什么？",
    ] {
        assert_eq!(ask(other), json!([]), "{other}");
    }
    let another = write(&store, &auth, &template, "莫妮卡的狗", "莫妮卡的狗叫棉花。");
    let first = search
        .search(&store, &auth, json!({"query":q,"limit":1}))
        .unwrap();
    assert_eq!(first["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(first["records"][0]["leadOnly"], "multiple_accounts");
    store.set_keepsake(&another, true).unwrap();
    assert_eq!(ask(q), json!([id]));
}

#[test]
fn a_full_participant_and_the_requested_role_must_share_the_weekday() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "美咲のギター教室";
    let q = "Which day does Misaki Yamada take guitar lessons?";
    let ask = |q: &str| {
        found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone()
    };
    for (heading, account) in [
        (
            "美咲のギター教室",
            "山田美咲は毎週土曜日にギターを教えている。",
        ),
        (title, "山田美咲は毎週土曜日にギターを買っています。"),
        (title, "山田美咲は毎週土曜日にギターを習っていない。"),
        (title, "山田美咲は毎週土曜日にギターを習っていますか？"),
        (
            title,
            "山田美咲は毎週土曜日にギターを習っている。それは間違いでした。",
        ),
        (
            title,
            "山田美咲は毎週金曜日にギターを習っている。山田美咲は毎週日曜日にギターを習っている。",
        ),
        (title, "山田美咲は毎週土曜日にピアノを習っている。"),
        (title, "高橋美咲は毎週土曜日にギターを習っている。"),
        (
            title,
            "山田美咲は毎週土曜日に帰る。高橋美咲はギターを習っている。",
        ),
        (
            title,
            "山田美咲は毎週土曜日に帰り、妹がギターを習っている。",
        ),
        (
            title,
            "山田美咲は毎週土曜日、弟が教室でギターを習っている。",
        ),
        (title, "山田美咲は土曜日にギターを習っているかもしれない。"),
        (
            title,
            "## Details\n山田美咲は毎週土曜日にギターを習っている。",
        ),
        (
            "美咲の料理教室",
            "山田美咲は毎週土曜日にギターを習っている。",
        ),
        (
            "美奈のギター教室",
            "山田美咲は毎週土曜日にギターを習っている。",
        ),
    ] {
        write(&store, &auth, &template, heading, account);
        assert_eq!(ask(q), json!([]), "{heading}: {account}");
    }
    let statement = "山田美咲は毎週土曜日の午後三時から、市民会館でギターを習っています。";
    let prefix = "🎸\n";
    let id = write(
        &store,
        &auth,
        &template,
        title,
        &format!("{prefix}{statement}先生は森さんです。"),
    );
    for query in [
        q,
        "야마다 미사키는 무슨 요일에 기타를 배워요?",
        "Quel jour Misaki Yamada prend des cours de guitare ?",
    ] {
        let page = found(&search, &store, &auth, query, "hybrid");
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([id]),
            "{query}"
        );
        let hit = page["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap();
        let proof = &hit["recallReason"]["corroboration"];
        assert_eq!(
            proof,
            &json!({"startByte":prefix.len(),"endByte":prefix.len()+statement.len(),"kind":"weekday","source":"content"})
        );
        assert_eq!(
            hit["recallReason"]["lexical"]["nameMatch"],
            "learned_reading"
        );
    }
    for query in [
        "What day does Misaki take guitar lessons?",
        "Which day does Misaki Yamada give guitar lessons?",
        "What day does Misaki Yamada take tennis lessons?",
        "야마다 미나는 무슨 요일에 기타를 배워요?",
        "Which day does Yamada take guitar lessons?",
    ] {
        assert_eq!(ask(query), json!([]), "{query}");
    }
}

#[test]
fn the_day_of_a_performance_is_not_a_rehearsal() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What day does the choir of Marburg rehearse?";
    let ask =
        || found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone();
    let title = "Marburg – Chor";
    for body in [
        "Der Chor von Marburg singt jeden Sonntag.",
        "Der Chor von Marburg probt nicht am Montag.",
        "Der Chor von Marburg probt. Das Team spielt jeden Freitag.",
        "Der Chor von Marburg probt am Montag, wenn es passt.",
        "Der Chor von Marburg probt am Mittwoch. Das stimmt nicht.",
        "Der Chor von Marburg probt am Dienstag oder am Donnerstag.",
        "Der Chor von Marburg probt am Montag. Die Probe wurde abgesagt.",
        "Der Chor von Marburg probt jeden Montag. Ab jetzt probt der Chor am Donnerstag.",
        "Der Chor von Marburg-Nord probt jeden Freitag.",
        "Der Chor von Marburg probt am Freitag um 99 Uhr.",
    ] {
        write(&store, &auth, &template, title, body);
        assert_eq!(ask(), json!([]), "{body}");
    }
    let id = write(
        &store,
        &auth,
        &template,
        title,
        "Der Chor von Marburg probt jeden Mittwoch um 18 Uhr in der Kirche.",
    );
    assert_eq!(ask(), json!([id]));
    let b = write(
        &store,
        &auth,
        &template,
        "Marburg's choir",
        "Marburg's choir rehearses on Fridays.",
    );
    let page = search
        .search(&store, &auth, json!({"query":q,"limit":1}))
        .unwrap();
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(page["records"][0]["leadOnly"], "multiple_accounts");
    store.set_keepsake(&b, true).unwrap();
    assert_eq!(ask(), json!([id]));
}

#[test]
fn short_names_need_an_explicit_local_boundary_and_a_unique_account() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let title = "ナオミのダンス";
    let q = "ナオミは何曜日にダンスを習いますか？";
    let one = write(
        &store,
        &auth,
        &template,
        title,
        "ナオミ・ロペスは毎週木曜日にダンスを習っています。",
    );
    let ask =
        || found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone();
    assert_eq!(ask(), json!([one]));
    write(
        &store,
        &auth,
        &template,
        title,
        "ナオミコ・ヤマダは毎週月曜日にダンスを習っています。",
    );
    assert_eq!(ask(), json!([one]));
    write(
        &store,
        &auth,
        &template,
        title,
        "ナオミ・ヤマダは毎週月曜日にダンスを習っています。",
    );
    assert_eq!(ask(), json!([]));
}

#[test]
fn a_same_language_keyword_hit_cannot_substitute_for_the_role() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What day does Carmen take dance lessons?";
    let title = "Carmen's dance lessons";
    for body in [
        "Carmen teaches dance lessons on Mondays.",
        "Carmen's daughter takes dance lessons on Mondays.",
        "Carmen says Riley takes dance lessons on Mondays.",
        "Carmen-Rose takes dance lessons on Thursdays.",
        "Carmen and Ingrid take dance lessons on Wednesdays.",
        "Carmen takes dance lessons on Fridays. The lessons were rescheduled.",
        "Carmen takes dance lessons on Fridays. The schedule has changed.",
        "Carmen takes guitar lessons on Fridays and teaches dance lessons.",
        "Carmen plans to take dance lessons on Friday.",
        "Carmen doesn't take dance lessons on Fridays.",
        "Carmen takes dance lessons. Friday is the day for tennis.",
        "Carmen takes dance lessons on Fridays except this month.",
        "Carmen takes dance lessons on Fridays. She no longer does.",
        "Carmen takes dance lessons on Fridays. That was rescheduled.",
        "Carmen takes dance lessons on Fridays. Carmen takes dance lessons on Tuesdays.",
        "What day does Carmen take dance lessons? Friday?",
    ] {
        let id = write(&store, &auth, &template, title, body);
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]), "{body}");
        store.set_keepsake(&id, true).unwrap();
    }
    let id = write(
        &store,
        &auth,
        &template,
        title,
        "Carmen takes dance lessons every Friday.",
    );
    assert_eq!(
        found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"],
        json!([id])
    );
}

#[test]
fn an_unlisted_subject_must_be_preserved_in_the_heading_and_account() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What day does Alina take capoeira classes?";
    let ask =
        || found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"].clone();
    let title = "Aulas de capoeira de Alina";
    for (heading, body) in [
        (title, "Alina faz aulas de capoeiragem toda quinta-feira."),
        (
            "Aulas de futebol de Alina",
            "Alina faz aulas de capoeira toda quinta-feira.",
        ),
        (
            title,
            "Alina faz aulas de capoeira toda quinta-feira às 60:99.",
        ),
        (
            title,
            "Alina faz aulas de capoeira toda quinta-feira às 18:15. As aulas foram canceladas.",
        ),
    ] {
        write(&store, &auth, &template, heading, body);
        assert_eq!(ask(), json!([]), "{body}");
    }
    let id = write(
        &store,
        &auth,
        &template,
        title,
        "Alina faz aulas de capoeira toda quinta-feira às 18:15 na escola.",
    );
    assert_eq!(ask(), json!([id]));
}

#[test]
fn schedule_checks_survive_one_character_topics_and_canonical_variants() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let ask = |q: &str| found(&search, &store, &auth, q, "hybrid");
    let short = "Rosa는 무슨 요일에 법을 배워요?";
    write(
        &store,
        &auth,
        &template,
        "Pia의 기타 수업",
        "Pia는 매주 목요일에 기타를 배워요.",
    );
    assert_eq!(ask(short)["search"]["answerEvidence"]["ids"], json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "Rosa의 법 수업",
        "Rosa는 매주 금요일에 법을 배워요.",
    );
    assert_eq!(ask(short)["search"]["answerEvidence"]["ids"], json!([id]));
    let prefix = "📒\n";
    let sentence = "Zoe\u{308} takes chess classes every Sunday.";
    let id = write(
        &store,
        &auth,
        &template,
        "Zoë's chess class",
        &format!("{prefix}{sentence}"),
    );
    for q in [
        "¿Qué día toma Zoë clases de ajedrez?",
        "¿Que\u{301} di\u{301}a toma Zoe\u{308} clases de ajedrez?",
    ] {
        let page = ask(q);
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]));
        let proof = &page["records"][0]["recallReason"]["corroboration"];
        assert_eq!(proof["startByte"], prefix.len());
        assert_eq!(proof["endByte"], prefix.len() + sentence.len());
    }
    assert_eq!(
        ask("Which day does Zoe study chess?")["search"]["answerEvidence"]["ids"],
        json!([])
    );
}
