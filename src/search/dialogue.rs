//! A second lexical reading of natural questions. Recognize a named subject
//! or a compound topic without making a name or a generic verb sufficient.
use super::{Mode, Query, claims::Claim};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

const PREFIXES: &[&str] = &[
    "what", "which", "who", "whose", "why", "where", "when", "how", "can", "could", "did", "do",
    "does", "will", "would", "have", "has", "is", "was", "are", "were", "please", "tell", "show",
    "remind", "find",
];

pub(super) const QUESTION_MARKS: [char; 3] = ['?', '？', '؟'];

pub(super) fn question(text: &str) -> bool {
    text.ends_with(QUESTION_MARKS) || english(text)
}

fn english(text: &str) -> bool {
    text.split_once(char::is_whitespace)
        .is_some_and(|(first, _)| {
            let word = first
                .strip_suffix("'s")
                .or_else(|| first.strip_suffix("’s"))
                .unwrap_or(first);
            PREFIXES.contains(&word.to_ascii_lowercase().as_str())
        })
}

/// Interpret a nested question in the same way for matching and vetoes.
/// Preserve the original wording unless a request introduces a question.
pub(super) fn core_question(text: &str) -> &str {
    let mut rest = text;
    for _ in 0..8 {
        let Some((head, tail)) = rest.split_once(char::is_whitespace) else {
            break;
        };
        match head
            .trim_end_matches([',', ':'])
            .to_ascii_lowercase()
            .as_str()
        {
            "when" | "where" | "who" | "what" | "which" | "why" | "how" | "what's" | "what’s"
            | "where's" | "where’s" => {
                return rest;
            }
            "can" | "could" | "would" | "do" | "you" | "please" | "remind" | "tell" | "show"
            | "me" | "us" | "remember" | "recall" => rest = tail.trim_start(),
            _ => break,
        }
    }
    text
}

pub(crate) struct Intent {
    subject: Option<String>,
    alternatives: Vec<String>,
    prefixes: Vec<String>,
    topics: Vec<String>,
}

#[derive(Debug)]
pub(crate) enum Support {
    Claim(Claim),
    Subject(String),
    Work {
        name: String,
        completed: Option<usize>,
    },
    Step {
        terms: Vec<String>,
        completed: usize,
    },
    Translated {
        terms: [&'static str; 2],
        missing_name: bool,
    },
    Related {
        name: Option<String>,
        project: bool,
        topics: Vec<String>,
        completed: Option<usize>,
        question_only: bool,
    },
    MissingSubject,
    MissingTopic,
}

impl Support {
    pub(super) fn completion(&self) -> Option<usize> {
        match self {
            Self::Work { completed, .. } | Self::Related { completed, .. } => *completed,
            Self::Step { completed, .. } => Some(*completed),
            _ => None,
        }
    }

    pub(super) fn answered(&self) -> bool {
        matches!(
            self,
            Self::Related {
                question_only: false,
                ..
            } | Self::Claim(Claim::Direct { .. })
        )
    }

    pub(super) fn reason(&self) -> Option<Value> {
        if let Self::Subject(name) = self {
            return Some(json!({"subjectAnchor":name}));
        }
        if let Self::Step { terms, completed } = self {
            return Some(json!({"queryWords":terms,"completedIndex":completed}));
        }
        if let Self::Work { name, completed } = self {
            let mut reason = json!({"workingAnchor":name});
            if let Some(index) = completed {
                reason["completedIndex"] = json!(index)
            }
            return Some(reason);
        }
        if let Self::Translated { terms, .. } = self {
            return Some(json!({"translatedTerms":terms}));
        }
        if let Self::Claim(Claim::Review(reason)) = self {
            return Some(json!({"propertyCheck":reason}));
        }
        if let Self::Claim(Claim::Unconfirmed(kind)) = self {
            return Some(json!({"property":kind, "propertyCheck":"missing_name"}));
        }
        if let Self::Claim(Claim::Direct {
            kind, name_match, ..
        }) = self
        {
            let mut reason = json!({"property": kind});
            if let Some(via) = name_match {
                reason["nameMatch"] = json!(via);
            }
            return Some(reason);
        }
        let Self::Related {
            name,
            project,
            topics,
            completed,
            ..
        } = self
        else {
            return None;
        };
        let mut reason = json!({"relatedTerms":topics});
        if let Some(name) = name {
            reason[if *project { "projectName" } else { "subject" }] = json!(name);
        }
        if let Some(index) = completed {
            reason["completedIndex"] = json!(index);
        }
        Some(reason)
    }
}

fn statements(text: &str) -> String {
    // A URL's query separator is part of the statement, not its terminator.
    let mut plain = String::with_capacity(text.len());
    for token in text.split_inclusive(char::is_whitespace) {
        if let Some((url, query)) = token.split_once('?')
            && url.contains("://")
            && !query.trim().is_empty()
        {
            plain.push_str(url);
            plain.push(' ');
            plain.push_str(query);
        } else {
            plain.push_str(token);
        }
    }
    plain
        .split(". ")
        .flat_map(|part| part.split_inclusive(['\n', '?', '？', '؟', '!', '！', '。', ';', '；']))
        .filter(|part| !part.ends_with(QUESTION_MARKS))
        .collect::<Vec<_>>()
        .join(". ")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
}

fn dotted(word: &str) -> bool {
    word.contains('.')
        && word
            .split('.')
            .all(|p| p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic())
}

fn filler(word: &str) -> bool {
    const FILLER: &str = "i my me we our you your us a an the s about for on in at to of from with
                           it that this there thing something ask asked and still see";
    PREFIXES.contains(&word) || FILLER.split_ascii_whitespace().any(|w| w == word)
}

pub(super) fn noun(word: &str) -> &str {
    static FORMS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let mut forms = HashMap::new();
        for line in include_str!("concepts.tsv").lines() {
            let Some((english, _)) = line.split_once('\t') else {
                continue;
            };
            let mut alternatives = english
                .split('|')
                .filter(|term| term.chars().all(char::is_alphabetic));
            if let Some(first) = alternatives.next() {
                forms.extend(alternatives.map(|form| (form, first)));
            }
        }
        forms
    });
    FORMS.get(word).copied().unwrap_or(word)
}

