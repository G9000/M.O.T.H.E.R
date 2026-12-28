//! Match a dated event in one statement, or in a pair of adjacent
//! statements that explicitly introduce and repeat the same event.
use super::{
    Claim, Field, Owner, SENTENCE_END, TERMS,
    account::{self, Statement},
    calendar, detail, heading,
    phrasing::{prefix, suffix, without_article},
    qualified, term_row,
};

mod rescheduled;
#[cfg(test)]
mod tests;
mod value;

pub(super) fn valid_date(text: &str) -> bool {
    value::valid(text)
}

pub(super) fn question(q: &str) -> Option<(Owner<&str>, &str, Field)> {
    let start = |text| suffix(text, " start| begin| take place");
    let when = prefix(
        q,
        concat!(
            "when is |cuándo es |cuándo será |",
            "quand a lieu |quand aura lieu |quand est |wann ist |quando é |quando será |",
            "bila |bilakah "
        ),
    )
    .or_else(|| start(q.strip_prefix("when does ")?))
    .or_else(|| {
        suffix(
            q,
            concat!(
                "はいつですか|はいつ|是什么时候|是什麼時候|在什么时候|在什麼時候|",
                "는 언제야|은 언제야|는 언제예요|은 언제예요|เมื่อไหร่"
            ),
        )
    });
    let (phrase, field) = if let Some(text) = rescheduled::question(q) {
        (text, Field::RescheduledDate)
    } else if let Some(text) = when {
        (text, Field::When)
    } else if let Some(text) = prefix(
        q,
        concat!(
            "what time is |at what time is |a qué hora es |à quelle heure a lieu |",
            "um wie viel uhr ist |a que horas é |pukul berapa "
        ),
    )
    .or_else(|| start(prefix(q, "what time does |at what time does ")?))
    .or_else(|| suffix(q, "は何時ですか|是几点|是幾點|는 몇 시야|은 몇 시야|กี่โมง"))
    {
        (text, Field::EventTime)
    } else {
        let text = prefix(
            q,
            concat!(
                "what date is |on what date is |what is the date of |qué fecha es |en qué fecha es |",
                "à quelle date a lieu |à quelle date aura lieu |an welchem datum ist |",
                "em que data é |qual é a data de |apakah tarikh |pada tarikh berapa "
            ),
        )
        .or_else(|| suffix(q, "は何月何日ですか|是几号|是幾號|是哪一天|는 며칠이야|은 며칠이야|는 몇 월 며칠이에요|은 몇 월 며칠이에요|วันที่เท่าไหร่|วันที่เท่าไร"))?;
        (text, Field::EventDate)
    };
    let (owner, object) = heading(phrase)?;
    let topic = term_row(TERMS, object)?.split(['\t', '|']).next()?;
    matches!(
        topic,
        "exam"
            | "meeting"
            | "class"
            | "rehearsal"
            | "workshop"
            | "job interview"
            | "deadline"
            | "conference"
            | "festival"
            | "move"
            | "breakfast"
            | "lunch"
            | "dinner"
            | "party"
            | "concert"
            | "birthday"
            | "wedding"
            | "wedding anniversary"
            | "graduation ceremony"
            | "vacation"
            | "trip"
            | "reservation"
            | "doctor's appointment"
            | "dentist appointment"
    )
    .then_some((owner, object, field))
}

fn answer(rest: &str, field: Field) -> Option<&'static str> {
    if let Some(value) = with_venue(rest) {
        return (field == Field::When || field == value).then_some(value.label());
    }
    if date_and_time(rest) {
        return Some(if field == Field::EventTime {
            Field::EventTime.label()
        } else {
            Field::EventDate.label()
        });
    }
    if field != Field::EventTime && dated(rest) {
        return Some(Field::EventDate.label());
    }
    if field == Field::EventDate {
        return None;
    }
    if field == Field::When && calendar::weekday(rest) {
        return Some(Field::Weekday.label());
    }
    if rest
        .split_once(" at ")
        .is_some_and(|(day, time)| calendar::weekday(day) && super::interval::time(time))
        || rest.split_once(" on ").is_some_and(|(time, day)| {
            time_only(time) && (calendar::weekday(&format!(" is on {day}")) || valid_date(day))
        })
    {
        return Some(Field::EventTime.label());
    }
    time_only(rest).then_some(Field::EventTime.label())
}

fn time_only(rest: &str) -> bool {
    [
        (concat!(" is at | starts at | begins at | es a las | es a la | empieza a las | comienza a las |",
            " est à | a lieu à | commence à | é às | começa às | ist um | beginnt um |",
            " pada pukul | bermula pada pukul |เวลา|เริ่มเวลา|เริ่มตอน"), ""),
        ("は", "です|に始まります|に始まる|からです"),
        ("是|在|将于|將於", "开始|開始|"),
        ("는 |은 ", "입니다|에 시작합니다|에 시작해요"),
    ].into_iter().any(|(head, tail)| {
        prefix(rest, head).and_then(|s| suffix(s, tail)).is_some_and(super::interval::time)
    })
}

