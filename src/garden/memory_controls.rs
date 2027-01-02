//! Owner policy and non-destructive classification alongside the canonical archive.
use super::{
    Auth, GardenStore, Principal, RECORDS, Result, V1_META, Value, View, contracts, invalid,
    metadata, put, record, unavailable,
};
use crate::{
    access::AccessMode,
    error::Error,
    memory_controls::{Area, ConversationControls, Destination, Saving, validate_conversation},
};
use redb::ReadableDatabase;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const KEY: &str = "memoryPrivacy";
const MAX_POLICY_BYTES: usize = 1_048_576;
#[path = "memory_controls_validation.rs"]
mod validation;
pub(super) fn validate(tx: &impl View) -> Result<()> {
    validation::validate(tx)
}

/// Legacy queued media has no conversation binding. Recheck source policy inside
/// the canonical write transaction before retaining bytes or derived graph records.
pub(crate) fn require_unscoped_write(tx: &redb::WriteTransaction, client: &str) -> Result<()> {
    if load(tx)?.clients.contains_key(client) {
        return Err(Error::domain(
            "CONTEXT_PATH_UNAVAILABLE",
            "Queued attachments without a conversation binding cannot be saved for a scoped connection.",
        ));
    }
    Ok(())
}

pub(crate) fn require_unscoped_read(tx: &redb::ReadTransaction, client: &str) -> Result<()> {
    if load(tx)?.clients.contains_key(client) {
        return Err(Error::domain(
            "CONTEXT_PATH_UNAVAILABLE",
            "Relationship tools are not enabled for this scoped connection. Selected memory reading remains available.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientPreferences {
    pub personal_saving: Saving,
    pub work_saving: Saving,
    #[serde(default)]
    pub workspaces: Vec<String>,
    #[serde(default)]
    pub conversations: BTreeMap<String, ConversationControls>,
    #[serde(default)]
    pub active_conversation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Classification {
    destination: Destination,
    record_revision: u64,
    work_extract: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Policy {
    revision: u64,
    clients: BTreeMap<String, ClientPreferences>,
    classifications: BTreeMap<String, Classification>,
}

fn load(tx: &impl View) -> Result<Policy> {
    tx.optional_get(V1_META, KEY)?
        .map(serde_json::from_value)
        .transpose()
        .map(|p| p.unwrap_or_default())
        .map_err(Into::into)
}

fn persist_policy(tx: &redb::WriteTransaction, policy: &Policy) -> Result<()> {
    if serde_json::to_vec(policy)?.len() > MAX_POLICY_BYTES {
        return Err(invalid(
            "Memory preferences exceed the supported size limit.",
        ));
    }
    put(tx, V1_META, KEY, &serde_json::to_value(policy)?)
}

fn selection<'a>(
    policy: &'a Policy,
    auth: &Auth,
) -> Result<Option<(&'a ClientPreferences, &'a ConversationControls)>> {
    let Some(client) = policy.clients.get(&auth.client_id) else {
        if auth.conversation_id.is_some() {
            return Err(Error::domain(
                "CONVERSATION_REQUIRED",
                "This connection has no saved conversation controls, so nothing was returned. If the owner did not give you this conversationId, retry without it.",
            ));
        }
        return Ok(None);
    };
    let active = client.active_conversation.as_deref().or_else(|| {
        (client.conversations.len() == 1)
            .then(|| client.conversations.keys().next().map(String::as_str))
            .flatten()
    });
    if active.is_none() || auth.conversation_id.as_deref() != active {
        return Err(Error::domain(
            "CONVERSATION_REQUIRED",
            "This connection is bound to the owner's selected conversation. A tool argument cannot switch to another conversation's permissions.",
        ));
    }
    let selected = auth
        .conversation_id
        .as_ref()
        .and_then(|id| client.conversations.get(id));
    selected.map(|s| Some((client, s))).ok_or_else(|| Error::domain("CONVERSATION_REQUIRED", "Select a configured conversation. Missing or unknown conversation controls never fall back to broader context."))
}

fn classified<'a>(policy: &'a Policy, r: &Value) -> Option<&'a Destination> {
    policy
        .classifications
        .get(r["id"].as_str().unwrap_or_default())
        .filter(|c| Some(c.record_revision) == r["revision"].as_u64())
        .map(|c| &c.destination)
}

fn destination(policy: &Policy, r: &Value) -> Destination {
    classified(policy, r).cloned().unwrap_or(Destination {
        area: Area::Unclassified,
        workspace: None,
        project: None,
    })
}

/// Resolve the revision-bound owner label without passing any client policy to the browser.
pub(super) fn owner_areas(tx: &impl View) -> Result<impl Fn(&Value) -> Area> {
    let policy = load(tx)?;
    Ok(move |record: &Value| classified(&policy, record).map_or(Area::Unclassified, |d| d.area))
}

pub(super) fn destinations(tx: &impl View) -> Result<impl Fn(&Value) -> Destination> {
    let policy = load(tx)?;
    Ok(move |record: &Value| destination(&policy, record))
}

pub(super) fn require_destination(
    tx: &impl View,
    target: &Destination,
    ids: impl Iterator<Item = String>,
) -> Result<()> {
    let policy = load(tx)?;
    for id in ids {
        if classified(&policy, &record(tx, &id)?) != Some(target) {
            return Err(Error::domain(
                "DESTINATION_REQUIRED",
                "Review memories within the selected saving destination.",
            ));
        }
    }
    Ok(())
}

/// A derived record is safe only while everything it names stays inside the selection:
/// each `references` ID, and each record ID that appears anywhere in its `sources`
/// (such as a URI naming a hidden original). Exclusion is transitive. Dependencies are
/// found once and exclusions spread through reverse edges, so this is linear in the
/// archive's size rather than a rescan of every record on every pass.
pub(super) fn exclude_unsafe_derivations(records: &[Value], allowed: &mut BTreeSet<String>) {
    let ids: HashSet<&str> = records.iter().filter_map(|r| r["id"].as_str()).collect();
    exclude_dependencies(records, allowed, &ids);
}

/// Detect IDs in source links without decoding any hidden payload.
pub(super) fn exclude_hidden_sources(
    tx: &impl View,
    records: &[Value],
    allowed: &mut BTreeSet<String>,
) -> Result<()> {
    let keys = tx.keys(RECORDS)?;
    exclude_dependencies(records, allowed, &keys.iter().map(String::as_str).collect());
    Ok(())
}

fn exclude_dependencies(records: &[Value], allowed: &mut BTreeSet<String>, ids: &HashSet<&str>) {
    let lengths: BTreeSet<usize> = ids.iter().map(|id| id.len()).filter(|&n| n > 0).collect();
    let mentioned = |text: &str| -> Vec<&str> {
        let mut found = Vec::new();
        for &n in &lengths {
            for (start, _) in text.char_indices() {
                if let Some(window) = text.get(start..start + n)
                    && let Some(&id) = ids.get(window)
                {
                    found.push(id);
                }
            }
        }
        found
    };
    let mut dependents: HashMap<String, Vec<String>> = HashMap::new();
    let mut excluded = Vec::new();
    for r in records {
        let Some(id) = r["id"].as_str().filter(|id| allowed.contains(*id)) else {
            continue;
        };
        let source_text = r.get("sources").map(Value::to_string).unwrap_or_default();
        let dependencies = r["references"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .chain(mentioned(&source_text).into_iter().map(str::to_owned));
        for dependency in dependencies {
            if !allowed.contains(&dependency) {
                excluded.push(id.to_owned());
            }
            dependents
                .entry(dependency)
                .or_default()
                .push(id.to_owned());
        }
    }
    while let Some(id) = excluded.pop() {
        if allowed.remove(&id) {
            excluded.extend(dependents.remove(&id).unwrap_or_default());
        }
    }
}

pub(super) fn narrow(tx: &impl View, auth: &Auth, principal: &mut Principal) -> Result<()> {
    let policy = load(tx)?;
    let Some((_, controls)) = selection(&policy, auth)? else {
        return Ok(());
    };
    let records = tx.values(RECORDS)?;
    let mut allowed: BTreeSet<String> = records
        .iter()
        .filter(|r| {
            r["id"]
                .as_str()
                .is_some_and(|id| principal.access.allows(id))
                && controls.allows(&destination(&policy, r))
        })
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    exclude_unsafe_derivations(&records, &mut allowed);
    // Shared access provides filtering, source scrubbing and the no-history boundary.
    // All scoped conversations withhold the unclassified persona snapshot.
    principal.access.mode = AccessMode::Shared;
    principal
        .access
        .subject
        .get_or_insert_with(|| auth.client_id.clone());
    principal.access.records = allowed.into_iter().collect();
    Ok(())
}

pub(super) fn stamp(tx: &impl View, auth: &Auth) -> Result<Value> {
    let p = load(tx)?;
    Ok(json!([p.revision, auth.conversation_id]))
}

pub(super) fn bind_operation(
    tx: &redb::WriteTransaction,
    auth: &Auth,
    args: &Value,
    destination: Option<&Destination>,
) -> Result<()> {
    let Some(destination) = destination else {
        return Ok(());
    };
    let op = contracts::string(args, "operationId")?;
    let workspace = metadata(tx, "workspace")?;
    let key = format!(
        "memoryCapture/{}/{}/{}",
        workspace["generation"].as_str().unwrap_or_default(),
        auth.client_id,
        op
    );
    let binding = json!({"conversationId":auth.conversation_id,"destination":destination});
    if let Some(old) = tx.optional_get(V1_META, &key)? {
        if old != binding {
            return Err(super::reused());
        }
    } else {
        let op_key = super::operation_key(
            contracts::string(&workspace, "generation")?,
            &auth.client_id,
            op,
        );
        if tx.get(super::OPERATIONS, &op_key)?.is_some()
            || tx.get(super::INBOX_OPERATIONS, &op_key)?.is_some()
        {
            return Err(super::reused());
        }
        put(tx, V1_META, &key, &binding)?;
    }
    Ok(())
}

pub(super) fn validate_write_target(
    tx: &redb::WriteTransaction,
    auth: &Auth,
    args: &Value,
) -> Result<()> {
    if !restricted(tx, auth)? {
        return Ok(());
    }
    let target = args
        .get("id")
        .or_else(|| args.get("targetId"))
        .or_else(|| args.get("recordId"))
        .and_then(Value::as_str);
    let mut principal = super::principal(tx, auth, "read")?;
    narrow(tx, auth, &mut principal)?;
    if let Some(id) = target {
        principal.access.require(id)?;
    }
    if let Some(id) = args["supersedes"]["id"].as_str() {
        principal.access.require(id)?;
    }
    principal.access.references(&args["record"])?;
    Ok(())
}

pub(super) fn bind_proposal(
    tx: &redb::WriteTransaction,
    auth: &Auth,
    id: &str,
    destination: Option<&Destination>,
) -> Result<()> {
    if let Some(destination) = destination {
        let key = format!("memoryProposal/{id}");
        let binding = json!({"clientId":auth.client_id,"conversationId":auth.conversation_id,"destination":destination});
        if let Some(previous) = tx.optional_get(V1_META, &key)? {
            if previous != binding {
                return Err(super::reused());
            }
        } else {
            put(tx, V1_META, &key, &binding)?;
        }
    }
    Ok(())
}

pub(super) fn review_destination(
    tx: &redb::WriteTransaction,
    proposal: &Value,
) -> Result<Option<Destination>> {
    let key = format!("memoryProposal/{}", contracts::string(proposal, "id")?);
    if let Some(binding) = tx.optional_get(V1_META, &key)? {
        let auth = Auth {
            client_id: contracts::string(&binding, "clientId")?.into(),
            token: String::new(),
            conversation_id: binding["conversationId"].as_str().map(str::to_owned),
        };
        require_save(tx, &auth, true, Some(&binding["destination"]))
    } else {
        let p = load(tx)?;
        if proposal["actor"]
            .as_str()
            .is_some_and(|id| p.clients.contains_key(id))
        {
            return Err(Error::domain(
                "CONVERSATION_REQUIRED",
                "This older proposal has no conversation consent binding. Review it as a new explicitly selected capture.",
            ));
        }
        Ok(None)
    }
}

pub(super) fn restricted(tx: &impl View, auth: &Auth) -> Result<bool> {
    Ok(selection(&load(tx)?, auth)?.is_some())
}

/// Return a confirmation without replaying historical memory text into a new context.
pub(super) fn scoped_receipt(tx: &impl View, auth: &Auth, receipt: Value) -> Result<Value> {
    if !restricted(tx, auth)? {
        return Ok(receipt);
    }
    let op = contracts::string(&receipt, "operationId")?;
    let workspace = metadata(tx, "workspace")?;
    let generation = contracts::string(&workspace, "generation")?;
    let binding_key = format!("memoryCapture/{generation}/{}/{op}", auth.client_id);
    let bound = tx
        .optional_get(V1_META, &binding_key)?
        .ok_or_else(super::not_found)?;
    if bound["conversationId"].as_str() != auth.conversation_id.as_deref() {
        return Err(super::not_found());
    }
    let key = super::operation_key(generation, &auth.client_id, op);
    let operation = tx
        .get(super::OPERATIONS, &key)?
        .or(tx.get(super::INBOX_OPERATIONS, &key)?)
        .ok_or_else(super::not_found)?;
    let mut out = json!({"operationId":op,"generation":generation,"requestHash":operation["requestHash"],"privacyScoped":true,"conversationId":auth.conversation_id});
    if receipt["record"].is_object() {
        out["record"] = json!({"id":receipt["record"]["id"],"revision":receipt["record"]["revision"],"kind":receipt["record"]["kind"],"status":receipt["record"]["status"]});
    }
    if receipt["lifecycle"].is_object() {
        out["lifecycle"] = receipt["lifecycle"].clone();
    }
    if receipt["proposal"].is_object() {
        let p = &receipt["proposal"];
        out["proposal"] = json!({"id":p["id"],"actor":p["actor"],"workspaceId":p["workspaceId"],"generation":p["generation"],"status":p["status"],"revision":p["revision"]});
    }
    Ok(out)
}

pub(super) fn proposal_status(tx: &impl View, auth: &Auth, id: &str) -> Result<Value> {
    let binding = tx
        .optional_get(V1_META, &format!("memoryProposal/{id}"))?
        .ok_or_else(super::not_found)?;
    if binding["clientId"] != auth.client_id
        || binding["conversationId"].as_str() != auth.conversation_id.as_deref()
    {
        return Err(super::not_found());
    }
    let p = tx.get(super::PROPOSALS, id)?.ok_or_else(super::not_found)?;
    let workspace = metadata(tx, "workspace")?;
    if p["generation"] != workspace["generation"] {
        return Err(super::not_found());
    }
    let review = &p["receipt"];
    Ok(
        json!({"privacyScoped":true,"id":p["id"],"actor":p["actor"],"workspaceId":p["workspaceId"],"generation":p["generation"],"status":p["status"],"revision":p["revision"],"receipt":{"proposalId":review["proposalId"],"status":review["status"],"operationId":review["operationId"],"generation":review["generation"],"receipt":{"operationId":review["receipt"]["operationId"],"generation":review["receipt"]["generation"],"record":{"id":review["receipt"]["record"]["id"],"revision":review["receipt"]["record"]["revision"]}}}}),
    )
}

pub(super) fn annotate(tx: &impl View, r: &mut Value) -> Result<()> {
    let p = load(tx)?;
    r["classification"] = serde_json::to_value(destination(&p, r))?;
    Ok(())
}

pub(super) fn controls(tx: &impl View, auth: &Auth) -> Result<Value> {
    let p = load(tx)?;
    let selected = selection(&p, auth)?;
    Ok(match selected {
        Some((client, selected)) => {
            let mut out = serde_json::to_value(selected)?;
            out["configured"] = json!(true);
            out["revision"] = json!(p.revision);
            out["conversationId"] = json!(auth.conversation_id);
            out["personalSaving"] = json!(client.personal_saving);
            out["workSaving"] = json!(client.work_saving);
            out["workspaces"] = json!(client.workspaces);
            out["historyNotice"] = json!(
                "These settings control M.O.T.H.E.R memory, separately from the host chat app's conversation history."
            );
            out
        }
        None => json!({"configured":false,"revision":p.revision,"legacyPreferencesPreserved":true}),
    })
}

pub(super) fn require_save(
    tx: &impl View,
    auth: &Auth,
    proposal: bool,
    requested: Option<&Value>,
) -> Result<Option<Destination>> {
    let p = load(tx)?;
    let Some((client, selected)) = selection(&p, auth)? else {
        if requested.is_some() {
            return Err(invalid(
                "Configure a destination with the owner before classified capture.",
            ));
        }
        return Ok(None);
    };
    if selected.save_memories == Saving::Off {
        return Err(Error::domain(
            "MEMORY_SAVING_OFF",
            "Saving is off for this conversation. No memory or capture draft was retained.",
        ));
    }
    let target = selected.destination.as_ref().ok_or_else(|| {
        Error::domain(
            "DESTINATION_REQUIRED",
            "Choose personal or a work workspace before saving mixed or uncertain information.",
        )
    })?;
    if let Some(requested) = requested {
        let requested: Destination = serde_json::from_value(requested.clone())?;
        if &requested != target {
            return Err(Error::domain(
                "DESTINATION_REQUIRED",
                "The requested destination differs from the owner's selected destination.",
            ));
        }
    }
    let saving = match target.area {
        Area::Personal => client.personal_saving,
        Area::Work
            if target
                .workspace
                .as_ref()
                .is_some_and(|w| client.workspaces.contains(w)) =>
        {
            client.work_saving
        }
        _ => Saving::Off,
    };
    if saving == Saving::Off {
        return Err(Error::domain(
            "MEMORY_SAVING_OFF",
            "Saving to this area or workspace is not enabled for this connected source.",
        ));
    }
    if !proposal && (saving == Saving::Ask || selected.save_memories == Saving::Ask) {
        return Err(Error::domain(
            "MEMORY_APPROVAL_REQUIRED",
            "Ask me requires an owner-reviewed proposal before an accepted memory is created.",
        ));
    }
    Ok(Some(target.clone()))
}

pub(super) fn preserve_tag_area(
    tx: &redb::WriteTransaction,
    before: &Value,
    after: &Value,
) -> Result<()> {
    if crate::tags::only_change(before, after)
        && let Some(destination) = classified(&load(tx)?, before)
    {
        classify_saved(tx, after, destination)?;
    }
    Ok(())
}

pub(super) fn classify_saved(
    tx: &redb::WriteTransaction,
    record: &Value,
    destination: &Destination,
) -> Result<()> {
    let mut p = load(tx)?;
    let id = contracts::string(record, "id")?;
    let revision = record["revision"]
        .as_u64()
        .ok_or_else(|| invalid("Invalid record revision"))?;
    let previous = p.classifications.get(id);
    if previous.is_some_and(|c| &c.destination != destination)
        || (previous.is_none() && revision > 1)
    {
        return Err(Error::domain(
            "DESTINATION_REQUIRED",
            "Saving new information does not move an existing original to another area. Review its classification separately or save a new work extract.",
        ));
    }
    let work_extract = previous.is_some_and(|c| c.work_extract);
    if work_extract
        && (["sources", "references"]
            .iter()
            .any(|key| record[*key].as_array().is_some_and(|a| !a.is_empty()))
            || has_original_link(tx, record)?)
    {
        return Err(Error::domain(
            "DESTINATION_REQUIRED",
            "A work extract cannot acquire private original links during a correction.",
        ));
    }
    p.classifications.insert(
        id.to_owned(),
        Classification {
            destination: destination.clone(),
            record_revision: revision,
            work_extract,
        },
    );
    persist_policy(tx, &p)
}

impl GardenStore {
    /// Inspect owner preferences without reading canonical content or credentials.
    pub fn memory_controls_overview(&self) -> Result<Value> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        let p = load(&tx)?;
        Ok(
            json!({"revision":p.revision,"clients":p.clients,"classifications":p.classifications,"workspace":metadata(&tx,"workspace")?,"connections":tx.keys(super::PRINCIPALS)?,"notice":"M.O.T.H.E.R memory controls do not change the host chat app's conversation history."}),
        )
    }

    /// Save explicit owner preferences or classification with revision and operation checks.
    pub fn set_memory_controls(&self, request: Value) -> Result<Value> {
        let tx = self.db.begin_write().map_err(unavailable)?;
        let workspace = metadata(&tx, "workspace")?;
        if request["workspaceId"] != workspace["id"]
            || request["generation"] != workspace["generation"]
        {
            return Err(Error::domain(
                "WORKSPACE_MISMATCH",
                "Memory controls belong to a different workspace generation.",
            ));
        }
        let op = contracts::string(&request, "operationId")?;
        contracts::id(op)?;
        let key = format!("memoryPrivacyOperation/{op}");
        let hash = contracts::hash(&serde_json::to_string(&request)?);
        if let Some(prior) = tx.optional_get(V1_META, &key)? {
            if prior["hash"] != hash {
                return Err(super::reused());
            }
            return Ok(prior["receipt"].clone());
        }
        let mut p = load(&tx)?;
        if request["expectedRevision"].as_u64() != Some(p.revision) {
            return Err(Error::domain(
                "REVISION_CONFLICT",
                "Memory controls changed. Read current preferences before trying again.",
            ));
        }
        match request["action"].as_str() {
            Some("preferences") => {
                let client = contracts::string(&request, "clientId")?;
                if tx.get(super::PRINCIPALS, client)?.is_none() {
                    return Err(invalid("Choose an existing authorized connection."));
                }
                let prefs: ClientPreferences =
                    serde_json::from_value(request["preferences"].clone())?;
                if prefs.conversations.len() > 128 || prefs.workspaces.len() > 128 {
                    return Err(invalid("Too many configured conversations or workspaces."));
                }
                if prefs
                    .active_conversation
                    .as_ref()
                    .is_some_and(|id| !prefs.conversations.contains_key(id))
                    || (prefs.conversations.len() > 1 && prefs.active_conversation.is_none())
                {
                    return Err(invalid(
                        "Select the active conversation for this connection. Use separate owner-issued connections for simultaneous independent conversations.",
                    ));
                }
                for (id, c) in &prefs.conversations {
                    validate_conversation(id)?;
                    c.validate()?;
                }
                if prefs
                    .workspaces
                    .iter()
                    .any(|w| w.trim().is_empty() || w.len() > 120)
                {
                    return Err(invalid("Invalid workspace selection."));
                }
                p.clients.insert(client.to_owned(), prefs);
            }
            Some("classify") => {
                let id = contracts::string(&request, "id")?;
                let r = record(&tx, id)?;
                if request["recordRevision"] != r["revision"] {
                    return Err(Error::domain(
                        "REVISION_CONFLICT",
                        "The original changed. Review its current wording before classification.",
                    ));
                }
                let target: Destination = serde_json::from_value(request["destination"].clone())?;
                target.validate()?;
                let extract = request["workExtract"].as_bool().unwrap_or(false);
                if extract && has_original_link(&tx, &r)? {
                    return Err(invalid(
                        "Remove links and identifiers of private originals from the reviewed work extract text.",
                    ));
                }
                if extract
                    && (target.area != Area::Work
                        || r["sources"].as_array().is_some_and(|a| !a.is_empty())
                        || r["references"].as_array().is_some_and(|a| !a.is_empty()))
                {
                    return Err(invalid(
                        "A work extract must be a separately reviewed work record with no source links or references to private originals.",
                    ));
                }
                p.classifications.insert(
                    id.to_owned(),
                    Classification {
                        destination: target,
                        record_revision: r["revision"]
                            .as_u64()
                            .ok_or_else(|| invalid("Invalid revision"))?,
                        work_extract: extract,
                    },
                );
            }
            _ => return Err(invalid("Unknown memory control action.")),
        }
        p.revision += 1;
        let receipt = json!({"saved":true,"revision":p.revision,"operationId":op});
        persist_policy(&tx, &p)?;
        put(&tx, V1_META, &key, &json!({"hash":hash,"receipt":receipt}))?;
        tx.commit().map_err(unavailable)?;
        Ok(receipt)
    }

    /// A scoped conversation cannot use unclassified graph/media paths as a recall side door.
    pub fn require_unscoped_memory_path(&self, auth: &Auth) -> Result<()> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        let p = load(&tx)?;
        if selection(&p, auth)?.is_some() {
            return Err(Error::domain(
                "CONTEXT_PATH_UNAVAILABLE",
                "Relationship and attachment tools are not enabled for this scoped conversation. Selected memory reading remains available.",
            ));
        }
        Ok(())
    }

    pub fn memory_policy_stamp(&self, auth: &Auth) -> Result<Value> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        stamp(&tx, auth)
    }
}

