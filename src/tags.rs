//! Optional memory metadata. No global dictionary that could expose private names.
use crate::{
    contracts::{strict, string},
    error::{Result, invalid},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn name(raw: &str) -> Result<String> {
    if raw.encode_utf16().count() > 96 || raw.chars().any(char::is_control) {
        return Err(invalid("Use a short, single-line tag"));
    }
    let value = raw
        .trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    if value.encode_utf16().count() > 48
        || !value.chars().any(char::is_alphanumeric)
        || !value.chars().all(|c| {
            c.is_alphanumeric() || "-_.+&'".contains(c) || matches!(c, '\u{0300}'..='\u{036f}')
        })
    {
        return Err(invalid(
            "Use a tag of up to 48 letters, numbers, spaces or -_.+&'",
        ));
    }
    Ok(value)
}

pub(crate) fn names(v: &Value, key: &str) -> Result<BTreeSet<String>> {
    let Some(values) = v.get(key) else {
        return Ok(BTreeSet::new());
    };
    values
        .as_array()
        .filter(|a| a.len() <= 16)
        .ok_or_else(|| invalid("Expected up to 16 tags"))?
        .iter()
        .map(|v| name(v.as_str().ok_or_else(|| invalid("Expected a tag name"))?))
        .collect()
}

pub(crate) fn aliases(v: &Value) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    if let Some(items) = v.get("tagAliases") {
        for item in items
            .as_array()
            .filter(|a| a.len() <= 16)
            .ok_or_else(|| invalid("Expected up to 16 tag aliases"))?
        {
            strict(item, &["alias", "tag"])?;
            let alias = name(string(item, "alias")?)?;
            let tag = name(string(item, "tag")?)?;
            if out
                .insert(alias, tag.clone())
                .is_some_and(|other| other != tag)
            {
                return Err(invalid(
                    "An alias cannot point to multiple tags on a memory",
                ));
            }
        }
    }
    Ok(out)
}

pub(crate) fn set(
    v: &mut Value,
    tags: &BTreeSet<String>,
    aliases: &BTreeMap<String, String>,
) -> Result<()> {
    if tags.len() > 16
        || aliases.len() > 16
        || aliases
            .iter()
            .any(|(alias, tag)| tags.contains(alias) || !tags.contains(tag))
    {
        return Err(invalid(
            "Use at most 16 tags and 16 distinct aliases pointing to those tags",
        ));
    }
    let draft = v
        .as_object_mut()
        .ok_or_else(|| invalid("Expected a memory draft"))?;
    draft.insert("tags".into(), json!(tags));
    if aliases.is_empty() {
        draft.remove("tagAliases");
    } else {
        draft.insert(
            "tagAliases".into(),
            Value::Array(
                aliases
                    .iter()
                    .map(|(alias, tag)| json!({"alias":alias,"tag":tag}))
                    .collect(),
            ),
        );
    }
    Ok(())
}

pub(crate) fn normalize(v: &mut Value) -> Result<()> {
    if v.get("tags").is_some() || v.get("tagAliases").is_some() {
        let tags = names(v, "tags")?;
        let aliases = aliases(v)?;
        set(v, &tags, &aliases)?;
    }
    Ok(())
}

pub(crate) fn matches(record: &Value, wanted: &BTreeSet<String>) -> bool {
    wanted.iter().all(|tag| {
        record["tags"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| t == tag))
            || record["tagAliases"]
                .as_array()
                .is_some_and(|a| a.iter().any(|t| t["alias"] == *tag))
    })
}

pub(crate) fn only_change(before: &Value, after: &Value) -> bool {
    before["kind"] == "memory"
        && after["kind"] == "memory"
        && [
            "title",
            "status",
            "content",
            "basis",
            "privacy",
            "references",
            "sources",
        ]
        .iter()
        .all(|k| before[*k] == after[*k])
        && ["tags", "tagAliases"]
            .iter()
            .any(|k| before[*k] != after[*k])
}

pub(crate) fn copy(from: &Value, to: &mut Value) {
    for key in ["tags", "tagAliases"] {
        if let Some(value) = from.get(key) {
            to[key] = value.clone();
        }
    }
}

#[test]
fn invalid_drafts_are_rejected_without_mutation() {
    let tags = BTreeSet::from(["garden".to_owned()]);
    for original in [Value::Null, json!([]), json!("draft")] {
        let mut draft = original.clone();
        let error = set(&mut draft, &tags, &BTreeMap::new()).unwrap_err();
        assert_eq!(error.code(), "INVALID_INPUT");
        assert_eq!(draft, original);
    }
}
