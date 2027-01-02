//! Check the activity log against the native write, proposal and undo receipts during backup.
use super::super::origin;
use super::{
    Event, INBOX_OPERATIONS, MAX, OPERATIONS, Result, Snapshot, Status, V1_META, Value, View,
    contracts, get, inbox, integer, invalid, json, last, lookup_key, not_found, operation_key,
    record, string,
};
use std::collections::HashMap;

#[derive(Default)]
pub(in super::super::super) struct Revisions(HashMap<String, HashMap<u64, String>>);

fn revision_hash(actor: &str, at: &str, tags: &Value) -> String {
    contracts::hash(&contracts::canonical(&json!([
        actor,
        at,
        tags["tags"],
        tags["tagAliases"]
    ])))
}

impl Revisions {
    fn observe(&mut self, id: &str, state: &Snapshot) -> Result<()> {
        let hash = revision_hash(&state.actor, &state.updated_at, &state.tags);
        if let Some(old) = self
            .0
            .entry(id.into())
            .or_default()
            .insert(state.revision, hash.clone())
            && old != hash
        {
            return Err(invalid(
                "Gardening actions disagree about the same revision.",
            ));
        }
        Ok(())
    }

    pub(in super::super::super) fn verify(&self, r: &Value) -> Result<()> {
        if let Some(versions) = self.0.get(string(r, "id")?)
            && let Some(expected) = versions.get(&integer(r, "revision", 1, MAX)?)
            && *expected != revision_hash(string(r, "actor")?, string(r, "updatedAt")?, r)
        {
            return Err(invalid(
                "Gardening history disagrees with a retained record revision.",
            ));
        }
        Ok(())
    }
}

fn verify_change(e: &Event, op: &Value, before: &Snapshot, after: &Snapshot) -> Result<()> {
    let mismatch = || invalid("Gardening metadata disagrees with the committed change.");
    let mut expected = before.clone();
    expected.curation_revision = after.curation_revision;
    let receipt = &op["receipt"];
    let item = &op["request"]["lifecycle"]["items"][0];
    let action = e.action.as_str();
    if matches!(action, "create_tag" | "edit_tags" | "merge_tags") {
        let r = &receipt["record"];
        expected.actor = e.actor.clone();
        expected.updated_at = string(r, "updatedAt")?.into();
        expected.revision = after.revision;
        expected.tags = json!({});
        crate::tags::copy(r, &mut expected.tags);
        if expected.tags == before.tags {
            return Err(mismatch());
        }
    } else {
        let verb = if action == "consolidate" {
            "archive"
        } else {
            action
        };
        let result = &receipt["lifecycle"]["items"][0];
        if receipt["lifecycle"]["action"] != verb
            || result["curationRevision"] != after.curation_revision
            || result["revision"] != after.revision
        {
            return Err(mismatch());
        }
        match action {
            "archive" | "consolidate" => {
                if serde_json::to_value(&after.archive)?
                    != json!({"archivedBy":e.actor,
                    "archivedAt":receipt["committedAt"],"reason":item["reason"]})
                {
                    return Err(mismatch());
                }
                expected.archive.clone_from(&after.archive);
                if action == "consolidate" {
                    expected.primary =
                        Some(serde_json::from_value(item["consolidatedInto"].clone())?);
                }
            }
            "restore" => expected.archive = None,
            "classify" => expected.space = Some(serde_json::from_value(item["space"].clone())?),
            "link" => {
                expected
                    .related
                    .insert(string(&item["relatedTo"], "id")?.into());
            }
            "unlink" => {
                expected.related.remove(string(&item["relatedTo"], "id")?);
            }
            "reindex" => {}
            _ => return Err(mismatch()),
        }
        let peer = item
            .get("relatedTo")
            .or_else(|| item.get("consolidatedInto"));
        if e.related_id.as_deref() != peer.and_then(|p| p["id"].as_str())
            || e.related_version.as_ref().map(|r| r.revision)
                != peer.and_then(|p| p["expectedRevision"].as_u64())
        {
            return Err(mismatch());
        }
    }
    if expected != *after {
        return Err(mismatch());
    }
    Ok(())
}

pub(in super::super::super) fn audit_operation(
    tx: &impl View,
    workspace: &Value,
    op: &Value,
) -> Result<()> {
    let request = &op["request"];
    let event = get(tx, integer(request, "activityId", 1, MAX)?)?;
    let mut header = event.header();
    header["activityId"] = json!(event.activity_id);
    header["inputHash"] = json!(event.request_hash);
    let receipt = json!({"operationId":event.operation_id,"generation":event.generation,"gardening":event.summary()});
    let expected = json!({"generation":event.generation,"actor":event.actor,"operationId":event.operation_id,
        "family":"gardening","requestHash":contracts::hash(&contracts::canonical(&header)),"request":header,"receipt":receipt});
    if workspace["id"] != event.workspace_id
        || !matches!(event.status, Status::Undone | Status::Conflict)
        || *op != expected
    {
        return Err(invalid("Invalid gardening outcome receipt."));
    }
    Ok(())
}

