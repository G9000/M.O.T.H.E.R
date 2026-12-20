use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use uuid::Uuid;

fn uuid() -> String {
    Uuid::new_v4().to_string()
}

struct Garden {
    _dir: tempfile::TempDir,
    store: GardenStore,
    writer: Auth,
    workspace: Value,
}

impl Garden {
    fn new() -> Self {
        let dir =
            tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
        let store =
            GardenStore::initialize(dir.path().join("garden.redb"), &uuid(), &uuid()).unwrap();
        let workspace = store.v1_initialize("Synthetic archive tests").unwrap();
        let writer = store
            .v1_grant(
                "writer",
                &["read".into(), "memory:write".into()],
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        Self {
            _dir: dir,
            store,
            writer,
            workspace,
        }
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        self.store.v1_call(&self.writer, tool, args).unwrap()
    }

    fn request(&self, mut fields: Value) -> Value {
        fields["workspaceId"] = self.workspace["id"].clone();
        fields["generation"] = self.workspace["generation"].clone();
        fields["operationId"] = json!(uuid());
        fields
    }

    fn write(&self, title: &str, text: &str) -> Value {
        self.call("mother_write_record", self.request(json!({
            "expectedRevision":0, "record":{"kind":"memory","basis":"source","status":"active",
                "title":title, "content":text,"references":[],"sources":[{"label":"Original","uri":"https://example.org/letter"}]}
        })))["record"].clone()
    }

    fn get(&self, r: &Value) -> Value {
        self.call("mother_get_record", json!({"id":r["id"]}))
    }

    fn item(r: &Value) -> Value {
        json!({"id":r["id"],"expectedRevision":r["revision"],"expectedCurationRevision":r["lifecycle"]["curationRevision"].as_u64().unwrap_or(0),
            "reason":"Filed with the original letters"})
    }

    fn restore(&self, r: &Value) -> Value {
        let mut item = Self::item(r);
        item.as_object_mut().unwrap().remove("reason");
        self.call("mother_restore_memory", self.request(item))
    }
}

#[test]
fn archive_is_reversible_curation_not_a_new_content_revision() {
    let garden = Garden::new();
    let r = garden.write("Harbor", "A cobalt bell at the jetty");
    let edit = garden.request(json!({"id":r["id"],"expectedRevision":1,"record":{
        "kind":"memory","status":"active","basis":"source","title":"Harbor","content":"A cobalt bell on the pier",
        "privacy":{"visibility":"private","sensitivity":"sensitive"},"sources":r["sources"],"tags":["Coast"]}}));
    let current = garden.call("mother_write_record", edit.clone())["record"].clone();
    let history = || garden.call("mother_get_record_history", json!({"id":r["id"]}));
    let before = history();
    garden.call("mother_pin_record", json!({"id":r["id"],"pinned":true}));
    let request = garden.request(Garden::item(&current));
    let saved = garden.call("mother_archive_memory", request.clone());
    assert_eq!(
        saved,
        garden.call(
            "mother_get_receipt",
            json!({"operationId":request["operationId"]})
        )
    );
    let mut archived = garden.get(&r);
    assert_eq!(archived["lifecycle"]["state"], "archived");
    assert_eq!(archived["lifecycle"]["reason"], request["reason"]);
    assert_eq!(archived["lifecycle"]["curationRevision"], 1);
    let mut original = archived.clone();
    original.as_object_mut().unwrap().remove("lifecycle");
    assert_eq!(original, current);
    assert_eq!(history(), before);
    assert_eq!(garden.call("mother_write_record", edit)["record"], current);
    let ctx = garden.call("mother_get_context", json!({}));
    assert_eq!(ctx["pinned"], json!([]));
    assert_eq!(ctx["records"], json!([]));
    assert_eq!(
        garden.call("mother_list_archived_memories", json!({}))["records"][0]["id"],
        r["id"]
    );
    garden.restore(&archived);
    assert_eq!(garden.call("mother_archive_memory", request.clone()), saved);
    assert_eq!(garden.get(&r), current);
    archived = garden.call(
        "mother_get_record",
        json!({"id":r["id"],"includeLifecycle":true}),
    );
    assert_eq!(archived["lifecycle"]["state"], "active");
    assert_eq!(archived["lifecycle"]["curationRevision"], 2);
    archived.as_object_mut().unwrap().remove("lifecycle");
    assert_eq!(archived, current);
    assert_eq!(history(), before);
    assert_eq!(
        garden.call("mother_get_context", json!({}))["pinned"][0]["id"],
        r["id"]
    );
    assert_eq!(
        garden
            .store
            .v1_call(
                &garden.writer,
                "mother_archive_memory",
                garden.request(Garden::item(&current))
            )
            .unwrap_err()
            .code(),
        "CONFLICT"
    );
}

#[test]
fn explicit_consolidation_and_historical_search_obey_both_grants() {
    let g = Garden::new();
    let primary = g.write("The same title", "Paper lanterns at closing");
    let duplicate = g.write("The same title", "Cobalt letter by the pier");
    let mut item = Garden::item(&duplicate);
    item["consolidatedInto"] = json!({"id":primary["id"],"expectedRevision":1});
    g.call("mother_archive_memory", g.request(item));
    let shared = g
        .store
        .v1_grant(
            "guest",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("guest".into()),
                records: vec![duplicate["id"].as_str().unwrap().to_owned()],
            },
            None,
        )
        .unwrap();
    let get = g.get(&duplicate);
    assert_eq!(get["lifecycle"]["consolidatedInto"]["id"], primary["id"]);
    let related = json!({"relatedTo":duplicate["id"]});
    assert_eq!(
        g.call("mother_recall_memories", related.clone())["records"][0]["id"],
        primary["id"]
    );
    assert_eq!(
        g.store
            .v1_call(&shared, "mother_recall_memories", related)
            .unwrap()["records"],
        json!([])
    );
    let search = json!({"query":"cobalt","mode":"literal","includeArchived":true});
    assert_eq!(
        g.call("mother_search_context", search.clone())["records"][0]["lifecycle"]["state"],
        "archived"
    );
    assert_eq!(
        g.call(
            "mother_search_context",
            json!({"query":"cobalt","mode":"literal"})
        )["records"],
        json!([])
    );
    for (tool, args) in [
        ("mother_get_record", json!({"id":duplicate["id"]})),
        ("mother_list_archived_memories", json!({})),
        ("mother_search_context", search),
    ] {
        let out = g.store.v1_call(&shared, tool, args).unwrap().to_string();
        assert!(!out.contains(primary["id"].as_str().unwrap()));
        assert!(!out.contains("Filed with"));
        assert!(out.contains("archived"));
    }
    assert!(
        g.store
            .v1_call(
                &shared,
                "mother_restore_memory",
                g.request(
                    json!({"id":duplicate["id"],"expectedRevision":1,"expectedCurationRevision":1})
                )
            )
            .is_err()
    );
    g.restore(&get);
    assert_eq!(
        g.get(&duplicate)["lifecycle"]["consolidatedInto"]["id"],
        primary["id"]
    );
}

