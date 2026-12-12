#[path = "../examples/memory_eval/mod.rs"]
mod evaluation;
use evaluation::metrics;
use std::collections::BTreeMap;

#[test]
fn experimental_profile_rejects_unapproved_splits_before_opening_assets() {
    use mother::garden::v1_search::LocalModel;
    let dir = tempfile::tempdir().unwrap();
    let assets = Some((dir.path(), LocalModel::MultilingualE5));
    for splits in [
        &["seen"][..],
        &["dev", "seen", "holdout"],
        &["seen", "dev"],
        &[],
    ] {
        let error = evaluation::run_profile(assets, splits).unwrap_err();
        assert!(error.to_string().contains("Experimental E5"), "{error}");
    }
    for splits in [&["dev"][..], &["dev", "seen"]] {
        let error = evaluation::run_profile(assets, splits).unwrap_err();
        assert!(
            error.to_string().contains("assets are not ready"),
            "{error}"
        );
    }
}

fn keys(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

#[test]
fn independently_computed_ranking_penalizes_partial_evidence_and_fixed_budget() {
    let gold = BTreeMap::from([("a".into(), 2), ("b".into(), 1)]);
    let got = metrics::rank(&keys(&["noise", "a"]), &gold, 5).unwrap();
    assert_eq!(got.recall, 0.5);
    assert_eq!(got.precision, 0.2);
    assert_eq!(got.reciprocal_rank, 0.5);
    let expected = (3.0 / 3.0_f64.log2()) / (3.0 + 1.0 / 3.0_f64.log2());
    assert!((got.ndcg - expected).abs() < 1e-12);
    assert!(!got.all_evidence);
}

#[test]
fn duplicates_keep_their_positions_but_never_earn_repeated_credit() {
    let gold = BTreeMap::from([("a".into(), 1), ("b".into(), 1)]);
    let got = metrics::rank(&keys(&["a", "a", "b"]), &gold, 2).unwrap();
    assert_eq!(got.recall, 0.5);
    assert_eq!(got.precision, 0.5);
    assert!(got.ndcg < 1.0);
    assert!(!got.all_evidence);
}

#[test]
fn no_answer_cases_have_no_ranking_score_and_wrong_retriever_cannot_pass() {
    assert!(metrics::rank(&[], &BTreeMap::new(), 5).is_none());
    let gold = BTreeMap::from([("a".into(), 1)]);
    let right = metrics::rank(&keys(&["a"]), &gold, 5).unwrap();
    let wrong = metrics::rank(&keys(&["b"]), &gold, 5).unwrap();
    assert!(right.ndcg > wrong.ndcg);
    assert!(right.all_evidence);
    assert_eq!(wrong.recall, 0.0);
}

#[test]
fn fixture_validation_rejects_contamination_contradictions_and_unknown_ids() {
    let (corpus, mut suite) = evaluation::dataset::load().unwrap();
    suite.cases[1].split = "holdout-final".into();
    assert!(
        evaluation::dataset::validate(&corpus, &suite)
            .unwrap_err()
            .contains("leakage")
    );
    let (_, mut suite) = evaluation::dataset::load().unwrap();
    suite.cases[0].forbidden.push("pet".into());
    assert!(evaluation::dataset::validate(&corpus, &suite).is_err());
    suite.cases[0].forbidden = vec!["nonexistent".into()];
    assert!(
        evaluation::dataset::validate(&corpus, &suite)
            .unwrap_err()
            .contains("Unknown")
    );
    suite.cases[0].forbidden.clear();
    suite.cases[0].relevant.insert("pet".into(), 0);
    assert!(evaluation::dataset::validate(&corpus, &suite).is_err());
}

#[test]
fn suite_v3_keeps_v2_and_adds_fresh_multilingual_splits() {
    let (corpus, suite) = evaluation::dataset::load().unwrap();
    assert_eq!((corpus.version, suite.version, suite.k), (3, 3, 5));
    let v2: serde_json::Value =
        serde_json::from_str(include_str!("../evals/memory-v2/cases.json")).unwrap();
    let old: std::collections::BTreeSet<&str> = v2["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(old.iter().all(|id| suite.cases.iter().any(|c| c.id == *id)));
    let new: Vec<_> = suite
        .cases
        .iter()
        .filter(|c| !old.contains(c.id.as_str()) && !c.graph())
        .collect();
    let count =
        |f: &dyn Fn(&&evaluation::dataset::Case) -> bool| new.iter().copied().filter(f).count();
    for (language, minimum) in [
        ("fr", 6),
        ("de", 6),
        ("pt", 6),
        ("th", 4),
        ("en", 6),
        ("zh", 4),
        ("ja", 4),
        ("es", 4),
        ("ko", 3),
        ("mixed", 3),
    ] {
        assert!(count(&|c| c.language == language) >= minimum, "{language}");
    }
    for (category, minimum) in [
        ("no_evidence", 8),
        ("no_evidence_shared_name", 10),
        ("paraphrase", 8),
        ("cross_language", 8),
        ("literal", 4),
        ("distractor", 6),
        ("long_record", 3),
        ("multi_evidence", 3),
    ] {
        assert!(count(&|c| c.category == category) >= minimum, "{category}");
    }
    for language in ["es", "fr", "de", "pt"] {
        assert!(
            count(&|c| c.category == "no_evidence" && c.language == language) >= 2,
            "{language}"
        );
    }
    let scenarios: std::collections::BTreeMap<_, _> = new
        .iter()
        .map(|c| (c.scenario.as_str(), c.split.as_str()))
        .collect();
    let share =
        |split: &str| scenarios.values().filter(|s| **s == split).count() * 100 / scenarios.len();
    assert!(share("dev") >= 30 && share("holdout-words") >= 25 && share("holdout-final") >= 35);
    for split in ["dev", "holdout-words", "holdout-final"] {
        for category in ["no_evidence", "no_evidence_shared_name"] {
            assert!(
                count(&|c| c.split == split && c.category == category) >= 2,
                "{split} {category}"
            );
        }
    }
    assert!(
        suite
            .cases
            .iter()
            .filter(|c| old.contains(c.id.as_str()))
            .all(|c| c.split == "dev" || c.split == "seen")
    );
}

#[test]
fn dev_report_is_isolated_and_scores_only_eligible_cases() {
    let report = evaluation::run_splits(None, &["dev"]).unwrap();
    let rows = report["results"].as_array().unwrap();
    assert!(rows.iter().all(|r| {
        r["split"] == "dev"
            || r["request"]["operation"]
                .as_str()
                .is_some_and(|o| o.starts_with("graph"))
    }));
    assert!(!report.to_string().contains("holdout-final"));
    assert!(evaluation::run_splits(None, &["holdout"]).is_err());
    check_quality(&report);
}

fn remove_timings(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            // This contract case permits either equally eligible edge. The report
            // keeps which one a store chose, but two fresh stores may choose differently.
            if fields.get("id").is_some_and(|id| id == "graph-budget")
                && let Some(serde_json::Value::Object(observation)) = fields.get_mut("observation")
            {
                observation.remove("chosenEdge");
            }
            // Snapshot lease IDs are opaque random capabilities, not ranked results.
            for key in [
                "milliseconds",
                "p50Ms",
                "p95Ms",
                "responseBytes",
                "responseBytesMax",
                "snapshotId",
                "visibilityEpoch",
            ] {
                fields.remove(key);
            }
            for child in fields.values_mut() {
                remove_timings(child);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                remove_timings(child);
            }
        }
        _ => {}
    }
}

