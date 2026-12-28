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

/// A recurring time can qualify an assertion without answering a question
/// about a particular weekday. Consume the entire list of days.
pub(super) fn recurrence(text: &str) -> bool {
    if matches!(
        text,
        " every day"
            | " todos los días"
            | " tous les jours"
            | " täglich"
            | " todos os dias"
            | " setiap hari"
            | "ทุกวัน"
            | "毎日"
            | "每天"
            | "매일"
    ) {
        return true;
    }
    CALENDARS.iter().any(|&(_, _, days, position)| {
        let (lead, join, before, after) = match position {
            After(forms) => (forms, " and | y | et | und | e | dan ", "", ""),
            Japanese => ("毎週", "と", "", "曜日"),
            Korean => ("매주 ", "과 |와 ", "", "요일"),
            Chinese => ("每", "和|、", "星期|周|週", ""),
            Thai => ("ทุก", "และ", "วัน", ""),
        };
        let Some(list) = prefix(text, lead) else {
            return false;
        };
        let day = |s: &str| {
            let Some(word) = prefix(s, before).and_then(|s| s.strip_suffix(after)) else {
                return false;
            };
            days.split('|').any(|d| {
                word == d || matches!(position, After(_)) && word.strip_suffix('s') == Some(d)
            })
        };
        day(list)
            || join
                .split('|')
                .any(|link| list.split_once(link).is_some_and(|(a, b)| day(a) && day(b)))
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
    positions: Vec<(Position, u8)>,
}

static WEEK: LazyLock<Option<Week>> = LazyLock::new(|| {
    let mut labels = Vec::new();
    let mut positions = Vec::new();
    for &(_, _, days, position) in CALENDARS {
        // The Portuguese weekend takes a different article. Chinese has
        // two forms of Sunday. All other rows run from Monday to Sunday.
        let offset = if days == "sábado|domingo" { 5 } else { 0 };
        for (index, day) in days.split('|').enumerate() {
            let mask = 1 << (index + offset).min(6);
            let mut add = |word: String| {
                labels.push(word);
                positions.push((position, mask));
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
    tail = prefix(tail, " morning| afternoon| evening| night").unwrap_or(tail);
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

/// A frequency can appear between the actor and the place. Require an
/// entire calendar expression so a relative, modal or quotation cannot fit.
pub(super) fn frequency(text: &str) -> bool {
    if matches!(text, "每天" | "每日" | "每周" | "每週" | "每月" | "每年") {
        return true;
    }
    let Some(day) =
        suffix(text, "一|二|三|四|五|六|日|天").and_then(|d| suffix(d, "周|週|星期|礼拜|禮拜"))
    else {
        return false;
    };
    if matches!(day, "每" | "每个" | "每個") {
        return true;
    }
    let Some(ordinal) = prefix(day, "每月|每个月|每個月") else {
        return false;
    };
    let ordinal = ordinal.strip_prefix('的').unwrap_or(ordinal);
    let ordinal = suffix(ordinal, "个|個").unwrap_or(ordinal);
    ordinal.strip_prefix('第').is_some_and(|n| {
        matches!(
            n,
            "一" | "二" | "三" | "四" | "五" | "1" | "2" | "3" | "4" | "5"
        )
    })
}

pub(super) fn clause(text: &str) -> Day<'_> {
    let Some(week) = WEEK.as_ref() else {
        return Day::Unclear;
    };
    let mut day = None;
    let mut found = None;
    for m in week.matcher.find_overlapping_iter(text) {
        let (position, _) = week.positions[m.pattern().as_usize()];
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

/// A different weekday can disprove a proposed match. Its presence alone
/// cannot establish what happened or who was involved.
pub(in crate::search) fn weekdays(text: &str) -> u8 {
    let Some(week) = WEEK.as_ref() else { return 0 };
    let mut result = 0;
    for m in week.matcher.find_overlapping_iter(text) {
        let (position, mask) = week.positions[m.pattern().as_usize()];
        if matches!(position, After(_)) {
            let tail = &text[m.end()..];
            if text[..m.start()].ends_with(char::is_alphabetic)
                || tail
                    .strip_prefix('s')
                    .unwrap_or(tail)
                    .starts_with(char::is_alphabetic)
            {
                continue;
            }
        }
        result |= mask;
    }
    result
}

#[test]
fn weekday_labels_align_across_scripts_and_preserve_boundaries() {
    for (i, variants) in [
        "monday|segunda-feira|星期一",
        "tuesday|mardi|martes",
        "wednesday|水曜日",
        "thursday|목요일|donnerstag",
        "friday|sexta-feira|vendredi",
        "saturday|sábado|samedi",
        "sunday|domingo|星期天|星期日|日曜日",
    ]
    .iter()
    .enumerate()
    {
        for day in variants.split('|') {
            assert_eq!(weekdays(day), 1 << i, "{day}");
        }
    }
    assert_eq!(weekdays("mondays and tuesdays"), 3);
    assert_eq!(weekdays("sundayland amontag"), 0);
}