fn concept(word: &str) -> &str {
    match word {
        "decide" | "decided" | "decisions" | "agreed" | "chose" | "chosen" | "choose"
        | "choice" | "choices" => "decision",
        "prefer" | "prefers" | "preferred" | "preferences" => "preference",
        "changes" | "changed" | "changing" => "change",
        "planned" | "planning" => "plan",
        "released" => "release",
        "called" | "named" => "name",
        "saved" | "stored" | "store" | "stores" => "save",
        "built" | "builds" => "build",
        "bought" | "purchased" | "buy" | "buying" => "purchase",
        "left" | "leaves" => "leave",
        "hide" | "hidden" | "filter" | "exclude" | "excludes" | "excluded" | "without" => "exclude",
        "memories" => "memory",
        "stories" => "story",
        "recall" | "retrieve" | "retrieving" | "remember" | "remembering" => "retrieval",
        "accuracy" | "accurate" | "performance" | "evaluated" | "scored" | "score" | "scores"
        | "benchmark" | "benchmarks" => "evaluation",
        _ if word.len() > 4 && !["ss", "us", "is"].iter().any(|s| word.ends_with(s)) => {
            noun(word.strip_suffix('s').unwrap_or(word))
        }
        _ => noun(word),
    }
}

fn topics<'a>(tokens: &'a [&str]) -> impl Iterator<Item = &'a str> {
    let mut words = tokens.iter().copied().peekable();
    std::iter::from_fn(move || {
        let word = words.next()?;
        match (word, words.peek().copied()) {
            ("how", Some("well" | "accurate")) => {
                words.next();
                Some("evaluation")
            }
            ("leave", Some("out")) => {
                words.next();
                Some("exclude")
            }
            (
                "work" | "working" | "operational" | "technical",
                Some("memory" | "notes" | "logs" | "handoffs"),
            ) => {
                words.next();
                Some("working-memory")
            }
            (
                "another" | "different" | "multiple" | "cross" | "other",
                Some("language" | "languages"),
            ) => {
                words.next();
                Some("multilingual")
            }
            _ => Some(concept(word)),
        }
    })
}

fn phrase(haystack: &[&str], name: &str) -> Option<std::ops::Range<usize>> {
    let count = name.split_whitespace().count();
    if count == 0 || count > haystack.len() {
        return None;
    }
    haystack
        .windows(count)
        .position(|w| {
            w.iter().zip(name.split_whitespace()).all(|(&s, n)| {
                s == n || dotted(s) && s.bytes().filter(|&b| b != b'.').eq(n.bytes())
            })
        })
        .map(|start| start..start + count)
}

fn prefixes<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut result = Vec::new();
    for word in names.filter_map(|name| name.split_whitespace().next()) {
        result.push(word.to_owned());
        if word.len() > 1 && word.bytes().all(|b| b.is_ascii_alphabetic()) {
            result.push(
                word.chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join("."),
            );
        }
    }
    result
}

