//! Plan a read over the existing v1 search, before scoring or pagination.
use super::{Result, contracts, invalid, not_found, settings, spaces, string};
use crate::{
    capture,
    search::{
        Query,
        question::{Plan, focus},
    },
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

impl Query {
    pub(super) fn question(mut args: Value) -> Result<Self> {
        let text = contracts::normalize_search_query(string(&args, "question")?)?;
        let fields = args
            .as_object_mut()
            .ok_or_else(|| invalid("Expected query object"))?;
        if fields.values().any(Value::is_null) {
            return Err(invalid("Omit unused filters instead of passing null"));
        }
        // Serde also accepts positional sequences for structs. JSON clients
        // must label both periods and their bounds to avoid reversing them.
        if let Some(compare) = fields.get("compare")
            && (!compare["earlier"].is_object() || !compare["later"].is_object())
        {
            return Err(invalid("Expected earlier and later window objects"));
        }
        fields.remove("question");
        let mut search = json!({"query":text,"includePersona":false,"kind":"memory","limit":6});
        for key in [
            "kind",
            "limit",
            "mode",
            "actor",
            "tags",
            "basis",
            "status",
            "updatedSince",
            "updatedBefore",
            "previewMaxChars",
            "cursor",
        ] {
            if let Some(value) = fields.remove(key) {
                search[key] = value;
            }
        }
        // Deserialize the remaining fields strictly. A future search option
        // cannot silently enable extra behavior on this tool.
        let mut plan: Plan = serde_json::from_value(args)
            .map_err(|_| invalid("Invalid question filters or comparison windows"))?;
        let mut query = Query::parse(search)?;
        if query.limit > 20 || query.mode == crate::search::Mode::Semantic {
            return Err(invalid("Use limit 1–20 and hybrid or literal mode"));
        }
        if let Some(id) = &plan.related_to {
            contracts::id(id)?;
        }
        if let Some(person) = &mut plan.person {
            *person = spaces::person_name(person)?;
        }
        let valid_window = |since: &str, before: &str| {
            settings::valid_date(since) && settings::valid_date(before) && since < before
        };
        if let Some(c) = &plan.compare {
            if plan.event_since.is_some()
                || plan.event_before.is_some()
                || !valid_window(&c.earlier.since, &c.earlier.before)
                || !valid_window(&c.later.since, &c.later.before)
                || c.earlier.before > c.later.since
            {
                return Err(invalid(
                    "Compare two ordered, non-overlapping calendar windows without other event bounds",
                ));
            }
        } else if plan
            .event_since
            .iter()
            .chain(&plan.event_before)
            .any(|s| !settings::valid_date(s))
            || matches!((&plan.event_since,&plan.event_before),(Some(a),Some(b)) if a>=b)
        {
            return Err(invalid(
                "Use YYYY-MM-DD and eventSince earlier than eventBefore",
            ));
        }
        plan.focus = focus(&text);
        query.plan = Some(plan);
        Ok(query)
    }
}

/// Only consider an anchor in the already authorized, recallable set. Its
/// references are used for matching and never copied into the response.
pub(super) fn select(
    query: &Query,
    plan: &Plan,
    settings: &settings::Settings,
    values: Vec<Value>,
) -> Result<(Vec<Value>, Option<Value>)> {
    let mut outgoing = BTreeSet::new();
    if let Some(anchor) = &plan.related_to {
        let record = values
            .iter()
            .find(|v| v["id"] == *anchor)
            .ok_or_else(not_found)?;
        outgoing.extend(spaces::references(record).map(str::to_owned));
    }
    let mut selected = Vec::new();
    let bounded =
        plan.compare.is_some() || plan.event_since.is_some() || plan.event_before.is_some();
    let (mut undated, mut outside) = (0, 0);
    for mut record in values {
        if !query.includes_value(&record) {
            continue;
        }
        let id = string(&record, "id")?;
        if let Some(anchor) = &plan.related_to
            && (id == anchor
                || (!outgoing.contains(id) && !spaces::references(&record).any(|r| r == anchor)))
        {
            continue;
        }
        let raw = string(&record, "content")?;
        let saved = capture::saved(raw);
        let space = spaces::space(&record, saved.as_ref().and_then(|s| s.memory_space));
        if plan.space.is_some_and(|wanted| wanted != space)
            || plan
                .person
                .as_deref()
                .is_some_and(|name| !spaces::matches_person(&record, raw, saved.as_ref(), name))
        {
            continue;
        }
        let event = settings.date(id).or_else(|| {
            saved
                .and_then(|s| s.event_date)
                .map(|d| json!({"value":d,"source":"selection"}))
        });
        let date = event.as_ref().and_then(|e| e["value"].as_str());
        if bounded && date.is_none() {
            undated += 1;
            continue;
        }
        if let Some(c) = &plan.compare {
            let Some(period) = date.and_then(|d| c.period(d)) else {
                outside += 1;
                continue;
            };
            record["period"] = json!(period);
        } else if plan
            .event_since
            .as_deref()
            .is_some_and(|a| date.is_none_or(|d| d < a))
            || plan
                .event_before
                .as_deref()
                .is_some_and(|b| date.is_none_or(|d| d >= b))
        {
            outside += 1;
            continue;
        }
        // These fields exist only in the read snapshot. Hash them along with
        // the record so an owner date edit invalidates a continuation.
        record["eventDate"] = event.unwrap_or(Value::Null);
        record["memorySpace"] = json!(space);
        selected.push(record);
    }
    let coverage = bounded.then(|| {
        json!({
            "scope":"before_text_matching", "undated":undated,
            "outsideWindows":outside, "insideWindows":selected.len()
        })
    });
    Ok((selected, coverage))
}
