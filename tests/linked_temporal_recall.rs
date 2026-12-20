//! Deterministic question plans over the real native graph and v1 read APIs.
//! Expected subjects, answers and citations are confined to the assertions below.
#[path = "linked_temporal_recall/consolidation.rs"]
mod consolidation;
#[path = "linked_temporal_recall/fixture.rs"]
mod fixture;
#[path = "linked_temporal_recall/resolver.rs"]
mod resolver;
#[path = "linked_temporal_recall/safety.rs"]
mod safety;

use fixture::Fixture;
use mother::garden::linked_recall::{Question, Relation};
use mother::{contracts::Auth, garden::contracts::GardenErrorCode};
use resolver::{Answer, Citation, Stop, resolve};
use serde_json::json;
use std::collections::BTreeSet;

const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
const GENERATION: &str = "22222222-2222-4222-8222-222222222222";
const JAN: &str = "2026-01-20T00:00:00Z";
const FEB: &str = "2026-02-02T00:00:00Z";

#[test]
fn archived_sources_require_deliberate_temporal_recall_and_return_after_restore() {
    let f = Fixture::new();
    let source = &f.originals["b"];
    let change = |action: &str, revision: u64| {
        let mut request = json!({"workspaceId":WORKSPACE,"generation":GENERATION,
            "operationId":uuid::Uuid::new_v4().to_string(),"action":action,"recordId":source["id"],
            "expectedRecordRevision":source["revision"],"expectedCurationRevision":revision});
        if action == "archive" {
            request["reason"] = json!("Historical employment evidence");
        }
        f.store.v1_curate(request).unwrap();
    };
    let before = ask(&f, &f.reader, FEB, None);
    assert_eq!(before.employers.len(), 1);
    change("archive", 0);
    assert!(ask(&f, &f.reader, FEB, None).employers.is_empty());
    let historical = ask(&f, &f.reader, FEB, Some(FEB));
    assert_eq!(historical.employers, before.employers);
    change("restore", 1);
    assert_eq!(ask(&f, &f.reader, FEB, None).employers, before.employers);
}

fn ask(f: &Fixture, auth: &Auth, at: &str, known: Option<&str>) -> Answer {
    resolve(
        &f.store,
        auth,
        &f.nodes["speaker"],
        at,
        known,
        32,
        &mut || {},
    )
    .unwrap()
}

fn question<'a>(f: &'a Fixture, path: &'a [Relation<'a>]) -> Question<'a> {
    Question {
        workspace_id: WORKSPACE,
        generation: GENERATION,
        anchor: &f.nodes["speaker"],
        path,
        valid_at: FEB,
        known_at: None,
        max_work: 32,
        max_bytes: 32_768,
    }
}

#[test]
fn a_single_work_and_byte_budget_covers_all_parts() {
    let f = Fixture::new();
    let mut query = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    let answer = f.store.linked_recall(&f.reader, &query).unwrap();
    assert_eq!(answer.parts.len(), 2);
    assert!(answer.parts.iter().all(|p| p.len() == 1));
    let bytes = serde_json::to_vec(&answer).unwrap().len();
    query.max_bytes = bytes;
    assert_eq!(f.store.linked_recall(&f.reader, &query), Ok(answer));
    query.max_bytes -= 1;
    assert_eq!(
        f.store.linked_recall(&f.reader, &query),
        Err(Stop::Incomplete)
    );
    query.max_bytes = bytes;
    query.max_work = 5;
    assert_eq!(
        f.store.linked_recall(&f.reader, &query),
        Err(Stop::Incomplete)
    );
    query.path = &query.path[..1];
    assert!(f.store.linked_recall(&f.reader, &query).is_ok());
}

