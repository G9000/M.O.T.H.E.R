//! Offline diagnostic only. Run with
//! `cargo run --release --locked --example memory_eval -- --candidate-depth`.
//! Set MOTHER_EVAL_MODEL_DIR to verified local assets to include learned retrieval.
use super::{
    dataset::{self, Request},
    fixture::{EvalResult, Fixture},
    runner::search_page,
};
use mother::garden::v1_search::LocalModel;
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

const MAX_DEPTH: usize = 50;

/// The owner's fixture knows every alias, including ones unavailable to this
/// principal. Verify each page against the requesting client's own full read.
fn verified_hit(f: &Fixture, principal: &str, record: &Value) -> EvalResult<String> {
    let id = record["id"].as_str().ok_or("Missing ID")?;
    let alias = f.alias(id).ok_or("Unknown ID")?;
    let full = f
        .store
        .v1_call(f.auth(principal), "mother_get_record", json!({"id":id}))?;
    if full["status"] != "active"
        || record["revision"] != full["revision"]
        || f.canonical.get(&alias) != Some(&full)
    {
        return Err("Inactive or inconsistent search hit".into());
    }
    Ok(alias)
}

/// Follow one ranking without knowing which records are required. A terminal
/// page can still have a cursor and a nonzero omitted count for earlier pages.
fn ranked(f: &Fixture, input: &Request, mode: &str) -> EvalResult<(Vec<String>, usize)> {
    let mut ids = Vec::new();
    let mut total = None;
    let mut cursor: Option<String> = None;
    loop {
        let value = search_page(f, input, mode, cursor.as_deref())?;
        let meta = &value["search"];
        let learned = f.model.is_some() && mode != "literal";
        if meta["requestedMode"] != mode
            || meta["effectiveMode"] != if learned { mode } else { "literal" }
            || meta["semanticUsed"] != learned
            || (learned
                && f.model.is_some_and(|model| {
                    meta["model"] != model.id() || meta["profile"] != model.profile().profile
                }))
            || (f.model.is_none() && mode != "literal" && meta["reason"] != "model_unavailable")
        {
            return Err(format!("Unexpected search mode or fallback: {}", meta["reason"]).into());
        }
        let records = value["records"].as_array().ok_or("Missing records")?;
        let page = &value["pagination"];
        let count = usize::try_from(page["matchingRecords"].as_u64().ok_or("Missing total")?)?;
        let end = ids.len() + records.len();
        if total.is_some_and(|prior| count != prior)
            || page["order"] != "ranked"
            || page["offset"] != ids.len()
            || page["returnedRecords"] != records.len()
            || records.len() != count.saturating_sub(ids.len()).min(5)
            || page["remainingAfterPage"] != count.saturating_sub(end)
            || page["hasMore"] != (end < count)
        {
            return Err("Inconsistent search pagination".into());
        }
        for record in records {
            let alias = verified_hit(f, &input.principal, record)?;
            if ids.contains(&alias) {
                return Err("Duplicate search hit".into());
            }
            ids.push(alias);
        }
        if end == count || end == MAX_DEPTH {
            return Ok((ids, count));
        }
        total = Some(count);
        cursor = Some(
            page["nextCursor"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing search cursor")?
                .to_owned(),
        );
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Hits {
    questions_with_any: usize,
    questions_with_all: usize,
    targets_found: usize,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    attempted: usize,
    errors: usize,
    exhausted: usize,
    depth_limited: usize,
    targets_examined: usize,
    at: BTreeMap<usize, Hits>,
}

impl Summary {
    fn observe(&mut self, ranks: &BTreeMap<&str, Option<usize>>) {
        self.targets_examined += ranks.len();
        for k in [5, 20, MAX_DEPTH] {
            let count = ranks.values().flatten().filter(|&&rank| rank <= k).count();
            let hits = self.at.entry(k).or_default();
            hits.questions_with_any += usize::from(count > 0);
            hits.questions_with_all += usize::from(count == ranks.len());
            hits.targets_found += count;
        }
    }
}

pub fn run(assets: Option<(&Path, LocalModel)>, splits: &[String]) -> EvalResult<Value> {
    if !splits.is_empty() && splits != ["dev"] {
        return Err("--candidate-depth accepts only --splits dev".into());
    }
    let (corpus, suite) = dataset::load().map_err(std::io::Error::other)?;
    let mut traces = Vec::new();
    let mut summaries = Vec::new();
    let mut errors = 0;
    for mode in ["literal", "hybrid", "semantic"] {
        let f = Fixture::new(&corpus, assets)?;
        let mut groups: BTreeMap<&str, Summary> = BTreeMap::new();
        for case in suite.cases.iter().filter(|c| {
            c.split == "dev" && c.input().operation == "search" && !c.relevant.is_empty()
        }) {
            let summary = groups.entry(&case.gate).or_default();
            summary.attempted += 1;
            let mut row = json!({"id":case.id,"gate":case.gate,"category":case.category,
                "language":case.language,"mode":mode});
            match ranked(&f, &case.input(), mode) {
                Ok((ids, total)) => {
                    let ranks: BTreeMap<_, _> = case
                        .relevant
                        .keys()
                        .map(|target| {
                            (
                                target.as_str(),
                                ids.iter().position(|id| id == target).map(|i| i + 1),
                            )
                        })
                        .collect();
                    summary.observe(&ranks);
                    if ids.len() == total {
                        summary.exhausted += 1;
                        row["status"] = json!("exhausted");
                    } else {
                        summary.depth_limited += 1;
                        row["status"] = json!("depth_limit");
                    }
                    row["matchingRecords"] = json!(total);
                    row["examined"] = json!(ids.len());
                    row["firstRank"] = json!(ranks.values().flatten().min());
                    row["targetRanks"] = json!(ranks);
                }
                Err(error) => {
                    errors += 1;
                    summary.errors += 1;
                    row["status"] = json!("error");
                    row["error"] = json!(error.to_string());
                }
            }
            traces.push(row);
        }
        summaries.push(
            json!({"mode":mode,"effectiveMode":if f.model.is_some() { mode } else { "literal" },
            "gates":groups}),
        );
    }
    Ok(json!({
        "diagnostic":"candidate-depth","split":"dev","suite":suite.id,"corpus":corpus.id,
        "executableSha256":super::executable_hash()?,
        "casesSha256":super::hash(dataset::CASES.as_bytes()),
        "corpusSha256":super::hash(dataset::CORPUS.as_bytes()),
        "model":assets.map(|(_, model)| model.id()),
        "embeddingProfile":assets.map(|(_, model)| model.profile()),
        "profileFingerprint":assets.map(|(_, model)| model.profile().fingerprint()),
        "scope":"Answerable dev searches only. Ranks are one-based before evidence screening. Errors are excluded from all hit counts. A null rank means absent from the returned list when exhausted, otherwise unknown beyond 50.",
        "errors":errors,"summaries":summaries,"traces":traces
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_match_the_scored_first_page_and_stop_at_exhaustion() {
        let (corpus, suite) = dataset::load().unwrap();
        let f = Fixture::new(&corpus, None).unwrap();
        let case = suite
            .cases
            .iter()
            .find(|c| c.id == "bounded-hit-page")
            .unwrap();
        let scored = super::super::runner::run_case(&f, case, "literal", "first_pass", 5);
        let (ids, total) = ranked(&f, &case.input(), "literal").unwrap();
        assert_eq!(json!(ids[..5]), scored.actual);
        assert_eq!(ids.len(), total);
        assert!(total > 5);
        let mut request = case.input();
        request.principal = "revoked".into();
        assert!(ranked(&f, &request, "literal").is_err());
    }

    #[test]
    fn fifty_hits_can_be_a_cutoff_or_the_end_of_the_authorized_list() {
        let corpus = dataset::Corpus {
            id: "depth-test".into(),
            version: 3,
            records: (1..=51)
                .map(|i| dataset::Seed {
                    key: format!("note{i}"),
                    scenario: "depth".into(),
                    shared: i <= 50,
                    revisions: vec![json!({
                        "title":"Harbor lantern", "content":"A synthetic note.", "status":"active"
                    })],
                })
                .collect(),
        };
        let f = Fixture::new(&corpus, None).unwrap();
        let mut request = Request {
            operation: "search".into(),
            query: Some("Harbor lantern".into()),
            principal: "owner".into(),
            ..Default::default()
        };
        let (ids, total) = ranked(&f, &request, "hybrid").unwrap();
        assert_eq!((ids.len(), total), (50, 51));
        request.principal = "shared".into();
        let (ids, total) = ranked(&f, &request, "hybrid").unwrap();
        assert_eq!((ids.len(), total), (50, 50));
        assert!(!ids.iter().any(|id| id == "note51"));
        let private = &f.canonical["note51"];
        assert_eq!(verified_hit(&f, "owner", private).unwrap(), "note51");
        assert!(verified_hit(&f, "shared", private).is_err());
        let stale = json!({"id": private["id"], "revision": 0});
        assert!(verified_hit(&f, "owner", &stale).is_err());
        request.query = Some("Missing notebook".into());
        assert_eq!(ranked(&f, &request, "hybrid").unwrap(), (vec![], 0));
    }

    #[test]
    fn depth_is_dev_only_and_counts_every_required_target_at_its_first_rank() {
        assert!(run(None, &["seen".into()]).is_err());
        let mut summary = Summary::default();
        summary.observe(&BTreeMap::from([
            ("a", Some(5)),
            ("b", Some(20)),
            ("c", Some(50)),
            ("d", None),
        ]));
        assert_eq!(summary.at[&5].targets_found, 1);
        assert_eq!(summary.at[&20].targets_found, 2);
        assert_eq!(summary.at[&50].targets_found, 3);
        assert_eq!(summary.at[&50].questions_with_any, 1);
        assert_eq!(summary.at[&50].questions_with_all, 0);
    }
}
