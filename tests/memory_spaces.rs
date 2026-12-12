use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::{
        access::GardenAccess,
        contracts::{BatchRequest, GardenRequest, GardenTool},
        store::GardenStore,
    },
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Garden {
    _dir: tempfile::TempDir,
    store: GardenStore,
    auth: Auth,
    ws: String,
    generation: String,
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}
impl Garden {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (ws, generation) = (uuid(), uuid());
        let store =
            GardenStore::initialize(dir.path().join("test.redb"), &ws, &generation).unwrap();
        store.v1_initialize("Test").unwrap();
        let auth = store
            .v1_grant(
                "agent",
                &[
                    "read",
                    "memory:write",
                    "task:write",
                    "context:propose",
                    "garden:read",
                    "garden:propose",
                    "garden:write",
                ]
                .map(String::from),
                &ClientAccess::default(),
                Some(&GardenAccess::All {}),
            )
            .unwrap();
        Self {
            _dir: dir,
            store,
            auth,
            ws,
            generation,
        }
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.store.v1_call(&self.auth, name, args).unwrap()
    }
    fn recall(&self, args: Value) -> Value {
        self.call("mother_recall_memories", args)
    }
    fn preview(&self, text: &str) -> Value {
        self.call(
            "mother_extract_memories",
            json!({"originals":[{"speaker":"user","author":"Alex","text":text}]}),
        )
    }
    fn save(&self, proposal: Value) -> Value {
        self.approve(&self.call("mother_propose_memory", proposal)["proposal"])
    }
    fn approve(&self, item: &Value) -> Value {
        self.store.v1_review_proposal(json!({"operationId":uuid(),"workspaceId":self.ws,
            "generation":self.generation,"proposalId":item["id"],"expectedRevision":item["revision"],"action":"save"})).unwrap()["receipt"]["record"].clone()
    }
    fn entity(&self, name: &str) -> String {
        let request:BatchRequest=serde_json::from_value(json!({"version":2,"workspaceId":self.ws,
            "generation":self.generation,"operationId":uuid(),"requiredExtensions":{},
            "items":[{"itemKey":"person","mutation":"create","expectedRevision":0,
            "draft":{"kind":"entity","entityType":"mother:person","displayName":name,"aliases":[],"extensions":{}}}]})).unwrap();
        self.store
            .apply(&self.auth, &request)
            .unwrap()
            .receipt
            .results[0]
            .reference
            .id
            .clone()
    }
}

