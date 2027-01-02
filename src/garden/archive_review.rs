//! A lifecycle proposal uses the v1 inbox and its receipts, without a replacement draft.
use super::super::{PENDING, PRINCIPALS, PROPOSALS, gardener, not_found};
use super::{
    Action, Batch, ClientAccess, Error, Principal, Result, Settings, Value, View, WriteTransaction,
    authorize, contracts, identity, inbox, invalid, memory, memory_controls, put, string,
};
use chrono::SecondsFormat;
use serde_json::json;
use uuid::Uuid;

fn pending(actor: &str, request: &Value, batch: &Batch, id: &str, at: &str) -> Value {
    let verb = match batch.action {
        Action::Archive => "Archive",
        Action::Restore => "Restore",
        Action::Classify => "Classify",
        Action::Link => "Link",
        Action::Unlink => "Unlink",
        Action::Reindex => "Reindex",
    };
    let n = batch.items.len();
    let title = format!("{verb} {n} {}", if n == 1 { "memory" } else { "memories" });
    json!({"id":id,"revision":1,"status":"pending","title":title,"actor":actor,
        "workspaceId":request["workspaceId"],"generation":request["generation"],
        "source":if batch.organizing() {"Memory organization review"} else {"Memory lifecycle review"},"lifecycle":batch,
        "createdAt":at,"updatedAt":at,"receipt":null})
}

pub(in super::super) fn proposal_summary(p: &Value) -> Value {
    let mut summary = json!({"id":p["id"],"actor":p["actor"],"workspaceId":p["workspaceId"],
        "generation":p["generation"],"status":p["status"],"revision":p["revision"],
        "title":p["title"],"source":p["source"],"createdAt":p["createdAt"],"updatedAt":p["updatedAt"],
        "action":p["lifecycle"]["action"],"itemCount":p["lifecycle"]["items"].as_array().map(Vec::len),
        "receipt":p["receipt"]});
    if let Some(conflict) = p.get("conflict") {
        summary["conflict"] = conflict.clone();
    }
    summary
}

fn admission(request: &Value, proposal: &Value) -> Value {
    json!({"operationId":request["operationId"],"generation":request["generation"],
        "requestHash":contracts::hash(&contracts::canonical(request)),"proposal":proposal_summary(proposal)})
}

pub(super) fn propose(
    tx: &WriteTransaction,
    actor: &str,
    request: &Value,
    batch: &Batch,
    at: &str,
) -> Result<Value> {
    let id = Uuid::new_v4().to_string();
    let mut p = pending(actor, request, batch, &id, at);
    let hash = crate::inbox::dedup(&p);
    if let Some(previous) = tx.get(PENDING, &hash)? {
        p = tx
            .get(PROPOSALS, previous.as_str().ok_or_else(not_found)?)?
            .ok_or_else(not_found)?;
    } else {
        put(tx, PROPOSALS, &id, &p)?;
        put(tx, PENDING, &hash, &p["id"])?;
    }
    Ok(admission(request, &p))
}

pub(in super::super) fn proposal_details(
    tx: &impl View,
    mut p: Value,
    access: &ClientAccess,
    workspace: &Value,
) -> Result<Value> {
    let batch = Batch::parse(&p["lifecycle"])?;
    batch.authorize(access)?;
    for target in batch.targets() {
        for id in std::iter::once(target.id).chain(target.peer) {
            if gardener::excluded(&memory(tx, id)?) {
                p["conflict"] = json!(true);
                p["lifecycle"]["items"] = json!([]);
                p["reviewItems"] = json!([]);
                p["receipt"] = Value::Null;
                return Ok(p);
            }
        }
    }
    let settings = Settings::load(tx)?;
    p["conflict"] = json!(
        p["generation"] != workspace["generation"]
            || (p["status"] == "pending" && batch.check(tx, &settings).is_err())
    );
    let mut rows = Vec::new();
    for item in &batch.items {
        let r = memory(tx, &item.id)?;
        let mut row =
            json!({"id":item.id,"title":r["title"],"actor":r["actor"],"revision":r["revision"]});
        if let Some(primary) = item.peer() {
            row["primaryTitle"] = memory(tx, &primary.id)?["title"].clone();
        }
        rows.push(row);
    }
    p["reviewItems"] = json!(rows);
    Ok(p)
}

pub(in super::super) fn review(
    tx: &WriteTransaction,
    p: &Value,
    request: &Value,
    clock: &dyn crate::garden::store::Clock,
) -> Result<Option<Value>> {
    if request["action"] == "dismiss" {
        return Ok(None);
    }
    if request.get("record").is_some() {
        return Err(invalid("An archive review cannot replace a record."));
    }
    identity(tx, p)?;
    let actor = string(p, "actor")?;
    let mut proposer: Principal =
        serde_json::from_value(tx.get(PRINCIPALS, actor)?.ok_or_else(|| {
            Error::domain("UNAUTHORIZED", "The proposer no longer has a grant.")
        })?)?;
    authorize(&proposer, true)?;
    let destination = memory_controls::review_destination(tx, p)?;
    let batch = Batch::parse(&p["lifecycle"])?;
    gardener::review_access(tx, p, &mut proposer, &batch.targets(), destination.as_ref())?;
    let at = clock.now().to_rfc3339_opts(SecondsFormat::Millis, true);
    batch.apply(tx, request, inbox::OWNER, &at).map(Some)
}

