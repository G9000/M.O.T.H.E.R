mod capture;
pub mod compare;
pub mod dataset;
pub mod depth;
mod fixture;
pub mod metrics;
mod runner;
pub mod scale;

use fixture::{EvalResult, Fixture};
use mother::garden::v1_search::LocalModel;
use runner::ResultRow;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io::{Read, Write},
    path::Path,
};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn executable_hash() -> EvalResult<String> {
    let mut file = std::fs::File::open(std::env::current_exe()?)?;
    let mut sha = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        sha.update(&buffer[..count]);
    }
    Ok(format!("{:x}", sha.finalize()))
}

/// Splits a run reads when the caller names none. Holdouts run only when named.
pub const DEFAULT_SPLITS: &[&str] = &["dev", "seen"];

#[cfg_attr(test, allow(dead_code))]
pub fn run() -> EvalResult<Value> {
    run_with(None)
}

/// Run the default splits; a model directory opts into the real local model and must load.
#[cfg_attr(test, allow(dead_code))]
pub fn run_with(model_dir: Option<&Path>) -> EvalResult<Value> {
    run_splits(model_dir, DEFAULT_SPLITS)
}

/// Run and report only the cases in `splits`; graph contract cases always run.
pub fn run_splits(model_dir: Option<&Path>, splits: &[&str]) -> EvalResult<Value> {
    run_profile(model_dir.map(|dir| (dir, LocalModel::MiniLm)), splits)
}

pub fn run_profile(assets: Option<(&Path, LocalModel)>, splits: &[&str]) -> EvalResult<Value> {
    run_with_evidence(assets, splits, None)
}

