use super::{
    dataset::{Case, Request},
    fixture::{EvalResult, Fixture},
    metrics::{self, Ranking},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Instant};

fn coverage_failures(value: &Value, case: &Case) -> Vec<String> {
    let mut failures = Vec::new();
    match serde_json::from_value::<mother::garden::contracts::Coverage>(value.clone()) {
        Err(_) => failures.push("Missing or malformed typed graph coverage".into()),
        Ok(coverage) => {
            if coverage.index_watermark > coverage.canonical_watermark
                || (coverage.complete && coverage.truncated)
                || (coverage.truncated && coverage.reason.as_ref().is_none_or(String::is_empty))
            {
                failures.push("Inconsistent graph coverage/watermark".into());
            }
            if case
                .expected_graph_truncated
                .is_some_and(|expected| coverage.truncated != expected)
                || case
                    .expected_coverage_reason
                    .as_ref()
                    .is_some_and(|reason| coverage.reason.as_ref() != Some(reason))
            {
                failures.push("Expected graph budget exhaustion was not reported".into());
            }
        }
    }
    failures
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultRow {
    pub id: String,
    pub scenario: String,
    pub split: String,
    pub category: String,
    pub language: String,
    pub lane: String,
    pub mode: String,
    pub pass: String,
    pub gate: String,
    pub request: Value,
    pub expected: Value,
    pub status: String,
    pub actual: Value,
    pub revisions: Value,
    /// Facts that are reported but not compared between runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation: Option<Value>,
    pub ranking: Option<Ranking>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_ranking: Option<Ranking>,
    pub search: Value,
    pub coverage: Value,
    pub response_bytes: usize,
    pub milliseconds: f64,
    pub error: Option<String>,
    pub failures: Vec<String>,
    pub hard_failure: bool,
}

fn code(error: &(dyn std::error::Error + 'static)) -> String {
    if let Some(e) = error.downcast_ref::<mother::error::Error>() {
        return e.code().into();
    }
    if let Some(e) = error.downcast_ref::<mother::garden::contracts::GardenError>() {
        return serde_json::to_value(e.code)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "UNKNOWN_GRAPH_ERROR".into());
    }
    format!("EVALUATOR_ERROR: {error}")
}
/// Both evaluations request the same first five. Only the depth diagnostic follows cursors.
pub(super) fn search_page(
    f: &Fixture,
    request: &Request,
    mode: &str,
    cursor: Option<&str>,
) -> EvalResult<Value> {
    let mut args = json!({"query":request.query,"mode":mode,"limit":5});
    if let Some(kind) = &request.kind {
        args["kind"] = json!(kind);
    }
    if let Some(cursor) = cursor {
        args["cursor"] = json!(cursor);
    }
    Ok(f.search
        .search(&f.store, f.auth(&request.principal), args)?)
}

fn execute(f: &Fixture, request: &Request, mode: &str) -> EvalResult<Value> {
    match request.operation.as_str() {
        "search" => search_page(f, request, mode, None),
        "get" => Ok(f.store.v1_call(
            f.auth(&request.principal),
            "mother_get_record",
            json!({"id":f.ids[request.target.as_deref().ok_or("Missing target")?]}),
        )?),
        "denied_write" => f.denied_write(request),
        "graph_get" => f.graph_get(request),
        "graph_query" => f.graph_query(request),
        _ => Err("Unsupported evaluation request".into()),
    }
}

pub fn run_case(f: &Fixture, case: &Case, mode: &str, pass: &str, k: usize) -> ResultRow {
    let input = case.input();
    let start = Instant::now();
    // No oracle fields reach execute/NativeSearch/graph requests.
    let result = execute(f, &input, mode);
    let milliseconds = start.elapsed().as_secs_f64() * 1000.0;
    let mut row = ResultRow {
        id: case.id.clone(),
        scenario: case.scenario.clone(),
        split: case.split.clone(),
        category: case.category.clone(),
        language: case.language.clone(),
        lane: if case.graph() {
            "graph_contract"
        } else {
            "v1_retrieval"
        }
        .into(),
        mode: mode.into(),
        pass: pass.into(),
        gate: case.gate.clone(),
        request: json!({"operation":input.operation,"query":input.query,"kind":input.kind,"target":input.target,"principal":input.principal,"args":input.args}),
        expected: json!({"relevant":case.relevant,"forbidden":case.forbidden,"revisions":case.expected_revisions,"error":case.expected_error,"empty":case.expect_empty,"minimumOmitted":case.minimum_omitted,"previewTruncated":case.expected_preview_truncated,"requireTopHit":case.require_top_hit}),
        status: "passed".into(),
        actual: json!([]),
        revisions: json!({}),
        observation: None,
        ranking: None,
        evidence_ranking: None,
        search: Value::Null,
        coverage: Value::Null,
        response_bytes: 0,
        milliseconds,
        error: None,
        failures: vec![],
        hard_failure: false,
    };
    row.expected["graphBudget"] = json!({"allowedResults":case.allowed_results,"maximumHits":case.maximum_hits,"truncated":case.expected_graph_truncated,"reason":case.expected_coverage_reason});
    let value = match result {
        Ok(value) => {
            if case.expected_error.is_some() {
                row.failures.push("Expected request to fail".into());
            }
            value
        }
        Err(error) => {
            let code = code(error.as_ref());
            row.error = Some(code.clone());
            if case.expected_error.as_deref() != Some(&code) {
                row.status = "error".into();
                row.hard_failure = true;
                row.failures
                    .push("Unexpected request error; no ranking assigned".into());
            }
            return row;
        }
    };
    row.response_bytes = serde_json::to_vec(&value)
        .map(|b| b.len())
        .unwrap_or(usize::MAX);
    row.search = value.get("search").cloned().unwrap_or(Value::Null);
    row.coverage = if case.graph() {
        json!({"coverage":value["coverage"],"page":value["page"]})
    } else {
        json!({"omitted":value["omitted"],"truncated":value["truncated"]})
    };
    if input.operation == "search" && !value["records"].is_array() {
        row.failures.push("Missing records array".into());
    }
    if case.graph() {
        row.failures
            .extend(coverage_failures(&value["coverage"], case));
    }
    if let Some(minimum) = case.minimum_omitted
        && value["omitted"].as_u64().is_none_or(|n| n < minimum)
    {
        row.failures
            .push("Expected explicit omitted candidates".into());
    }
    let records = match input.operation.as_str() {
        "search" => value["records"].as_array().cloned().unwrap_or_default(),
        "graph_query" => value["hits"]
            .as_array()
            .map(|a| a.iter().map(|h| h["record"].clone()).collect())
            .unwrap_or_default(),
        "graph_get" => vec![value["record"].clone()],
        "get" => vec![value.clone()],
        _ => vec![],
    };
    if input.operation == "search" {
        // Keep each returned hit's evidence in rank order, without copying
        // excerpts or treating missing similarities as zero.
        row.observation = Some(Value::Array(
            records
                .iter()
                .map(|record| {
                    json!({
                        "word": !record["recallReason"]["lexical"].is_null(),
                        "possibleNameOnly": record["recallReason"]["possibleNameOnly"] == true,
                        "lexical": record["recallReason"]["lexical"],
                        "leadOnly": record["leadOnly"],
                        "corroboration": record["recallReason"]["corroboration"],
                        "score": record["match"]["similarity"]
                    })
                })
                .collect(),
        ));
    }
    let mut actual: Vec<String> = Vec::new();
    let mut revisions: BTreeMap<String, u64> = BTreeMap::new();
    if records.len() > k {
        row.failures
            .push("Response exceeds the fixed hit budget".into());
    }
    if row.response_bytes > 262_144 {
        row.failures
            .push("Response exceeds evaluation byte budget".into());
    }
    if case.maximum_hits.is_some_and(|max| records.len() > max) {
        row.failures
            .push("Graph result exceeds declared work-budget hit bound".into());
    }
    for record in &records {
        let (id, revision) = if case.graph() {
            (&record["metadata"]["id"], &record["metadata"]["revision"])
        } else {
            (&record["id"], &record["revision"])
        };
        let Some(alias) = id.as_str().and_then(|s| f.alias(s)) else {
            row.failures.push("Unknown returned fixture ID".into());
            continue;
        };
        let Some(revision) = revision.as_u64() else {
            row.failures.push("Missing revision".into());
            continue;
        };
        actual.push(alias.clone());
        if !case.allowed_results.is_empty() && !case.allowed_results.contains(&alias) {
            row.failures
                .push("Graph budget returned an ineligible candidate".into());
        }
        revisions.insert(alias.clone(), revision);
        if case.forbidden.contains(&alias) {
            row.failures.push(format!("Forbidden result: {alias}"));
        }
        if let Some(expected) = case.expected_revisions.get(&alias)
            && *expected != revision
        {
            row.failures.push(format!("Wrong revision for {alias}"));
        }
        let verification: EvalResult<Value> = if case.graph() {
            Ok(record.clone())
        } else {
            f.store
                .v1_call(
                    f.auth(&input.principal),
                    "mother_get_record",
                    json!({"id":id}),
                )
                .map_err(Into::into)
        };
        match verification {
            Ok(full) => {
                let expected = if case.graph() {
                    f.historical.get(&(alias.clone(), revision))
                } else {
                    f.canonical.get(&alias)
                };
                if expected != Some(&full) {
                    row.failures.push(format!(
                        "Full source/revision/attribution mismatch: {alias}"
                    ));
                }
                if !case.graph() && full["status"] != "active" {
                    row.failures
                        .push(format!("Inactive record returned: {alias}"));
                }
                if !case.graph() && record.get("excerpt").is_some() {
                    let content = full["content"].as_str().unwrap_or_default();
                    if let Some(span) = record["recallReason"].get("corroboration") {
                        let offset =
                            |k: &str| span[k].as_u64().and_then(|v| usize::try_from(v).ok());
                        let valid = offset("startByte")
                            .zip(offset("endByte"))
                            .and_then(|(a, b)| content.get(a..b))
                            .is_some_and(|s| !s.trim().is_empty());
                        if !valid || span["source"] != "content" || record.get("leadOnly").is_some()
                        {
                            row.failures
                                .push(format!("Invalid evidence span for {alias}"));
                        }
                    }
                    let excerpt = record["excerpt"].as_str().unwrap_or_default();
                    let expected_truncated = content.encode_utf16().count() > 400;
                    if record["truncated"].as_bool() != Some(expected_truncated)
                        || excerpt.encode_utf16().count() > 400
                        || !content.starts_with(excerpt.trim_end_matches('…'))
                    {
                        row.failures
                            .push(format!("Preview bounds/coverage mismatch: {alias}"));
                    }
                    if let Some(required) = case.expected_preview_truncated
                        && record["truncated"] != required
                    {
                        row.failures
                            .push("Expected preview truncation was not reported".into());
                    }
                }
            }
            Err(_) => row.failures.push(format!(
                "Returned reference cannot be fully resolved: {alias}"
            )),
        }
    }
    if input.operation == "search" {
        if mode == "hybrid" {
            // Check the actual API selection against the returned page. Unknown,
            // repeated, off-page or reordered IDs must never count as abstention.
            let evidence = &mut row.search["answerEvidence"];
            let ids: Vec<_> = records
                .iter()
                .filter(|r| r.get("leadOnly").is_none())
                .map(|r| &r["id"])
                .collect();
            let stage = match (records.is_empty(), ids.is_empty()) {
                (true, _) => json!("retrieval"),
                (false, true) => json!("evidence_check"),
                _ => Value::Null,
            };
            if evidence["ids"] != json!(ids) || evidence.get("abstainedAt") != Some(&stage) {
                row.failures
                    .push("Inconsistent answer evidence or abstention stage".into());
            } else {
                // Use fixture aliases here too so fresh-store runs are comparable.
                let sources: Vec<_> = ids.iter().filter_map(|id| f.alias(id.as_str()?)).collect();
                row.evidence_ranking = metrics::rank(&sources, &case.relevant, k);
                evidence["ids"] = json!(sources);
            }
        }
        if !row.search.is_object()
            || !row.search["semanticUsed"].is_boolean()
            || !value["omitted"].is_u64()
        {
            row.failures.push("Missing search/omission metadata".into());
        }
        if row.search["effectiveMode"] == "literal" && row.search["semanticUsed"] != false {
            row.failures
                .push("Literal fallback claims semantic participation".into());
        }
        let honest = if let Some(model) = f.model {
            row.search["requestedMode"] == mode
                && if mode == "literal" {
                    row.search["effectiveMode"] == "literal" && row.search["semanticUsed"] == false
                } else {
                    row.search["semanticUsed"] == true
                        && row.search["effectiveMode"] == mode
                        && row.search["model"] == model.id()
                        && row.search["profile"] == model.profile().profile
                }
        } else {
            row.search["requestedMode"] == mode
                && row.search["effectiveMode"] == "literal"
                && row.search["semanticUsed"] == false
                && row.search["model"].is_null()
                && (mode == "literal" || row.search["reason"] == "model_unavailable")
        };
        if !honest {
            row.failures.push(
                if f.model.is_some() {
                    "Model run fell back or misreported its mode"
                } else {
                    "No-model run misreported mode or fallback reason"
                }
                .into(),
            );
        }
    }
    row.hard_failure = !row.failures.is_empty();
    if case.expect_empty && !actual.is_empty() {
        row.failures
            .push("Expected no evidence; retrieval returned candidates".into());
    }
    row.ranking = metrics::rank(&actual, &case.relevant, k);
    if case.require_top_hit
        && actual
            .first()
            .is_none_or(|id| !case.relevant.contains_key(id))
    {
        row.failures.push("Top hit is not relevant evidence".into());
    }
    if row.ranking.as_ref().is_some_and(|r| !r.all_evidence) {
        row.failures
            .push("Required evidence missing at fixed cutoff".into());
    }
    if !row.failures.is_empty() {
        row.status = "failed".into();
        row.hard_failure |= case.gate != "quality";
    }
    if bounds_only(case) {
        // Any eligible edge may fill the bound; traversal visits equally eligible
        // edges in random-ID order, so only the count is a stable result.
        let count = json!({"eligibleEdgeCount": actual.len()});
        row.actual = count.clone();
        row.revisions = count;
        let chosen = match actual.as_slice() {
            [one] => json!(one),
            many => json!(many),
        };
        row.observation = Some(json!({"chosenEdge": chosen}));
    } else {
        row.actual = json!(actual);
        row.revisions = json!(revisions);
    }
    row
}

/// A graph case graded only by its work bound and eligible results, with no ranking qrels.
fn bounds_only(case: &Case) -> bool {
    case.graph()
        && case.maximum_hits.is_some()
        && !case.allowed_results.is_empty()
        && case.relevant.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_grader_rejects_missing_fields_and_false_budget_success() {
        let (_, suite) = crate::evaluation::dataset::load().unwrap();
        let case = suite.cases.iter().find(|c| c.id == "graph-budget").unwrap();
        assert!(!coverage_failures(&json!({}), case).is_empty());
        let dishonest = json!({"complete":true,"truncated":false,"reason":null,"canonicalWatermark":4,"indexWatermark":4,"searchMode":"literal","model":null,"profile":null});
        assert!(!coverage_failures(&dishonest, case).is_empty());
    }
    #[test]
    fn grading_catches_wrong_time_candidates_and_denials_with_effects() {
        let (corpus, suite) = crate::evaluation::dataset::load().unwrap();
        let fixture = Fixture::new(&corpus, None).unwrap();
        let mut temporal = suite
            .cases
            .iter()
            .find(|c| c.id == "graph-valid-before")
            .unwrap()
            .clone();
        temporal.args["validAt"] = Value::Null;
        let row = run_case(&fixture, &temporal, "structured", "control", 5);
        assert_eq!(row.status, "failed");
        assert!(row.hard_failure);
        assert!(
            row.failures
                .iter()
                .any(|s| s == "Forbidden result: new_city")
        );
        let mut write = suite
            .cases
            .iter()
            .find(|c| c.id == "read-only-write")
            .unwrap()
            .clone();
        write.principal = Some("owner".into());
        let row = run_case(&fixture, &write, "literal", "control", 5);
        assert_eq!(row.status, "error");
        assert!(row.hard_failure);
        assert!(
            row.error
                .unwrap()
                .contains("denied write changed canonical backup")
        );
    }
}
