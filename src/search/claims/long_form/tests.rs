use super::{Claim, request};

fn citation<'a>(query: &str, title: &str, body: &'a str) -> Option<(&'static str, &'a str)> {
    match request(query)?.locate(title, body)? {
        Claim::Direct {
            start, end, kind, ..
        } => Some((kind, &body[start..end])),
        _ => None,
    }
}

#[test]
fn a_final_choice_preserves_original_bytes_and_rejected_options() {
    for (query, title, fact, kind) in [
        (
            "公寓厨房的地面最终选择了哪种瓷砖？",
            "Apartment remodel",
            "8 May: The architect inspected and confirmed that the kitchen floor will be tiled with blue ceramic squares.",
            "selected_material",
        ),
        (
            "Which tiles did they choose for the office wall?",
            "New office",
            "We chose ivory porcelain tiles for the office wall.",
            "selected_material",
        ),
        (
            "What color was the ship deck painted?",
            "Travaux du navire",
            "Choix final pour le pont: ni jaune ni blanc, mais du rouge foncé avec un filet noir.",
            "paint_colour",
        ),
        (
            "Which colour was selected for the door?",
            "Exterior",
            "The door was painted deep blue.",
            "paint_colour",
        ),
        (
            "지붕 수리비로 가구당 얼마를 내야 하나요?",
            "Acta",
            "Se aprobó una cuota de cuarenta y dos euros por hogar para reparar el tejado.",
            "charge_per_unit",
        ),
        (
            "How much must each person pay for the boiler repair?",
            "Vote",
            "We approved a charge of 44 dollars per person to repair the boiler.",
            "charge_per_unit",
        ),
    ] {
        let body = format!(
            "  Source: Édition 4\n🚲 A short note.\n\n  {fact} More notes.\n## Details\n- Source: journal"
        );
        assert_eq!(citation(query, title, &body), Some((kind, fact)), "{query}");
        assert!(citation(query, &format!("Draft {title}"), fact).is_none());
        for tail in [
            "Correction: this was mistaken.",
            "Actually we went with something else.",
            "The decision was revoked.",
            "That was incorrect.",
            fact,
        ] {
            assert!(
                citation(query, title, &format!("{fact} {tail}")).is_none(),
                "{tail}"
            );
        }
        assert!(citation(query, title, &format!("No decision.\n## Details\n{fact}")).is_none());
    }
}

#[test]
fn unrelated_rooms_proposals_and_separate_clues_do_not_prove_a_choice() {
    let query = "小屋卧室地板选了什么瓷砖？";
    for text in [
        "We chose pearl mosaics for the bathroom floor.",
        "The bedroom floor was measured. The tiles were blue.",
        "The bedroom floor will be laid with red ceramic tiles.",
        "We chose sample tiles for the bedroom floor.",
        "We never chose marble tiles for the bedroom floor.",
        "The bedroom floor was tiled with grey squares?",
        "The bedroom floor was tiled with grey squares. We chose red tiles for the bedroom floor.",
    ] {
        assert!(citation(query, "Holiday cottage", text).is_none(), "{text}");
    }
    let fact = "The bedroom floor was tiled with green mosaics.";
    assert!(citation(query, "Holiday cottage", fact).is_some());
    assert!(citation(query, "Apartment", fact).is_none());
    assert!(citation(query, "Cottage and apartment", fact).is_none());
    let later = format!("{fact} The painter checked the ceiling. It does not need another coat.");
    assert!(citation(query, "Holiday cottage", &later).is_some());
    assert!(
        citation(
            query,
            "Holiday cottage",
            &format!("{fact} That might be incorrect.")
        )
        .is_none()
    );
}

#[test]
fn paint_requires_a_concluded_decision_about_the_right_part() {
    let q = "What colour was the boat hull finally painted?";
    for text in [
        "La coque est saine. La porte a été peinte en bleu.",
        "La coque sera peinte en gris.",
        "Décision finale pour la coque: ni jaune ni rouge.",
        "Décision finale pour la coque: ni jaune ni rouge, mais peut-être du bleu.",
        "Décision finale pour la coque: rouge ou noir.",
        "La coque a été peinte en bleu. La coque a été peinte en blanc.",
    ] {
        assert!(citation(q, "Travaux du bateau", text).is_none(), "{text}");
    }
    assert!(citation(q, "Travaux du bateau", "La coque a été peinte en blanc.").is_some());
}

#[test]
fn a_budget_is_not_an_approved_charge_and_the_unit_must_match() {
    let q = "How much does each household have to pay for the elevator repairs?";
    for text in [
        "Se acordó una cuota de 120 euros por persona para reparar el ascensor.",
        "Se acordó una cuota de 120 euros por vivienda para reparar el tejado. El ascensor está roto.",
        "Se acordó una cuota de 120 euros por vivienda para limpiar el ascensor.",
        "Se propuso una cuota de 120 euros por vivienda para reparar el ascensor.",
        "No se aprobó una cuota de 120 euros por vivienda para reparar el ascensor.",
        "Se acordó una cuota de varios euros por vivienda para reparar el ascensor.",
        "Se acordó una cuota de 120 euros para reparar el ascensor.",
        "Se acordó una cuota de 120 euros por vivienda para reparar el ascensor, si hay dinero.",
    ] {
        assert!(citation(q, "Acta", text).is_none(), "{text}");
    }
    let fact = "Se acordó una cuota de 30 euros por vivienda para reparar el ascensor.";
    assert!(citation(q, "Acta", fact).is_some());
    assert!(
        citation(
            "¿Cuánto debe pagar cada vivienda por reparar el ascensor?",
            "Acta",
            fact
        )
        .is_some()
    );
}

#[test]
fn unsupported_question_details_are_not_dropped() {
    for q in [
        "Who painted the deck?",
        "What color was the boat hull originally painted?",
        "What tiles were chosen for Ruth's kitchen floor?",
        "公寓厨房的地板可能选了什么瓷砖？",
        "How much did each owner pay for the roof repair?",
        "What is the total repair budget?",
    ] {
        assert!(request(q).is_none(), "{q}");
    }
}
