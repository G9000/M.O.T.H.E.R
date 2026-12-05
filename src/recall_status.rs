//! Evidence-scoped memory and relationship status, independent of archive age.
use serde_json::{Value, json};

/// Describe a context response after its grant and conversation restrictions apply.
/// Counts concern the query's accessible records; this never diagnoses capture or sync.
pub fn context_status(context: &Value) -> Value {
    let selection = &context["selection"];
    let excludes_memory = selection["kind"]
        .as_str()
        .is_some_and(|kind| kind != "memory");
    let count = selection["returnedByKind"]["memory"]
        .as_u64()
        .zip(selection["omittedByKind"]["memory"].as_u64())
        .and_then(|(returned, omitted)| returned.checked_add(omitted));
    let since = selection["updatedSince"].as_str();
    let (state, message) = if excludes_memory {
        (
            "not_checked",
            "This query selects another record type; memory updates were not checked.".to_owned(),
        )
    } else {
        match (count, since) {
            (Some(0), Some(date)) => ("no_matching_updates", format!("No memory records updated since {date} were found in the records this connection can access under these filters.")),
            (Some(0), None) => ("no_matches", "No matching memory records were found in the records this connection can access under these filters.".to_owned()),
            (Some(_), _) => ("matches", "Matching accessible memory records were found. Record update times do not establish experience dates or source sync health.".to_owned()),
            (None, _) => ("unknown", "Memory update coverage could not be established from this response.".to_owned()),
        }
    };
    let details = match context["pagination"]["hasMore"].as_bool() {
        Some(true) => "partial",
        Some(false) => "complete_for_query",
        None if selection["omittedRecords"].as_u64() == Some(0) => "complete_for_query",
        None => "unknown",
    };
    json!({
        "state":state,"scope":"accessible memory records","message":message,
        "matchingMemoryRecords":if excludes_memory {None} else {count},
        "filters":{"kind":selection["kind"],"query":selection["query"],"actor":selection["actor"],"profile":selection["profile"],"updatedSince":selection["updatedSince"],"updatedBefore":selection["updatedBefore"]},
        "coverage":{"counts":if count.is_some() {"complete_for_query"} else {"unknown"},"details":details,"archive":"not_assessed","access":"current grant and selected context only"},
        "timestamps":{"eventDate":"when the experience happened, when explicitly supplied","createdAt":"when the record was saved","updatedAt":"record revision time; not experience or source sync time"},
        "capture":{"state":"unknown"},"sourceSync":{"state":"unknown"},"indexing":{"state":"not_checked"},
        "dateDisplay":"Timestamps are RFC3339 instants. Render them in the user's configured timezone; date-only experience dates remain calendar dates."
    })
}

/// Interpret only observed graph availability, errors, or successful query counts.
pub fn graph_status(capabilities: &Value, error: Option<&str>, matches: Option<usize>) -> Value {
    let memory_available = capabilities["v1"]["available"].as_bool();
    let (state, message) = match error {
        Some("CONTEXT_PATH_UNAVAILABLE") => (
            "not_enabled",
            "Relationship tools are not enabled for this selected context. Selected memory reading remains available.",
        ),
        Some("FORBIDDEN" | "UNAUTHORIZED") => (
            "permission_denied",
            "This connection was denied relationship access.",
        ),
        Some("STORE_UNAVAILABLE" | "SERVICE_UNAVAILABLE" | "DISCONNECTED" | "RESTART_REQUIRED") => {
            (
                "unavailable",
                "The relationship service could not be reached for this check.",
            )
        }
        Some(_) => (
            "unknown",
            "The relationship check failed; its availability could not be established.",
        ),
        None => match matches {
            Some(0) => (
                "no_matches",
                "The relationship query succeeded with no matching results. This does not establish that the graph is empty.",
            ),
            Some(_) => (
                "matches",
                "The relationship query succeeded with matching results.",
            ),
            None => match capabilities["garden"]["available"].as_bool() {
                Some(false) if memory_available == Some(true) => (
                    "not_enabled",
                    "Relationship tools are not enabled for this connection. Memory reading remains available.",
                ),
                Some(false) => (
                    "not_enabled",
                    "Relationship tools are not enabled for this connection.",
                ),
                Some(true) => (
                    "enabled_not_queried",
                    "Relationship tools are enabled for this connection; no relationship query was evaluated by this check.",
                ),
                None => (
                    "unknown",
                    "Relationship tool availability could not be established for this connection.",
                ),
            },
        },
    };
    json!({"state":state,"message":message,"error":error,"matchingResults":matches,"scope":"this connection"})
}

/// Summarize semantic indexing separately from memory capture and source syncing.
pub fn index_status(index: &Value) -> Value {
    let state = if index["error"].is_string() || index["model"]["state"] == "unavailable" {
        "unavailable"
    } else if index["model"]["state"] == "not_configured" {
        "not_configured"
    } else if index["failedRecords"].as_u64().is_some_and(|n| n > 0) {
        "failed"
    } else if index["pendingRecords"].as_u64().is_some_and(|n| n > 0) {
        "pending"
    } else if index["complete"] == true {
        if index["partiallyIndexedRecords"]
            .as_u64()
            .is_some_and(|n| n > 0)
            || index["unembeddableRecords"].as_u64().is_some_and(|n| n > 0)
        {
            "complete_with_limitations"
        } else {
            "complete"
        }
    } else {
        "unknown"
    };
    json!({"state":state,"scope":index["scope"],"eligibleRecords":index["eligibleRecords"],"failedRecords":index["failedRecords"],"pendingRecords":index["pendingRecords"],"error":index["error"],"modelState":index["model"]["state"],"lastIndexRunAt":index["lastRunAt"],"lastIndexSuccessAt":index["lastSuccessAt"],"note":"Search indexing is separate from saving memories and source sync; indexing success or failure does not establish either."})
}

/// Attach precise status to existing capability replies without probing new scopes.
pub fn annotate_capabilities(capabilities: &mut Value) {
    capabilities["graphStatus"] = graph_status(capabilities, None, None);
    capabilities["indexStatus"] = index_status(&capabilities["semanticIndex"]);
}
