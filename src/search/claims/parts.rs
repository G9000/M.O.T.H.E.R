//! Match each clause to an original passage after ranking. The result
//! describes an existing suggestion and never selects an answer.
use super::{
    Claim, JOURNAL, Owner, Property, Query, Record, SENTENCE_END, SHORT, Subject, TERMS, account,
    can_compare, colour, dialogue, eligible, narrative, normalize_question, parse_property,
    payment, storage, transfer, transport,
};
use serde_json::{Value, json};
use std::ops::Range;

enum Part<'a> {
    Property(Property<'a>),
    Storage(storage::Request<'a>),
    Transfer(transfer::Request<'a>),
    Transport(transport::Request<'a>),
    Colour(colour::Request<'a>),
    Payment(payment::Request<'a>),
}

impl<'a> Part<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        let q = text.trim().trim_end_matches(',');
        storage::request(q)
            .map(Self::Storage)
            .or_else(|| transfer::request(q).map(Self::Transfer))
            .or_else(|| transport::request(q).map(Self::Transport))
            .or_else(|| colour::clause(q).map(Self::Colour))
            .or_else(|| payment::clause(q).map(Self::Payment))
            .or_else(|| {
                let p = parse_property(TERMS, q, Subject::possessive)?;
                let explicit = match &p.subject {
                    Owner::Writer => true,
                    Owner::Named(who) => account::explicit_actor(who.literal()),
                };
                (explicit && p.entry.contains('\t')).then_some(Self::Property(p))
            })
    }

    fn find(&self, title: &str, body: &str, owner: bool) -> Option<Claim> {
        match self {
            Self::Property(p)
                if body.len() <= p.limit() && (owner || !matches!(p.subject, Owner::Writer)) =>
            {
                p.find(title, body)
            }
            Self::Storage(s) if owner || !s.first_person() => s.locate(body),
            Self::Transfer(t) => t.locate(body),
            Self::Transport(t) => t.locate(body),
            Self::Colour(c) if owner || c.writers_item().is_none() => c.locate(body),
            Self::Payment(p) if owner || !p.first_person() => p.locate_part(body),
            _ => None,
        }
    }
}

fn parse(text: &str) -> Option<[Part<'_>; 2]> {
    [
        " and ", " y ", " et ", " und ", " e ", " dan ", "？", "?", ";", "；",
    ]
    .into_iter()
    .find_map(|sep| {
        let (first, second) = text.split_once(sep)?;
        if second.trim().is_empty() {
            return None;
        }
        let first = Part::parse(first)?;
        let second = Part::parse(second).or_else(|| {
            let Part::Colour(colour) = &first else {
                return None;
            };
            // Only the writer's own item can supply "it" in a payment question.
            payment::Request::follow_up(second, colour.writers_item()?).map(Part::Payment)
        })?;
        Some([first, second])
    })
}

struct Passage {
    ordinal: usize,
    span: Range<usize>,
    kind: &'static str,
}

pub(in crate::search) struct Parts([Option<Passage>; 2]);

impl Parts {
    pub(in crate::search) fn resolve(query: &Query, records: &[Record]) -> Option<Self> {
        if !can_compare(query) {
            return None;
        }
        let question = normalize_question(dialogue::core_question(&query.text));
        let parts = parse(&question)?;
        let mut answers = [None, None];
        let mut counts = [0, 0];
        for (ordinal, r) in records.iter().enumerate() {
            if !query.includes(r) || r.value["kind"] != "memory" || r.value["status"] != "active" {
                continue;
            }
            let owner = r.value["basis"] == "owner_statement";
            let title = r.value["title"].as_str().unwrap_or_default();
            let body = r.value["content"].as_str().unwrap_or_default();
            if (!owner && r.value["basis"] != "source")
                || !eligible(title, body, JOURNAL)
                || (body.len() > SHORT
                    && narrative(body)
                        .1
                        .split_inclusive(SENTENCE_END)
                        .any(|s| s.len() > SHORT))
            {
                continue;
            }
            for (i, part) in parts.iter().enumerate() {
                if counts[i] > 1 {
                    continue;
                }
                if let Some(Claim::Direct {
                    start, end, kind, ..
                }) = part.find(title, body, owner)
                {
                    let sentence = body.get(start..end)?.trim_end();
                    counts[i] += 1;
                    answers[i] = (counts[i] == 1).then_some(Passage {
                        ordinal,
                        span: start..start + sentence.len(),
                        kind,
                    });
                }
            }
            if counts.iter().all(|n| *n > 1) {
                return None;
            }
        }
        Some(Self(answers))
    }

    pub(in crate::search) fn annotate(
        &self,
        ordinal: usize,
        reason: &mut Value,
    ) -> Option<[Range<usize>; 2]> {
        let [first, second] = self
            .0
            .each_ref()
            .map(|p| p.as_ref().filter(|p| p.ordinal == ordinal));
        let one = first.or(second)?;
        let other = second.unwrap_or(one);
        let start = one.span.start.min(other.span.start);
        let end = one.span.end.max(other.span.end);
        let both = first.is_some() && second.is_some();
        let kind = if both {
            "multiple_properties"
        } else {
            one.kind
        };
        let proof = &mut reason["corroboration"];
        if proof.is_null() {
            *proof = json!({"kind":kind, "source":"content", "startByte":start, "endByte":end});
        } else if proof["kind"] != kind
            || proof["source"] != "content"
            || proof["startByte"] != start
            || proof["endByte"] != end
        {
            return None;
        }
        if !both {
            proof["questionPart"] = json!(if first.is_some() { 1 } else { 2 });
        } else if one.span != other.span {
            let spans = [one.span.clone(), other.span.clone()];
            proof["parts"] = spans.iter().enumerate().map(|(i, span)|
                json!({"questionPart":i + 1, "startByte":span.start, "endByte":span.end})
            ).collect();
            return Some(spans);
        }
        None
    }
}
