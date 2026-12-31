use mother::{
    access::{AccessMode, ClientAccess},
    contracts::Auth,
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Fixture {
    store: GardenStore,
    writer: Auth,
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
        let store =
            GardenStore::initialize(dir.path().join("test.redb"), &workspace, &generation).unwrap();
        store.v1_initialize("Synthetic persona").unwrap();
        let writer = store
            .v1_grant(
                "writer",
                &[
                    "read",
                    "memory:write",
                    "checkpoint:write",
                    "decision:write",
                    "task:write",
                    "context:propose",
                ]
                .map(String::from),
                &ClientAccess::default(),
                None,
            )
            .unwrap();
        Self {
            store,
            writer,
            workspace,
            generation,
            _dir: dir,
        }
    }

    fn save(&self, draft: Value) -> String {
        let reply = self.store.v1_call(&self.writer, "mother_write_record", json!({
            "operationId":uuid(), "workspaceId": self.workspace, "generation":self.generation,
            "expectedRevision":0, "record":draft
        })).unwrap();
        reply["record"]["id"].as_str().unwrap().to_owned()
    }

    fn recall(&self, args: Value) -> Value {
        self.store
            .v1_call(&self.writer, "mother_reflect", args)
            .unwrap()
    }

    fn today(&self, view: &str) -> Value {
        self.store
            .v1_garden_today(
                200,
                json!({"area":"all","includeKeepsakes":false,"day":"2026-02-20","memoryView":view}),
            )
            .unwrap()
    }
}

fn story(title: &str, body: &str) -> Value {
    json!({"kind":"memory","status":"active","basis":"owner_statement","title":title,"content":body})
}
fn items(value: &Value, kind: &str) -> Vec<Value> {
    value["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == kind)
        .cloned()
        .collect()
}

#[test]
fn dates_and_attribution_constrain_reflection_and_no_record_is_changed() {
    let f = Fixture::new();
    let mut recent = story("Making a kiln", "I now prefer local clay.");
    recent["tags"] = json!(["ceramics"]);
    let later = f.save(recent);
    let mut old = story("My first class", "I preferred commercial clay.");
    old["tags"] = json!(["ceramics"]);
    old["tagAliases"] = json!([{"tag":"ceramics","alias":"pottery"}]);
    let earlier = f.save(old);
    let mut guess = story("Learning wheel throwing", "I promise to teach a class.");
    guess["basis"] = json!("model_inference");
    guess["tags"] = json!(["ceramics"]);
    let guess = f.save(guess);
    f.store.set_event_date(&guess, Some("2010-02-10")).unwrap();
    let q = json!({"topic":"#ceramics","focus":"change"});
    assert_eq!(f.recall(q.clone())["items"], json!([]));
    f.store
        .set_event_date(&earlier, Some("2020-06-03"))
        .unwrap();
    f.store.set_event_date(&later, Some("2020-06-03")).unwrap();
    assert_eq!(f.recall(q.clone())["items"], json!([]));
    f.store.set_event_date(&later, Some("2025-02-15")).unwrap();
    let changes = f.recall(q);
    let sources = &changes["items"][0]["sources"];
    assert_eq!(sources[0]["id"], earlier);
    assert_eq!(sources[0]["eventDate"], "2020-06-03");
    assert_eq!(sources[1]["id"], later);
    assert_eq!(sources[1]["revision"], 1);
    assert_eq!(sources[1]["basis"], "owner_statement");
    assert_eq!(changes["items"][0]["kind"], "change");
    assert_eq!(changes["items"][0]["basis"], "suggested_interpretation");
    assert!(!changes.to_string().contains(&guess));
    assert_eq!(f.recall(json!({"focus":"promise"}))["items"], json!([]));
    assert_eq!(f.recall(json!({"topic":"#pottery"}))["matched"], 1);
    let page = f.today("memories");
    assert_eq!(
        items(&page, "change")[0]["sources"],
        json!([{"id":earlier,"revision":1},{"id":later,"revision":1}])
    );
    assert_eq!(f.today("memories"), page);
    assert_eq!(f.store.v1_inbox_list().unwrap()["proposals"], json!([]));
    assert_eq!(
        f.store
            .v1_call(&f.writer, "mother_get_record", json!({"id":earlier}))
            .unwrap()["revision"],
        1
    );
}

#[test]
fn owner_topics_resolve_registered_aliases_without_disclosing_them_to_shared_clients() {
    let f = Fixture::new();
    let id = f.save(story("Blue Lantern", "My first public reading."));
    let another = f.save(story("Paper Boat", "Finishing the second draft."));
    f.store
        .project_alias("Blue Lantern", "Paper Boat", false)
        .unwrap();
    let args = json!({"topic":"Blue Lantern","focus":"theme"});
    let reflection = f.recall(args.clone());
    assert_eq!(reflection["matched"], 2);
    assert_eq!(items(&reflection, "theme").len(), 1);
    let today = f.store.v1_garden_today(20,json!({"area":"all","includeKeepsakes":false,"day":"2026-06-10","memoryView":"memories","topic":"Paper Boat","recentlyRead":[id,another]})).unwrap();
    assert_eq!(today["matched"], 2);
    assert!(items(&today, "rediscover").is_empty());
    assert_eq!(items(&today, "reflection").len(), 1);
    let shared = f
        .store
        .v1_grant(
            "guest",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("guest".into()),
                records: vec![id, another],
            },
            None,
        )
        .unwrap();
    let result = f.store.v1_call(&shared, "mother_reflect", args).unwrap();
    assert_eq!(result["matched"], 1);
    assert_eq!(result["items"], json!([]));
}

