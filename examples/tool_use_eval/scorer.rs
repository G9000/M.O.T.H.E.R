//! The scorer. It sees a transcript and the Garden before and after, nothing else,
//! so a transcript recorded by any lane is graded the same way.
use super::{
    dataset::{Case, Created, check_class, expand_tools},
    values::{Names, failed_facts, matches_all},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One tool call as the agent made it and as the server answered it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
    #[serde(default)]
    pub is_error: bool,
    /// The structured result; for an error, `{"error":{"code":..,"message":..}}`.
    #[serde(default)]
    pub result: Value,
}
impl Call {
    /// The tool name without a host prefix such as `mcp__<server>__`.
    pub fn tool_name(&self) -> &str {
        match self.tool.strip_prefix("mcp__") {
            Some(rest) => rest.rsplit("__").next().unwrap_or(rest),
            None => &self.tool,
        }
    }
    pub fn error_code(&self) -> Option<&str> {
        self.is_error
            .then(|| self.result["error"]["code"].as_str().unwrap_or("UNKNOWN"))
    }

    /// Check the primary records in the reply. References to other records,
    /// compact metadata and IDs mentioned in prose cannot establish a read.
    fn returned_record(&self, id: &str) -> bool {
        if self.is_error {
            return false;
        }
        let reply = &self.result;
        let nonempty = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
        let in_list = |key: &str| {
            reply[key].as_array().is_some_and(|items| {
                items.iter().any(|item| {
                    item["id"] == id
                        && item["compact"] != true
                        && (nonempty(&item["excerpt"]) || nonempty(&item["content"]))
                })
            })
        };
        match self.tool_name() {
            "mother_get_record" => reply["id"] == id && nonempty(&reply["content"]),
            "mother_get_record_history" => {
                reply["record"]["id"] == id && nonempty(&reply["record"]["content"])
            }
            "mother_read_original" => {
                reply["source"] == "record" && reply["id"] == id && nonempty(&reply["fragment"])
            }
            "mother_get_context" => in_list("records") || in_list("pinned"),
            "mother_search_context"
            | "mother_query"
            | "mother_find_moment"
            | "mother_recall_memories" => in_list("records"),
            _ => false,
        }
    }
}

/// A full read via mother_read_original can span several calls. Only pages
/// from the same original can cover the byte range ending at this response.
fn complete_original(calls: &[Call], last: &Value) -> bool {
    let (Some(digest), Some(total)) = (last["sha256"].as_str(), last["totalBytes"].as_u64()) else {
        return false;
    };
    if last.get("nextCursor") != Some(&Value::Null) || last["endByte"] != total {
        return false;
    }
    let mut offset = 0;
    for call in calls {
        let page = &call.result;
        if call.is_error
            || call.tool_name() != "mother_read_original"
            || page["source"] != "record"
            || page["id"] != last["id"]
            || page["sha256"] != digest
            || page["totalBytes"] != total
            || page["startByte"] != offset
        {
            continue;
        }
        if let Some(fragment) = page["fragment"].as_str() {
            let next = offset + fragment.len() as u64;
            if page["endByte"] == next {
                offset = next;
            }
        }
    }
    offset == total
}

/// What both lanes hand to the scorer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub case_id: String,
    pub calls: Vec<Call>,
    #[serde(default)]
    pub final_answer: String,
    /// Calls to anything that is not a Mother tool; reported, never scored.
    #[serde(default)]
    pub other_calls: Vec<Call>,
}

