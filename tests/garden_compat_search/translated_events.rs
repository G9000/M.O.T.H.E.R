use super::*;

#[test]
fn a_translated_event_links_the_action_to_its_actor_and_detail() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    let ask = |question| found(&search, &store, &auth, question, "hybrid");
    let query = "Where did Yasmin put her violin?";
    for story in [
        "Yasmin compró un violín. Leo guardó el violín en el armario.",
        "Yasmin guardó la guitarra en el armario. El violín estaba roto.",
        "Yasmin guardó el violín.",
        "Yasmin no guardó el violín en el armario.",
        "Yasmin guardó el violín en el armario. That was incorrect.",
        "Yasmin guardó el violín de Pablo en casa.",
    ] {
        write(&store, &auth, &template, "Una nota", story);
    }
    assert_eq!(ask(query)["search"]["answerEvidence"]["ids"], json!([]));
    let story = "Música. Yasmin guardó su violín en el estuche azul.";
    let good = write(&store, &auth, &template, "Una nota", story);
    let page = ask(query);
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([good]));
    let span = &page["records"][0]["recallReason"]["corroboration"];
    assert_eq!(span["startByte"], story.find("Yasmin").unwrap());
    assert_eq!(span["endByte"], story.len());
    let other = write(
        &store,
        &auth,
        &template,
        "Una nota",
        "Yasmin a rangé son violon dans la cave.",
    );
    assert_eq!(ask(query)["search"]["answerEvidence"]["ids"], json!([]));
    store.set_keepsake(&other, true).unwrap();
    assert_eq!(ask(query)["search"]["answerEvidence"]["ids"], json!([good]));
}

#[test]
fn a_translated_schedule_needs_the_right_event_and_a_day() {
    let (dir, store, auth, template) = fixture();
    let search = NativeSearch::new(dir.path().join("absent"));
    for story in [
        "Le groupe de Marta répète le mardi.",
        "La chorale de Marta répète au collège.",
        "La chorale de Marta joue le samedi.",
        "La chorale de Martina répète le lundi.",
    ] {
        write(&store, &auth, &template, "Planning", story);
    }
    let query = "Which day does Marta's choir rehearse?";
    let good = write(
        &store,
        &auth,
        &template,
        "Planning",
        "La chorale de Marta répète le vendredi.",
    );
    let page = found(&search, &store, &auth, query, "hybrid");
    assert_eq!(page["search"]["answerEvidence"]["ids"], json!([good]));
}
