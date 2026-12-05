use mother::recall_status::{context_status, graph_status, index_status};
use serde_json::json;

#[test]
fn empty_update_window_is_not_archive_or_capture_failure() {
    let context = json!({"selection":{"kind":"memory","updatedSince":"2026-12-01T00:00:00Z","matchingRecords":0,"returnedByKind":{"memory":0},"omittedByKind":{"memory":0}},"pagination":{"hasMore":false},"records":[]});
    let status = context_status(&context);
    assert_eq!(status["state"], "no_matching_updates");
    assert_eq!(status["scope"], "accessible memory records");
    assert_eq!(status["capture"]["state"], "unknown");
    assert_eq!(status["sourceSync"]["state"], "unknown");
    assert_eq!(status["indexing"]["state"], "not_checked");
    assert!(
        status["message"]
            .as_str()
            .unwrap()
            .contains("records this connection can access")
    );
    assert!(!status.to_string().contains("stale"));
}

#[test]
fn limited_page_does_not_claim_a_complete_archive_review() {
    let context = json!({"selection":{"query":"demo","actor":"chatgpt","returnedByKind":{"memory":1},"omittedByKind":{"memory":8}},"pagination":{"hasMore":true},"records":[{"kind":"memory","createdAt":"2026-12-01T04:00:00Z","updatedAt":"2026-12-02T04:00:00Z","eventDate":{"value":"2020-04-02"}}]});
    let status = context_status(&context);
    assert_eq!(status["matchingMemoryRecords"], 9);
    assert_eq!(status["coverage"]["details"], "partial");
    assert_eq!(status["filters"]["actor"], "chatgpt");
    assert_eq!(status["filters"]["query"], "demo");
    assert_eq!(
        status["timestamps"]["updatedAt"],
        "record revision time; not experience or source sync time"
    );
}

#[test]
fn missing_counts_and_non_memory_filter_are_not_empty_memory_claims() {
    assert_eq!(context_status(&json!({}))["state"], "unknown");
    assert_eq!(
        context_status(
            &json!({"selection":{"kind":"checkpoint","returnedByKind":{"memory":0},"omittedByKind":{"memory":0}}})
        )["state"],
        "not_checked"
    );
}

#[test]
fn indexing_failure_does_not_become_capture_failure() {
    assert_eq!(
        index_status(&json!({"complete":true,"model":{"state":"not_configured"}}))["state"],
        "not_configured"
    );
    assert_eq!(
        index_status(&json!({"complete":true,"model":{"state":"unavailable"}}))["state"],
        "unavailable"
    );
    assert_eq!(
        index_status(&json!({"failedRecords":2,"pendingRecords":0,"complete":false}))["state"],
        "failed"
    );
    assert_eq!(
        index_status(&json!({"pendingRecords":2,"failedRecords":0,"complete":false}))["state"],
        "pending"
    );
    assert_eq!(
        index_status(&json!({"error":"MODEL_UNAVAILABLE"}))["state"],
        "unavailable"
    );
    assert_eq!(index_status(&json!({}))["state"], "unknown");
}

#[test]
fn graph_unexposed_denied_disconnected_empty_and_unknown_stay_distinct() {
    assert_eq!(
        graph_status(&json!({}), Some("CONTEXT_PATH_UNAVAILABLE"), None)["state"],
        "not_enabled"
    );
    let absent = graph_status(
        &json!({"garden":{"available":false},"v1":{"available":true}}),
        None,
        None,
    );
    assert_eq!(absent["state"], "not_enabled");
    assert_eq!(
        absent["message"],
        "Relationship tools are not enabled for this connection. Memory reading remains available."
    );
    assert_eq!(
        graph_status(&json!({}), Some("FORBIDDEN"), None)["state"],
        "permission_denied"
    );
    assert_eq!(
        graph_status(&json!({}), Some("STORE_UNAVAILABLE"), None)["state"],
        "unavailable"
    );
    assert_eq!(
        graph_status(&json!({}), None, Some(0))["state"],
        "no_matches"
    );
    assert_eq!(graph_status(&json!({}), None, None)["state"], "unknown");
    assert_eq!(
        graph_status(&json!({"garden":{"available":true}}), None, None)["state"],
        "enabled_not_queried"
    );
}
