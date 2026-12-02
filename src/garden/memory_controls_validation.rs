//! Validate additive consent metadata before accepting a native backup or restore.
use super::{
    Area, Destination, KEY, Result, V1_META, Value, View, contracts, invalid, load, record,
    validate_conversation,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CaptureBinding {
    conversation_id: String,
    destination: Destination,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProposalBinding {
    client_id: String,
    conversation_id: String,
    destination: Destination,
}

pub(super) fn validate(tx: &impl View) -> Result<()> {
    let policy = load(tx)?;
    let has_policy = tx.optional_get(V1_META, KEY)?.is_some();
    if serde_json::to_vec(&policy)?.len() > 1_048_576 {
        return Err(invalid(
            "Memory preferences exceed the supported size limit.",
        ));
    }
    for (client, prefs) in &policy.clients {
        if !contracts::valid_client(client)
            || prefs.conversations.len() > 128
            || prefs.workspaces.len() > 128
            || prefs
                .workspaces
                .iter()
                .any(|w| w.trim().is_empty() || w.len() > 120)
        {
            return Err(invalid("Invalid saved memory preferences."));
        }
        for (id, controls) in &prefs.conversations {
            validate_conversation(id)?;
            controls.validate()?;
        }
        if let Some(active) = &prefs.active_conversation {
            validate_conversation(active)?;
            if !prefs.conversations.contains_key(active) {
                return Err(invalid("Active memory conversation is not configured."));
            }
        } else if prefs.conversations.len() > 1 {
            return Err(invalid(
                "Multiple memory conversations require an owner-selected active conversation.",
            ));
        }
    }
    for (id, classification) in &policy.classifications {
        contracts::id(id)?;
        classification.destination.validate()?;
        let original = record(tx, id)?;
        let revision = contracts::integer(&original, "revision", 1, 9_007_199_254_740_991)?;
        if classification.record_revision == 0 || classification.record_revision > revision {
            return Err(invalid(
                "Classification references an unavailable record revision.",
            ));
        }
        if classification.work_extract
            && (classification.destination.area != Area::Work
                || (classification.record_revision == revision
                    && (super::has_original_link(tx, &original)?
                        || ["sources", "references"].iter().any(|field| {
                            original[field]
                                .as_array()
                                .is_some_and(|values| !values.is_empty())
                        }))))
        {
            return Err(invalid(
                "A classified work extract contains private-original links.",
            ));
        }
    }
    for key in tx.keys(V1_META)? {
        if !has_policy
            && [
                "memoryPrivacyOperation/",
                "memoryCapture/",
                "memoryProposal/",
            ]
            .iter()
            .any(|prefix| key.starts_with(prefix))
        {
            return Err(invalid(
                "Memory consent metadata is missing its saved policy.",
            ));
        }
        if let Some(id) = key.strip_prefix("memoryPrivacyOperation/") {
            contracts::id(id)?;
            let row = required(tx, &key)?;
            contracts::strict(&row, &["hash", "receipt"])?;
            if !contracts::hex_digest(contracts::string(&row, "hash")?) {
                return Err(invalid("Invalid memory preference operation digest."));
            }
            let receipt = &row["receipt"];
            contracts::strict(receipt, &["saved", "revision", "operationId"])?;
            if receipt["saved"] != true || receipt["operationId"] != id {
                return Err(invalid("Invalid memory preference receipt."));
            }
            contracts::integer(receipt, "revision", 1, policy.revision)?;
        } else if let Some(suffix) = key.strip_prefix("memoryCapture/") {
            let parts = suffix.split('/').collect::<Vec<_>>();
            let [generation, client, operation] = parts.as_slice() else {
                return Err(invalid("Invalid memory capture binding key."));
            };
            contracts::id(generation)?;
            contracts::id(operation)?;
            if !contracts::valid_client(client) {
                return Err(invalid("Invalid memory capture contributor."));
            }
            let binding: CaptureBinding = serde_json::from_value(required(tx, &key)?)?;
            validate_conversation(&binding.conversation_id)?;
            validate_capture_destination(&binding.destination)?;
            let operation_key = super::super::operation_key(generation, client, operation);
            if tx
                .optional_get(super::super::OPERATIONS, &operation_key)?
                .is_none()
                && tx
                    .optional_get(super::super::INBOX_OPERATIONS, &operation_key)?
                    .is_none()
            {
                return Err(invalid("Memory capture binding has no retained operation."));
            }
        } else if let Some(id) = key.strip_prefix("memoryProposal/") {
            contracts::id(id)?;
            let binding: ProposalBinding = serde_json::from_value(required(tx, &key)?)?;
            validate_conversation(&binding.conversation_id)?;
            validate_capture_destination(&binding.destination)?;
            if !contracts::valid_client(&binding.client_id) {
                return Err(invalid("Invalid memory proposal contributor."));
            }
            let proposal = tx
                .optional_get(super::super::PROPOSALS, id)?
                .ok_or_else(|| invalid("Memory capture binding has no retained proposal."))?;
            if proposal["actor"] != binding.client_id {
                return Err(invalid(
                    "Memory proposal binding has a different contributor.",
                ));
            }
        }
    }
    // Grants are deliberately absent after restore. These are retained preferences,
    // not authority to reconnect clients or admit writes in the new generation.
    if has_policy && policy.revision == 0 {
        return Err(invalid(
            "Saved memory preferences require a positive revision.",
        ));
    }
    Ok(())
}

fn validate_capture_destination(destination: &Destination) -> Result<()> {
    destination.validate()?;
    if !matches!(destination.area, Area::Personal | Area::Work) {
        return Err(invalid(
            "A capture requires an explicit personal or work destination.",
        ));
    }
    Ok(())
}

fn required(tx: &impl View, key: &str) -> Result<Value> {
    tx.optional_get(V1_META, key)?
        .ok_or_else(|| invalid("Memory metadata disappeared during validation."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::garden::store::GardenStore;
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn native_backup_refuses_invalid_or_orphaned_consent_metadata() {
        for corruption in ["active_conversation", "classification", "receipt", "orphan"] {
            let dir = tempfile::tempdir().unwrap();
            let store = GardenStore::initialize(
                dir.path().join("synthetic.redb"),
                &Uuid::new_v4().to_string(),
                &Uuid::new_v4().to_string(),
            )
            .unwrap();
            store.v1_initialize("Synthetic backup consent").unwrap();
            let tx = store.db.begin_write().unwrap();
            let mut policy = json!({"revision":1,"clients":{},"classifications":{}});
            match corruption {
                "active_conversation" => {
                    policy["clients"]["synthetic"] = json!({
                        "personalSaving":"off","workSaving":"off","workspaces":[],
                        "activeConversation":"missing","conversations":{}
                    });
                }
                "classification" => {
                    policy["classifications"][Uuid::new_v4().to_string()] = json!({
                        "destination":{"area":"personal"},"recordRevision":1,"workExtract":false
                    });
                }
                "receipt" | "orphan" => {
                    let id = Uuid::new_v4().to_string();
                    super::super::put(
                        &tx,
                        V1_META,
                        &format!("memoryPrivacyOperation/{id}"),
                        &json!({
                            "hash":"invalid","receipt":{"saved":true,"revision":1,"operationId":id}
                        }),
                    )
                    .unwrap();
                }
                _ => unreachable!(),
            }
            if corruption != "orphan" {
                super::super::put(&tx, V1_META, KEY, &policy).unwrap();
            }
            tx.commit().unwrap();
            let destination = dir.path().join("backup");
            assert!(
                store.backup_to(&destination).is_err(),
                "accepted {corruption}"
            );
            assert!(
                !destination.exists(),
                "published invalid {corruption} backup"
            );
        }
    }
}
