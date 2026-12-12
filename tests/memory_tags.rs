use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    store: GardenStore,
    auth: Auth,
    workspace: String,
    generation: String,
    _dir: tempfile::TempDir,
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, generation) = (uuid(), uuid());
        let store = GardenStore::initialize(dir.path().join("query.redb"), &workspace, &generation)
            .unwrap();
        store.v1_initialize("Private synthetic persona").unwrap();
        let auth = store
            .v1_grant(
                "writer",
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        Self {
            store,
            auth,
            workspace,
            generation,
            _dir: dir,
        }
    }

    fn request(&self, rev: u64) -> Value {
        json!({"workspaceId":self.workspace,"generation":self.generation,"operationId":uuid(),"expectedRevision":rev})
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.store.v1_call(&self.auth, name, args).unwrap()
    }
    fn save(&self, tag: &str) -> Value {
        let mut args = self.request(0);
        args["record"] = json!({"kind":"memory","title":"Lanterns","content":"Oak workshop","basis":"model_inference","status":"active","tags":[tag,"Night sky","#Night-Sky"],"tagAliases":[{"alias":"stars","tag":"night sky"}]});
        self.call("mother_write_record", args)["record"].clone()
    }
    fn approve(&self, r: &Value) -> Value {
        let mut review = self.request(1);
        review["proposalId"] = r["proposal"]["id"].clone();
        review["action"] = json!("save");
        self.store.v1_review_proposal(review).unwrap()["receipt"]["record"].clone()
    }
}

#[test]
fn tags_filter_before_pagination_and_never_reveal_hidden_names() {
    let f = Fixture::new();
    let a = f.save("Family");
    let b = f.save("Secret");
    let id = a["id"].as_str().unwrap();
    assert_eq!(a["tags"], json!(["family", "night-sky"]));
    let found = f.call("mother_search_tags", json!({"query":"STAR"}));
    assert_eq!(found["tags"][0]["count"], 2);
    assert_eq!(found["tags"][0]["tag"], "night-sky");
    assert_eq!(
        f.call("mother_list_tags", json!({"limit":1}))["nextOffset"],
        1
    );
    for (tool, mut args) in [
        ("mother_get_context", json!({})),
        (
            "mother_search_context",
            json!({"query":"Oak","mode":"literal"}),
        ),
        ("mother_query", json!({"question":"Oak","mode":"literal"})),
    ] {
        args["tags"] = json!(["#stars", "family"]);
        let result = f.call(tool, args);
        assert_eq!(result["records"].as_array().unwrap().len(), 1, "{tool}");
        assert_eq!(result["records"][0]["id"], id);
        assert_eq!(result["records"][0]["tags"], a["tags"], "{tool}");
    }
    let hits=f.store.v1_garden_search(json!({"clue":"","tags":["family","stars"],"area":"all","includeKeepsakes":false,"offset":0})).unwrap();
    assert_eq!(hits["total"], 1);
    assert_eq!(hits["records"][0]["tags"], a["tags"]);
    assert_eq!(f.store.v1_garden_reader(id).unwrap()["tags"], a["tags"]);
    let shared = f
        .store
        .v1_grant(
            "guest",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("guest".into()),
                records: vec![id.into()],
            },
            None,
        )
        .unwrap();
    let scoped = f
        .store
        .v1_call(&shared, "mother_list_tags", json!({}))
        .unwrap();
    assert!(!scoped.to_string().contains("secret"));
    assert_eq!(scoped["total"], 2);
    let mut denied = f.request(1);
    denied["id"] = b["id"].clone();
    denied["add"] = json!(["secret"]);
    assert!(
        f.store
            .v1_call(&shared, "mother_tag_record", denied)
            .is_err()
    );
    f.store
        .set_keepsake(b["id"].as_str().unwrap(), true)
        .unwrap();
    assert_eq!(f.call("mother_list_tags", json!({})), scoped);
}

#[test]
fn tag_proposals_are_atomic_reviewable_replayable_and_portable() {
    let f = Fixture::new();
    let a = f.save("school");
    let id = a["id"].as_str().unwrap();
    let mut create = f.request(1);
    create["id"] = json!(id);
    create["tag"] = json!("College");
    create["aliases"] = json!(["campus"]);
    let p = f.call("mother_create_tag", create.clone());
    assert_eq!(
        f.call("mother_search_tags", json!({"query":"campus"}))["total"],
        0
    );
    let saved = f.approve(&p);
    assert_eq!(saved["content"], a["content"]);
    assert_eq!(saved["revision"], 2);
    assert_eq!(f.call("mother_create_tag", create.clone()), p);
    create["tag"] = json!("another");
    assert!(
        f.store
            .v1_call(&f.auth, "mother_create_tag", create)
            .is_err()
    );
    let mut merge = f.request(2);
    merge["id"] = json!(id);
    merge["from"] = json!("college");
    merge["into"] = json!("school");
    let next = f.approve(&f.call("mother_merge_tags", merge));
    assert_eq!(next["tags"], a["tags"]);
    for alias in ["campus", "college"] {
        assert_eq!(
            f.call("mother_search_tags", json!({"query":alias}))["tags"][0]["tag"],
            "school"
        );
    }
    let mut edit = f.request(3);
    edit["id"] = json!(id);
    edit["remove"] = json!(["school"]);
    edit["add"] = json!(["art"]);
    let final_record = f.approve(&f.call("mother_tag_record", edit.clone()));
    assert_eq!(final_record["tags"], json!(["art", "night-sky"]));
    assert_eq!(
        f.call("mother_search_tags", json!({"query":"campus"}))["total"],
        0
    );
    edit["operationId"] = json!(uuid());
    assert_eq!(
        f.store
            .v1_call(&f.auth, "mother_tag_record", edit)
            .unwrap_err()
            .code(),
        "CONFLICT"
    );
    assert_eq!(
        f.store.v1_garden_reader(id).unwrap()["account"]["writer"],
        "writer"
    );
    let bundle = f.store.v1_export().unwrap();
    let restored =
        GardenStore::initialize(f._dir.path().join("copy.redb"), &f.workspace, &f.generation)
            .unwrap();
    restored.import_v1_bundle(bundle).unwrap();
    assert_eq!(
        restored.v1_garden_reader(id).unwrap()["tags"],
        final_record["tags"]
    );
}

#[test]
fn omitted_tags_survive_legacy_edits_and_invalid_tags_do_not_commit() {
    let f = Fixture::new();
    let a = f.save("Family");
    let mut args = f.request(1);
    args["id"] = a["id"].clone();
    args["record"] = json!({"kind":"memory","title":"Updated","content":"Oak","basis":"source","status":"active"});
    for value in [
        json!([""]),
        json!([12]),
        json!(["m".repeat(49)]),
        json!(["<img>"]),
        json!(vec!["tag"; 17]),
    ] {
        let mut bad = args.clone();
        bad["record"]["tags"] = value;
        assert!(
            f.store
                .v1_call(&f.auth, "mother_write_record", bad)
                .is_err()
        );
    }
    assert_eq!(
        f.call("mother_write_record", args)["record"]["tags"],
        a["tags"]
    );
}
