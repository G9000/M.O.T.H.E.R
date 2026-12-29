//! Audit weak lexical citations after ranking and before building page evidence.
//! Verified spans, exact phrases and structured records keep their own checks.
use super::{value, words};
use crate::search::{
    Hit, Query, Record, claims, dialogue, question::whole_phrase, reader::Screening,
};
mod request;
use request::Request;
pub(super) use request::{period, price};

const COMPARISON_WINDOW: usize = 5;

pub(in crate::search) struct Audit<'a> {
    request: Request,
    witnesses: Vec<Vec<&'a str>>,
}

pub(super) fn story(record: &Record) -> Option<String> {
    if record.value["kind"] != "memory"
        || record.value["status"] != "active"
        || !matches!(
            record.value["basis"].as_str(),
            Some("owner_statement" | "source")
        )
        || record.phrase
        || record.alias.is_some()
    {
        return None;
    }
    let raw = record.value["content"].as_str()?;
    if raw.len() > 4096 || raw.trim_start().starts_with(['{', '[', '>', '#', '`']) {
        return None;
    }
    let body = claims::narrative(raw).1.trim();
    (!body.is_empty()).then(|| body.to_lowercase())
}

fn terms<'a>(r: &'a Record, text: &str) -> Vec<&'a str> {
    r.lexical
        .iter()
        .flat_map(|m| &m.words)
        .filter(|word| {
            (word.chars().count() >= 4 || word.contains(crate::lexical::spaceless))
                && whole_phrase(text, word)
        })
        .map(String::as_str)
        .collect()
}

// Requests for several facts can legitimately need one source per clause.
pub(super) fn single(q: &str) -> bool {
    const SEPARATORS: &str = "했고|하며|하고|각각|及び|および|それぞれ|分别|分別|どちらも|และ| en waar | en wat | en wie | en hoe | en welke | en wanneer ";
    const LISTS: &str = "both each all list either oder ou atau beide ambos";
    !value::compound(q)
        && !q.contains(['，', '、', ';', '；'])
        && !words(q).any(|w| LISTS.split_whitespace().any(|mark| w == mark))
        && !SEPARATORS.split('|').any(|s| q.contains(s))
}

fn more_specific(other: &[&str], shared: &[&str]) -> bool {
    !shared.is_empty()
        && other.len() >= shared.len() + 2
        && shared.iter().all(|w| other.contains(w))
}

impl<'a> Audit<'a> {
    pub(in crate::search) fn new(
        query: &Query,
        hits: &[Hit],
        records: &'a [Record],
        screen: &Screening,
    ) -> Option<Self> {
        let text = dialogue::core_question(&query.text).trim_start_matches('¿');
        let question = text.to_lowercase();
        if question.len() > 512 || !dialogue::question(text) || !single(&question) {
            return None;
        }
        let request = Request::new(text, &question);
        let mut witnesses = Vec::new();
        // Keep a fixed window across pagination. A witness must already be
        // cited and contain all its matching details in one asserted sentence.
        for h in hits.iter().take(COMPARISON_WINDOW) {
            let r = &records[h.ordinal];
            if !matches!(screen.get(&h.ordinal), Some(Ok(None))) {
                continue;
            }
            let Some(body) = story(r) else { continue };
            if request.reject(&body).is_some() {
                continue;
            }
            for sentence in body.split_inclusive(['.', '!', '?', '。', '！', '？', '\n', ';', '；'])
            {
                let matched = terms(r, sentence);
                if matched.len() >= 3
                    && !sentence.ends_with(dialogue::QUESTION_MARKS)
                    && !claims::qualified(sentence)
                {
                    witnesses.push(matched);
                }
            }
        }
        Some(Self { request, witnesses })
    }

    pub(in crate::search) fn reject(&self, r: &Record) -> Option<&'static str> {
        let body = story(r)?;
        if let Some(reason) = self.request.reject(&body) {
            return Some(reason);
        }
        if self.witnesses.is_empty() {
            return None;
        }
        let shared = terms(r, &body);
        self.witnesses
            .iter()
            .any(|other| more_specific(other, &shared))
            .then_some("less_specific")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_source_may_only_answer_part_of_a_compound_question() {
        for q in [
            "which colour did she choose and when did she pay?",
            "何時に出発し、何時に戻ったの？",
            "车票多少钱，在哪儿买？",
            "welke kleur had de fiets en waar stond hij?",
            "두 사람이 각각 어떤 선물을 받았어요?",
            "what did she pay? who went?",
        ] {
            assert!(!single(q), "{q}");
        }
    }

    #[test]
    fn a_competing_sentence_needs_every_shared_term_and_two_more() {
        let original = ["ave", "canyon"];
        assert!(more_specific(
            &["hike", "canyon", "ave", "sunset"],
            &original
        ));
        assert!(!more_specific(
            &["ave", "hike", "bridge", "sunset"],
            &original
        ));
        assert!(!more_specific(&["ave", "canyon", "hike"], &original));
        assert!(!more_specific(&["ave", "canyon", "hike"], &[]));
    }
}