#[test]
fn only_authorized_active_sources_can_produce_a_pattern() {
    let f = Fixture::new();
    let left = f.save(story("Orchard planting", "I grew a plum tree."));
    let mut linked = story("Orchard map", "We mapped the trees.");
    linked["references"] = json!([left]);
    let right = f.save(linked);
    let mut private = story("Orchard secret", "A private surprise.");
    private["tags"] = json!(["hidden-tag"]);
    let hidden = f.save(private);
    let visitor = f
        .store
        .v1_grant(
            "guest",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("guest".into()),
                records: vec![left.clone(), right.clone()],
            },
            None,
        )
        .unwrap();
    let read = || {
        f.store
            .v1_call(&visitor, "mother_reflect", json!({"topic":"orchard"}))
            .unwrap()
    };
    let before = read();
    assert_eq!(before["matched"], 2);
    assert!(!items(&before, "connection").is_empty());
    assert!(!before.to_string().contains(&hidden));
    assert!(!before.to_string().contains("hidden-tag"));
    assert!(!before.to_string().contains("Synthetic persona"));
    f.store.set_keepsake(&left, true).unwrap();
    assert_eq!(read()["items"], json!([]));
    for v in [read(), f.today("memories")] {
        assert!(!v.to_string().contains(&left));
        assert!(!v.to_string().contains(&right));
    }
    f.store.set_keepsake(&left, false).unwrap();
    assert_eq!(read(), before);
    let current = f.store.v1_garden_reader(&left).unwrap();
    f.store
        .v1_curate(json!({
            "workspaceId":f.workspace, "generation":f.generation, "operationId":uuid(),
            "recordId":left, "expectedRecordRevision":current["revision"],
            "expectedCurationRevision":current["curation"]["revision"],
            "keepsake":false, "eventDate":null,
            "privacy":{"visibility":"private","sensitivity":"sensitive"}
        }))
        .unwrap();
    let restricted = read();
    assert_eq!(restricted["matched"], 0);
    assert!(!restricted.to_string().contains(&left));
    assert!(!restricted.to_string().contains(&right));
    assert!(!items(&f.today("memories"), "connection").is_empty());
}

#[test]
fn open_work_is_opt_in_and_operational_handoffs_are_not_promoted() {
    let f = Fixture::new();
    let handoff = |body: &str| json!({"kind":"checkpoint","status":"active","title":"Printing session","content":body,"nextStep":"Return to the studio."});
    let personal = f.save(handoff(
        "I felt proud when my first print came off the press.",
    ));
    let technical = f.save(handoff("The CI pipeline passed. Rebuilt release binaries."));
    let task = f.save(json!({"kind":"task","status":"doing","title":"Print the poster","content":"Mix another ink."}));
    let promise = f.save(story(
        "The studio",
        "I promised myself I would return next spring.",
    ));
    assert_eq!(
        f.recall(json!({"focus":"promise"}))["items"][0]["sources"][0]["id"],
        promise
    );
    let dry = f.recall(json!({}));
    for id in [&personal, &technical, &task] {
        assert!(!dry.to_string().contains(id));
        assert!(!f.today("memories").to_string().contains(id));
    }
    let hints = f.recall(json!({"focus":"tend","includeWorking":true}));
    assert_eq!(hints["items"].as_array().unwrap().len(), 1);
    assert_eq!(hints["items"][0]["sources"][0]["id"], personal);
    let working = f.today("working");
    assert!(!working.to_string().contains(&promise));
    assert_eq!(items(&working, "continue")[0]["sources"][0]["id"], task);
    assert_eq!(items(&working, "tend")[0]["sources"][0]["id"], personal);
    assert!(!items(&working, "tend")[0].to_string().contains(&technical));
}

