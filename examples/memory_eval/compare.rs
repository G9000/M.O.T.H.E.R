//! Pair the same questions under the same conditions, independently of report order.
use super::{dataset, fixture::EvalResult, hash};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Key<'a> = (&'a str, &'a str, &'a str, &'a str);

fn rows(report: &Value, capture: bool, challenge: bool) -> EvalResult<BTreeMap<Key<'_>, &Value>> {
    let mut index = BTreeMap::new();
    let previews = if capture {
        report["lanes"]["captureQuality"]["results"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or("Missing capture results")?
            .as_slice()
    } else {
        &[]
    };
    let retrieval = report["results"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("Missing results")?;
    let extra = if challenge {
        report["lanes"]["captureQuality"]["challenge"]["results"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or("Missing capture challenge results")?
            .as_slice()
    } else {
        &[]
    };
    for row in retrieval.iter().chain(previews).chain(extra) {
        let field = |name: &str| row[name].as_str().ok_or("Missing observation key");
        let key = (field("lane")?, field("mode")?, field("pass")?, field("id")?);
        if index.insert(key, row).is_some() {
            return Err(format!("Duplicate observation {key:?}").into());
        }
    }
    Ok(index)
}

/// A gain on one question never cancels a loss on another, even if both
/// questions still pass the all-evidence check.
pub fn against(report: &mut Value, baseline: &Value) -> EvalResult<()> {
    for path in [
        "/reportVersion",
        "/suite",
        "/suiteVersion",
        "/corpus",
        "/configuration/k",
        "/configuration/splits",
        "/configuration/requestedModes",
        "/configuration/passes",
        "/configuration/modelAssets",
        "/lanes/learnedRetrieval",
    ] {
        if report.pointer(path).is_none() || report.pointer(path) != baseline.pointer(path) {
            return Err(format!("Incompatible baseline at {path}").into());
        }
    }
    // Old reports hashed the checked-out bytes. Accept either Git line-ending
    // convention for these JSON files, while retaining both original hashes.
    let capture = match baseline["lanes"]["captureQuality"]["status"].as_str() {
        Some("completed") if report["lanes"]["captureQuality"]["status"] == "completed" => true,
        Some("not_run") => false, // Historical retrieval-only reports.
        _ => return Err("Incompatible capture lane".into()),
    };
    let mut fixtures = vec![("cases", dataset::CASES), ("corpus", dataset::CORPUS)];
    if capture {
        fixtures.push(("capture_cases", super::capture::CASES));
    }
    let challenge = capture
        && baseline["lanes"]["captureQuality"]
            .get("challenge")
            .is_some();
    if challenge {
        fixtures.push(("capture_challenge", super::capture::CHALLENGE));
    }
    for (name, source) in fixtures {
        let lf = source.replace("\r\n", "\n");
        let hashes = [
            hash(lf.as_bytes()),
            hash(lf.replace('\n', "\r\n").as_bytes()),
        ];
        for input in [&*report, baseline] {
            let digest = &input["provenance"]["compiledInputSha256"][name];
            if !hashes.iter().any(|h| digest == h.as_str()) {
                return Err(format!("Incompatible {name} digest").into());
            }
        }
    }
    let before = rows(baseline, capture, challenge)?;
    let after = rows(report, capture, challenge)?;
    if before.keys().ne(after.keys()) {
        return Err("Baseline and candidate cover different observations".into());
    }
    let mut changes = Vec::new();
    let mut regressions = 0;
    for (key, new) in after {
        let old = before[&key];
        for field in ["split", "gate", "request", "expected"] {
            if old[field] != new[field] {
                return Err(format!("Incompatible {field} for {key:?}").into());
            }
        }
        if !matches!(old["status"].as_str(), Some("passed" | "failed"))
            || !old["hardFailure"].is_boolean()
        {
            return Err(format!("Unscored baseline observation {key:?}").into());
        }
        let mut worse = Vec::new();
        let mut better = Vec::new();
        if old["status"] != new["status"] {
            if new["status"] == "passed" {
                better.push("status");
            } else {
                worse.push("status");
            }
        }
        if old["hardFailure"] != new["hardFailure"] {
            if new["hardFailure"] == true {
                worse.push("hardFailure");
            } else {
                better.push("hardFailure");
            }
        }
        // Historical reports only measured candidate retrieval. Once a baseline
        // includes the evidence check, compare its selection independently.
        let evidence = old["search"]["answerEvidence"].is_object();
        if evidence && new["status"] != "error" && old["expected"]["empty"] == true {
            let empty = |row: &Value| {
                row["search"]["answerEvidence"]["ids"]
                    .as_array()
                    .map(Vec::is_empty)
                    .ok_or_else(|| format!("Missing evidence IDs for {key:?}"))
            };
            match (empty(old)?, empty(new)?) {
                (true, false) => worse.push("abstention"),
                (false, true) => better.push("abstention"),
                _ => {}
            }
        }
        for (field, labels) in [
            ("ranking", ["recall", "reciprocalRank", "ndcg"]),
            (
                "evidenceRanking",
                ["evidenceRecall", "evidenceReciprocalRank", "evidenceNdcg"],
            ),
        ] {
            if new["status"] == "error"
                || (field == "evidenceRanking" && !evidence)
                || (old[field].is_null() && new[field].is_null())
            {
                continue;
            }
            for (metric, label) in ["recall", "reciprocalRank", "ndcg"].into_iter().zip(labels) {
                let score = |row: &Value| {
                    row[field][metric]
                        .as_f64()
                        .filter(|v| (0.0..=1.0).contains(v))
                        .ok_or_else(|| format!("Invalid {metric} for {key:?}"))
                };
                let delta = score(new)? - score(old)?;
                if delta < -1e-12 {
                    worse.push(label);
                } else if delta > 1e-12 {
                    better.push(label);
                }
            }
        }
        if !worse.is_empty() || !better.is_empty() {
            regressions += usize::from(!worse.is_empty());
            let (lane, mode, pass, id) = key;
            changes.push(json!({
                "lane":lane, "mode":mode, "pass":pass, "id":id, "split":new["split"],
                "worse":worse, "better":better, "before":old["actual"], "after":new["actual"],
                "evidenceBefore":old["search"]["answerEvidence"]["ids"],
                "evidenceAfter":new["search"]["answerEvidence"]["ids"]
            }));
        }
    }
    report["comparison"] = json!({
        "baselineExecutableSha256":baseline["provenance"]["executableSha256"],
        "observations":before.len(), "captureCompared":capture, "challengeCompared":challenge,
        "regressions":regressions, "changes":changes
    });
    report["gates"]["regressionPass"] = json!(regressions == 0);
    Ok(())
}