/// When the place and time are both given, require a complete event
/// predicate plus a single location. Keep the entire sentence as evidence.
pub(super) fn with_venue(rest: &str) -> Option<Field> {
    if rest.len() > 256 {
        return None;
    }
    for (at, _) in rest.match_indices(' ').skip(1) {
        let (first, second) = rest.split_at(at);
        if prefix(second, " at | in | en | à | au | em | di ").is_some_and(super::schedule::place)
        {
            if dated(first) {
                return Some(Field::EventDate);
            }
            if time_only(first) {
                return Some(Field::EventTime);
            }
            if calendar::weekday(first) {
                return Some(Field::Weekday);
            }
        }
        if let Some(day) = prefix(second, " on | el | le | am | pada ")
            && valid_date(day)
            && super::schedule::plain_venue(first)
        {
            return Some(Field::EventDate);
        }
    }
    None
}

// Validate both values even when only one was requested. A conjunction or
// second event must never supply a clock for the first event's date.
fn date_and_time(rest: &str) -> bool {
    const FORMS: &[(&str, &str, &str)] = &[
        (
            " is on | will be on | takes place on | begins on | starts on | is set for ",
            " at ",
            "",
        ),
        (
            " es el | será el | tendrá lugar el | se celebra el | empieza el | comienza el ",
            " a las | a la ",
            "",
        ),
        (
            " a lieu le | aura lieu le | est le | est prévu le | est prévue le | commence le ",
            " à ",
            "",
        ),
        (" findet am ", " um ", " statt"),
        (" ist am | beginnt am ", " um ", ""),
        (
            " é em | será em | é no dia | será no dia | começa em ",
            " às ",
            "",
        ),
        (" pada | diadakan pada | bermula pada ", " pukul ", ""),
        ("จัดวันที่|จัดขึ้นวันที่|ตรงกับวันที่|คือวันที่|วันที่", "เวลา", ""),
        ("は", "日", "に始まります|に始まる|です|からです"),
        (
            "在|是在|是|定于|定於|将于|將於",
            "日",
            "开始|開始|举行|舉行|",
        ),
        ("은 |는 ", "일", "입니다|에 시작합니다|에 시작해요"),
    ];
    FORMS.iter().any(|&(before, joins, after)| {
        let Some(values) = prefix(rest, before).and_then(|s| suffix(s, after)) else {
            return false;
        };
        joins.split('|').any(|join| {
            let Some((at, _)) = values.split_once(join) else {
                return false;
            };
            let end = at.len() + join.len();
            let date = if matches!(join, "日" | "일") {
                &values[..end]
            } else {
                at
            };
            valid_date(date) && super::interval::time(&values[end..])
        })
    })
}

fn dated(rest: &str) -> bool {
    let clause = [
        " and ",
        " y ",
        " et ",
        " und ",
        " e ",
        " dan ",
        "และ",
        "，",
        "、",
    ]
    .iter()
    .filter_map(|marker| rest.split_once(marker))
    .min_by_key(|(before, _)| before.len());
    let date = match clause {
        Some((_, tail))
            if tail.trim().is_empty()
                || tail.contains(char::is_numeric)
                || tail
                    .split(|c: char| !c.is_alphabetic())
                    .any(|w| value::month(w).is_some())
                || !matches!(calendar::clause(tail), calendar::Day::Absent)
                || super::qualification::supersedes(tail) =>
        {
            return false;
        }
        Some((before, _)) => before,
        None => rest,
    };
    [
        (
            " is on | will be on | takes place on | begins on | starts on | is set for ",
            "",
        ),
        (" es el | será el | tendrá lugar el | se celebra el | empieza el | comienza el ", ""),
        (
            " a lieu le | aura lieu le | est le | est prévu le | est prévue le | commence le ",
            "",
        ),
        (" findet am ", " statt"),
        (
            " ist am | beginnt am | é em | será em | é no dia | será no dia | começa em | pada | diadakan pada | bermula pada ",
            "",
        ),
        ("は", "です|だ|にあります|に行われます|に開催されます|"),
        ("在|是在|是|定于|定於|将于|將於", "举行|舉行|开始|開始|"),
        ("은 |는 ", "입니다|이다|이에요|에 열립니다|"),
        ("จัดวันที่|จัดขึ้นวันที่|ตรงกับวันที่|คือวันที่|วันที่", ""),
    ]
    .into_iter()
    .any(|(before, after)| {
        prefix(date, before)
            .and_then(|s| suffix(s, after))
            .is_some_and(valid_date)
    })
}

fn unowned<'a>(text: &'a str, entry: &str) -> Option<&'a str> {
    let noun = without_article(text.strip_prefix("the ").unwrap_or(text));
    entry
        .split(['\t', '|'])
        .filter_map(|word| noun.strip_prefix(word))
        .min_by_key(|s| s.len())
}

