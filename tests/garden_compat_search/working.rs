use super::*;

pub(super) fn checkpoint(
    store: &GardenStore,
    template: &Value,
    title: &str,
    summary: &str,
    steps: &[&str],
) -> String {
    let writer = store
        .v1_grant(
            &Uuid::new_v4().to_string(),
            &["checkpoint:write".to_owned()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let mut req = template.clone();
    req["record"] = json!({"kind":"checkpoint","status":"active","completed":steps,
        "openQuestions":["Could we merge Glimmer-42 into lake?"],"nextStep":"Publish Glimmer-42 to lake."});
    write(store, &writer, &req, title, summary)
}

#[test]
fn mixed_script_questions_find_a_complete_project_name_without_inventing_an_answer() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let right = checkpoint(
        &store,
        &template,
        "A.R.C.H. import",
        "We finished the rehearsal.",
        &["Signed the manifest."],
    );
    checkpoint(
        &store,
        &template,
        "A.R.C.H.E.R. import",
        "We finished a rehearsal.",
        &["Signed a manifest."],
    );
    let other = write(
        &store,
        &auth,
        &template,
        "A.R.C.H. on the wall",
        "We went to see the mural.",
    );
    for q in [
        "A.R.C.H. 的补丁发到了哪个分支？",
        "A.R.C.H.の変更はどのブランチに入りましたか？",
        "A.R.C.H.는 어느 브랜치로 병합됐나요?",
        "أين نشرنا تغييرات A.R.C.H.؟",
        "แพตช์ของA.R.C.H.รวมเข้ากับสาขาไหน",
    ] {
        let args = json!({"kind":"checkpoint","query":q,"mode":"hybrid"});
        let a = search.search(&store, &auth, args).unwrap();
        let b = search
            .query(&store, &auth, json!({"question":q,"kind":"checkpoint"}))
            .unwrap();
        let c = search
            .owner_query(&store, json!({"question":q,"memoryView":"working"}))
            .unwrap();
        for page in [a, b, c] {
            assert_eq!(ids(&page), std::slice::from_ref(&right), "{q}");
            assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]), "{q}");
            assert!(page["records"][0]["leadOnly"].is_string());
        }
        let memories = search
            .owner_query(&store, json!({"question":q,"memoryView":"memories"}))
            .unwrap();
        assert!(ids(&memories).iter().all(|id| id == &other));
    }
    store.set_keepsake(&right, true).unwrap();
    let page = search
        .search(
            &store,
            &auth,
            json!({"query":"A.R.C.H. の変更は？","kind":"checkpoint"}),
        )
        .unwrap();
    assert!(ids(&page).is_empty());
}

#[test]
fn completion_only_terms_are_visible_but_plans_are_not_claims() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let right = checkpoint(
        &store,
        &template,
        "Thursday handoff",
        "The release is signed.",
        &[
            "Verified the image.",
            "Moved Caldera-26 to the river branch.",
        ],
    );
    let hidden = checkpoint(
        &store,
        &template,
        "Friday handoff",
        "The logo is finished.",
        &["Verified Caldera-260 on the main branch."],
    );
    for q in [
        "Caldera-26的修复发布到哪了？",
        "В какую ветку влили Caldera-26?",
        "के लिए Caldera-26 की शाखा कौन सी है?",
        "¿En qué rama quedó Caldera-26?",
    ] {
        let page = found(&search, &store, &auth, q, "hybrid");
        assert_eq!(ids(&page), std::slice::from_ref(&right), "{q}");
        assert_eq!(
            page["records"][0]["passage"]["text"],
            "Moved Caldera-26 to the river branch."
        );
        assert_eq!(
            page["records"][0]["recallReason"]["lexical"]["completedIndex"],
            1
        );
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
    let q = "Glimmer-42的发布情况怎么样？";
    assert!(ids(&found(&search, &store, &auth, q, "hybrid")).is_empty());
    let shared = store
        .v1_grant(
            "shared-work",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("work".into()),
                records: vec![hidden],
            },
            None,
        )
        .unwrap();
    let restricted = found(
        &search,
        &store,
        &shared,
        "Caldera-26のリリース先は？",
        "hybrid",
    );
    assert!(ids(&restricted).is_empty());
}

