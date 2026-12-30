//! Synthetic owner choices enforced by the canonical native client boundary.
use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    _root: tempfile::TempDir,
    store: GardenStore,
    workspace: String,
    generation: String,
    writer: Auth,
    reader: Auth,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let workspace = Uuid::new_v4().to_string();
        let generation = Uuid::new_v4().to_string();
        let store =
            GardenStore::initialize(root.path().join("garden.redb"), &workspace, &generation)
                .unwrap();
        store.v1_initialize("PRIVATE_PERSONA_MARKER").unwrap();
        let scopes = [
            "read",
            "memory:write",
            "checkpoint:write",
            "context:propose",
        ]
        .map(str::to_owned);
        let writer = store
            .v1_grant("synthetic-writer", &scopes, &ClientAccess::default(), None)
            .unwrap();
        let mut reader = store
            .v1_grant("synthetic-reader", &scopes, &ClientAccess::default(), None)
            .unwrap();
        reader.conversation_id = Some("conversation:one".into());
        Self {
            _root: root,
            store,
            workspace,
            generation,
            writer,
            reader,
        }
    }

    fn request(&self, title: &str, content: &str) -> Value {
        json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":Uuid::new_v4().to_string(),
            "expectedRevision":0,"record":{"kind":"memory","status":"active","title":title,"content":content,"basis":"owner_statement"}})
    }

    fn write(&self, title: &str, content: &str) -> Value {
        self.store
            .v1_call(
                &self.writer,
                "mother_write_record",
                self.request(title, content),
            )
            .unwrap()
    }

    fn control(&self, mut request: Value) -> Value {
        request["workspaceId"] = json!(self.workspace);
        request["generation"] = json!(self.generation);
        request["operationId"] = json!(Uuid::new_v4().to_string());
        request["expectedRevision"] =
            self.store.memory_controls_overview().unwrap()["revision"].clone();
        self.store.set_memory_controls(request).unwrap()
    }

    fn classify(&self, record: &Value, destination: Value) {
        self.control(json!({"action":"classify","id":record["id"],"recordRevision":record["revision"],"destination":destination}));
    }

    fn choose(&self, use_context: &str, save: &str) {
        self.control(json!({"action":"preferences","clientId":self.reader.client_id,
            "preferences":{"personalSaving":"automatic","workSaving":"automatic","workspaces":["Atlas"],
                "conversations":{"conversation:one":{"useContext":use_context,"saveMemories":save,
                    "workspace":"Atlas","destination":{"area":"personal"}}}}}));
    }

    fn read(&self, tool: &str, args: Value) -> mother::error::Result<Value> {
        self.store.v1_call(&self.reader, tool, args)
    }
}

fn work() -> Value {
    json!({"area":"work","workspace":"Atlas"})
}

