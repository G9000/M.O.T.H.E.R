//! Turn a source statement about a person into a proposed graph batch.
//! Neither the person nor the assertion is created by this read.
use super::super::{Principal, context_read, principal_read, visible};
use super::{
    Auth, ClientAccess, Error, GardenStore, Result, contracts, graph, integer, invalid,
    memory_controls, metadata, not_found, recallable, settings, string, summary_review,
};
use crate::garden::{
    access::GardenAction,
    contracts::{GardenDraft, GardenRequest, GardenTool, Lifecycle},
};
use redb::ReadableDatabase;
use serde_json::{Value, json};
use uuid::Uuid;

fn authority(tx: &redb::ReadTransaction, auth: &Auth) -> Result<Principal> {
    memory_controls::require_unscoped_read(tx, &auth.client_id)?;
    principal_read(tx, auth, GardenAction::Propose).map_err(graph)?;
    principal_read(tx, auth, GardenAction::Read).map_err(graph)
}

impl GardenStore {
    /// Discovery hint only. The preview repeats all checks on its read snapshot.
    pub fn can_prepare_relationship(&self, auth: &Auth) -> bool {
        self.db.begin_read().ok().is_some_and(|tx| {
            super::principal(&tx, auth, "read").is_ok() && authority(&tx, auth).is_ok()
        })
    }
}

fn existing(
    tx: &redb::ReadTransaction,
    p: &Principal,
    id: &str,
    expected_type: &str,
    name: Option<&str>,
) -> Result<Value> {
    contracts::id(id)?;
    let (current, replacements) = context_read(tx, p, vec![id.into()]).map_err(graph)?;
    let record = current.get(id).ok_or_else(not_found)?;
    visible(p, record, &current, &replacements).map_err(graph)?;
    let GardenDraft::Entity {
        display_name,
        entity_type,
        aliases,
        ..
    } = &record.draft
    else {
        return Err(not_found());
    };
    if record.metadata.lifecycle != Lifecycle::Active
        || entity_type.split_once(':').map(|(_, t)| t)
            != expected_type.split_once(':').map(|(_, t)| t)
    {
        return Err(not_found());
    }
    if let Some(wanted) = name
        && !std::iter::once(display_name)
            .chain(aliases)
            .any(|s| s.to_lowercase() == wanted.to_lowercase())
    {
        return Err(invalid(
            "The source name does not match this entity's name or aliases.",
        ));
    }
    Ok(json!({"kind":"entity","refType":"existing","id":id}))
}

fn new_entity(items: &mut Vec<Value>, key: &str, kind: &str, name: &str) -> Value {
    items.push(json!({"itemKey":key,"mutation":"create","expectedRevision":0,
        "draft":{"kind":"entity","entityType":kind,"displayName":name,"aliases":[],"extensions":{}}}));
    json!({"kind":"entity","refType":"item","itemKey":key})
}

pub(super) fn prepare(
    tx: &redb::ReadTransaction,
    auth: &Auth,
    access: &ClientAccess,
    args: &Value,
) -> Result<Value> {
    let p = authority(tx, auth)?;
    contracts::strict(
        args,
        &[
            "memoryId",
            "expectedRevision",
            "speakerEntityId",
            "personEntityId",
            "createPerson",
            "targetEntityId",
            "createTarget",
        ],
    )?;
    let id = string(args, "memoryId")?;
    contracts::id(id)?;
    access.require(id)?;
    let source = summary_review::inspect(tx, access, id)?;
    if !recallable(&source)
        || source["kind"] != "memory"
        || settings::Settings::load(tx)?.hidden(id)
    {
        return Err(not_found());
    }
    let revision = integer(args, "expectedRevision", 1, 9_007_199_254_740_991)?;
    if source["revision"] != revision {
        return Err(Error::domain(
            "CONFLICT",
            "The memory changed. Read the current version first.",
        ));
    }
    let unsupported =
        || invalid("Select one explicit user relationship from a current sourced memory.");
    let saved = crate::capture::saved(string(&source, "content")?).ok_or_else(unsupported)?;
    let [passage] = saved.originals.as_slice() else {
        return Err(unsupported());
    };
    if source["basis"] == "model_inference" || saved.has_corrections() {
        return Err(unsupported());
    }
    let person = crate::capture::person(passage).ok_or_else(unsupported)?;
    let relationship = person.relationship.ok_or_else(unsupported)?;
    let mut items = Vec::new();
    let subject = match (args.get("personEntityId"), args.get("createPerson")) {
        (Some(Value::String(id)), None) if args["speakerEntityId"] != *id => {
            existing(tx, &p, id, "mother:person", Some(person.name))?
        }
        (None, Some(Value::Bool(true))) => {
            new_entity(&mut items, "person", "mother:person", person.name)
        }
        _ => {
            return Err(invalid(
                "Select a different existing personEntityId or explicitly set createPerson to true.",
            ));
        }
    };
    let (target, predicate) = match (
        person.target,
        args.get("speakerEntityId"),
        args.get("targetEntityId"),
        args.get("createTarget"),
    ) {
        (None, Some(Value::String(id)), None, None) => (
            existing(tx, &p, id, "mother:person", passage.author.as_deref())?,
            format!("mother:{relationship}_of"),
        ),
        (Some(t), None, Some(Value::String(id)), None) => (
            existing(tx, &p, id, t.entity_type, Some(t.display_name))?,
            format!("mother:{relationship}"),
        ),
        (Some(t), None, None, Some(Value::Bool(true))) => (
            new_entity(&mut items, "target", t.entity_type, t.display_name),
            format!("mother:{relationship}"),
        ),
        _ => {
            return Err(invalid(
                "Choose the speaker for a personal relationship, or an existing or new target for a named place or organization.",
            ));
        }
    };
    let workspace = metadata(tx, "workspace")?;
    let locator = format!(
        "urn:mother:v1:{}:{}:memory:{id}:revision:{revision}",
        string(&workspace, "id")?,
        string(&workspace, "generation")?
    );
    let observed = match passage.spoken_at {
        Some(at) => json!({"at":at,"sourceTimezone":null,"precision":"instant"}),
        None => json!({"at":null,"sourceTimezone":null,"precision":"unknown"}),
    };
    items.push(
        json!({"itemKey":"source","mutation":"create","expectedRevision":0,"draft":{
        "kind":"evidence","source":{"type":"uri","uri":locator},"excerpt":passage.text,
        "observedTime":observed,"extensions":{}}}),
    );
    items.push(json!({"itemKey":"relationship","mutation":"create","expectedRevision":0,"draft":{
        "kind":"assertion","subject":subject,"predicate":predicate,
        "object":{"type":"entityRef","entityRef":target},
        "validTime":{"validFrom":null,"validUntil":null,"sourceTimezone":null,"precision":"unknown"},
        "observedTime":observed,"confidence":null,"extensions":{},
        "evidence":[{"kind":"evidence","refType":"item","itemKey":"source"}]}}));
    let proposal = json!({"version":2,"workspaceId":workspace["id"],"generation":workspace["generation"],
        "operationId":Uuid::new_v4().to_string(),"requiredExtensions":{},"items":items});
    GardenRequest::parse(GardenTool::Propose, &proposal).map_err(graph)?;
    Ok(
        json!({"status":"preview","proposal":proposal,"memoryId":id,"revision":revision,
        "note":"Verify both identities and the source revision before proposing. Graph evidence is a separate snapshot with its own grants and lifecycle."}),
    )
}
