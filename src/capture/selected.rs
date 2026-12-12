//! One explicitly selected conversation, supplied by the caller without opening a transcript.
use super::capture_error;
use crate::{contracts, error::Result};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::io::Read;

/// Organizing labels for selected evidence. They grant no access and never
/// select a personal/work destination.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Space {
    Working,
    Person,
    Preference,
    Episode,
    Knowledge,
    Procedure,
    Decision,
    Reflection,
    General,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Selection {
    pub(super) operation_id: String,
    pub(super) title: String,
    pub(super) originals: Vec<Passage>,
    pub(super) source_ref: Option<String>,
    pub(super) event_date: Option<NaiveDate>,
    pub(super) summary: Option<Note>,
    pub(super) why_it_mattered: Option<Note>,
    // Preserve old capture journal fingerprints when no label was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) memory_space: Option<Space>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Passage {
    pub(crate) speaker: Speaker,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) author: Option<String>,
    pub(crate) text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) spoken_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Speaker {
    User,
    Assistant,
    Other,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Note {
    pub(super) author: String,
    pub(super) text: String,
}

pub(super) const FORMAT: &str = "mother.selected-conversation.v1";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Saved {
    format: String,
    pub(crate) originals: Vec<Passage>,
    #[serde(rename = "capturedAt")]
    _captured_at: DateTime<Utc>,
    source_ref: Option<String>,
    pub(crate) event_date: Option<NaiveDate>,
    summary: Option<Note>,
    why_it_mattered: Option<Note>,
    pub(crate) memory_space: Option<Space>,
    #[serde(default)]
    corrections: Vec<Note>,
}

impl Saved {
    pub(crate) fn has_corrections(&self) -> bool {
        !self.corrections.is_empty()
    }

    pub(crate) fn user_texts(&self) -> impl Iterator<Item = &str> {
        self.originals
            .iter()
            .filter(|p| p.speaker == Speaker::User)
            .map(|p| p.text.as_str())
    }
}

pub(crate) fn saved(content: &str) -> Option<Saved> {
    if !content.trim_start().starts_with('{') || !content.contains(FORMAT) {
        return None;
    }
    let saved = serde_json::from_str::<Saved>(content).ok()?;
    if saved.format != FORMAT
        || validate_originals(&saved.originals, saved.source_ref.as_deref()).is_err()
    {
        return None;
    }
    Some(saved)
}

/// Search evidence while keeping the exact JSON for digests and semantic offsets.
pub(crate) fn search_content(content: &str) -> std::borrow::Cow<'_, str> {
    projection(content, saved(content))
}

pub(crate) fn projection(content: &str, saved: Option<Saved>) -> std::borrow::Cow<'_, str> {
    let Some(saved) = saved else {
        return content.into();
    };
    let mut parts = Vec::new();
    for correction in saved.corrections.into_iter().rev() {
        parts.push(format!(
            "Correction by {} — {}",
            correction.author, correction.text
        ));
    }
    for passage in saved.originals {
        parts.extend(passage.author);
        parts.push(passage.text);
    }
    if let Some(summary) = saved.summary {
        parts.push(summary.text);
    }
    if let Some(reason) = saved.why_it_mattered
        && !matches!(
            reason.author.as_str(),
            "M.O.T.H.E.R. suggestion" | "Claude Code capture adapter"
        )
    {
        parts.push(reason.text);
    }
    parts.extend(
        saved
            .source_ref
            .filter(|source| !source.starts_with("claude-code://session/")),
    );
    if let Some(date) = saved.event_date {
        parts.push(date.to_string());
    }
    parts.join("\n").into()
}

pub(super) fn read_conversation<T: DeserializeOwned>(input: impl Read) -> Result<T> {
    let mut bytes = Vec::new();
    input.take(96 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 96 * 1024 {
        return Err(capture_error(
            "Selected conversation exceeds the input limit.",
        ));
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        capture_error("Invalid selected conversation JSON. Check the selection fields.")
    })
}

fn valid_label(text: &str) -> bool {
    !text.trim().is_empty()
        && text.encode_utf16().count() <= 200
        && !text.chars().any(char::is_control)
}

pub(super) fn validate_originals(originals: &[Passage], source_ref: Option<&str>) -> Result<()> {
    if originals.is_empty()
        || originals.len() > 40
        || originals.iter().any(|p| {
            p.text.trim().is_empty() || p.author.as_deref().is_some_and(|s| !valid_label(s))
        })
        || source_ref.is_some_and(|s| !valid_label(s))
    {
        return Err(capture_error(
            "Provide one to forty selected passages with valid attribution and nonempty source labels.",
        ));
    }
    Ok(())
}

pub(super) fn read(input: impl Read) -> Result<Selection> {
    let mut selection: Selection = read_conversation(input)?;
    contracts::id(&selection.operation_id)?;
    selection.operation_id.make_ascii_lowercase();
    validate_originals(&selection.originals, selection.source_ref.as_deref())?;
    if [&selection.summary, &selection.why_it_mattered]
        .into_iter()
        .flatten()
        .any(|n| !valid_label(&n.author) || n.text.trim().is_empty())
    {
        return Err(capture_error(
            "Provide nonempty notes with valid attribution.",
        ));
    }
    Ok(selection)
}

impl Selection {
    pub(super) fn request(&self, workspace: &Value) -> Result<Value> {
        let mut content = json!({
            "format":FORMAT, "originals":self.originals, "capturedAt":Utc::now()
        });
        if let Some(value) = &self.source_ref {
            content["sourceRef"] = json!(value);
        }
        if let Some(value) = &self.event_date {
            content["eventDate"] = json!(value);
        }
        if let Some(space) = self.memory_space {
            content["memorySpace"] = json!(space);
        }
        if let Some(value) = &self.summary {
            content["summary"] = json!(value);
        }
        if let Some(value) = &self.why_it_mattered {
            content["whyItMattered"] = json!(value);
        }
        let record = contracts::normalize_draft(json!({
            "kind":"memory", "status":"active", "title":self.title,
            "basis":"source", "content":content.to_string()
        }))?;
        Ok(json!({
            "operationId":self.operation_id, "workspaceId":workspace["id"],
            "generation":workspace["generation"], "expectedRevision":0,
            "basis":"source", "source":self.source_ref.as_deref().unwrap_or("Owner-selected conversation"),
            "record":record
        }))
    }
}
