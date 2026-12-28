//! Collect one fact in a narrative. A reference needs an introduction in
//! the immediately preceding sentence. The quotation includes both.
use super::{
    Assertion, Claim, Field, Owner, Property, SENTENCE_END, Subject, assertion, calendar,
    canonical, dates, names::Spelling, narrative, places, qualification::supersedes, withdrawal,
};

pub(super) enum Statement {
    Direct(&'static str),
    Introduces,
    Refers(&'static str),
    Disputed,
    Other,
}

fn english_pronoun(name: &str) -> bool {
    matches!(
        name,
        "he" | "she" | "they" | "we" | "it" | "you" | "her" | "his" | "their" | "our"
    )
}

pub(super) fn explicit_actor(name: &str) -> bool {
    const PRONOUNS: &str = "él ella ellos ellas
        il elle ils elles er sie es ele ela eles elas dia mereka 彼女 彼ら 他们 她们
        他們 她們 그녀 그들 เขา เธอ";
    !english_pronoun(name) && !PRONOUNS.split_whitespace().any(|word| word == name)
}

/// A neutral heading cannot supply a participant or object. Require an
/// explicit statement using the requested spelling and a known concept.
fn direct(request: &Property<'_>, body: &str) -> Option<Claim> {
    let entry = request.entry;
    let (topic, _) = entry.split_once('\t')?;
    let text = canonical(narrative(body).1);
    let owner = match &request.subject {
        Owner::Named(person) => {
            let name = person.literal();
            if english_pronoun(name) || !text.contains(name) {
                return None;
            }
            Owner::Named(name)
        }
        Owner::Writer => Owner::Writer,
    };
    if !entry.split(['\t', '|']).any(|term| text.contains(term)) {
        return None;
    }
    let classify = |s: &str| {
        // A name can also spell a pronoun in another language. An explicit
        // English possessive supplies the grammatical context in that case.
        if let Owner::Named(name) = owner
            && !explicit_actor(name)
            && !s
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with("'s ") || rest.starts_with("’s "))
        {
            return Statement::Other;
        }
        match assertion(s, owner, entry, topic, request.field, false) {
            Assertion::Direct => Statement::Direct(request.field.label()),
            Assertion::Disputed => Statement::Disputed,
            _ => Statement::Other,
        }
    };
    // A withdrawn statement about another topic cannot veto a search hit.
    if !text
        .split_inclusive(SENTENCE_END)
        .any(|s| match classify(s) {
            Statement::Direct(_) => true,
            Statement::Disputed => matches!(request.field, Field::Name | Field::Location),
            _ => false,
        })
    {
        return None;
    }
    Some(inspect(body, |s| s.split_inclusive(SENTENCE_END), classify))
}

pub(super) fn standalone(request: &Property<'_>, body: &str) -> Option<Claim> {
    if matches!(
        request.field,
        Field::Name
            | Field::Location
            | Field::Weekday
            | Field::Venue
            | Field::Opens
            | Field::Closes
            | Field::Action(_)
    ) {
        return direct(request, body);
    }
    let Owner::Named(who) = &request.subject else {
        return None;
    };
    let owner = who.literal();
    let entry = request.entry;
    if !matches!(
        request.field,
        Field::When
            | Field::EventDate
            | Field::RescheduledDate
            | Field::EventTime
            | Field::ActivityPlace(_)
    ) {
        return None;
    }
    let text = canonical(narrative(body).1);
    let verbal = matches!(entry.split(['\t', '|']).next(), Some("move" | "wedding"));
    if !text.contains(owner) || !verbal && !entry.split(['\t', '|']).any(|word| text.contains(word))
    {
        return None;
    }
    let result = match request.field {
        Field::ActivityPlace(activity) => places::locate(body, owner, entry, activity),
        field => dates::standalone(body, owner, entry, field),
    };
    (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
}

/// Byte offsets always use original slices, including punctuation. Normalize
/// only after the bounds of each potential citation have been established.
pub(super) fn inspect<'s, I>(
    body: &'s str,
    split: impl FnOnce(&'s str) -> I,
    classify: impl Fn(&str) -> Statement,
) -> Claim
where
    I: Iterator<Item = &'s str>,
{
    let (mut end, story) = narrative(body);
    let mut previous = None;
    let mut found = None;
    for sentence in split(story) {
        end += sentence.len();
        let at = end - sentence.trim_start().len();
        let text = canonical(sentence.trim().trim_end_matches(['.', '。', '!', '！']));
        if withdrawal(&text) || calendar::revised(&text) || found.is_some() && supersedes(&text) {
            return Claim::Review("uncertain_account");
        }
        let prior = previous.take();
        let (start, kind) = match classify(&text) {
            Statement::Direct(kind) => (at, kind),
            Statement::Refers(kind) => match prior {
                Some(start) => (start, kind),
                None => return Claim::Review("uncertain_account"),
            },
            Statement::Introduces => {
                previous = Some(at);
                continue;
            }
            Statement::Disputed => return Claim::Review("uncertain_account"),
            Statement::Other => continue,
        };
        if found.is_some() {
            return Claim::Review("uncertain_account");
        }
        found = Some(Claim::Direct {
            start,
            end,
            kind,
            name_match: None,
        });
    }
    found.unwrap_or(Claim::Review("missing_attribute"))
}

impl Claim {
    pub(super) fn attributed(self, name_match: Option<&'static str>, confirmed: bool) -> Self {
        match self {
            Self::Direct {
                start, end, kind, ..
            } if confirmed => Self::Direct {
                start,
                end,
                kind,
                name_match,
            },
            Self::Direct { kind, .. } => Self::Unconfirmed(kind),
            other => other,
        }
    }
}

pub(super) fn named(
    requested: &Subject<'_>,
    local: &str,
    spelling: Option<Spelling<'_>>,
    inspect: impl FnOnce(&str) -> Claim,
) -> Claim {
    match spelling {
        Some(s) => inspect(s.owner).attributed(s.reason, true),
        None if requested.uses_different_script(local) => inspect(local).attributed(None, false),
        None => Claim::Review("missing_name"),
    }
}

#[cfg(test)]
mod tests {
    use crate::search::claims::{TERMS, check};

    #[test]
    fn self_contained_properties_in_journals_keep_the_original_passage() {
        let prefix = "📓 Lundi.\n";
        for (q, sentence, kind) in [
            (
                "What is Luz's dog called?",
                "El perro de Luz se llama Nube.",
                "name",
            ),
            ("What is my dog called?", "Mi perro se llama Sol.", "name"),
            (
                "Where is Luz's shop?",
                "Luzの店は東京にあります。",
                "location",
            ),
            (
                "What day is Luz's meeting?",
                "La reunión de Luz es el martes.",
                "weekday",
            ),
            (
                "Where is Luz's meeting held?",
                "La reunión de Luz se celebra en Lima.",
                "venue",
            ),
            (
                "What time does Luz's shop open?",
                "La tienda de Luz abre a las 08:30.",
                "opening_hours",
            ),
            (
                "What time does Luz's shop close?",
                "La tienda de Luz cierra a las 18:30.",
                "closing_hours",
            ),
            (
                "What did Luz buy at the market?",
                "Luz在市场买了苹果。",
                "purchase",
            ),
        ] {
            let story = format!("{prefix}{sentence}");
            assert_eq!(
                check(TERMS, q, "Diary", &story),
                Some((prefix.len(), story.len(), kind)),
                "{q}"
            );
            for followup in [
                "That was wrong.",
                "Cette information reste provisoire.",
                sentence,
            ] {
                assert!(
                    check(TERMS, q, "Diary", &format!("{story} {followup}")).is_none(),
                    "{q}"
                );
            }
        }
    }

    #[test]
    fn a_possessive_can_distinguish_a_name_from_a_foreign_pronoun() {
        let q = "Where is Elle's conference held?";
        let fact = "Elle's conference is held at Lake House on 21 May.";
        assert_eq!(
            check(TERMS, q, "Journal", fact),
            Some((0, fact.len(), "venue"))
        );
        assert!(
            check(
                TERMS,
                "What did Elle buy at the market?",
                "Journal",
                "Elle bought tea at the market."
            )
            .is_none()
        );
        assert!(
            check(
                TERMS,
                "Where is she's conference held?",
                "Journal",
                "She's conference is held at the lodge."
            )
            .is_none()
        );
    }

    #[test]
    fn a_neutral_heading_cannot_fill_in_missing_or_contradictory_details() {
        let q = "What is Luz's dog called?";
        for (title, body) in [
            ("Diary", "El perro de Luza se llama Nube."),
            ("Diary", "Luz met a dog. It is called Nube."),
            ("Diary", "El gato de Luz se llama Nube."),
            ("Diary", "El perro de Luz se llama Nube?"),
            ("Diary", "El perro de Luz no se llama Nube."),
            (
                "Diary",
                "El perro de Luz se llama Nube. Luz's dog is called Rain.",
            ),
            ("Diary", "## Details\nEl perro de Luz se llama Nube."),
            ("Marta's dog", "El perro de Luz se llama Nube."),
        ] {
            assert!(check(TERMS, q, title, body).is_none(), "{body}");
        }
        for (question, body) in [
            ("What is Mina's dog called?", "ミナの犬の名前はモモ。"),
            ("What is my dog called?", "El perro de Luz se llama Nube."),
            (
                "What did she buy at the market?",
                "She bought tea at the market.",
            ),
            (
                "What time does Luz's shop open?",
                "Luz owns the shop. It opens at 07:00.",
            ),
            (
                "What time does Luz's shop open?",
                "La tienda de Luz cierra a las 08:30.",
            ),
            (
                "What day is Luz's meeting?",
                "La reunión de Luz es el lunes o el martes.",
            ),
        ] {
            assert!(check(TERMS, question, "Diary", body).is_none(), "{body}");
        }
    }

    #[test]
    fn a_followup_in_another_language_can_invalidate_the_whole_account() {
        for (query, title, fact) in [
            (
                "What date is Pat's exam?",
                "An invitation",
                "El examen de Pat es el 13 de abril.",
            ),
            (
                "À quelle heure a lieu le concert de Pat ?",
                "Soirée",
                "Pat's concert is at 08:45 am.",
            ),
            (
                "Where does Pat teach music?",
                "Practice",
                "Patは学校で音楽を教えています。",
            ),
            (
                "What time does Pat's chocolate shop open?",
                "Pat's chocolate shop",
                "Pat's chocolate shop opens at nine am.",
            ),
        ] {
            assert!(check(TERMS, query, title, fact).is_some(), "{fact}");
            for followup in [
                "Those details need checking.",
                "El horario quedó pendiente.",
                "Cette information reste provisoire.",
                "Der Ort ist noch ungewiss.",
                "Não foi confirmado.",
                "その話は未確定です。",
                "时间另行通知。",
                "장소가 바뀌었습니다.",
                "Belum mendapat pengesahan.",
                "เรื่องนี้ยังไม่แน่นอน",
            ] {
                let text = format!("{fact} {followup}");
                assert!(check(TERMS, query, title, &text).is_none(), "{text}");
            }
        }
    }
}
