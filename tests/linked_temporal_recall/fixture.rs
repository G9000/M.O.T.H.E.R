//! Only this fixture can seed records, issue grants or change the synthetic clock.
use super::{GENERATION, WORKSPACE};
use chrono::{DateTime, Utc};
use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::{
        access::GardenAccess,
        contracts::{BatchRequest, ExternalReference},
        store::{Clock, GardenStore},
    },
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Debug)]
struct Fixed(Mutex<DateTime<Utc>>);
impl Clock for Fixed {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

pub struct Fixture {
    pub store: GardenStore,
    pub reader: Auth,
    pub nodes: BTreeMap<String, ExternalReference>,
    pub originals: BTreeMap<String, Value>,
    clock: Arc<Fixed>,
    author: Auth,
    _dir: tempfile::TempDir,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(Fixed(Mutex::new("2026-01-01T00:00:00Z".parse().unwrap())));
        let store = GardenStore::initialize_with_clock(
            dir.path().join("links.redb"),
            WORKSPACE,
            GENERATION,
            clock.clone(),
        )
        .unwrap();
        store
            .v1_initialize("Synthetic linked evidence tests")
            .unwrap();
        let grant = |name, scopes: &[&str]| {
            store
                .v1_grant(
                    name,
                    &scopes.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                    &ClientAccess::default(),
                    Some(&GardenAccess::All {}),
                )
                .unwrap()
        };
        let author = grant(
            "author",
            &[
                "read",
                "memory:write",
                "context:propose",
                "garden:read",
                "garden:write",
                "garden:propose",
            ],
        );
        let reader = grant("reader", &["read", "garden:read"]);
        let mut f = Self {
            store,
            reader,
            nodes: BTreeMap::new(),
            originals: BTreeMap::new(),
            clock,
            author,
            _dir: dir,
        };
        f.entity("speaker", "person", "Alex");
        f.entity("sister", "person", "Nora Chen");
        f.memory("a", None, "Nora Chen is Alex's sister.");
        f.link("kin", "mother:sister_of", "sister", "speaker", "a");
        f.set("2026-02-01T00:00:00Z");
        f.entity("maple", "organization", "Maple Studio");
        f.memory("b", None, "Nora Chen's only employer is Maple Studio.");
        f.link("job", "mother:works_at", "sister", "maple", "b");
        f.set("2026-02-02T00:00:00Z");
        f
    }

    pub fn set(&self, at: &str) {
        *self.clock.0.lock().unwrap() = at.parse().unwrap();
    }

    /// Allowlist the existing graph, optionally narrowing the independent v1 grant.
    pub fn limited(&self, omit_graph: &[&str], shared_memories: Option<&[&str]>) -> Auth {
        let objects = self
            .nodes
            .iter()
            .filter(|(k, _)| !omit_graph.contains(&k.as_str()))
            .map(|(_, r)| r.clone())
            .collect();
        let access = shared_memories.map_or_else(ClientAccess::default, |keys| ClientAccess {
            mode: AccessMode::Shared,
            subject: Some("synthetic guest".into()),
            records: keys
                .iter()
                .map(|k| self.originals[*k]["id"].as_str().unwrap().to_owned())
                .collect(),
        });
        self.store
            .v1_grant(
                &Uuid::new_v4().to_string(),
                &["read".into(), "garden:read".into()],
                &access,
                Some(&GardenAccess::Allowlist { objects }),
            )
            .unwrap()
    }

    pub fn memory(&mut self, key: &str, replace: Option<&str>, text: &str) {
        let mut args = json!({"workspaceId":WORKSPACE,"generation":GENERATION,
            "operationId":Uuid::new_v4().to_string(),"expectedRevision":0,
            "record":{"kind":"memory","basis":"owner_statement","title":"Recorded statement",
            "content":text,"status":"active"}});
        if let Some(prior) = replace {
            args["id"] = self.originals[prior]["id"].clone();
            args["expectedRevision"] = self.originals[prior]["revision"].clone();
        }
        let result = self
            .store
            .v1_call(&self.author, "mother_write_record", args)
            .unwrap();
        self.originals.insert(key.into(), result["record"].clone());
    }

    pub fn revise_source(&self, key: &str, status: &str) {
        let original = &self.originals[key];
        self.store.v1_call(&self.author,"mother_write_record",json!({
            "workspaceId":WORKSPACE,"generation":GENERATION,"operationId":Uuid::new_v4().to_string(),
            "id":original["id"],"expectedRevision":original["revision"],
            "record":{"kind":"memory","basis":"owner_statement","title":"Reviewed statement",
            "content":original["content"],"status":status}
        })).unwrap();
    }

