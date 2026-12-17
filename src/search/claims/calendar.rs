//! One calendar for nominal claims and verbal accounts. A day belongs
//! to a verb only when the whole remaining clause parses independently.
use super::phrasing::{prefix, suffix};
use crate::search::attribute::clock_token;
use aho_corasick::AhoCorasick;
use std::{borrow::Cow, sync::LazyLock};
use unicode_script::{Script, UnicodeScript};

#[derive(Clone, Copy)]
enum Position {
    After(&'static str),
    Japanese,
    Chinese,
    Korean,
    Thai,
}

use Position::*;

/// The first two fields surround a bare day in a direct statement.
/// The last field describes a temporal adjunct in an active sentence.
const CALENDARS: &[(&str, &str, &str, Position)] = &[
    (
        " is on ",
        "",
        "monday|tuesday|wednesday|thursday|friday|saturday|sunday",
        After(" on | every "),
    ),
    (
        " es el ",
        "",
        "lunes|martes|miércoles|jueves|viernes|sábado|domingo",
        After(" el | los | cada "),
    ),
    (
        " a lieu le ",
        "",
        "lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche",
        After(" le | tous les | chaque "),
    ),
    (
        " ist am ",
        "",
        "montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag",
        After(" jeden | am "),
    ),
    (
        " é na ",
        "",
        "segunda-feira|terça-feira|quarta-feira|quinta-feira|sexta-feira",
        After(" na | toda | cada "),
    ),
    (" é no ", "", "sábado|domingo", After(" no | todo | cada ")),
    (
        " pada hari ",
        "",
        "isnin|selasa|rabu|khamis|jumaat|sabtu|ahad",
        After(" setiap hari | pada hari "),
    ),
    ("は", "曜日です", "月|火|水|木|金|土|日", Japanese),
    ("在星期|是星期", "", "一|二|三|四|五|六|天|日", Chinese),
    ("은 |는 ", "요일이다", "월|화|수|목|금|토|일", Korean),
    ("วัน", "", "จันทร์|อังคาร|พุธ|พฤหัสบดี|ศุกร์|เสาร์|อาทิตย์", Thai),
];

pub(super) fn weekday(rest: &str) -> bool {
    CALENDARS.iter().any(|(start, end, days, _)| {
        prefix(rest, start)
            .and_then(|s| s.strip_suffix(end))
            .is_some_and(|value| days.split('|').any(|day| day == value))
    })
}

/// Changes can be reported separately from the original day. An unresolved
/// change keeps the whole account available for review.
pub(super) fn revised(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| {
        super::withdrawal(word)
            || matches!(
                word,
                "rescheduled"
                    | "moved"
                    | "changed"
                    | "suspended"
                    | "reprogramado"
                    | "reprogramada"
                    | "cambió"
                    | "aplazado"
                    | "supprimé"
                    | "déplacé"
                    | "déplacée"
                    | "changé"
                    | "verlegt"
                    | "geändert"
                    | "entfällt"
                    | "ausgefallen"
                    | "remarcado"
                    | "remarcada"
                    | "mudou"
                    | "adiado"
                    | "ditunda"
                    | "diubah"
                    | "dipindahkan"
            )
    }) || [
        "変更",
        "延期",
        "中止",
        "取り消",
        "キャンセル",
        "改期",
        "取消",
        "變更",
        "变更",
        "취소",
        "변경",
        "연기되",
        "เลื่อน",
        "เปลี่ยน",
        "ยกเลิก",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

struct Week {
    matcher: AhoCorasick,
    positions: Vec<Position>,
}

static WEEK: LazyLock<Option<Week>> = LazyLock::new(|| {
    let mut labels = Vec::new();
    let mut positions = Vec::new();
    for &(_, _, days, position) in CALENDARS {
        for day in days.split('|') {
            let mut add = |word: String| {
                labels.push(word);
                positions.push(position);
            };
            match position {
                Japanese => add(format!("{day}曜日")),
                Korean => add(format!("{day}요일")),
                Chinese => {
                    add(format!("星期{day}"));
                    add(format!("周{day}"));
                }
                Thai => add(format!("วัน{day}")),
                After(_) => add(day.to_owned()),
            }
        }
    }
    Some(Week {
        matcher: AhoCorasick::new(labels).ok()?,
        positions,
    })
});

/// A time can be followed by a short place phrase. Consume the entire
/// adjunct so a condition, another action or an invalid clock cannot hide.
fn clock_and_place(mut tail: &str) -> bool {
    if let Some(time) = prefix(tail, " at | a las | à | um | às | pada pukul | pukul ") {
        let end = time.find(' ').unwrap_or(time.len());
        let (clock, rest) = time.split_at(end);
        if let Some(place) = rest.strip_prefix(" uhr") {
            let hour = clock.len() <= 2
                && clock.bytes().all(|c| c.is_ascii_digit())
                && matches!(clock.parse::<u8>(), Ok(0..=23));
            if !clock_token(clock) && !hour {
                return false;
            }
            tail = place;
        } else if clock_token(clock) {
            tail = rest;
        }
    }
    for _ in 0..2 {
        if tail.is_empty() {
            return true;
        }
        let Some(place) = prefix(
            tail,
            concat!(
                " at the | in the | near the | by the | en la | en el | junto al | cerca de la |",
                " à la | au | dans le | dans la | près du | na | no | perto do | perto da |",
                " im | in der | am | beim | auf dem | in den | neben dem | neben der |",
                " hinter dem | vor dem | vor der | an der | di | dekat "
            ),
        ) else {
            return false;
        };
        let end = place.find(' ').unwrap_or(place.len());
        let (noun, rest) = place.split_at(end);
        if noun.is_empty() || !noun.chars().all(char::is_alphabetic) {
            return false;
        }
        tail = rest;
    }
    tail.is_empty()
}

fn japanese_hour(text: &str) -> bool {
    let digit = |c: char| {
        "一二三四五六七八九"
            .chars()
            .position(|d| d == c)
            .map(|i| i + 1)
    };
    let value = match text.chars().collect::<Vec<_>>().as_slice() {
        ['十'] => Some(10),
        ['十', c] => digit(*c).map(|n| n + 10),
        ['二', '十'] => Some(20),
        ['二', '十', c] => digit(*c).map(|n| n + 20),
        [c] if !c.is_ascii_digit() => digit(*c),
        _ if text.len() <= 2 && text.bytes().all(|b| b.is_ascii_digit()) => text.parse().ok(),
        _ => None,
    };
    value.is_some_and(|hour| hour < 24)
}

fn japanese_tail(tail: &str) -> Option<&str> {
    let time = tail.strip_prefix('の').unwrap_or(tail);
    let time = prefix(time, "午前|午後|朝|昼|夕方|夜|晩").unwrap_or(time);
    let mut rest = time;
    if let Some((hour, after)) = time.split_once('時') {
        if !japanese_hour(hour) {
            return None;
        }
        rest = after.strip_prefix('半').unwrap_or(after);
    }
    rest = prefix(rest, "から|に").unwrap_or(rest);
    rest = rest.strip_prefix('、').unwrap_or(rest);
    if let Some((place, action)) = rest.split_once('で') {
        if place.is_empty()
            || place.chars().count() > 32
            || !place.split('の').all(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| matches!(c.script(), Script::Han | Script::Katakana) || c == 'ー')
            })
        {
            return None;
        }
        rest = action;
    }
    Some(rest)
}