#[test]
fn archiving_requires_current_read_and_save_consent_for_every_memory_and_primary() {
    let f = Fixture::new();
    let personal = f.write("Birthday", "Personal letter")["record"].clone();
    let project = f.write("Schedule", "Project memo")["record"].clone();
    f.classify(&personal, json!({"area":"personal"}));
    f.classify(&project, work());
    let request = |mut value: Value| {
        value["workspaceId"] = json!(f.workspace);
        value["generation"] = json!(f.generation);
        value["operationId"] = json!(Uuid::new_v4().to_string());
        value
    };
    let item = json!({"id":personal["id"],"expectedRevision":1,"expectedCurationRevision":0,"reason":"Private filing note"});
    let archive = request(item.clone());
    f.choose("personal", "off");
    assert_eq!(
        f.read("mother_archive_memory", archive.clone())
            .unwrap_err()
            .code(),
        "MEMORY_SAVING_OFF"
    );
    f.choose("both", "automatic");
    let mut cross = item.clone();
    cross["consolidatedInto"] = json!({"id":project["id"],"expectedRevision":1});
    assert_eq!(
        f.read("mother_archive_memory", request(cross))
            .unwrap_err()
            .code(),
        "DESTINATION_REQUIRED"
    );
    f.choose("personal", "ask");
    assert_eq!(
        f.read("mother_archive_memory", archive.clone())
            .unwrap_err()
            .code(),
        "MEMORY_APPROVAL_REQUIRED"
    );
    let proposal = request(json!({"action":"archive","items":[item]}));
    let admission = f
        .read("mother_propose_memory_archive", proposal.clone())
        .unwrap();
    assert_eq!(admission["privacyScoped"], true);
    assert!(!admission.to_string().contains("Private filing note"));
    let save = request(
        json!({"proposalId":admission["proposal"]["id"],"action":"save","expectedRevision":1}),
    );
    f.choose("personal", "off");
    assert_eq!(
        f.store.v1_review_proposal(save.clone()).unwrap_err().code(),
        "MEMORY_SAVING_OFF"
    );
    f.choose("work", "ask");
    assert!(f.store.v1_review_proposal(save.clone()).is_err());
    assert!(
        f.read(
            "mother_get_receipt",
            json!({"operationId":proposal["operationId"]})
        )
        .is_err()
    );
    f.choose("personal", "ask");
    assert_eq!(
        f.read("mother_list_archived_memories", json!({})).unwrap()["total"],
        0
    );
    assert_eq!(f.store.v1_review_proposal(save).unwrap()["status"], "saved");
    let archived = f
        .read("mother_get_record", json!({"id":personal["id"]}))
        .unwrap();
    assert_eq!(archived["lifecycle"]["state"], "archived");
    assert!(archived["lifecycle"].get("reason").is_none());
    assert!(archived["lifecycle"].get("archivedBy").is_none());
    f.choose("work", "automatic");
    assert_eq!(
        f.read("mother_list_archived_memories", json!({})).unwrap()["total"],
        0
    );
    let page = f
        .read(
            "mother_search_context",
            json!({"query":"letter","mode":"literal","includeArchived":true}),
        )
        .unwrap();
    assert_eq!(page["records"], json!([]));
    assert!(
        f.read("mother_get_record", json!({"id":personal["id"]}))
            .is_err()
    );
}

#[test]
fn work_only_excludes_private_originals_and_derived_links_across_read_paths() {
    let f = Fixture::new();
    let personal = f.write("Atlas personal experience", "PRIVATE_ORIGINAL_MARKER");
    let work_record = f.write("Atlas authentication decision", "WORK_ALLOWED_MARKER");
    let mixed = f.write("Atlas mixed experience", "PRIVATE_MIXED_MARKER");
    let unclassified = f.write("Atlas old original", "UNCLASSIFIED_MARKER");
    for (r, d) in [
        (&personal, json!({"area":"personal"})),
        (&work_record, work()),
        (&mixed, json!({"area":"mixed"})),
    ] {
        f.classify(&r["record"], d);
    }
    let mut request = f.request("Atlas derived note", "DERIVED_PRIVATE_MARKER");
    request["record"]["references"] = json!([personal["record"]["id"]]);
    let derived = f
        .store
        .v1_call(&f.writer, "mother_write_record", request)
        .unwrap();
    f.classify(&derived["record"], work());
    f.store
        .v1_call(
            &f.writer,
            "mother_pin_record",
            json!({"id":personal["record"]["id"],"pinned":true}),
        )
        .unwrap();
    f.store
        .v1_call(
            &f.writer,
            "mother_pin_record",
            json!({"id":work_record["record"]["id"],"pinned":true}),
        )
        .unwrap();
    f.choose("work", "off");
    for (tool, args) in [
        ("mother_get_context", json!({})),
        (
            "mother_search_context",
            json!({"query":"Atlas","mode":"literal"}),
        ),
        ("mother_find_moment", json!({"clue":"Atlas"})),
        ("mother_query", json!({"question":"Atlas","mode":"literal"})),
        ("mother_recall_memories", json!({"includeMedia":true})),
        (
            "mother_reflect",
            json!({"topic":"Atlas","includeWorking":true}),
        ),
        ("mother_project_resume", json!({"project":"Atlas"})),
    ] {
        let value = f.read(tool, args).unwrap();
        let text = value.to_string();
        for marker in [
            "PRIVATE_ORIGINAL_MARKER",
            "PRIVATE_MIXED_MARKER",
            "UNCLASSIFIED_MARKER",
            "DERIVED_PRIVATE_MARKER",
            "PRIVATE_PERSONA_MARKER",
        ] {
            assert!(!text.contains(marker), "{tool} leaked {marker}: {value}");
        }
    }
    let context = f.read("mother_get_context", json!({})).unwrap();
    assert_eq!(context["records"].as_array().unwrap().len(), 1);
    assert_eq!(context["records"][0]["id"], work_record["record"]["id"]);
    assert_eq!(context["pinned"].as_array().unwrap().len(), 1);
    for hidden in [&personal, &mixed, &unclassified, &derived] {
        for (tool, args) in [
            ("mother_get_record", json!({"id":hidden["record"]["id"]})),
            (
                "mother_get_record_history",
                json!({"id":hidden["record"]["id"]}),
            ),
            (
                "mother_read_original",
                json!({"source":"record","id":hidden["record"]["id"]}),
            ),
            (
                "mother_get_receipt",
                json!({"operationId":hidden["operationId"]}),
            ),
        ] {
            assert!(
                f.read(tool, args).is_err(),
                "{tool} admitted hidden original"
            );
        }
    }
    assert!(
        f.read("mother_read_original", json!({"source":"persona"}))
            .is_err()
    );
    let allowed = f
        .read(
            "mother_get_record",
            json!({"id":work_record["record"]["id"]}),
        )
        .unwrap();
    assert_eq!(allowed["content"], "WORK_ALLOWED_MARKER");
    assert!(f.store.require_unscoped_memory_path(&f.reader).is_err());
}

