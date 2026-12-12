use super::*;

#[test]
fn owner_compares_original_sources_and_links_then_dismisses_or_follows_a_saved_revision() {
    let (dir, proposer, template) = workspace_fixture();
    let path = dir.path().join("native.redb");
    let writer = GardenStore::open_active(&path)
        .unwrap()
        .v1_grant(
            "minutes-writer",
            &["read".into(), "memory:write".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    let memory = |title: &str, content: &str| {
        json!({
            "kind":"memory","title":title,"content":content,"basis":"source","status":"active"
        })
    };
    let write =
        |record: Value| {
            call(&dir, &writer, "mother_write_record", json!({
            "workspaceId":template["workspaceId"],"generation":template["generation"],
            "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":record
        }))["record"].clone()
        };
    let old_link = write(memory("First timetable", "Tuesday rehearsal."));
    let new_link = write(memory("Revised timetable", "Thursday rehearsal."));
    let mut draft = memory("First announcement", "Rehearsal is on Tuesday.");
    draft["sources"] = json!([{"label":"Printed minutes","uri":"https://example.test/minutes"}]);
    draft["references"] = json!([old_link["id"]]);
    let original = write(draft);
    let read = |record: &Value| {
        call(
            &dir,
            &proposer,
            "mother_get_record",
            json!({"id":record["id"]}),
        )
    };
    let prior = read(&original);
    let mut correction = template;
    correction["id"] = original["id"].clone();
    correction["expectedRevision"] = original["revision"].clone();
    correction["source"] = json!("Synthetic coordinator correction");
    correction["basis"] = json!("source");
    correction["record"] = memory("Revised announcement", "Rehearsal is on Thursday.");
    correction["record"]["references"] = json!([new_link["id"]]);
    correction["record"]["sources"] =
        json!([{"label":"Revised minutes","uri":"https://example.test/revision"}]);
    let propose = || {
        let mut request = correction.clone();
        request["operationId"] = json!(uuid::Uuid::new_v4().to_string());
        call(&dir, &proposer, "mother_propose_memory", request)["proposal"].clone()
    };
    propose();
    let mut inbox = Inbox::open_native(path.clone()).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    let review = render(&mut inbox, 150, 90);
    for text in [
        "minutes-writer",
        "synthetic-chatgpt",
        "Synthetic coordinator correction",
        "First announcement",
        "Revised announcement",
        "Rehearsal is on Tuesday.",
        "Rehearsal is on Thursday.",
        "Removed source link: Printed minutes (https://example.test/minutes)",
        "Added source link: Revised minutes (https://example.test/revision)",
        &format!(
            "Removed related record: {}",
            old_link["id"].as_str().unwrap()
        ),
        &format!("Added related record: {}", new_link["id"].as_str().unwrap()),
    ] {
        assert!(
            review.contains(text),
            "The correction review omitted {text}: {review}"
        );
    }
    inbox.input(press(KeyCode::Char('d'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmDismiss);
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert!(inbox.items.is_empty());
    assert_eq!(read(&original), prior);
    assert_eq!(read(&old_link)["content"], "Tuesday rehearsal.");

    let accepted = propose();
    inbox.input(press(KeyCode::Char('r'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    let receipt = render(&mut inbox, 150, 30);
    assert!(receipt.contains(original["id"].as_str().unwrap()));
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SavedRevision);
    let saved = render(&mut inbox, 150, 70);
    for text in [
        "Revised announcement",
        "Rehearsal is on Thursday.",
        "Revised minutes",
        "https://example.test/revision",
        new_link["id"].as_str().unwrap(),
    ] {
        assert!(
            saved.contains(text),
            "Saved revision omitted {text}: {saved}"
        );
    }
    let current = read(&original);
    assert_eq!(current["revision"], 2);
    assert_eq!(current["actor"], "@owner-review");
    assert_eq!(current["references"], json!([new_link["id"]]));
    let closed = GardenStore::open_active(path)
        .unwrap()
        .v1_inbox_get(accepted["id"].as_str().unwrap())
        .unwrap();
    assert_eq!(closed["before"], prior);
    assert_eq!(closed["actor"], "synthetic-chatgpt");
}