#[test]
fn checkpoint_vectors_include_only_completed_steps_and_cite_the_original_field() {
    struct Work;
    impl Encoder for Work {
        fn profile(&self) -> EmbeddingProfile {
            Synthetic::default().profile()
        }
        fn query(&self, _: &str) -> Result<Vec<f32>> {
            Ok(vec![1., 0.])
        }
        fn passages(&self, text: &str) -> Result<EncodedPassages> {
            assert!(!text.contains("Glimmer-42"));
            let mut passages = vec![];
            if let Some(offset) = text.find("安全地") {
                passages.push(EncodedPassage {
                    start: offset,
                    end: offset + "安全地".len(),
                    values: vec![1., 0.],
                });
            }
            Ok(EncodedPassages {
                passages,
                partial: false,
            })
        }
    }
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let step = "昨天安全地存好了所有样本。";
    let id = checkpoint(
        &store,
        &template,
        "Laboratory",
        "Notes.",
        &["Packed up.", step],
    );
    for _ in 0..2 {
        let page = search
            .search_with(
                &store,
                &auth,
                json!({"query":"Where are the samples?", "mode":"hybrid"}),
                &Work,
            )
            .unwrap();
        assert_eq!(ids(&page), std::slice::from_ref(&id));
        let mat = &page["records"][0]["match"];
        assert_eq!(mat["source"], "completed");
        assert_eq!(mat["completedIndex"], 1);
        assert_eq!(mat["text"], step);
        assert_eq!(mat["startByte"], 0);
        assert_eq!(mat["endByte"], step.len());
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
    assert_eq!(search.write_transactions(), 1);
}

#[test]
fn project_names_cross_script_boundaries_without_splitting_identifiers_or_changing_raw_offsets() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for (source, question, other) in [
        ("Straße", "STRASSE の更新先は？", "Strasse-Nord"),
        ("İzmir", "i\u{307}zmir的部署情况怎么样？", "Izmir"),
        ("Café", "CaFe\u{301} 的结果如何？", "Cafe"),
        ("ξενος", "ΞΕΝΟΣ の変更は？", "ξενος02"),
        ("neon", "neonのテストは終わった？", "neon-core"),
        ("Лира", "Where are the backups for Лира?", "Лира2"),
        (
            "Caraway",
            "What storage did Caraway end up using?",
            "Caraway_v2",
        ),
        ("Fjord-17", "Fjord-17のリリースは？", "Fjord-170"),
    ] {
        let sentence = format!("Erledigt · {source} ist fertig.");
        let yes = checkpoint(
            &store,
            &template,
            "Entwicklung",
            "Noch ein Schritt.",
            &[&sentence],
        );
        checkpoint(
            &store,
            &template,
            "Andere Akte",
            "Erledigt.",
            &[&format!("{other} abgeschlossen.")],
        );
        let page = search
            .query(
                &store,
                &auth,
                json!({"question":question,"kind":"checkpoint"}),
            )
            .unwrap();
        assert_eq!(ids(&page), [yes], "{question}");
        assert_eq!(page["records"][0]["passage"]["text"], sentence);
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
        assert!(ids(&found(&search, &store, &auth, question, "literal")).is_empty());
    }
}

#[test]
fn invalid_compact_assets_preserve_the_ranked_results_and_hide_private_paths() {
    let (dir, store, auth, template) = fixture();
    let private = dir.path().join("private-broken-compact");
    std::fs::create_dir(&private).unwrap();
    std::fs::write(private.join("config.json"), [b' '; 767]).unwrap();
    let ordinary = NativeSearch::new(dir.path().join("none"));
    let compact = NativeSearch::new(dir.path().join("none")).with_compact_reader(private);
    let error = compact.verify_reader().unwrap_err();
    assert_eq!(error.code(), "MODEL_UNAVAILABLE");
    assert!(!error.to_string().contains("private-broken-compact"));
    checkpoint(
        &store,
        &template,
        "Cliff-27",
        "Erledigt.",
        &["Cliff-27 wurde geprüft."],
    );
    let query = "Cliff-27 的测试情况如何？";
    for mode in ["hybrid", "literal", "semantic"] {
        let page = found(&compact, &store, &auth, query, mode);
        let baseline = found(&ordinary, &store, &auth, query, mode);
        assert_eq!(page["records"], baseline["records"]);
        assert_eq!(
            page["search"]["answerEvidence"],
            baseline["search"]["answerEvidence"]
        );
        if mode != "hybrid" {
            assert!(page["search"].get("reader").is_none());
        }
        assert!(!page.to_string().contains("private-broken-compact"));
    }
}

