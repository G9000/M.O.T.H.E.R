//! Bind the person, object and location in a single account of putting
//! something away. A possession in a heading cannot supply the action.
use super::{
    Claim, SENTENCE_END, Subject, TERMS,
    account::{self, Statement},
    canonical, narrative,
    phrasing::{prefix, without_article},
    qualified, term_row,
};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Hide,
    Keep,
    Leave,
}

pub(super) struct Request<'a> {
    person: &'a str,
    object: &'a str,
    action: Action,
}

const VERBS: &[(Action, &str, &str)] = &[
    (
        Action::Hide,
        "hide|stash|conceal|esconde|cache",
        "hide|hid|hides|stash|stashed|stashes|conceal|conceals|concealed|esconde|escondió|cache",
    ),
    (
        Action::Keep,
        "keep|store|put|guarda|guardó|guardou|range|puso|colocó|colocou|met",
        "keep|keeps|kept|store|stores|stored|put|puts|guarda|guardó|guardou|range|a rangé|a mis|puso|colocó|colocou|met",
    ),
    (
        Action::Leave,
        "leave|forget|misplace|lose|dejó|olvidó|deixou|esqueceu",
        "left|forgot|misplaced|lost|dejó|olvidó|deixou|esqueceu|a laissé|a oublié",
    ),
];

fn article(text: &str) -> &str {
    without_article(prefix(text, "the |my |mi |mon |ma ").unwrap_or(text))
}

pub(super) fn request(text: &str) -> Option<Request<'_>> {
    let q = text
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim();
    let (person, action, object) = if let Some(tail) = prefix(q, "where does |where did |where do ")
    {
        VERBS.iter().find_map(|(action, forms, _)| {
            forms.split('|').find_map(|word| {
                let (person, object) = tail.split_once(&format!(" {word} "))?;
                Some((person, *action, object))
            })
        })?
    } else {
        let (verb, tail) = prefix(q, "dónde |où |onde ")?.split_once(' ')?;
        let action = VERBS
            .iter()
            .find(|(_, forms, _)| forms.split('|').any(|s| s == verb))?
            .0;
        let tail = if q.starts_with("onde ") {
            without_article(tail)
        } else {
            tail
        };
        let (person, object) = tail.split_once(' ')?;
        (person, action, object)
    };
    if person != "i" {
        Subject::new(person)?;
        if person
            .split_whitespace()
            .any(|s| matches!(s, "he" | "she" | "they" | "we" | "and" | "or"))
        {
            return None;
        }
    }
    if person != "i" && prefix(object, "my |mi |mon |ma ").is_some() {
        return None;
    }
    let object = article(object);
    if object.is_empty()
        || object.split_whitespace().count() > 4
        || !object.chars().all(|c| c.is_alphabetic() || c == ' ')
    {
        return None;
    }
    Some(Request {
        person,
        action,
        object,
    })
}

fn same_item(asked: &str, item: &str) -> bool {
    if asked == item
        || term_row(TERMS, asked).is_some_and(|row| row.split(['\t', '|']).any(|w| w == item))
    {
        return true;
    }
    // Keep an explicit possessive on both sides of a translation.
    fn owned(s: &str) -> Option<(&str, &str)> {
        let (owner, noun) = s.split_once(' ')?;
        matches!(
            owner,
            "his" | "her" | "their" | "su" | "seu" | "sua" | "son" | "sa"
        )
        .then_some((owner, noun))
    }
    if let (Some((left, a)), Some((right, b))) = (owned(asked), owned(item))
        && (left == right
            || !matches!(left, "his" | "her" | "their")
            || !matches!(right, "his" | "her" | "their"))
        && term_row(TERMS, a).is_some_and(|row| row.split(['\t', '|']).any(|term| term == b))
    {
        return true;
    }
    // Keep the possessive and the complete object. An extra battery is
    // not necessarily the owner's spare camera battery.
    fn extra(text: &str) -> Option<(&str, &str)> {
        let (owner, noun) = text.split_once(' ')?;
        let (owner, noun) = if matches!(owner, "her" | "his" | "their" | "our") {
            (owner, noun)
        } else {
            ("", text)
        };
        Some((owner, prefix(noun, "extra |spare |backup ")?))
    }
    if let Some((owner, noun)) = extra(asked)
        && extra(item) == Some((owner, noun))
    {
        return true;
    }
    // Retain the specific lock or door. A key for a building need not
    // be the key for a padlock, even if someone hides both in one place.
    let lock = |word| matches!(word, "padlock" | "lock" | "gate" | "door" | "locker");
    if let Some(target) = asked
        .strip_suffix(" opener")
        .or_else(|| asked.strip_prefix("key for the "))
        && lock(target)
    {
        return item.strip_suffix(" key") == Some(target);
    }
    match asked {
        "key" | "llave" | "clé" => {
            item.ends_with(" key") || matches!(item, "key" | "llave" | "clé")
        }
        _ => false,
    }
}

