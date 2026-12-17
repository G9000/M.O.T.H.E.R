//! Collect one fact in a narrative. A reference needs an introduction in
//! the immediately preceding sentence. The quotation includes both.
use super::{
    Claim, Field, Owner, Property, Subject, calendar, canonical, dates, names::Spelling, narrative,
    places, qualification::supersedes, withdrawal,
};

pub(super) enum Statement {
    Direct(&'static str),
    Introduces,
    Refers(&'static str),
    Disputed,
    Other,
}

/// A journal title need not describe the lesson or event at all. Accept
/// only a self-contained statement with the exact requested participant.
/// No inferred spelling, partial name, pronoun or implied speaker.
pub(super) fn standalone(request: &Property<'_>, body: &str) -> Option<Claim> {
    let Owner::Named(who) = &request.subject else {
        return None;
    };
    let owner = who.literal();
    let entry = request.entry;
    if !matches!(
        request.field,
        Field::When | Field::EventDate | Field::EventTime | Field::ActivityPlace(_)
    ) {
        return None;
    }
    let text = canonical(narrative(body).1);
    if !text.contains(owner) || !entry.split(['\t', '|']).any(|word| text.contains(word)) {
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
