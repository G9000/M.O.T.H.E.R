//! Clock and meeting claims need the requested predicate and a value in
//! its own clause. Never borrow the time of a different event or a source.
use super::{Field, valid_name};
use crate::search::attribute::clock_token;

/// Keep the activity when translating a class. Matching the word "lesson"
/// alone cannot establish that it is the same one.
pub(super) fn lesson(noun: &str) -> Option<&str> {
    ["clase de ", "cours de ", "aula de ", "kelas ", "บทเรียน"]
        .iter()
        .find_map(|s| noun.strip_prefix(s))
        .or_else(|| {
            [
                " lesson",
                " class",
                "unterricht",
                "のレッスン",
                "の授業",
                "课",
                "課",
                " 수업",
            ]
            .iter()
            .find_map(|s| noun.strip_suffix(s))
        })
        .filter(|s| !s.is_empty())
}

pub(super) fn weekday(rest: &str) -> bool {
    let days = [
        (
            " is on ",
            "",
            "monday|tuesday|wednesday|thursday|friday|saturday|sunday",
        ),
        (
            " es el ",
            "",
            "lunes|martes|miércoles|jueves|viernes|sábado|domingo",
        ),
        (
            " a lieu le ",
            "",
            "lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche",
        ),
        (
            " ist am ",
            "",
            "montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag",
        ),
        (
            " é na ",
            "",
            "segunda-feira|terça-feira|quarta-feira|quinta-feira|sexta-feira",
        ),
        (" é no ", "", "sábado|domingo"),
        (
            " pada hari ",
            "",
            "isnin|selasa|rabu|khamis|jumaat|sabtu|ahad",
        ),
        ("は", "曜日です", "月|火|水|木|金|土|日"),
        ("在星期", "", "一|二|三|四|五|六|天|日"),
        ("是星期", "", "一|二|三|四|五|六|天|日"),
        ("은 ", "요일이다", "월|화|수|목|금|토|일"),
        ("는 ", "요일이다", "월|화|수|목|금|토|일"),
        ("วัน", "", "จันทร์|อังคาร|พุธ|พฤหัสบดี|ศุกร์|เสาร์|อาทิตย์"),
    ];
    days.iter().any(|(before, after, options)| {
        rest.strip_prefix(before)
            .and_then(|s| s.strip_suffix(after))
            .is_some_and(|value| options.split('|').any(|day| day == value))
    })
}