fn expected(f: &Fixture, source: &str) -> Citation {
    let (claim, revision, subject, object, name) = match source {
        "a" => ("kin", 1, "sister", "speaker", "Nora Chen"),
        "b" => ("job", 1, "sister", "maple", "Maple Studio"),
        "c" => ("job", 2, "sister", "elm", "Elm Studio"),
        "d" => ("conflict", 1, "sister", "ash", "Ash Studio"),
        _ => panic!("unknown test source"),
    };
    let original = &f.originals[source];
    let relation = if source == "a" {
        "mother:sister_of"
    } else {
        "mother:works_at"
    };
    Citation {
        assertion: (f.nodes[claim].id.clone(), revision),
        predicate: relation.into(),
        confidence: None,
        valid_time: serde_json::from_value(json!({
            "validFrom":"2026-01-01T00:00:00Z",
            "validUntil":(source!="a").then_some("2026-04-01T00:00:00Z"),
            "sourceTimezone":null,"precision":"instant"
        }))
        .unwrap(),
        original_actor: "author".into(),
        passage_author: None,
        locator: format!(
            "urn:mother:v1:{WORKSPACE}:{GENERATION}:memory:{}:revision:{}",
            original["id"].as_str().unwrap(),
            original["revision"]
        ),
        subject: f.nodes[subject].id.clone(),
        object: f.nodes[object].id.clone(),
        label: name.into(),
        evidence: (f.nodes[source].id.clone(), 1),
        original: (
            original["id"].as_str().unwrap().into(),
            if source == "c" { 2 } else { 1 },
        ),
        contributor: "author".into(),
        passage: original["content"].as_str().unwrap().into(),
    }
}

/// Exact multiset comparison rejects extra, omitted, duplicate and stale evidence.
fn supported(f: &Fixture, result: &Answer, employers: &[&str]) -> bool {
    result.sister_sources == [expected(f, "a")]
        && result.employers.len() == employers.len()
        && employers
            .iter()
            .all(|k| result.employers.contains(&expected(f, k)))
}

#[test]
fn both_parts_need_their_own_source_even_across_one_hit_pages() {
    let f = Fixture::new();
    for (anchor, predicate, dir, claim) in [
        ("speaker", "mother:sister_of", "incoming", "kin"),
        ("sister", "mother:works_at", "outgoing", "job"),
    ] {
        let mut request: mother::garden::contracts::QueryRequest = serde_json::from_value(json!({
            "version":2,"workspaceId":WORKSPACE,"generation":GENERATION,
            "requiredExtensions":{},"ids":[],"kinds":[],"limit":1,"predicate":predicate,
            "validAt":FEB,"traversal":{"start":[f.nodes[anchor]],"direction":dir,
            "maxHops":1,"maxEdges":8,"workBudget":32}
        }))
        .unwrap();
        let first = f.store.query(&f.reader, &request).unwrap();
        assert!(first.page.next_cursor.is_some());
        request.cursor = first.page.next_cursor;
        let last = f.store.query(&f.reader, &request).unwrap();
        assert!(last.page.next_cursor.is_none());
        assert!(
            first
                .hits
                .iter()
                .chain(&last.hits)
                .any(|h| h.record.metadata.id == f.nodes[claim].id)
        );
    }
    let mut continuations = 0;
    let result = resolve(
        &f.store,
        &f.reader,
        &f.nodes["speaker"],
        FEB,
        None,
        32,
        &mut || continuations += 1,
    )
    .unwrap();
    assert_eq!(continuations, 2);
    assert!(supported(&f, &result, &["b"]), "{result:?}");
    let mut partial = result.clone();
    partial.employers.clear();
    assert!(!supported(&f, &partial, &["b"]));
    let mut wrong = result.clone();
    wrong.employers[0].evidence = wrong.sister_sources[0].evidence.clone();
    assert!(!supported(&f, &wrong, &["b"]));
}

#[test]
fn similar_names_cannot_join_unrelated_subjects_and_two_sisters_are_ambiguous() {
    let mut f = Fixture::new();
    f.entity("other", "organization", "Other Studio");
    for (key, name) in [("near", "Nora Cheng"), ("same", "Nora Chen")] {
        f.entity(key, "person", name);
        let source = format!("{key}_note");
        f.memory(&source, None, &format!("{name} works at Other Studio."));
        f.link(
            &format!("{key}_job"),
            "mother:works_at",
            key,
            "other",
            &source,
        );
    }
    f.memory("mismatch", None, "Nora Cheng works at Other Studio.");
    f.link("bad_job", "mother:works_at", "sister", "other", "mismatch");
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &["b"]));
    f.memory("sibling", None, "Nora Cheng is Alex's sister.");
    f.link("kin2", "mother:sister_of", "near", "speaker", "sibling");
    assert_eq!(
        resolve(
            &f.store,
            &f.reader,
            &f.nodes["speaker"],
            FEB,
            None,
            32,
            &mut || {}
        ),
        Err(Stop::Ambiguous)
    );
}