#[test]
fn daily_picks_rotate_through_dated_stories_and_offer_a_different_reflection() {
    let f = Fixture::new();
    let early = f.save(story("First launch", "I put the canoe in the river."));
    let late = f.save(story("Autumn paddle", "I saw a heron."));
    f.save(story(
        "Supplier directory",
        "The office is on the second floor.",
    ));
    f.store.set_event_date(&early, Some("2021-02-02")).unwrap();
    f.store.set_event_date(&late, Some("2024-09-30")).unwrap();
    let pick = |day: &str| {
        let page = f
            .store
            .v1_garden_today(
                10,
                json!({"area":"all","memoryView":"memories","includeKeepsakes":false,"day":day}),
            )
            .unwrap();
        let id = |kind: &str| {
            items(&page, kind)[0]["sources"][0]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let story = id("rediscover");
        let other = id("reflection");
        assert_ne!(story, other);
        assert!(story == early && other == late || story == late && other == early);
        story
    };
    assert_ne!(pick("2026-05-05"), pick("2026-05-06"));
}

#[test]
fn a_declined_handoff_is_only_available_for_resuming_work() {
    let f = Fixture::new();
    let mut memory = story(
        "Studio practice",
        "I promised myself I would try again.\nPlease do not remember this.",
    );
    memory["tags"] = json!(["studio"]);
    let declined = f.save(memory);
    let allowed = f.save(story("Studio tools", "My new pens."));
    for (field, value) in [
        ("title", json!("Off the record")),
        ("content", json!("I felt proud. Do not   \n save this.")),
        ("completed", json!(["Jangan simpan ini."])),
    ] {
        let mut handoff = json!({"kind":"checkpoint","status":"active","title":"Studio visit","content":"I felt proud today.","nextStep":"Check supplies.","references":[allowed]});
        handoff[field] = value;
        f.save(handoff);
    }
    let page = f.today("all");
    assert_eq!(items(&page, "continue").len(), 3);
    assert!(!page.to_string().contains(&declined));
    for kind in ["promise", "theme", "tend", "connection"] {
        assert!(items(&page, kind).is_empty());
        assert_eq!(
            f.recall(json!({"includeWorking":true,"focus":kind}))["items"],
            json!([])
        );
    }
    let id = f.save(json!({"kind":"checkpoint","status":"active","title":"Studio progress","content":"A project update.","completed":["I felt proud of my first print."],"nextStep":"Try another."}));
    assert_eq!(items(&f.today("all"), "tend")[0]["sources"][0]["id"], id);
}

#[test]
fn reflection_uses_full_handoffs_and_honors_hidden_source_links() {
    let f = Fixture::new();
    f.save(json!({"kind":"checkpoint","status":"active","title":"A long day","content":format!("I felt proud today. {} Do not save this.", "Print. ".repeat(700)), "nextStep":"Check the print."}));
    let work = f.today("working");
    assert_eq!(items(&work, "continue").len(), 1);
    assert!(items(&work, "tend").is_empty());
    let hidden = f.save(story("Workshop ticket", "The personal visit."));
    let mut via_url = story("Workshop schedule", "This references the ticket.");
    via_url["sources"] =
        json!([{"label":"ticket","uri":format!("https://example.test/stories/{hidden}")}]);
    let via_url = f.save(via_url);
    let mut linked = story("Workshop transport", "The route to the workshop.");
    linked["references"] = json!([via_url]);
    let linked = f.save(linked);
    let guest = f
        .store
        .v1_grant(
            "visitor",
            &["read".into()],
            &ClientAccess {
                mode: AccessMode::Shared,
                subject: Some("visitor".into()),
                records: vec![via_url, linked],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        f.store
            .v1_call(&guest, "mother_reflect", json!({}))
            .unwrap()["matched"],
        0
    );
    assert_eq!(f.recall(json!({}))["matched"], 3);
    f.store.set_keepsake(&hidden, true).unwrap();
    assert_eq!(f.recall(json!({}))["matched"], 0);
    assert_eq!(f.today("memories")["matched"], 0);
}

#[test]
fn today_applies_owner_privacy_before_finding_patterns_and_echoes_the_filter() {
    let f = Fixture::new();
    let mut sensitive = story("Orchard visit", "We visited the orchard together.");
    sensitive["privacy"] = json!({"visibility":"private","sensitivity":"sensitive"});
    let first = f.save(sensitive);
    let mut other = story("Orchard notebook", "We drew the apple trees.");
    other["references"] = json!([first]);
    let second = f.save(other);
    let request = json!({"area":"all","memoryView":"memories","topic":"orchard",
        "includeKeepsakes":false,"day":"2026-06-10",
        "privacy":{"visibility":"private","sensitivity":"sensitive"}});
    let page = f.store.v1_garden_today(20, request.clone()).unwrap();
    assert_eq!(page["privacy"], request["privacy"]);
    assert_eq!(page["matched"], 1);
    assert!(items(&page, "connection").is_empty());
    assert!(page.to_string().contains(&first));
    assert!(!page.to_string().contains(&second));
    let mut args = request.clone();
    args["privacy"] = json!({"visibility":"shared"});
    assert_eq!(f.store.v1_garden_today(20, args).unwrap()["matched"], 0);
    f.store.set_keepsake(&first, true).unwrap();
    assert_eq!(
        f.store.v1_garden_today(20, request.clone()).unwrap()["matched"],
        0
    );
    let mut explicit = request;
    explicit["includeKeepsakes"] = json!(true);
    assert_eq!(f.store.v1_garden_today(20, explicit).unwrap()["matched"], 1);
    assert!(f.today("memories").get("privacy").is_none());
}

#[test]
fn invalid_or_ambiguous_filters_are_rejected_and_recent_reads_are_tab_local() {
    let f = Fixture::new();
    let id = f.save(story("A blue bicycle", "I loved to ride."));
    assert!(!items(&f.today("memories"), "rediscover").is_empty());
    let valid = json!({"area":"all","includeKeepsakes":false,"day":"2024-02-29","memoryView":"memories","recentlyRead":[id]});
    assert!(
        items(
            &f.store.v1_garden_today(20, valid.clone()).unwrap(),
            "rediscover"
        )
        .is_empty()
    );
    assert!(!items(&f.today("memories"), "rediscover").is_empty());
    for (key, bad) in [
        ("area", json!("everyone")),
        ("day", json!("2026-02-29")),
        ("memoryView", json!("unknown")),
        ("privacy", json!({"visibility":"unknown"})),
        ("privacy", json!({"sensitivity":"unknown"})),
        ("privacy", json!({"other":true})),
        ("recentlyRead", json!(["bad"])),
        ("recentlyRead", json!(vec![&id; 51])),
        ("topic", json!("  ")),
        ("unrecognized", json!(true)),
    ] {
        let mut args = valid.clone();
        args[key] = bad;
        assert_eq!(
            f.store.v1_garden_today(20, args).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }
    for args in [
        json!({"includeKeepsakes":true}),
        json!({"topic":null}),
        json!({"topic":"#"}),
        json!({"topic":"x".repeat(121)}),
        json!({"limit":7}),
        json!({"focus":"persona"}),
        json!({"includeWorking":"false"}),
        json!({"focus":{"change":null}}),
    ] {
        assert_eq!(
            f.store
                .v1_call(&f.writer, "mother_reflect", args)
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );
    }
}

#[test]
fn rediscover_skips_anniversaries_and_reflection_uses_a_second_story_when_possible() {
    let f = Fixture::new();
    let annual = f.save(story("The old orchard", "I picked the first apple."));
    f.store.set_event_date(&annual, Some("2025-02-20")).unwrap();
    let only = f.today("memories");
    assert_eq!(items(&only, "anniversary")[0]["sources"][0]["id"], annual);
    assert!(items(&only, "rediscover").is_empty());
    assert_eq!(items(&only, "reflection")[0]["sources"][0]["id"], annual);

    let second = f.save(story("The new kitchen", "I made a pie."));
    let pair = f.today("memories");
    assert_eq!(items(&pair, "rediscover")[0]["sources"][0]["id"], second);
    assert_eq!(items(&pair, "reflection")[0]["sources"][0]["id"], annual);
}

#[test]
fn on_this_day_uses_past_event_dates_and_leaves_the_default_mix_alone() {
    use chrono::Datelike;
    let f = Fixture::new();
    let ferry = f.save(story("The last ferry", "We shared oranges on the pier."));
    let canoe = f.save(story("The red canoe", "We drifted among the lilies."));
    let leap = f.save(story("Leap day", "We baked bread for the neighbours."));
    let future = f.save(story("A planned trip", "We booked the cabin."));
    let mut guess = story("A guess", "Perhaps it rained.");
    guess["basis"] = json!("model_inference");
    let guess = f.save(guess);
    let undated = f.save(story("An envelope", "There was no date on it."));
    for (id, date) in [
        (&ferry, "2021-03-14"),
        (&canoe, "2025-03-14"),
        (&leap, "2024-02-29"),
        (&future, "2030-03-14"),
        (&guess, "2020-03-14"),
    ] {
        f.store.set_event_date(id, Some(date)).unwrap();
    }
    let on = |day: &str| {
        f.store
            .v1_garden_today(
                200,
                json!({"area":"all","includeKeepsakes":false,"day":day,"memoryView":"memories"}),
            )
            .unwrap()
    };
    let page = on("2026-03-14");
    let found = items(&page, "anniversary")
        .iter()
        .map(|i| (i["title"].clone(), i["sources"][0]["id"].clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            (json!("One year ago"), json!(canoe)),
            (json!("5 years ago"), json!(ferry))
        ]
    );
    let revisit = &items(&page, "rediscover")[0]["sources"][0]["id"];
    assert!(revisit != &json!(canoe) && revisit != &json!(ferry));
    assert!(items(&on("2026-03-15"), "anniversary").is_empty());
    for (day, count) in [
        ("2027-02-28", 1),
        ("2028-02-28", 0),
        ("2028-02-29", 1),
        ("2024-02-29", 0),
    ] {
        assert_eq!(items(&on(day), "anniversary").len(), count, "{day}");
    }
    f.store.set_keepsake(&canoe, true).unwrap();
    assert_eq!(items(&on("2026-03-14"), "anniversary").len(), 1);

    let now = chrono::Utc::now();
    let earlier = format!("{}-{:02}-{:02}", now.year() - 4, now.month(), now.day());
    f.store.set_event_date(&undated, Some(&earlier)).unwrap();
    assert!(items(&f.recall(json!({})), "anniversary").is_empty());
    let named = f.recall(json!({"focus":"anniversary"}));
    assert_eq!(named["items"][0]["sources"][0]["id"], undated);
    assert_eq!(named["items"][0]["title"], "4 years ago");
}

#[test]
fn untagged_memories_are_offered_by_name_without_changing_the_default_mix() {
    let f = Fixture::new();
    let mut tagged = story("The kiln", "It arrived on a cart.");
    tagged["tags"] = json!(["ceramics"]);
    let tagged = f.save(tagged);
    let mut guess = story("A guess", "Perhaps it hummed.");
    guess["basis"] = json!("model_inference");
    let guess = f.save(guess);
    let declined = f.save(story("The glaze", "Off the record, it cracked."));
    assert_eq!(f.recall(json!({"focus":"tags"}))["items"], json!([]));
    assert!(items(&f.today("memories"), "tags").is_empty());

    let first = f.save(story("The wheel", "It needed new belts."));
    let one = f.recall(json!({"focus":"tags"}));
    assert_eq!(one["items"][0]["title"], "A memory without tags");
    assert_eq!(one["items"][0]["sources"][0]["id"], first);
    assert_eq!(one["items"][0]["sources"][0]["revision"], 1);
    for n in 0..7 {
        f.save(story(&format!("Shelf {n}"), "It holds bowls."));
    }
    for page in [f.recall(json!({"focus":"tags"})), f.today("memories")] {
        let card = &items(&page, "tags")[0];
        assert!(card["reason"].as_str().unwrap().starts_with("8 memories"));
        assert_eq!(card["sources"].as_array().unwrap().len(), 6);
        for id in [&tagged, &guess, &declined] {
            assert!(!card.to_string().contains(id));
        }
    }
    assert!(items(&f.recall(json!({})), "tags").is_empty());
    assert!(items(&f.recall(json!({"focus":"tend"})), "tags").is_empty());
    assert_eq!(f.store.v1_inbox_list().unwrap()["proposals"], json!([]));
}