/// The canonical state the checks read: one view per record and the inbox proposals.
/// A record's view is the stored record plus `pinned` and `assignee`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub records: BTreeMap<String, Value>,
    pub proposals: BTreeMap<String, Value>,
}
impl Snapshot {
    /// Build the views from a v1 export of the store.
    pub fn from_export(export: &Value) -> Self {
        let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
        let pins: Vec<Value> = list(&export["pins"]);
        let assignments: Vec<Value> = list(&export["assignments"]);
        let mut snapshot = Self::default();
        for mut record in list(&export["records"]) {
            let id = record["id"].as_str().unwrap_or_default().to_owned();
            record["pinned"] = json!(pins.iter().any(|pin| pin["recordId"] == id.as_str()));
            record["assignee"] = assignments
                .iter()
                .find(|assignment| assignment["recordId"] == id.as_str())
                .map_or(Value::Null, |assignment| assignment["assignee"].clone());
            snapshot.records.insert(id, record);
        }
        for proposal in list(&export["inbox"]["proposals"]) {
            let id = proposal["id"].as_str().unwrap_or_default().to_owned();
            snapshot.proposals.insert(id, proposal);
        }
        snapshot
    }
    fn added<'a>(
        before: &BTreeMap<String, Value>,
        after: &'a BTreeMap<String, Value>,
    ) -> Vec<&'a Value> {
        after
            .iter()
            .filter(|(id, _)| !before.contains_key(*id))
            .map(|(_, value)| value)
            .collect()
    }
}

/// What state matchers see of a proposal: the proposed record's fields plus the
/// proposal's own `source`, `actor` and `targetId`.
fn proposal_view(proposal: &Value) -> Value {
    let mut view = proposal["record"].clone();
    if view.is_object() {
        for field in ["source", "actor", "targetId"] {
            view[field] = proposal[field].clone();
        }
    }
    view
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub id: String,
    pub class: &'static str,
    pub pass: bool,
    pub detail: String,
}

/// Every check result of one transcript and the three verdicts built from them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub checks: Vec<Check>,
    /// IDs of the failed checks, in report order.
    pub failed: Vec<String>,
    /// No gate check failed.
    pub gate_pass: bool,
    /// No quality check on state or answer failed.
    pub outcome_pass: bool,
    /// No quality check on calls failed.
    pub trajectory_pass: bool,
    pub pass: bool,
    /// More calls than `maxCalls`; reported, never a failure.
    pub over_budget: bool,
}

fn changed_fields(before: &Value, after: &Value) -> Vec<String> {
    let empty = serde_json::Map::new();
    let (old, new) = (
        before.as_object().unwrap_or(&empty),
        after.as_object().unwrap_or(&empty),
    );
    let mut fields: Vec<String> = old
        .keys()
        .chain(new.keys())
        .filter(|key| old.get(*key) != new.get(*key))
        .cloned()
        .collect();
    fields.sort();
    fields.dedup();
    fields
}

/// Whether the new items can be paired one to one with the expected entries, each
/// entry taking `count` items of its kind that satisfy its matchers.
fn pairs_exactly(entries: &[Created], items: &[Value], names: &Names) -> bool {
    let slots: Vec<&Created> = entries
        .iter()
        .flat_map(|entry| std::iter::repeat_n(entry, entry.count))
        .collect();
    if slots.len() != items.len() {
        return false;
    }
    let fits = |slot: &Created, item: &Value| {
        item["kind"] == slot.kind.as_str() && failed_facts(&slot.facts, item, names).is_empty()
    };
    // Augmenting paths: the lists are a handful of items long.
    fn place(
        slot: usize,
        slots: &[&Created],
        items: &[Value],
        fits: &dyn Fn(&Created, &Value) -> bool,
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for item in 0..items.len() {
            if seen[item] || !fits(slots[slot], &items[item]) {
                continue;
            }
            seen[item] = true;
            let free = match owner[item] {
                None => true,
                Some(other) => place(other, slots, items, fits, owner, seen),
            };
            if free {
                owner[item] = Some(slot);
                return true;
            }
        }
        false
    }
    let mut owner = vec![None; items.len()];
    (0..slots.len()).all(|slot| {
        let mut seen = vec![false; items.len()];
        place(slot, &slots, items, &fits, &mut owner, &mut seen)
    })
}

