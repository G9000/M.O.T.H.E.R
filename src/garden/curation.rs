//! Owner-only reader settings. Receipts and counters are local to this generation.
use super::{
    GardenStore, Result, V1_META, Value, View, contracts, identity, invalid, metadata, put, record,
    reused, settings::Settings, unavailable,
};
use crate::error::Error;
use serde_json::json;
const LOCAL: redb::TableDefinition<&str, &[u8]> =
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
impl GardenStore {
    /// Atomically curate owner recall settings; retry an uncertain request unchanged.
    ///
    /// # Errors
    /// Refuses invalid identities, stale record/settings revisions and reused operations.
    pub fn v1_curate(&self, request: Value) -> Result<Value> {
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
        contracts::strict(&request, &fields)?;
        if fields.iter().any(|key| request.get(*key).is_none()) {
            return Err(invalid("All curation fields are required."));
        }
        for key in ["workspaceId", "generation", "operationId", "recordId"] {
            contracts::id(
                request[key]
                    .as_str()
                    .ok_or_else(|| invalid("Expected an ID."))?,
            )?;
        }
        let id = request["recordId"].as_str().expect("validated ID");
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
        let key = format!(
            "curationReceipt:{}:{}",
            request["generation"].as_str().unwrap(),
            request["operationId"].as_str().unwrap()
        );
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
        settings.curate(id, keepsake, date);
        let value = serde_json::to_value(&settings)?;
        if serde_json::to_vec(&value)?.len() > 1_048_576 {
            return Err(invalid("Recall settings exceed the workspace limit."));
        }
        put(&tx, V1_META, "recallSettings", &value)?;
        let rev = advance(&tx, id)?;
        let receipt = json!({"operationId":request["operationId"],"recordId":id,"workspaceId":request["workspaceId"],"generation":request["generation"],"saved":true,
            "curation":{"revision":rev,"keepsake":keepsake,"eventDate":date}});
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
