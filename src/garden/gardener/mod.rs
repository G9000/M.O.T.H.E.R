//! One decision inside the same write transaction as the mutation and its receipt.
mod activity;
pub(super) mod index;
pub(super) mod origin;
mod policy;
mod scan;

use super::{
    AccessMode, Auth, GardenStore, INBOX_OPERATIONS, OPERATIONS, PINS, PRINCIPALS, Principal,
    Result, Value, View, Write, WriteOrigin, contracts, identity, invalid, key, memory_controls,
    memory_tags, principal, propose, record,
    settings::{self, Settings},
    string, summary_review, unavailable, write_transaction,
};
use crate::{capture, error::Error, memory_controls::Destination};
pub(super) use activity::{audit, audit_operation, decorate, stale_review};
pub(super) use policy::Permission;
use policy::{Effective, Mode};
use redb::WriteTransaction;
pub(super) use scan::{identical, scan};
use serde_json::json;

pub(super) fn guard_writer(
    tx: &WriteTransaction,
    auth: &Auth,
    tool: &str,
    args: &Value,
) -> Result<()> {
    if (tool != "mother_pin_record" && args["record"]["kind"] != "memory")
        || !policy::configured(tx, &auth.client_id)?
    {
        return Ok(());
    }
    let mut p = principal(tx, auth, "read")?;
    let policy = policy::load(tx, &auth.client_id, &p)?;
    memory_controls::narrow(tx, auth, &mut p)?;
    if tool == "mother_pin_record" {
        let id = string(args, "id")?;
        p.access.require(id)?;
        return if record(tx, id)?["kind"] == "memory" {
            Err(Error::domain(
                "FORBIDDEN",
                "Memory pins are reserved for the owner on a gardening connection.",
            ))
        } else {
            Ok(())
        };
    }
    policy.permits_changes()?;
    if let Some(id) = args["id"].as_str() {
        p.access.require(id)?;
        let original = record(tx, id)?;
        if !policy.includes(&memory_controls::destinations(tx)?(&original)) || excluded(&original) {
            return Err(forbidden());
        }
        if tool == "mother_write_record" {
            return Err(Error::domain(
                "MEMORY_APPROVAL_REQUIRED",
                "Use the bounded gardening tools for organization. Submit changes of meaning for owner review.",
            ));
        }
    }
    if excluded(&args["record"]) {
        return Err(forbidden());
    }
    Ok(())
}

fn forbidden() -> Error {
    Error::domain(
        "FORBIDDEN",
        "This memory is outside the allowed gardening boundary.",
    )
}

pub(super) fn vocabulary_filter(
    tx: &impl View,
    auth: &Auth,
) -> Result<impl Fn(&Value, &Destination) -> bool> {
    let grant = principal(tx, auth, "read")?;
    let policy = policy::load(tx, &auth.client_id, &grant)?;
    if !policy.current_grant() {
        return Err(forbidden());
    }
    Ok(move |r: &Value, destination: &Destination| policy.includes(destination) && !excluded(r))
}

fn labels(r: &Value) -> impl Iterator<Item = &str> {
    r["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(
            r["tagAliases"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| &v["alias"]),
        )
        .filter_map(Value::as_str)
}

pub(super) fn excluded(r: &Value) -> bool {
    crate::gardening::skip_reflection(r)
        || labels(r).any(capture::excluded_from_curation)
        || ["title", "content"]
            .iter()
            .any(|k| r[k].as_str().is_some_and(capture::excluded_from_curation))
}

fn protected(settings: &Settings, r: &Value) -> bool {
    let privacy = settings.privacy(r);
    privacy.visibility != settings::Visibility::Private
        || privacy.sensitivity == settings::Sensitivity::Sensitive
        || r["privacy"]["sensitivity"] == "sensitive"
        || settings::sensitive_heading(r)
        || labels(r).any(capture::sensitive_for_curation)
        || ["title", "content"]
            .iter()
            .any(|k| r[k].as_str().is_some_and(capture::sensitive_for_curation))
        || r.get("sourceReview").is_some()
        || r["content"]
            .as_str()
            .and_then(capture::saved)
            .is_some_and(|s| s.has_corrections())
}

fn shared_ids(tx: &impl View) -> Result<std::collections::HashSet<String>> {
    let mut ids = std::collections::HashSet::new();
    for row in tx.values(PRINCIPALS)? {
        let p: Principal = serde_json::from_value(row)?;
        if p.access.mode == AccessMode::Shared {
            ids.extend(p.access.records);
        }
    }
    Ok(ids)
}

pub(super) struct Target<'a> {
    pub id: &'a str,
    pub peer: Option<&'a str>,
}