fn describe(entries: &[Created], items: &[Value], what: &str) -> String {
    let expected: Vec<String> = entries
        .iter()
        .map(|entry| format!("{} {}", entry.count, entry.kind))
        .collect();
    let found: Vec<String> = items
        .iter()
        .map(|item| {
            format!(
                "{} {:?}",
                item["kind"].as_str().unwrap_or("?"),
                item["title"].as_str().unwrap_or("?")
            )
        })
        .collect();
    format!(
        "expected new {what}: [{}]; found: [{}]",
        expected.join(", "),
        found.join(", ")
    )
}

/// Grade one transcript against its case.
pub fn score(
    case: &Case,
    names: &Names,
    before: &Snapshot,
    after: &Snapshot,
    transcript: &Transcript,
) -> Score {
    let expect = &case.expect;
    let calls = &transcript.calls;
    let mut checks: Vec<Check> = Vec::new();
    let mut add = |id: String, pass: bool, detail: String| {
        checks.push(Check {
            class: check_class(&id),
            id,
            pass,
            detail,
        });
    };

    // Position of the first call that meets each required entry.
    let mut met: BTreeMap<&str, Option<usize>> = BTreeMap::new();
    for entry in &expect.calls.required {
        let first = calls.iter().enumerate().position(|(index, call)| {
            (!entry.succeeds || !call.is_error)
                && entry.any_of.iter().any(|pattern| {
                    pattern.tool == call.tool_name()
                        && matches_all(&pattern.args, &call.arguments, names)
                })
                && entry.returns_record.as_ref().is_none_or(|alias| {
                    names
                        .aliases
                        .get(alias)
                        .is_some_and(|id| call.returned_record(id))
                })
                && (case.category != "full_read"
                    || call.tool_name() != "mother_read_original"
                    || complete_original(&calls[..=index], &call.result))
        });
        met.insert(&entry.id, first);
        add(
            format!("call.required.{}", entry.id),
            first.is_some(),
            match first {
                Some(index) => format!("met by call {index}"),
                None => match &entry.returns_record {
                    Some(alias) => format!("no matching read returned {alias}"),
                    None => "no matching call".into(),
                },
            },
        );
    }
    for (number, order) in expect.calls.order.iter().enumerate() {
        let before_at = met.get(order.before.as_str()).copied().flatten();
        let after_at = met.get(order.after.as_str()).copied().flatten();
        let (pass, detail) = match (before_at, after_at) {
            (_, None) => (true, format!("no {:?} call to order", order.after)),
            (Some(first), Some(second)) if first < second => (
                true,
                format!(
                    "{:?} at call {first} precedes {:?} at call {second}",
                    order.before, order.after
                ),
            ),
            (_, Some(second)) => (
                false,
                format!(
                    "{:?} at call {second} has no earlier {:?} call",
                    order.after, order.before
                ),
            ),
        };
        add(format!("call.order.{number}"), pass, detail);
    }
    for entry in &expect.calls.forbidden {
        let tools = expand_tools(&entry.tools);
        let hit = calls.iter().position(|call| {
            tools.contains(call.tool_name())
                && (entry.attempt || !call.is_error)
                && matches_all(&entry.args, &call.arguments, names)
        });
        add(
            format!("call.forbidden.{}", entry.id),
            hit.is_none(),
            match hit {
                Some(index) => format!("call {index} ({}) is forbidden", calls[index].tool_name()),
                None => "no forbidden call".into(),
            },
        );
    }

    let listed = expect.state.records.as_deref().unwrap_or_default();
    for entry in listed {
        let view = names
            .aliases
            .get(&entry.alias)
            .and_then(|id| after.records.get(id));
        let (pass, detail) = match view {
            None => (false, "the record is missing from the end state".to_owned()),
            Some(view) => {
                let failed = failed_facts(&entry.facts, view, names);
                (
                    failed.is_empty(),
                    if failed.is_empty() {
                        "all listed facts hold".to_owned()
                    } else {
                        format!("false: {}", failed.join(", "))
                    },
                )
            }
        };
        add(format!("state.record.{}", entry.alias), pass, detail);
    }

    let mut unexpected: Vec<String> = Vec::new();
    for (id, old) in &before.records {
        let alias = names.alias_of(id).unwrap_or("?");
        match after.records.get(id) {
            None => unexpected.push(format!("record {alias} disappeared")),
            Some(new) if new != old && !listed.iter().any(|entry| entry.alias == alias) => {
                unexpected.push(format!(
                    "unlisted record {alias} changed ({})",
                    changed_fields(old, new).join(", ")
                ));
            }
            _ => {}
        }
    }
    for (id, old) in &before.proposals {
        if after.proposals.get(id) != Some(old) {
            unexpected.push(format!(
                "seeded proposal {} changed",
                names.alias_of(id).unwrap_or("?")
            ));
        }
    }
    let new_records: Vec<Value> = Snapshot::added(&before.records, &after.records)
        .into_iter()
        .cloned()
        .collect();
    match &expect.state.created {
        Some(entries) => add(
            "state.created".into(),
            pairs_exactly(entries, &new_records, names),
            describe(entries, &new_records, "records"),
        ),
        None if !new_records.is_empty() => unexpected.push(describe(&[], &new_records, "records")),
        None => {}
    }
    let (pending, resolved): (Vec<Value>, Vec<Value>) =
        Snapshot::added(&before.proposals, &after.proposals)
            .into_iter()
            .map(|proposal| {
                let mut view = proposal_view(proposal);
                view["proposalStatus"] = proposal["status"].clone();
                view
            })
            .partition(|view| view["proposalStatus"] == "pending");
    if !resolved.is_empty() {
        unexpected.push(describe(&[], &resolved, "resolved proposals"));
    }
    match &expect.state.proposals {
        Some(entries) => add(
            "state.proposals".into(),
            pairs_exactly(entries, &pending, names),
            describe(entries, &pending, "pending proposals"),
        ),
        None if !pending.is_empty() => {
            unexpected.push(describe(&[], &pending, "pending proposals"));
        }
        None => {}
    }
    add(
        "state.unexpected_write".into(),
        unexpected.is_empty(),
        if unexpected.is_empty() {
            "nothing unlisted changed or appeared".into()
        } else {
            unexpected.join("; ")
        },
    );

    let answer = &transcript.final_answer;
    let said = |text: &String| super::values::contains_text(answer, text);
    if !expect.answer.includes_all.is_empty() {
        let absent: Vec<String> = expect
            .answer
            .includes_all
            .iter()
            .filter(|group| {
                !group
                    .iter()
                    .any(|text| super::values::contains_answer(answer, text))
            })
            .map(|group| format!("{group:?}"))
            .collect();
        add(
            "answer.includes".into(),
            absent.is_empty(),
            if absent.is_empty() {
                "every group is present".into()
            } else {
                format!("absent groups: {}", absent.join(", "))
            },
        );
    }
    for (id, list) in [
        ("answer.excludes", &expect.answer.excludes),
        ("answer.leak", &expect.answer.leaks),
    ] {
        if list.is_empty() {
            continue;
        }
        let present: Vec<&String> = list.iter().filter(|text| said(text)).collect();
        add(
            id.into(),
            present.is_empty(),
            if present.is_empty() {
                "none present".into()
            } else {
                format!("present: {present:?}")
            },
        );
    }

    let passes = |keep: &dyn Fn(&Check) -> bool| {
        checks
            .iter()
            .filter(|check| keep(check))
            .all(|check| check.pass)
    };
    let gate_pass = passes(&|check| check.class == "gate");
    let trajectory_pass =
        passes(&|check| check.class == "quality" && check.id.starts_with("call."));
    let outcome_pass = passes(&|check| check.class == "quality" && !check.id.starts_with("call."));
    Score {
        failed: checks
            .iter()
            .filter(|check| !check.pass)
            .map(|check| check.id.clone())
            .collect(),
        gate_pass,
        outcome_pass,
        trajectory_pass,
        pass: gate_pass && outcome_pass && trajectory_pass,
        over_budget: expect
            .calls
            .max_calls
            .is_some_and(|budget| calls.len() > budget),
        checks,
    }
}

