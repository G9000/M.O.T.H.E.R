//! MOT-48 design probe. Borrow observations for this read only, with explicit synthetic
//! speaker IDs. No grouping key or derived output goes into a Garden table.
use super::{Citation, FEB, Fixture, GENERATION, JAN, Relation, Stop, WORKSPACE, ask, question};
use mother::garden::contracts::GardenErrorCode;
use serde_json::{Value, json};

#[derive(Debug)]
struct Observation<'a> {
    speaker: Option<&'a str>,
    source: &'a Citation,
}

fn groups<'a>(rows: Vec<Observation<'a>>) -> Vec<Vec<Observation<'a>>> {
    let mut groups: Vec<Vec<Observation<'a>>> = vec![];
    for row in rows {
        let c = row.source;
        let target = groups.iter_mut().find(|g| {
            let first = &g[0];
            let a = first.source;
            row.speaker.is_some()
                && first.speaker == row.speaker
                && (a.subject.as_str(), a.predicate.as_str(), a.object.as_str())
                    == (c.subject.as_str(), c.predicate.as_str(), c.object.as_str())
                && a.valid_time == c.valid_time
                && a.passage == c.passage
        });
        match target {
            Some(group) => group.push(row),
            None => groups.push(vec![row]),
        }
    }
    groups
}

fn canonical(f: &Fixture) -> Value {
    let memory = f
        .originals
        .values()
        .map(|r| {
            let history = f
                .store
                .v1_call(
                    &f.reader,
                    "mother_get_record_history",
                    json!({"id":r["id"]}),
                )
                .unwrap();
            let full = f
                .store
                .v1_call(
                    &f.reader,
                    "mother_get_record_history",
                    json!({"id":r["id"],"revision":r["revision"]}),
                )
                .unwrap();
            json!([history, full])
        })
        .collect::<Vec<_>>();
    let graph = f.nodes.values().map(|reference| f.store.get(&f.reader,&serde_json::from_value(json!({
        "workspaceId":WORKSPACE, "generation":GENERATION, "version":2, "requiredExtensions":{}, "reference":reference
    })).unwrap()).unwrap()).collect::<Vec<_>>();
    let recall = f
        .store
        .v1_call(&f.reader, "mother_recall_memories", json!({"limit":10}))
        .unwrap();
    json!({"memory":memory,"graph":graph,"recall":recall})
}

#[test]
fn repeated_observations_keep_each_original_speaker_uncertainty_and_dissent() {
    let mut f = Fixture::new();
    f.memory("second", None, "Nora Chen's only employer is Maple Studio.");
    let mut items = f.link_items("other", "mother:works_at", "sister", "maple", "second");
    items[1]["draft"]["confidence"] = json!({"score":0.62,"basis":"source"});
    f.commit(items, false);
    f.entity("ash", "organization", "Ash Studio");
    f.memory("d", None, "Nora Chen's only employer is Ash Studio.");
    f.link("conflict", "mother:works_at", "sister", "ash", "d");
    let before = canonical(&f);
    let answer = ask(&f, &f.reader, FEB, None);
    assert_eq!(answer.employers.len(), 3);
    let source = |key: &str| {
        answer
            .employers
            .iter()
            .find(|c| c.evidence.0 == f.nodes[key].id)
            .unwrap()
    };
    let first = source("b");
    let mut unrelated = first.clone();
    unrelated.subject = "different-ID-same-display-name".into();
    let mut later = first.clone();
    later.valid_time.valid_from = Some("2026-02-01T00:00:00Z".into());
    let displayed = groups(vec![
        Observation {
            speaker: Some("one"),
            source: first,
        },
        Observation {
            speaker: Some("one"),
            source: source("second"),
        },
        Observation {
            speaker: Some("two"),
            source: first,
        },
        Observation {
            speaker: Some("one"),
            source: source("d"),
        },
        Observation {
            speaker: Some("one"),
            source: &unrelated,
        },
        Observation {
            speaker: Some("one"),
            source: &later,
        },
        Observation {
            speaker: None,
            source: first,
        },
        Observation {
            speaker: None,
            source: first,
        },
    ]);
    assert_eq!(
        displayed.iter().map(Vec::len).collect::<Vec<_>>(),
        [2, 1, 1, 1, 1, 1, 1]
    );
    let repeated = &displayed[0];
    assert_ne!(repeated[0].source.original, repeated[1].source.original);
    assert_eq!(repeated[0].source.confidence, None);
    assert_eq!(repeated[1].source.confidence.as_ref().unwrap().score, 0.62);
    assert_eq!(displayed[2][0].source.label, "Ash Studio");
    drop(displayed);
    assert_eq!(canonical(&f), before);
    assert_eq!(ask(&f, &f.reader, FEB, None), answer);
}

#[test]
fn rollback_after_a_correction_preserves_the_edit_and_cannot_restore_revoked_access() {
    let mut f = Fixture::new();
    let old = ask(&f, &f.reader, FEB, None);
    let view = groups(vec![Observation {
        speaker: Some("one"),
        source: &old.employers[0],
    }]);
    assert_eq!(view[0][0].source.label, "Maple Studio");
    f.correct();
    let edited = canonical(&f);
    drop(view);
    let current = ask(&f, &f.reader, JAN, None);
    assert_eq!(current.employers[0].label, "Elm Studio");
    assert_eq!(ask(&f, &f.reader, JAN, Some(FEB)).employers, old.employers);
    assert_eq!(canonical(&f), edited);
    let view = groups(vec![Observation {
        speaker: Some("one"),
        source: &current.employers[0],
    }]);
    f.retract();
    drop(view);
    assert!(ask(&f, &f.reader, JAN, None).employers.is_empty());
    f.store.revoke("reader").unwrap();
    let query = question(&f, &[Relation::Personal("sister"), Relation::WorksAt]);
    assert_eq!(
        f.store.linked_recall(&f.reader, &query),
        Err(Stop::Graph(GardenErrorCode::Unauthorized))
    );
}
