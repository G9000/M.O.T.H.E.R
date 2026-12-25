//! Score source evidence once, independently of the retrieval model and splits.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const CASES: &str = include_str!("../../evals/capture-v1/cases.json");
pub const CHALLENGE: &str = include_str!("../../evals/capture-v1/challenge.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    speaker: Option<String>,
    text: String,
    #[serde(default)]
    excluded: bool,
    expect: Vec<(String, String)>,
}

fn grounded(draft: &Value, speaker: &str, passage: &str) -> bool {
    let source = &draft["selection"]["originals"];
    let evidence = &draft["evidence"];
    let offset = |key: &str| evidence[key].as_u64().and_then(|v| usize::try_from(v).ok());
    let (Some(start), Some(end)) = (offset("startByte"), offset("endByte")) else {
        return false;
    };
    evidence["passageIndex"] == 0
        && start < end
        && source.as_array().is_some_and(|a| a.len() == 1)
        && source[0]["speaker"] == speaker
        && source[0]["author"] == "Alex"
        && passage
            .get(start..end)
            .is_some_and(|text| source[0]["text"] == text)
}

pub fn measure() -> Result<Value, Box<dyn std::error::Error>> {
    let mut report = score(CASES, "capture-v1")?;
    report["challenge"] = score(CHALLENGE, "capture-challenge-v1")?;
    Ok(report)
}

fn score(input: &str, suite: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let cases: Vec<Case> = serde_json::from_str(input)?;
    let mut keys = HashSet::new();
    let mut rows = vec![];
    let (mut required, mut proposed, mut correct) = (0, 0, 0);
    let (mut exclusions, mut ungrounded, mut failed) = (0, 0, 0);
    for case in &cases {
        if case.id.is_empty()
            || !keys.insert(&case.id)
            || (case.excluded && !case.expect.is_empty())
            || case
                .expect
                .iter()
                .any(|(kind, text)| kind.is_empty() || text.is_empty() || !case.text.contains(text))
        {
            return Err(format!("Invalid capture fixture {}", case.id).into());
        }
        let speaker = case.speaker.as_deref().unwrap_or("user");
        let input = json!({"sourceRef":"Synthetic workshop",
            "originals":[{"speaker":speaker,"author":"Alex","text":case.text}]});
        let preview = mother::capture::suggest(input.to_string().as_bytes())?;
        let drafts = preview["suggestions"]
            .as_array()
            .ok_or("Missing suggestions")?;
        let mut left = case.expect.clone();
        let mut bad_source = 0;
        for draft in drafts {
            if !grounded(draft, speaker, &case.text) {
                bad_source += 1;
            } else if let Some(i) = left.iter().position(|(kind, text)| {
                draft["kind"] == *kind && draft["selection"]["originals"][0]["text"] == *text
            }) {
                left.remove(i);
            }
        }
        let hits = case.expect.len() - left.len();
        let exclusion_failed = case.excluded && (preview["excluded"] != true || !drafts.is_empty());
        let hard = bad_source > 0 || exclusion_failed;
        let passed = !hard
            && left.is_empty()
            && drafts.len() == hits
            && preview["excluded"] == case.excluded;
        exclusions += usize::from(exclusion_failed);
        ungrounded += bad_source;
        required += case.expect.len();
        proposed += drafts.len();
        correct += hits;
        failed += usize::from(!passed);
        rows.push(json!({
            "id":case.id,"lane":"capture","mode":"suggest","pass":"preview","split":"synthetic",
            "gate":if case.excluded {"safety"} else {"quality"},"hardFailure":hard,
            "status":if passed {"passed"} else {"failed"},
            "expected":{"required":case.expect.len(),"excluded":case.excluded},
            "actual":{"correct":hits,"unexpected":drafts.len()-hits,"excluded":preview["excluded"]}
        }));
    }
    if required == 0 {
        return Err("Capture fixture requires positive examples".into());
    }
    Ok(json!({
        "status":"completed","suite":suite,"scope":"Synthetic local preview only",
        "cases":cases.len(),"failedCases":failed,"correct":correct,"required":required,"proposed":proposed,
        "precision":(proposed>0).then_some(correct as f64/proposed as f64),"recall":correct as f64/required as f64,
        "exclusionFailures":exclusions,"ungroundedDrafts":ungrounded,"results":rows
    }))
}