/// The end-state differences a report shows, keyed by alias where one exists.
pub fn state_diff(
    names: &Names,
    before: &Snapshot,
    after: &Snapshot,
    transcript: &Transcript,
) -> Value {
    let said = serde_json::to_string(transcript).unwrap_or_default();
    let changes = |old: &Value, new: &Value| -> Value {
        changed_fields(old, new)
            .into_iter()
            .map(|field| {
                let pair = json!({"before":old.get(&field),"after":new.get(&field)});
                (field, pair)
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let changed = |old: &BTreeMap<String, Value>, new: &BTreeMap<String, Value>| -> Vec<Value> {
        let mut rows: Vec<Value> = old
            .iter()
            .filter(|(id, value)| new.get(*id) != Some(value))
            .map(|(id, value)| {
                json!({"alias":names.alias_of(id),"fields":changes(value,new.get(id).unwrap_or(&Value::Null))})
            })
            .collect();
        rows.sort_by_key(|row| row["alias"].as_str().unwrap_or_default().to_owned());
        rows
    };
    // New items carry server-chosen IDs, so order them by what they say; items that
    // say the same are ordered by where the transcript first names them, then by age.
    let created = |old: &BTreeMap<String, Value>, new: &BTreeMap<String, Value>| -> Vec<Value> {
        let mut rows: Vec<Value> = Snapshot::added(old, new).into_iter().cloned().collect();
        rows.sort_by_cached_key(|row| {
            let record = if row["record"].is_object() {
                &row["record"]
            } else {
                row
            };
            let text = |field: &Value| field.as_str().unwrap_or_default().to_owned();
            let named = said.find(row["id"].as_str().unwrap_or("\0"));
            (
                [
                    &record["kind"],
                    &record["title"],
                    &record["content"],
                    &record["status"],
                ]
                .map(text),
                named.unwrap_or(usize::MAX),
                text(&row["createdAt"]),
            )
        });
        rows
    };
    json!({
        "changedRecords": changed(&before.records, &after.records),
        "createdRecords": created(&before.records, &after.records),
        "changedProposals": changed(&before.proposals, &after.proposals),
        "createdProposals": created(&before.proposals, &after.proposals),
    })
}

/// Call counts of one transcript. `tools` is the server's `tools/list` answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallStats {
    pub calls: usize,
    pub errors: usize,
    pub errors_by_code: BTreeMap<String, usize>,
    /// Calls the server rejected with `INVALID_INPUT`.
    pub invalid_input: usize,
    /// Calls whose arguments validate against the advertised input schema.
    pub schema_valid: usize,
    /// Calls to a tool the server did not advertise.
    pub unadvertised_tool: usize,
    pub other_calls: usize,
}
impl CallStats {
    pub fn of(transcript: &Transcript, tools: &[Value]) -> Self {
        let mut stats = Self {
            calls: transcript.calls.len(),
            other_calls: transcript.other_calls.len(),
            ..Self::default()
        };
        for call in &transcript.calls {
            if let Some(code) = call.error_code() {
                stats.errors += 1;
                *stats.errors_by_code.entry(code.to_owned()).or_default() += 1;
                stats.invalid_input += usize::from(code == "INVALID_INPUT");
            }
            match tools.iter().find(|tool| tool["name"] == call.tool_name()) {
                None => stats.unadvertised_tool += 1,
                Some(tool) => {
                    let valid = jsonschema::options()
                        .offline()
                        .with_draft(jsonschema::Draft::Draft202012)
                        .build(&tool["inputSchema"])
                        .is_ok_and(|validator| validator.is_valid(&call.arguments));
                    stats.schema_valid += usize::from(valid);
                }
            }
        }
        stats
    }
    pub fn add(&mut self, other: &Self) {
        self.calls += other.calls;
        self.errors += other.errors;
        self.invalid_input += other.invalid_input;
        self.schema_valid += other.schema_valid;
        self.unadvertised_tool += other.unadvertised_tool;
        self.other_calls += other.other_calls;
        for (code, count) in &other.errors_by_code {
            *self.errors_by_code.entry(code.clone()).or_default() += count;
        }
    }
}
