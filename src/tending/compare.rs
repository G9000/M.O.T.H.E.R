//! Compare two authorized record versions. Correction admission rechecks both in the owner transaction.
use super::{Backend, Connection, input, output};
use clap::Args;
use mother::error::{Error, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};
use uuid::Uuid;

#[cfg(test)]
mod acceptance;

#[derive(Debug, Args)]
pub(crate) struct Compare {
    #[arg(long)]
    config: PathBuf,
    #[arg(long, value_name = "RECORD_UUID")]
    left: Uuid,
    #[arg(long, value_name = "RECORD_UUID")]
    right: Uuid,
}

pub(crate) fn run(args: Compare) -> Result<()> {
    open_pair(
        &Connection::open(&args.config)?,
        &args.left.to_string(),
        &args.right.to_string(),
        None,
    )
}

pub(super) fn open_pair(
    conn: &Connection,
    left: &str,
    right: &str,
    expected_revisions: Option<[u64; 2]>,
) -> Result<()> {
    let report = compare(conn, left, right)?;
    if let Some(expected) = expected_revisions
        && ["left", "right"]
            .iter()
            .zip(expected)
            .any(|(side, rev)| report[*side]["record"]["revision"].as_u64() != Some(rev))
    {
        return Err(changed());
    }
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        crate::comparison_tui::run(&report, |target, text| propose(conn, &report, target, text))
    } else {
        output(report)
    }
}

fn changed() -> Error {
    Error::domain(
        "CONFLICT",
        "The compared accounts or permissions changed. Open a fresh comparison before proposing a correction.",
    )
}

fn correction_kinds(conn: &Connection) -> Result<Value> {
    match &conn.backend {
        Backend::Direct { store, auth } => Ok(json!(store.v1_comparison_kinds(auth)?)),
        Backend::Service(client) => {
            let capabilities =
                client.call_on_original_instance("mother_get_capabilities", &json!({}))?;
            Ok(if capabilities["v1"]["comparisonCorrectionReview"] == 1 {
                capabilities["v1"]["comparisonProposalKinds"].clone()
            } else {
                json!([])
            })
        }
    }
}

fn compare(conn: &Connection, left: &str, right: &str) -> Result<Value> {
    if left == right {
        return Err(input("Select two different record IDs."));
    }
    let kinds = correction_kinds(conn)?;
    let side = |id: &str| -> Result<Value> {
        let record = conn.call("mother_get_record", json!({"id":id}))?;
        let (history, status) =
            match conn.call("mother_get_record_history", json!({"id":id,"limit":100})) {
                Ok(history) if history["currentRevision"] == record["revision"] => {
                    (history, "available")
                }
                Ok(_) => return Err(changed()),
                Err(error) if error.code() == "FORBIDDEN" => (Value::Null, "restricted"),
                Err(error) if error.code() == "RESOURCE_LIMIT" => (Value::Null, "unavailable"),
                Err(error) => return Err(error),
            };
        let supported = kinds
            .as_array()
            .is_some_and(|kinds| kinds.contains(&record["kind"]));
        Ok(
            json!({"record":record,"history":history,"historyStatus":status,"proposalSupported":supported}),
        )
    };
    Ok(
        json!({"workspace":{"id":conn.workspace,"generation":conn.generation},"reviewer":conn.reviewer,
        "left":side(left)?,"right":side(right)?}),
    )
}

fn binding(record: &Value) -> Result<(&str, u64)> {
    record["id"]
        .as_str()
        .zip(record["revision"].as_u64())
        .ok_or_else(|| input("Comparison record is missing its ID or revision."))
}

fn corrected_content(original: &str, author: &str, text: &str) -> Result<String> {
    if let Ok(mut selected) = serde_json::from_str::<Value>(original)
        && selected["format"] == "mother.selected-conversation.v1"
    {
        let notes = selected
            .as_object_mut()
            .ok_or_else(|| input("Invalid selected conversation."))?
            .entry("corrections")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| input("The selected conversation has an invalid correction list."))?;
        notes.push(json!({"author":author,"text":text}));
        return Ok(selected.to_string());
    }
    Ok(format!(
        "Correction from {author}:\n{text}\n\nPrevious account:\n{original}"
    ))
}

