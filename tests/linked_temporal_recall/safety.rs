use super::{FEB, Fixture, GENERATION, JAN, Relation, Stop, WORKSPACE, ask, question, supported};
use mother::garden::contracts::GardenErrorCode;
use serde_json::json;
use uuid::Uuid;

#[test]
fn neither_read_scope_alone_authorizes_a_linked_answer() {
    let f = Fixture::new();
    let q = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    let v1 = f
        .store
        .v1_grant("memory-only", &["read".into()], &Default::default(), None)
        .unwrap();
    let graph = f
        .store
        .grant(
            "graph-only",
            &["garden:read".into()],
            &Default::default(),
            &mother::garden::access::GardenAccess::All {},
        )
        .unwrap();
    assert_eq!(
        f.store.linked_recall(&v1, &q),
        Err(Stop::Graph(GardenErrorCode::Forbidden))
    );
    assert_eq!(
        f.store.linked_recall(&graph, &q),
        Err(Stop::Memory("FORBIDDEN".into()))
    );
    assert!(
        f.store
            .v1_call(&v1, "mother_recall_memories", json!({"limit":1}))
            .is_ok()
    );
}

#[test]
fn revoked_reader_cannot_learn_that_two_subjects_were_possible() {
    let mut f = Fixture::new();
    f.entity("near", "person", "Nora Cheng");
    f.memory("sibling", None, "Nora Cheng is Alex's sister.");
    f.link("kin2", "mother:sister_of", "near", "speaker", "sibling");
    let query = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    let result = f.store.linked_recall_observed(&f.reader, &query, || {
        f.store.revoke("reader").unwrap();
    });
    assert_eq!(result, Err(Stop::Graph(GardenErrorCode::Unauthorized)));
}

#[test]
fn native_reviewed_captures_link_a_different_role_and_a_place() {
    let mut f = Fixture::new();
    let first = f.captured_link(
        "My brother is Devon Liu.",
        json!({"speakerEntityId":f.nodes["speaker"].id,"createPerson":true}),
    );
    let second = f.captured_link(
        "Devon Liu lives in Kuala Lumpur.",
        json!({"personEntityId":f.nodes["person"].id,"createTarget":true}),
    );
    let query = question(&f, &[Relation::Personal("brother"), Relation::LivesIn]);
    let answer = f.store.linked_recall(&f.reader, &query).unwrap();
    assert_eq!(answer.parts[0].len(), 1);
    assert_eq!(answer.parts[1].len(), 1);
    let (brother, home) = (&answer.parts[0][0], &answer.parts[1][0]);
    assert_eq!(brother.subject, home.subject);
    assert_eq!(brother.original.0, first["id"]);
    assert_eq!(home.original.0, second["id"]);
    assert_eq!(brother.passage_author.as_deref(), Some("Alex"));
    assert_eq!(brother.passage, "My brother is Devon Liu.");
    assert_eq!(home.label, "Kuala Lumpur");
    assert_eq!(home.passage, "Devon Liu lives in Kuala Lumpur.");
    assert_eq!(home.original_actor, second["actor"]);
    assert_eq!(home.contributor, "author");
}

#[test]
fn forged_or_nonlocal_uris_and_wrong_endpoint_types_cannot_supply_support() {
    let mut f = Fixture::new();
    f.entity("wrong", "person", "Other Studio");
    f.entity("other", "organization", "Other Studio");
    for (index, suffix) in ["foreign", "remote", "padded", "excerpt", "type"]
        .iter()
        .enumerate()
    {
        let source = format!("bad{index}");
        let target = if *suffix == "type" { "wrong" } else { "other" };
        f.memory(&source, None, "Nora Chen works at Other Studio.");
        let mut batch = f.link_items(
            &format!("bad_job{index}"),
            "mother:works_at",
            "sister",
            target,
            &source,
        );
        let uri = &mut batch[0]["draft"]["source"]["uri"];
        match *suffix {
            "foreign" => *uri = json!(uri.as_str().unwrap().replace(GENERATION, WORKSPACE)),
            "remote" => *uri = json!("https://example.invalid/no-network"),
            "padded" => *uri = json!(uri.as_str().unwrap().replace("revision:1", "revision:01")),
            "excerpt" => {
                batch[0]["draft"]["excerpt"] = json!("Nora Chen's employer is Other Studio.")
            }
            _ => (),
        }
        f.commit(batch, false);
    }
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &["b"]));
}