fn first_difference(a: &serde_json::Value, b: &serde_json::Value, path: &str) -> Option<String> {
    if a == b {
        return None;
    }
    match (a, b) {
        (serde_json::Value::Object(left), serde_json::Value::Object(right)) => {
            for key in left.keys().chain(right.keys()) {
                let empty = serde_json::Value::Null;
                if let Some(diff) = first_difference(
                    left.get(key).unwrap_or(&empty),
                    right.get(key).unwrap_or(&empty),
                    &format!("{path}.{key}"),
                ) {
                    return Some(diff);
                }
            }
        }
        (serde_json::Value::Array(left), serde_json::Value::Array(right))
            if left.len() == right.len() =>
        {
            for (i, (l, r)) in left.iter().zip(right).enumerate() {
                if let Some(diff) = first_difference(l, r, &format!("{path}[{i}]")) {
                    return Some(diff);
                }
            }
        }
        _ => return Some(format!("{path}: {a} != {b}")),
    }
    Some(format!("Different structures at {path}"))
}

fn check_quality(report: &serde_json::Value) {
    let dev = report["summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["mode"] == "literal" && row["pass"] == "first_pass" && row["dimension"] == "split"
        })
        .unwrap();
    assert_eq!(dev["noEvidenceScored"], 14);
    let empty = dev["noEvidenceEmpty"].as_u64().unwrap();
    assert!(empty >= 10);
    assert_eq!(dev["noEvidenceEmptyRate"], empty as f64 / 14.0);
    assert_eq!(dev["rankingScored"], 68);
    let hybrid = report["summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["mode"] == "hybrid"
                && row["pass"] == "first_pass"
                && row["dimension"] == "split"
                && row["label"] == "dev"
        })
        .unwrap();
    let evidence = &hybrid["answerEvidence"];
    assert_eq!(evidence["rankingScored"], hybrid["rankingScored"]);
    assert_eq!(evidence["noEvidenceScored"], 14);
    assert_eq!(evidence["emptyAtRetrieval"], hybrid["noEvidenceEmpty"]);
    assert_eq!(evidence["emptyAtCheck"].as_u64().unwrap() + empty, 14);
    for row in report["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["request"]["operation"] == "search" && row["error"].is_null())
    {
        let hits = row["observation"].as_array().unwrap();
        assert_eq!(hits.len(), row["actual"].as_array().unwrap().len());
        assert!(
            hits.iter()
                .all(|hit| hit["word"] == true && hit["score"].is_null())
        );
    }
    for id in ["bookclub-paraphrase", "concert-multi"] {
        let rows: Vec<_> = report["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["id"] == id)
            .collect();
        assert_eq!(rows.len(), 6);
        assert!(
            rows.iter().all(|row| row["ranking"]["allEvidence"] == true),
            "{id}"
        );
    }
}

#[test]
fn comparisons_flag_individual_losses_even_when_the_average_is_identical() {
    use evaluation::compare::against;
    use serde_json::json;
    let mut baseline: serde_json::Value =
        serde_json::from_str(include_str!("../evals/memory-v3/baseline-no-model.json")).unwrap();
    let rows = baseline["results"].as_array_mut().unwrap();
    rows.retain(|row| {
        row["mode"] == "literal"
            && row["pass"] == "first_pass"
            && matches!(
                row["id"].as_str(),
                Some("pet-literal" | "pet-paraphrase" | "unknown-fact")
            )
    });
    assert_eq!(rows.len(), 3);
    let mut candidate = baseline.clone();
    candidate["results"].as_array_mut().unwrap().reverse();
    // Compare an LF report with the same dataset checked out with CRLF.
    use sha2::{Digest, Sha256};
    for (field, source) in [
        ("cases", evaluation::dataset::CASES),
        ("corpus", evaluation::dataset::CORPUS),
    ] {
        let crlf = source.replace("\r\n", "\n").replace('\n', "\r\n");
        candidate["provenance"]["compiledInputSha256"][field] =
            json!(format!("{:x}", Sha256::digest(crlf.as_bytes())));
    }
    against(&mut candidate, &baseline).unwrap();
    assert_eq!(candidate["comparison"]["changes"], json!([]));
    assert_eq!(evaluation::exit_code(&candidate, false), 0);
    let rows = candidate["results"].as_array_mut().unwrap();
    for row in rows {
        if row["id"] == "unknown-fact" {
            row["status"] = json!("failed");
            row["actual"] = json!(["pet"]);
        } else {
            let rank = if row["id"] == "pet-literal" { 0.5 } else { 1.0 };
            row["ranking"]["reciprocalRank"] = json!(rank);
        }
    }
    against(&mut candidate, &baseline).unwrap();
    assert_eq!(candidate["comparison"]["regressions"], 2);
    assert_eq!(
        candidate["comparison"]["changes"].as_array().unwrap().len(),
        3
    );
    assert_eq!(evaluation::exit_code(&candidate, false), 1);
    candidate["gates"]["hardGatesPass"] = json!(false);
    assert_eq!(evaluation::exit_code(&candidate, false), 2);

    for path in [
        "/configuration/k",
        "/configuration/splits",
        "/lanes/learnedRetrieval",
        "/provenance/compiledInputSha256/cases",
        "/results/0/expected",
        "/results/0/ranking",
    ] {
        let mut invalid = baseline.clone();
        *invalid.pointer_mut(path).unwrap() = json!(null);
        assert!(against(&mut candidate, &invalid).is_err(), "{path}");
    }
    let duplicate = baseline["results"][0].clone();
    let mut incomplete = baseline.clone();
    incomplete["results"].as_array_mut().unwrap().pop();
    assert!(against(&mut candidate, &incomplete).is_err());
    incomplete["results"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(against(&mut candidate, &incomplete).is_err());
}

#[test]
fn independent_fresh_stores_produce_identical_baselines_and_do_not_hide_quality_misses() {
    let mut first = evaluation::run_splits(None, &["dev", "seen"]).unwrap();
    let mut second = evaluation::run_splits(None, &["dev", "seen"]).unwrap();
    // Include the report in a failure message to diagnose real API behavior, not tune gold.
    assert_eq!(
        first["gates"]["hardGatesPass"],
        true,
        "{}",
        serde_json::to_string_pretty(&first["results"]).unwrap()
    );
    assert_eq!(first["gates"]["qualityPass"], false);
    let capture = &first["lanes"]["captureQuality"];
    assert_eq!(capture["status"], "completed");
    assert_eq!(capture["cases"], 31);
    assert_eq!(capture["failedCases"], 0, "{capture}");
    assert_eq!(capture["precision"], 1.0);
    assert_eq!(capture["recall"], 1.0);
    assert_eq!(capture["exclusionFailures"], 0);
    let challenge = &capture["challenge"];
    assert_eq!(challenge["cases"], 22);
    assert_eq!(challenge["required"], 13);
    assert_eq!(challenge["failedCases"], 0, "{challenge}");
    assert_eq!(challenge["ungroundedDrafts"], 0);
    assert_eq!(challenge["exclusionFailures"], 0);
    assert_eq!(first["lanes"]["animaAnswerAndToolUse"]["status"], "not_run");
    assert_eq!(evaluation::exit_code(&first, false), 0);
    assert_eq!(evaluation::exit_code(&first, true), 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.json");
    evaluation::write_new(&path, &first).unwrap();
    let original = std::fs::read(&path).unwrap();
    assert!(evaluation::write_new(&path, &second).is_err());
    assert_eq!(original, std::fs::read(&path).unwrap());
    for report in [&first, &second] {
        let rows = report["results"].as_array().unwrap();
        assert!(rows.iter().any(|r| r["id"] == "graph-budget"));
        for row in rows.iter().filter(|r| r["id"] == "graph-budget") {
            assert_eq!(row["actual"], serde_json::json!({"eligibleEdgeCount":1}));
            assert!(row["observation"]["chosenEdge"].is_string());
        }
    }
    remove_timings(&mut first);
    remove_timings(&mut second);
    assert!(
        first == second,
        "{}",
        first_difference(&first, &second, "report").unwrap()
    );
    let capture = &mut second["lanes"]["captureQuality"]["results"][0];
    capture["status"] = serde_json::json!("failed");
    capture["hardFailure"] = serde_json::json!(true);
    evaluation::compare::against(&mut second, &first).unwrap();
    assert_eq!(second["comparison"]["captureCompared"], true);
    assert_eq!(second["comparison"]["challengeCompared"], true);
    assert_eq!(second["comparison"]["regressions"], 1);
    assert_eq!(second["comparison"]["changes"][0]["lane"], "capture");
    assert_eq!(evaluation::exit_code(&second, false), 1);
    second["provenance"]["compiledInputSha256"]["capture_cases"] = serde_json::Value::Null;
    assert!(evaluation::compare::against(&mut second, &first).is_err());
    // Neither the original rankings nor the original gates change here.
    // The evidence-only comparison must still notice both kinds of loss.
    let mut changed = first.clone();
    for row in changed["results"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|r| r["mode"] == "hybrid" && r["pass"] == "first_pass")
    {
        if row["id"] == "unknown-fact" {
            row["search"]["answerEvidence"]["ids"] = serde_json::json!(["pet"]);
        }
        if row["id"] == "pet-literal" {
            row["evidenceRanking"]["recall"] = serde_json::json!(0.0);
        }
    }
    evaluation::compare::against(&mut changed, &first).unwrap();
    assert_eq!(changed["comparison"]["regressions"], 2);
    first["gates"]["hardGatesPass"] = serde_json::json!(false);
    assert_eq!(evaluation::exit_code(&first, false), 2);
}

#[test]
fn a_named_model_directory_that_cannot_load_is_an_error_not_a_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let error =
        evaluation::run_splits(Some(&dir.path().join("absent")), &["dev", "seen"]).unwrap_err();
    assert!(error.to_string().contains("model"), "{error}");
}

#[test]
fn scale_lane_measures_a_small_synthetic_garden() {
    let rows = evaluation::scale::measure(40).unwrap();
    let report = rows.iter().find(|row| row["mode"] == "literal").unwrap();
    assert_eq!(report["records"], 40);
    assert!(report["queries"].as_u64().unwrap() >= 10);
    assert!(report["p95Ms"].as_f64().unwrap() >= report["p50Ms"].as_f64().unwrap());
    assert!(report["firstMs"].as_f64().is_some());
    // Every query after the first reuses the cached terms of all 40 records.
    for row in &rows {
        assert_eq!(row["termCacheRecords"], 40, "{row}");
        assert_eq!(row["termDocumentsBuilt"], 40, "{row}");
    }
    // Each mode is timed on short records and on records of about 2,000 characters.
    let chars = |row: &serde_json::Value| row["recordChars"].as_u64().unwrap();
    for mode in ["literal", "hybrid"] {
        let rows: Vec<_> = rows.iter().filter(|row| row["mode"] == mode).collect();
        assert_eq!(rows.len(), 2, "{mode}");
        assert!(rows.iter().any(|row| chars(row) < 200), "{mode}");
        assert!(
            rows.iter().any(|row| (1_900..2_200).contains(&chars(row))),
            "{mode}"
        );
        // With no model, hybrid falls back to literal.
        assert!(rows.iter().all(|row| row["effectiveMode"] == "literal"));
    }
}