fn operation(conn: &Connection, request: &Value) -> String {
    let hash = Sha256::new()
        .chain_update(b"mother/account-comparison/v1")
        .chain_update(json!([conn.reviewer, request]).to_string())
        .finalize();
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes).to_string()
}

fn propose(conn: &Connection, report: &Value, target_id: &str, text: &str) -> Result<Value> {
    if text.trim().is_empty() {
        return Err(input("Enter the correction in your own words."));
    }
    let sides = [&report["left"], &report["right"]];
    let target = sides
        .iter()
        .find(|s| s["record"]["id"] == target_id)
        .ok_or_else(|| input("Choose one of the two compared records."))?;
    if target["proposalSupported"] != true {
        return Err(Error::domain(
            "FORBIDDEN",
            "This connection does not support a reviewed correction to this record.",
        ));
    }
    let record = &target["record"];
    let mut draft = json!({});
    for field in [
        "kind",
        "title",
        "content",
        "status",
        "references",
        "sources",
        "basis",
    ] {
        if let Some(value) = record.get(field) {
            draft[field] = value.clone();
        }
    }
    let content = corrected_content(
        record["content"]
            .as_str()
            .ok_or_else(|| input("Record content is missing."))?,
        &conn.reviewer,
        text,
    )?;
    if content.encode_utf16().count() > 12_000 {
        return Err(input(
            "The original and correction exceed the record content limit.",
        ));
    }
    draft["content"] = content.into();
    let mut pair = [binding(&sides[0]["record"])?, binding(&sides[1]["record"])?];
    pair.sort_unstable();
    let mut request = json!({
        "workspaceId":conn.workspace,"generation":conn.generation, "id":target_id,
        "expectedRevision":record["revision"],"record":draft,
        "source":mother::gardening::comparison_source(pair[0],pair[1]),
        "basis":record["basis"].as_str().unwrap_or("source")
    });
    let op = operation(conn, &request);
    request["operationId"] = json!(op);
    let uncertain = || {
        Error::domain(
            "COMPARISON_UNCONFIRMED",
            format!(
                "Correction operation {op} is unconfirmed. Check mother_get_receipt with this operationId, or retry the same correction from this comparison."
            ),
        )
    };
    // When a receipt exists, replay the identical request so the owner verifies its full hash.
    // A committed operation can be recovered even if one of the records has since changed.
    if conn.receipt(&op)?.is_none() {
        for (id, revision) in pair {
            let fresh = conn.read(id)?.ok_or_else(changed)?;
            if fresh["revision"].as_u64() != Some(revision) {
                return Err(changed());
            }
        }
    }
    // The service ID is authenticated by the IPC handshake. A restart cannot downgrade
    // a checked two-source correction to an older owner's ordinary single-source proposal.
    let submission = match &conn.backend {
        Backend::Direct { .. } => conn.call("mother_propose_memory", request),
        Backend::Service(client) => {
            client.call_on_original_instance("mother_propose_memory", &request)
        }
    };
    let receipt = match submission {
        Ok(receipt) => receipt,
        Err(error) if error.code() == "STORE_UNAVAILABLE" || matches!(error, Error::Json(_)) => {
            conn.receipt(&op).ok().flatten().ok_or_else(uncertain)?
        }
        Err(error) => return Err(error),
    };
    let id = receipt["proposal"]["id"]
        .as_str()
        .filter(|_| receipt["operationId"] == op && receipt["generation"] == conn.generation)
        .ok_or_else(uncertain)?;
    let admitted = conn
        .call("mother_get_proposal", json!({"id":id}))
        .map_err(|e| {
            if e.code() == "STORE_UNAVAILABLE" {
                uncertain()
            } else {
                e
            }
        })?;
    let status = match admitted["status"].as_str() {
        Some("pending") => "awaiting_review",
        Some("saved") => "saved",
        Some("dismissed") => "dismissed",
        _ => return Err(uncertain()),
    };
    Ok(json!({"status":status,"proposalId":id,"operationId":op}))
}
