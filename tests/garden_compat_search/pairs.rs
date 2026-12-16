//! Additional synthetic language contrasts. Each side gets its own private
//! store, so a good source cannot hide an unsupported selection in another.
use super::{working::checkpoint, *};

#[derive(Debug, Default)]
struct Counts {
    questions: usize,
    found: usize,
    supported: usize,
    false_positives: Vec<usize>,
}

fn exercise(search: &NativeSearch) -> [Counts; 2] {
    let mut totals = [Counts::default(), Counts::default()];
    for (row, line) in include_str!("multilingual_pairs.tsv").lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let [kind, question, yes, no] = fields.as_slice() else {
            panic!("Bad contrast on line {}", row + 1);
        };
        assert!(matches!(*kind, "memory" | "checkpoint"));
        assert_ne!(yes, no);
        let work = *kind == "checkpoint";
        let count = &mut totals[usize::from(work)];
        count.questions += 1;
        for (positive, text) in [(true, *yes), (false, *no)] {
            let (_dir, store, auth, mut template) = fixture();
            let id = if work {
                checkpoint(
                    &store,
                    &template,
                    "Recent progress",
                    "Handoff for the team.",
                    &[text],
                )
            } else {
                template["record"]["basis"] = json!("owner_statement");
                write(&store, &auth, &template, "From yesterday", text)
            };
            let page = search
                .query(&store, &auth, json!({"question": question, "kind":kind}))
                .unwrap();
            let evidence = page["search"]["answerEvidence"]["ids"].as_array().unwrap();
            if positive {
                count.found += usize::from(ids(&page).contains(&id));
                if !evidence.is_empty() {
                    assert_eq!(evidence, &[json!(id)]);
                    let proof = &page["records"][0]["recallReason"]["corroboration"];
                    if proof["kind"] == "extractive_passage" {
                        assert_eq!(proof["source"], if work { "completed" } else { "content" });
                        if work {
                            assert_eq!(proof["completedIndex"], 0);
                        }
                        let at = |key: &str| proof[key].as_u64().unwrap() as usize;
                        let sentence = &text[at("startByte")..at("endByte")];
                        let answer = &text[at("answerStartByte")..at("answerEndByte")];
                        assert!(!answer.trim().is_empty() && sentence.contains(answer));
                    }
                    count.supported += 1;
                }
            } else if !evidence.is_empty() {
                count.false_positives.push(row + 1);
            }
        }
    }
    eprintln!("personal {:?}; working {:?}", totals[0], totals[1]);
    for count in &totals {
        assert!(count.false_positives.is_empty(), "{count:?}");
    }
    totals
}

#[test]
fn translated_contrasts_without_assets() {
    let dir = tempfile::tempdir().unwrap();
    let [personal, work] = exercise(&NativeSearch::new(dir.path().join("absent")));
    assert_eq!((personal.questions, work.questions), (41, 40));
    assert!(work.found >= 30);
}

#[test]
#[ignore = "requires the pinned offline reader and E5 assets"]
fn translated_contrasts_with_assets() {
    let search = offline_reader();
    let [personal, work] = exercise(&search);
    for count in [personal, work] {
        assert!(count.found >= 35 && count.supported >= 10, "{count:?}");
    }
}

fn offline_reader() -> NativeSearch {
    let search = NativeSearch::with_model(
        std::env::var_os("MOTHER_EVAL_MODEL_DIR")
            .expect("E5 assets")
            .into(),
        mother::garden::v1_search::LocalModel::MultilingualE5,
    )
    .with_reader(
        std::env::var_os("MOTHER_EVAL_READER_DIR")
            .expect("reader assets")
            .into(),
    );
    search.verify_reader().unwrap();
    search
}

fn competition(search: &NativeSearch, index: bool) {
    let (_dir, store, auth, template) = fixture();
    let mut requests = Vec::new();
    for line in include_str!("multilingual_pairs.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let ["checkpoint", question, yes, no] = fields.as_slice() else {
            continue;
        };
        let id = checkpoint(
            &store,
            &template,
            "Recent progress",
            "Handoff for the team.",
            &[yes],
        );
        checkpoint(
            &store,
            &template,
            "Recent progress",
            "Handoff for the team.",
            &[no],
        );
        requests.push((*question, id));
    }
    if index {
        for _ in 0..=requests.len() * 2 {
            if search.index_next(&store).unwrap().is_none() {
                break;
            }
        }
    }
    let mut found = 0;
    let mut first = 0;
    let mut confirmed = 0;
    let mut wrong = vec![];
    for (question, id) in &requests {
        let page = search
            .query(
                &store,
                &auth,
                json!({"question":question,"kind":"checkpoint","limit":5}),
            )
            .unwrap();
        let candidates = ids(&page);
        found += usize::from(candidates.contains(id));
        first += usize::from(candidates.first() == Some(id));
        let evidence = page["search"]["answerEvidence"]["ids"].as_array().unwrap();
        confirmed += usize::from(evidence.contains(&json!(id)));
        if evidence.iter().any(|value| value != id) {
            wrong.push(*question);
        }
    }
    eprintln!(
        "Across 80 handoffs: {found}/40 found, {first} first, {confirmed} supported, {} with incorrect support",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(requests.len(), 40);
    assert!(found >= 35);
    if index {
        assert!(first >= 20 && confirmed >= 10);
    }
}

#[test]
fn working_handoffs_compete_without_assets() {
    let dir = tempfile::tempdir().unwrap();
    competition(&NativeSearch::new(dir.path().join("absent")), false);
}

#[test]
#[ignore = "requires the pinned offline reader and E5 assets"]
fn working_handoffs_compete_with_assets() {
    let search = offline_reader();
    competition(&search, true);
}

#[test]
#[ignore = "requires the pinned offline reader and E5 assets"]
fn semantic_handoffs_compete_across_scripts_without_a_shared_project_name() {
    let search = offline_reader();
    for (question, matching, distractor) in [
        (
            "면접은 언제 끝났나요?",
            "The interview finished at half past four.",
            "The interview started at half past four.",
        ),
        (
            "أين أجرينا اختبارات المياه؟",
            "Die Wassertests fanden im Schullabor statt.",
            "Im Schullabor lag die Anleitung für die Wassertests.",
        ),
    ] {
        let (_dir, store, auth, template) = fixture();
        let right = checkpoint(
            &store,
            &template,
            "Notes",
            "Progress.",
            &["Filed.", matching],
        );
        checkpoint(&store, &template, "Notes", "Progress.", &[distractor]);
        let page = search
            .query(
                &store,
                &auth,
                json!({"question":question,"kind":"checkpoint"}),
            )
            .unwrap();
        assert_eq!(page["search"]["reader"]["rankedSteps"], 2, "{page}");
        let first = &page["records"][0];
        assert_eq!(first["id"], right);
        assert_eq!(first["leadOnly"], "meaning_only");
        assert_eq!(first["passage"]["completedIndex"], 1);
        assert_eq!(first["passage"]["text"], matching);
        assert_eq!(first["recallReason"]["readerStep"], 1);
        assert_eq!(first["passage"]["endByte"], matching.len());
        assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    }
}
