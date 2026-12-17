//! Match a dated event in one statement, or in a pair of adjacent
//! statements that explicitly introduce and repeat the same event.
use super::{
    Claim, Field, Owner, SENTENCE_END, TERMS,
    account::{self, Statement},
    calendar, detail, heading,
    phrasing::{prefix, suffix, without_article},
    qualified, term_row,
};

#[cfg(test)]
mod tests;
mod value;

pub(super) fn question(q: &str) -> Option<(Owner<&str>, &str, Field)> {
    let when = prefix(
        q,
        concat!(
            "when is |cuándo es |cuándo será |",
            "quand a lieu |quand aura lieu |quand est |wann ist |quando é |quando será |",
            "bila |bilakah "
        ),
    )
    .or_else(|| {
        suffix(
            q,
            concat!(
                "はいつですか|はいつ|是什么时候|是什麼時候|在什么时候|在什麼時候|",
                "는 언제야|은 언제야|는 언제예요|은 언제예요|เมื่อไหร่"
            ),
        )
    });
    let (phrase, field) = if let Some(text) = when {
        (text, Field::When)
    } else if let Some(text) = prefix(
        q,
        concat!(
            "what time is |at what time is |a qué hora es |à quelle heure a lieu |",
            "um wie viel uhr ist |a que horas é |pukul berapa "
        ),
    )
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
    )
    .then_some((owner, object, field))
}

fn answer(rest: &str, field: Field) -> Option<&'static str> {
    if field != Field::EventTime && dated(rest) {
        return Some(Field::EventDate.label());
    }
    if field == Field::EventDate {
        return None;
    }
    if field == Field::When && calendar::weekday(rest) {
        return Some(Field::Weekday.label());
    }
    [
        (concat!(" is at | starts at | begins at | es a las | es a la | empieza a las | comienza a las |",
            " est à | a lieu à | commence à | é às | começa às | ist um | beginnt um |",
            " pada pukul | bermula pada pukul |เวลา|เริ่มเวลา|เริ่มตอน"), ""),
        ("は", "です|に始まります|に始まる|からです"),
        ("是|在|将于|將於", "开始|開始|"),
        ("는 |은 ", "입니다|에 시작합니다|에 시작해요"),
    ].into_iter().any(|(head, tail)| {
        prefix(rest, head).and_then(|s| suffix(s, tail)).is_some_and(super::interval::time)
    }).then_some(Field::EventTime.label())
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
            .is_some_and(value::valid)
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
    if let Some(noun) = prefix(
        tail,
        concat!(
            " has a | has an | tiene un | tiene una | a un | a une | hat ein | hat eine |",
            " tem um | tem uma | ada | mempunyai |有|将有|將有|มี"
        ),
    ) && entry.split(['\t', '|']).any(|term| term == noun)
    {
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
        } else if let Some(kind) = subject.and_then(|s| answer(s, field)) {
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
