//! A second check for short, already authorized leads. It may narrow the
//! evidence list, never admit a new candidate or change a retrieval score.
use super::Record;
use serde_json::{Value, json};

/// Keep the inspected text small even for a full page of long attachments.
const MAX_BYTES: usize = 2048;
const HEADER_BYTES: usize = 64;
const BREAKS: [char; 7] = ['.', '!', '?', '。', '！', '？', '\n'];
pub(super) const MULTILINGUAL: &str = "multilingual-v2";

// Some combining vowels in Thai and Lao have the Unicode Alphabetic
// property. A trigram starting there still starts inside a syllable.
fn dependent(c: char) -> bool {
    matches!(c, '\u{e31}'|'\u{e34}'..='\u{e3a}'|'\u{e47}'..='\u{e4e}'
        |'\u{eb1}'|'\u{eb4}'..='\u{ebc}'|'\u{ec8}'..='\u{ece}')
        || crate::lexical::spaceless(c) && !c.is_alphanumeric()
}

#[test]
fn dependent_vowels_are_not_independent_initials() {
    for mark in ['\u{e34}', '\u{e37}', '\u{eb1}', '\u{ec8}'] {
        assert!(dependent(mark));
    }
    for base in ['ย', 'ร', 'ແ', '花', '한'] {
        assert!(!dependent(base));
    }
}

/// Reject lexical coincidences without changing eligibility. Adjacent
/// character groups can overlap unrelated subjects in unsegmented text.
pub(super) fn incomplete_match(
    record: &Record,
    question: &str,
    multilingual: bool,
) -> Option<&'static str> {
    let title = record.value["title"].as_str().unwrap_or_default();
    let body =
        || crate::capture::search_content(record.value["content"].as_str().unwrap_or_default());
    // A leading Japanese subject, topic or possessive can be a name. Check
    // the whole run and leave possible translations for a full read.
    let particles: &[char] = if multilingual {
        &['の', 'は', 'が']
    } else {
        &['の']
    };
    if let Some((name, _)) = question.split_once(particles)
        && name.chars().count() >= if multilingual { 2 } else { 4 }
        && name
            .chars()
            .all(|c| matches!(c, 'ァ'..='ヿ') || multilingual && matches!(c, '一'..='鿿' | '々'))
        && !title.contains(name)
        && !body().contains(name)
    {
        return Some("missing_name");
    }
    if !multilingual {
        return None;
    }
    let lexical = record.lexical.as_ref()?;
    // A Japanese verbal noun after the interrogative specifies the
    // requested action. A different action on the same object won't do.
    if let Some((_, predicate)) = question
        .split_once("どこで")
        .or_else(|| question.split_once("いつ"))
        && let Some((action, _)) = predicate
            .split_once('し')
            .or_else(|| predicate.split_once("する"))
            .or_else(|| predicate.split_once("され"))
        && action.chars().count() >= 2
        && action.chars().all(|c| matches!(c, '一'..='鿿'))
        && !body().contains(action)
    {
        return Some("missing_attribute");
    }
    // If the title omits the named owner, require the owner and the fact
    // in one claim to avoid matching unrelated sentences.
    if !lexical.possible_name_only
        && !lexical.missing_name
        && let Some((left, _)) = question
            .split_once("'s ")
            .or_else(|| question.split_once("’s "))
        && let Some(owner) = left.split_whitespace().next_back()
        && owner.starts_with(char::is_uppercase)
        && owner.chars().all(char::is_alphabetic)
        && !words(title).any(|w| w == owner)
        && lexical.words.contains(&owner.to_lowercase())
        && !lexical
            .words
            .iter()
            .any(|word| word.chars().any(crate::lexical::spaceless))
    {
        let body = body();
        if body.len() <= MAX_BYTES
            && !body.split_inclusive(BREAKS).any(|sentence| {
                let sentence = sentence.to_lowercase();
                lexical
                    .words
                    .iter()
                    .all(|term| words(&sentence).any(|w| w == term))
            })
        {
            return Some("fragment_only");
        }
    }
    // For a direct weekday question, a calendar noun alone (or the posting
    // date) does not tell us which weekday. Require a day in the text.
    if question.contains("何曜") || question.contains("どの曜日") {
        let weekday = |s: &str| {
            s.match_indices('曜')
                .any(|(i, _)| s[..i].ends_with(['月', '火', '水', '木', '金', '土', '日']))
        };
        if !weekday(title) && !weekday(&body()) {
            return Some("missing_time");
        }
    }
    // A trigram starting on a dependent vowel or tone mark is only a
    // fragment. Two such coincidences can pass word search with no subject.
    let complete = lexical
        .words
        .iter()
        .filter(|word| !word.starts_with(dependent))
        .count();
    (complete < lexical.words.len().min(crate::lexical::MINIMUM_UNITS)).then_some("fragment_only")
}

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
fn event(
    question: &str,
    sentence: &str,
    direct: bool,
    multilingual: bool,
    repeated: bool,
) -> Option<&'static str> {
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
        || multilingual && uncertain(&text)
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
    } else if multilingual {
        // A definite article does not carry the previous subject past a
        // new noun. Require the event itself immediately after it.
        let mut terms = words(&text).skip(1);
        let head = terms.next()?;
        if repeated && matches!(terms.next(), Some("is" | "est" | "está" | "ist")) {
            terms.next()?
        } else {
            head
        }
    } else {
        text.as_str()
    };
    let lower = question.to_lowercase();
    // An explicit clock request needs the same event and a real clock
    // reading immediately after the predicate. A date alone is insufficient.
    if multilingual && direct && has(&lower, "time hora heure") {
        for (kind, forms) in EVENTS {
            if has(&lower, forms) && has(predicate, forms) {
                let name = subject(question).collect::<Vec<_>>();
                let simple = words(question).all(|word| {
                    let lower = word.to_lowercase();
                    name.contains(&word)
                        || has(&lower, forms)
                        || has(
                            &lower,
                            "what time does did will is s at a qué hora à quelle",
                        )
                });
                return (simple && direct_clock(&text, predicate)).then_some(kind);
            }
        }
    }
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