#[test]
fn reader_opt_in_fails_closed_without_path_disclosure_or_changing_search_scope() {
    let (dir, store, auth, template) = fixture();
    let private = dir.path().join("private-invalid-reader");
    std::fs::create_dir_all(private.join("large")).unwrap();
    std::fs::write(private.join("large/config.json"), [b' '; 606]).unwrap();
    let ordinary = NativeSearch::new(dir.path().join("none"));
    let broken = NativeSearch::new(dir.path().join("none")).with_reader(private);
    let problem = broken.verify_reader().unwrap_err();
    assert_eq!(problem.code(), "MODEL_UNAVAILABLE");
    assert!(!problem.to_string().contains("private-invalid-reader"));
    checkpoint(
        &store,
        &template,
        "Cliff-27",
        "Erledigt.",
        &["Cliff-27 wurde geprüft."],
    );
    let q = "Cliff-27 的测试情况如何？";
    let page = found(&broken, &store, &auth, q, "hybrid");
    assert_eq!(page["search"]["reader"]["state"], "unavailable");
    assert_eq!(
        page["records"],
        found(&ordinary, &store, &auth, q, "hybrid")["records"]
    );
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    assert!(!page.to_string().contains("private-invalid-reader"));
    for mode in ["literal", "semantic"] {
        assert!(
            found(&broken, &store, &auth, q, mode)["search"]
                .get("reader")
                .is_none()
        );
    }
    assert!(
        found(&broken, &store, &auth, "Cliff-27", "hybrid")["search"]
            .get("reader")
            .is_none()
    );
}

fn reading_search(dir: &tempfile::TempDir) -> NativeSearch {
    NativeSearch::new(dir.path().join("missing-encoder")).with_reader(
        std::env::var_os("MOTHER_EVAL_READER_DIR")
            .expect("reader assets")
            .into(),
    )
}

