//! Versioned source revision bindings for Memory Gardening proposals.
use crate::{
    contracts,
    error::{Result, invalid},
};
use std::collections::BTreeSet;

const PREFIX: &str = "Memory Gardening v2 evidence: ";
const COMPARISON_PREFIX: &str = "Account comparison v1 evidence: ";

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
