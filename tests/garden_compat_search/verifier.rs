use super::*;

#[test]
fn a_possible_trip_mismatch_is_visible_without_changing_suggestions() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let query = "Which stop does Bea use for the return shuttle from the lakeside market?";
    let lookup = || found(&search, &store, &auth, query, "hybrid");
    let outbound = write(
        &store,
        &auth,
        &template,
        "Timetable",
        "Bea uses the Pine Street stop for the outbound shuttle to the lakeside market.",
    );
    let back = write(
        &store,
        &auth,
        &template,
        "Timetable",
        "Bea uses the Park Lane stop for the return shuttle from the lakeside market.",
    );
    let page = lookup();
    assert_eq!(evidence(&page), &json!([back, outbound]));
    assert!(page["records"][0]["recallReason"]["caution"].is_null());
    assert_eq!(
        page["records"][1]["recallReason"]["caution"],
        "different_direction"
    );
    store.set_keepsake(&back, true).unwrap();
    let weak = lookup();
    assert_eq!(evidence(&weak), &json!([outbound]));
    assert_eq!(
        weak["records"][0]["recallReason"]["caution"],
        "different_direction"
    );
    assert!(weak["records"][0].get("leadOnly").is_none());
}

#[test]
fn a_receipt_date_and_elapsed_time_do_not_establish_an_amount() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let query = "How much did the courtyard concert raise?";
    let ask = || found(&search, &store, &auth, query, "hybrid");
    let weak = write(
        &store,
        &auth,
        &template,
        "The courtyard concert",
        "The courtyard concert lasted 80 minutes on 2026-08-20.",
    );
    let page = ask();
    assert_eq!(evidence(&page), &json!([weak]));
    assert_eq!(
        page["records"][0]["recallReason"]["caution"],
        "missing_amount"
    );
    let id = write(
        &store,
        &auth,
        &template,
        "The courtyard concert",
        "The courtyard concert raised £98 on 2026-08-20.",
    );
    let page = ask();
    let receipt = page["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap();
    assert!(evidence(&page).as_array().unwrap().contains(&receipt["id"]));
    assert!(receipt["recallReason"]["caution"].is_null());
}

#[test]
fn a_quantity_in_the_right_story_does_not_set_the_price() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let query = "How much does Mabel charge for guest parking?";
    let other = write(
        &store,
        &auth,
        &template,
        "Parking",
        "Mabel reserved two spaces for guest parking.",
    );
    let good = write(
        &store,
        &auth,
        &template,
        "Parking",
        "Mabel charges 12 euros for guest parking.",
    );
    let page = found(&search, &store, &auth, query, "hybrid");
    assert!(ids(&page).contains(&other));
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([good]));
    store.set_keepsake(&good, true).unwrap();
    assert_eq!(
        found(&search, &store, &auth, query, "hybrid")["search"]["answerEvidence"]["ids"],
        json!([])
    );
}

#[test]
fn a_payment_needs_the_right_person_object_and_amount_in_one_passage() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "How much did Amira pay for the bicycle?";
    let ask = || found(&search, &store, &auth, q, "hybrid");
    for body in [
        "Amira picked up the bicycle. Pieter paid 90 euros for the bicycle.",
        "Amira paid 30 euros for a bag. The bicycle was outside.",
        "Amira took the bicycle to shop number 27.",
        "Amira paid for the bicycle at 9 am.",
        "Amira planned to pay 85 euros for the bicycle.",
        "Amira paid 60 euros for the bicycle. That was wrong.",
    ] {
        write(&store, &auth, &template, "Receipt", body);
    }
    let before = ask();
    assert!(!ids(&before).is_empty());
    assert_eq!(before["search"]["answerEvidence"]["ids"], json!([]));
    let body = "¡Listo! Amira pagó 75 euros por la bicicleta.";
    let good = write(&store, &auth, &template, "Receipt", body);
    let page = ask();
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([good]));
    let cite = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(cite["startByte"], body.find("Amira").unwrap());
    assert_eq!(cite["endByte"], body.len());
    let other = write(
        &store,
        &auth,
        &template,
        "Receipt",
        "Amira paid £43 for the bike.",
    );
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([]));
    store.set_keepsake(&other, true).unwrap();
    assert_eq!(ask()["search"]["answerEvidence"]["ids"], json!([good]));
}

#[test]
fn the_colour_belongs_to_the_named_object() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let q = "What colour is Paula's umbrella?";
    write(
        &store,
        &auth,
        &template,
        "Rain",
        "Paula's umbrella is here. Her coat is red.",
    );
    write(
        &store,
        &auth,
        &template,
        "Rain",
        "Paula's umbrella is blue? I am unsure.",
    );
    let good = write(
        &store,
        &auth,
        &template,
        "Rain",
        "El paraguas de Paula es verde.",
    );
    let page = found(&search, &store, &auth, q, "hybrid");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([good]));
    assert_eq!(
        page["records"][0]["recallReason"]["corroboration"]["source"],
        "content"
    );
}

#[test]
fn a_clock_a_count_and_a_duration_need_different_evidence() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let note = "Anouk a organisé la projection à 14:30 pour 32 personnes.";
    write(&store, &auth, &template, "Cinéma", note);
    let ask = |q| found(&search, &store, &auth, q, "hybrid");
    let q = "Combien de temps a duré la projection organisée par Anouk ?";
    assert_eq!(ask(q)["search"]["answerEvidence"]["ids"], json!([]));
    let id = write(
        &store,
        &auth,
        &template,
        "Cinéma",
        "La projection organisée par Anouk a duré 52 minutes.",
    );
    assert_eq!(ask(q)["search"]["answerEvidence"]["ids"], json!([id]));
}
