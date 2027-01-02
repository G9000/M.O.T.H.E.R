//! Discovery changes share the owner curation counter. Original records and their
//! revision-bound media, privacy reviews and provenance remain untouched.
#[path = "archive_review.rs"]
mod review;
pub(super) use review::{audit_direct, audit_proposal, proposal_details, proposal_summary, review};

use super::{
    AccessMode, Auth, ClientAccess, GardenStore, Principal, Result, V1_META, Value, View,
    contracts, curation,
    gardener::{self, Gate, Permission, Target},
    identity, inbox, invalid, memory_controls, metadata, persist_inbox_operation, prior, put,
    record, require_principal_scope,
    settings::Settings,
    string, unavailable,
};
use crate::{capture::Space, error::Error, pagination};
use chrono::SecondsFormat;
use redb::{Durability, WriteTransaction};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

const MAX_REVISION: u64 = 9_007_199_254_740_991;
const MAX_BATCH: usize = 50;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Entry {
    archived_at: String,
    archived_by: String,
    pub(super) reason: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Primary {
    pub(super) id: String,
    pub(super) expected_revision: u64,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Archive,
    Restore,
    Classify,
    Link,
    Unlink,
    Reindex,
}

pub(super) fn allowed_space(space: Space) -> bool {
    matches!(
        space,
        Space::General
            | Space::Episode
            | Space::Person
            | Space::Preference
            | Space::Knowledge
            | Space::Procedure
    )
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Item {
    id: String,
    expected_revision: u64,
    expected_curation_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    consolidated_into: Option<Primary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    space: Option<Space>,
    #[serde(skip_serializing_if = "Option::is_none")]
    related_to: Option<Primary>,
}

impl Item {
    fn peer(&self) -> Option<&Primary> {
        self.consolidated_into.as_ref().or(self.related_to.as_ref())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    action: Action,
    items: Vec<Item>,
}

fn reason_ok(text: &str) -> bool {
    !text.trim().is_empty() && text.encode_utf16().count() <= 500
}

fn conflict() -> Error {
    Error::domain(
        "CONFLICT",
        "Memory, primary or curation changed. Read the current records and review again.",
    )
}

fn memory(tx: &impl View, id: &str) -> Result<Value> {
    let r = record(tx, id)?;
    if r["kind"] != "memory" {
        return Err(invalid(
            "Only memories can be organized, archived or restored.",
        ));
    }
    Ok(r)
}

pub(super) fn validate_settings(tx: &impl View, settings: &Settings) -> Result<()> {
    for (id, entry) in &settings.archives {
        contracts::id(id)?;
        contracts::timestamp(&entry.archived_at)?;
        if memory(tx, id)?["status"] != "active"
            || !reason_ok(&entry.reason)
            || (entry.archived_by != inbox::OWNER && !contracts::valid_client(&entry.archived_by))
        {
            return Err(invalid("Invalid archived memory."));
        }
    }
    for (id, primary) in &settings.consolidated_into {
        contracts::id(id)?;
        contracts::id(&primary.id)?;
        memory(tx, id)?;
        if settings.consolidated_into.contains_key(&primary.id)
            || primary.expected_revision == 0
            || memory(tx, &primary.id)?["revision"]
                .as_u64()
                .unwrap_or_default()
                < primary.expected_revision
        {
            return Err(invalid("Invalid consolidation reference."));
        }
    }
    Ok(())
}

impl Batch {
    fn permission(&self) -> Permission {
        match self.action {
            Action::Archive if self.items.iter().any(|i| i.consolidated_into.is_some()) => {
                Permission::Consolidate
            }
            Action::Archive => Permission::ArchiveWorking,
            Action::Restore => Permission::Restore,
            Action::Classify => Permission::Classify,
            Action::Link => Permission::Link,
            Action::Unlink => Permission::Unlink,
            Action::Reindex => Permission::Reindex,
        }
    }

    fn organizing(&self) -> bool {
        matches!(
            self.action,
            Action::Classify | Action::Link | Action::Unlink | Action::Reindex
        )
    }

    fn parse(value: &Value) -> Result<Self> {
        let batch: Self = serde_json::from_value(value.clone())
            .map_err(|_| invalid("Expected a curation action and revision-checked memories."))?;
        if !(1..=MAX_BATCH).contains(&batch.items.len()) || serde_json::to_value(&batch)? != *value
        {
            return Err(invalid(
                "Provide 1 to 50 complete changes. Omit unused fields.",
            ));
        }
        let mut ids = BTreeSet::new();
        for item in &batch.items {
            contracts::id(&item.id)?;
            if !ids.insert(&item.id)
                || !(1..=MAX_REVISION).contains(&item.expected_revision)
                || item.expected_curation_revision >= MAX_REVISION
            {
                return Err(invalid(
                    "Each memory needs a unique ID and safe record and curation revisions.",
                ));
            }
            if batch.organizing() && batch.items.len() != 1
                || (item.related_to.is_some()
                    != matches!(batch.action, Action::Link | Action::Unlink))
                || (item.space.is_some() != (batch.action == Action::Classify))
                || item.space.is_some_and(|s| !allowed_space(s))
                || (batch.action != Action::Archive
                    && (item.reason.is_some() || item.consolidated_into.is_some()))
            {
                return Err(invalid("Choose only the fields for this curation action."));
            }
            match batch.action {
                Action::Archive if !item.reason.as_deref().is_some_and(reason_ok) => {
                    return Err(invalid("Give an archive reason of 1 to 500 characters."));
                }
                _ => {}
            }
        }
        for primary in batch.items.iter().filter_map(Item::peer) {
            contracts::id(&primary.id)?;
            if ids.contains(&primary.id) || !(1..=MAX_REVISION).contains(&primary.expected_revision)
            {
                return Err(invalid(
                    "Name a separate primary memory outside this batch and its current revision.",
                ));
            }
        }
        Ok(batch)
    }

    fn authorize(&self, access: &ClientAccess) -> Result<()> {
        for item in &self.items {
            access.require(&item.id)?;
            if let Some(primary) = item.peer() {
                access.require(&primary.id)?;
            }
        }
        Ok(())
    }

    fn targets(&self) -> Vec<Target<'_>> {
        self.items
            .iter()
            .map(|item| Target {
                id: &item.id,
                peer: item.peer().map(|p| p.id.as_str()),
            })
            .collect()
    }

    fn check(&self, tx: &impl View, settings: &Settings) -> Result<()> {
        for item in &self.items {
            let r = memory(tx, &item.id)?;
            if r["revision"] != item.expected_revision
                || r["status"] != "active"
                || curation::revision(tx, &item.id)? != item.expected_curation_revision
                || settings.archives.contains_key(&item.id) != (self.action == Action::Restore)
            {
                return Err(conflict());
            }
            if self.action == Action::Reindex {
                if settings.hidden(&item.id)
                    || !super::recallable(&super::summary_review::inspect(
                        tx,
                        &ClientAccess::default(),
                        &item.id,
                    )?)
                {
                    return Err(invalid(
                        "Only a current, recallable memory can be reindexed.",
                    ));
                }
                if gardener::index::Requests::load(tx)?.pending(&item.id, item.expected_revision) {
                    return Err(conflict());
                }
            }
            if self.action == Action::Classify {
                let current = settings.space(&r);
                if matches!(current, Space::Working | Space::Reflection)
                    || Some(current) == item.space
                {
                    return Err(invalid(
                        "Choose a different topic space. Working notes and reflections keep their original role.",
                    ));
                }
            }
            if let Some(primary) = item.peer() {
                let target = memory(tx, &primary.id)?;
                if target["revision"] != primary.expected_revision
                    || target["status"] != "active"
                    || settings.archives.contains_key(&primary.id)
                {
                    return Err(conflict());
                }
                if self.organizing() {
                    let links = settings.related.get(&item.id);
                    let linked = links.is_some_and(|v| v.contains(&primary.id));
                    if linked != (self.action == Action::Unlink)
                        || (!linked && links.is_some_and(|v| v.len() >= 30))
                    {
                        return Err(invalid(
                            "Choose a new related memory or remove an existing link. Up to 30 are allowed.",
                        ));
                    }
                } else if settings.consolidated_into.contains_key(&primary.id)
                    || settings.consolidated_into.values().any(|p| p.id == item.id)
                {
                    return Err(invalid(
                        "Consolidation must point directly to a primary memory.",
                    ));
                }
            }
        }
        Ok(())
    }

    fn receipt(&self, request: &Value, at: &str) -> Value {
        let state = if self.action == Action::Archive {
            "archived"
        } else {
            "active"
        };
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| {
                json!({
                    "id":item.id,"revision":item.expected_revision,"state":state,
                    "curationRevision":item.expected_curation_revision+1
                })
            })
            .collect();
        let mut result = json!({"generation":request["generation"],"operationId":request["operationId"],
            "committedAt":at,"lifecycle":{"action":self.action,"items":items}});
        if self.action == Action::Reindex {
            result["lifecycle"]["indexRefresh"] = json!("requested");
        }
        result
    }

    fn apply(
        &self,
        tx: &WriteTransaction,
        request: &Value,
        actor: &str,
        at: &str,
    ) -> Result<Value> {
        let mut settings = Settings::load(tx)?;
        self.check(tx, &settings)?;
        for item in &self.items {
            let id = &item.id;
            match self.action {
                Action::Archive => {
                    settings.archives.insert(
                        id.clone(),
                        Entry {
                            archived_at: at.into(),
                            archived_by: actor.into(),
                            reason: item
                                .reason
                                .clone()
                                .ok_or_else(|| invalid("Missing archive reason."))?,
                        },
                    );
                    if let Some(primary) = &item.consolidated_into {
                        settings
                            .consolidated_into
                            .insert(id.clone(), primary.clone());
                    }
                }
                Action::Restore => {
                    settings.archives.remove(id);
                }
                Action::Reindex => {
                    gardener::index::Requests::schedule(
                        tx,
                        id,
                        item.expected_revision,
                        actor,
                        string(request, "operationId")?,
                    )?;
                }
                Action::Classify => {
                    settings.spaces.insert(
                        id.clone(),
                        item.space.ok_or_else(|| invalid("Missing space."))?,
                    );
                }
                Action::Link | Action::Unlink => {
                    let peer = &item
                        .related_to
                        .as_ref()
                        .ok_or_else(|| invalid("Missing related memory."))?
                        .id;
                    let links = settings.related.entry(id.clone()).or_default();
                    if self.action == Action::Link {
                        links.insert(peer.clone());
                    } else {
                        links.remove(peer);
                    }
                    if links.is_empty() {
                        settings.related.remove(id);
                    }
                }
            }
            curation::advance(tx, id)?;
        }
        if self.action != Action::Reindex {
            settings.persist(tx)?;
        }
        Ok(self.receipt(request, at))
    }
}

fn authorize(p: &Principal, proposal: bool) -> Result<()> {
    require_principal_scope(p, "read")?;
    if proposal
        && p.scopes
            .iter()
            .any(|s| matches!(s.as_str(), "context:propose" | "memory:curate"))
    {
        return Ok(());
    }
    require_principal_scope(p, "memory:write")
}

fn normalize(tool: &str, mut args: Value) -> Result<Value> {
    let mut request = json!({});
    for name in ["workspaceId", "generation", "operationId"] {
        contracts::id(string(&args, name)?)?;
        request[name] = args[name].take();
        args.as_object_mut()
            .ok_or_else(|| invalid("Expected a request."))?
            .remove(name);
    }
    request["lifecycle"] = match tool {
        "mother_archive_memory" => json!({"action":"archive","items":[args]}),
        "mother_restore_memory" => json!({"action":"restore","items":[args]}),
        "mother_propose_memory_archive" => args,
        "mother_organize_memory" => {
            let action = args
                .as_object_mut()
                .and_then(|o| o.remove("action"))
                .ok_or_else(|| invalid("Choose a memory organization action."))?;
            json!({"action":action,"items":[args]})
        }
        _ => return Err(invalid("Unknown archive action.")),
    };
    Ok(request)
}

pub(super) fn change(
    store: &GardenStore,
    auth: Option<&Auth>,
    tool: &str,
    args: Value,
) -> Result<Value> {
    let request = normalize(tool, args)?;
    let batch = Batch::parse(&request["lifecycle"])?;
    if batch.organizing() != (tool == "mother_organize_memory") {
        return Err(invalid("Use the tool for the selected curation action."));
    }
    let mut tx = store.db.begin_write().map_err(unavailable)?;
    tx.set_durability(Durability::Immediate)
        .map_err(unavailable)?;
    identity(&tx, &request)?;
    let settings = Settings::load(&tx)?;
    let mut gate = if let Some(auth) = auth {
        let mut gate = Gate::prepare(
            &tx,
            auth,
            tool,
            &request,
            &[batch.permission()],
            &batch.targets(),
        )?;
        if let Some(receipt) = gate.replay(&tx, auth)? {
            return Ok(receipt);
        }
        if gate.configured()
            && batch.action == Action::Restore
            && batch.items.iter().any(|i| {
                settings
                    .archives
                    .get(&i.id)
                    .is_some_and(|e| e.archived_by != auth.client_id)
            })
        {
            gate.review.get_or_insert("different_archivist");
        }
        if gate.configured() && batch.action == Action::Archive {
            for item in &batch.items {
                if let Some(reason) = item.reason.as_deref() {
                    if crate::capture::excluded_from_curation(reason) {
                        return Err(Error::domain(
                            "FORBIDDEN",
                            "The archive reason contains excluded material.",
                        ));
                    }
                    if crate::capture::sensitive_for_curation(reason) {
                        gate.review.get_or_insert("sensitive_reason");
                    }
                }
                if gate.review.is_some() {
                    continue;
                }
                if settings.consolidated_into.values().any(|p| p.id == item.id) {
                    gate.review = Some("primary_memory");
                    continue;
                }
                if let Some(peer) = item.peer() {
                    if !gardener::identical(&tx, &settings, &item.id, &peer.id)? {
                        gate.review = Some("ambiguous_duplicate");
                    }
                } else if super::view::memory_space(&memory(&tx, &item.id)?) != Space::Working {
                    gate.review = Some("not_working_memory");
                }
            }
        }
        Some(gate)
    } else {
        curation::ensure_unused(&tx, &request)?;
        None
    };
    let actor = auth.map_or(inbox::OWNER, |a| a.client_id.as_str());
    let proposal = gate.as_ref().is_some_and(|g| g.review.is_some());
    let family = if proposal { "propose" } else { "archive" };
    if let Some(receipt) = prior(&tx, actor, &request, &format!("v1_{family}"))? {
        if let (Some(auth), Some(gate)) = (auth, gate) {
            memory_controls::bind_operation(&tx, auth, &request, gate.destination.as_ref())?;
            return memory_controls::scoped_receipt(&tx, auth, receipt);
        }
        return Ok(receipt);
    }
    if let Err(error) = batch.check(&tx, &settings) {
        if let (Some(auth), Some(gate)) = (auth, gate.take()) {
            return gate.conflict(tx, store, auth, error);
        }
        return Err(error);
    }
    let before = if let (Some(auth), Some(gate)) = (auth, &gate) {
        memory_controls::bind_operation(&tx, auth, &request, gate.destination.as_ref())?;
        gate.snapshot(&tx)?
    } else {
        None
    };
    let at = store
        .clock
        .now()
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    let receipt = if proposal {
        review::propose(&tx, actor, &request, &batch, &at)?
    } else {
        batch.apply(&tx, &request, actor, &at)?
    };
    put(&tx, V1_META, "inbox", &json!(true))?;
    persist_inbox_operation(&tx, actor, family, &request, &receipt)?;
    let result = if let (Some(auth), Some(gate)) = (auth, gate) {
        gate.finish(&tx, store, auth, receipt, before)?
    } else {
        receipt
    };
    tx.commit().map_err(unavailable)?;
    Ok(result)
}

pub(super) fn curate(store: &GardenStore, mut request: Value) -> Result<Value> {
    contracts::strict(
        &request,
        &[
            "workspaceId",
            "generation",
            "operationId",
            "recordId",
            "expectedRecordRevision",
            "expectedCurationRevision",
            "action",
            "reason",
            "consolidatedInto",
        ],
    )?;
    let tool = match string(&request, "action")? {
        "archive" => "mother_archive_memory",
        "restore" => "mother_restore_memory",
        _ => return Err(invalid("Choose archive or restore.")),
    };
    let object = request
        .as_object_mut()
        .ok_or_else(|| invalid("Expected a curation request."))?;
    object.remove("action");
    for (from, to) in [
        ("recordId", "id"),
        ("expectedRecordRevision", "expectedRevision"),
    ] {
        let value = object
            .remove(from)
            .ok_or_else(|| invalid("Missing memory ID or revision."))?;
        object.insert(to.to_owned(), value);
    }
    let workspace = request["workspaceId"].clone();
    let mut receipt = change(store, None, tool, request)?;
    receipt["workspaceId"] = workspace;
    receipt["recordId"] = receipt["lifecycle"]["items"][0]["id"].clone();
    receipt["saved"] = json!(true);
    receipt["curation"] = json!({"revision":receipt["lifecycle"]["items"][0]["curationRevision"]});
    Ok(receipt)
}

pub(super) fn check_receipt_access(access: &ClientAccess, op: &Value) -> Result<()> {
    if let Some(changes) = op["request"].get("lifecycle") {
        Batch::parse(changes)?.authorize(access)?;
    }
    Ok(())
}

impl Settings {
    pub(super) fn label_lifecycle(&self, access: &ClientAccess, id: &str, out: &mut Value) {
        let entry = self.archives.get(id);
        let primary = self
            .consolidated_into
            .get(id)
            .filter(|p| access.allows(&p.id));
        if entry.is_none() && primary.is_none() {
            return;
        }
        let mut state = json!({"state":if entry.is_some() { "archived" } else { out["status"].as_str().unwrap_or("active") }});
        if let Some(entry) = entry {
            state["archivedAt"] = json!(entry.archived_at);
            if access.mode != AccessMode::Shared {
                state["archivedBy"] = json!(entry.archived_by);
                state["reason"] = json!(entry.reason);
            }
        }
        if let Some(primary) = primary {
            state["consolidatedInto"] =
                json!({"id":primary.id,"revision":primary.expected_revision});
        }
        out["lifecycle"] = state;
    }
}

pub(super) fn inspect(
    tx: &impl View,
    access: &ClientAccess,
    id: &str,
    r: &mut Value,
    requested: bool,
) -> Result<()> {
    let settings = Settings::load(tx)?;
    settings.label_lifecycle(access, id, r);
    if settings.spaces.contains_key(id) {
        r["memorySpace"] = json!(settings.space(r));
    }
    let mut links = Vec::new();
    for peer in settings
        .links(id)
        .filter(|peer| access.allows(peer) && !settings.hidden(peer) && !gardener::excluded(r))
    {
        let target = super::summary_review::inspect(tx, access, peer)?;
        if super::recallable(&target) && !gardener::excluded(&target) {
            links.push(peer);
        }
    }
    if !links.is_empty() {
        r["relatedMemoryIds"] = json!(links);
    }
    if requested || r.get("lifecycle").is_some() {
        if r["lifecycle"]["state"] != "archived" {
            r["lifecycle"]["state"] = r["status"].clone();
        }
        r["lifecycle"]["curationRevision"] = json!(curation::revision(tx, id)?);
    }
    Ok(())
}

pub(super) fn list(
    tx: &impl View,
    auth: &Auth,
    access: &ClientAccess,
    args: &Value,
) -> Result<Value> {
    contracts::strict(args, &["limit", "cursor"])?;
    let limit = args
        .get("limit")
        .map(|_| contracts::integer(args, "limit", 1, 20))
        .transpose()?
        .unwrap_or(10);
    let settings = Settings::load(tx)?;
    let workspace = metadata(tx, "workspace")?;
    let binding = pagination::binding(&json!([
        "archive",
        workspace["generation"],
        auth.client_id,
        access,
        memory_controls::stamp(tx, auth)?,
        contracts::hash(&serde_json::to_string(&settings)?)
    ]));
    let mut records = Vec::new();
    for id in settings.archives.keys().filter(|id| access.allows(id)) {
        let r = memory(tx, id)?;
        let mut card = super::preview(&r, 120);
        settings.label_lifecycle(access, id, &mut card);
        card["lifecycle"]["curationRevision"] = json!(curation::revision(tx, id)?);
        records.push(card);
    }
    let total = records.len();
    let page = pagination::keyset(
        records,
        pagination::Order::Created,
        limit as usize,
        args,
        &binding,
    )?;
    Ok(
        json!({"workspace":workspace,"total":total,"omitted":total-page.records.len(),"records":page.records,"pagination":page.pagination}),
    )
}
