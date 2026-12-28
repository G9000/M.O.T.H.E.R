//! A question uses one authorized candidate set. Rewrites never change filters.
use super::{Hit, Snapshot};
use crate::{capture::Space, lexical};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Order {
    #[default]
    Relevance,
    Earliest,
    Latest,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Window {
    pub since: String,
    pub before: String,
}

impl Window {
    fn contains(&self, date: &str) -> bool {
        self.since.as_str() <= date && date < self.before.as_str()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Comparison {
    pub earlier: Window,
    pub later: Window,
}

impl Comparison {
    pub(crate) fn period(&self, date: &str) -> Option<&'static str> {
        if self.earlier.contains(date) {
            Some("earlier")
        } else if self.later.contains(date) {
            Some("later")
        } else {
            None
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Plan {
    #[serde(default)]
    pub order: Order,
    pub event_since: Option<String>,
    pub event_before: Option<String>,
    pub compare: Option<Comparison>,
    pub space: Option<Space>,
    pub person: Option<String>,
    pub related_to: Option<String>,
    #[serde(skip_deserializing)]
    pub focus: Option<String>,
}

impl Plan {
    pub(super) fn arrange(&self, snapshot: &mut Snapshot, hits: &mut Vec<Hit>) {
        snapshot.base["plan"] = json!(self);
        if self.order != Order::Relevance {
            hits.sort_by(|a, b| {
                let date =
                    |h: &Hit| snapshot.records[h.ordinal].value["eventDate"]["value"].as_str();
                let (a, b) = (date(a), date(b));
                match self.order {
                    Order::Latest => b.cmp(&a),
                    _ => a.is_none().cmp(&b.is_none()).then(a.cmp(&b)),
                }
            });
        }
        if self.compare.is_some() {
            let (earlier, later): (Vec<_>, Vec<_>) = hits
                .drain(..)
                .partition(|h| snapshot.records[h.ordinal].value["period"] == "earlier");
            snapshot.base["comparison"] = json!({"earlier":earlier.len(),"later":later.len()});
            let (mut earlier, mut later) = (earlier.into_iter(), later.into_iter());
            while earlier.len() + later.len() > 0 {
                hits.extend(earlier.next());
                hits.extend(later.next());
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phrase {
    Absent,
    Match,
    Fragment,
}

impl super::Query {
    pub(crate) fn phrase(&self, lowered: &str) -> Phrase {
        let text = self.text.to_lowercase();
        if !lowered.contains(&text) {
            return Phrase::Absent;
        }
        // Keep legacy literal lookup and the separate whole-code policy intact.
        if self.plan.is_none() && (self.mode != super::Mode::Hybrid || self.is_identifier()) {
            return Phrase::Match;
        }
        if whole_phrase(lowered, &text) {
            Phrase::Match
        } else if self.plan.is_none() {
            Phrase::Fragment
        } else {
            Phrase::Absent
        }
    }
}

/// Both inputs are lowercase. A phrase can start or end within a run of
/// spaceless script, but not inside a word or another dotted name.
pub(super) fn whole_phrase(lowered: &str, phrase: &str) -> bool {
    fn extra_initial(mut adjacent: impl Iterator<Item = char>) -> bool {
        adjacent.next() == Some('.') && adjacent.next().is_some_and(|c| c.is_ascii_alphabetic())
    }

    let word = |c: char| crate::word_forms::word_char(c) && !lexical::spaceless(c);
    let starts_word = phrase.chars().next().is_some_and(word);
    let ends_word = phrase.chars().next_back().is_some_and(word);
    let name = |token: &str| dotted(token.trim_end_matches('.'));
    let starts_name = phrase.split_whitespace().next().is_some_and(name);
    let ends_name = phrase.split_whitespace().next_back().is_some_and(name);
    lowered.match_indices(phrase).any(|(at, _)| {
        let left = &lowered[..at];
        let right = &lowered[at + phrase.len()..];
        !(starts_word && left.chars().next_back().is_some_and(word)
            || (ends_word || ends_name) && right.chars().next().is_some_and(word)
            || starts_name && extra_initial(left.chars().rev())
            || ends_name && extra_initial(right.chars()))
    })
}

fn dotted(token: &str) -> bool {
    token.contains('.')
        && token
            .split('.')
            .all(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic())
}

/// One conservative alternate wording. Keep identifiers intact and leave the
/// original in the search, including any words removed from this second pass.
pub(crate) fn focus(text: &str) -> Option<String> {
    const FILLER: &[&str] = &[
        "what", "when", "where", "which", "who", "why", "how", "did", "does", "do", "i", "my",
        "we", "our", "the", "a", "an", "to", "is", "was", "were", "of", "about", "want", "wanted",
        "remember", "recall", "tell", "me", "please", "can", "you",
    ];
    let tokens: Vec<_> = text
        .split_whitespace()
        .map(|w| w.trim_matches(['?', '!', ',', '.', ':', ';']))
        .filter(|w| !w.is_empty() && !FILLER.contains(&w.to_ascii_lowercase().as_str()))
        .collect();
    let acronym = tokens.iter().any(|w| dotted(w));
    let focused = tokens.join(" ");
    (!focused.is_empty() && (acronym || focused != text)).then_some(focused)
}

/// The word tokenizer deliberately ignores isolated letters. Preserve dotted
/// names as a separate literal requirement for the focused pass.
pub(crate) struct Focus {
    text: String,
    acronyms: Vec<String>,
    words: lexical::Query,
    statistics: lexical::Statistics,
}

impl Focus {
    pub(crate) fn new<'a>(
        text: &str,
        documents: impl Iterator<Item = &'a lexical::Document>,
    ) -> Self {
        let words = lexical::Query::new(text);
        let statistics = lexical::Statistics::new(documents, &words);
        Self {
            text: text.to_lowercase(),
            acronyms: text
                .split_whitespace()
                .filter(|s| dotted(s))
                .map(str::to_lowercase)
                .collect(),
            words,
            statistics,
        }
    }

    pub(crate) fn score(
        &self,
        prepared: &super::terms::Prepared,
    ) -> (bool, Option<lexical::Match>) {
        if !self
            .acronyms
            .iter()
            .all(|a| whole_phrase(&prepared.lowered, a))
        {
            return (false, None);
        }
        let score = self.statistics.score(&prepared.document, &self.words);
        (
            score.is_some() || whole_phrase(&prepared.lowered, &self.text),
            score,
        )
    }
}