pub(super) fn has_original_link(tx: &impl View, r: &Value) -> Result<bool> {
    let text = format!(
        "{}\n{}",
        r["title"].as_str().unwrap_or_default(),
        r["content"].as_str().unwrap_or_default()
    );
    Ok(tx
        .keys(RECORDS)?
        .iter()
        .any(|id| r["id"] != *id && text.contains(id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn classified_capture_rejects_capacity_growth_without_persisting_policy() {
        let dir = tempfile::tempdir().unwrap();
        let store = GardenStore::initialize(
            dir.path().join("synthetic.redb"),
            &Uuid::new_v4().to_string(),
            &Uuid::new_v4().to_string(),
        )
        .unwrap();
        store.v1_initialize("Synthetic capacity fixture").unwrap();
        let destination = Destination {
            area: Area::Personal,
            workspace: None,
            project: None,
        };
        let classification = Classification {
            destination: destination.clone(),
            record_revision: 1,
            work_extract: false,
        };
        let mut policy = Policy {
            revision: 1,
            ..Policy::default()
        };
        let empty_size = serde_json::to_vec(&policy).unwrap().len();
        let entry_size = 36 + 4 + serde_json::to_vec(&classification).unwrap().len();
        let count = (1_048_576 - empty_size + 1) / entry_size;
        for index in 0..count {
            policy.classifications.insert(
                Uuid::from_u128(index as u128 + 1).to_string(),
                classification.clone(),
            );
        }
        let before = serde_json::to_value(&policy).unwrap();
        assert!(serde_json::to_vec(&policy).unwrap().len() <= 1_048_576);
        assert!(serde_json::to_vec(&policy).unwrap().len() + entry_size > 1_048_576);
        let tx = store.db.begin_write().unwrap();
        put(&tx, V1_META, KEY, &before).unwrap();
        tx.commit().unwrap();

        let tx = store.db.begin_write().unwrap();
        let record = json!({"id":Uuid::new_v4().to_string(),"revision":1});
        let error = classify_saved(&tx, &record, &destination).unwrap_err();
        assert_eq!(error.code(), "INVALID_INPUT");
        assert_eq!(tx.optional_get(V1_META, KEY).unwrap(), Some(before.clone()));
        // Even a caller committing after rejection cannot persist an expanded map.
        tx.commit().unwrap();
        let tx = store.db.begin_read().unwrap();
        assert_eq!(tx.optional_get(V1_META, KEY).unwrap(), Some(before));
    }
}