pub(in super::super::super) fn audit(tx: &impl View, workspace: &Value) -> Result<Revisions> {
    let mut revisions = Revisions::default();
    let count = last(tx)?;
    let mut events = 0;
    let mut pointers = 0;
    let mut origins = 0_i64;
    for k in tx.keys(V1_META)? {
        if k.starts_with("gardeningActivity/") {
            events += 1;
        }
        if k.starts_with("gardeningOperation/") {
            pointers += 1;
        }
        if k.starts_with("gardeningText/") {
            origins += 1;
        }
    }
    if events != count || pointers != count {
        return Err(invalid("Incomplete gardening history."));
    }
    for id in 1..=count {
        let e = get(tx, id)?;
        contracts::id(&e.generation)?;
        contracts::id(&e.operation_id)?;
        contracts::id(&e.record_id)?;
        contracts::timestamp(&e.at)?;
        let k = operation_key(&e.generation, &e.actor, &e.operation_id);
        let op = tx
            .get(OPERATIONS, &k)?
            .or(tx.get(INBOX_OPERATIONS, &k)?)
            .ok_or_else(not_found)?;
        let committed = matches!(e.status, Status::Committed | Status::Undone);
        if e.activity_id != id
            || e.workspace_id != workspace["id"]
            || e.actor != op["actor"]
            || e.generation != op["generation"]
            || e.operation_id != op["operationId"]
            || e.reason.is_some() == committed
            || !contracts::hex_digest(&e.request_hash)
            || (e.actor != inbox::OWNER && !contracts::valid_client(&e.actor))
            || tx.get(
                V1_META,
                &lookup_key(&e.generation, &e.actor, &e.operation_id),
            )? != Some(json!(id))
            || e.before.is_some() != committed
            || e.after.is_some() != committed
            || (e.status == Status::PendingReview) != e.proposal_id.is_some()
            || e.review_curation.is_some()
                != (e.status == Status::PendingReview
                    && matches!(e.action.as_str(), "create_tag" | "edit_tags" | "merge_tags"))
            || (e.status == Status::Undone
                || (e.actor == inbox::OWNER && e.status == Status::Conflict))
                != e.undo_of.is_some()
            || (committed && e.related_id.is_some()) != e.related_version.is_some()
            || e.proposal_id.as_deref() != op["receipt"]["proposal"]["id"].as_str()
        {
            return Err(invalid("Invalid gardening activity."));
        }
        let current = record(tx, &e.record_id)?;
        if let Some(peer) = e.related_id.as_ref() {
            record(tx, peer)?;
        }
        if let Some(source) = e.undo_of {
            if source >= id || e.actor != inbox::OWNER {
                return Err(invalid("Invalid gardening reversal."));
            }
            let original = get(tx, source)?;
            if original.status != Status::Committed
                || original.record_id != e.record_id
                || original.policy_revision != e.policy_revision
                || original.generation != e.generation
                || original.action != e.action
                || original.related_id != e.related_id
                || (e.status == Status::Undone
                    && (original.after != e.before
                        || original.related_version != e.related_version))
            {
                return Err(invalid(
                    "Gardening reversal disagrees with the original operation.",
                ));
            }
            if let (Some(mut expected), Some(after)) = (original.before, &e.after) {
                expected.revision = after.revision;
                expected.curation_revision = after.curation_revision;
                expected.actor.clone_from(&after.actor);
                expected.updated_at.clone_from(&after.updated_at);
                if expected != *after {
                    return Err(invalid(
                        "Gardening reversal did not restore the original metadata.",
                    ));
                }
            }
        }
        if let (Some(a), Some(b)) = (&e.before, &e.after) {
            if e.status == Status::Committed {
                verify_change(&e, &op, a, b)?;
            }
            let tag = matches!(e.action.as_str(), "create_tag" | "edit_tags" | "merge_tags");
            if tag {
                origin::verify(tx, &op["receipt"]["record"], &a.actor, &a.updated_at)?;
                origins -= 1;
            }
            if a.revision == 0
                || b.revision > integer(&current, "revision", 1, MAX)?
                || a.revision.checked_add(u64::from(tag)) != Some(b.revision)
                || a.curation_revision.checked_add(u64::from(!tag)) != Some(b.curation_revision)
                || (tag
                    && (op["receipt"]["record"]["id"] != e.record_id
                        || op["receipt"]["record"]["revision"] != b.revision))
                || (!tag
                    && e.status == Status::Committed
                    && op["receipt"]["lifecycle"]["items"][0]["id"] != e.record_id)
            {
                return Err(invalid("Invalid gardening revision history."));
            }
            for snapshot in [a, b] {
                snapshot.destination.validate()?;
                revisions.observe(&e.record_id, snapshot)?;
                contracts::strict(&snapshot.tags, &["tags", "tagAliases"])?;
                let mut tags = snapshot.tags.clone();
                crate::tags::normalize(&mut tags)?;
                if tags != snapshot.tags {
                    return Err(invalid("Invalid gardening tag snapshot."));
                }
            }
        }
    }
    if origins != 0 {
        return Err(invalid("Unmatched gardening attribution."));
    }
    Ok(revisions)
}
