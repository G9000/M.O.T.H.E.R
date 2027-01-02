//! Owner-only reader settings. Receipts and counters are local to this generation.
use super::{
    GardenStore, Result, Value, View, contracts, identity, invalid, metadata, put, record, reused,
    settings::Settings, unavailable,
};
use crate::error::Error;
use serde_json::json;
pub(super) const LOCAL: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("garden_owner_curation");

pub(super) fn revision(tx: &impl View, id: &str) -> Result<u64> {
    Ok(tx
        .optional_get(LOCAL, &format!("curationRevision:{id}"))?
        .and_then(|v| v.as_u64())
        .unwrap_or(0))
}
pub(super) fn advance(tx: &redb::WriteTransaction, id: &str) -> Result<u64> {
    let next = revision(tx, id)?
        .checked_add(1)
        .filter(|n| *n <= 9_007_199_254_740_991)
        .ok_or_else(|| invalid("Curation revision limit reached."))?;
    put(tx, LOCAL, &format!("curationRevision:{id}"), &json!(next))?;
    Ok(next)
}
pub(super) fn state(tx: &impl View, id: &str) -> Result<Value> {
    let workspace = metadata(tx, "workspace")?;
    Ok(
        json!({"workspaceId":workspace["id"],"generation":workspace["generation"],"revision":revision(tx,id)?}),
    )
}
pub(super) fn ensure_unused(tx: &impl View, request: &Value) -> Result<()> {
    let key = format!(
        "curationReceipt:{}:{}",
        super::string(request, "generation")?,
        super::string(request, "operationId")?
    );
    if tx.optional_get(LOCAL, &key)?.is_some() {
        return Err(reused());
    }
    Ok(())
}
impl GardenStore {
    /// Atomically curate owner recall settings; retry an uncertain request unchanged.
    ///
    /// # Errors
    /// Refuses invalid identities, stale record/settings revisions and reused operations.
    pub fn v1_curate(&self, request: Value) -> Result<Value> {
        if request.get("action").is_some() {
            return super::archive::curate(self, request);
        }
        let fields = [
            "workspaceId",
            "generation",
            "operationId",
            "recordId",
            "expectedRecordRevision",
            "expectedCurationRevision",
            "keepsake",
            "eventDate",
        ];
        let mut allowed = fields.to_vec();
        allowed.push("privacy");
        contracts::strict(&request, &allowed)?;
        if fields.iter().any(|key| request.get(*key).is_none()) {
            return Err(invalid("All curation fields are required."));
        }
        let checked_id = |key: &str| -> Result<&str> {
            let value = request[key]
                .as_str()
                .ok_or_else(|| invalid("Expected an ID."))?;
            contracts::id(value)?;
            Ok(value)
        };
        checked_id("workspaceId")?;
        let generation = checked_id("generation")?;
        let operation = checked_id("operationId")?;
        let id = checked_id("recordId")?;
        let keepsake = request["keepsake"]
            .as_bool()
            .ok_or_else(|| invalid("Expected keepsake boolean."))?;
        let date = match &request["eventDate"] {
            Value::Null => None,
            Value::String(s) if super::settings::valid_date(s) => Some(s.as_str()),
            _ => return Err(invalid("Use a calendar date in YYYY-MM-DD format or null.")),
        };
        for key in ["expectedRecordRevision", "expectedCurationRevision"] {
            if request[key]
                .as_u64()
                .is_none_or(|n| n > 9_007_199_254_740_991)
            {
                return Err(invalid("Expected a safe revision."));
            }
        }
        let tx = self.db.begin_write().map_err(unavailable)?;
        identity(&tx, &request)?;
        super::check_family(&tx, super::inbox::OWNER, &request, "v1_curation")?;
        let key = format!("curationReceipt:{generation}:{operation}");
        if let Some(prior) = tx.get(LOCAL, &key)? {
            if prior["request"] != request {
                return Err(reused());
            }
            return Ok(prior["receipt"].clone());
        }
        let original = record(&tx, id)?;
        if original["revision"] != request["expectedRecordRevision"]
            || json!(revision(&tx, id)?) != request["expectedCurationRevision"]
        {
            return Err(Error::domain(
                "CONFLICT",
                "This account or its curation changed. Reopen it before choosing again.",
            ));
        }
        let mut settings = Settings::load(&tx)?;
        if let Some(privacy) = request.get("privacy") {
            if original["kind"] != "memory" {
                return Err(invalid("Only memories have privacy settings."));
            }
            let privacy = serde_json::from_value(privacy.clone())
                .map_err(|_| invalid("Invalid visibility or sensitivity."))?;
            settings.review(
                id,
                super::integer(&original, "revision", 1, 9_007_199_254_740_991)?,
                privacy,
            );
        }
        settings.curate(id, keepsake, date);
        settings.persist(&tx)?;
        let rev = advance(&tx, id)?;
        let mut receipt = json!({"operationId":request["operationId"],"recordId":id,"workspaceId":request["workspaceId"],"generation":request["generation"],"saved":true,
            "curation":{"revision":rev,"keepsake":keepsake,"eventDate":date}});
        if request.get("privacy").is_some() {
            receipt["curation"]["privacy"] = request["privacy"].clone();
        }
        put(
            &tx,
            LOCAL,
            &key,
            &json!({"request":request,"receipt":receipt}),
        )?;
        tx.commit().map_err(unavailable)?;
        Ok(receipt)
    }
}
