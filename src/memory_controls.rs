//! Independent owner-selected recall, capture and destination policy.
use crate::error::{Result, invalid};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContextSelection {
    Personal,
    Work,
    Both,
    #[default]
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Saving {
    Ask,
    Automatic,
    #[default]
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Destination {
    pub area: Area,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Personal,
    Work,
    Mixed,
    Unclassified,
}

impl Destination {
    pub fn validate(&self) -> Result<()> {
        for name in [self.workspace.as_deref(), self.project.as_deref()]
            .into_iter()
            .flatten()
        {
            if name.trim().is_empty() || name.len() > 120 {
                return Err(invalid(
                    "Workspace/project names must contain 1 to 120 bytes.",
                ));
            }
        }
        if self.area == Area::Work && self.workspace.is_none() {
            return Err(invalid(
                "Work context requires an explicitly selected workspace.",
            ));
        }
        if self.area != Area::Work && (self.workspace.is_some() || self.project.is_some()) {
            return Err(invalid(
                "Personal, mixed and unclassified records do not require work organization.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationControls {
    pub use_context: ContextSelection,
    pub save_memories: Saving,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub destination: Option<Destination>,
}

impl ConversationControls {
    pub fn validate(&self) -> Result<()> {
        if self.project.is_some() && self.workspace.is_none() {
            return Err(invalid("Select a workspace before a project."));
        }
        for name in [self.workspace.as_deref(), self.project.as_deref()]
            .into_iter()
            .flatten()
        {
            if name.trim().is_empty() || name.len() > 120 {
                return Err(invalid("Invalid workspace or project selection."));
            }
        }
        if let Some(destination) = &self.destination {
            destination.validate()?;
        }
        Ok(())
    }
    pub fn allows(&self, destination: &Destination) -> bool {
        match (self.use_context, destination.area) {
            (ContextSelection::None, _) => false,
            (ContextSelection::Personal, Area::Personal) => true,
            (ContextSelection::Work | ContextSelection::Both, Area::Work) => {
                self.workspace
                    .as_ref()
                    .is_none_or(|w| Some(w) == destination.workspace.as_ref())
                    && self
                        .project
                        .as_ref()
                        .is_none_or(|p| Some(p) == destination.project.as_ref())
            }
            (ContextSelection::Both, _) => true,
            _ => false,
        }
    }
}

pub fn validate_conversation(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
    {
        return Err(invalid(
            "Use a conversation identifier of 1 to 128 letters, digits, dots, colons, hyphens or underscores.",
        ));
    }
    Ok(())
}
