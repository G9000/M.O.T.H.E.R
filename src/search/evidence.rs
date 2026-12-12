//! A second check for short, already authorized leads. It may narrow the
//! evidence list, never admit a new candidate or change a retrieval score.
use super::Record;
use serde_json::{Value, json};

/// Keep the inspected text small even for a full page of long attachments.
const MAX_BYTES: usize = 2048;

fn words(text: &str) -> impl Iterator<Item = &str> + Clone {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
}

fn has(text: &str, vocabulary: &str) -> bool {
    words(text).any(|word| vocabulary.split_ascii_whitespace().any(|v| v == word))
}

/// Require the complete name in the title and body. An initial question
/// word, a substring or the first half of another person's name won't do.
fn named(question: &str, title: &str, body: &str) -> bool {
    let mut terms = words(question)
        .skip(1)
        .skip_while(|s| !s.starts_with(char::is_uppercase));
    let Some(first) = terms.next() else {
        return false;
    };
    if first.chars().count() < 2 {
        return false;
    }
    let rest: Vec<_> = terms
        .take_while(|s| s.starts_with(char::is_uppercase))
        .collect();
    let matches = |text: &str| {
        let mut iter = words(text);
        while let Some(token) = iter.next() {
            if token == first && iter.clone().take(rest.len()).eq(rest.iter().copied()) {
                return true;
            }
        }
        false
    };
    matches(title) && matches(body)
}

/// A name and a date alone cannot establish which event the question means.
/// Require the same kind of event and a compatible expression in its sentence.
fn event(question: &str, sentence: &str) -> Option<&'static str> {
    let text = sentence.to_lowercase();
    if has(
        &text,
        "not never cancelled canceled no denied annulé cancelado",
    ) || text.ends_with('?')
    {
        return None;
    }
    const HOURS: &str = "open opens opening ouvert ouverte ouvre abre abierto öffnet geöffnet";
    let clock = text
        .as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == b':' && w[2].is_ascii_digit());
    if (has(question, HOURS) || has(question, "start starts begin begins hours"))
        && has(&text, HOURS)
        && ((has(question, "time hora heure uhr") && clock)
            || (has(question, "day days jour jours día días")
                && has(
                    &text,
                    "monday tuesday wednesday thursday friday saturday sunday lundi mardi mercredi jeudi vendredi samedi dimanche lunes martes miércoles jueves viernes sábado domingo",
                )))
    {
        return Some("opening_hours");
    }
    let dated = text.contains(char::is_numeric)
        && (super::time_clue(&text)
            || has(
                &text,
                "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre janvier février mars avril mai juin juillet août septembre octobre novembre décembre",
            ));
    if !dated || !has(question, "when date day día cuándo quand jour") {
        return None;
    }
    for (kind, forms) in [
        (
            "relocation",
            "move moves moving relocate relocating relocation mudanza muda déménagement déménage",
        ),
        (
            "appointment",
            "appointment appointments cita consultation rendezvous",
        ),
        (
            "departure",
            "departure depart departs leaves salida sale départ",
        ),
        ("arrival", "arrival arrive arrives llegada llega arrivée"),
    ] {
        let change_home = kind == "relocation"
            && has(question, "cambia cambió cambiar cambio")
            && has(question, "casa domicilio vivienda");
        if (has(question, forms) || change_home) && has(&text, forms) {
            return Some(kind);
        }
    }
    None
}

// A German possessive and the following compound noun are both capitalized.
// Require the owner and a shared noun stem in the title, then an explicit
// deadline in the owner's statement. Never use the document timestamp.
fn deadline(question: &str, title: &str, body: &str) -> bool {
    if !question.starts_with("Wann ") {
        return false;
    }
    let mut terms = words(question)
        .skip(1)
        .skip_while(|s| !s.starts_with(char::is_uppercase));
    let (Some(owner), Some(noun)) = (terms.next(), terms.next()) else {
        return false;
    };
    let Some(name) = owner.strip_suffix('s') else {
        return false;
    };
    let stem: String = noun.chars().take(4).collect();
    name.chars().count() >= 3
        && noun.chars().count() >= 5
        && noun.starts_with(char::is_uppercase)
        && title.starts_with(&format!("{owner} {stem}"))
        && words(body).next() == Some(name)
        && has(body, "bis spätestens")
        && body.contains(char::is_numeric)
        && has(
            body,
            "Januar Februar März April Mai Juni Juli August September Oktober November Dezember",
        )
}

/// In unsegmented text a subject and predicate may touch. Require a separate
/// match outside the subject, excluding the particles that join them.
fn han_detail(question: &str, title: &str, sentence: &str) -> bool {
    let Some((subject, _)) = title.split_once('的') else {
        return false;
    };
    if !(2..=6).contains(&subject.chars().count())
        || !subject.chars().all(crate::lexical::spaceless)
    {
        return false;
    }
    let (Some(q), Some(s)) = (
        question.strip_prefix(subject),
        sentence.strip_prefix(subject),
    ) else {
        return false;
    };
    let detail = |c: char| {
        crate::lexical::spaceless(c) && !"的是在了什么哪里哪几吗呢一有他她我你多少怎样".contains(c)
    };
    let mut shared = q.chars().filter(|&c| detail(c) && s.contains(c));
    let Some(first) = shared.next() else {
        return false;
    };
    shared.any(|c| c != first)
        || q.split_once('了')
            .is_some_and(|(left, _)| left.ends_with(first) && s.contains(&format!("{first}了")))
}

pub(super) fn corroboration(record: &Record, question: &str) -> Option<Value> {
    let title = record.value["title"].as_str()?;
    let source = record.value["content"].as_str()?;
    let body = if source.len() > MAX_BYTES {
        let prefix = &source[..source.floor_char_boundary(MAX_BYTES)];
        let (i, c) = prefix
            .rmatch_indices(['.', '!', '?', '。', '！', '？', '\n'])
            .next()?;
        &prefix[..i + c.len()]
    } else {
        source
    };
    // Structured capture metadata must never supply facts or event dates.
    if body.trim_start().starts_with(['{', '[']) {
        return None;
    }

    if question.starts_with("Wann ") {
        // German ordinal dates contain a dot. Keep it together with the month.
        let line = body.lines().next()?;
        // Stop at a sentence break unless the period marks a numeric ordinal.
        let end = line
            .match_indices(". ")
            .find(|(i, _)| !line[..*i].ends_with(char::is_numeric))
            .map_or(line.len(), |(i, _)| i + 1);
        let line = &line[..end];
        if deadline(question, title, line) {
            return Some(
                json!({"kind":"deadline","source":"content","startByte":0,"endByte":line.len()}),
            );
        }
    }
    let name = named(question, title, body);
    if !name && !title.contains('的') {
        return None;
    }
    let lower = question.to_lowercase();
    let mut start = 0;
    let mut prior_subject = false;
    for sentence in body.split_inclusive(['.', '!', '?', '。', '！', '？', '\n']) {
        let end = start + sentence.len();
        // Only carry a named subject into a directly adjacent continuation.
        // A new named subject must establish its own connection.
        let owns = name && named(question, title, sentence);
        let continuation = prior_subject
            && matches!(
                words(sentence).next(),
                Some("It" | "The" | "La" | "Le" | "El" | "L")
            );
        prior_subject = owns;
        let kind = if owns || continuation {
            event(&lower, sentence)
        } else {
            han_detail(question, title, sentence.trim()).then_some("subject_and_detail")
        };
        if let Some(kind) = kind {
            return Some(json!({"kind":kind,"source":"content","startByte":start,"endByte":end}));
        }
        start = end;
    }
    None
}