fn direct_clock(text: &str, predicate: &str) -> bool {
    let Some((_, rest)) = text.split_once(predicate) else {
        return false;
    };
    let rest = rest.trim().trim_end_matches(['.', '!', '。', '！']);
    let Some(value) = ["at ", "à ", "a las ", "a la "]
        .iter()
        .find_map(|marker| rest.strip_prefix(marker))
    else {
        return false;
    };
    let Some((hour, minute)) = value.split_once(':') else {
        return false;
    };
    (1..=2).contains(&hour.len())
        && minute.len() == 2
        && hour
            .bytes()
            .chain(minute.bytes())
            .all(|b| b.is_ascii_digit())
        && matches!(hour.parse::<u8>(), Ok(0..=23))
        && matches!(minute.parse::<u8>(), Ok(0..=59))
}

pub(super) fn uncertain(text: &str) -> bool {
    has(
        text,
        "not never cancelled canceled no denied annulé annulée cancelado cancelada
        postponed tentative tentatively perhaps maybe might unsure unknown didn isn won doesn
        pas jamais reporté reportée incertain quizá quizás nunca pospuesto aplazado
        nicht nie abgesagt verschoben vielleicht",
    ) || text.contains(['?', '？'])
}

// German possessives and compounds both look like names. Match the title
// and require an explicit deadline in the statement itself.
fn deadline(question: &str, title: &str, body: &str, multilingual: bool) -> bool {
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
        && !(multilingual && uncertain(&body.to_lowercase()))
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
    multilingual: bool,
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
        if deadline(question, title, line, multilingual) {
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
    let mut prior: Option<&str> = None;
    let mut clue = None;
    for sentence in body.split_inclusive(BREAKS) {
        let end = start + sentence.len();
        // Only carry a named subject into a directly adjacent continuation.
        // A new named subject must establish its own connection.
        let owns = name && named(question, title, sentence);
        // A late window can omit the original subject. Require an explicit
        // subject there instead of assigning a neighbour's event to it.
        let continuation = late.is_none()
            && prior.is_some()
            && matches!(
                words(sentence).next(),
                Some("It" | "The" | "La" | "Le" | "El" | "L")
            );
        // A noun after an article can resume the same establishment only
        // when it is in both the heading and the adjacent named statement.
        let repeated = multilingual
            && continuation
            && !owns
            && words(sentence).nth(1).is_some_and(|noun| {
                words(title).any(|w| w.eq_ignore_ascii_case(noun))
                    && prior.is_some_and(|text| words(text).any(|w| w.eq_ignore_ascii_case(noun)))
            });
        prior = owns.then_some(sentence);
        let kind = if owns || continuation {
            event(
                question,
                sentence,
                late.is_some() || (multilingual && owns),
                multilingual,
                repeated,
            )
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
            if late.is_none() && !multilingual {
                break;
            }
        }
        start = end;
    }
    clue
}