#[test]
fn graph_and_v1_grants_are_independent_and_an_invisible_neighbor_changes_nothing() {
    let mut f = Fixture::new();
    let reader = f.limited(&[], Some(&["a", "b"]));
    let before = ask(&f, &reader, FEB, None);
    assert!(supported(&f, &before, &["b"]));
    f.entity("secret", "organization", "Hidden Company");
    f.memory("secret_note", None, "Nora Chen works at Hidden Company.");
    f.link(
        "hidden_job",
        "mother:works_at",
        "sister",
        "secret",
        "secret_note",
    );
    assert_eq!(ask(&f, &reader, FEB, None), before);
    for hidden in ["maple", "b", "job"] {
        let limited = f.limited(&[hidden, "secret"], None);
        assert!(supported(&f, &ask(&f, &limited, FEB, None), &[]));
    }
    let no_original = f.limited(&[], Some(&["a"]));
    assert!(supported(&f, &ask(&f, &no_original, FEB, None), &[]));
    let no_person = f.limited(&["sister"], None);
    let unknown = ask(&f, &no_person, FEB, None);
    assert!(unknown.sister_sources.is_empty() && unknown.employers.is_empty());
}

#[test]
fn an_edited_original_invalidates_the_snapshot_and_revocation_stops_a_continuation() {
    let mut f = Fixture::new();
    f.memory("revision", Some("b"), "The employer is unverified.");
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &[]));
    let mut pages = 0;
    let result = resolve(
        &f.store,
        &f.reader,
        &f.nodes["speaker"],
        FEB,
        None,
        32,
        &mut || {
            pages += 1;
            if pages == 2 {
                f.store.revoke("reader").unwrap();
            }
        },
    );
    assert_eq!(pages, 2);
    assert_eq!(result, Err(Stop::Graph(GardenErrorCode::Unauthorized)));
}

#[test]
fn a_work_limit_is_not_a_negative_answer() {
    let f = Fixture::new();
    assert_eq!(
        resolve(
            &f.store,
            &f.reader,
            &f.nodes["speaker"],
            FEB,
            None,
            1,
            &mut || {}
        ),
        Err(Stop::Incomplete)
    );
}

#[test]
fn a_cycle_visits_each_directed_assertion_once() {
    let mut f = Fixture::new();
    f.memory("sibling", None, "Alex is Nora Chen's sister.");
    f.link(
        "reverse",
        "mother:sister_of",
        "speaker",
        "sister",
        "sibling",
    );
    let request=serde_json::from_value(json!({"version":2,"workspaceId":WORKSPACE,"generation":GENERATION,
        "requiredExtensions":{},"ids":[],"kinds":["assertion"],"limit":10,"predicate":"mother:sister_of",
        "traversal":{"start":[f.nodes["speaker"]],"direction":"outgoing","maxHops":8,
        "maxEdges":8,"workBudget":32}})).unwrap();
    let result = f.store.query(&f.reader, &request).unwrap();
    assert!(
        result.coverage.complete && !result.coverage.truncated && result.page.next_cursor.is_none()
    );
    assert_eq!(result.hits.len(), 2);
    let ids: BTreeSet<_> = result
        .hits
        .into_iter()
        .map(|h| h.record.metadata.id)
        .collect();
    assert_eq!(
        ids,
        BTreeSet::from([f.nodes["kin"].id.clone(), f.nodes["reverse"].id.clone()])
    );
}

#[test]
fn late_recording_does_not_rewrite_earlier_knowledge() {
    let f = Fixture::new();
    let before = ask(&f, &f.reader, JAN, Some("2026-01-31T23:59:59Z"));
    let after = ask(&f, &f.reader, JAN, Some(FEB));
    assert!(supported(&f, &before, &[]));
    assert!(supported(&f, &after, &["b"]));
    assert!(!supported(&f, &after, &[]));
    assert_eq!(after.known_at.as_deref(), Some(FEB));
    assert_eq!(after.valid_at, JAN);
}

