//! Explicit self-reported names and relationships, never identity resolution.
use super::{
    selected::{Passage, Speaker},
    source,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target<'a> {
    pub entity_type: &'static str,
    pub display_name: &'a str,
}

#[derive(Serialize)]
pub(crate) struct Person<'a> {
    pub name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relationship: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Target<'a>>,
}

fn name(text: &str) -> bool {
    let mut words = text.split_whitespace();
    (1..=4).contains(&words.clone().count())
        && source::safe_summary(text, 80)
        && words.all(|word| {
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "he" | "she"
                    | "they"
                    | "i"
                    | "we"
                    | "you"
                    | "it"
                    | "my"
                    | "maybe"
                    | "probably"
                    | "possibly"
                    | "perhaps"
                    | "this"
                    | "that"
                    | "our"
                    | "the"
                    | "his"
                    | "her"
                    | "their"
                    | "someone"
                    | "who"
                    | "and"
                    | "or"
                    | "not"
                    | "actually"
            ) && word.chars().next().is_some_and(char::is_uppercase)
                && word.chars().filter(|c| c.is_alphabetic()).count() >= 2
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
        })
}

pub(crate) fn person(passage: &Passage) -> Option<Person<'_>> {
    (passage.speaker == Speaker::User)
        .then(|| parse(source::remembered(&passage.text).unwrap_or(&passage.text)))
        .flatten()
}

pub(super) fn parse(text: &str) -> Option<Person<'_>> {
    let text = text.trim().trim_end_matches(['.', '!']);
    let matched = recognize(text)?;
    (!text.contains('.')
        && source::safe_summary(text, 360)
        && !source::uncertain(text)
        && !source::excludes(text))
    .then_some(matched)
}

fn recognize(text: &str) -> Option<Person<'_>> {
    for (marker, relationship, entity_type) in [
        (" lives in ", "lives_in", "mother:place"),
        (" works at ", "works_at", "mother:organization"),
    ] {
        if let Some((who, target)) = text.split_once(marker) {
            return (name(who) && name(target)).then_some(Person {
                name: who,
                relationship: Some(relationship),
                target: Some(Target {
                    entity_type,
                    display_name: target,
                }),
            });
        }
    }
    let (candidate, relationship) = if let Some((who, relation)) = text.split_once(" is my ") {
        (who, Some(relation))
    } else if let Some((relation, who)) = text
        .strip_prefix("My ")
        .or_else(|| text.strip_prefix("my "))
        .and_then(|s| s.split_once(" is "))
    {
        (who, Some(relation))
    } else {
        let (who, detail) = text.split_once(" prefers ")?;
        if detail.trim().is_empty() || !detail.chars().any(char::is_alphabetic) {
            return None;
        }
        (who, None)
    };
    const ROLES: &str = "sister brother mother father parent child son daughter partner spouse wife husband friend colleague manager mentor cousin sibling";
    let relationship = match relationship {
        Some(role) => Some(ROLES.split_whitespace().find(|allowed| *allowed == role)?),
        None => None,
    };
    name(candidate).then_some(Person {
        name: candidate,
        relationship,
        target: None,
    })
}