#[test]
fn recall_and_save_are_independent_and_ask_uses_owner_review() {
    let f = Fixture::new();
    let original = f.write("Personal source", "EXISTING_PERSONAL");
    f.classify(&original["record"], json!({"area":"personal"}));
    for (recall, save, visible, can_write) in [
        ("personal", "automatic", true, true),
        ("personal", "off", true, false),
        ("none", "automatic", false, true),
        ("none", "off", false, false),
    ] {
        f.choose(recall, save);
        let page = f.read("mother_get_context", json!({})).unwrap();
        assert_eq!(page["records"].as_array().unwrap().is_empty(), !visible);
        if !visible {
            assert!(!page.to_string().contains("PRIVATE_PERSONA_MARKER"));
            assert!(page["pinned"].as_array().unwrap().is_empty());
        }
        let request = f.request("New explicitly selected moment", "NEW_PERSONAL");
        let write = f.read("mother_write_record", request.clone());
        assert_eq!(write.is_ok(), can_write, "{recall}/{save}: {write:?}");
        let mut proposed = f.request("New candidate", "CANDIDATE_PERSONAL");
        proposed["source"] = json!("Synthetic owner selection");
        proposed["basis"] = json!("owner_statement");
        assert_eq!(f.read("mother_propose_memory", proposed).is_ok(), can_write);
    }
    f.choose("none", "ask");
    assert_eq!(
        f.read(
            "mother_write_record",
            f.request("Needs approval", "ASK_ONLY")
        )
        .unwrap_err()
        .code(),
        "MEMORY_APPROVAL_REQUIRED"
    );
    let mut request = f.request("Needs review", "ASK_ONLY");
    request["source"] = json!("Synthetic selection");
    request["basis"] = json!("owner_statement");
    let proposal = f.read("mother_propose_memory", request).unwrap()["proposal"].clone();
    assert_eq!(proposal["status"], "pending");
    f.choose("none", "off");
    let approval = json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "proposalId":proposal["id"],"expectedRevision":1,"action":"save"});
    assert_eq!(
        f.store.v1_review_proposal(approval).unwrap_err().code(),
        "MEMORY_SAVING_OFF"
    );
}