impl Intent {
    pub(crate) fn new(query: &Query, project_names: &[&str]) -> Option<Self> {
        if query.mode != Mode::Hybrid || !english(&query.text) {
            return None;
        }
        let question = core_question(&query.text);
        let lower = question.to_lowercase();
        let mut tokens = words(&lower).collect::<Vec<_>>();
        let project = project_names
            .iter()
            .filter_map(|name| phrase(&tokens, name))
            .max_by_key(std::ops::Range::len);
        let (range, alternatives) =
            if let Some(range) = project {
                (
                    Some(range),
                    project_names
                        .iter()
                        .map(|name| (*name).to_owned())
                        .collect(),
                )
            } else {
                let mut names = words(question).zip(&tokens).enumerate().skip(1).filter_map(
                    |(i, (word, key))| {
                        (word.starts_with(char::is_uppercase) && !filler(key)).then_some(i)
                    },
                );
                let range = if let Some(first) = names.next() {
                    let mut last = first;
                    for index in names {
                        if index != last + 1 {
                            return None;
                        }
                        last = index;
                    }
                    Some(first..last + 1)
                } else {
                    None
                };
                (range, Vec::new())
            };
        let subject = range.map(|range| {
            let mut name = tokens.drain(range).collect::<Vec<_>>().join(" ");
            if dotted(&name) {
                name.retain(|c| c != '.');
            }
            name
        });
        if tokens.last() == Some(&"again") {
            tokens.pop();
        }
        let mut topics: Vec<_> = topics(&tokens)
            .filter(|w| !filler(w))
            .map(str::to_owned)
            .collect();
        topics.sort();
        topics.dedup();
        if !(1..=8).contains(&topics.len()) || subject.as_ref().is_some_and(|s| s.len() < 2) {
            return None;
        }
        if subject.is_none()
            && (topics.len() < 2
                || !topics.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "working-memory"
                            | "decision"
                            | "evaluation"
                            | "multilingual"
                            | "preference"
                    )
                }))
        {
            return None;
        }
        Some(Self {
            prefixes: prefixes(subject.iter().chain(&alternatives)),
            subject,
            alternatives,
            topics,
        })
    }

    pub(crate) fn assess(&self, text: &str, record: &Value) -> Option<Support> {
        // A projected conversation can join different speakers. Its existing
        // lexical path owns attribution and does not need another rewrite.
        if (text.len() > 4096 && record["kind"] != "checkpoint")
            || record["content"]
                .as_str()
                .and_then(crate::capture::saved)
                .is_some()
        {
            return None;
        }
        let title = record["title"].as_str().unwrap_or_default().to_lowercase();
        let mut best = (text.len() <= 4096)
            .then(|| self.match_text(text, &title, None))
            .flatten();
        if best.as_ref().is_some_and(Support::answered) || record["kind"] != "checkpoint" {
            return best;
        }
        let mut budget: usize = 8192;
        for (i, entry) in record["completed"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(note) = entry.as_str() else { continue };
            let Some(remaining) = budget.checked_sub(title.len() + note.len()) else {
                break;
            };
            budget = remaining;
            let text = format!("{title} {}", note.to_lowercase());
            match self.match_text(&text, &title, Some(i)) {
                Some(answer) if answer.answered() => return Some(answer),
                Some(lead @ Support::Related { .. })
                    if !matches!(best, Some(Support::Related { .. })) =>
                {
                    best = Some(lead)
                }
                _ => {}
            }
        }
        best
    }

    fn match_text(&self, text: &str, title: &str, completed: Option<usize>) -> Option<Support> {
        let mut support = self.match_terms(text, title, completed)?;
        if let Support::Related { question_only, .. } = &mut support
            && text.contains(QUESTION_MARKS)
        {
            // Keep the hit for navigation. Only promote it if statements still
            // support the subject and topics after removing the questions.
            let body = statements(text.strip_prefix(title).unwrap_or(text));
            let heading = statements(title);
            if body.chars().any(char::is_alphanumeric)
                && let Some(answer @ Support::Related { .. }) =
                    self.match_terms(&format!("{heading} {body}"), &heading, completed)
            {
                return Some(answer);
            }
            *question_only = true;
        }
        Some(support)
    }

    fn match_terms(&self, text: &str, title: &str, completed: Option<usize>) -> Option<Support> {
        if !self.prefixes.is_empty() && !self.prefixes.iter().any(|s| text.contains(s)) {
            return Some(Support::MissingSubject);
        }
        let tokens: Vec<_> = words(text).collect();
        let (name, range) = if let Some(subject) = &self.subject {
            let Some((name, range)) = std::iter::once(subject)
                .chain(&self.alternatives)
                .find_map(|name| phrase(&tokens, name).map(|range| (name, range)))
            else {
                return Some(Support::MissingSubject);
            };
            (Some(name), range)
        } else {
            (None, 0..0)
        };
        let normalized: Vec<_> = topics(&tokens[..range.start])
            .chain(topics(&tokens[range.end..]))
            .collect();
        let supports = |term: &str| normalized.contains(&term);
        if !self.topics.iter().all(|t| supports(t)) {
            return (self.topics.iter().any(|t| {
                matches!(t.as_str(), "working-memory" | "evaluation" | "multilingual")
                    && !supports(t)
            }) || self.topics.iter().all(|t| !supports(t)))
            .then_some(Support::MissingTopic);
        }
        if let Some(name) = name
            && phrase(&words(title).collect::<Vec<_>>(), name).is_none()
            && !text
                .split(['\n', ';', '!', '?'])
                .flat_map(|s| s.split(". "))
                .any(|clause| {
                    let tokens = words(clause).collect::<Vec<_>>();
                    phrase(&tokens, name).is_some()
                        && self.topics.iter().all(|t| topics(&tokens).any(|w| w == t))
                })
        {
            return Some(Support::MissingTopic);
        }
        Some(Support::Related {
            name: name.cloned(),
            project: !self.alternatives.is_empty(),
            topics: self.topics.clone(),
            completed,
            question_only: false,
        })
    }
}
