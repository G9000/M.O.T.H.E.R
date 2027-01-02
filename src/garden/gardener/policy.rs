//! Trust is local to a grant and generation. Full backups carry the history, never the authority.
use super::super::{
    AccessMode, Auth, GardenStore, PRINCIPALS, Principal, Result, Value, View, check_family,
    contracts, curation, identity, inbox, invalid, metadata, principal, put, reused, string,
    unavailable,
};
use crate::{
    error::Error,
    memory_controls::{Area, Destination},
};
use redb::{Durability, ReadableDatabase};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Observation,
    #[default]
    Supervised,
    Autonomous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in super::super) enum Permission {
    AddTags,
    RemoveTags,
    MergeTags,
    Classify,
    Link,
    Unlink,
    Consolidate,
    ArchiveWorking,
    Restore,
    Reindex,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Policy {
    pub mode: Mode,
    pub suspended: bool,
    pub operations: BTreeSet<Permission>,
    pub personal: bool,
    pub unclassified: bool,
    pub workspaces: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Setting {
    generation: String,
    binding: String,
    policy: Policy,
    revision: u64,
    updated_at: String,
}

#[derive(Default)]
pub(super) struct Effective {
    pub revision: u64,
    pub policy: Policy,
    stale_grant: bool,
    updated_at: Option<String>,
}

fn eligible(p: &Principal) -> bool {
    p.access.mode != AccessMode::Shared
        && p.scopes.iter().any(|s| s == "read")
        && p.scopes
            .iter()
            .any(|s| matches!(s.as_str(), "memory:write" | "memory:curate"))
}

fn policy_key(client: &str) -> String {
    format!("gardeningPolicy:{client}")
}

pub(super) fn configured(tx: &impl View, client: &str) -> Result<bool> {
    Ok(tx
        .optional_get(curation::LOCAL, &policy_key(client))?
        .is_some())
}

fn binding(p: &Principal, client: &str) -> String {
    contracts::hash(&format!("gardening/v1/{client}/{}", p.token_hash))
}

pub(super) fn load(tx: &impl View, client: &str, p: &Principal) -> Result<Effective> {
    let Some(row) = tx.optional_get(curation::LOCAL, &policy_key(client))? else {
        return Ok(Effective::default());
    };
    let row: Setting = serde_json::from_value(row)?;
    let stale_grant = row.binding != binding(p, client)
        || row.generation != metadata(tx, "workspace")?["generation"]
        || (row.policy.mode == Mode::Autonomous && !eligible(p));
    Ok(Effective {
        revision: row.revision,
        policy: row.policy,
        updated_at: Some(row.updated_at),
        stale_grant,
    })
}

impl Effective {
    pub fn configured(&self) -> bool {
        self.revision != 0
    }

    pub fn current_grant(&self) -> bool {
        !self.stale_grant
    }

    pub fn permits_changes(&self) -> Result<()> {
        if self.stale_grant || self.policy.suspended || self.policy.mode == Mode::Observation {
            return Err(Error::domain(
                "FORBIDDEN",
                "Gardening is paused or read-only for this connection.",
            ));
        }
        Ok(())
    }

    pub fn includes(&self, target: &Destination) -> bool {
        if !self.configured() {
            return true;
        }
        match target.area {
            Area::Personal => self.policy.personal,
            Area::Unclassified => self.policy.unclassified,
            Area::Work => target
                .workspace
                .as_ref()
                .is_some_and(|w| self.policy.workspaces.contains(w)),
            Area::Mixed => false,
        }
    }

    pub fn summary(&self, p: &Principal) -> Value {
        json!({
            "configured":self.configured(),"revision":self.revision,
            "mode":if self.stale_grant { Mode::Observation } else {self.policy.mode},
            "suspended":self.policy.suspended || self.stale_grant,
            "operations":self.policy.operations,"eligible":eligible(p),
            "automatic":self.policy.mode==Mode::Autonomous && self.permits_changes().is_ok(),
            "requiresOwnerSetup":self.stale_grant,
            "legacySingleArchive":!self.configured() && p.scopes.iter().any(|s| s=="memory:write"),
            "agentsCannotChangeTrust":true
        })
    }
}

impl GardenStore {
    /// This connection's gardening authority, without other harnesses or owner-only workspace names.
    pub fn gardening_policy(&self, auth: &Auth) -> Result<Value> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        let p = principal(&tx, auth, "read")?;
        Ok(load(&tx, &auth.client_id, &p)?.summary(&p))
    }

    /// Owner-only policy for one existing grant. Changing the policy never changes its grant.
    pub fn set_gardening_policy(&self, request: Value) -> Result<Value> {
        let mut fields = request.clone();
        let map = fields
            .as_object_mut()
            .ok_or_else(|| invalid("Expected a gardening policy."))?;
        for key in [
            "workspaceId",
            "generation",
            "operationId",
            "clientId",
            "grantVersion",
            "expectedRevision",
        ] {
            map.remove(key);
        }
        let policy: Policy = serde_json::from_value(fields).map_err(|_| {
            invalid(
                "Use a gardening mode, suspension, operations and explicit workspace boundaries.",
            )
        })?;
        if policy.workspaces.len() > 128
            || policy.workspaces.iter().any(|w| {
                w.trim().is_empty()
                    || w.trim() != w
                    || w.len() > 120
                    || w.chars().any(char::is_control)
            })
        {
            return Err(invalid("Specify up to 128 exact workspace names."));
        }
        let client = string(&request, "clientId")?;
        let operation = string(&request, "operationId")?;
        contracts::id(operation)?;
        let mut tx = self.db.begin_write().map_err(unavailable)?;
        tx.set_durability(Durability::Immediate)
            .map_err(unavailable)?;
        identity(&tx, &request)?;
        check_family(&tx, inbox::OWNER, &request, "v1_curation")?;
        let receipt_key = format!(
            "curationReceipt:{}:{operation}",
            string(&request, "generation")?
        );
        if let Some(prior) = tx.get(curation::LOCAL, &receipt_key)? {
            if prior["request"] != request {
                return Err(reused());
            }
            return Ok(prior["receipt"].clone());
        }
        let p: Principal = serde_json::from_value(
            tx.get(PRINCIPALS, client)?
                .ok_or_else(|| Error::domain("NOT_FOUND", "Choose an existing connection."))?,
        )?;
        if let Some(version) = request.get("grantVersion")
            && *version != binding(&p, client)
        {
            return Err(Error::domain(
                "CONFLICT",
                "The credential changed. Refresh and review the current grant.",
            ));
        }
        if !policy.suspended && policy.mode == Mode::Autonomous {
            if !eligible(&p) {
                return Err(Error::domain(
                    "FORBIDDEN",
                    "Automatic curation requires a non-shared read grant with memory:curate or memory:write.",
                ));
            }
            if policy.operations.is_empty()
                || (!policy.personal && !policy.unclassified && policy.workspaces.is_empty())
            {
                return Err(invalid(
                    "Choose at least one automatic operation and one area or work workspace.",
                ));
            }
        }
        let current = load(&tx, client, &p)?;
        if request["expectedRevision"].as_u64() != Some(current.revision) {
            return Err(Error::domain(
                "CONFLICT",
                "The gardening policy changed. Refresh before saving.",
            ));
        }
        let revision = current
            .revision
            .checked_add(1)
            .filter(|v| *v <= 9_007_199_254_740_991)
            .ok_or_else(|| invalid("Gardening policy revision exhausted."))?;
        let updated_at = self
            .clock
            .now()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let row = json!({"policy":policy, "generation":request["generation"],"binding":binding(&p,client),
            "revision":revision,"updatedAt":updated_at});
        let receipt = json!({"saved":true,"clientId":client,"revision":revision,"updatedAt":updated_at,
            "operationId":operation,"generation":request["generation"]});
        put(&tx, curation::LOCAL, &policy_key(client), &row)?;
        put(
            &tx,
            curation::LOCAL,
            &receipt_key,
            &json!({"request":request,"receipt":receipt}),
        )?;
        tx.commit().map_err(unavailable)?;
        Ok(receipt)
    }

    /// Owner-only trust and recent activity. Absent policies retain the legacy contracts.
    pub fn gardening_overview(&self, before: Option<u64>) -> Result<Value> {
        let tx = self.db.begin_read().map_err(unavailable)?;
        let workspace = metadata(&tx, "workspace")?;
        let mut agents = Vec::new();
        for client in tx.keys(PRINCIPALS)? {
            let p: Principal = serde_json::from_value(
                tx.get(PRINCIPALS, &client)?
                    .ok_or_else(super::super::not_found)?,
            )?;
            if !p.scopes.iter().any(|s| s == "read") {
                continue;
            }
            let current = load(&tx, &client, &p)?;
            let authority = ["memory:write", "memory:curate", "context:propose", "read"]
                .into_iter()
                .find(|scope| p.scopes.iter().any(|s| s == scope));
            agents.push(
                json!({"clientId":client,"grantVersion":binding(&p,&client),"subject":p.access.subject,"policy":current.policy,
                "authority":authority,"effective":current.summary(&p),"updatedAt":current.updated_at}),
            );
        }
        let (items, next) = super::activity::page(&tx, &workspace, before)?;
        Ok(json!({"workspace":workspace,"agents":agents,"activity":items,"nextBefore":next}))
    }
}