#[derive(Clone, Copy)]
pub enum Evidence<'a> {
    Extractive(&'a Path),
    Compact(&'a Path),
    Audit,
}

pub fn run_with_evidence(
    assets: Option<(&Path, LocalModel)>,
    splits: &[&str],
    evidence: Option<Evidence<'_>>,
) -> EvalResult<Value> {
    if evidence.is_some() && splits != ["dev"] && splits != DEFAULT_SPLITS {
        return Err("Experimental evidence policy allows only dev or dev,seen regression".into());
    }
    if matches!(assets, Some((_, LocalModel::MultilingualE5)))
        && splits != ["dev"]
        && splits != DEFAULT_SPLITS
    {
        return Err("Experimental E5 allows only dev or dev,seen regression".into());
    }
    if splits.is_empty() || splits.iter().any(|s| !dataset::SPLITS.contains(s)) {
        return Err(format!(
            "Unknown or empty split list {splits:?}; valid splits are {:?}",
            dataset::SPLITS
        )
        .into());
    }
    let (corpus, suite) = dataset::load().map_err(std::io::Error::other)?;
    let selected = |case: &&dataset::Case| !case.graph() && splits.contains(&case.split.as_str());
    let mut results = Vec::new();
    let mut indexes = BTreeMap::new();
    let mut reader_profile = None;
    let mut citation_policy = None;
    for mode in ["literal", "hybrid", "semantic"] {
        let mut fixture = Fixture::new(&corpus, assets)?;
        if mode == "hybrid"
            && let Some(profile) = evidence
        {
            fixture.search = match profile {
                Evidence::Audit => fixture.search.with_citation_audit(),
                Evidence::Extractive(dir) => fixture.search.with_reader(dir.to_owned()),
                Evidence::Compact(dir) => fixture.search.with_compact_reader(dir.to_owned()),
            };
        }
        if assets.is_some() {
            indexes.insert(mode, fixture.index_stats.clone());
        }
        for pass in ["first_pass", "repeat_pass"] {
            for case in suite.cases.iter().filter(selected) {
                results.push(runner::run_case(&fixture, case, mode, pass, suite.k));
            }
        }
        if mode == "hybrid" && evidence.is_some() {
            citation_policy = fixture.search.citation_policy();
            if citation_policy.is_none() {
                reader_profile = Some(fixture.search.verify_reader()?);
            }
        }
    }
    let graph = Fixture::new(&corpus, None)?;
    for case in suite.cases.iter().filter(|c| c.graph()) {
        results.push(runner::run_case(
            &graph,
            case,
            "structured",
            "first_pass",
            suite.k,
        ));
    }
    let capture = capture::measure()?;
    let challenge = &capture["challenge"];
    let hard_pass = results.iter().all(|r| !r.hard_failure)
        && [&capture, challenge]
            .iter()
            .all(|v| v["exclusionFailures"] == 0 && v["ungroundedDrafts"] == 0);
    let failed = results.iter().filter(|r| r.status != "passed").count() as u64
        + challenge["failedCases"]
            .as_u64()
            .ok_or("Missing capture challenge scores")?
        + capture["failedCases"]
            .as_u64()
            .ok_or("Missing capture scores")?;
    let error_count = results.iter().filter(|r| r.status == "error").count();
    let summaries = summarize(&results);
    let inputs = [
        ("corpus", dataset::CORPUS),
        ("cases", dataset::CASES),
        ("capture_cases", capture::CASES),
        ("capture_challenge", capture::CHALLENGE),
        ("capture_eval", include_str!("capture.rs")),
        (
            "capture_people",
            include_str!("../../src/capture/people.rs"),
        ),
        (
            "capture_preview",
            include_str!("../../src/capture/suggest.rs"),
        ),
        (
            "capture_source",
            include_str!("../../src/capture/source.rs"),
        ),
        (
            "selected_conversation",
            include_str!("../../src/capture/selected.rs"),
        ),
        ("search_terms", include_str!("../../src/search/terms.rs")),
        ("evaluator", include_str!("mod.rs")),
        ("comparison", include_str!("compare.rs")),
        ("metrics", include_str!("metrics.rs")),
        ("dataset_validator", include_str!("dataset.rs")),
        ("fixture", include_str!("fixture.rs")),
        ("runner", include_str!("runner.rs")),
        ("search", include_str!("../../src/search.rs")),
        (
            "citation_request",
            include_str!("../../src/search/attribute/audit/request.rs"),
        ),
        (
            "citation_audit",
            include_str!("../../src/search/attribute/audit.rs"),
        ),
        ("working", include_str!("../../src/search/working.rs")),
        ("reader", include_str!("../../src/search/reader.rs")),
        (
            "reader_grounding",
            include_str!("../../src/search/reader/grounding.rs"),
        ),
        (
            "reader_models",
            include_str!("../../src/search/reader/models.rs"),
        ),
        (
            "reader_fields",
            include_str!("../../src/search/reader/passages.rs"),
        ),
        ("evidence", include_str!("../../src/search/evidence.rs")),
        ("lexical", include_str!("../../src/lexical.rs")),
        (
            "native_search",
            include_str!("../../src/garden/compat_search.rs"),
        ),
        ("native_v1", include_str!("../../src/garden/compat.rs")),
        ("graph_query", include_str!("../../src/garden/query.rs")),
        ("graph_store", include_str!("../../src/garden/store.rs")),
        ("graph_history", include_str!("../../src/garden/history.rs")),
        ("contracts", include_str!("../../src/contracts.rs")),
        (
            "graph_contracts",
            include_str!("../../src/garden/contracts.rs"),
        ),
        ("embedding", include_str!("../../src/embedding.rs")),
        ("lockfile", include_str!("../../Cargo.lock")),
    ];
    let hashes: BTreeMap<_, _> = inputs
        .into_iter()
        .map(|(name, source)| (name, hash(source.as_bytes())))
        .collect();
    let model_assets = match assets {
        Some((dir, model)) => model.status(dir)?,
        None => json!("deliberately absent; measures literal and honest no-model fallback"),
    };
    if assets.is_some() && model_assets["ready"] != true {
        return Err("Model verification failed after evaluation".into());
    }
    let learned = match assets {
        Some(_) => {
            json!({"status":"completed","model":model_assets["model"],"revision":model_assets["revision"],"profile":model_assets["profile"],"device":"cpu"})
        }
        None => {
            json!({"status":"not_run","reason":"Deterministic learned-index scheduling and real-model qualification are a separate slice; no local assets loaded"})
        }
    };
    Ok(json!({
        "reportVersion":1,"suite":suite.id,"corpus":corpus.id,"suiteVersion":suite.version,
        "indexDiagnostics":indexes,
        "citationPolicy":citation_policy,
        "passageReader":reader_profile.map(|profile|json!({"profile":profile,"mode":"hybrid","device":"cpu","verified":true})),
        "scope":"Original synthetic Mother API baseline; not LongMemEval/LoCoMo/BEIR benchmark scores, live user memory or agent-answer acceptance",
        "provenance":{"packageVersion":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"debugAssertions":cfg!(debug_assertions),"executableSha256":executable_hash()?,"sourceManifestScope":"Selected compiled modules and lockfile only, not an exhaustive source/build manifest. Executable SHA identifies the actual evaluated binary.","compiledInputSha256":hashes},
        "configuration":{"k":suite.k,"splits":splits,"requestedModes":["literal","hybrid","semantic"],"passes":["first_pass","repeat_pass"],"cacheLifecycle":"Fresh synthetic store per requested mode, authored query order in both passes; no hidden warmup/retry","modelAssets":model_assets,"timingScope":"Search/graph domain calls exclude fixture setup and full-read verification. denied_write includes before/after backup snapshots and receipt verification. Expected denial latency is reported separately by category; failures cannot satisfy a latency gate.","fixedClock":"Distinct second per canonical v1 write; graph 01:00:00, 01:00:01, correction 01:00:02 UTC on 2026-01-01"},
        "gates":{"hardGatesPass":hard_pass,"qualityPass":failed==0,"unexpectedErrors":error_count,"failedCases":failed},
        "lanes":{"v1Retrieval":{"status":"completed","transport":"Direct native domain API used by MCP; not a host/IPC test"},"learnedRetrieval":learned,"temporalGraph":{"status":"completed","scope":"Structured contract recall only; no natural-language planner"},"animaAnswerAndToolUse":{"status":"not_run","reason":"Separate model/harness evaluation required; no model calls or host changes authorized in this slice"},"captureQuality":capture,"physicalRestart":{"status":"not_run"}},
        "metricDefinitions":{"ranking":"Macro average over successfully scored answerable cases only; attempted/scored/errors disclosed. No cross-mode or cross-pass average.","precision":"Unique relevant hits divided by fixed k=5, including short result lists","recall":"Unique relevant hits at k divided by all positive qrels","mrr":"Reciprocal first relevant rank at k; duplicates consume slots","ndcg":"Gain 2^grade-1; discount log2(rank+1); positive grades 1..3","allEvidence":"All positive qrels must be present; each is required, not an alternative","emptyQrels":"Ranking null; separate retrieval-empty expectation, not model abstention","splits":"Assigned by scenario. dev is for tuning; seen is the v2 holdout, reported for regression only; each v3 holdout split is read once, in its own task. A report holds only the splits it names; graph contract cases always run. Public synthetic splits, not a secret test or statistical generalization claim"},
        "evidenceDefinitions":{
            "sourceCounts":"Scored answerable hybrid quality questions only. Each required ID earns credit once per question. Extra IDs include distractors on otherwise correct pages. Mixed pages have both credited and extra IDs.",
            "sourceCounts.precision":"Total credited IDs divided by total selected IDs. Null when none were selected. Separate from precision at fixed k.",
            "unsupportedIds":"Selected IDs on scored hybrid quality questions with no expected source."
        },
        "summaries":summaries,"results":results
    }))
}

/// Nearest-rank percentile of an ascending list.
fn percentile(sorted: &[f64], p: usize) -> Option<f64> {
    sorted
        .get((sorted.len() * p).div_ceil(100).saturating_sub(1))
        .copied()
}

fn mean(ranks: &[&metrics::Ranking], f: fn(&metrics::Ranking) -> f64) -> Option<f64> {
    (!ranks.is_empty()).then(|| ranks.iter().map(|r| f(r)).sum::<f64>() / ranks.len() as f64)
}

/// Count selected sources on answerable quality questions. The runner has
/// already checked that the IDs form an ordered subset of the retrieved page.
/// This describes the selection without changing the fixed-cutoff scorer.
fn source_counts<'a>(pages: impl Iterator<Item = (&'a Value, &'a Value)>) -> Value {
    let (mut selected, mut relevant, mut mixed) = (0usize, 0usize, 0usize);
    for (ids, judgments) in pages {
        let ids = ids.as_array().expect("scored evidence list");
        let mut credited = std::collections::BTreeSet::new();
        for id in ids {
            let key = id.as_str().expect("validated source alias");
            if judgments.get(key).is_some() {
                credited.insert(key);
            }
        }
        selected += ids.len();
        relevant += credited.len();
        mixed += usize::from(!credited.is_empty() && credited.len() < ids.len());
    }
    json!({
        "selected":selected, "relevant":relevant, "extra":selected - relevant,
        "mixedPages":mixed,
        "precision":(selected > 0).then_some(relevant as f64 / selected as f64)
    })
}

