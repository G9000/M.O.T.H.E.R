//! An append-only index over native operations. Only metadata needed for undo is retained here.
use super::super::{
    ADMISSIONS, Auth, GardenStore, INBOX_OPERATIONS, OPERATIONS, PINS, PROPOSALS, Result, V1_META,
    Value, View, Write, WriteOrigin, archive, check_family, contracts, curation, identity, inbox,
    integer, invalid, key, memory_controls, not_found, operation_key, persist_inbox_operation, put,
    record, reused, settings::Settings, string, unavailable, write_transaction,
};
use super::{Effective, Target};
use crate::{capture::Space, error::Error, memory_controls::Destination};
use redb::{Durability, ReadableDatabase, WriteTransaction};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

const SEQUENCE: &str = "gardeningSequence";
const MAX: u64 = 9_007_199_254_740_991;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in super::super) struct Snapshot {
    revision: u64,
    actor: String,
    updated_at: String,
    curation_revision: u64,
    pinned: bool,
    tags: Value,
    space: Option<Space>,
    related: BTreeSet<String>,
    archive: Option<archive::Entry>,
    primary: Option<archive::Primary>,
    destination: Destination,
}

pub(super) fn snapshot(tx: &impl View, id: &str) -> Result<Snapshot> {
    let r = record(tx, id)?;
    let mut tags = json!({});
    crate::tags::copy(&r, &mut tags);
    let settings = Settings::load(tx)?;
    Ok(Snapshot {
        revision: integer(&r, "revision", 1, MAX)?,
        actor: string(&r, "actor")?.into(),
        updated_at: string(&r, "updatedAt")?.into(),
        curation_revision: curation::revision(tx, id)?,
        pinned: tx.get(PINS, id)?.is_some(),
        tags,
        space: settings.spaces.get(id).copied(),
        related: settings.related.get(id).cloned().unwrap_or_default(),
        archive: settings.archives.get(id).cloned(),
        primary: settings.consolidated_into.get(id).cloned(),
        destination: memory_controls::destinations(tx)?(&r),
    })
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RelatedVersion {
    revision: u64,
    curation_revision: u64,
    destination: Destination,
}

fn related_version(tx: &impl View, id: &str) -> Result<RelatedVersion> {
    let r = record(tx, id)?;
    Ok(RelatedVersion {
        revision: integer(&r, "revision", 1, MAX)?,
        curation_revision: curation::revision(tx, id)?,
        destination: memory_controls::destinations(tx)?(&r),
    })
}

#[derive(Serialize, Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Status {
    Committed,
    PendingReview,
    Conflict,
    Undone,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Event {
    activity_id: u64,
    workspace_id: String,
    generation: String,
    operation_id: String,
    actor: String,
    policy_revision: u64,
    request_hash: String,
    action: String,
    pub record_id: String,
    related_id: Option<String>,
    related_version: Option<RelatedVersion>,
    at: String,
    status: Status,
    reason: Option<String>,
    before: Option<Snapshot>,
    after: Option<Snapshot>,
    proposal_id: Option<String>,
    review_curation: Option<u64>,
    undo_of: Option<u64>,
}

fn event_key(id: u64) -> String {
    format!("gardeningActivity/{id:016}")
}

fn lookup_key(generation: &str, actor: &str, operation: &str) -> String {
    format!(
        "gardeningOperation/{}",
        operation_key(generation, actor, operation)
    )
}

fn last(tx: &impl View) -> Result<u64> {
    match tx.get(V1_META, SEQUENCE)? {
        None => Ok(0),
        Some(v) => v
            .as_u64()
            .filter(|n| *n <= MAX)
            .ok_or_else(|| invalid("Invalid gardening activity sequence.")),
    }
}

fn get(tx: &impl View, id: u64) -> Result<Event> {
    Ok(serde_json::from_value(
        tx.get(V1_META, &event_key(id))?.ok_or_else(not_found)?,
    )?)
}

fn find(tx: &impl View, generation: &str, actor: &str, operation: &str) -> Result<Option<Event>> {
    tx.get(V1_META, &lookup_key(generation, actor, operation))?
        .map(|v| {
            get(
                tx,
                v.as_u64()
                    .ok_or_else(|| invalid("Invalid gardening activity pointer."))?,
            )
        })
        .transpose()
}

impl Event {
    pub fn new(
        auth: &Auth,
        tool: &str,
        args: &Value,
        policy: &Effective,
        targets: &[Target<'_>],
    ) -> Result<Self> {
        let target = targets
            .first()
            .ok_or_else(|| invalid("A gardening target is required."))?;
        let action = match tool {
            "mother_create_tag" => "create_tag",
            "mother_tag_record" => "edit_tags",
            "mother_merge_tags" => "merge_tags",
            "mother_archive_memory" if target.peer.is_some() => "consolidate",
            "mother_archive_memory" => "archive",
            "mother_restore_memory" => "restore",
            "mother_propose_memory_archive" => "review_batch",
            "mother_organize_memory" => string(&args["lifecycle"], "action")?,
            _ => return Err(invalid("Unknown gardening operation.")),
        };
        Ok(Self {
            activity_id: 0,
            workspace_id: string(args, "workspaceId")?.into(),
            generation: string(args, "generation")?.into(),
            operation_id: string(args, "operationId")?.into(),
            actor: auth.client_id.clone(),
            policy_revision: policy.revision,
            request_hash: contracts::hash(&contracts::canonical(&json!([
                tool,
                args,
                auth.conversation_id
            ]))),
            action: action.into(),
            record_id: target.id.into(),
            related_id: target.peer.map(str::to_owned),
            related_version: None,
            at: String::new(),
            status: Status::Committed,
            reason: None,
            before: None,
            after: None,
            proposal_id: None,
            review_curation: None,
            undo_of: None,
        })
    }

    fn summary(&self) -> Value {
        json!({"activityId":self.activity_id,"status":self.status,"action":self.action,
            "actor":self.actor,"policyRevision":self.policy_revision,"reason":self.reason,"at":self.at})
    }

    fn append(&mut self, tx: &WriteTransaction, store: &GardenStore) -> Result<()> {
        let index = lookup_key(&self.generation, &self.actor, &self.operation_id);
        self.activity_id = last(tx)?
            .checked_add(1)
            .filter(|id| *id <= MAX)
            .ok_or_else(|| invalid("Gardening activity is full."))?;
        self.at = store
            .clock
            .now()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let key = event_key(self.activity_id);
        if tx.get(V1_META, &key)?.is_some() || tx.get(V1_META, &index)?.is_some() {
            return Err(reused());
        }
        put(tx, V1_META, &key, &serde_json::to_value(&*self)?)?;
        put(tx, V1_META, &index, &json!(self.activity_id))?;
        put(tx, V1_META, SEQUENCE, &json!(self.activity_id))
    }

    pub fn save(
        mut self,
        tx: &WriteTransaction,
        store: &GardenStore,
        receipt: &Value,
        before: Option<Snapshot>,
        reason: Option<&str>,
    ) -> Result<()> {
        if let Some(reason) = reason {
            self.status = Status::PendingReview;
            self.reason = Some(reason.into());
            self.proposal_id = Some(string(&receipt["proposal"], "id")?.into());
            if matches!(
                self.action.as_str(),
                "create_tag" | "edit_tags" | "merge_tags"
            ) {
                self.review_curation = Some(curation::revision(tx, &self.record_id)?);
            }
        } else {
            self.before = before;
            self.after = Some(snapshot(tx, &self.record_id)?);
            self.related_version = self
                .related_id
                .as_deref()
                .map(|id| related_version(tx, id))
                .transpose()?;
        }
        self.append(tx, store)
    }

    fn can_undo(&self, tx: &impl View, workspace: &Value) -> Result<bool> {
        Ok(self.status == Status::Committed
            && self.generation == workspace["generation"]
            && (self.action != "reindex"
                || super::index::Requests::load(tx)?.matches(
                    &self.record_id,
                    &self.actor,
                    &self.operation_id,
                ))
            && self.after == Some(snapshot(tx, &self.record_id)?)
            && self.related_version
                == self
                    .related_id
                    .as_deref()
                    .map(|id| related_version(tx, id))
                    .transpose()?)
    }

    fn header(&self) -> Value {
        json!({"workspaceId":self.workspace_id,"generation":self.generation,"operationId":self.operation_id})
    }

    fn retain_outcome(&self, tx: &WriteTransaction) -> Result<()> {
        let mut request = self.header();
        request["activityId"] = json!(self.activity_id);
        request["inputHash"] = json!(self.request_hash);
        let receipt = json!({"operationId":self.operation_id,"generation":self.generation,"gardening":self.summary()});
        put(tx, V1_META, "inbox", &json!(true))?;
        persist_inbox_operation(tx, &self.actor, "gardening", &request, &receipt)
    }
}

pub(in super::super) fn stale_review(tx: &impl View, proposal: &Value) -> Result<bool> {
    if proposal["status"] != "pending" || proposal["targetId"].is_null() {
        return Ok(false);
    }
    let Some(key) = tx.optional_get(ADMISSIONS, string(proposal, "id")?)? else {
        return Ok(false);
    };
    let op = tx
        .get(INBOX_OPERATIONS, key.as_str().ok_or_else(not_found)?)?
        .ok_or_else(not_found)?;
    let event = find(
        tx,
        string(&op, "generation")?,
        string(&op, "actor")?,
        string(&op, "operationId")?,
    )?;
    if let Some(expected) = event.and_then(|e| e.review_curation) {
        return Ok(curation::revision(tx, string(proposal, "targetId")?)? != expected);
    }
    Ok(false)
}

pub(in super::super) fn decorate(tx: &impl View, auth: &Auth, receipt: &mut Value) -> Result<()> {
    if let Some(event) = find(
        tx,
        string(receipt, "generation")?,
        &auth.client_id,
        string(receipt, "operationId")?,
    )? {
        let mut p = super::principal(tx, auth, "read")?;
        let policy = super::policy::load(tx, &auth.client_id, &p)?;
        if !policy.current_grant() {
            return Err(not_found());
        }
        memory_controls::narrow(tx, auth, &mut p)?;
        let classify = memory_controls::destinations(tx)?;
        for id in std::iter::once(event.record_id.as_str()).chain(event.related_id.as_deref()) {
            p.access.require(id)?;
            let r = record(tx, id)?;
            if !policy.includes(&classify(&r)) || super::excluded(&r) {
                return Err(not_found());
            }
        }
        receipt["gardening"] = event.summary();
    }
    Ok(())
}

pub(super) fn replay(tx: &WriteTransaction, auth: &Auth, event: &Event) -> Result<Option<Value>> {
    let Some(prior) = find(tx, &event.generation, &event.actor, &event.operation_id)? else {
        return Ok(None);
    };
    if event.request_hash != prior.request_hash {
        return Err(reused());
    }
    if prior.status == Status::Conflict {
        return Err(Error::domain(
            "CONFLICT",
            "This operation stopped on a revision conflict. Read the current memory and use a new operation ID.",
        ));
    }
    let k = operation_key(&event.generation, &event.actor, &event.operation_id);
    let op = tx
        .get(OPERATIONS, &k)?
        .or(tx.get(INBOX_OPERATIONS, &k)?)
        .ok_or_else(not_found)?;
    let mut receipt = memory_controls::scoped_receipt(tx, auth, op["receipt"].clone())?;
    let p = super::principal(tx, auth, "read")?;
    p.access.receipt(&auth.client_id, &mut receipt)?;
    receipt["gardening"] = prior.summary();
    Ok(Some(receipt))
}

pub(super) fn conflict(
    tx: WriteTransaction,
    store: &GardenStore,
    auth: &Auth,
    destination: Option<&Destination>,
    mut event: Event,
) -> Result<()> {
    let header = event.header();
    check_family(&tx, &event.actor, &header, "v1_gardening")?;
    let k = key(&header, &event.actor)?;
    if tx.get(OPERATIONS, &k)?.is_some() || tx.get(INBOX_OPERATIONS, &k)?.is_some() {
        return Err(reused());
    }
    memory_controls::bind_operation(&tx, auth, &header, destination)?;
    event.status = Status::Conflict;
    event.reason = Some("revision_conflict".into());
    event.append(&tx, store)?;
    event.retain_outcome(&tx)?;
    tx.commit().map_err(unavailable)
}

pub(super) fn page(
    tx: &impl View,
    workspace: &Value,
    before: Option<u64>,
) -> Result<(Vec<Value>, Option<u64>)> {
    let top = last(tx)?.min(before.unwrap_or(u64::MAX).saturating_sub(1));
    let start = top.saturating_sub(24).max(1);
    let mut items = Vec::new();
    for id in (start..=top).rev() {
        let event = get(tx, id)?;
        let mut item = event.summary();
        item["operationId"] = json!(event.operation_id);
        item["recordId"] = json!(event.record_id);
        item["relatedId"] = json!(event.related_id);
        item["proposalId"] = json!(event.proposal_id);
        if let Some(id) = event.proposal_id.as_deref() {
            let proposal = tx.get(PROPOSALS, id)?.ok_or_else(not_found)?;
            item["proposalStatus"] = proposal["status"].clone();
        }
        item["undoOf"] = json!(event.undo_of);
        let current = record(tx, &event.record_id)?;
        if super::excluded(&current)
            || event
                .related_id
                .as_deref()
                .map(|peer| record(tx, peer))
                .transpose()?
                .as_ref()
                .is_some_and(super::excluded)
        {
            item["title"] = json!("Withheld memory");
            item["canUndo"] = json!(false);
            items.push(item);
            continue;
        }
        item["title"] = if super::super::view::memory_space(&current) == Space::Working {
            json!("Working note")
        } else {
            current["title"].clone()
        };
        item["canUndo"] = json!(event.can_undo(tx, workspace)?);
        if let (Some(a), Some(b)) = (&event.before, &event.after) {
            let overview = |v: &Snapshot| {
                json!({"revision":v.revision,"curationRevision":v.curation_revision,
                "tags":v.tags["tags"],"tagAliases":v.tags["tagAliases"],"space":v.space,"related":v.related,
                "archived":v.archive.is_some(),"archiveReason":v.archive.as_ref().map(|entry| &entry.reason),"primary":v.primary})
            };
            item["before"] = overview(a);
            item["after"] = overview(b);
        }
        items.push(item);
    }
    Ok((items, (start > 1).then_some(start)))
}

fn restore<T>(map: &mut std::collections::BTreeMap<String, T>, id: &str, value: Option<T>) {
    if let Some(value) = value {
        map.insert(id.into(), value);
    } else {
        map.remove(id);
    }
}

fn changed() -> Error {
    Error::domain(
        "CONFLICT",
        "The memory or its curation changed. Refresh activity before undoing.",
    )
}

impl GardenStore {
    /// Resolve one logged exception for the signed-in owner, with both sides of each change.
    pub fn gardening_exception(&self, activity_id: u64) -> Result<Value> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        let event = get(&tx, activity_id)?;
        let id = event.proposal_id.as_deref().ok_or_else(not_found)?;
        let proposal = tx.get(PROPOSALS, id)?.ok_or_else(not_found)?;
        let mut details =
            super::super::full_proposal(&tx, proposal, &super::super::ClientAccess::default())?;
        if let Some(items) = details["lifecycle"]["items"].as_array() {
            let mut records = Vec::new();
            let mut seen = BTreeSet::new();
            for item in items {
                for source in [item, &item["relatedTo"], &item["consolidatedInto"]] {
                    if let Some(record_id) = source["id"].as_str()
                        && seen.insert(record_id)
                    {
                        records.push(record(&tx, record_id)?);
                    }
                }
            }
            details["currentRecords"] = json!(records);
        }
        Ok(details)
    }

    /// Undo a committed action only while its complete post-state is still current.
    pub fn undo_gardening(&self, request: Value) -> Result<Value> {
        contracts::strict(
            &request,
            &["workspaceId", "generation", "operationId", "activityId"],
        )?;
        let operation = string(&request, "operationId")?;
        contracts::id(operation)?;
        let id = integer(&request, "activityId", 1, MAX)?;
        let mut tx = self.db.begin_write().map_err(unavailable)?;
        tx.set_durability(Durability::Immediate)
            .map_err(unavailable)?;
        let workspace = identity(&tx, &request)?;
        curation::ensure_unused(&tx, &request)?;
        let generation = string(&request, "generation")?;
        let hash = contracts::hash(&contracts::canonical(&request));
        if let Some(event) = find(&tx, generation, inbox::OWNER, operation)? {
            if event.request_hash != hash || event.undo_of != Some(id) {
                return Err(reused());
            }
            if event.status == Status::Conflict {
                return Err(changed());
            }
            return Ok(
                json!({"operationId":operation,"generation":generation,"gardening":event.summary()}),
            );
        }
        let event = get(&tx, id)?;
        if event.status != Status::Committed || event.generation != generation {
            return Err(changed());
        }
        let current = event.can_undo(&tx, &workspace)?;
        let record_id = &event.record_id;
        let after = event.after.ok_or_else(changed)?;
        let before = event.before.ok_or_else(changed)?;
        let mut undo = Event {
            activity_id: 0,
            workspace_id: event.workspace_id,
            generation: generation.into(),
            operation_id: operation.into(),
            actor: inbox::OWNER.into(),
            policy_revision: event.policy_revision,
            request_hash: hash,
            action: event.action,
            record_id: record_id.clone(),
            related_id: event.related_id,
            related_version: event.related_version,
            at: String::new(),
            status: Status::Undone,
            reason: None,
            before: Some(after),
            after: None,
            proposal_id: None,
            review_curation: None,
            undo_of: Some(id),
        };
        if !current {
            check_family(&tx, inbox::OWNER, &request, "v1_gardening")?;
            undo.status = Status::Conflict;
            undo.reason = Some("undo_revision_conflict".into());
            undo.before = None;
            undo.related_version = None;
            undo.append(&tx, self)?;
            undo.retain_outcome(&tx)?;
            tx.commit().map_err(unavailable)?;
            return Err(changed());
        }
        let tag_edit = matches!(
            undo.action.as_str(),
            "edit_tags" | "create_tag" | "merge_tags"
        );
        if tag_edit {
            let current = record(&tx, record_id)?;
            let mut draft = crate::inbox::candidate(&current)?;
            let fields = draft.as_object_mut().ok_or_else(changed)?;
            fields.remove("tags");
            fields.remove("tagAliases");
            crate::tags::copy(&before.tags, &mut draft);
            let mut write = undo.header();
            write["record"] = draft;
            write["expectedRevision"] = current["revision"].clone();
            write["id"] = json!(record_id);
            write_transaction(
                &tx,
                inbox::OWNER,
                &Write::parse(write)?,
                self.clock.as_ref(),
                WriteOrigin::Gardening,
            )?;
        } else if undo.action == "reindex" {
            check_family(&tx, inbox::OWNER, &request, "v1_gardening")?;
            if !super::index::Requests::load(&tx)?.consume(&tx, record_id)? {
                return Err(changed());
            }
            curation::advance(&tx, record_id)?;
        } else {
            check_family(&tx, inbox::OWNER, &request, "v1_gardening")?;
            let mut settings = Settings::load(&tx)?;
            restore(&mut settings.archives, record_id, before.archive);
            restore(&mut settings.consolidated_into, record_id, before.primary);
            restore(&mut settings.spaces, record_id, before.space);
            restore(
                &mut settings.related,
                record_id,
                (!before.related.is_empty()).then_some(before.related),
            );
            settings.validate(&tx)?;
            settings.persist(&tx)?;
            curation::advance(&tx, record_id)?;
        }
        undo.after = Some(snapshot(&tx, record_id)?);
        undo.append(&tx, self)?;
        if !tag_edit {
            undo.retain_outcome(&tx)?;
        }
        tx.commit().map_err(unavailable)?;
        Ok(json!({"operationId":operation,"generation":generation,"gardening":undo.summary()}))
    }
}

#[path = "audit.rs"]
mod audit;
pub(in super::super) use audit::{audit, audit_operation};