#[test]
#[ignore = "requires the two pinned multilingual reader models"]
fn a_reader_verifies_a_translated_question_against_the_exact_completed_field() {
    let (dir, store, auth, template) = fixture();
    let search = reading_search(&dir);
    let summary = "All checks are green.";
    let step = "A.R.C.H. was deployed to the cedar-stable branch.";
    let other = checkpoint(
        &store,
        &template,
        "A.R.C.H. plans",
        summary,
        &["Gathered feedback."],
    );
    let right = checkpoint(
        &store,
        &template,
        "A.R.C.H. import",
        summary,
        &["Verified the artifact.", step],
    );
    let question = "A.R.C.H. 最终部署到哪个分支？";
    let page = search
        .query(
            &store,
            &auth,
            json!({"question":question,"kind":"checkpoint","limit":1}),
        )
        .unwrap();
    assert_eq!(
        page["search"]["answerEvidence"]["ids"],
        json!([right]),
        "{page}"
    );
    let proof = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(proof["source"], "completed");
    assert_eq!(proof["completedIndex"], 1);
    assert_eq!(proof["startByte"], 0);
    assert_eq!(proof["endByte"], step.len());
    assert_eq!(page["records"][0]["passage"]["text"], step);
    assert_eq!(page["records"][0]["passage"]["completedIndex"], 1);
    let key = &page["pagination"]["nextCursor"];
    let tail = search
        .query(
            &store,
            &auth,
            json!({"question":question,"kind":"checkpoint","limit":1,"cursor":key}),
        )
        .unwrap();
    assert_eq!(ids(&tail), [other]);
    assert_eq!(tail["search"]["answerEvidence"]["ids"], json!([]));
    store.set_keepsake(&right, true).unwrap();
    let after = search
        .owner_query(&store, json!({"question":question,"memoryView":"working"}))
        .unwrap();
    assert_eq!(after["search"]["answerEvidence"]["ids"], json!([]));
}
#[test]
#[ignore = "requires the two pinned multilingual reader models"]
fn the_reader_checks_the_requested_detail_in_the_original_language() {
    let (dir, store, auth, template) = fixture();
    let search = reading_search(&dir);
    let prefix = "Source: Synthetic account 🪁\n\n";
    let sentence = "Nina a peint sa chambre en vert clair.";
    let right = write(
        &store,
        &auth,
        &template,
        "Des travaux",
        &format!("{prefix}{sentence}\n\n## Details\n- Day: Monday"),
    );
    write(
        &store,
        &auth,
        &template,
        "Le bureau",
        "Lina a peint sa chambre en vert clair.",
    );
    let question = "Nina的房间是什么颜色？";
    let page = search
        .query(&store, &auth, json!({"question":question}))
        .unwrap();
    assert_eq!(
        page["search"]["answerEvidence"]["ids"],
        json!([right]),
        "{page}"
    );
    let proof = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(proof["source"], "content");
    assert_eq!(proof["startByte"], prefix.len());
    assert_eq!(proof["endByte"], prefix.len() + sentence.len());
    let clipped = search
        .query(
            &store,
            &auth,
            json!({"question":question,"previewMaxChars":12}),
        )
        .unwrap();
    let citation = &clipped["records"][0]["passage"];
    assert_eq!(citation["source"], "content");
    assert_eq!(citation["startByte"], prefix.len());
    assert_eq!(citation["endByte"], prefix.len() + sentence.len());
    assert_eq!(citation["text"], "Nina a peint");
    assert_eq!(citation["truncated"], true);
    let wrong = search
        .query(&store, &auth, json!({"question":"Nina的房间有几扇窗户？"}))
        .unwrap();
    assert_eq!(wrong["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn a_shared_subject_and_topic_or_another_persons_answer_do_not_prove_the_claim() {
    let fixtures = [
        (
            "Nora ở khách sạn nào ở Hội An?",
            "Nora pasó por delante del Hotel Linterna cuando salió a caminar por Hội An.",
        ),
        (
            "Comment s'appelle le chien de Naïs ?",
            "Naïs voulait appeler son futur chien Tilo.",
        ),
        (
            "Di manakah Nurin mengambil pas untuk pesta itu?",
            "Nurin belum mengambil pasnya. Amir mengambil pasnya di pintu utara.",
        ),
        (
            "What is Runa's dog called?",
            "Runa is planning to get a dog.",
        ),
        (
            "¿Cómo se llama el gato de Indira?",
            "Indira prepara la casa para la llegada de su gato.",
        ),
    ];
    for (q, body) in fixtures {
        let (dir, store, auth, template) = fixture();
        let search = NativeSearch::new(dir.path().join("no-assets"));
        write(&store, &auth, &template, "A note from the week", body);
        let page = search.query(&store, &auth, json!({"question":q})).unwrap();
        assert_eq!(
            page["search"]["answerEvidence"]["ids"],
            json!([]),
            "{q}: {}",
            page["records"][0]["recallReason"]
        );
    }
}

#[test]
#[ignore = "requires the pinned offline reader and E5 assets"]
fn the_reader_must_not_turn_a_distractor_or_a_proposal_into_a_fact() {
    let assets = std::env::var_os("MOTHER_EVAL_MODEL_DIR").expect("E5 assets");
    let search = NativeSearch::with_model(
        assets.into(),
        mother::garden::v1_search::LocalModel::MultilingualE5,
    )
    .with_reader(
        std::env::var_os("MOTHER_EVAL_READER_DIR")
            .expect("reader assets")
            .into(),
    );
    search.verify_reader().unwrap();
    for (q, body, work) in [
        (
            "นทีเจอเพื่อนที่ไหน",
            "Natasha met a friend by the fountain.",
            false,
        ),
        ("米娜的猫叫什么名字？", "Mira's cat is called Cider.", false),
        (
            "Siapa nama kucing Melina?",
            "Melina adopted a dog and named it Ginger.",
            false,
        ),
        (
            "¿Cuándo se terminó la migración de Kepler?",
            "The Kepler migration was due on March 9.",
            true,
        ),
        (
            "For Zephyr, how many checks passed?",
            "Zephyr 今天开始测试。测试计划包含三十七项。",
            true,
        ),
        (
            "Comment s'appelle le chien de Naïs ?",
            "Naïs voulait appeler son futur chien Tilo.",
            false,
        ),
        (
            "Di manakah Nurin mengambil pas untuk pesta itu?",
            "Nurin belum mengambil pasnya. Amir mengambil pasnya di pintu utara.",
            false,
        ),
        (
            "Nina的房间是什么颜色？",
            "Lina a peint sa chambre en vert clair.",
            false,
        ),
        (
            "What is Jun's bike called?",
            "Jun has not chosen a bike name. Marta calls hers Swift.",
            false,
        ),
        (
            "Cobalt 的升级最终部署到了哪个分支？",
            "Cobalt was deployed on firethorn. That was incorrect.",
            true,
        ),
        (
            "Themis 那批数据有多少行？",
            "Themis had 87,000 bytes in the final batch.",
            true,
        ),
        (
            "Kestrel 的備份存在哪一個城市？",
            "La sauvegarde de Kestrel a été réalisée par une équipe basée à Oslo.",
            true,
        ),
        (
            "What was the title of Camila’s exhibition?",
            "Camila visitou uma exposição chamada Jardins de Vidro.",
            false,
        ),
        (
            "Cô giáo của Yara đã tặng cuốn sách nào?",
            "Yara gave her teacher a book called Moonlight.",
            false,
        ),
    ] {
        let (_dir, store, auth, template) = fixture();
        if work {
            checkpoint(
                &store,
                &template,
                "Recent progress",
                "Notes from the meeting.",
                &[body],
            );
        } else {
            write(&store, &auth, &template, "From yesterday", body);
        }
        let a = search
            .query(
                &store,
                &auth,
                json!({"question":q,"kind":if work{"checkpoint"}else{"memory"}}),
            )
            .unwrap();
        assert_eq!(
            a["search"]["answerEvidence"]["ids"],
            json!([]),
            "{q}: {}",
            a["records"][0]["recallReason"]
        );
    }
}

#[test]
fn selected_work_searches_the_projection_without_turning_a_code_into_an_answer() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let save = |space: &str, original: &str| {
        let raw = json!({"format":"mother.selected-conversation.v1","capturedAt":"2026-02-02T00:00:00Z","memorySpace":space,
       "originals":[{"speaker":"user","text":original}],"summary":{"author":"Editor","text":"A Zeolite-87 rumour."}});
        write(&store, &auth, &template, "Today's notes", &raw.to_string())
    };
    let handoff = save("working", "Les essais de Cascade-52 ont réussi.");
    save("episode", "I celebrated after Cascade-52 passed.");
    let q = "Cascade-52のリリースはいつですか？";
    for page in [
        search
            .query(&store, &auth, json!({"question":q,"space":"working"}))
            .unwrap(),
        search
            .owner_query(&store, json!({"question":q,"memoryView":"working"}))
            .unwrap(),
    ] {
        assert_eq!(ids(&page), std::slice::from_ref(&handoff));
        assert_eq!(page["records"][0]["leadOnly"], "working_context");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
        assert!(
            !page["records"][0]["excerpt"]
                .as_str()
                .unwrap()
                .contains("capturedAt")
        );
    }
    let meta = search
        .owner_query(
            &store,
            json!({"question":"Zeolite-87的部署呢？","memoryView":"working"}),
        )
        .unwrap();
    assert_eq!(meta["search"]["answerEvidence"]["ids"], json!([]), "{meta}");
    let internal = search
        .owner_query(
            &store,
            json!({"question":"capturedAtの設定は？","memoryView":"working"}),
        )
        .unwrap();
    assert!(ids(&internal).is_empty(), "{internal}");
}

#[test]
fn completed_prose_does_not_require_capital_letters_a_code_or_a_change_of_script() {
    for (q, text) in [
        (
            "أين حُفظ تقرير الميزانية؟",
            "حُفظ تقرير الميزانية في المجلد المشترك.",
        ),
        (
            "איפה שמרנו את דוח הניסוי?",
            "את דוח הניסוי שמרנו בכונן המשותף.",
        ),
        (
            "परीक्षण रिपोर्ट कहाँ रखी गई?",
            "परीक्षण रिपोर्ट साझा फ़ोल्डर में रखी गई।",
        ),
        (
            "新しい設計図の保存先はどこですか？",
            "設計図の保存先を共有フォルダーに変更しました。",
        ),
        (
            "备份文件的存储位置在哪里？",
            "备份文件的存储位置已经改为共享目录。",
        ),
        (
            "di mana laporan ujian disimpan?",
            "laporan ujian disimpan dalam folder bersama.",
        ),
        (
            "где сохранён отчёт проверки?",
            "отчёт проверки сохранён в общем каталоге.",
        ),
    ] {
        let (dir, store, auth, template) = fixture();
        let search = NativeSearch::new(dir.path().join("absent"));
        let id = checkpoint(
            &store,
            &template,
            "Process",
            "A short handoff.",
            &["Logged in.", text],
        );
        let page = search
            .query(&store, &auth, json!({"question":q,"kind":"checkpoint"}))
            .unwrap();
        assert_eq!(ids(&page), [id], "{q}");
        assert_eq!(page["records"][0]["passage"]["text"], text, "{q}");
        assert_eq!(page["records"][0]["leadOnly"], "completed_terms");
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]), "{q}");
    }
}