#[test]
fn both_never_expands_a_grant_and_unknown_bindings_do_not_fallback() {
    let mut f = Fixture::new();
    let visible = f.write("Allowed personal", "SHARED_ALLOWED");
    let hidden = f.write("Private work", "SHARED_HIDDEN");
    f.classify(&visible["record"], json!({"area":"personal"}));
    f.classify(&hidden["record"], work());
    let mut restricted = f
        .store
        .v1_grant(
            "synthetic-reader",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("synthetic host".into()),
                records: vec![visible["record"]["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    restricted.conversation_id = Some("conversation:one".into());
    f.reader = restricted;
    f.choose("both", "off");
    let context = f.read("mother_get_context", json!({})).unwrap();
    assert_eq!(context["records"].as_array().unwrap().len(), 1);
    assert!(!context.to_string().contains("SHARED_HIDDEN"));
    assert!(
        f.read("mother_get_record", json!({"id":hidden["record"]["id"]}))
            .is_err()
    );
    let mut missing = f.reader.clone();
    missing.conversation_id = None;
    assert_eq!(
        f.store
            .v1_call(&missing, "mother_get_context", json!({}))
            .unwrap_err()
            .code(),
        "CONVERSATION_REQUIRED"
    );
    missing.conversation_id = Some("unknown".into());
    assert_eq!(
        f.store
            .v1_call(&missing, "mother_get_context", json!({}))
            .unwrap_err()
            .code(),
        "CONVERSATION_REQUIRED"
    );
}

#[test]
fn an_invented_conversation_is_refused_with_a_way_back() {
    let f = Fixture::new();
    f.write("Shared record", "VISIBLE_WITHOUT_AN_ID");
    let mut plain = f.reader.clone();
    plain.conversation_id = None;
    let invented = json!({"query":"Shared record","conversationId":"claude-code-session"});
    let error = f
        .store
        .v1_call(&plain, "mother_search_context", invented.clone())
        .unwrap_err();
    assert_eq!(error.code(), "CONVERSATION_REQUIRED");
    assert!(error.to_string().contains("retry without it"), "{error}");
    let retry = json!({"query":"Shared record"});
    let found = f
        .store
        .v1_call(&plain, "mother_search_context", retry.clone())
        .unwrap();
    assert!(found.to_string().contains("VISIBLE_WITHOUT_AN_ID"));

    // With saved controls, leaving the ID out opens nothing.
    f.choose("work", "off");
    for args in [invented, retry] {
        let error = f
            .store
            .v1_call(&plain, "mother_search_context", args)
            .unwrap_err();
        assert_eq!(error.code(), "CONVERSATION_REQUIRED");
        assert!(!error.to_string().contains("retry without it"), "{error}");
    }

    // A bound connection refuses another ID and keeps its own without one.
    let bound = Auth {
        conversation_id: Some("conversation:one".into()),
        ..plain
    };
    let mut args = json!({"conversationId":"claude-code-session"});
    let error = bound.with_conversation(&mut args).unwrap_err();
    assert_eq!(error.code(), "INVALID_INPUT");
    assert!(error.to_string().contains("Omit conversationId"), "{error}");
    let kept = bound.with_conversation(&mut json!({})).unwrap();
    assert_eq!(kept.conversation_id, bound.conversation_id);
}

#[test]
fn caller_cannot_switch_to_a_more_permissive_saved_conversation() {
    let f = Fixture::new();
    let original = f.write("Personal record", "DO_NOT_INJECT");
    f.classify(&original["record"], json!({"area":"personal"}));
    f.control(json!({"action":"preferences","clientId":f.reader.client_id,
        "preferences":{"personalSaving":"automatic","workSaving":"off","workspaces":[],
            "activeConversation":"conversation:one","conversations":{
                "conversation:one":{"useContext":"none","saveMemories":"off"},
                "other":{"useContext":"both","saveMemories":"automatic","destination":{"area":"personal"}}
            }}}));
    let mut unbound = f.reader.clone();
    unbound.conversation_id = None;
    for tool in ["mother_get_context", "mother_get_memory_controls"] {
        assert!(
            f.store
                .v1_call(&unbound, tool, json!({"conversationId":"other"}))
                .is_err()
        );
        assert!(f.read(tool, json!({"conversationId":"other"})).is_err());
    }
    let context = f.read("mother_get_context", json!({})).unwrap();
    assert!(context["records"].as_array().unwrap().is_empty());
    assert!(!context.to_string().contains("DO_NOT_INJECT"));
}

#[test]
fn scoped_mutation_receipts_do_not_reintroduce_private_text_after_context_changes() {
    let f = Fixture::new();
    f.choose("none", "automatic");
    let request = f.request("Private title", "PRIVATE_RECEIPT_MARKER");
    let operation = request["operationId"].clone();
    let accepted = f.read("mother_write_record", request).unwrap();
    assert_eq!(accepted["privacyScoped"], true);
    assert!(!accepted.to_string().contains("PRIVATE_RECEIPT_MARKER"));
    assert!(!accepted.to_string().contains("Private title"));
    f.choose("none", "ask");
    let mut proposal = f.request("Private proposal title", "PRIVATE_PROPOSAL_MARKER");
    proposal["source"] = json!("Private source label");
    proposal["basis"] = json!("owner_statement");
    let proposal_operation = proposal["operationId"].clone();
    let proposed = f.read("mother_propose_memory", proposal).unwrap();
    assert_eq!(proposed["privacyScoped"], true);
    assert!(!proposed.to_string().contains("PRIVATE_PROPOSAL_MARKER"));
    f.choose("work", "off");
    for operation in [operation, proposal_operation] {
        let observed = f.read("mother_get_receipt", json!({"operationId":operation}));
        if let Ok(observed) = observed {
            let text = observed.to_string();
            for private in [
                "PRIVATE_RECEIPT_MARKER",
                "PRIVATE_PROPOSAL_MARKER",
                "Private title",
                "Private proposal title",
                "Private source label",
            ] {
                assert!(!text.contains(private), "Scoped receipt leaked {private}");
            }
        }
    }
}

#[test]
fn classification_is_additive_revision_bound_and_policies_invalidate_cursors() {
    let f = Fixture::new();
    let first = f.write("First personal", "ORIGINAL_FIRST");
    let second = f.write("Second personal", "ORIGINAL_SECOND");
    let archived = f.store.v1_export().unwrap();
    for r in [&first, &second] {
        f.classify(&r["record"], json!({"area":"personal"}));
    }
    f.choose("personal", "off");
    assert_eq!(
        f.store.v1_export().unwrap_err().code(),
        "FULL_BACKUP_REQUIRED"
    );
    for original in [&first, &second] {
        let current = f
            .store
            .v1_call(
                &f.writer,
                "mother_get_record",
                json!({"id":original["record"]["id"]}),
            )
            .unwrap();
        assert_eq!(
            current, original["record"],
            "classification changed the original record"
        );
        let receipt = f
            .store
            .v1_call(
                &f.writer,
                "mother_get_receipt",
                json!({"operationId":original["operationId"]}),
            )
            .unwrap();
        assert_eq!(
            receipt, *original,
            "classification changed the original receipt"
        );
    }
    assert_eq!(archived["records"].as_array().unwrap().len(), 2);
    let page = f
        .read("mother_get_context", json!({"order":"created","limit":1}))
        .unwrap();
    assert_eq!(page["pagination"]["hasMore"], true);
    let cursor = page["pagination"]["nextCursor"].clone();
    f.choose("both", "off");
    assert!(
        f.read(
            "mother_get_context",
            json!({"order":"created","limit":1,"cursor":cursor})
        )
        .is_err()
    );
    let mut update = f.request("First personal", "CHANGED_UNCLASSIFIED");
    update["id"] = first["record"]["id"].clone();
    update["expectedRevision"] = json!(1);
    f.store
        .v1_call(&f.writer, "mother_write_record", update)
        .unwrap();
    f.choose("personal", "off");
    let page = f.read("mother_get_context", json!({})).unwrap();
    assert!(!page.to_string().contains("CHANGED_UNCLASSIFIED"));
    assert_eq!(page["records"].as_array().unwrap().len(), 1);
}

#[test]
fn work_extracts_cannot_link_private_originals_and_preferences_survive_reopen() {
    let f = Fixture::new();
    let original = f.write("Private professional experience", "PRIVATE_EXPERIENCE");
    f.classify(&original["record"], json!({"area":"personal"}));
    let mut request = f.request("Atlas work extract", "A demo needs authentication.");
    request["record"]["sources"] = json!([{"label":"Private original","uri":format!("https://example.test/records/{}", original["record"]["id"].as_str().unwrap())}]);
    let unsafe_extract = f
        .store
        .v1_call(&f.writer, "mother_write_record", request)
        .unwrap();
    let request = json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":f.store.memory_controls_overview().unwrap()["revision"],"action":"classify",
        "id":unsafe_extract["record"]["id"],"recordRevision":1,"destination":work(),"workExtract":true});
    assert!(f.store.set_memory_controls(request).is_err());
    f.classify(&unsafe_extract["record"], work());
    let safe_extract = f.write(
        "Atlas standalone work extract",
        "The demo needs an authentication flow.",
    );
    f.control(
        json!({"action":"classify","id":safe_extract["record"]["id"],"recordRevision":1,
        "destination":work(),"workExtract":true}),
    );
    f.choose("work", "off");
    let page = f.read("mother_get_context", json!({})).unwrap();
    assert_eq!(page["records"].as_array().unwrap().len(), 1);
    assert_eq!(page["records"][0]["id"], safe_extract["record"]["id"]);
    assert!(
        !page
            .to_string()
            .contains(original["record"]["id"].as_str().unwrap())
    );
    let controls = f.store.memory_controls_overview().unwrap();
    drop(f.store);
    let reopened = GardenStore::open_active(f._root.path().join("garden.redb")).unwrap();
    assert_eq!(reopened.memory_controls_overview().unwrap(), controls);
    assert_eq!(
        reopened
            .v1_call(
                &f.writer,
                "mother_get_record",
                json!({"id":original["record"]["id"]})
            )
            .unwrap(),
        original["record"]
    );
    let page = reopened
        .v1_call(&f.reader, "mother_get_context", json!({}))
        .unwrap();
    assert_eq!(page["records"].as_array().unwrap().len(), 1);
}

#[test]
fn exclusion_follows_chains_of_references_and_source_links() {
    let f = Fixture::new();
    let hidden = f.write("Private original", "CHAIN_PRIVATE_ORIGINAL");
    f.classify(&hidden["record"], json!({"area":"personal"}));
    let id = |r: &Value| r["record"]["id"].as_str().unwrap().to_owned();
    let mut previous = hidden.clone();
    let mut chain = Vec::new();
    for (n, by_source) in [true, false, true].into_iter().enumerate() {
        let mut request = f.request(&format!("Atlas chain {n}"), &format!("CHAIN_LINK_{n}"));
        if by_source {
            request["record"]["sources"] = json!([{"label":"Earlier note",
                "uri":format!("https://example.test/records/{}", id(&previous))}]);
        } else {
            request["record"]["references"] = json!([id(&previous)]);
        }
        let link = f
            .store
            .v1_call(&f.writer, "mother_write_record", request)
            .unwrap();
        f.classify(&link["record"], work());
        chain.push(link.clone());
        previous = link;
    }
    let standalone = f.write("Atlas standalone", "CHAIN_STANDALONE");
    f.classify(&standalone["record"], work());
    f.choose("work", "off");
    let page = f.read("mother_get_context", json!({})).unwrap();
    let ids: Vec<&str> = page["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [id(&standalone)]);
    for link in &chain {
        assert!(f.read("mother_get_record", json!({"id":id(link)})).is_err());
    }
}

#[test]
fn tag_vocabulary_obeys_conversation_scope_and_approved_edits_keep_area() {
    let f = Fixture::new();
    let mut personal = f.request("At home", "Personal notes");
    personal["record"]["tags"] = json!(["private-marker"]);
    let home = f
        .store
        .v1_call(&f.writer, "mother_write_record", personal)
        .unwrap();
    f.classify(&home["record"], json!({"area":"personal"}));
    let entry = f.write("At work", "Team notes");
    let id = &entry["record"]["id"];
    f.classify(&entry["record"], work());
    f.choose("work", "off");
    assert_eq!(
        f.read("mother_search_tags", json!({"query":"private"}))
            .unwrap()["total"],
        0
    );
    let args = json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":1,"id":id,"add":["team"]});
    assert!(f.read("mother_tag_record", args.clone()).is_err());
    let p = f
        .store
        .v1_call(&f.writer, "mother_tag_record", args)
        .unwrap();
    assert_eq!(f.read("mother_list_tags", json!({})).unwrap()["total"], 0);
    f.store.v1_review_proposal(json!({"workspaceId":f.workspace,"generation":f.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":1,"proposalId":p["proposal"]["id"],"action":"save"})).unwrap();
    let visible = f.read("mother_list_tags", json!({})).unwrap();
    assert_eq!(visible["total"], 1);
    assert_eq!(visible["tags"][0]["tag"], "team");
}
