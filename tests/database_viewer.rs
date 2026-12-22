//! Only invented, owner-private databases are used here.
use mother::{
    access::ClientAccess,
    garden::{access::GardenAccess, store::GardenStore},
};
use serde_json::{Value, json};
use uuid::Uuid;

fn uuid() -> String {
    Uuid::new_v4().to_string()
}

fn value(row: &Value) -> Value {
    serde_json::from_str(row["valueJson"].as_str().unwrap()).unwrap()
}

#[test]
fn inspect_current_records_history_and_references_without_touching_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = uuid();
    let generation = uuid();
    let store =
        GardenStore::initialize(dir.path().join("demo.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Unlisted private persona").unwrap();
    let auth = store
        .v1_grant(
            "demo",
            &[
                "read".into(),
                "memory:write".into(),
                "checkpoint:write".into(),
            ],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let write = |record: Value, previous: Option<&Value>| {
        let mut request = json!({"workspaceId":workspace, "generation":generation, "operationId":uuid(),
            "expectedRevision":0,"record":record});
        if let Some(before) = previous {
            request["id"] = before["id"].clone();
            request["expectedRevision"] = before["revision"].clone();
        }
        store
            .v1_call(&auth, "mother_write_record", request)
            .unwrap()["record"]
            .clone()
    };
    let first = write(
        json!({"kind":"memory", "title":"First draft","content":"Blue notebook",
        "basis":"owner_statement","status":"active"}),
        None,
    );
    let current = write(
        json!({"kind":"memory","title":"At the station","content":"Green notebook",
        "basis":"owner_statement","status":"active"}),
        Some(&first),
    );
    let checkpoint = write(
        json!({"kind":"checkpoint","title":"Train handoff","content":"Logged the route",
        "completed":["Checked line 7"],"openQuestions":[],"nextStep":"Review","references":[current["id"]],"status":"active"}),
        None,
    );
    let read = |query| store.inspect_database(query).unwrap();
    let before = store.v1_export().unwrap();
    let catalog = read(json!({"op":"catalog"}));
    assert_eq!(catalog["workspace"]["id"], workspace);
    assert_eq!(catalog["workspace"]["generation"], generation);
    let tables = catalog["tables"].as_array().unwrap();
    assert!(
        tables
            .iter()
            .any(|t| t["name"] == "garden_v1_records" && t["rows"] == 2 && t["browse"] == true)
    );
    assert!(
        tables
            .iter()
            .any(|t| t["name"] == "garden_principals" && t["browse"] == false)
    );
    let page = read(
        json!({"op":"rows","table":"garden_v1_records","limit":1,"sort":"title","descending":false}),
    );
    assert_eq!(page["total"], 2);
    assert_eq!(page["rows"][0]["id"], current["id"]);
    assert_eq!(page["rows"].as_array().unwrap().len(), 1);
    let second = read(
        json!({"op":"rows","table":"garden_v1_records","limit":1,"offset":1,"sort":"title","descending":false}),
    );
    assert_eq!(second["rows"][0]["id"], checkpoint["id"]);
    let working = read(
        json!({"op":"rows","table":"garden_v1_records","kind":"checkpoint","actor":"demo","status":"active","search":"LINE 7"}),
    );
    assert_eq!(working["total"], 1);
    assert_eq!(working["rows"][0]["title"], "Train handoff");
    assert!(!working.to_string().contains("Logged the route"));
    let incoming = read(json!({"op":"rows","table":"garden_v1_records","relatedTo":current["id"]}));
    assert_eq!(incoming["rows"][0]["id"], checkpoint["id"]);
    let handoff = read(json!({"op":"row","table":"garden_v1_records","id":checkpoint["id"]}));
    assert_eq!(handoff["links"][0]["title"], "At the station");
    assert_eq!(value(&handoff), checkpoint);
    let revisions = read(json!({"op":"history","table":"garden_v1_records","id":current["id"]}));
    assert_eq!(revisions["revisions"][0]["revision"], 2);
    assert_eq!(revisions["revisions"][1]["revision"], 1);
    let previous =
        read(json!({"op":"row","table":"garden_v1_records","id":current["id"],"revision":1}));
    assert_eq!(value(&previous), first);
    assert_eq!(previous["historical"], true);
    let live = read(json!({"op":"row","table":"garden_v1_records","id":current["id"]}));
    assert_eq!(value(&live), current);
    let raw = read(json!({"op":"entries","table":"garden_v1_records","search":current["id"]}));
    assert_eq!(raw["total"], 1);
    let entry =
        read(json!({"op":"entries","table":"garden_v1_records","key":raw["rows"][0]["id"]}));
    assert_eq!(entry["keyJson"], current["id"].to_string());
    assert_eq!(value(&entry), current);
    let receipts =
        read(json!({"op":"entries","table":"garden_v1_operations","limit":1,"offset":1}));
    assert_eq!(receipts["total"], 3);
    assert_eq!(receipts["rows"].as_array().unwrap().len(), 1);
    let receipt = read(
        json!({"op":"entries","table":"garden_v1_operations","key":receipts["rows"][0]["id"]}),
    );
    assert_eq!(value(&receipt)["actor"], "demo");
    for reply in [&catalog, &page, &working, &revisions, &live] {
        let rendered = reply.to_string();
        assert!(!rendered.contains(&auth.token));
        assert!(!rendered.contains("Unlisted private persona"));
    }
    for query in [
        json!({"op":"entries","table":"garden_principals"}),
        json!({"op":"entries","table":"garden_inbox"}),
        json!({"op":"entries","table":"garden_page_tokens"}),
        json!({"op":"entries","table":"garden_media_stages"}),
        json!({"op":"entries","table":"garden_blob_chunks"}),
        json!({"op":"entries","table":"garden_v1_meta"}),
        json!({"op":"entries","table":"garden_v1_records","key":"42"}),
        json!({"op":"entries","table":"garden_v1_records","limit":200}),
        json!({"op":"write","table":"garden_v1_records"}),
        json!({"op":"rows","table":"garden_principals"}),
        json!({"op":"row","table":"garden_v1_meta","id":"persona"}),
        json!({"op":"rows","table":"garden_v1_records","limit":101}),
        json!({"op":"rows","table":"garden_v1_records","limit":0}),
        json!({"op":"rows","table":"garden_v1_records","search":"X".repeat(321)}),
        json!({"op":"rows","table":"garden_v1_records","sort":"bogus"}),
        json!({"op":"row","table":"garden_v1_records","id":current["id"],"revision":0}),
        json!({"op":"history","table":"garden_v1_pins","id":current["id"]}),
        json!({"op":"catalog","sql":"DROP TABLE"}),
    ] {
        assert!(store.inspect_database(query.clone()).is_err(), "{query}");
    }
    let mut after = store.v1_export().unwrap();
    after["exportedAt"] = before["exportedAt"].clone();
    assert_eq!(before, after);
    assert_eq!(read(json!({"op":"catalog"}))["tables"], catalog["tables"]);
}

#[test]
fn graph_only_store_exposes_real_edges_and_retained_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = uuid();
    let generation = uuid();
    let store =
        GardenStore::initialize(dir.path().join("graph.redb"), &workspace, &generation).unwrap();
    let auth = store
        .grant(
            "demo",
            &["garden:read".into(), "garden:write".into()],
            &ClientAccess::default(),
            &GardenAccess::All {},
        )
        .unwrap();
    let apply = |items: Value| {
        let request = serde_json::from_value(
            json!({"version":2,"workspaceId":workspace,"generation":generation,
            "operationId":uuid(),"requiredExtensions":{},"items":items}),
        )
        .unwrap();
        store.apply(&auth, &request).unwrap().receipt.results
    };
    let draft = |name: &str| json!({"kind":"entity","entityType":"sample:station","displayName":name,"aliases":[],"extensions":{}});
    let batch = apply(json!([
        {"itemKey":"a","mutation":"create","expectedRevision":0,"draft":draft("North")},
        {"itemKey":"b","mutation":"create","expectedRevision":0,"draft":draft("South")},
        {"itemKey":"c","mutation":"create","expectedRevision":0,"draft":{
            "kind":"assertion","subject":{"refType":"item","kind":"entity","itemKey":"a"},
            "predicate":"sample:connects","object":{"type":"entityRef","entityRef":{"refType":"item","kind":"entity","itemKey":"b"}},
            "validTime":{"validFrom":null,"validUntil":null,"sourceTimezone":null,"precision":"unknown"},
            "observedTime":{"at":null,"sourceTimezone":null,"precision":"unknown"},"evidence":[],"confidence":null,"extensions":{}}}
    ]));
    let a = &batch[0].reference;
    let c = &batch[2].reference;
    apply(
        json!([{"itemKey":"a","mutation":"update","id":a,"expectedRevision":1,"draft":draft("North Station")}]),
    );
    let read = |query| store.inspect_database(query).unwrap();
    let catalog = read(json!({"op":"catalog"}));
    assert!(!catalog.to_string().contains("garden_v1_records"));
    for table in catalog["tables"].as_array().unwrap() {
        if table["entries"] == true {
            let entries = read(json!({"op":"entries","table":table["name"],"descending":true}));
            assert_eq!(entries["total"], table["rows"], "{}", table["name"]);
            for row in entries["rows"].as_array().unwrap() {
                let entry = read(json!({"op":"entries","table":table["name"],"key":row["id"]}));
                assert_eq!(entry["keyJson"], row["id"].as_str().unwrap());
            }
        }
    }
    let raw_history = read(json!({"op":"entries","table":"garden_history","search":a.id}));
    assert_eq!(raw_history["total"], 2);
    let original =
        read(json!({"op":"entries","table":"garden_history","key":raw_history["rows"][0]["id"]}));
    assert_eq!(value(&original)["draft"]["displayName"], "North");
    let rows =
        read(json!({"op":"rows","table":"garden_current","kind":"assertion","relatedTo":a.id}));
    assert_eq!(rows["total"], 1);
    assert_eq!(rows["rows"][0]["title"], "sample:connects");
    let edge = read(json!({"op":"row","table":"garden_current","id":c.id}));
    assert_eq!(edge["links"][0]["title"], "North Station");
    assert_eq!(edge["links"][1]["title"], "South");
    let history = read(json!({"op":"history","table":"garden_current","id":a.id}));
    assert_eq!(history["revisions"][0]["revision"], 2);
    let row = read(json!({"op":"row","table":"garden_current","id":a.id,"revision":1}));
    assert_eq!(value(&row)["draft"]["displayName"], "North");
    assert_eq!(row["historical"], true);
    assert_eq!(store.audit(&auth).unwrap().history_records, 4);
    assert!(!store.v1_initialized().unwrap());

    let mut extended = draft("Terminus");
    let payload = json!({"notes":"Grün".repeat(1200),"exact":u64::MAX});
    extended["extensions"] = json!({"sample:details":{"schemaVersion":1,"payload":payload}});
    let added =
        apply(json!([{"itemKey":"d","mutation":"create","expectedRevision":0,"draft":extended}]));
    let terms =
        read(json!({"op":"entries","table":"garden_query_current_v1","search":"grün","offset":99}));
    assert_eq!(terms["offset"], 0);
    let key = &terms["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["label"].is_string())
        .unwrap()["id"];
    assert!(key.as_str().unwrap().len() < 100);
    let term = read(json!({"op":"entries","table":"garden_query_current_v1","key":key}));
    assert!(
        term["keyJson"]
            .as_str()
            .unwrap()
            .contains("18446744073709551615")
    );
    let full = read(json!({"op":"row","table":"garden_current","id":added[0].reference.id}));
    assert_eq!(
        value(&full)["draft"]["extensions"]["sample:details"]["payload"],
        payload
    );
}

#[test]
fn pins_assignments_and_proposals_keep_their_identity_and_attribution() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = uuid();
    let generation = uuid();
    let store =
        GardenStore::initialize(dir.path().join("org.redb"), &workspace, &generation).unwrap();
    store.v1_initialize("Synthetic inspector").unwrap();
    let auth = store
        .v1_grant(
            "demo",
            &[
                "read".into(),
                "memory:write".into(),
                "task:write".into(),
                "context:propose".into(),
            ],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let request = |record: Value| {
        json!({"workspaceId":workspace,"generation":generation,
        "operationId":uuid(),"expectedRevision":0,"record":record})
    };
    let memory = |title: &str| json!({"kind":"memory","title":title,"content":"Journal","status":"active","basis":"owner_statement"});
    let add = |record| {
        store
            .v1_call(&auth, "mother_write_record", request(record))
            .unwrap()["record"]["id"]
            .clone()
    };
    let pin = add(memory("Road trip"));
    let task = add(
        json!({"kind":"task","title":"Print photos","content":"Proof copies","status":"doing"}),
    );
    store
        .v1_call(&auth, "mother_pin_record", json!({"id":pin,"pinned":true}))
        .unwrap();
    store
        .v1_call(
            &auth,
            "mother_assign_task",
            json!({"id":task,"assignee":"demo"}),
        )
        .unwrap();
    let mut draft = request(memory("Pending memory"));
    draft["basis"] = json!("owner_statement");
    draft["source"] = json!("Synthetic statement");
    let proposal = store
        .v1_call(&auth, "mother_propose_memory", draft)
        .unwrap();
    let read = |q| store.inspect_database(q).unwrap();
    for (table, id, title, status) in [
        ("garden_v1_pins", &pin, "Road trip", "pinned"),
        ("garden_v1_assignments", &task, "Print photos", "assigned"),
        (
            "garden_v1_proposals",
            &proposal["proposal"]["id"],
            "Pending memory",
            "pending",
        ),
    ] {
        let list = read(json!({"op":"rows","table":table,"search":title}));
        assert_eq!(list["total"], 1, "{table}");
        let row = read(json!({"op":"row","table":table,"id":id}));
        assert_eq!(list["rows"][0], row["summary"]);
        assert_eq!(row["summary"]["title"], title);
        assert_eq!(row["summary"]["actor"], "demo");
        assert_eq!(row["summary"]["status"], status);
        assert!(!row["summary"]["updatedAt"].as_str().unwrap().is_empty());
        if table != "garden_v1_proposals" {
            assert_eq!(row["links"][0]["id"], *id);
            assert_eq!(row["links"][0]["table"], "garden_v1_records");
        }
    }
    let tasks = read(json!({"op":"rows","table":"garden_v1_records","kind":"task"}));
    assert_eq!(tasks["statuses"], json!(["doing"]));
    assert_eq!(tasks["kinds"], json!({"memory":1,"task":1}));
    assert_eq!(
        read(json!({"op":"rows","table":"garden_v1_records","search":"Pending memory"}))["total"],
        0
    );
}