#[test]
fn different_steps_do_not_supply_half_a_match_each() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    checkpoint(
        &store,
        &template,
        "Diary",
        "Weekly summary.",
        &["laporan harian", "jadual ujian"],
    );
    let page = search
        .query(
            &store,
            &auth,
            json!({"question":"di mana laporan ujian?","kind":"checkpoint"}),
        )
        .unwrap();
    assert!(ids(&page).is_empty(), "{page}");
}

#[test]
fn a_missing_reader_preserves_keyword_questions_and_preview_limits() {
    let (dir, store, auth, template) = fixture();
    let plain = NativeSearch::new(dir.path().join("none"));
    let missing = NativeSearch::new(dir.path().join("none")).with_reader(dir.path().join("bad"));
    checkpoint(
        &store,
        &template,
        "Launch",
        "Archived.",
        &["Arcadia-39 reached production."],
    );
    for q in [
        "Arcadia-39 的工作",
        "Arcadia-39 の作業は？",
        "Arcadia-39 ما نتيجة العمل؟",
    ] {
        let args = json!({"question":q,"kind":"checkpoint","previewMaxChars":0});
        let a = plain.query(&store, &auth, args.clone()).unwrap();
        let b = missing.query(&store, &auth, args).unwrap();
        assert_eq!(a["records"], b["records"], "{q}");
        assert_eq!(a["search"]["answerEvidence"], b["search"]["answerEvidence"]);
        assert_eq!(b["search"]["reader"]["state"], "unavailable");
        assert_eq!(a["records"][0]["excerpt"], "");
        assert!(b["records"][0].get("passage").is_none());
    }
}