fn verify_operation<'a>(workspace: &Value, op: &'a Value, family: &str) -> Result<&'a Value> {
    contracts::strict(
        op,
        &[
            "actor",
            "generation",
            "operationId",
            "family",
            "requestHash",
            "request",
            "receipt",
        ],
    )?;
    let request = &op["request"];
    let actor = string(op, "actor")?;
    contracts::id(string(op, "generation")?)?;
    contracts::id(string(op, "operationId")?)?;
    if op["family"] != family
        || !(actor == inbox::OWNER || contracts::valid_client(actor))
        || request["workspaceId"] != workspace["id"]
        || request["generation"] != op["generation"]
        || request["operationId"] != op["operationId"]
        || op["requestHash"] != contracts::hash(&contracts::canonical(request))
    {
        return Err(invalid("Invalid archive operation."));
    }
    Ok(request)
}

fn verify_request(tx: &impl View, request: &Value) -> Result<Batch> {
    contracts::strict(
        request,
        &["workspaceId", "generation", "operationId", "lifecycle"],
    )?;
    let batch = Batch::parse(&request["lifecycle"])?;
    for item in &batch.items {
        if memory(tx, &item.id)?["revision"]
            .as_u64()
            .unwrap_or_default()
            < item.expected_revision
            || matches!(item.peer(), Some(primary) if memory(tx,&primary.id)?["revision"].as_u64().unwrap_or_default() < primary.expected_revision)
        {
            return Err(invalid(
                "Archive operation references an unavailable revision.",
            ));
        }
    }
    Ok(batch)
}

fn verify_commit(batch: &Batch, request: &Value, receipt: &Value) -> Result<()> {
    let at = string(receipt, "committedAt")?;
    contracts::timestamp(at)?;
    if *receipt != batch.receipt(request, at) {
        return Err(invalid("Archive receipt disagrees with its operation."));
    }
    Ok(())
}

pub(in super::super) fn audit_direct(tx: &impl View, workspace: &Value, op: &Value) -> Result<()> {
    let request = verify_operation(workspace, op, "archive")?;
    let batch = verify_request(tx, request)?;
    if batch.items.len() != 1 {
        return Err(invalid("A batch requires owner review."));
    }
    verify_commit(&batch, request, &op["receipt"])
}

pub(in super::super) fn audit_proposal(
    tx: &impl View,
    workspace: &Value,
    p: &Value,
    submitted: &Value,
    reviewed: Option<&Value>,
) -> Result<()> {
    let request = verify_operation(workspace, submitted, "propose")?;
    let batch = verify_request(tx, request)?;
    let id = string(p, "id")?;
    let actor = string(submitted, "actor")?;
    let at = string(p, "createdAt")?;
    contracts::id(id)?;
    let created = contracts::timestamp(at)?;
    let mut expected = pending(actor, request, &batch, id, at);
    if !contracts::valid_client(actor) || submitted["receipt"] != admission(request, &expected) {
        return Err(invalid("Invalid archive submission."));
    }
    if let Some(op) = reviewed {
        let review = verify_operation(workspace, op, "review")?;
        let saved = review["action"] == "save";
        if op["actor"] != inbox::OWNER
            || review["proposalId"] != id
            || review["expectedRevision"] != 1
            || crate::inbox::parse_review(review.clone())? != *review
            || review.get("record").is_some()
            || contracts::timestamp(string(p, "updatedAt")?)? < created
        {
            return Err(invalid("Invalid archive review."));
        }
        let status = if saved { "saved" } else { "dismissed" };
        let result = &op["receipt"]["receipt"];
        if saved {
            if op["generation"] != p["generation"] {
                return Err(invalid("Stale archive approval."));
            }
            verify_commit(&batch, review, result)?;
        } else if !result.is_null() {
            return Err(invalid("Dismissal cannot archive a memory."));
        }
        expected["status"] = json!(status);
        expected["revision"] = json!(2);
        expected["updatedAt"] = p["updatedAt"].clone();
        expected["receipt"] = json!({"proposalId":id,"status":status,"operationId":op["operationId"],
            "generation":op["generation"],"receipt":result});
        if op["receipt"] != expected["receipt"] {
            return Err(invalid("Invalid archive review receipt."));
        }
    }
    if *p != expected {
        return Err(invalid("Invalid archive proposal."));
    }
    Ok(())
}