pub(super) fn hours(rest: &str, field: Field) -> bool {
    let (prefixes, suffixes): (&[&str], &[(&str, &str)]) = match field {
        Field::Opens => (
            &[
                " opens at ",
                " abre a las ",
                " abre a la ",
                " ouvre à ",
                " abre às ",
                " dibuka pada pukul ",
                " buka pukul ",
                " dibuka pukul ",
                "เปิดเวลา",
            ],
            &[
                (" öffnet um ", " uhr"),
                ("", "开门"),
                ("", "開門"),
                ("は", "に開きます"),
                ("는 ", "에 문을 연다"),
                ("은 ", "에 문을 연다"),
            ],
        ),
        Field::Closes => (
            &[
                " closes at ",
                " cierra a las ",
                " cierra a la ",
                " ferme à ",
                " fecha às ",
                " ditutup pada pukul ",
                " tutup pukul ",
                " ditutup pukul ",
                "ปิดเวลา",
            ],
            &[
                (" schließt um ", " uhr"),
                ("", "关门"),
                ("", "關門"),
                ("は", "に閉まります"),
                ("는 ", "에 문을 닫는다"),
                ("은 ", "에 문을 닫는다"),
            ],
        ),
        _ => return false,
    };
    if suffixes.iter().any(|(before, after)| {
        rest.strip_prefix(before)
            .and_then(|s| s.strip_suffix(after))
            .is_some_and(|s| clock_token(s.trim()))
    }) {
        return true;
    }
    let Some(value) = prefixes.iter().find_map(|p| rest.strip_prefix(p)) else {
        return false;
    };
    let mut tokens = value.split_whitespace();
    let Some(time) = tokens.next() else {
        return false;
    };
    if !clock_token(time) {
        return false;
    }
    let weekday = |v: Option<&str>| {
        matches!(
            v,
            Some(
                "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            )
        )
    };
    let mut next = tokens.next();
    if next == Some("from")
        && weekday(tokens.next())
        && tokens.next() == Some("to")
        && weekday(tokens.next())
    {
        next = tokens.next();
    }
    match next {
        None => true,
        Some("and")
            if tokens.next() == Some("is")
                && tokens.next() == Some("closed")
                && tokens.next() == Some("on") =>
        {
            weekday(tokens.next().map(|day| day.trim_end_matches('s'))) && tokens.next().is_none()
        }
        _ => false,
    }
}

pub(super) fn introduces(text: &str, owner: &str, topic: &str) -> bool {
    let Some((name, place)) = text
        .split_once(" runs ")
        .or_else(|| text.split_once(" owns "))
    else {
        return false;
    };
    if name.to_lowercase() != owner {
        let Some((first, last)) = name.split_once(' ') else {
            return false;
        };
        if first.to_lowercase() != owner
            || !last.starts_with(char::is_uppercase)
            || !last.chars().all(char::is_alphabetic)
        {
            return false;
        }
    }
    let place = place.strip_prefix("the ").unwrap_or(place);
    let (place, street) = place.split_once(" on ").unwrap_or((place, ""));
    let lower = place.to_lowercase();
    let Some(label) = lower.strip_suffix(topic) else {
        return false;
    };
    let proper =
        |word: &str| word.starts_with(char::is_uppercase) && word.chars().all(char::is_alphabetic);
    (label.is_empty() || label.ends_with(' '))
        && label.split_whitespace().count() <= 3
        && place
            .split_whitespace()
            .take(label.split_whitespace().count())
            .all(proper)
        && street.split_whitespace().count() <= 4
        && street.split_whitespace().all(proper)
        && !lower
            .split_whitespace()
            .any(|s| matches!(s, "and" | "or" | "his" | "her" | "their"))
}

fn location(value: &str) -> bool {
    let value = value.strip_prefix("the ").unwrap_or(value);
    (1..=4).contains(&value.split_whitespace().count())
        && value.split_whitespace().all(|part| {
            valid_name(part.trim_matches(['\'', '"', '‘', '’']))
                && !matches!(
                    part,
                    "or" | "and"
                        | "another"
                        | "somewhere"
                        | "unconfirmed"
                        | "nowhere"
                        | "unspecified"
                        | "undisclosed"
                )
        })
}

pub(super) fn venue(rest: &str) -> bool {
    [
        " meets at ",
        " is held at ",
        " is held in ",
        " se celebra en ",
        " a lieu à ",
        " acontece em ",
        " diadakan di ",
        "จัดที่",
    ]
    .iter()
    .filter_map(|s| rest.strip_prefix(s))
    .any(location)
        || [
            ("在", "举行"),
            ("在", "举办"),
            ("在", "舉行"),
            ("在", "舉辦"),
            ("は", "で開かれます"),
            (" findet in ", " statt"),
            ("는 ", "에서 열린다"),
            ("은 ", "에서 열린다"),
        ]
        .iter()
        .any(|(start, end)| {
            rest.strip_prefix(start)
                .and_then(|s| s.strip_suffix(end))
                .is_some_and(location)
        })
}

pub(super) fn hosts(text: &str, owner: &str, topic: &str) -> bool {
    let Some(rest) = text.strip_prefix(owner) else {
        return false;
    };
    if let Some(held) = rest
        .strip_prefix(" holds ")
        .or_else(|| rest.strip_prefix(" hosts "))
    {
        return ["the ", "her ", "his ", "their "]
            .iter()
            .filter_map(|p| {
                held.strip_prefix(p)?
                    .strip_prefix(topic)?
                    .strip_prefix(" at ")
            })
            .any(location);
    }
    if let Some(held) = rest.strip_prefix('在') {
        return ["举办", "举行", "舉辦", "舉行"].iter().any(|verb| {
            held.split_once(verb)
                .is_some_and(|(place, event)| event == topic && location(place))
        });
    }
    let Some((where_, action)) = rest
        .strip_prefix("는 ")
        .or_else(|| rest.strip_prefix("은 "))
        .and_then(|s| s.split_once("에서 "))
    else {
        return false;
    };
    let Some(verb) = action.strip_prefix(topic) else {
        return false;
    };
    let mut words = where_.split_whitespace();
    matches!(verb, "을 연다" | "를 연다" | "을 개최한다" | "를 개최한다")
        && words.next_back().is_some_and(location)
        && words.all(|word| {
            !word.contains(['，', ',', ';', '?', '？'])
                && !word.ends_with(['이', '가', '는', '은', '도', '와', '과', '을', '를'])
                && !word.ends_with("에서")
        })
}
