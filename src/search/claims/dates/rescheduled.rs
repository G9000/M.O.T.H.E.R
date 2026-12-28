//! A replacement date must be explicit. A cancellation can accompany it
//! only if it names a different, valid calendar day.
use super::{Claim, Field, Owner, detail, prefix, qualified, sentences, suffix, value};
use crate::search::claims::{canonical, narrative};

pub(super) fn question(q: &str) -> Option<&str> {
    prefix(
        q,
        "what date was |what day was |when was |to what date was ",
    )
    .and_then(|s| {
        suffix(
            s,
            " moved to| rescheduled to| rescheduled for| postponed to",
        )
    })
    .or_else(|| {
        let q = q.strip_suffix('了').unwrap_or(q);
        let stem = suffix(q, "哪一天|哪天|几号|幾號|什么时候|什麼時候")?;
        suffix(stem, "改期到|改到|推迟到|推遲到|延期到|改为|改為")
    })
}

fn proper(word: &str) -> bool {
    word.starts_with(char::is_uppercase)
        && word.chars().nth(1).is_some()
        && word.chars().all(char::is_alphabetic)
}

// A short heading can identify a full name in the account. Require a
// single proper surname and a possessive attached to that surname.
fn full_name<'a>(raw: &str, text: &'a str, owner: Owner<&str>, entry: &str) -> Option<&'a str> {
    let Owner::Named(name) = owner else {
        return None;
    };
    let (actor, _) = raw.split_once(['\'', '’'])?;
    let (first, last) = actor.split_once(' ')?;
    if !proper(first) || !proper(last) || canonical(first) != name {
        return None;
    }
    detail(text, Owner::Named(&canonical(actor)), entry)
}

fn replacement(raw: &str, rest: &str) -> Option<(u32, u32)> {
    let date = prefix(
        rest,
        concat!(
            " moved to | was moved to | has moved to | has been moved to |",
            " was rescheduled for | was rescheduled to | has been rescheduled for |",
            "改期到|改到|已改到|改为|改為|已改为|已改為|延期到|推迟到|推遲到"
        ),
    )?;
    if let Some((day, _)) = date.split_once(" at ") {
        let (_, place) = raw.split_once(" at ")?;
        let place = place.strip_prefix("the ").unwrap_or(place);
        let (name, kind) = place.rsplit_once(' ')?;
        if !matches!(
            canonical(kind).as_str(),
            "clinic" | "hospital" | "office" | "centre" | "center" | "hall" | "theater" | "theatre"
        ) || !(1..=3).contains(&name.split_whitespace().count())
            || !name.split_whitespace().all(proper)
        {
            return None;
        }
        return value::day_month(day);
    }
    value::day_month(date)
}

fn cancelled(raw: &str) -> Option<(u32, u32)> {
    let text = canonical(raw.trim().trim_end_matches(['.', '。']));
    let date = text
        .strip_prefix("the ")
        .and_then(|s| suffix(s, " slot was cancelled| slot was canceled| slot has been cancelled| slot has been canceled"))
        .or_else(|| suffix(&text, "的时段已取消|的時段已取消|的预约已取消|的預約已取消"))?;
    value::day_month(date)
}

pub(super) fn locate(body: &str, owner: Owner<&str>, entry: &str, links: bool) -> Option<Claim> {
    let (offset, story) = narrative(body);
    let start = offset + story.len() - story.trim_start().len();
    let story = story.trim_start();
    let mut clauses = sentences(story).filter(|s| !s.trim().is_empty());
    let first = clauses.next()?;
    let raw = first.trim().trim_end_matches(['.', '。']);
    let raw = match raw.split_once([':', '：']) {
        Some((label, rest))
            if matches!(canonical(label).as_str(), "correction" | "更正" | "修正") =>
        {
            rest.trim_start()
        }
        _ => raw,
    };
    let text = canonical(raw);
    if qualified(&text) {
        return None;
    }
    let rest = detail(&text, owner, entry).or_else(|| {
        if links {
            full_name(raw, &text, owner, entry)
        } else {
            None
        }
    })?;
    let day = replacement(raw, rest)?;
    if let Some(prior) = clauses.next()
        && (cancelled(prior)? == day || clauses.next().is_some())
    {
        return None;
    }
    Some(Claim::Direct {
        start,
        end: start + first.len(),
        kind: Field::EventDate.label(),
        name_match: None,
    })
}