#[test]
fn an_old_edge_cannot_outlive_its_source_at_the_knowledge_cutoff() {
    let mut f = Fixture::new();
    let edit = "2026-02-04T12:00:00Z";
    f.set(edit);
    f.memory(
        "edited",
        Some("b"),
        "Nora Chen never worked at Maple Studio.",
    );
    let before = ask(&f, &f.reader, JAN, Some("2026-02-04T11:59:59.999Z"));
    assert!(supported(&f, &before, &["b"]));
    for cutoff in [edit, "2026-02-04T12:00:00.001Z"] {
        assert!(supported(&f, &ask(&f, &f.reader, JAN, Some(cutoff)), &[]));
    }
}

#[test]
fn a_bounded_history_without_every_revision_cannot_certify_an_old_source() {
    let mut f = Fixture::new();
    f.set("2026-02-04T12:00:00Z");
    for revision in 2..=101 {
        let previous = if revision == 2 { "b" } else { "edited" };
        f.memory(
            "edited",
            Some(previous),
            &format!("Updated note {revision}."),
        );
    }
    let outcome = resolve(
        &f.store,
        &f.reader,
        &f.nodes["speaker"],
        JAN,
        Some(FEB),
        32,
        &mut || {},
    );
    assert_eq!(outcome, Err(Stop::Incomplete));
}

#[test]
fn genuine_source_text_must_affirm_the_directed_claim() {
    let mut f = Fixture::new();
    for (i, text) in [
        "Nora Chen never worked at Maple Studio.",
        "Maple Studio works at Nora Chen.",
        "Maybe Nora Chen works at Maple Studio.",
        "Nora Chen works at Maple Studio. That was a mistake.",
        "Nora Chen is a customer of Maple Studio.",
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("contradiction{i}");
        f.memory(&source, None, text);
        f.link(
            &format!("unsupported{i}"),
            "mother:works_at",
            "sister",
            "maple",
            &source,
        );
    }
    f.entity("other", "person", "Ivy Lee");
    f.memory("reversed", None, "Alex is Ivy Lee's sister.");
    f.link(
        "reversed_kin",
        "mother:sister_of",
        "other",
        "speaker",
        "reversed",
    );
    assert!(supported(&f, &ask(&f, &f.reader, FEB, None), &["b"]));
}

#[test]
fn corroborating_edges_for_one_subject_preserve_both_sources() {
    let mut f = Fixture::new();
    f.memory("additional", None, "Alex's sister is Nora Chen.");
    f.link(
        "corroboration",
        "mother:sister_of",
        "sister",
        "speaker",
        "additional",
    );
    let result = ask(&f, &f.reader, FEB, None);
    let sources: BTreeSet<_> = result
        .sister_sources
        .iter()
        .map(|c| c.evidence.0.as_str())
        .collect();
    assert_eq!(result.sister_sources.len(), 2);
    assert_eq!(
        sources,
        BTreeSet::from([f.nodes["a"].id.as_str(), f.nodes["additional"].id.as_str()])
    );
    assert_eq!(result.employers, [expected(&f, "b")]);
}

#[test]
fn a_reviewed_correction_changes_current_knowledge_but_preserves_historical_citations() {
    let mut f = Fixture::new();
    f.correct();
    let current = ask(&f, &f.reader, JAN, None);
    let historical = ask(&f, &f.reader, JAN, Some(FEB));
    assert!(supported(&f, &current, &["c"]), "{current:?}");
    assert!(supported(&f, &historical, &["b"]));
    assert!(!supported(&f, &current, &["b"]));
    assert!(!supported(&f, &historical, &["c"]));
    assert_eq!(current.known_at, None);
    assert_eq!(historical.known_at.as_deref(), Some(FEB));
}

#[test]
fn employment_includes_its_first_instant_and_excludes_the_end() {
    let f = Fixture::new();
    for (when, expected) in [
        ("2026-01-01T00:00:00Z", true),
        ("2026-04-01T00:00:00Z", false),
    ] {
        let result = ask(&f, &f.reader, when, None);
        assert!(supported(&f, &result, if expected { &["b"] } else { &[] }));
    }
}

#[test]
fn independent_conflicting_accounts_keep_both_citations() {
    let mut f = Fixture::new();
    f.entity("ash", "organization", "Ash Studio");
    f.memory("d", None, "Nora Chen's only employer is Ash Studio.");
    f.link("conflict", "mother:works_at", "sister", "ash", "d");
    let result = ask(&f, &f.reader, FEB, None);
    assert!(supported(&f, &result, &["b", "d"]));
    assert!(!supported(&f, &result, &["d"]));
}