fn place(preposition: &str, text: &str) -> bool {
    let value = article(text);
    let head = text.split_whitespace().next().unwrap_or_default();
    if matches!(
        (preposition.trim(), head),
        (
            "by",
            "mistake" | "accident" | "chance" | "design" | "itself"
        ) | ("on", "purpose" | "accident" | "time" | "loan")
            | (
                "in",
                "case" | "haste" | "error" | "time" | "advance" | "secret"
            )
            | ("at", "first" | "last" | "once" | "random")
    ) || super::interval::time(text)
        || super::calendar::weekdays(value) != 0
        || matches!(
            value,
            "manhã" | "tarde" | "noite" | "fim de semana" | "passado" | "futuro"
        )
        || matches!(
            value,
            "night"
                | "midday"
                | "sunrise"
                | "sunset"
                | "dawn"
                | "dusk"
                | "morning"
                | "afternoon"
                | "evening"
                | "weekend"
                | "monday"
                | "tuesday"
                | "wednesday"
                | "thursday"
                | "friday"
                | "saturday"
                | "sunday"
        )
    {
        return false;
    }
    (1..=12).contains(&value.split_whitespace().count())
        && value.contains(char::is_alphabetic)
        && value.split_whitespace().all(|s| {
            s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '\'' | '’'))
                && !matches!(
                    s,
                    "and"
                        | "or"
                        | "if"
                        | "then"
                        | "unless"
                        | "until"
                        | "but"
                        | "somewhere"
                        | "unknown"
                        | "possibly"
                        | "either"
                        | "another"
                        | "question"
                        | "order"
                        | "doubt"
                )
        })
}

/// Accept a short time adjunct before the actor, without searching for
/// an embedded quote or an actor inside somebody else's statement.
fn after_time(text: &str) -> Option<&str> {
    if let Some(rest) = prefix(
        text,
        "yesterday |yesterday, |this morning |this morning, |last night |last night, ",
    ) {
        return Some(rest);
    }
    let tail = prefix(text, "after the |before the |during the ")?;
    let (event, rest) = tail.split_once(' ')?;
    let event = event.strip_suffix(',').unwrap_or(event);
    (event.chars().all(char::is_alphabetic) && !event.is_empty()).then_some(rest)
}