impl Position {
    fn remove<'a>(self, left: &'a str, right: &str) -> Option<Cow<'a, str>> {
        let (before, after) = match self {
            Japanese => {
                let before = left.strip_suffix("毎週").unwrap_or(left);
                if !before.ends_with(['は', 'が']) {
                    return None;
                }
                (before, japanese_tail(right)?)
            }
            Korean => {
                let before = left.strip_suffix("매주 ").unwrap_or(left);
                suffix(before, "은 |는 |이 |가 ")?;
                (before, prefix(right, "에 | ")?)
            }
            Chinese => (suffix(left, "每|在").unwrap_or(left), right),
            Thai if right.is_empty() => {
                return Some(Cow::Borrowed(left.strip_suffix("ทุก").unwrap_or(left)));
            }
            Thai => return None,
            After(forms) => {
                let before = suffix(left, forms)?;
                let tail = right.strip_prefix('s').unwrap_or(right);
                if clock_and_place(tail) {
                    return Some(Cow::Borrowed(before));
                }
                // A day between verb and object leaves the complete object
                // for the next stage. Extra clauses cannot be discarded.
                if !tail.starts_with(' ') {
                    return None;
                }
                (before, tail)
            }
        };
        Some(Cow::Owned(format!("{before}{after}")))
    }
}

pub(super) enum Day<'a> {
    Absent,
    Unclear,
    Dated(Cow<'a, str>),
}

pub(super) fn clause(text: &str) -> Day<'_> {
    let Some(week) = WEEK.as_ref() else {
        return Day::Unclear;
    };
    let mut day = None;
    let mut found = None;
    for m in week.matcher.find_overlapping_iter(text) {
        let position = week.positions[m.pattern().as_usize()];
        let left = &text[..m.start()];
        let right = &text[m.end()..];
        if matches!(position, After(_))
            && (left.ends_with(char::is_alphabetic)
                || right
                    .strip_prefix('s')
                    .unwrap_or(right)
                    .starts_with(char::is_alphabetic))
        {
            continue;
        }
        // Some languages share the spelling of a day. They may supply
        // alternative forms at one position, never a second day.
        if day.replace(m.start()).is_some_and(|at| at != m.start()) {
            return Day::Unclear;
        }
        if found.is_none() {
            found = position.remove(left, right);
        }
    }
    if day.is_none() {
        Day::Absent
    } else {
        found.map_or(Day::Unclear, Day::Dated)
    }
}