#[test]
fn stale_or_hidden_secondary_support_disqualifies_the_whole_edge() {
    let mut f = Fixture::new();
    f.memory("additional", None, "Nora Chen works at Maple Studio.");
    let mut items = f.link_items("pair", "mother:works_at", "sister", "maple", "additional");
    items[1]["draft"]["evidence"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "refType":"existing","kind":"evidence","id":f.nodes["b"].id
        }));
    f.commit(items, false);
    let both = ask(&f, &f.reader, FEB, None);
    assert_eq!(
        both.employers
            .iter()
            .filter(|c| c.assertion.0 == f.nodes["pair"].id)
            .count(),
        2
    );
    let limited = f.limited(&[], Some(&["a", "b"]));
    assert!(supported(&f, &ask(&f, &limited, FEB, None), &["b"]));
    f.revise_source("additional", "active");
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &["b"]));
    f.revise_source("b", "retracted");
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &[]));
    assert!(supported(
        &f,
        &ask(&f, &f.reader, JAN, Some("2026-02-01T23:59:59Z")),
        &[]
    ));
}

#[test]
fn identical_text_at_a_new_revision_is_stale_even_at_final_disclosure() {
    let f = Fixture::new();
    let q = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    let mut part = 0;
    let answer = f.store.linked_recall_observed(&f.reader, &q, || {
        part += 1;
        if part == 2 {
            f.revise_source("a", "active");
        }
    });
    assert_eq!(answer, Err(Stop::Changed));
    assert!(
        f.store
            .linked_recall(&f.reader, &q)
            .unwrap()
            .parts
            .iter()
            .all(Vec::is_empty)
    );
}

#[test]
fn conversation_restrictions_apply_at_the_last_read_and_on_every_retry() {
    let f = Fixture::new();
    let q = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    let mut part = 0;
    let answer =
        f.store.linked_recall_observed(&f.reader, &q, || {
            part += 1;
            if part == 2 {
                f.store.set_memory_controls(json!({
                "workspaceId":WORKSPACE, "generation":GENERATION,
                "operationId":Uuid::new_v4().to_string(), "expectedRevision":0,
                "action":"preferences","clientId":"reader",
                "preferences":{"personalSaving":"automatic","workSaving":"off","workspaces":[],
                    "activeConversation":"conversation:one","conversations":{
                        "conversation:one":{"useContext":"none","saveMemories":"off"}}}
            })).unwrap();
            }
        });
    assert_eq!(answer, Err(Stop::Graph(GardenErrorCode::Forbidden)));
    let mut scoped = f.reader.clone();
    scoped.conversation_id = Some("conversation:one".into());
    assert_eq!(
        f.store.linked_recall(&scoped, &q),
        Err(Stop::Graph(GardenErrorCode::Forbidden))
    );
}

#[test]
fn a_cycle_cannot_reuse_a_verified_edge_for_another_part() {
    let mut f = Fixture::new();
    f.memory("sibling", None, "Alex is Nora Chen's sister.");
    f.link("other", "mother:sister_of", "speaker", "sister", "sibling");
    let query = question(&f, &[Relation::Personal("sister"); 3]);
    let answer = f.store.linked_recall(&f.reader, &query).unwrap();
    assert_eq!(
        answer.parts.iter().map(Vec::len).collect::<Vec<_>>(),
        [1, 1, 0]
    );
}