impl Request<'_> {
    pub(super) fn first_person(&self) -> bool {
        self.person == "i"
    }

    pub(super) fn locate(&self, body: &str) -> Option<Claim> {
        let story = canonical(narrative(body).1);
        if !story.contains(self.person) {
            return None;
        }
        let result = account::inspect(
            body,
            |s| s.split_inclusive(SENTENCE_END),
            |text| {
                let Some(predicate) = text
                    .strip_prefix(self.person)
                    .or_else(|| after_time(text)?.strip_prefix(self.person))
                    .and_then(|s| s.strip_prefix(' '))
                else {
                    return Statement::Other;
                };
                let Some((action, verb, rest)) = VERBS.iter().find_map(|(action, _, forms)| {
                    forms.split('|').find_map(|verb| {
                        let rest = predicate.strip_prefix(verb)?.strip_prefix(' ')?;
                        Some((action, verb, rest))
                    })
                }) else {
                    return Statement::Other;
                };
                let rest = article(rest);
                let split = [
                    " in ",
                    " inside ",
                    " under ",
                    " behind ",
                    " underneath ",
                    " on ",
                    " by ",
                    " beneath ",
                    " near ",
                    " at ",
                    " beside ",
                    " between ",
                    " en ",
                    " em ",
                    " no ",
                    " na ",
                    " sob ",
                    " debaixo de ",
                    " dentro do ",
                    " dentro da ",
                    " bajo ",
                    " debajo de ",
                    " dentro de ",
                    " dans ",
                    " sous ",
                    " sur ",
                    " derrière ",
                ]
                .iter()
                .filter(|sep| {
                    **sep != " no "
                        || matches!(
                            verb,
                            "guardou" | "guarda" | "deixou" | "esqueceu" | "esconde"
                        )
                })
                .filter_map(|sep| {
                    rest.split_once(sep)
                        .map(|(item, location)| (item, sep, location))
                })
                .min_by_key(|(item, _, _)| item.len());
                let Some((item, sep, location)) = split else {
                    return Statement::Other;
                };
                if !same_item(self.object, item) {
                    return Statement::Other;
                }
                // Portuguese "no" means "in the" only in this parsed slot.
                // Preserve every other potential negative in the statement.
                let uncertain = if *sep == " no " {
                    let before = &text[..text.len() - location.len() - sep.len()];
                    qualified(before) || qualified(location)
                } else {
                    qualified(text)
                };
                if uncertain
                    || !place(sep, location)
                    || (self.action != *action
                        && !(self.action == Action::Keep && *action == Action::Hide))
                {
                    return Statement::Disputed;
                }
                Statement::Direct("storage_location")
            },
        );
        (!matches!(result, Claim::Review("missing_attribute"))).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_possession_survives_translation_but_cannot_be_inferred() {
        let q = request("where did rosa leave her camera?").unwrap();
        let direct = |s| matches!(q.locate(s), Some(Claim::Direct { .. }));
        assert!(direct("Rosa deixou a sua câmera no carro."));
        assert!(direct("Rosa dejó su cámara en la cocina."));
        assert!(!direct("Rosa left his camera in the car."));
        assert!(!direct("Rosa no dejó su cámara en la cocina."));
        assert!(!direct("Rosa deixou a sua câmera no carro?"));
        assert!(!direct("Rosa deixou a câmera no carro."));
        assert!(!direct("Rosa deixou a sua câmera na segunda-feira."));
        assert!(!direct("Rosa deixou a sua câmera na manhã."));
        let q = request("onde guardou a rosa a câmera?").unwrap();
        assert!(matches!(
            q.locate("Rosa stored the camera in the car."),
            Some(Claim::Direct { .. })
        ));
    }

    #[test]
    fn a_time_or_an_adverb_is_not_a_place() {
        let q = request("where did mira leave her spare key?").unwrap();
        for phrase in [
            "by mistake",
            "on purpose",
            "by accident",
            "at noon",
            "at 7 pm",
            "on Monday",
            "in case of emergency",
        ] {
            let note = format!("Yesterday, Mira left her extra key {phrase}.");
            assert!(
                !matches!(q.locate(&note), Some(Claim::Direct { .. })),
                "{phrase}"
            );
        }
        assert!(matches!(
            q.locate("Yesterday, Mira left her extra key by the door."),
            Some(Claim::Direct { .. })
        ));
    }
    #[test]
    fn a_temporal_prefix_does_not_change_the_actor_or_object() {
        let q = request("where did lina put her extra bicycle light?").unwrap();
        let direct = |s| matches!(q.locate(s), Some(Claim::Direct { .. }));
        assert!(direct(
            "After the race, Lina put her spare bicycle light in the tool case."
        ));
        assert!(direct(
            "Yesterday Lina put her backup bicycle light on the shelf."
        ));
        for body in [
            "After the race Lina put his spare bicycle light in the garage.",
            "After the race Lina put her spare light in the garage.",
            "After the race Lina put her bicycle light in the garage.",
            "After the race Sam said Lina put her extra bicycle light on the shelf.",
            "Lina put her extra bicycle light in case it got dark.",
        ] {
            assert!(!direct(body), "{body}");
        }
    }
    #[test]
    fn a_specific_lock_is_not_interchangeable_with_another_key() {
        assert!(same_item("locker opener", "locker key"));
        assert!(same_item("key for the gate", "gate key"));
        assert!(!same_item("door opener", "locker key"));
        assert!(!same_item("key for the padlock", "cabin key"));
    }
    #[test]
    fn storage_requires_a_single_assertion_and_a_matching_actor_and_item() {
        let request = request("where does rosa hide the wallet?").unwrap();
        let check = |s| matches!(request.locate(s), Some(Claim::Direct { .. }));
        assert!(check("Rosa conceals the wallet behind the green book."));
        assert!(check("Rosa esconde la cartera debajo de la mesa."));
        for s in [
            "Rosalind hides the wallet under the seat.",
            "Rosa hides the bag under the seat.",
            "Rosa might hide the wallet in the car.",
            "Rosa hides the wallet in the car?",
            "Rosa hides the wallet behind the book. That was wrong.",
            "Rosa hides the wallet under the seat. Rosa hides the wallet on the shelf.",
            "Rosa hides the wallet in case someone calls.",
            "## Details\nRosa hides the wallet on the shelf.",
        ] {
            assert!(!check(s), "{s}");
        }
    }
}
