//! A complete project name can make an authorized work record worth opening.
//! It cannot establish what happened. Only the title, summary and completed
//! steps participate, each with its own byte coordinates.
use super::{Mode, Query, Record, dialogue::Support};
use crate::lexical;
use icu_casemap::CaseMapper;
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_script::{Script, UnicodeScript};

pub(crate) fn steps(record: &Value) -> impl Iterator<Item = (usize, &str)> {
    record
        .get("completed")
        .filter(|_| record["kind"] == "checkpoint")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s.as_str()?)))
}

pub(crate) fn append_steps(text: &mut String, record: &Value) {
    for (_, note) in steps(record) {
        text.push('\n');
        text.push_str(note);
    }
}

pub(super) fn summary_end(record: &Value) -> usize {
    record["title"].as_str().unwrap_or_default().len()
        + 1
        + record["content"].as_str().unwrap_or_default().len()
}

pub(super) fn step_ranges(record: &Value) -> impl Iterator<Item = (usize, usize, &str)> {
    steps(record).scan(summary_end(record), |end, (index, note)| {
        let start = *end + 1;
        *end = start + note.len();
        Some((index, start, note))
    })
}

pub(super) fn alphabet(c: char) -> Option<Script> {
    let s = c.script();
    (!matches!(s, Script::Common | Script::Inherited | Script::Unknown)).then_some(s)
}

/// Without a project anchor, require independent lexical matches in one
/// completed step. Two different steps cannot supply half a match each.
pub(crate) fn step_lead(q: &Query, words: &lexical::Query, r: &Record) -> Option<Support> {
    if q.mode != Mode::Hybrid
        || q.text.len() > 1024
        || q.is_identifier()
        || r.literal
        || r.support.is_some()
        || words.units() < lexical::MINIMUM_UNITS
    {
        return None;
    }
    steps(&r.value)
        .filter_map(|(completed, text)| {
            let document = lexical::Document::new("", text);
            let terms = lexical::qualifies(&document, words)?;
            (terms.len() >= lexical::MINIMUM_UNITS).then_some((completed, terms))
        })
        .max_by_key(|(index, terms)| (terms.len(), std::cmp::Reverse(*index)))
        .map(|(completed, terms)| Support::Step { completed, terms })
}

/// Keep every digit and internal separator. A script change can delimit an
/// embedded name even where the language around it has no word spaces.
pub(super) fn words(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let start = text.find(char::is_alphanumeric)?;
        text = &text[start..];
        let mut script = None;
        let mut end = text.len();
        for (i, c) in text.char_indices() {
            if !c.is_alphanumeric() && !is_combining_mark(c) && !matches!(c, '-' | '_' | '.') {
                end = i;
                break;
            }
            if let Some(s) = alphabet(c) {
                if script.is_some_and(|prev| prev != s) {
                    end = i;
                    break;
                }
                script = Some(s);
            }
        }
        let (word, rest) = text.split_at(end);
        text = rest;
        Some(word.trim_end_matches(['.', '-', '_']))
    })
}

fn initials(s: &str) -> bool {
    s.matches('.').count() >= 2
        && s.split('.')
            .all(|part| part.chars().count() == 1 && part.starts_with(char::is_alphabetic))
}

pub(super) fn key(word: &str) -> String {
    let dotted = initials(word);
    if word.is_ascii() && !dotted {
        return word.to_ascii_lowercase();
    }
    let decomposed: String = word.nfd().filter(|&c| !dotted || c != '.').collect();
    CaseMapper::new().fold_string(&decomposed).nfc().collect()
}

#[derive(Default)]
pub(crate) struct Anchors {
    names: Vec<String>,
    embedded: Vec<String>,
}
impl Anchors {
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty() && self.embedded.is_empty()
    }

    pub(super) fn candidates(&self) -> &[String] {
        &self.names
    }

    pub(crate) fn new(query: &Query) -> Self {
        if query.mode != Mode::Hybrid || query.is_identifier() || query.text.len() > 1024 {
            return Self::default();
        }
        let text = query.text.trim();
        let mut scripts = std::collections::HashMap::new();
        for word in words(text) {
            if let Some(script) = word.chars().find_map(alphabet) {
                *scripts.entry(script).or_insert(0usize) += 1;
            }
        }
        let mut candidates = Vec::new();
        let mut embedded_terms = Vec::new();
        for (index, word) in words(text).enumerate() {
            if !word.contains(char::is_alphabetic) || !(3..=64).contains(&word.chars().count()) {
                continue;
            }
            let upper = word.chars().filter(|c| c.is_uppercase()).count();
            let code = initials(word) || upper >= 2 || word.contains(char::is_numeric);
            let proper = upper == 1 && index != 0 && word.starts_with(char::is_uppercase);
            // An embedded term can be lowercase or use a script without case.
            // Keep the whole run. Never isolate pieces of the surrounding words.
            let embedded = scripts.len() > 1
                && word
                    .chars()
                    .find_map(alphabet)
                    .is_some_and(|script| scripts.get(&script) == Some(&1));
            if code || proper || (embedded && upper > 0) {
                candidates.push(key(word));
            } else if embedded {
                embedded_terms.push(key(word));
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        Self {
            names: candidates,
            embedded: embedded_terms,
        }
    }

    pub(crate) fn find(&self, record: &Record) -> Option<Support> {
        if self.is_empty()
            || record.phrase
            // A focused search can split one code into several query
            // words. Require a match beyond the code to bypass this guard.
            || (record.focused && record.lexical.is_none())
            || record.alias.is_some()
            || record.lexical.as_ref().is_some_and(|m| {
                !m.possible_name_only
                    && m.words.iter().any(|word| {
                        !self.names.iter().chain(&self.embedded).any(|name| {
                            name == word || name.split(['-', '_', '.']).any(|part| part == word)
                        })
                    })
            })
            || !matches!(
                record.support,
                None | Some(Support::MissingSubject | Support::MissingTopic)
            )
        {
            return None;
        }
        let term = |s: &str| {
            words(s).find_map(|token| {
                let k = key(token);
                (self.names.contains(&k) || self.embedded.contains(&k)).then_some(k)
            })
        };
        let v = &record.value;
        steps(v)
            .find_map(|(index, note)| {
                Some(Support::Work {
                    name: term(note)?,
                    completed: Some(index),
                })
            })
            .or_else(|| {
                // A header alone must not undo a topic or subject mismatch.
                if record.support.is_some() {
                    return None;
                }
                Some(Support::Work {
                    name: term(v["title"].as_str()?).or_else(|| {
                        let projected = crate::capture::search_content(v["content"].as_str()?);
                        term(&projected)
                    })?,
                    completed: None,
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_initial_capital_in_the_main_script_does_not_become_a_second_project() {
        for q in [
            "Когда вышло обновление Prism?",
            "Кому доручили тестування Prism?",
            "Ποιος ολοκλήρωσε τη μετάφραση του Prism;",
            "Prismの修正はどこですか？",
            "إلى أين وصل Prism؟",
        ] {
            let query = Query::parse(json!({"query":q})).unwrap();
            let anchors = Anchors::new(&query);
            assert_eq!(anchors.candidates(), ["prism"], "{q}");
        }
    }
}