#[test]
fn a_follow_up_rereads_the_claim_after_retraction() {
    let mut f = Fixture::new();
    f.correct();
    let previous = ask(&f, &f.reader, "2026-03-06T00:00:00Z", None);
    assert!(supported(&f, &previous, &["c"]));
    f.retract();
    let now = ask(&f, &f.reader, "2026-03-13T00:00:00Z", None);
    assert!(supported(&f, &now, &[]));
    assert!(!supported(&f, &previous, &[]));
    assert!(supported(&f, &ask(&f, &f.reader, JAN, Some(FEB)), &["b"]));
}

#[test]
fn historical_access_requires_current_evidence_and_history_permissions() {
    let mut f = Fixture::new();
    f.correct();
    let restricted = f.limited(&["b"], None);
    assert!(supported(&f, &ask(&f, &restricted, JAN, Some(FEB)), &[]));
    assert!(supported(&f, &ask(&f, &restricted, JAN, None), &["c"]));
    let shared = f.limited(&[], Some(&["a", "c"]));
    assert_eq!(
        resolve(
            &f.store,
            &shared,
            &f.nodes["speaker"],
            JAN,
            Some(FEB),
            32,
            &mut || {}
        ),
        Err(Stop::Memory("FORBIDDEN".into()))
    );
}

#[test]
fn hiding_the_first_source_while_reading_the_second_discards_both() {
    let f = Fixture::new();
    let mut pages = 0;
    let result = resolve(
        &f.store,
        &f.reader,
        &f.nodes["speaker"],
        FEB,
        None,
        32,
        &mut || {
            pages += 1;
            if pages == 2 {
                f.store
                    .set_keepsake(f.originals["a"]["id"].as_str().unwrap(), true)
                    .unwrap();
            }
        },
    );
    assert_eq!(pages, 2);
    assert_eq!(result, Err(Stop::Changed));
    let next = ask(&f, &f.reader, FEB, None);
    assert!(next.sister_sources.is_empty() && next.employers.is_empty());
}

#[test]
fn employment_follow_ups_score_full_support_and_false_positives_separately() {
    let mut f = Fixture::new();
    let mut turns = vec![
        (ask(&f, &f.reader, FEB, None), Some("b")),
        (ask(&f, &f.reader, JAN, Some("2026-01-31T23:59:59Z")), None),
        (ask(&f, &f.reader, JAN, Some(FEB)), Some("b")),
    ];
    f.correct();
    turns.push((ask(&f, &f.reader, JAN, None), Some("c")));
    turns.push((ask(&f, &f.reader, JAN, Some(FEB)), Some("b")));
    f.retract();
    turns.push((ask(&f, &f.reader, JAN, None), None));
    turns.push((
        ask(&f, &f.reader, JAN, Some("2026-03-06T00:00:00Z")),
        Some("c"),
    ));
    turns.push((ask(&f, &f.reader, "2026-03-13T00:00:00Z", None), None));

    let score = |turns: &[(Answer, Option<&str>)]| {
        let mut complete = 0;
        let mut false_answers = 0;
        let mut unsupported = 0;
        let mut emitted = 0;
        for (answer, source) in turns {
            let exact = supported(&f, answer, source.as_slice());
            complete += usize::from(source.is_some() && exact);
            false_answers += usize::from(source.is_none() && !answer.employers.is_empty());
            unsupported += answer.sister_sources.len()
                - usize::from(answer.sister_sources.contains(&expected(&f, "a")));
            unsupported += answer.employers.len()
                - usize::from(source.is_some_and(|k| answer.employers.contains(&expected(&f, k))));
            emitted += answer.sister_sources.len() + answer.employers.len();
        }
        (complete, false_answers, unsupported, emitted)
    };
    assert_eq!(turns.iter().filter(|(_, e)| e.is_some()).count(), 5);
    assert_eq!(score(&turns), (5, 0, 0, 13));
    turns[3].0.employers = turns[0].0.employers.clone();
    turns[7].0.employers = turns[0].0.employers.clone();
    assert_eq!(score(&turns), (4, 1, 2, 14));
}