pub(super) fn review_access(
    tx: &WriteTransaction,
    proposal: &Value,
    proposer: &mut Principal,
    targets: &[Target<'_>],
    destination: Option<&Destination>,
) -> Result<()> {
    let actor = string(proposal, "actor")?;
    let policy = policy::load(tx, actor, proposer)?;
    if stale_review(tx, proposal)? {
        return Err(Error::domain(
            "CONFLICT",
            "Curation changed after this tag proposal. Review a new change.",
        ));
    }
    if !policy.configured() && proposal.get("lifecycle").is_none() {
        return Ok(());
    }
    policy.permits_changes()?;
    super::require_principal_scope(proposer, "read")?;
    super::narrow_privacy(tx, proposer)?;
    let binding = tx.optional_get(
        super::V1_META,
        &format!("memoryProposal/{}", string(proposal, "id")?),
    )?;
    let auth = Auth {
        client_id: actor.into(),
        token: String::new(),
        conversation_id: binding
            .as_ref()
            .and_then(|b| b["conversationId"].as_str())
            .map(str::to_owned),
    };
    memory_controls::narrow(tx, &auth, proposer)?;
    if let Some(destination) = destination {
        memory_controls::require_destination(
            tx,
            destination,
            targets
                .iter()
                .flat_map(|t| std::iter::once(t.id).chain(t.peer).map(str::to_owned)),
        )?;
    }
    let classify = memory_controls::destinations(tx)?;
    for target in targets {
        let mut first = None;
        for id in std::iter::once(target.id).chain(target.peer) {
            proposer.access.require(id)?;
            let original = record(tx, id)?;
            let current = classify(&original);
            if excluded(&original)
                || !policy.includes(&current)
                || (policy.configured() && first.as_ref().is_some_and(|d| *d != current))
            {
                return Err(forbidden());
            }
            first = Some(current);
        }
    }
    Ok(())
}

pub(super) struct Gate {
    pub review: Option<&'static str>,
    pub destination: Option<Destination>,
    event: Option<activity::Event>,
}

impl Gate {
    pub fn prepare(
        tx: &WriteTransaction,
        auth: &Auth,
        tool: &str,
        args: &Value,
        permissions: &[Permission],
        targets: &[Target<'_>],
    ) -> Result<Self> {
        identity(tx, args)?;
        contracts::id(string(args, "operationId")?)?;
        let mut p = principal(tx, auth, "read")?;
        let policy = policy::load(tx, &auth.client_id, &p)?;
        policy.permits_changes()?;
        let legacy_archive = !policy.configured()
            && matches!(tool, "mother_archive_memory" | "mother_restore_memory");
        let writer =
            p.access.mode != AccessMode::Shared && p.scopes.iter().any(|s| s == "memory:write");
        if !writer
            && (legacy_archive
                || !p.scopes.iter().any(|s| {
                    s == "context:propose" || (policy.configured() && s == "memory:curate")
                }))
        {
            return Err(Error::domain(
                "FORBIDDEN",
                "This grant does not permit the requested curation.",
            ));
        }
        memory_controls::narrow(tx, auth, &mut p)?;
        let destination =
            memory_controls::require_save(tx, auth, !legacy_archive, args.get("destination"))?;
        let mut review = if legacy_archive {
            None
        } else if tool == "mother_propose_memory_archive" {
            Some("explicit_review")
        } else if policy.policy.mode != Mode::Autonomous {
            Some("supervised")
        } else if permissions
            .iter()
            .any(|op| !policy.policy.operations.contains(op))
        {
            Some("operation_requires_review")
        } else {
            match memory_controls::require_save(tx, auth, false, args.get("destination")) {
                Ok(_) => None,
                Err(e) if e.code() == "MEMORY_APPROVAL_REQUIRED" => Some("consent_requires_review"),
                Err(e) => return Err(e),
            }
        };
        let settings = Settings::load(tx)?;
        let classify = memory_controls::destinations(tx)?;
        let shared = if policy.configured() && review.is_none() {
            shared_ids(tx)?
        } else {
            Default::default()
        };
        for target in targets {
            let mut area = None;
            for id in std::iter::once(target.id).chain(target.peer) {
                p.access.require(id)?;
                let r = summary_review::inspect(tx, &p.access, id)?;
                let current = classify(&r);
                if !policy.includes(&current) || excluded(&r) {
                    return Err(forbidden());
                }
                if destination.as_ref().is_some_and(|d| *d != current)
                    || (policy.configured() && area.as_ref().is_some_and(|d| *d != current))
                {
                    return Err(Error::domain(
                        "DESTINATION_REQUIRED",
                        "Keep gardening within one allowed destination.",
                    ));
                }
                area = Some(current);
                if policy.configured() {
                    p.access.references(&r)?;
                    if protected(&settings, &r) || shared.contains(id) || settings.keepsake(id) {
                        review.get_or_insert("protected_memory");
                    }
                    if tx.get(PINS, id)?.is_some() && tool == "mother_archive_memory" {
                        review.get_or_insert("pinned_memory");
                    }
                }
            }
        }
        let event = if policy.configured()
            || tool == "mother_organize_memory"
            || args.get("expectedCurationRevision").is_some()
        {
            Some(activity::Event::new(auth, tool, args, &policy, targets)?)
        } else {
            None
        };
        Ok(Self {
            review,
            destination,
            event,
        })
    }

    pub fn configured(&self) -> bool {
        self.event.is_some()
    }

    pub fn replay(&self, tx: &WriteTransaction, auth: &Auth) -> Result<Option<Value>> {
        self.event
            .as_ref()
            .map_or(Ok(None), |event| activity::replay(tx, auth, event))
    }

    pub fn conflict(
        self,
        tx: WriteTransaction,
        store: &GardenStore,
        auth: &Auth,
        error: Error,
    ) -> Result<Value> {
        if error.code() == "CONFLICT"
            && let Some(event) = self.event
        {
            activity::conflict(tx, store, auth, self.destination.as_ref(), event)?;
        }
        Err(error)
    }

    pub fn finish(
        self,
        tx: &WriteTransaction,
        store: &GardenStore,
        auth: &Auth,
        mut receipt: Value,
        before: Option<activity::Snapshot>,
    ) -> Result<Value> {
        if let Some(id) = receipt["proposal"]["id"].as_str() {
            memory_controls::bind_proposal(tx, auth, id, self.destination.as_ref())?;
        }
        if let Some(event) = self.event {
            event.save(tx, store, &receipt, before, self.review)?;
        }
        receipt = memory_controls::scoped_receipt(tx, auth, receipt)?;
        decorate(tx, auth, &mut receipt)?;
        Ok(receipt)
    }

    pub fn snapshot(&self, tx: &impl View) -> Result<Option<activity::Snapshot>> {
        if let Some(event) = &self.event
            && self.review.is_none()
        {
            return activity::snapshot(tx, &event.record_id).map(Some);
        }
        Ok(None)
    }
}

pub(super) fn tags(
    store: &GardenStore,
    tx: WriteTransaction,
    auth: &Auth,
    tool: &str,
    mut args: Value,
) -> Result<Value> {
    let id = string(&args, "id")?.to_owned();
    contracts::id(&id)?;
    contracts::integer(&args, "expectedRevision", 1, 9_007_199_254_740_991)?;
    let mut permissions = Vec::new();
    if tool == "mother_merge_tags" {
        permissions.push(Permission::MergeTags);
    } else {
        if tool == "mother_create_tag" || args["add"].as_array().is_some_and(|a| !a.is_empty()) {
            permissions.push(Permission::AddTags);
        }
        if args["remove"].as_array().is_some_and(|a| !a.is_empty()) {
            permissions.push(Permission::RemoveTags);
        }
    }
    let mut gate = Gate::prepare(
        &tx,
        auth,
        tool,
        &args,
        &permissions,
        &[Target {
            id: &id,
            peer: None,
        }],
    )?;
    if let Some(receipt) = gate.replay(&tx, auth)? {
        return Ok(receipt);
    }
    let k = key(&args, &auth.client_id)?;
    if tx.get(OPERATIONS, &k)?.is_some() {
        return Err(super::reused());
    }
    if tx.get(INBOX_OPERATIONS, &k)?.is_some() {
        gate.review = Some("prior_submission");
        gate.event = None;
    }
    if args.get("expectedCurationRevision").is_some() {
        let expected =
            contracts::integer(&args, "expectedCurationRevision", 0, 9_007_199_254_740_991)?;
        if gate.review != Some("prior_submission")
            && super::curation::revision(&tx, &id)? != expected
        {
            return gate.conflict(
                tx,
                store,
                auth,
                Error::domain(
                    "CONFLICT",
                    "Curation changed. Read the memory again before editing tags.",
                ),
            );
        }
    }
    if let Some(object) = args.as_object_mut() {
        object.remove("destination");
        object.remove("expectedCurationRevision");
    }
    let mut proposal = match memory_tags::draft(&tx, auth, tool, args) {
        Ok(draft) => draft,
        Err(error) => return gate.conflict(tx, store, auth, error),
    };
    if gate.configured() {
        for name in labels(&proposal["record"]) {
            if capture::excluded_from_curation(name) {
                return Err(forbidden());
            }
            if capture::sensitive_for_curation(name) {
                gate.review.get_or_insert("sensitive_label");
            }
        }
        if gate.review.is_some() {
            let revision = super::curation::revision(&tx, &id)?;
            proposal["source"] = json!(format!(
                "{} (curation revision {revision})",
                string(&proposal, "source")?
            ));
        }
    }
    memory_controls::bind_operation(&tx, auth, &proposal, gate.destination.as_ref())?;
    let before = gate.snapshot(&tx)?;
    let receipt = if gate.review.is_some() {
        propose(&tx, auth, proposal, store.clock.as_ref(), true)?
    } else {
        let draft = &proposal["record"];
        if !crate::tags::only_change(&record(&tx, &id)?, draft) {
            return Err(invalid("Only tags may change during tag curation."));
        }
        let input = Write::parse(
            json!({"workspaceId":proposal["workspaceId"],"generation":proposal["generation"],
            "operationId":proposal["operationId"],"id":id,"expectedRevision":proposal["expectedRevision"],"record":draft}),
        )?;
        write_transaction(
            &tx,
            &auth.client_id,
            &input,
            store.clock.as_ref(),
            WriteOrigin::Gardening,
        )?
    };
    let result = gate.finish(&tx, store, auth, receipt, before)?;
    tx.commit().map_err(unavailable)?;
    Ok(result)
}