#[test]
fn batch_needs_local_review_is_atomic_and_preserves_receipts_after_restart_and_backup() {
    let g = Garden::new();
    let one = g.write("Postcard", "The tide was low.");
    let two = g.write("Envelope", "The tide was turning.");
    let main = g.write("Tide tables", "The first collection.");
    let proposer = g
        .store
        .v1_grant(
            "collector",
            &["read".into(), "context:propose".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let mut item = Garden::item(&one);
    item["consolidatedInto"] = json!({"id":main["id"],"expectedRevision":1});
    let batch = g.request(json!({"action":"archive","items":[item,Garden::item(&two)]}));
    assert_eq!(
        g.store
            .v1_call(&proposer, "mother_archive_memory", g.request(item.clone()))
            .unwrap_err()
            .code(),
        "FORBIDDEN"
    );
    let propose = |args: Value| {
        g.store
            .v1_call(&proposer, "mother_propose_memory_archive", args)
            .unwrap()
    };
    let admission = propose(batch.clone());
    let id = &admission["proposal"]["id"];
    assert!(id.is_string());
    assert_eq!(propose(batch.clone()), admission);
    assert_eq!(
        g.store.v1_inbox_list().unwrap()["proposals"][0]["title"],
        "Archive 2 memories"
    );
    assert_eq!(
        g.store.v1_inbox_get(id.as_str().unwrap()).unwrap()["reviewItems"][0]["primaryTitle"],
        main["title"]
    );
    assert_eq!(
        g.call("mother_list_archived_memories", json!({}))["total"],
        0
    );
    let review = |id: &Value, action: &str| {
        g.request(json!({"action":action,"expectedRevision":1,"proposalId":id}))
    };
    let stale = review(id, "save");
    g.store
        .set_event_date(two["id"].as_str().unwrap(), Some("2024-02-29"))
        .unwrap();
    assert_eq!(
        g.store.v1_review_proposal(stale).unwrap_err().code(),
        "CONFLICT"
    );
    assert_eq!(g.get(&one), one);
    assert_eq!(
        g.call("mother_list_archived_memories", json!({}))["total"],
        0
    );
    assert_eq!(
        g.store.v1_review_proposal(review(id, "dismiss")).unwrap()["status"],
        "dismissed"
    );
    let two_current = g.call(
        "mother_get_record",
        json!({"id":two["id"],"includeLifecycle":true}),
    );
    let fresh = g.request(json!({"action":"archive","items":[item,Garden::item(&two_current)]}));
    let pending = propose(fresh.clone());
    let id = &pending["proposal"]["id"];
    let accept = review(id, "save");
    let receipt = g.store.v1_review_proposal(accept.clone()).unwrap();
    assert_eq!(
        receipt["receipt"]["lifecycle"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(g.store.v1_review_proposal(accept.clone()).unwrap(), receipt);
    assert_eq!(propose(fresh), pending);
    assert_eq!(
        g.store
            .v1_call(&proposer, "mother_get_proposal", json!({"id":id}))
            .unwrap()["status"],
        "saved"
    );
    let page = g.call("mother_list_archived_memories", json!({"limit":1}));
    let next = g.call(
        "mother_list_archived_memories",
        json!({"limit":1,"cursor":page["pagination"]["nextCursor"]}),
    );
    assert_ne!(page["records"][0]["id"], next["records"][0]["id"]);
    assert_eq!(next["pagination"]["hasMore"], false);
    let archived = g.get(&one);
    g.restore(&archived);
    g.call(
        "mother_archive_memory",
        g.request(Garden::item(&g.get(&one))),
    );
    assert_eq!(
        g.store.v1_export().unwrap_err().code(),
        "FULL_BACKUP_REQUIRED"
    );
    let path = g._dir.path().join("garden.redb");
    drop(g.store);
    let store = GardenStore::open_active(&path).unwrap();
    assert_eq!(store.v1_review_proposal(accept).unwrap(), receipt);
    let bundle = g._dir.path().join("backup");
    store.backup_to(&bundle).unwrap();
    GardenStore::verify_backup(&bundle).unwrap();
    let restored =
        GardenStore::restore_backup(&bundle, &g._dir.path().join("restored.redb")).unwrap();
    let guest = restored
        .v1_grant("reader", &["read".into()], &ClientAccess::default(), None)
        .unwrap();
    let archive = restored
        .v1_call(&guest, "mother_list_archived_memories", json!({}))
        .unwrap();
    assert_eq!(archive["total"], 2);
    assert_ne!(
        archive["workspace"]["generation"],
        g.workspace["generation"]
    );
    let recovered = restored
        .v1_call(&guest, "mother_get_record", json!({"id":one["id"]}))
        .unwrap();
    assert_eq!(recovered["content"], one["content"]);
    assert_eq!(
        recovered["lifecycle"]["consolidatedInto"],
        archived["lifecycle"]["consolidatedInto"]
    );
    assert_eq!(recovered["lifecycle"]["curationRevision"], 0);
}

#[test]
fn concurrent_edits_and_lifecycle_changes_cannot_both_win() {
    let g = Garden::new();
    let r = g.write("Letters", "A blue envelope.");
    let archive = g.request(Garden::item(&r));
    let edit=g.request(json!({"id":r["id"],"expectedRevision":1,"record":{
        "kind":"memory","status":"active","basis":"source","title":"Letters","content":"A brown envelope."}}));
    let barrier = std::sync::Barrier::new(2);
    let run = |tool: &str, args: Value| {
        barrier.wait();
        g.store.v1_call(&g.writer, tool, args)
    };
    let (archive, edit) = std::thread::scope(|s| {
        let a = s.spawn(|| run("mother_archive_memory", archive));
        let e = s.spawn(|| run("mother_write_record", edit));
        (a.join().unwrap(), e.join().unwrap())
    });
    let current = g.get(&r);
    if let Err(error) = archive {
        assert_eq!(error.code(), "CONFLICT");
        assert_eq!(current, edit.unwrap()["record"]);
    } else {
        assert_eq!(edit.unwrap_err().code(), "CONFLICT");
        assert_eq!(current["lifecycle"]["state"], "archived");
        assert_eq!(current["content"], r["content"]);
    }
}

#[test]
fn invalid_transitions_never_reinterpret_titles_or_retractions() {
    let g = Garden::new();
    let a = g.write("Twins", "Red.");
    let b = g.write("Twins", "Blue.");
    let mut v = Garden::item(&a);
    let attempt = |v: Value| {
        g.store
            .v1_call(&g.writer, "mother_archive_memory", g.request(v))
    };
    v["reason"] = json!("   ");
    assert_eq!(attempt(v).unwrap_err().code(), "INVALID_INPUT");
    for (target, revision) in [(&a, 1), (&b, 2)] {
        let mut v = Garden::item(&a);
        v["consolidatedInto"] = json!({"id":target["id"],"expectedRevision":revision});
        assert!(attempt(v).is_err());
    }
    let original = g.request(Garden::item(&a));
    g.call("mother_archive_memory", original.clone());
    let mut reused = original.clone();
    reused["reason"] = json!("Different");
    assert_eq!(
        g.store
            .v1_call(&g.writer, "mother_archive_memory", reused)
            .unwrap_err()
            .code(),
        "OPERATION_REUSED"
    );
    assert!(g.get(&a)["lifecycle"].get("consolidatedInto").is_none());
    assert_eq!(g.get(&b), b);
    let withdrawn = g.call(
        "mother_write_record",
        g.request(json!({"id":b["id"],"expectedRevision":1,"record":{
        "kind":"memory","basis":"source","status":"retracted","title":"Twins","content":"Blue."}})),
    );
    assert_eq!(
        attempt(Garden::item(&withdrawn["record"]))
            .unwrap_err()
            .code(),
        "CONFLICT"
    );
    let restore =
        g.request(json!({"id":b["id"],"expectedRevision":2,"expectedCurationRevision":0}));
    assert_eq!(
        g.store
            .v1_call(&g.writer, "mother_restore_memory", restore)
            .unwrap_err()
            .code(),
        "CONFLICT"
    );
    assert_eq!(
        g.call(
            "mother_search_context",
            json!({"query":"Twins","mode":"literal","includeArchived":true})
        )["records"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn old_native_bundle_opens_without_reclassification_and_original_requests_replay() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/v1.json")).unwrap();
    let bundle = &fixture["bundle"];
    let workspace = &bundle["workspace"];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.redb");
    let s = GardenStore::initialize(
        &path,
        workspace["id"].as_str().unwrap(),
        workspace["generation"].as_str().unwrap(),
    )
    .unwrap();
    s.import_v1_bundle(bundle.clone()).unwrap();
    drop(s);
    let s = GardenStore::open_active(&path).unwrap();
    let auth = s
        .v1_grant(
            "fixture-client",
            &["read".into(), "memory:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let archive = s
        .v1_call(&auth, "mother_list_archived_memories", json!({}))
        .unwrap();
    assert_eq!(archive["total"], 0);
    let mut after = s.v1_export().unwrap();
    after["exportedAt"] = bundle["exportedAt"].clone();
    assert_eq!(&after, bundle);
    let r = bundle["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "memory" && r["status"] == "active")
        .unwrap();
    let mut change = Garden::item(r);
    change["workspaceId"] = workspace["id"].clone();
    change["generation"] = workspace["generation"].clone();
    change["operationId"] = json!(uuid());
    s.v1_call(&auth, "mother_archive_memory", change).unwrap();
    let current = s
        .v1_call(&auth, "mother_get_record", json!({"id":r["id"]}))
        .unwrap();
    assert_eq!(current["revision"], r["revision"]);
    assert_eq!(current["actor"], r["actor"]);
    assert_eq!(current["createdAt"], r["createdAt"]);
    for (request, receipt) in fixture["requests"]
        .as_array()
        .unwrap()
        .iter()
        .zip(fixture["receipts"].as_array().unwrap())
        .filter(|(request, _)| request["record"]["kind"] == "memory")
    {
        assert_eq!(
            s.v1_call(&auth, "mother_write_record", request.clone())
                .unwrap(),
            *receipt
        );
    }
}

#[test]
fn archived_references_support_the_living_primary_without_becoming_recommendations() {
    let g = Garden::new();
    let original = g.write("Draft", "A saffron letter in the orchard");
    let primary = g.call(
        "mother_write_record",
        g.request(json!({"expectedRevision":0,"record":{
        "kind":"memory","basis":"owner_statement","status":"active","title":"Final account",
        "content":"The orchard was full of orange trees.","references":[original["id"]]}})),
    )["record"]
        .clone();
    let mut item = Garden::item(&original);
    item["consolidatedInto"] = json!({"id":primary["id"],"expectedRevision":1});
    g.call(
        "mother_pin_record",
        json!({"id":original["id"],"pinned":true}),
    );
    g.call("mother_archive_memory", g.request(item));
    let page = |collection: &str| {
        g.store
            .v1_garden_search(json!({"area":"all","memoryView":"memories","clue":"",
        "includeKeepsakes":true,"collection":collection,"offset":0}))
            .unwrap()
    };
    let living = page("living");
    assert_eq!(living["total"], 1);
    assert_eq!(living["records"][0]["id"], primary["id"]);
    assert_eq!(
        g.store.v1_garden_view(1).unwrap()["records"][0]["id"],
        primary["id"]
    );
    for view in ["archived", "consolidated"] {
        let archive = page(view);
        assert_eq!(archive["total"], 1);
        assert_eq!(archive["records"][0]["id"], original["id"]);
        assert_eq!(archive["records"][0]["lifecycle"]["state"], "archived");
    }
    let read = |r: &Value| g.store.v1_garden_reader(r["id"].as_str().unwrap()).unwrap();
    let reader = read(&primary);
    assert_eq!(reader["references"][0]["id"], original["id"]);
    assert_eq!(reader["references"][0]["lifecycle"]["state"], "archived");
    assert_eq!(read(&original)["primaryMemory"]["id"], primary["id"]);
    assert_eq!(g.get(&primary)["references"], json!([original["id"]]));
    let today = || {
        g.store.v1_garden_today(1,json!({"area":"all","memoryView":"memories","includeKeepsakes":true,"day":"2026-12-20"})).unwrap()
    };
    assert_eq!(today()["matched"], 1);
    assert_eq!(
        g.call("mother_reflect", json!({"topic":"orchard"}))["matched"],
        1
    );
    for (tool, args) in [
        (
            "mother_query",
            json!({"question":"saffron","mode":"literal"}),
        ),
        ("mother_recall_memories", json!({"query":"saffron"})),
        (
            "mother_find_moment",
            json!({"clue":"saffron","includeKeepsakes":true}),
        ),
    ] {
        assert_eq!(g.call(tool, args)["records"], json!([]), "{tool}");
    }
    g.restore(&g.get(&original));
    assert_eq!(page("archived")["total"], 0);
    assert_eq!(page("living")["total"], 2);
    assert_eq!(
        page("consolidated")["records"][0]["lifecycle"]["state"],
        "active"
    );
    assert_eq!(
        g.call("mother_reflect", json!({"topic":"orchard"}))["matched"],
        2
    );
    assert_eq!(
        g.store.v1_garden_view(1).unwrap()["records"][0]["id"],
        original["id"]
    );
}

#[test]
fn reviewed_restoration_requires_a_current_grant_and_an_unchanged_complete_list() {
    let g = Garden::new();
    let a = g.write("Archive one", "First");
    let b = g.write("Archive two", "Second");
    for r in [&a, &b] {
        g.call("mother_archive_memory", g.request(Garden::item(r)));
    }
    let proposer = g
        .store
        .v1_grant(
            "temporary",
            &["read".into(), "context:propose".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let item = |r: &Value, revision: u64| json!({"id":r["id"],"expectedRevision":1,"expectedCurationRevision":revision});
    let submit = |client: &Auth, revision: u64| {
        let request = g.request(json!({"action":"restore","items":[item(&a,1),item(&b,revision)]}));
        let pending = g
            .store
            .v1_call(client, "mother_propose_memory_archive", request.clone())
            .unwrap();
        assert_eq!(pending["proposal"]["action"], "restore");
        let mut duplicate = request;
        duplicate["operationId"] = json!(uuid());
        let other = g
            .store
            .v1_call(client, "mother_propose_memory_archive", duplicate)
            .unwrap();
        assert_eq!(pending["proposal"]["id"], other["proposal"]["id"]);
        g.request(
            json!({"proposalId":pending["proposal"]["id"],"expectedRevision":1,"action":"save"}),
        )
    };
    let refused = submit(&proposer, 1);
    g.store.revoke(&proposer.client_id).unwrap();
    assert_eq!(
        g.store.v1_review_proposal(refused).unwrap_err().code(),
        "UNAUTHORIZED"
    );
    let stale = submit(&g.writer, 1);
    g.store
        .set_keepsake(b["id"].as_str().unwrap(), true)
        .unwrap();
    assert_eq!(
        g.store.v1_review_proposal(stale).unwrap_err().code(),
        "CONFLICT"
    );
    assert_eq!(
        g.call("mother_list_archived_memories", json!({}))["total"],
        2
    );
    let current = submit(&g.writer, 2);
    let receipt = g.store.v1_review_proposal(current.clone()).unwrap();
    assert_eq!(
        receipt["receipt"]["lifecycle"]["items"][0]["state"],
        "active"
    );
    assert_eq!(g.store.v1_review_proposal(current).unwrap(), receipt);
    assert_eq!(
        g.call("mother_list_archived_memories", json!({}))["total"],
        0
    );
    assert_eq!(g.get(&a), a);
    assert_eq!(g.get(&b), b);
    let records = g.call("mother_get_context", json!({}))["records"].clone();
    assert_eq!(records.as_array().unwrap().len(), 1);
    assert_eq!(records[0]["id"], a["id"]);
    assert_eq!(
        g.store.v1_garden_reader(b["id"].as_str().unwrap()).unwrap()["keepsake"],
        true
    );
    let backup = g._dir.path().join("history");
    g.store.backup_to(&backup).unwrap();
    GardenStore::verify_backup(&backup).unwrap();
}

#[test]
fn owner_curation_and_archival_share_revision_and_reject_ambiguous_retries() {
    let g = Garden::new();
    let r = g.write("Festival", "The harbor");
    let id = r["id"].as_str().unwrap();
    let curate = |revision| {
        g.request(json!({"recordId":id,"expectedRecordRevision":1,"expectedCurationRevision":revision,
        "keepsake":false,"eventDate":"2021-02-03","privacy":{"visibility":"private","sensitivity":"sensitive"}}))
    };
    let archive = |revision| {
        g.request(
            json!({"recordId":id,"expectedRecordRevision":1,"expectedCurationRevision":revision,
        "action":"archive","reason":"Historical only"}),
        )
    };
    let settings = curate(0);
    g.store.v1_curate(settings.clone()).unwrap();
    let before = g.store.v1_garden_reader(id).unwrap();
    let mut reused = archive(1);
    reused["operationId"] = settings["operationId"].clone();
    assert_eq!(
        g.store.v1_curate(reused).unwrap_err().code(),
        "OPERATION_REUSED"
    );
    assert_eq!(
        g.store.v1_curate(archive(0)).unwrap_err().code(),
        "CONFLICT"
    );
    let save = archive(1);
    let result = g.store.v1_curate(save.clone()).unwrap();
    assert_eq!(g.store.v1_curate(save.clone()).unwrap(), result);
    let mut reused = curate(2);
    reused["operationId"] = save["operationId"].clone();
    assert_eq!(
        g.store.v1_curate(reused).unwrap_err().code(),
        "OPERATION_REUSED"
    );
    let after = g.store.v1_garden_reader(id).unwrap();
    for key in [
        "recordId",
        "revision",
        "createdAt",
        "updatedAt",
        "privacy",
        "eventDate",
        "account",
        "history",
        "sources",
    ] {
        assert_eq!(before[key], after[key], "{key}");
    }
    let shared = g
        .store
        .v1_grant(
            "limited",
            &["read".into(), "context:propose".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("limited".into()),
                records: vec![id.to_owned()],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        g.store
            .v1_call(&shared, "mother_list_archived_memories", json!({}))
            .unwrap()["total"],
        0
    );
    assert!(
        g.store
            .v1_call(
                &shared,
                "mother_get_record",
                json!({"id":id,"includeLifecycle":true})
            )
            .is_err()
    );
    let search = json!({"query":"harbor","mode":"literal","includeArchived":true});
    assert_eq!(
        g.store
            .v1_call(&shared, "mother_search_context", search)
            .unwrap()["records"],
        json!([])
    );
    let restore=g.request(json!({"action":"restore","items":[{"id":id,"expectedRevision":1,"expectedCurationRevision":2}]}));
    assert!(
        g.store
            .v1_call(&shared, "mother_propose_memory_archive", restore)
            .is_err()
    );
}

#[test]
fn synthetic_collection_keeps_undecided_records_live_and_accounts_for_every_original() {
    let g = Garden::new();
    let originals: Vec<_> = (0..109)
        .map(|i| {
            g.write(
                &format!("Postcard {i}"),
                &format!("A synthetic postcard from platform {i}."),
            )
        })
        .collect();
    let ids = |records: &[Value]| {
        records
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let living = || {
        ids(g.store.v1_garden_view(200).unwrap()["records"]
            .as_array()
            .unwrap())
    };
    let selected = |collection: &str| {
        g.store
            .v1_garden_search(json!({
                "clue":"","area":"all","memoryView":"memories","includeKeepsakes":false,
                "offset":0,"limit":100,"collection":collection
            }))
            .unwrap()
    };
    let submit = |action: &str, items: Vec<Value>| {
        let proposed = g.call(
            "mother_propose_memory_archive",
            g.request(json!({"action":action,"items":items})),
        );
        g.request(
            json!({"proposalId":proposed["proposal"]["id"],"action":"save","expectedRevision":1}),
        )
    };
    let mut items: Vec<_> = originals[66..78].iter().map(Garden::item).collect();
    for (original, primary) in originals[78..].iter().zip(&originals[..31]) {
        let mut item = Garden::item(original);
        item["consolidatedInto"] = json!({"id":primary["id"],"expectedRevision":1});
        items.push(item);
    }
    let pending = submit("archive", items);
    assert_eq!(living(), ids(&originals));
    assert_eq!(selected("consolidated")["total"], 0);
    g.store.v1_review_proposal(pending).unwrap();
    assert_eq!(living(), ids(&originals[..66]));
    assert_eq!(selected("living")["total"], 58 + 8);
    assert_eq!(selected("archived")["total"], 12 + 31);
    assert_eq!(
        ids(selected("consolidated")["records"].as_array().unwrap()),
        ids(&originals[78..])
    );
    let search = |historical: bool| {
        g.call(
            "mother_search_context",
            json!({
                "mode":"literal","query":"postcard","includeArchived":historical
            }),
        )
    };
    assert_eq!(search(false)["pagination"]["matchingRecords"], 66);
    assert_eq!(search(true)["pagination"]["matchingRecords"], 109);
    let mut archive = Vec::new();
    let mut args = json!({"limit":20});
    loop {
        let page = g.call("mother_list_archived_memories", args.clone());
        archive.extend(page["records"].as_array().unwrap().iter().cloned());
        if page["pagination"]["hasMore"] == false {
            break;
        }
        args["cursor"] = page["pagination"]["nextCursor"].clone();
    }
    assert_eq!(archive.len(), 43);
    assert_eq!(ids(&archive), ids(&originals[66..]));
    let restore = archive.iter().map(|r|json!({
        "id":r["id"],"expectedRevision":r["revision"],"expectedCurationRevision":r["lifecycle"]["curationRevision"]
    })).collect();
    let pending = submit("restore", restore);
    assert_eq!(living(), ids(&originals[..66]));
    g.store.v1_review_proposal(pending).unwrap();
    assert_eq!(living(), ids(&originals));
    assert_eq!(selected("archived")["total"], 0);
    assert_eq!(selected("consolidated")["total"], 31);
    for original in originals {
        let mut restored = g.get(&original);
        restored.as_object_mut().unwrap().remove("lifecycle");
        assert_eq!(restored, original);
    }
}
