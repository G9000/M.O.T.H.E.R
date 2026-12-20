//! Discovery changes share the owner curation counter. Original records and their
//! revision-bound media, privacy reviews and provenance remain untouched.
#[path = "archive_review.rs"]
mod review;
pub(super) use review::{audit_direct, audit_proposal, proposal_details, proposal_summary, review};

use super::{
    AccessMode, Auth, ClientAccess, GardenStore, Principal, Result, V1_META, Value, View,
    contracts, curation, identity, inbox, invalid, memory_controls, metadata,
    persist_inbox_operation, prior, put, record, require_principal_scope, settings::Settings,
    string, unavailable,
};
use crate::{error::Error, pagination};
use chrono::SecondsFormat;
use redb::{Durability, WriteTransaction};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

const MAX_REVISION: u64 = 9_007_199_254_740_991;
const MAX_BATCH: usize = 50;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Entry {
    archived_at: String,
    archived_by: String,
    reason: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Primary {
    pub(super) id: String,
    expected_revision: u64,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Archive,
    Restore,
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
        return Err(invalid("Only memories can be archived or restored."));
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
    fn parse(value: &Value) -> Result<Self> {
        let batch: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid("Expected an archive or restore action and revision-checked memories.")
        })?;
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
            match batch.action {
                Action::Archive if !item.reason.as_deref().is_some_and(reason_ok) => {
                    return Err(invalid("Give an archive reason of 1 to 500 characters."));
                }
                Action::Restore if item.reason.is_some() || item.consolidated_into.is_some() => {
                    return Err(invalid(
                        "Restore takes only the memory ID and both revisions.",
                    ));
                }
                _ => {}
            }
        }
        for primary in batch
            .items
            .iter()
            .filter_map(|i| i.consolidated_into.as_ref())
        {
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
            if let Some(primary) = &item.consolidated_into {
                access.require(&primary.id)?;
            }
        }
        Ok(())
    }

    fn check_destination(
        &self,
        tx: &impl View,
        destination: Option<&crate::memory_controls::Destination>,
    ) -> Result<()> {
        if let Some(target) = destination {
            memory_controls::require_destination(
                tx,
                target,
                self.items.iter().flat_map(|i| {
                    std::iter::once(i.id.clone())
                        .chain(i.consolidated_into.iter().map(|p| p.id.clone()))
                }),
            )?;
        }
        Ok(())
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
            if let Some(primary) = &item.consolidated_into {
                let target = memory(tx, &primary.id)?;
                if target["revision"] != primary.expected_revision
                    || target["status"] != "active"
                    || settings.archives.contains_key(&primary.id)
                {
                    return Err(conflict());
                }
                if settings.consolidated_into.contains_key(&primary.id)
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
        json!({"generation":request["generation"],"operationId":request["operationId"],
            "committedAt":at,"lifecycle":{"action":self.action,"items":items}})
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
            }
            curation::advance(tx, id)?;
        }
        settings.persist(tx)?;
        Ok(self.receipt(request, at))
    }
}

fn authorize(p: &Principal, proposal: bool) -> Result<()> {
    require_principal_scope(p, "read")?;
    if proposal && p.scopes.iter().any(|s| s == "context:propose") {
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
    let proposal = tool == "mother_propose_memory_archive";
    let request = normalize(tool, args)?;
    let batch = Batch::parse(&request["lifecycle"])?;
    let mut tx = store.db.begin_write().map_err(unavailable)?;
    tx.set_durability(Durability::Immediate)
        .map_err(unavailable)?;
    let mut destination = None;
    let actor = if let Some(auth) = auth {
        let mut p = super::principal(&tx, auth, "read")?;
        authorize(&p, proposal)?;
        memory_controls::narrow(&tx, auth, &mut p)?;
        batch.authorize(&p.access)?;
        destination = memory_controls::require_save(&tx, auth, proposal, None)?;
        batch.check_destination(&tx, destination.as_ref())?;
        memory_controls::bind_operation(&tx, auth, &request, destination.as_ref())?;
        auth.client_id.as_str()
    } else {
        curation::ensure_unused(&tx, &request)?;
        inbox::OWNER
    };
    identity(&tx, &request)?;
    let family = if proposal { "propose" } else { "archive" };
    let result = if let Some(receipt) = prior(&tx, actor, &request, &format!("v1_{family}"))? {
        receipt
    } else {
        let at = store
            .clock
            .now()
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        let receipt = if proposal {
            batch.check(&tx, &Settings::load(&tx)?)?;
            let receipt = review::propose(&tx, actor, &request, &batch, &at)?;
            if let Some(auth) = auth {
                memory_controls::bind_proposal(
                    &tx,
                    auth,
                    string(&receipt["proposal"], "id")?,
                    destination.as_ref(),
                )?;
            }
            receipt
        } else {
            batch.apply(&tx, &request, actor, &at)?
        };
        put(&tx, V1_META, "inbox", &json!(true))?;
        persist_inbox_operation(&tx, actor, family, &request, &receipt)?;
        receipt
    };
    let result = if let Some(auth) = auth {
        memory_controls::scoped_receipt(&tx, auth, result)?
    } else {
        result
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