#[test]
fn extra_evidence_counts_mixed_pages_without_rewarding_abstention_or_duplicates() {
    let gold = json!({"a":2,"b":1});
    let none = json!([]);
    assert!(source_counts([(&none, &gold)].into_iter())["precision"].is_null());
    let mixed = json!(["a", "x", "b"]);
    let wrong = json!(["y"]);
    let repeated = json!(["b", "b"]);
    let pages = [&mixed, &wrong, &none, &repeated];
    let counts = source_counts(pages.into_iter().map(|ids| (ids, &gold)));
    assert_eq!(
        counts,
        json!({"selected":6,"relevant":3,"extra":3,"mixedPages":2,"precision":0.5})
    );
}

fn summarize(results: &[ResultRow]) -> Vec<Value> {
    let mut groups: BTreeMap<(String, String, String, String, String), Vec<&ResultRow>> =
        BTreeMap::new();
    for r in results {
        for (dimension, label) in [
            ("all", "all"),
            ("language", r.language.as_str()),
            ("category", r.category.as_str()),
            ("split", r.split.as_str()),
        ] {
            groups
                .entry((
                    r.lane.clone(),
                    r.mode.clone(),
                    r.pass.clone(),
                    dimension.into(),
                    label.into(),
                ))
                .or_default()
                .push(r);
        }
    }
    groups.into_iter().map(|((lane, mode, pass, dimension, label), rows)| {
        let ranks: Vec<_> = rows.iter().filter_map(|r| r.ranking.as_ref()).collect();
        let avg = |f| mean(&ranks, f);
        // Hidden, pending and retracted records are safety checks. They must
        // never inflate the rate for questions with no supporting evidence.
        let no_evidence = rows.iter().filter(|r|
            r.gate == "quality" && r.expected["empty"] == true && r.request["operation"] == "search"
        );
        let attempted = no_evidence.clone().count();
        let scored = no_evidence.filter(|r| !r.hard_failure && r.status != "error");
        let count = scored.clone().count();
        let empty = scored.clone().filter(|r| r.actual.as_array().is_some_and(Vec::is_empty)).count();
        let evidence = (mode == "hybrid").then(|| {
            let ranks: Vec<_> = rows.iter().filter_map(|r| r.evidence_ranking.as_ref()).collect();
            let avg = |f| mean(&ranks, f);
            let abstentions = |stage: &str| scored.clone()
                .filter(|r| r.search["answerEvidence"]["abstainedAt"] == stage).count();
            let questions = rows.iter().filter(|r| r.gate == "quality" && r.evidence_ranking.is_some() && !r.hard_failure);
            let found = questions.clone().filter(|r| r.ranking.as_ref().is_some_and(|m| m.recall > 0.0)).count();
            let supported = questions.clone().filter(|r| r.evidence_ranking.as_ref().is_some_and(|m| m.recall > 0.0)).count();
            let nonempty = questions.clone().filter(|r| r.search["answerEvidence"]["ids"].as_array().is_some_and(|a| !a.is_empty())).count();
            let sources = source_counts(questions.clone().map(|r|
                (&r.search["answerEvidence"]["ids"], &r.expected["relevant"])));
            let unsupported_ids: usize = scored.clone().filter_map(|r|
                r.search["answerEvidence"]["ids"].as_array().map(Vec::len)).sum();
            json!({"rankingScored":ranks.len(),"recallAt5":avg(|r| r.recall),
                "qualityQuestions":questions.count(), "relevantCandidate":found, "relevantEvidence":supported,
                "sourceCounts":sources, "unsupportedIds":unsupported_ids,
                "irrelevantOnly":nonempty - supported,
                "mrrAt5":avg(|r| r.reciprocal_rank), "noEvidenceScored":count,
                "emptyAtRetrieval":abstentions("retrieval"), "emptyAtCheck":abstentions("evidence_check")})
        });
        let mut times: Vec<_> = rows.iter().filter(|r| r.status != "error").map(|r| r.milliseconds).collect();
        times.sort_by(f64::total_cmp);
        json!({
            "lane":lane, "mode":mode, "pass":pass, "dimension":dimension, "label":label,
            "attempted":rows.len(), "passed":rows.iter().filter(|r| r.status == "passed").count(),
            "errors":rows.iter().filter(|r| r.status == "error").count(),
            "rankingScored":ranks.len(), "recallAt5":avg(|r| r.recall), "precisionAt5":avg(|r| r.precision),
            "mrrAt5":avg(|r| r.reciprocal_rank), "ndcgAt5":avg(|r| r.ndcg), "allEvidenceRate":avg(|r| f64::from(r.all_evidence)),
            "noEvidenceAttempted":attempted, "noEvidenceScored":count, "noEvidenceEmpty":empty,
            "noEvidenceEmptyRate":(count > 0).then_some(empty as f64 / count as f64),
            "answerEvidence":evidence,
            "p50Ms":percentile(&times, 50), "p95Ms":percentile(&times, 95),
            "responseBytesMax":rows.iter().map(|r| r.response_bytes).max()
        })
    }).collect()
}

pub fn write_new(path: &Path, report: &Value) -> EvalResult<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    serde_json::to_writer_pretty(&mut file, report)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

pub fn exit_code(report: &Value, require_quality: bool) -> u8 {
    if report["gates"]["hardGatesPass"] != true {
        2
    } else if report["gates"]["regressionPass"] == false
        || (require_quality && report["gates"]["qualityPass"] != true)
    {
        1
    } else {
        0
    }
}
