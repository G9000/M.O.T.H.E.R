//! On-demand, local suggestions from one explicitly supplied conversation.
use super::{
    selected::{Note, Passage, Selection, Speaker, read_conversation, validate_originals},
    source::{self, Kind as SourceKind},
};
use crate::error::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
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
    AssistantReflection,
}

impl Kind {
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
            Self::AssistantReflection => {
                "The assistant offers an interpretation that may help revisit this conversation. It remains the assistant's account."
            }
        }
    }
}

pub(super) fn suggest(input: impl Read) -> Result<Value> {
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
    let suggestions = conversation
        .originals
        .into_iter()
        .filter_map(|passage| {
            let (kind, title) = classify(&passage)?;
            let why = kind.why();
            let selection = Selection {
                operation_id: Uuid::new_v4().to_string(),
                title,
                originals: vec![passage],
                source_ref: conversation.source_ref.clone(),
                event_date: conversation.event_date,
                summary: None,
                why_it_mattered: Some(Note {
                    author: "M.O.T.H.E.R. suggestion".into(),
                    text: why.into(),
                }),
            };
            Some(json!({"kind":kind, "why":why, "selection":selection}))
        })
        .take(MAX_SUGGESTIONS)
        .collect::<Vec<_>>();
    Ok(json!({"status":"preview", "suggestions":suggestions, "excluded":false}))
}

fn classify(passage: &Passage) -> Option<(Kind, String)> {
    let role = match passage.speaker {
        Speaker::User => "user",
        Speaker::Assistant => "assistant",
        Speaker::Other => return None,
    };
    if let Some((kind, title, _)) = source::selection(role, &passage.text) {
        let kind = match kind {
            SourceKind::Decision | SourceKind::Correction => Kind::Decision,
            SourceKind::Milestone => Kind::Experience,
            SourceKind::Observation => Kind::AssistantReflection,
        };
        return Some((kind, title));
    }
    let text = passage.text.trim();
    if text.chars().any(char::is_control) || text.encode_utf16().count() > 1_024 {
        return None;
    }
    let leads: &[(&str, Kind)] = match passage.speaker {
        Speaker::User => &[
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
    let (kind, detail) = leads.iter().find_map(|(lead, kind)| {
        let prefix = text.get(..lead.len())?;
        prefix
            .eq_ignore_ascii_case(lead)
            .then_some((*kind, &text[lead.len()..]))
    })?;
    let detail = detail.trim().trim_end_matches(['.', '?', '!']).trim_end();
    if detail.split_whitespace().count() < 2 || !source::safe_summary(detail, 360) {
        return None;
    }
    if matches!(kind, Kind::Decision)
        && (text.ends_with('?')
            || [" if ", " unless ", " might ", " could "]
                .iter()
                .any(|marker| detail.to_lowercase().contains(marker)))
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
