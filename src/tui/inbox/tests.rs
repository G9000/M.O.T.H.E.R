use super::*;
use mother::garden::store::GardenStore;
use ratatui::{Terminal, backend::TestBackend};
use serde_json::json;
use std::path::PathBuf;

#[path = "correction_acceptance.rs"]
mod correction_acceptance;

fn proposal() -> Value {
    json!({"id":"11111111-1111-4111-8111-111111111111","revision":1,"status":"pending","actor":"synthetic-chatgpt","source":"Synthetic conversation, explicitly requested capture","basis":"owner_statement","generation":"22222222-2222-4222-8222-222222222222","record":{"kind":"memory","title":"Tea","content":"Green tea","status":"active","basis":"owner_statement","references":[],"sources":[]},"before":null,"currentRecord":null,"conflict":false,"duplicateRecordId":null})
}
fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn render(inbox: &mut Inbox, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| inbox.render(f, f.area())).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}
#[test]
fn review_shows_attribution_before_after_and_confirmation_is_explicit() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(proposal());
    let output = render(&mut inbox, 100, 30);
    assert!(output.contains("synthetic-chatgpt"));
    assert!(output.contains("Synthetic conversation"));
    assert!(output.contains("Before"));
    assert!(output.contains("Green tea"));
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmSave);
    assert!(
        inbox.pending.is_none(),
        "request is created only on confirmation"
    );
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
}
#[test]
fn editing_unicode_multiline_and_cancel_preserves_original() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(proposal());
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    inbox.input(press(KeyCode::Tab)).unwrap();
    inbox
        .input(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
        .unwrap();
    inbox.paste("\u{3bb}\nsecond\u{1b}line");
    assert_eq!(
        inbox.editor.as_ref().unwrap().fields[1],
        "\u{3bb}\nsecondline"
    );
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.candidate["content"], "Green tea");
}
#[test]
fn edit_returns_to_review_without_saving_and_retains_status_basis() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(proposal());
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    inbox.input(press(KeyCode::Tab)).unwrap();
    inbox
        .input(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
        .unwrap();
    inbox.paste("Black tea");
    inbox
        .input(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
        .unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    assert_eq!(inbox.candidate["content"], "Black tea");
    assert_eq!(inbox.candidate["basis"], "owner_statement");
    assert!(inbox.pending.is_none());
    assert!(render(&mut inbox, 100, 30).contains("Edited"));
}
#[test]
fn long_review_can_scroll_to_tail_and_never_renders_control_sequences() {
    let mut p = proposal();
    p["record"]["content"] = json!(format!(
        "{}\nFINAL-MARKER\u{1b}[2J",
        "Long synthetic passage\n".repeat(80)
    ));
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(p);
    assert!(!render(&mut inbox, 80, 24).contains("FINAL-MARKER"));
    for _ in 0..85 {
        inbox.input(press(KeyCode::Down)).unwrap();
    }
    let output = render(&mut inbox, 80, 24);
    assert!(output.contains("FINAL-MARKER"));
    assert!(!output.contains('\u{1b}'));
}
#[test]
fn conflict_blocks_save_but_keeps_dismiss_and_before_visible() {
    let mut p = proposal();
    p["conflict"] = json!(true);
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(p);
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    assert!(inbox.message.contains("changed"));
    inbox.input(press(KeyCode::Char('d'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmDismiss);
}
#[test]
fn pasted_shortcuts_never_approve_and_editor_bounds_are_enforced() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(proposal());
    inbox.paste("s\nd\n");
    assert_eq!(inbox.page, InboxPage::Review);
    let mut editor = Editor::new(&inbox.candidate);
    editor.selected = 0;
    editor.fields[0].clear();
    editor.cursors[0] = 0;
    editor.insert(&"x".repeat(500));
    assert_eq!(editor.fields[0].len(), 240);
}

fn workspace_fixture() -> (tempfile::TempDir, mother::contracts::Auth, Value) {
    let dir = tempfile::tempdir().unwrap();
    let workspace = uuid::Uuid::new_v4().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let store =
        GardenStore::initialize(dir.path().join("native.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic inbox persona").unwrap();
    let auth = store
        .v1_grant(
            "synthetic-chatgpt",
            &["read".into(), "context:propose".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    let request = json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"source":"Synthetic owner statement in test chat","basis":"owner_statement","record":proposal()["record"]});
    (dir, auth, request)
}
fn call(
    dir: &tempfile::TempDir,
    auth: &mother::contracts::Auth,
    method: &str,
    request: Value,
) -> Value {
    GardenStore::open_active(dir.path().join("native.redb"))
        .unwrap()
        .v1_call(auth, method, request)
        .unwrap()
}
#[test]
fn owner_controller_edits_then_saves_to_shared_store_only_after_confirmation() {
    let (dir, auth, request) = workspace_fixture();
    call(&dir, &auth, "mother_propose_memory", request.clone());
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    assert_eq!(inbox.items.len(), 1);
    inbox.input(press(KeyCode::Enter)).unwrap();
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    inbox.input(press(KeyCode::Tab)).unwrap();
    inbox
        .input(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
        .unwrap();
    inbox.paste("Black tea — owner edited");
    inbox
        .input(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
        .unwrap();
    assert!(
        call(&dir, &auth, "mother_get_context", json!({}))["records"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert!(
        call(&dir, &auth, "mother_get_context", json!({}))["records"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    assert!(inbox.message.starts_with("Saved"));
    assert!(inbox.items.is_empty());
    let context = call(&dir, &auth, "mother_get_context", json!({}));
    let record = call(
        &dir,
        &auth,
        "mother_get_record",
        json!({"id":context["records"][0]["id"]}),
    );
    assert_eq!(record["content"], "Black tea — owner edited");
    assert_eq!(record["actor"], "@owner-review");

    let receipt_screen = render(&mut inbox, 100, 16);
    let receipt = inbox.last_save.clone().unwrap();
    assert!(receipt_screen.contains(record["id"].as_str().unwrap()));
    assert!(receipt_screen.contains(receipt["operationId"].as_str().unwrap()));
    assert!(receipt_screen.contains("Revision   1"));

    let mut correction = request;
    correction["operationId"] = json!(uuid::Uuid::new_v4().to_string());
    correction["id"] = record["id"].clone();
    correction["expectedRevision"] = json!(1);
    correction["record"]["content"] = json!("Changed after this receipt");
    let proposed = call(&dir, &auth, "mother_propose_memory", correction);
    let mut reviewer = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    reviewer.open_proposal(proposed["proposal"].clone());
    reviewer.input(press(KeyCode::Char('s'))).unwrap();
    reviewer.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(
        reviewer.last_save.unwrap()["receipt"]["record"]["revision"],
        2
    );

    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SavedRevision);
    let snapshot = render(&mut inbox, 100, 26);
    assert!(
        snapshot.contains(record["content"].as_str().unwrap()),
        "{snapshot}"
    );
    assert!(!snapshot.contains("Changed after this receipt"));
    assert!(snapshot.contains("Revision 1"));
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::List);
    assert!(render(&mut inbox, 100, 16).contains("last save receipt"));
    inbox.input(press(KeyCode::Char('v'))).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
}
#[test]
fn owner_controller_dismiss_keeps_proposal_out_of_recall() {
    let (dir, auth, request) = workspace_fixture();
    call(&dir, &auth, "mother_propose_memory", request);
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    inbox.input(press(KeyCode::Char('d'))).unwrap();
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    inbox.input(press(KeyCode::Char('d'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert!(inbox.message.starts_with("Dismissed"));
    assert!(inbox.items.is_empty());
    assert!(
        call(&dir, &auth, "mother_get_context", json!({}))["records"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn retry_uses_frozen_operation_and_does_not_duplicate_a_committed_save() {
    let (dir, auth, request) = workspace_fixture();
    call(&dir, &auth, "mother_propose_memory", request);
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    let review = json!({"workspaceId":inbox.workspace["id"],"generation":inbox.workspace["generation"],"operationId":uuid::Uuid::new_v4().to_string(),"proposalId":inbox.proposal["id"],"expectedRevision":1,"action":"save","record":inbox.candidate});
    GardenStore::open_active(dir.path().join("native.redb"))
        .unwrap()
        .v1_review_proposal(review.clone())
        .unwrap();
    inbox.pending = Some(review.clone());
    inbox.page = InboxPage::ConfirmSave;
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmSave);
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    assert_eq!(
        inbox.last_save.as_ref().unwrap()["operationId"],
        review["operationId"]
    );
    assert_eq!(
        call(&dir, &auth, "mother_get_context", json!({}))["records"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn focused_editor_field_remains_visible_with_multiline_wide_title_at_minimum_size() {
    let mut p = proposal();
    p["record"]["title"] = json!("界\n".repeat(90));
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(p);
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    for field in [1, 2, 3] {
        inbox.editor.as_mut().unwrap().selected = field;
        let output = render(&mut inbox, 72, 14);
        let expected = match field {
            1 => "Green tea",
            2 => "active",
            _ => "said by the owner",
        };
        assert!(
            output.contains(expected),
            "Focused field {field} is hidden at minimum size"
        );
        let short = render(&mut inbox, 40, 6);
        assert!(
            short.contains(expected),
            "Focused field {field} hidden after resize: {short}"
        );
    }
}
#[test]
fn before_review_includes_record_identity_and_author() {
    let mut p = proposal();
    let mut before = p["record"].clone();
    before["id"] = json!("33333333-3333-4333-8333-333333333333");
    before["revision"] = json!(4);
    before["actor"] = json!("synthetic-hermes");
    before["createdAt"] = json!("2026-01-01T00:00:00.000Z");
    before["updatedAt"] = before["createdAt"].clone();
    p["before"] = before.clone();
    p["currentRecord"] = before;
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(p);
    let output = render(&mut inbox, 100, 36);
    assert!(output.contains("33333333-3333-4333-8333-333333333333"));
    assert!(output.contains("synthetic-hermes"));
}

#[test]
fn literal_cursor_marker_in_content_does_not_hide_actual_edit_position() {
    let mut p = proposal();
    p["record"]["content"] = json!(format!(
        "literal ▏ in source\n{}\nCURSOR-END",
        "earlier line\n".repeat(40)
    ));
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.open_proposal(p);
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    inbox.input(press(KeyCode::Tab)).unwrap();
    assert!(render(&mut inbox, 72, 14).contains("CURSOR-END"));
}
#[test]
fn inbox_selection_stays_visible_when_other_titles_are_multiline() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.items = vec![
        json!({"title":"Long\n".repeat(30),"actor":"test"}),
        json!({"title":"Long\n".repeat(30),"actor":"test"}),
        json!({"title":"Selected proposal","actor":"test"}),
    ];
    inbox.selected = 2;
    assert!(render(&mut inbox, 72, 14).contains("> Selected proposal"));
}

#[test]
fn compact_list_shows_the_selected_row_status_and_shortcuts_after_a_save() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    inbox.items = (0..30)
        .map(|i| json!({"title":format!("Note {i}"), "actor":"agent"}))
        .collect();
    inbox.message = "Refresh failed\u{1b}[2J".into();
    inbox.last_save = Some(json!({}));
    inbox.input(press(KeyCode::End)).unwrap();
    let screen = render(&mut inbox, 48, 8);
    for label in ["> Note 29", "Refresh failed", "Enter", "v ", "Esc"] {
        assert!(screen.contains(label), "missing {label}: {screen}");
    }
    assert!(!screen.contains('\u{1b}'));
    inbox.input(press(KeyCode::PageUp)).unwrap();
    assert!((1..29).contains(&inbox.selected));
    inbox.input(press(KeyCode::Home)).unwrap();
    assert_eq!(inbox.selected, 0);
}

#[test]
fn review_keeps_controls_visible_and_clamps_scrolling_to_the_last_line() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    let mut p = proposal();
    p["record"]["content"] = json!(format!("{}\nTAIL", "line\n".repeat(60)));
    inbox.open_proposal(p);
    inbox.input(press(KeyCode::End)).unwrap();
    let screen = render(&mut inbox, 72, 12);
    for label in ["TAIL", "s save", "e edit", "d dismiss", "Esc"] {
        assert!(screen.contains(label), "missing {label}: {screen}");
    }
    for _ in 0..50 {
        inbox.input(press(KeyCode::PageDown)).unwrap();
    }
    assert!(render(&mut inbox, 54, 10).contains("TAIL"));
    inbox.input(press(KeyCode::Home)).unwrap();
    assert!(render(&mut inbox, 54, 10).contains("synthetic-chatgpt"));
}

#[test]
fn already_resolved_canonical_proposals_are_read_only() {
    let mut inbox = Inbox::empty(PathBuf::from("unused"));
    let mut p = proposal();
    p["status"] = json!("saved");
    inbox.open_proposal(p);
    for action in ['s', 'd', 'e'] {
        inbox.input(press(KeyCode::Char(action))).unwrap();
        assert_eq!(inbox.page, InboxPage::Review);
        assert!(inbox.pending.is_none());
    }
    let screen = render(&mut inbox, 80, 12);
    assert!(screen.contains("resolved"));
    assert!(!screen.contains("d dismiss"));
}

#[test]
fn archive_review_shows_every_target_and_requires_explicit_whole_batch_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("native.redb");
    let uuid = || uuid::Uuid::new_v4().to_string();
    let workspace = uuid();
    let generation = uuid();
    let store =
        mother::garden::store::GardenStore::initialize(&path, &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic review").unwrap();
    let auth = store
        .v1_grant(
            "synthetic",
            &["read".into(), "memory:write".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    let write = |title: &str| {
        store.v1_call(&auth,"mother_write_record",json!({"workspaceId":workspace,"generation":generation,
        "operationId":uuid(),"expectedRevision":0,"record":{"kind":"memory","title":title,"content":"A note","basis":"source","status":"active"}})).unwrap()["record"]["id"].clone()
    };
    let one = write("Letter");
    let two = write("Envelope");
    let main = write("Correspondence");
    store.v1_call(&auth,"mother_propose_memory_archive",json!({"workspaceId":workspace,"generation":generation,"operationId":uuid(),
        "action":"archive","items":[{"id":one,"expectedRevision":1,"expectedCurationRevision":0,"reason":"Duplicate","consolidatedInto":{"id":main,"expectedRevision":1}},
        {"id":two,"expectedRevision":1,"expectedCurationRevision":0,"reason":"Only for history"}]})).unwrap();
    drop(store);
    let mut inbox = Inbox::open_native(path.clone()).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    let screen = render(&mut inbox, 110, 36);
    for text in [
        "Archive 2 memories",
        "Letter",
        "Envelope",
        "Correspondence",
        "Duplicate",
        "Only for history",
    ] {
        assert!(screen.contains(text), "{text} missing");
    }
    inbox.input(press(KeyCode::Char('e'))).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmSave);
    assert!(render(&mut inbox, 110, 36).contains("Enter confirms the whole list"));
    inbox.input(press(KeyCode::Esc)).unwrap();
    let count = || {
        mother::garden::store::GardenStore::open_active(&path)
            .unwrap()
            .v1_call(&auth, "mother_list_archived_memories", json!({}))
            .unwrap()["total"]
            .clone()
    };
    assert_eq!(count(), 0);
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    let saved = render(&mut inbox, 110, 36);
    assert!(
        saved.contains("archived")
            && saved.contains(one.as_str().unwrap())
            && saved.contains(two.as_str().unwrap())
    );
    assert_eq!(count(), 2);
}

#[test]
fn explicit_native_inbox_reuses_review_flow_without_opening_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("native.redb");
    let workspace = uuid::Uuid::new_v4().to_string();
    let generation = uuid::Uuid::new_v4().to_string();
    let store =
        mother::garden::store::GardenStore::initialize(&path, &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic owner soul").unwrap();
    let auth = store
        .v1_grant(
            "synthetic",
            &["read".into(), "context:propose".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    let proposal=store.v1_call(&auth,"mother_propose_memory",json!({"workspaceId":workspace,"generation":generation,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"source":"Synthetic explicitly requested capture","basis":"owner_statement","record":{"kind":"memory","title":"Tea","content":"Green tea","status":"active","basis":"owner_statement"}})).unwrap();
    drop(store);
    let mut inbox = Inbox::open_native(path.clone()).unwrap();
    assert_eq!(inbox.items.len(), 1);
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.proposal["id"], proposal["proposal"]["id"]);
    assert!(render(&mut inbox, 100, 30).contains("synthetic"));
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmSave);
    assert!(inbox.pending.is_none());
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    assert!(inbox.pending.is_none());
    let store = mother::garden::store::GardenStore::open(path).unwrap();
    assert_eq!(
        store
            .v1_call(&auth, "mother_get_context", json!({}))
            .unwrap()["inventory"]["totalRecords"],
        1
    );
    assert!(!dir.path().join("context.sqlite").exists());
}

fn three_memories() -> (
    tempfile::TempDir,
    mother::contracts::Auth,
    Vec<Value>,
    Value,
) {
    let (dir, auth, template) = workspace_fixture();
    let path = dir.path().join("native.redb");
    let writer = GardenStore::open_active(&path)
        .unwrap()
        .v1_grant(
            "synthetic-writer",
            &["read".into(), "memory:write".into()],
            &mother::access::ClientAccess::default(),
            None,
        )
        .unwrap();
    let ids = ["Lantern night", "Tea with friends", "Long walk"].map(|title| {
        call(&dir, &writer, "mother_write_record", json!({
            "workspaceId":template["workspaceId"],"generation":template["generation"],
            "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","title":title,"content":"Synthetic story","basis":"source","status":"active"}
        }))["record"]["id"]
            .clone()
    });
    for id in &ids {
        call(
            &dir,
            &auth,
            "mother_tag_record",
            json!({
                "workspaceId":template["workspaceId"],"generation":template["generation"],
                "operationId":uuid::Uuid::new_v4().to_string(),"id":id,"expectedRevision":1,"add":["evenings"]
            }),
        );
    }
    (dir, auth, ids.to_vec(), template)
}

#[test]
fn tag_changes_are_approved_together_as_separate_exact_operations() {
    let (dir, auth, ids, template) = three_memories();
    let path = dir.path().join("native.redb");
    call(&dir, &auth, "mother_propose_memory", template);
    let mut inbox = Inbox::open_native(path.clone()).unwrap();
    let list = render(&mut inbox, 100, 12);
    for text in ["[ ] Lantern night", "+evenings", "Tea with friends"] {
        assert!(list.contains(text), "missing {text}: {list}");
    }
    // The new memory is last, and cannot join an approval of tags.
    inbox.input(press(KeyCode::End)).unwrap();
    inbox.input(press(KeyCode::Char(' '))).unwrap();
    assert!(inbox.marked.is_empty());
    assert!(inbox.message.starts_with("Only tag changes"));
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::List);

    inbox.input(press(KeyCode::Char('a'))).unwrap();
    assert_eq!(inbox.marked.len(), 3);
    inbox.input(press(KeyCode::Home)).unwrap();
    inbox.input(press(KeyCode::Char(' '))).unwrap();
    assert_eq!(inbox.marked.len(), 2);
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmTags);
    let confirm = render(&mut inbox, 100, 16);
    assert!(confirm.contains("Approve 2 tag changes?"), "{confirm}");
    assert!(!confirm.contains("Lantern night"));
    assert_eq!(confirm.matches("Added tag: evenings").count(), 2);
    inbox.paste("\n");
    assert_eq!(inbox.page, InboxPage::ConfirmTags);
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.items.len(), 4);
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::List);
    assert_eq!(inbox.message, "Approved 2 tag changes.");
    assert!(inbox.marked.is_empty());
    assert_eq!(inbox.items.len(), 2);
    let tags =
        |id: &Value| call(&dir, &auth, "mother_get_record", json!({"id":id}))["tags"].clone();
    assert!(tags(&ids[0]).is_null());
    assert_eq!(tags(&ids[1]), json!(["evenings"]));
    assert_eq!(tags(&ids[2]), json!(["evenings"]));
}

#[test]
fn an_interrupted_tag_approval_resumes_with_the_same_operations() {
    let (dir, auth, ids, _) = three_memories();
    let path = dir.path().join("native.redb");
    let away = dir.path().join("away.redb");
    let mut inbox = Inbox::open_native(path.clone()).unwrap();
    inbox.input(press(KeyCode::Char('a'))).unwrap();
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    std::fs::rename(&path, &away).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert!(inbox.uncertain());
    let frozen = inbox.pending.clone().unwrap();
    let waiting: Vec<_> = inbox.queue.iter().cloned().collect();
    assert_eq!(waiting.len(), 3);
    assert_eq!(waiting[0].1, frozen);
    inbox.input(press(KeyCode::Esc)).unwrap();
    assert_eq!(inbox.page, InboxPage::ConfirmTags);
    assert!(render(&mut inbox, 100, 12).contains("Result uncertain"));

    // The first request did commit before its answer was lost.
    std::fs::rename(&away, &path).unwrap();
    GardenStore::open_active(&path)
        .unwrap()
        .v1_review_proposal(frozen)
        .unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.message, "Approved 3 tag changes.");
    assert!(inbox.items.is_empty());
    for id in &ids {
        let record = call(&dir, &auth, "mother_get_record", json!({"id":id}));
        assert_eq!(record["revision"], 2);
        assert_eq!(record["tags"], json!(["evenings"]));
    }
}

#[test]
fn a_refused_tag_change_is_named_and_the_others_continue() {
    let (dir, auth, ids, template) = three_memories();
    // A second change to the first memory goes stale once the first is approved.
    call(
        &dir,
        &auth,
        "mother_tag_record",
        json!({
            "workspaceId":template["workspaceId"],"generation":template["generation"],
            "operationId":uuid::Uuid::new_v4().to_string(),"id":ids[0],"expectedRevision":1,"add":["light"]
        }),
    );
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    inbox.input(press(KeyCode::Char('a'))).unwrap();
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert!(
        inbox
            .message
            .starts_with("Approved 3 tag changes. 1 not approved. Lantern night: "),
        "{}",
        inbox.message
    );
    assert_eq!(inbox.items.len(), 1);
    assert!(!inbox.uncertain());
}

#[test]
fn a_wide_window_previews_the_selection_and_review_moves_between_proposals() {
    let (dir, auth, _, template) = three_memories();
    call(&dir, &auth, "mother_propose_memory", template);
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    let wide = render(&mut inbox, 150, 30);
    for text in ["Tag change from", "Added tag: evenings", "Synthetic story"] {
        assert!(wide.contains(text), "missing {text}: {wide}");
    }
    assert!(!render(&mut inbox, 100, 30).contains("Synthetic story"));
    inbox.input(press(KeyCode::End)).unwrap();
    assert!(render(&mut inbox, 150, 30).contains("Green tea"));

    inbox.input(press(KeyCode::Enter)).unwrap();
    inbox.input(press(KeyCode::Char('n'))).unwrap();
    assert_eq!(inbox.message, "This is the last proposal.");
    inbox.input(press(KeyCode::Char('p'))).unwrap();
    assert_eq!(inbox.selected, 2);
    assert_eq!(inbox.proposal["id"], inbox.items[2]["id"]);
    inbox.candidate["content"] = json!("An unsaved edit");
    inbox.input(press(KeyCode::Char('n'))).unwrap();
    assert_eq!(inbox.selected, 2);
    assert_eq!(inbox.candidate["content"], "An unsaved edit");
    inbox.input(press(KeyCode::Esc)).unwrap();

    // After a save, n goes straight on to the next one.
    inbox.input(press(KeyCode::Enter)).unwrap();
    inbox.input(press(KeyCode::Char('s'))).unwrap();
    inbox.input(press(KeyCode::Enter)).unwrap();
    assert_eq!(inbox.page, InboxPage::SaveReceipt);
    inbox.input(press(KeyCode::Char('n'))).unwrap();
    assert_eq!(inbox.page, InboxPage::Review);
    assert_eq!(inbox.proposal["record"]["title"], "Tea");
}

#[test]
fn new_arrivals_keep_the_selection_on_the_same_proposal() {
    let (dir, auth, _, template) = three_memories();
    let mut inbox = Inbox::open_native(dir.path().join("native.redb")).unwrap();
    inbox.input(press(KeyCode::Down)).unwrap();
    let chosen = inbox.current()["id"].clone();
    call(&dir, &auth, "mother_propose_memory", template);
    inbox.catch_up();
    assert_eq!(inbox.message, "A new proposal arrived.");
    assert_eq!(inbox.items.len(), 4);
    assert_eq!(inbox.current()["id"], chosen);
    inbox.message.clear();
    inbox.catch_up();
    assert_eq!(inbox.message, "");
}
