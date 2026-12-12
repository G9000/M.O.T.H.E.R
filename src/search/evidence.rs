//! A second check for short, already authorized leads. It may narrow the
//! evidence list, never admit a new candidate or change a retrieval score.
use super::Record;
use serde_json::{Value, json};

/// Keep the inspected text small even for a full page of long attachments.
const MAX_BYTES: usize = 2048;
const HEADER_BYTES: usize = 64;
const BREAKS: [char; 7] = ['.', '!', '?', '。', '！', '？', '\n'];

fn words(text: &str) -> impl Iterator<Item = &str> + Clone {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
}

fn has(text: &str, vocabulary: &str) -> bool {
    words(text).any(|word| vocabulary.split_ascii_whitespace().any(|v| v == word))
}

fn subject(question: &str) -> impl Iterator<Item = &str> {
    words(question)
        .skip(1)
        .skip_while(|s| !s.starts_with(char::is_uppercase))
        .take_while(|s| s.starts_with(char::is_uppercase))
}

/// Require the complete name in the title and body. An initial question
/// word, a substring or the first half of another person's name won't do.
fn named(question: &str, title: &str, body: &str) -> bool {
    let mut terms = subject(question);
    let Some(first) = terms.next() else {
        return false;
    };
    if first.chars().count() < 2 {
        return false;
    }
    let rest: Vec<_> = terms.collect();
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
fn event(question: &str, sentence: &str, direct: bool) -> Option<&'static str> {
    const HOURS: &str = "open opens opening ouvert ouverte ouvre abre abierto öffnet geöffnet";
    const EVENTS: [(&str, &str); 4] = [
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
    ];
    // A subject (e.g. a name that is also a month) is not a time clue.
    let mut detail = sentence;
    if direct {
        for name in subject(question) {
            detail = detail
                .trim_start_matches(|c: char| !c.is_alphanumeric())
                .strip_prefix(name)?;
            if detail.starts_with(char::is_alphanumeric) {
                return None;
            }
        }
    }
    let text = detail.to_lowercase();
    if has(
        &text,
        "not never cancelled canceled no denied annulé cancelado",
    ) || text.ends_with('?')
    {
        return None;
    }
    // A late passage may contain several people's schedules. Only accept a
    // direct "name + event" or possessive, and never borrow a second event's date.
    let predicate = if direct {
        let mut tokens = words(&text);
        let predicate = tokens.find(|&token| token != "s")?;
        if tokens
            .any(|token| has(token, HOURS) || EVENTS.iter().any(|(_, forms)| has(token, forms)))
        {
            return None;
        }
        predicate
    } else {
        text.as_str()
    };
    let lower = question.to_lowercase();
    let question = lower.as_str();
    let clock = text
        .as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == b':' && w[2].is_ascii_digit());
    if (has(question, HOURS) || has(question, "start starts begin begins hours"))
        && has(predicate, HOURS)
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
    for (kind, forms) in EVENTS {
        let change_home = kind == "relocation"
            && has(question, "cambia cambió cambiar cambio")
            && has(question, "casa domicilio vivienda");
        if (has(question, forms) || change_home) && has(predicate, forms) {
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

/// A late encoder hit replaces the prefix, never adds a second evidence scan.
/// Use spare bytes on both sides to complete sentences. Discard clipped edges
/// (which could lose a negation) and sentences wholly outside the actual hit.
fn matched_sentences(
    source: &str,
    from: usize,
    to: usize,
    ordinals: bool,
) -> Option<(usize, &str)> {
    let budget = MAX_BYTES - HEADER_BYTES;
    let spare = budget.saturating_sub(to - from);
    let left = source.ceil_char_boundary(from.saturating_sub(spare / 2));
    let right = source.floor_char_boundary((left + budget).min(source.len()));
    let mut start = left;
    let mut first = None;
    let mut last = left;
    let mut end = left;
    for sentence in source[left..right].split_inclusive(BREAKS) {
        if start >= to {
            break;
        }
        end += sentence.len();
        if ordinals
            && sentence
                .strip_suffix('.')
                .is_some_and(|s| s.ends_with(char::is_numeric))
        {
            continue;
        }
        if end > from
            && (start == 0 || start > left)
            && (end == source.len() || sentence.ends_with(BREAKS))
        {
            first.get_or_insert(start);
            last = end;
        }
        start = end;
    }
    let first = first?;
    Some((first, &source[first..last]))
}

pub(super) fn corroboration(
    record: &Record,
    question: &str,
    span: Option<(usize, usize)>,
) -> Option<Value> {
    let title = record.value["title"].as_str()?;
    let source = record.value["content"].as_str()?;
    // Validated encoder offsets refer to title + newline + raw content.
    let base = title.len() + 1;
    let late = span.filter(|&(_, end)| end > base + MAX_BYTES);
    // Check the original header even when the match is deep inside a JSON
    // string. If the whole header is whitespace, we can't exclude metadata.
    let limit = if late.is_some() {
        HEADER_BYTES
    } else {
        MAX_BYTES
    };
    let prefix = &source[..source.floor_char_boundary(limit.min(source.len()))];
    let header = prefix.trim_start();
    if header.is_empty() || header.starts_with(['{', '[']) {
        return None;
    }
    let (offset, body) = if let Some((start, end)) = late {
        matched_sentences(
            source,
            start.saturating_sub(base),
            end - base,
            question.starts_with("Wann "),
        )?
    } else if source.len() > MAX_BYTES {
        let (i, c) = prefix.rmatch_indices(BREAKS).next()?;
        (0, &prefix[..i + c.len()])
    } else {
        (0, source)
    };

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
                json!({"kind":"deadline","source":"content","startByte":offset,"endByte":offset + line.len()}),
            );
        }
    }
    let name = named(question, title, body);
    if !name && !title.contains('的') {
        return None;
    }
    let mut start = offset;
    let mut prior_subject = false;
    let mut clue = None;
    for sentence in body.split_inclusive(BREAKS) {
        let end = start + sentence.len();
        // Only carry a named subject into a directly adjacent continuation.
        // A new named subject must establish its own connection.
        let owns = name && named(question, title, sentence);
        // A late window can omit the original subject. Require an explicit
        // subject there instead of assigning a neighbour's event to it.
        let continuation = late.is_none()
            && prior_subject
            && matches!(
                words(sentence).next(),
                Some("It" | "The" | "La" | "Le" | "El" | "L")
            );
        prior_subject = owns;
        let kind = if owns || continuation {
            event(question, sentence, late.is_some())
        } else {
            han_detail(question, title, sentence.trim()).then_some("subject_and_detail")
        };
        if let Some(kind) = kind {
            // A broad encoder passage can cover conflicting dates. Its score
            // cannot tell us which of two plausible statements is current.
            if clue.is_some() {
                return None;
            }
            clue = Some(json!({"kind":kind,"source":"content","startByte":start,"endByte":end}));
            if late.is_none() {
                break;
            }
        }
        start = end;
    }
    clue
}