#[test]
#[ignore = "requires pinned offline reader assets"]
fn two_competing_citations_are_ambiguous_and_restricted_search_sees_only_its_grant() {
    let (dir, store, auth, template) = fixture();
    let search = reading_search(&dir);
    let text = "A.R.C.H. was deployed to the cedar-stable branch.";
    let left = checkpoint(&store, &template, "Import", "We signed it.", &[text]);
    let right = checkpoint(&store, &template, "Export", "It was signed.", &[text]);
    let args = json!({"question":"A.R.C.H. 最终部署到哪个分支？","kind":"checkpoint"});
    let both = search.query(&store, &auth, args.clone()).unwrap();
    assert_eq!(both["search"]["reader"]["state"], "ambiguous");
    assert_eq!(both["search"]["answerEvidence"]["ids"], json!([]));
    let shared = store
        .v1_grant(
            "reviewer",
            &["read".into()],
            &ClientAccess {
                mode: mother::access::AccessMode::Shared,
                subject: Some("single".into()),
                records: vec![left.clone()],
            },
            None,
        )
        .unwrap();
    let visible = search.query(&store, &shared, args).unwrap();
    assert_eq!(visible["search"]["answerEvidence"]["ids"], json!([left]));
    assert!(!visible.to_string().contains(&right));
}

