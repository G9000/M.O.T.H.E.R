//! A fluent span may answer a different question about the same person.
//! Require all recognized objects, the actor and time constraints in the
//! cited sentence itself. These checks can veto a span but never supply one.
use super::super::{claims, translated, working};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const TIME: &[&str] = &[
    "before|antes|avant|vor|sebelum|之前|以前|前に|전에",
    "after|después|après|nach|depois|dopo|selepas|setelah|之后|之後|後に|후에",
    "first|primer|primera|primero|premier|première|erste|ersten|primeiro|primeira|primo|prima|eerste|pertama|第一|最初|첫",
    "last|última|último|dernier|dernière|letzte|letzten|ultimo|ultima|laatste|terakhir|最后|最後|마지막",
    "morning|mañana|matin|morgens|morgen|manhã|mattina|ochtend|pagi|早上|上午|朝|아침",
    "afternoon|tarde|après-midi|nachmittag|pomeriggio|middag|petang|siang|下午|午後|오후",
    "evening|night|noche|soir|nuit|abend|nacht|noite|sera|notte|avond|malam|晚上|夜|저녁",
];

fn mentions(text: &str, group: &str) -> bool {
    group
        .split('|')
        .any(|term| translated::find(text, term).is_some())
}

// A transliteration alone cannot distinguish names that sound alike.
// Only use a spelling supplied explicitly in the question and repeated
// verbatim in the answer sentence.
fn local_spelling<'a>(question: &'a str, names: &[String]) -> Option<&'a str> {
    let (before, rest) = question.split_once(['(', '（'])?;
    let (local, _) = rest.split_once([')', '）'])?;
    let mut tokens = before.split_whitespace().rev().take(2).collect::<Vec<_>>();
    tokens.reverse();
    if names.is_empty() || !names.iter().all(|name| tokens.contains(&name.as_str())) {
        return None;
    }
    claims::transcription(&tokens.join(" "), local).then_some(local)
}

pub(super) struct Grounding<'a> {
    names: &'a [String],
    local: Option<String>,
    topics: Vec<&'static str>,
    time: Vec<&'static str>,
}

impl<'a> Grounding<'a> {
    pub(super) fn new(question: &str, names: &'a [String]) -> Self {
        let lower = question.to_lowercase();
        let mut topics: Vec<_> = translated::topics(&lower).iter().map(|t| t.label).collect();
        topics.sort_unstable();
        topics.dedup();
        Self {
            names,
            local: local_spelling(&lower, names).map(str::to_owned),
            topics,
            time: TIME
                .iter()
                .copied()
                .filter(|group| mentions(&lower, group))
                .collect(),
        }
    }

    pub(super) fn matches(&self, sentence: &str) -> bool {
        // Multiple participants need role resolution. A span score alone
        // cannot distinguish a payment from the reverse transfer.
        let actor = match (&self.local, self.names) {
            (Some(name), _) => sentence
                .match_indices(name)
                .any(|(at, _)| !sentence[..at].ends_with(char::is_alphanumeric)),
            (None, [name]) => working::words(sentence).any(|w| working::key(w) == *name),
            (None, []) => self.topics.len() >= 2,
            _ => false,
        };
        if !actor {
            return false;
        }
        let lower = sentence.to_lowercase();
        let found = translated::topics(&lower);
        self.topics
            .iter()
            .all(|label| found.iter().any(|t| t.label == *label))
            && self.time.iter().all(|group| mentions(&lower, group))
    }

    pub(super) fn allows(&self, passage: &str, answer: &Range<usize>) -> bool {
        passage
            .split_sentence_bound_indices()
            .any(|(start, sentence)| {
                start <= answer.start
                    && answer.end <= start + sentence.len()
                    && self.matches(sentence)
                    && !translated::topics(&passage[answer.clone()].to_lowercase())
                        .iter()
                        .any(|t| self.topics.contains(&t.label))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allows(q: &str, names: &[String], p: &str, span: &str) -> bool {
        let at = p.find(span).unwrap();
        Grounding::new(q, names).allows(p, &(at..at + span.len()))
    }

    #[test]
    fn the_sentence_must_bind_the_actor_topic_and_order() {
        let q = "Who fetched Mira's guitar after the concert?";
        let names = ["mira".to_owned()];
        let valid = "Après le concert, Léo a récupéré la guitare de Mira.";
        assert!(allows(q, &names, valid, "Léo"));
        for wrong in [
            "Avant le concert, Léo a récupéré la guitare de Mira.",
            "Après le concert, Léo a récupéré le violon de Mira.",
            "Après le concert, Léo a récupéré la guitare de Miranda.",
            "Mira est arrivée après le concert. Léo a récupéré la guitare.",
        ] {
            assert!(!allows(q, &names, wrong, "Léo"));
        }
        assert!(!allows(q, &names, valid, "guitare"));
    }

    #[test]
    fn abstain_on_multiple_actors_or_one_unbound_topic() {
        let text = "Max sold the bicycle to Vera for five euros.";
        assert!(!allows(
            "How much did Vera pay Max for the bicycle?",
            &["vera".into(), "max".into()],
            text,
            "five euros"
        ));
        assert!(!allows(
            "What did the bicycle cost?",
            &[],
            text,
            "five euros"
        ));
    }

    #[test]
    fn a_same_sounding_name_cannot_override_an_explicit_spelling() {
        let q = "What did Zhang Ming (张明) receive?";
        let names = ["ming".to_owned(), "zhang".to_owned()];
        assert!(allows(q, &names, "张明收到了鲜花。", "鲜花"));
        assert!(!allows(q, &names, "张鸣收到了鲜花。", "鲜花"));
        assert!(!allows(q, &names, "张明来了。张鸣收到了鲜花。", "鲜花"));
    }

    #[test]
    fn qualifiers_use_whole_terms_and_script_boundaries() {
        assert!(!mentions("aftermath", TIME[1]));
        let q = "Where is the first guitar class?";
        assert!(allows(q, &[], "第一节吉他课在学校。", "学校"));
        assert!(!allows(q, &[], "最后一节吉他课在学校。", "学校"));
    }
}