fn introduces(text: &str, owner: Owner<&str>, entry: &str) -> bool {
    let Owner::Named(who) = owner else {
        return false;
    };
    let Some(tail) = text.strip_prefix(who) else {
        return false;
    };
    if super::phrasing::has_item(tail, entry).is_some_and(|(_, rest)| rest.is_empty()) {
        return true;
    }
    if let Some(noun) = prefix(tail, "は|には|는 |은 ")
        .and_then(|s| suffix(s, "があります|がある|이 있다|가 있다|이 있어요|가 있어요"))
        && entry.split(['\t', '|']).any(|term| term == noun)
    {
        return true;
    }
    match entry.split(['\t', '|']).next() {
        Some("move") => moving(tail),
        Some("wedding") => matches!(
            tail,
            " is getting married"
                | " se casa"
                | " se marie"
                | " heiratet"
                | " vai se casar"
                | "は結婚します"
                | "要结婚"
                | "要結婚"
                | "는 결혼한다"
                | "은 결혼한다"
                | " akan berkahwin"
                | "จะแต่งงาน"
        ),
        _ => false,
    }
}

fn scheduled(text: &str, owner: Owner<&str>, entry: &str, field: Field) -> Option<&'static str> {
    let Owner::Named(actor) = owner else {
        return None;
    };
    let tail = text.strip_prefix(actor)?;
    let (predicate, rest) = super::phrasing::has_item(tail, entry).or_else(|| {
        let topic = entry.split(['\t', '|']).next()?;
        let forms = match topic {
            "wedding" => [" is getting married", " se casa", " se marie"],
            "move" => [" is moving house", " se muda", " déménage"],
            _ => return None,
        };
        forms
            .into_iter()
            .zip([" is", " es", " a lieu"])
            .find_map(|(verb, p)| Some((p, tail.strip_prefix(verb)?)))
    })?;
    answer(&format!("{predicate}{rest}"), field)
}

fn moving(tail: &str) -> bool {
    let place = prefix(
        tail,
        concat!(
            " is moving to | is relocating to | se muda a | se muda al | se traslada a |",
            " déménage à | déménage au | vai se mudar para | muda-se para | berpindah ke |",
            " pindah ke |要搬到|要搬去|搬到|จะย้ายไป|ย้ายไป"
        ),
    )
    .or_else(|| prefix(tail, " zieht nach | zieht in ")?.strip_suffix(" um"))
    .or_else(|| {
        prefix(tail, "は|が|는 |은 ").and_then(|s| {
            suffix(
                s,
                "に引っ越します|へ引っ越します|に引っ越す|으로 이사한다|로 이사한다",
            )
        })
    });
    place.is_some_and(|s| {
        !s.is_empty()
            && s.contains(char::is_alphabetic)
            && ![" and ", " y ", " und ", " et ", " e ", " dan "]
                .iter()
                .any(|c| s.contains(c))
    })
}

fn sentences(story: &str) -> impl Iterator<Item = &str> {
    let ends = story.match_indices(SENTENCE_END).filter_map(|(at, stop)| {
        let end = at + stop.len();
        if stop == "."
            && story[..at].ends_with(char::is_numeric)
            && let Some(next) = story[end..].split_whitespace().next()
            && value::month(&next.trim_end_matches('.').to_lowercase()).is_some()
        {
            return None;
        }
        Some(end)
    });
    ends.chain(std::iter::once(story.len()))
        .scan(0, |start, end| {
            let text = &story[*start..end];
            *start = end;
            Some(text)
        })
}

pub(super) fn standalone(body: &str, owner: &str, entry: &str, field: Field) -> Claim {
    collect(body, Owner::Named(owner), entry, field, false)
}

pub(super) fn locate(body: &str, owner: Owner<&str>, entry: &str, field: Field) -> Claim {
    collect(body, owner, entry, field, true)
}

fn collect(body: &str, owner: Owner<&str>, entry: &str, field: Field, links: bool) -> Claim {
    if matches!(
        field,
        Field::RescheduledDate | Field::When | Field::EventDate
    ) && let Some(claim) = rescheduled::locate(body, owner, entry, links)
    {
        return claim;
    }
    if field == Field::RescheduledDate {
        return Claim::Review("missing_attribute");
    }
    account::inspect(body, sentences, |text| {
        let subject = detail(text, owner, entry);
        let reference = unowned(text, entry);
        // In a complete Portuguese date predicate, "no" introduces a day.
        // Preserve all other qualifiers, including a negation before it.
        let rest = subject.or(reference);
        let marked = if let Some(predicate) = rest
            && let Some(day) = prefix(predicate, " é no dia | será no dia ")
        {
            qualified(&text[..text.len() - predicate.len()]) || qualified(day)
        } else {
            qualified(text)
        };
        if marked {
            Statement::Disputed
        } else if let Some(kind) = subject
            .and_then(|s| answer(s, field))
            .or_else(|| scheduled(text, owner, entry, field))
        {
            Statement::Direct(kind)
        } else if let Some(kind) = reference.and_then(|s| answer(s, field)) {
            Statement::Refers(kind)
        } else if rest.is_some() && text.contains(char::is_numeric) {
            Statement::Disputed
        } else if links && introduces(text, owner, entry) {
            Statement::Introduces
        } else {
            Statement::Other
        }
    })
}
