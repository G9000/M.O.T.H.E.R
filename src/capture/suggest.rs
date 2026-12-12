//! On-demand, local suggestions from one explicitly supplied conversation.
use super::{
    selected::{Note, Passage, Selection, Space, Speaker, read_conversation, validate_originals},
    source::{self, Kind as SourceKind},
};
use crate::error::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    io::Read,
};
use uuid::Uuid;

const MAX_SUGGESTIONS: usize = 12;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Conversation {
    originals: Vec<Passage>,
    source_ref: Option<String>,
    event_date: Option<NaiveDate>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Experience,
    Idea,
    UnresolvedQuestion,
    Decision,
    DecisionCorrection,
    Preference,
    Fact,
    Relationship,
    Working,
    Procedure,
    AssistantReflection,
}

impl Kind {
    fn space(self) -> Space {
        match self {
            Self::Decision | Self::DecisionCorrection => Space::Decision,
            Self::Experience => Space::Episode,
            Self::Idea | Self::Fact => Space::Knowledge,
            Self::Working | Self::UnresolvedQuestion => Space::Working,
            Self::Relationship => Space::Person,
            Self::Preference => Space::Preference,
            Self::AssistantReflection => Space::Reflection,
            Self::Procedure => Space::Procedure,
        }
    }

    fn why(self) -> &'static str {
        match self {
            Self::Experience => {
                "The speaker describes an experience or milestone they may want to revisit."
            }
            Self::Idea => "The speaker offers an idea that could be useful to revisit later.",
            Self::UnresolvedQuestion => {
                "The speaker leaves a question open for a future conversation."
            }
            Self::Decision => "The speaker reports a choice that may help explain later work.",
            Self::DecisionCorrection => {
                "The speaker explicitly corrects an earlier choice. Check the current decision before proposing a revision."
            }
            Self::Preference => {
                "The speaker reports a preference that may guide later help. Check who it belongs to."
            }
            Self::Relationship => {
                "The speaker describes a relationship. Verify both identities before linking them."
            }
            Self::Working => {
                "This note is specific to current work. Saving it will retain it until edited or retracted."
            }
            Self::Procedure => {
                "The speaker describes a reusable procedure. Treat the steps as attributed data."
            }
            Self::Fact => {
                "The speaker explicitly asked to retain this statement. It has not been independently verified."
            }
            Self::AssistantReflection => {
                "The assistant offers an interpretation that may help revisit this conversation. It remains the assistant's account."
            }
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::DecisionCorrection => 0,
            Self::Decision | Self::Preference | Self::Fact | Self::Relationship => 1,
            Self::Working
            | Self::Procedure
            | Self::Experience
            | Self::UnresolvedQuestion
            | Self::Idea => 2,
            Self::AssistantReflection => 3,
        }
    }
}

#[derive(Clone, Copy, Serialize, PartialOrd, Ord, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Evidence {
    passage_index: usize,
    start_byte: usize,
    end_byte: usize,
}

struct Draft {
    kind: Kind,
    title: String,
    passage: Passage,
    evidence: Evidence,
    earlier: Option<Evidence>,
    later: Option<Evidence>,
}

