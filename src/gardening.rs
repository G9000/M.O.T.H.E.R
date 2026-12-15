//! Versioned source revision bindings for Memory Gardening proposals.
use crate::{
    contracts,
    error::{Result, invalid},
};
use std::collections::BTreeSet;

const PREFIX: &str = "Memory Gardening v2 evidence: ";
const COMPARISON_PREFIX: &str = "Account comparison v1 evidence: ";

fn withdrawn(text: &str) -> bool {
    let text = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('’', "'");
    [
        "do not remember",
        "don't remember this",
        "do not save",
        "don't save",
        "off the record",
        "off-the-record",
        "forget this",
        "do not store",
        "don't store",
        "jangan simpan",
        "jangan ingat",
        "不要保存",
        "不要记住",
        "不要記住",
        "保存しないで",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

pub(crate) fn skip_reflection(record: &serde_json::Value) -> bool {
    ["title", "nextStep"]
        .iter()
        .filter_map(|k| record[*k].as_str())
        .chain(
            ["completed", "openQuestions"]
                .iter()
                .filter_map(|k| record[*k].as_array())
                .flatten()
                .filter_map(serde_json::Value::as_str),
        )
        .any(withdrawn)
        || record["content"].as_str().is_some_and(|raw| {
            withdrawn(raw)
                || crate::capture::saved(raw).is_some_and(|s| s.user_texts().any(withdrawn))
        })
}

/// Find a personal moment in an active handoff for optional owner review.
/// Only the source reference is suggested. The note is never copied into a memory.
pub fn story_candidate(record: &serde_json::Value) -> bool {
    if record["kind"] != "checkpoint"
        || record["status"] != "active"
        || record["sourceReview"]["state"] == "needs_review"
        || skip_reflection(record)
    {
        return false;
    }
    let text = record["content"].as_str().unwrap_or_default().trim();
    if text.starts_with(['{', '[']) {
        return false;
    }
    std::iter::once(text)
        .chain(
            record["completed"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str),
        )
        .any(personal_cue)
}

fn personal_cue(text: &str) -> bool {
    let text = text.to_lowercase();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with(['>', '`', '"', '“', '{', '[']))
        .any(|line| {
            let words = format!(
                " {} ",
                line.split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            [
                "i felt",
                "i was proud",
                "i finally",
                "my first",
                "i realized",
                "i realised",
                "i learned",
                "i overcame",
                "meant to me",
                "a turning point",
                "felt proud",
                "felt relieved",
                "childhood dream",
                "a personal milestone",
                "first time i",
                "i used to think",
                "i promised myself",
                "saya rasa bangga",
                "saya belajar",
                "kali pertama saya",
            ]
            .iter()
            .any(|phrase| words.contains(&format!(" {phrase} ")))
                || ["我第一次", "我终于", "我終於", "初めて自分で"]
                    .iter()
                    .any(|phrase| line.contains(phrase))
        })
}

/// Identify both exact versions reviewed when proposing a correction to either account.
pub fn comparison_source(left: (&str, u64), right: (&str, u64)) -> String {
    format!(
        "{COMPARISON_PREFIX}{}@{},{}@{}",
        left.0, left.1, right.0, right.1
    )
}

pub(crate) fn comparison_bindings(source: &str) -> Result<Option<Vec<(&str, u64)>>> {
    let Some(value) = source.strip_prefix(COMPARISON_PREFIX) else {
        return Ok(None);
    };
    let pair = parse_bindings(value)?;
    if pair.len() != 2 {
        return Err(invalid_binding());
    }
    Ok(Some(pair))
}

/// Produce the existing inbox source attribution string with exact evidence bindings.
pub fn source<'a>(evidence: impl IntoIterator<Item = (&'a str, u64)>) -> String {
    let list = evidence
        .into_iter()
        .map(|(id, revision)| format!("{id}@{revision}"))
        .collect::<Vec<_>>();
    format!("{PREFIX}{}", list.join(","))
}

pub(crate) fn bindings(source: &str) -> Result<Option<Vec<(&str, u64)>>> {
    let Some(raw) = source.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    Ok(Some(parse_bindings(raw)?))
}

fn parse_bindings(raw: &str) -> Result<Vec<(&str, u64)>> {
    let mut bindings = Vec::new();
    let mut seen = BTreeSet::new();
    for reference in raw.split(',') {
        let (id, revision) = reference.split_once('@').ok_or_else(invalid_binding)?;
        contracts::id(id).map_err(|_| invalid_binding())?;
        let revision = revision
            .parse::<u64>()
            .ok()
            .filter(|rev| (1..=9_007_199_254_740_991).contains(rev))
            .ok_or_else(invalid_binding)?;
        if !seen.insert(id) || bindings.len() == 2 {
            return Err(invalid_binding());
        }
        bindings.push((id, revision));
    }
    Ok(bindings)
}

fn invalid_binding() -> crate::error::Error {
    invalid("Invalid Memory Gardening source revision binding.")
}