#[test]
fn typed_preview_is_private_until_review_and_links_require_visible_endpoints() {
    let f = Garden::new();
    let preview=f.preview("Thanks! Nora Chen is my sister. Nora Chen prefers jasmine tea. Working memory: Check the draft. Procedure: Print both sides.");
    let drafts = preview["suggestions"].as_array().unwrap();
    assert_eq!(
        drafts
            .iter()
            .map(|d| d["memorySpace"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["person", "preference", "working", "procedure"]
    );
    assert_eq!(drafts[0]["person"]["name"], "Nora Chen");
    assert_eq!(drafts[0]["person"]["relationship"], "sister");
    assert_eq!(f.store.v1_inbox_list().unwrap()["proposals"], json!([]));
    let proposal = drafts[0]["proposal"].clone();
    let receipt = f.call("mother_propose_memory", proposal.clone());
    assert_eq!(f.recall(json!({}))["records"], json!([]));
    assert_eq!(f.call("mother_propose_memory", proposal), receipt);
    let person = f.approve(&receipt["proposal"]);
    let mut preference = drafts[1]["proposal"].clone();
    preference["record"]["references"] = json!([person["id"]]);
    let tea = f.save(preference);
    f.save(drafts[2]["proposal"].clone());
    let all = f.recall(json!({"person":"nora chen","limit":1}));
    assert_eq!(all["records"][0]["personMatch"], "statement");
    assert_eq!(all["pagination"]["matchingRecords"], 2);
    let next = f.recall(json!({"person":"nora chen","cursor":all["pagination"]["nextCursor"]}));
    assert_ne!(next["records"][0]["id"], all["records"][0]["id"]);
    assert_eq!(
        f.recall(json!({"space":"working"}))["records"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        f.recall(json!({"space":"preference","query":"jasmine tea"}))["records"][0]["id"],
        tea["id"]
    );
    assert_eq!(
        f.recall(json!({"relatedTo":person["id"]}))["records"][0]["id"],
        tea["id"]
    );
    assert_eq!(
        f.recall(json!({"relatedTo":tea["id"]}))["records"][0]["id"],
        person["id"]
    );
    assert_eq!(
        f.recall(json!({"query":"memorySpace"}))["records"],
        json!([])
    );
    let shared = f
        .store
        .v1_grant(
            "friend",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("visitor".into()),
                records: vec![tea["id"].as_str().unwrap().into()],
            },
            None,
        )
        .unwrap();
    let view = f
        .store
        .v1_call(&shared, "mother_recall_memories", json!({}))
        .unwrap();
    assert!(!view.to_string().contains(person["id"].as_str().unwrap()));
    assert_eq!(
        f.store
            .v1_call(
                &shared,
                "mother_recall_memories",
                json!({"relatedTo":person["id"]})
            )
            .unwrap_err()
            .code(),
        "NOT_FOUND"
    );
    f.store
        .set_keepsake(person["id"].as_str().unwrap(), true)
        .unwrap();
    assert!(
        !f.recall(json!({}))
            .to_string()
            .contains(person["id"].as_str().unwrap())
    );
    assert_eq!(
        f.store
            .v1_call(
                &f.auth,
                "mother_recall_memories",
                json!({"person":"nora chen","cursor":all["pagination"]["nextCursor"]})
            )
            .unwrap_err()
            .code(),
        "CURSOR_STALE"
    );
}

#[test]
fn explicit_relationship_becomes_a_reviewable_native_graph_batch_with_evidence() {
    let f = Garden::new();
    let memory =
        f.save(f.preview("My brother is Devon Liu.")["suggestions"][0]["proposal"].clone());
    let speaker = f.entity("Alex");
    let tool = "mother_prepare_relationship";
    let args = json!({"memoryId":memory["id"],"expectedRevision":1,"speakerEntityId":speaker,"createPerson":true});
    let prepared = f.call(tool, args.clone());
    assert_eq!(prepared["status"], "preview");
    let batch = &prepared["proposal"];
    let GardenRequest::Batch(batch) = GardenRequest::parse(GardenTool::Propose, batch).unwrap()
    else {
        panic!()
    };
    assert_eq!(batch.items.len(), 3);
    let submission = f.store.propose(&f.auth, &batch).unwrap();
    let approval=f.store.review_proposal(json!({"version":2,"workspaceId":f.ws,"generation":f.generation,
        "proposalId":submission.proposal_id,"operationId":uuid(),"expectedRevision":1,"action":"approve"})).unwrap();
    let read = |key: &str| {
        let target = &approval
            .receipt
            .results
            .iter()
            .find(|r| r.item_key == key)
            .unwrap()
            .reference;
        f.store
            .get(
                &f.auth,
                &serde_json::from_value(
                    json!({"version":2,"workspaceId":f.ws,"generation":f.generation,
            "reference":target,"requiredExtensions":{}}),
                )
                .unwrap(),
            )
            .unwrap()
            .record
    };
    let person = read("person");
    let assertion = serde_json::to_value(read("relationship")).unwrap();
    let evidence = read("source");
    assert_eq!(assertion["draft"]["predicate"], "mother:brother_of");
    assert_eq!(assertion["draft"]["subject"]["id"], person.metadata.id);
    assert_eq!(assertion["draft"]["object"]["entityRef"]["id"], speaker);
    assert_eq!(
        assertion["draft"]["evidence"][0]["id"],
        evidence.metadata.id
    );
    assert_eq!(
        serde_json::to_value(evidence).unwrap()["draft"]["excerpt"],
        "My brother is Devon Liu."
    );
    let mut existing = args.clone();
    existing.as_object_mut().unwrap().remove("createPerson");
    existing["personEntityId"] = json!(person.metadata.id);
    assert_eq!(
        f.call(tool, existing.clone())["proposal"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    existing["personEntityId"] = json!(f.entity("Another person"));
    assert!(f.store.v1_call(&f.auth, tool, existing).is_err());
    let mut stale = args.clone();
    stale["expectedRevision"] = json!(2);
    assert_eq!(
        f.store.v1_call(&f.auth, tool, stale).unwrap_err().code(),
        "CONFLICT"
    );
    let reader = f
        .store
        .v1_grant("reader", &["read".into()], &ClientAccess::default(), None)
        .unwrap();
    assert!(f.store.v1_call(&reader, tool, args.clone()).is_err());
    f.store
        .set_keepsake(memory["id"].as_str().unwrap(), true)
        .unwrap();
    assert_eq!(
        f.store.v1_call(&f.auth, tool, args).unwrap_err().code(),
        "NOT_FOUND"
    );
}

#[test]
fn ambiguous_and_excluded_people_are_not_extracted() {
    let f = Garden::new();
    for text in [
        "Maybe Nora is my sister.",
        "My sister is Probably Nora.",
        "She said: Nora Chen is my sister.",
        "She is my sister.",
        "Nora Chen is my sister?",
        "My sister is visiting tomorrow.",
        "Jangan simpan. Nora Chen is my sister.",
    ] {
        assert_eq!(f.preview(text)["suggestions"], json!([]), "{text}");
    }
    assert_eq!(
        f.call(
            "mother_extract_memories",
            json!({"originals":[{"speaker":"assistant","text":"Nora Chen is my sister."}]})
        )["suggestions"],
        json!([])
    );
    assert!(
        f.store
            .v1_call(
                &f.auth,
                "mother_recall_memories",
                json!({"space":"private"})
            )
            .is_err()
    );
}

#[test]
fn person_lookup_distinguishes_a_name_in_a_story_from_a_relationship() {
    let f = Garden::new();
    let story = f.save(
        f.preview("I remember walking home with Nora Chen.")["suggestions"][0]["proposal"].clone(),
    );
    let other=f.call("mother_extract_memories",json!({
        "originals":[{"speaker":"user","author":"Nora Chen","text":"I remember meeting Nora Cheng."}],
        "sourceRef":"Trip with Nora Chen"
    }));
    f.save(other["suggestions"][0]["proposal"].clone());
    let legacy = f.call(
        "mother_write_record",
        json!({"workspaceId":f.ws,"generation":f.generation,
        "operationId":uuid(),"expectedRevision":0,"record":{"kind":"memory","status":"active",
        "title":"First day","basis":"owner_statement","content":"I visited Nora Chen’s family."}}),
    );
    let result = f.recall(json!({"person":"nora chen"}));
    assert_eq!(result["pagination"]["matchingRecords"], 2);
    assert_eq!(
        f.recall(json!({"person":"Nora Chen","space":"general"}))["records"][0]["id"],
        legacy["record"]["id"]
    );
    let episode = f.recall(json!({"person":"Nora Chen","space":"episode"}));
    assert_eq!(episode["records"][0]["id"], story["id"]);
    assert_eq!(episode["records"][0]["personMatch"], "mention");
    assert!(episode["records"][0].get("mentionedPeople").is_none());
    assert_eq!(f.recall(json!({"person":"ora Chen"}))["records"], json!([]));
    assert!(f.store.v1_call(&f.auth,"mother_prepare_relationship",json!({
        "memoryId":story["id"],"expectedRevision":1,"createPerson":true,"speakerEntityId":f.entity("Alex")
    })).is_err());
}

#[test]
fn jobs_and_places_require_a_typed_target() {
    let f = Garden::new();
    let nora = f.entity("Nora Chen");
    for (statement, label, kind, predicate) in [
        (
            "Nora Chen lives in Bayan Baru.",
            "Bayan Baru",
            "mother:place",
            "mother:lives_in",
        ),
        (
            "Nora Chen works at Maple Studio.",
            "Maple Studio",
            "mother:organization",
            "mother:works_at",
        ),
    ] {
        let suggestion = &f.preview(statement)["suggestions"][0];
        assert_eq!(suggestion["person"]["target"]["displayName"], label);
        let memory = f.save(suggestion["proposal"].clone());
        let tool = "mother_prepare_relationship";
        let mut args = json!({"memoryId":memory["id"],"expectedRevision":1,"personEntityId":nora,"createTarget":true});
        let prepared = f.call(tool, args.clone());
        let items = &prepared["proposal"]["items"];
        assert_eq!(items[0]["draft"]["entityType"], kind);
        assert_eq!(items[0]["draft"]["displayName"], label);
        assert_eq!(items[2]["draft"]["predicate"], predicate);
        let batch = serde_json::from_value(prepared["proposal"].clone()).unwrap();
        f.store.propose(&f.auth, &batch).unwrap();
        args.as_object_mut().unwrap().remove("createTarget");
        args["targetEntityId"] = json!(f.entity(label));
        assert!(f.store.v1_call(&f.auth, tool, args).is_err());
    }
}

#[test]
fn completing_a_task_removes_it_from_working_memory() {
    let f = Garden::new();
    let mut args = json!({"workspaceId":f.ws,"generation":f.generation,"operationId":uuid(),
        "expectedRevision":0,"record":{"kind":"task","title":"Review","content":"Compare both drafts","status":"doing"}});
    let task = f.call("mother_write_record", args.clone());
    assert_eq!(
        f.recall(json!({"space":"working"}))["records"][0]["id"],
        task["record"]["id"]
    );
    args["id"] = task["record"]["id"].clone();
    args["operationId"] = json!(uuid());
    args["expectedRevision"] = json!(1);
    args["record"]["status"] = json!("done");
    f.call("mother_write_record", args);
    assert_eq!(f.recall(json!({"space":"working"}))["records"], json!([]));
}

#[test]
fn recordings_are_discoverable_by_person_only_as_authorized_handles() {
    let f = Garden::new();
    let memory = f.save(f.preview("Nora Chen is my sister.")["suggestions"][0]["proposal"].clone());
    let id = memory["id"].as_str().unwrap();
    let reader = f
        .store
        .v1_grant(
            "viewer",
            &["read", "garden:read", "media:meta"].map(String::from),
            &ClientAccess::default(),
            Some(&GardenAccess::All {}),
        )
        .unwrap();
    let dir = tempfile::tempdir_in(std::fs::canonicalize(f._dir.path()).unwrap()).unwrap();
    let mut frame = vec![0xFF, 0xFB, 0x90, 0];
    frame.extend_from_slice(&[0x55; 413]);
    for (filename, bytes, medium, field) in [
        (
            "clip.mp4",
            include_bytes!("fixtures/attachment-sample.mp4").to_vec(),
            "video",
            "videos",
        ),
        ("recording.mp3", frame.repeat(4), "audio", "audio"),
    ] {
        let request = json!({"mediaType":medium,"person":"Nora Chen"});
        let read = || {
            f.store
                .v1_call(&reader, "mother_recall_memories", request.clone())
                .unwrap()
        };
        std::fs::write(dir.path().join(filename), bytes).unwrap();
        let plan = f
            .store
            .plan_attachment(dir.path(), filename, id, None, false)
            .unwrap();
        assert_eq!(read()["records"], json!([]));
        f.store
            .apply_attachment(dir.path(), &plan, &plan.operation_id)
            .unwrap();
        let found = read();
        assert_eq!(found["mediaCoverage"], "complete");
        let handle = &found["records"][0][field][0];
        assert!(handle["sha256"].is_string(), "{found}");
        assert!(handle.get("data").is_none());
        let hidden = f.recall(request.clone());
        assert_eq!(hidden["mediaCoverage"], "unavailable");
        assert_eq!(hidden["records"], json!([]));
    }
    f.store.set_keepsake(id, true).unwrap();
    assert_eq!(
        f.store
            .v1_call(&reader, "mother_recall_memories", json!({"space":"media"}))
            .unwrap()["records"],
        json!([])
    );
}
