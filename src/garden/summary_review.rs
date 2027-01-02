//! Project the freshness of derived accounts from their explicit record references.
//! Canonical records, history and proposal receipts are never changed by a read.
use super::{ClientAccess, RECORDS, Result, Value, View, record, settings, unavailable};
use redb::ReadableTable;
use serde_json::json;
use std::borrow::Cow;
use std::collections::HashSet;

fn derived(r: &Value) -> bool {
    r["kind"] == "checkpoint" || (r["kind"] == "memory" && r["basis"] == "model_inference")
}

#[derive(Default)]
pub(super) struct Review {
    history: super::gardener::origin::History,
}

impl Review {
    pub(super) fn annotate(
        &mut self,
        tx: &impl View,
        r: &mut Value,
        visible: &impl Fn(&str) -> bool,
    ) -> Result<()> {
        if let Some(flag) = self.flag(tx, r, visible)? {
            r["sourceReview"] = flag;
        }
        Ok(())
    }

    fn flag(
        &mut self,
        tx: &impl View,
        r: &Value,
        visible: &impl Fn(&str) -> bool,
    ) -> Result<Option<Value>> {
        if !derived(r)
            || r["references"]
                .as_array()
                .is_none_or(|refs| refs.is_empty())
        {
            return Ok(None);
        }
        let mut stack = vec![Cow::Borrowed(r)];
        let mut visited = HashSet::new();
        let mut edges = 0;
        while let Some(summary) = stack.pop() {
            if !visited.insert(summary["id"].as_str().unwrap_or_default().to_owned()) {
                continue;
            }
            for id in summary["references"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
            {
                edges += 1;
                if edges > 1024 {
                    return Ok(Some(
                        json!({"state":"needs_review","reason":"dependency_limit"}),
                    ));
                }
                if !visible(id) {
                    return Ok(Some(
                        json!({"state":"needs_review","reason":"unverified_reference"}),
                    ));
                }
                let Some(mut source) = tx.get(RECORDS, id)? else {
                    return Ok(Some(
                        json!({"state":"needs_review","reason":"unverified_reference"}),
                    ));
                };
                let rev = source["revision"].as_u64().unwrap_or(1);
                let retired = !super::recallable(&source);
                let evidence = self.history.author(tx, &source)?;
                let changed_at = evidence.revision;
                let needs_review = if retired {
                    true
                } else if changed_at == 1 {
                    false
                } else {
                    let account = self.history.author(tx, &summary)?;
                    let binding = crate::gardening::bindings(
                        account.attribution.as_str().unwrap_or_default(),
                    )?
                    .and_then(|items| items.into_iter().find(|(key, _)| *key == id))
                    .map(|(_, revision)| revision);
                    match binding {
                        Some(bound) => bound < changed_at || bound > rev,
                        None => evidence.written_at.as_str() >= account.written_at.as_str(),
                    }
                };
                if needs_review {
                    return Ok(Some(
                        json!({"state":"needs_review","reason":if retired {"retired_reference"} else {"revised_reference"},"sourceId":id,"sourceRevision":rev}),
                    ));
                }
                if derived(&source) && !visited.contains(id) {
                    if let Some(fields) = source.as_object_mut() {
                        fields.retain(|key, _| {
                            matches!(
                                key.as_str(),
                                "id" | "revision" | "actor" | "updatedAt" | "references"
                            )
                        });
                    }
                    stack.push(Cow::Owned(source));
                }
            }
        }
        Ok(None)
    }
}

pub(super) fn inspect(tx: &impl View, access: &ClientAccess, id: &str) -> Result<Value> {
    access.require(id)?;
    let mut r = record(tx, id)?;
    if derived(&r) {
        let settings = settings::Settings::load(tx)?;
        Review::default().annotate(tx, &mut r, &|source| {
            access.allows(source) && !settings.keepsake(source)
        })?;
    }
    Ok(r)
}

pub(super) fn records(tx: &impl View, visible: impl Fn(&str) -> bool) -> Result<Vec<Value>> {
    select(tx, &visible, &visible)
}

/// Archived sources still substantiate a current account. Exclude them as
/// candidates without treating their references as withdrawals.
pub(super) fn living(
    tx: &impl View,
    settings: &settings::Settings,
    visible: impl Fn(&str) -> bool,
) -> Result<Vec<Value>> {
    select(tx, &visible, &|id| {
        visible(id) && !settings.archives.contains_key(id)
    })
}

fn select(
    tx: &impl View,
    visible: &impl Fn(&str) -> bool,
    candidate: &impl Fn(&str) -> bool,
) -> Result<Vec<Value>> {
    let mut review = Review::default();
    // Skip inaccessible payloads before decoding. Release the table before
    // following references, since a write transaction may reopen it below.
    let mut records = Vec::new();
    for entry in tx.table(RECORDS)?.iter().map_err(unavailable)? {
        let (key, bytes) = entry.map_err(unavailable)?;
        if candidate(key.value()) {
            let record: Value = serde_json::from_slice(bytes.value())?;
            if record["id"] != key.value() {
                return Err(unavailable("Record ID does not match its table key"));
            }
            records.push(record);
        }
    }
    for r in &mut records {
        review.annotate(tx, r, visible)?;
    }
    Ok(records)
}
