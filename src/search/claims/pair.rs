//! Resolve two explicit questions separately. A competing account of one
//! property must not disqualify the only account of a different property.
use super::{Claim, JOURNAL, Owner, Property, Query, Record, TERMS, dialogue, eligible, property};

pub(super) fn parse(text: &str) -> Option<[Property<'_>; 2]> {
    let (first, second) = [" and ", " y ", " et ", " und ", " e ", " dan ", "？", "? "]
        .into_iter()
        .find_map(|sep| text.split_once(sep).filter(|(_, s)| !s.trim().is_empty()))?;
    let parts = [
        property(TERMS, first.trim_end_matches(','))?,
        property(TERMS, second)?,
    ];
    // Each half must identify its own owner and known object. Do not
    // inherit the first person, resolve pronouns or guess an omitted noun.
    for part in &parts {
        let Owner::Named(who) = &part.subject else {
            return None;
        };
        if !part.entry.contains('\t') || !super::account::explicit_actor(who.literal()) {
            return None;
        }
    }
    Some(parts)
}

pub(super) fn include(query: &Query, records: &mut [Record], parts: [Property<'_>; 2]) {
    let mut answers = [None, None];
    let mut counts = [0, 0];
    for (index, r) in records.iter().enumerate() {
        if !query.includes(r)
            || r.value["kind"] != "memory"
            || !matches!(
                r.value["basis"].as_str(),
                Some("owner_statement" | "source")
            )
        {
            continue;
        }
        let title = r.value["title"].as_str().unwrap_or_default();
        let body = r.value["content"].as_str().unwrap_or_default();
        if !eligible(title, body, JOURNAL) {
            continue;
        }
        for (i, part) in parts.iter().enumerate() {
            if let Some(claim @ Claim::Direct { .. }) = part.find(title, body) {
                counts[i] += 1;
                answers[i] = Some((index, claim));
            }
        }
    }
    for (answer, count) in answers.into_iter().zip(counts) {
        if count != 1 {
            continue;
        }
        let Some((index, claim)) = answer else {
            continue;
        };
        let r = &mut records[index];
        r.literal = true;
        if let Some(dialogue::Support::Claim(Claim::Direct {
            start,
            end,
            kind,
            name_match,
        })) = &mut r.support
            && let Claim::Direct {
                start: a, end: b, ..
            } = claim
        {
            *start = (*start).min(a);
            *end = (*end).max(b);
            *kind = "multiple_properties";
            *name_match = None;
        } else {
            r.support = Some(dialogue::Support::Claim(claim));
        }
    }
}