    pub fn captured_link(&mut self, text: &str, mut targets: Value) -> Value {
        let drafts = self
            .store
            .v1_call(
                &self.author,
                "mother_extract_memories",
                json!({"originals":[{"speaker":"user","author":"Alex","text":text}]}),
            )
            .unwrap();
        let submitted = self
            .store
            .v1_call(
                &self.author,
                "mother_propose_memory",
                drafts["suggestions"][0]["proposal"].clone(),
            )
            .unwrap();
        let record = self.store.v1_review_proposal(json!({
            "workspaceId":WORKSPACE,"generation":GENERATION,"operationId":Uuid::new_v4().to_string(),
            "proposalId":submitted["proposal"]["id"],"expectedRevision":1,"action":"save"
        })).unwrap()["receipt"]["record"].clone();
        targets["memoryId"] = record["id"].clone();
        targets["expectedRevision"] = record["revision"].clone();
        let prepared = self
            .store
            .v1_call(&self.author, "mother_prepare_relationship", targets)
            .unwrap();
        self.commit(prepared["proposal"]["items"].clone(), true);
        record
    }

    pub fn commit(&mut self, items: Value, reviewed: bool) {
        let batch:BatchRequest=serde_json::from_value(json!({"version":2,"workspaceId":WORKSPACE,
            "generation":GENERATION,"operationId":Uuid::new_v4().to_string(),"requiredExtensions":{},"items":items})).unwrap();
        let result = if reviewed {
            let proposal = self.store.propose(&self.author, &batch).unwrap();
            self.store
                .review_proposal(
                    json!({"version":2,"workspaceId":WORKSPACE,"generation":GENERATION,
                "operationId":Uuid::new_v4().to_string(),"proposalId":proposal.proposal_id,
                "expectedRevision":1,"action":"approve"}),
                )
                .unwrap()
        } else {
            self.store.apply(&self.author, &batch).unwrap()
        };
        for item in result.receipt.results {
            self.nodes.insert(item.item_key, item.reference);
        }
    }

    pub fn entity(&mut self, key: &str, kind: &str, name: &str) {
        self.commit(
            json!([{"itemKey":key,"mutation":"create","expectedRevision":0,
            "draft":{"kind":"entity","entityType":format!("mother:{kind}"),"displayName":name,
            "aliases":[],"extensions":{}}}]),
            false,
        );
    }

    /// A graph evidence object binds one immutable, attributed v1 revision.
    pub fn link(&mut self, key: &str, predicate: &str, from: &str, to: &str, source: &str) {
        let items = self.link_items(key, predicate, from, to, source);
        self.commit(items, self.nodes.contains_key(key));
    }

    pub fn link_items(
        &self,
        key: &str,
        predicate: &str,
        from: &str,
        to: &str,
        source: &str,
    ) -> Value {
        let original = &self.originals[source];
        let uri = format!(
            "urn:mother:v1:{WORKSPACE}:{GENERATION}:memory:{}:revision:{}",
            original["id"].as_str().unwrap(),
            original["revision"]
        );
        let observed =
            json!({"at":original["updatedAt"],"sourceTimezone":null,"precision":"instant"});
        let evidence = json!({"itemKey":source,"mutation":"create","expectedRevision":0,
            "draft":{"kind":"evidence","source":{"type":"uri","uri":uri},"excerpt":original["content"],
            "observedTime":observed,"extensions":{}}});
        let endpoint =
            |k: &str| json!({"refType":"existing","kind":"entity","id":self.nodes[k].id});
        let mut edge = json!({"itemKey":key,"mutation":"create","expectedRevision":0,
            "draft":{"kind":"assertion","predicate":predicate,"subject":endpoint(from),
            "object":{"type":"entityRef","entityRef":endpoint(to)},
            "validTime":{"validFrom":"2026-01-01T00:00:00Z",
            "validUntil":(predicate=="mother:works_at").then_some("2026-04-01T00:00:00Z"),
            "sourceTimezone":null,"precision":"instant"},"observedTime":observed,
            "evidence":[{"refType":"item","kind":"evidence","itemKey":source}],"extensions":{}}});
        let correction = self.nodes.get(key);
        if let Some(id) = correction {
            edge["mutation"] = json!("update");
            edge["id"] = json!(id);
            edge["expectedRevision"] = json!(1);
        }
        json!([evidence, edge])
    }

    pub fn correct(&mut self) {
        self.set("2026-03-05T00:00:00Z");
        self.entity("elm", "organization", "Elm Studio");
        self.memory("c", Some("b"), "Nora Chen's only employer is Elm Studio.");
        self.link("job", "mother:works_at", "sister", "elm", "c");
        self.set("2026-03-06T00:00:00Z");
    }

    pub fn retract(&mut self) {
        self.set("2026-03-12T00:00:00Z");
        self.commit(
            json!([{"itemKey":"job","mutation":"retract",
            "id":self.nodes["job"],"expectedRevision":2}]),
            false,
        );
    }
}