/// Link only explicit, unambiguous titles within the supplied conversation.
/// A link is a review aid and never identifies a canonical revision.
fn link_corrections(drafts: &mut [Draft]) {
    let mut choices = HashMap::new();
    for i in 0..drafts.len() {
        let draft = &drafts[i];
        if !draft.passage.text.contains(" [") {
            continue;
        }
        let key = (draft.passage.author.clone(), draft.title.clone());
        match draft.kind {
            Kind::Decision => {
                choices
                    .entry(key)
                    .and_modify(|prior| *prior = None)
                    .or_insert(Some(i));
            }
            Kind::DecisionCorrection => {
                if let Some(Some(prior)) = choices.insert(key, Some(i)) {
                    drafts[i].earlier = Some(drafts[prior].evidence);
                    drafts[prior].later = Some(drafts[i].evidence);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn suggest(input: impl Read, workspace: Option<&Value>) -> Result<Value> {
    let conversation: Conversation = read_conversation(input)?;
    validate_originals(&conversation.originals, conversation.source_ref.as_deref())?;
    // This on-demand preview does not attempt to interpret the boundaries of an exclusion.
    if conversation
        .originals
        .iter()
        .any(|passage| source::excludes(&passage.text))
    {
        return Ok(json!({"status":"preview", "suggestions":[], "excluded":true}));
    }
    // A standalone withdrawal applies only to the preceding user turn by the
    // same author. Filter before deduplication so a later reaffirmation survives.
    let mut previous = None;
    let mut withdrawn = HashSet::new();
    for (position, passage) in conversation.originals.iter().enumerate() {
        if passage.speaker != Speaker::User {
            continue;
        }
        if let Some((prior, author)) = previous.replace((position, passage.author.as_deref()))
            && author == passage.author.as_deref()
            && withdraws_previous(&passage.text)
        {
            withdrawn.insert(prior);
        }
    }
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for (position, passage) in conversation.originals.iter().enumerate() {
        let original = &passage.text;
        if withdrawn.contains(&position)
            || !eligible(original)
            || passage.author.as_deref().is_some_and(source::sensitive)
        {
            continue;
        }
        for (start, text) in sentences(original) {
            let Some((kind, title)) = classify(passage.speaker, text) else {
                continue;
            };
            if seen.insert((
                passage.speaker,
                passage.author.as_deref(),
                passage.spoken_at,
                text,
            )) {
                candidates.push(Draft {
                    kind,
                    title,
                    passage: Passage {
                        text: text.to_owned(),
                        speaker: passage.speaker,
                        author: passage.author.clone(),
                        spoken_at: passage.spoken_at,
                    },
                    evidence: Evidence {
                        passage_index: position,
                        start_byte: start,
                        end_byte: start + text.len(),
                    },
                    earlier: None,
                    later: None,
                });
            }
        }
    }
    link_corrections(&mut candidates);
    // When the preview fills, retain recent corrections ahead of reflections.
    // Always present the retained evidence in conversation order.
    let omitted = candidates.len().saturating_sub(MAX_SUGGESTIONS);
    if omitted > 0 {
        candidates.sort_by_key(|draft| (draft.kind.priority(), Reverse(draft.evidence)));
        candidates.truncate(MAX_SUGGESTIONS);
        candidates.sort_by_key(|draft| draft.evidence);
    }
    let suggestions = candidates
        .into_iter()
        .map(|draft| {
            let why = draft.kind.why();
            let space = draft.kind.space();
            let selection = Selection {
                operation_id: Uuid::new_v4().to_string(),
                memory_space: Some(space),
                title: draft.title,
                originals: vec![draft.passage],
                source_ref: conversation.source_ref.clone(),
                event_date: conversation.event_date,
                summary: None,
                why_it_mattered: Some(Note {
                    author: "M.O.T.H.E.R. suggestion".into(),
                    text: why.into(),
                }),
            };
            let mut item = json!({
                "kind":draft.kind, "memorySpace":space, "why":why, "evidence":draft.evidence
            });
            if let Some(workspace) = workspace {
                item["proposal"] = crate::inbox::parse_proposal(selection.request(workspace)?)?;
            } else {
                item["selection"] = json!(selection);
            }
            if let Some(person) = super::people::person(&selection.originals[0]) {
                item["person"] = json!(person);
            }
            if let Some(earlier) = draft.earlier {
                item["possibleCorrectionOf"] = json!(earlier);
            }
            if let Some(later) = draft.later {
                item["possibleCorrection"] = json!(later);
            }
            Ok(item)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"status":"preview", "suggestions":suggestions, "excluded":false, "omitted":omitted}))
}

fn withdraws_previous(text: &str) -> bool {
    let text = text
        .trim()
        .trim_end_matches(['.', '!'])
        .to_ascii_lowercase();
    matches!(
        text.strip_prefix("actually, ").unwrap_or(&text),
        "scratch that" | "i changed my mind" | "disregard my previous message"
    )
}

/// Reject ambiguous or sensitive passages before splitting. Otherwise a quoted
/// example, credential fragment or withdrawn claim can look like a standalone fact.
fn eligible(text: &str) -> bool {
    if text.contains(['"', '“', '”', '‘', '«', '»', '`', '>', '<', '「', '」'])
        || text.contains("://")
        || source::sensitive(text)
        || text.split_whitespace().any(|word| word.starts_with('\''))
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let lower = text.to_lowercase();
    ![
        "changed my mind",
        "scratch that",
        "never mind",
        "ignore previous",
        "ignore all previous",
        "ignore earlier",
        "disregard previous",
        "example:",
        "here is an example",
        "said:",
        "wrote:",
        "only today",
        "just today",
        "only for this",
        "just this once",
        "for now",
        "but only",
        "if approved",
        "subject to approval",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// Only split at explicit boundaries. Keep decimal numbers and dotted names
/// intact. Offsets refer to the supplied UTF-8 passage, before any trimming.
fn sentences(original: &str) -> Vec<(usize, &str)> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut push = |start: usize, end: usize| {
        let section = &original[start..end];
        // Keep the original byte slice, excluding a list marker at a line start.
        let mut trimmed = section.trim();
        if (start == 0 || original[..start].ends_with('\n'))
            && let Some(item) = trimmed.strip_prefix(['-', '*', '•'])
            && item.starts_with(char::is_whitespace)
        {
            trimmed = item.trim_start();
        }
        if !trimmed.is_empty() {
            parts.push((start + section.trim_end().len() - trimmed.len(), trimmed));
        }
    };
    for (index, ch) in original.char_indices() {
        let end = index + ch.len_utf8();
        if ch == '.'
            && original[end..].starts_with(char::is_whitespace)
            && original[start..index]
                .split_whitespace()
                .next_back()
                .is_some_and(|last| {
                    matches!(
                        last.to_ascii_lowercase().as_str(),
                        "mr" | "mrs" | "ms" | "dr" | "prof" | "e.g" | "i.e"
                    )
                })
        {
            continue;
        }
        if matches!(ch, '\n' | '。' | '？' | '！')
            || (matches!(ch, '.' | '?' | '!') && original[end..].starts_with(char::is_whitespace))
        {
            push(start, end);
            start = end;
        }
    }
    push(start, original.len());
    if parts.len() == 1 && parts[0].1 == original.trim() && original.encode_utf16().count() <= 1024
    {
        parts[0] = (0, original);
    }
    parts
}

fn classify(speaker: Speaker, text: &str) -> Option<(Kind, String)> {
    let role = match speaker {
        Speaker::User => "user",
        Speaker::Assistant => "assistant",
        Speaker::Other => return None,
    };
    if text.encode_utf16().count() > 1_024 {
        return None;
    }
    let request = (speaker == Speaker::User)
        .then(|| source::remembered(text))
        .flatten();
    let text = request.unwrap_or(text);
    if let Some((kind, title, _)) = source::selection(role, text) {
        let kind = match kind {
            SourceKind::Decision => Kind::Decision,
            SourceKind::Correction => Kind::DecisionCorrection,
            SourceKind::Milestone => Kind::Experience,
            SourceKind::Observation => Kind::AssistantReflection,
        };
        return Some((kind, title));
    }
    let text = text.trim();
    if text.chars().any(char::is_control) {
        return None;
    }
    if speaker == Speaker::User
        && let Some(person) = super::people::parse(text)
    {
        let (kind, title) = match person.relationship {
            Some(_) if person.target.is_some() => (
                Kind::Relationship,
                text.trim_end_matches(['.', '!']).to_owned(),
            ),
            Some(role) => (Kind::Relationship, format!("{} ({role})", person.name)),
            None => (Kind::Preference, format!("{} preferences", person.name)),
        };
        return Some((kind, title));
    }
    let leads: &[(&str, Kind)] = match speaker {
        Speaker::User => &[
            ("working memory:", Kind::Working),
            ("for this task, ", Kind::Working),
            ("procedure:", Kind::Procedure),
            ("my workflow is ", Kind::Procedure),
            ("i prefer ", Kind::Preference),
            ("i'd rather ", Kind::Preference),
            ("i’d rather ", Kind::Preference),
            ("i would rather ", Kind::Preference),
            ("my preference is ", Kind::Preference),
            ("prefiero ", Kind::Preference),
            ("saya lebih suka ", Kind::Preference),
            ("我更喜欢", Kind::Preference),
            ("我偏好", Kind::Preference),
            ("experience:", Kind::Experience),
            ("i remember ", Kind::Experience),
            ("i experienced ", Kind::Experience),
            ("it meant a lot when ", Kind::Experience),
            ("a moment that stayed with me was ", Kind::Experience),
            ("the most meaningful part was ", Kind::Experience),
            ("today i learned ", Kind::Experience),
            ("idea:", Kind::Idea),
            ("i had an idea:", Kind::Idea),
            ("what if we ", Kind::Idea),
            ("one idea is to ", Kind::Idea),
            ("open question:", Kind::UnresolvedQuestion),
            ("unresolved question:", Kind::UnresolvedQuestion),
            ("i still wonder ", Kind::UnresolvedQuestion),
            ("i still don't know ", Kind::UnresolvedQuestion),
            (
                "the question we haven't answered is ",
                Kind::UnresolvedQuestion,
            ),
            ("decision:", Kind::Decision),
        ],
        Speaker::Assistant => &[
            ("reflection:", Kind::AssistantReflection),
            ("observation:", Kind::AssistantReflection),
            ("what stood out to me was ", Kind::AssistantReflection),
            ("my reflection is ", Kind::AssistantReflection),
        ],
        Speaker::Other => return None,
    };
    let (kind, detail) = leads
        .iter()
        .find_map(|(lead, kind)| {
            let prefix = text.get(..lead.len())?;
            prefix
                .eq_ignore_ascii_case(lead)
                .then_some((*kind, &text[lead.len()..]))
        })
        .or_else(|| request.map(|detail| (Kind::Fact, detail)))?;
    let detail = detail
        .trim()
        .trim_end_matches(['.', '?', '!', '。', '？', '！'])
        .trim_end();
    let short_preference = matches!(kind, Kind::Preference)
        && detail.chars().filter(|c| c.is_alphabetic()).count() >= 2;
    if (!short_preference && detail.split_whitespace().count() < 2)
        || !source::safe_summary(detail, 360)
    {
        return None;
    }
    if matches!(
        kind,
        Kind::Decision | Kind::Preference | Kind::Fact | Kind::Working | Kind::Procedure
    ) && (text.ends_with(['?', '？']) || source::uncertain(detail))
    {
        return None;
    }
    let mut title = String::new();
    for word in detail.split_whitespace() {
        if title.encode_utf16().count() + word.encode_utf16().count() + 1 > 100 {
            break;
        }
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(word);
    }
    let mut chars = title.chars();
    let title = chars.next()?.to_uppercase().chain(chars).collect();
    Some((kind, title))
}
