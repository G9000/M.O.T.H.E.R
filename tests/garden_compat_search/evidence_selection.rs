use super::*;

#[test]
fn a_full_window_of_time_only_leads_cannot_bury_the_fare() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "Tickets",
        "Milo paid 20 euros for the garden tour. We met at the office, walked across town, watched the birds near the old wooden bridge and followed the river all the way to the sea.",
    );
    for _ in 0..24 {
        write(
            &store,
            &auth,
            &template,
            "Tickets",
            "Milo went to pay for the garden tour at 10:30 am.",
        );
    }
    let page = found(
        &search,
        &store,
        &auth,
        "How much did Milo pay for the garden tour?",
        "hybrid",
    );
    assert_eq!(page["search"]["questionRanking"]["candidates"], 25);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]));
    assert_eq!(ids(&page)[0], id);
}

#[test]
fn a_single_specific_sentence_outranks_details_only_in_the_title() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let id = write(
        &store,
        &auth,
        &template,
        "Classes",
        "Milo paid 20 euros for the botanical garden tour. We met at the office, walked across town, watched the birds near the old wooden bridge and followed the river all the way to the sea.",
    );
    for _ in 0..5 {
        write(
            &store,
            &auth,
            &template,
            "Milo botanical garden tour",
            "Milo had to pay 34 euros for the tour.",
        );
    }
    let page = found(
        &search,
        &store,
        &auth,
        "How much did Milo pay for the botanical garden tour?",
        "hybrid",
    );
    assert_eq!(ids(&page)[0], id);
    assert_eq!(page["pagination"]["matchingRecords"], 6);
}

#[test]
fn direction_and_item_are_independent_requirements() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "Who lent the camera to Teresa?";
    for body in [
        "Teresa lent the camera to Jorge.",
        "Jorge borrowed the camera from Teresa.",
        "Jorge lent the camera to Marta. Teresa was there.",
        "Jorge lent the guitar to Teresa.",
        "Jorge lent the camera to Teresa. That was incorrect.",
        "Jorge did not lend the camera to Teresa.",
    ] {
        write(&store, &auth, &template, "Equipment", body);
    }
    let ask = || found(&search, &store, &auth, q, "hybrid");
    let before = ask();
    assert!(!ids(&before).is_empty());
    assert_eq!(before["search"]["answerEvidence"]["ids"], json!([]));
    let answer = write(
        &store,
        &auth,
        &template,
        "Equipment",
        "Teresa borrowed the camera from Simona.",
    );
    let page = ask();
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([answer]));
    assert_eq!(ids(&page)[0], answer);
    let conflicting = write(
        &store,
        &auth,
        &template,
        "Equipment",
        "Marco lent the camera to Teresa.",
    );
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([]));
    store.set_keepsake(&conflicting, true).unwrap();
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([answer]));
}

#[test]
fn the_requested_event_must_match_even_when_the_person_and_place_repeat() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let other = write(
        &store,
        &auth,
        &template,
        "Classes",
        "On Monday Mia teaches the design workshop in the east studio.",
    );
    let id = write(
        &store,
        &auth,
        &template,
        "Classes",
        "On Thursday Mia teaches the design workshop in the courtyard.",
    );
    let ask = |q| found(&search, &store, &auth, q, "hybrid");
    let page = ask("Where does Mia teach the design workshop on Thursday?");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([id]));
    assert!(ids(&page).contains(&other));
    store.set_keepsake(&id, true).unwrap();
    let absent = ask("Where does Mia teach the design workshop on Thursday?");
    assert_eq!(absent["search"]["answerEvidence"]["ids"], json!([]));
}

#[test]
fn a_matinee_cannot_establish_who_appeared_in_the_evening() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    write(
        &store,
        &auth,
        &template,
        "Music",
        "Miles played the piano at the Sunday matinee.",
    );
    let q = "Who played the piano on Sunday evening?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert!(!ids(&page).is_empty());
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "Music",
        "Sam played the piano on Sunday evening.",
    );
    assert_eq!(
        found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"],
        json!([id])
    );
}

#[test]
fn a_clock_is_not_a_price_and_a_price_is_not_a_clock() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    write(
        &store,
        &auth,
        &template,
        "Tour",
        "Milo paid for the tour at 10:30 am.",
    );
    let q = "How much did Milo pay for the tour?";
    let page = found(&search, &store, &auth, q, "hybrid");
    assert!(!ids(&page).is_empty());
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "Tour",
        "Milo paid 20 euros for the tour.",
    );
    assert_eq!(
        found(&search, &store, &auth, q, "hybrid")["search"]["answerEvidence"]["ids"],
        json!([id])
    );
}