#[test]
fn a_focused_ticket_number_cannot_supply_a_quantity_or_a_unit() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("missing"));
    let job = checkpoint(
        &store,
        &template,
        "Aster-18 translation",
        "Handoff for the team.",
        &["The 93 words in the Aster-18 sample have been translated."],
    );
    let q = "Wie viele Seiten wurden für Aster-18 übersetzt?";
    let page = search
        .query(&store, &auth, json!({"question":q,"kind":"checkpoint"}))
        .unwrap();
    assert_eq!(ids(&page), [job]);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(page["records"][0]["leadOnly"], "working_context");
}

#[test]
#[ignore = "requires the pinned offline reader assets"]
fn a_work_step_with_multiple_statements_requires_review_before_quoting_one() {
    let (dir, store, auth, template) = fixture();
    let search = reading_search(&dir);
    let detail =
        "Veloce 업데이트 준비에만 여섯 시간이 걸렸습니다. 업데이트는 아직 시작하지 않았습니다.";
    let job = checkpoint(&store, &template, "Veloce 작업 기록", "Handoff.", &[detail]);
    let q = "Combien d’heures a duré la mise à jour de Veloce ?";
    let page = search
        .query(&store, &auth, json!({"question":q,"kind":"checkpoint"}))
        .unwrap();
    assert_eq!(ids(&page), [job]);
    assert_eq!(page["records"][0]["passage"]["text"], detail);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn a_heading_cannot_supply_the_only_detail_that_matches_a_question() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("no-assets"));
    let lead = write(
        &store,
        &auth,
        &template,
        "Días de mercado",
        "Julieta parked her bike at home and decided against visiting the market.",
    );
    let question = "¿Cómo llegó Julieta al mercado?";
    let page = search
        .query(&store, &auth, json!({"question":question}))
        .unwrap();
    assert_eq!(ids(&page), [lead]);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
#[ignore = "requires the pinned offline reader assets"]
fn a_reversal_of_the_participants_does_not_answer_the_same_question() {
    let dir = tempfile::tempdir().unwrap();
    let search = reading_search(&dir);
    for (detail, answers) in [
        ("Kai brewed tea for his grandmother.", true),
        ("Kai’s grandmother brewed tea for him.", false),
    ] {
        let (_storage, store, auth, mut template) = fixture();
        template["record"]["basis"] = json!("owner_statement");
        let id = write(&store, &auth, &template, "Pergunta da avó", detail);
        let question = "Kai は誰にお茶をいれましたか？";
        let page = search
            .query(&store, &auth, json!({"question":question}))
            .unwrap();
        let evidence = if answers { json!([id]) } else { json!([]) };
        assert_eq!(
            page["search"]["answerEvidence"]["ids"], evidence,
            "{detail}"
        );
    }
}

#[test]
fn an_unmatched_capitalized_word_does_not_disable_search_inside_steps() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let text = "Die internen Berichte wurden verschlüsselt archiviert.";
    let id = checkpoint(&store, &template, "Status", "Abschluss.", &[text]);
    let q = "Wo wurden die internen Unterlagen verschlüsselt archiviert?";
    let page = search
        .query(&store, &auth, json!({"question":q,"kind":"checkpoint"}))
        .unwrap();
    assert_eq!(ids(&page), [id]);
    assert_eq!(page["records"][0]["passage"]["text"], text);
    assert_eq!(page["records"][0]["leadOnly"], "completed_terms");
}
