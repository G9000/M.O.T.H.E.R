use super::*;

#[test]
fn audit_checks_only_accepted_hybrid_citations_and_keeps_rank_and_grants() {
    let (dir, store, auth, template) = fixture();
    let plain = NativeSearch::new(dir.path().join("absent"));
    let audit = NativeSearch::new(dir.path().join("absent")).with_citation_audit();
    let q = "What did Maya borrow from Leo for the rehearsal?";
    let wrong = write(
        &store,
        &auth,
        &template,
        "Rehearsal",
        "Maya lent Leo a music stand for the rehearsal.",
    );
    let right = write(
        &store,
        &auth,
        &template,
        "Rehearsal",
        "Leo lent Maya a violin for the rehearsal.",
    );
    let before = found(&plain, &store, &auth, q, "hybrid");
    let after = found(&audit, &store, &auth, q, "hybrid");
    assert_eq!(ids(&before), ids(&after));
    assert_eq!(ids(&before).len(), 2);
    assert_eq!(
        before["search"]["answerEvidence"]["ids"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "{before}"
    );
    assert_eq!(
        after["search"]["answerEvidence"]["ids"],
        json!([right]),
        "{after}"
    );
    assert_eq!(after["search"]["citationPolicy"], "citation-audit-v1");
    assert!(before["search"].get("citationPolicy").is_none());
    let item = after["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == wrong)
        .unwrap();
    assert_eq!(item["leadOnly"], "participant_mismatch");
    assert!(item["recallReason"].get("corroboration").is_none());
    for mode in ["literal", "semantic"] {
        let a = found(&plain, &store, &auth, q, mode);
        let b = found(&audit, &store, &auth, q, mode);
        assert_eq!(a["records"], b["records"]);
        assert!(b["search"].get("citationPolicy").is_none());
    }
    store.set_keepsake(&right, true).unwrap();
    let remaining = found(&audit, &store, &auth, q, "hybrid");
    assert_eq!(ids(&remaining), [wrong]);
    assert_eq!(remaining["search"]["answerEvidence"]["ids"], json!([]));
    assert_eq!(
        remaining["search"]["answerEvidence"]["abstainedAt"],
        "evidence_check"
    );
}

#[test]
fn a_competing_assertion_cannot_change_order_or_depend_on_page_size() {
    let (dir, store, auth, template) = fixture();
    let plain = NativeSearch::new(dir.path().join("absent"));
    let audit = NativeSearch::new(dir.path().join("absent")).with_citation_audit();
    let q = "What did Nina pack for the lantern festival parade?";
    let other = write(
        &store,
        &auth,
        &template,
        "Camping",
        "Nina packed the camping stove for the festival.",
    );
    let answer = write(
        &store,
        &auth,
        &template,
        "Lantern",
        "Nina packed a green jacket for the lantern festival parade.",
    );
    let before = found(&plain, &store, &auth, q, "hybrid");
    let all = found(&audit, &store, &auth, q, "hybrid");
    assert_eq!(ids(&before), ids(&all));
    assert!(
        before["search"]["answerEvidence"]["ids"]
            .as_array()
            .unwrap()
            .contains(&json!(other)),
        "{before}"
    );
    assert_eq!(
        all["search"]["answerEvidence"]["ids"],
        json!([answer]),
        "{all}"
    );
    let first = audit
        .search(&store, &auth, json!({"query":q,"limit":1}))
        .unwrap();
    let cursor = &first["pagination"]["nextCursor"];
    let request = json!({"query":q,"limit":1,"cursor":cursor});
    let second = audit.search(&store, &auth, request.clone()).unwrap();
    assert_eq!(first["records"][0], all["records"][0]);
    assert_eq!(second["records"][0], all["records"][1]);
    assert!(plain.search(&store, &auth, request).is_err());
    store.set_keepsake(&answer, true).unwrap();
    let remaining = found(&audit, &store, &auth, q, "hybrid");
    assert_eq!(remaining["search"]["answerEvidence"]["ids"], json!([other]));
}
