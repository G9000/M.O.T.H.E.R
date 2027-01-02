use super::{
    GardenStore, Result, V1_META, Value, View, contracts, invalid, metadata, put, record,
    unavailable,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Settings {
    aliases: BTreeMap<String, String>,
    keepsakes: BTreeSet<String>,
    event_dates: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    privacy: BTreeMap<String, Review>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) archives: BTreeMap<String, super::archive::Entry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) consolidated_into: BTreeMap<String, super::archive::Primary>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) spaces: BTreeMap<String, crate::capture::Space>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) related: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Visibility {
    #[default]
    Private,
    Shared,
    Public,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Sensitivity {
    Sensitive,
    NonSensitive,
    #[default]
    Unclassified,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Privacy {
    pub visibility: Visibility,
    pub sensitivity: Sensitivity,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Review {
    revision: u64,
    privacy: Privacy,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrivacyFilter {
    #[serde(skip_serializing_if = "Option::is_none")]
    visibility: Option<Visibility>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sensitivity: Option<Sensitivity>,
}
impl PrivacyFilter {
    pub fn matches(self, settings: &Settings, r: &Value) -> bool {
        if self.visibility.is_none() && self.sensitivity.is_none() {
            return true;
        }
        if r["kind"] != "memory" {
            return false;
        }
        let privacy = settings.privacy(r);
        self.visibility.is_none_or(|v| v == privacy.visibility)
            && self.sensitivity.is_none_or(|s| s == privacy.sensitivity)
    }
}

pub(super) fn sensitive_heading(record: &Value) -> bool {
    let text = record["content"].as_str().unwrap_or_default();
    let line = text.lines().next().unwrap_or_default().trim();
    line.eq_ignore_ascii_case("Privacy: PRIVATE, SENSITIVE.")
        || line.eq_ignore_ascii_case("Privacy: PRIVATE, SENSITIVE")
        || line.starts_with("HIGHLY PRIVATE, RETROSPECTIVE ASSISTANT REFLECTION, WRITTEN ")
}

pub(super) fn words(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn name(raw: &str) -> Result<String> {
    let normalized = words(raw);
    if raw.len() > 120 || normalized.len() > 120 || normalized.is_empty() {
        return Err(invalid(
            "Use a project name of 1 to 120 bytes containing letters or digits.",
        ));
    }
    Ok(normalized)
}

pub(super) fn valid_date(date: &str) -> bool {
    date.len() == 10
        && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok_and(|d| d.to_string() == date)
}

impl Settings {
    pub(super) fn space(&self, r: &Value) -> crate::capture::Space {
        let original = super::view::memory_space(r);
        if r["kind"] != "memory"
            || matches!(
                original,
                crate::capture::Space::Working | crate::capture::Space::Reflection
            )
        {
            return original;
        }
        self.spaces
            .get(r["id"].as_str().unwrap_or_default())
            .copied()
            .unwrap_or(original)
    }

    pub(super) fn links(&self, id: &str) -> impl Iterator<Item = &str> {
        self.related
            .get(id)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    pub(super) fn related_to(&self, anchor: Option<&str>, candidate: &Value) -> bool {
        let Some((anchor, id)) = anchor.zip(candidate["id"].as_str()) else {
            return false;
        };
        (self
            .related
            .get(anchor)
            .is_some_and(|peers| peers.contains(id))
            || self
                .related
                .get(id)
                .is_some_and(|peers| peers.contains(anchor)))
            && !super::gardener::excluded(candidate)
    }

    pub(super) fn review(&mut self, id: &str, revision: u64, privacy: Privacy) {
        self.privacy.insert(id.into(), Review { revision, privacy });
    }

    /// Move the owner's decision to the next revision. A decision made for an
    /// older revision than `from` stays behind, so it can never come back.
    pub(super) fn carry_review(&mut self, id: &str, from: u64) -> bool {
        match self.privacy.get_mut(id) {
            Some(review) if review.revision == from => {
                review.revision += 1;
                true
            }
            _ => false,
        }
    }

    pub(super) fn privacy(&self, r: &Value) -> Privacy {
        let id = r["id"].as_str().unwrap_or_default();
        let review = self.privacy.get(id);
        if let Some(previous) = review
            && r["revision"] == previous.revision
        {
            return previous.privacy;
        }
        let mut privacy = Privacy::default();
        if r["privacy"]["sensitivity"] == "sensitive"
            || sensitive_heading(r)
            || review.is_some_and(|v| v.privacy.sensitivity == Sensitivity::Sensitive)
        {
            privacy.sensitivity = Sensitivity::Sensitive;
        }
        privacy
    }

    pub(super) fn privacy_default(&self, r: &Value) -> bool {
        let id = r["id"].as_str().unwrap_or_default();
        !self.privacy.contains_key(id) && r.get("privacy").is_none() && !sensitive_heading(r)
    }

    pub(super) fn allows_shared(&self, r: &Value) -> bool {
        // Unmarked records continue to honor explicit owner allowlists.
        if self.privacy_default(r) {
            return true;
        }
        let p = self.privacy(r);
        p.visibility != Visibility::Private && p.sensitivity == Sensitivity::NonSensitive
    }

    pub(super) fn curate(&mut self, id: &str, keepsake: bool, date: Option<&str>) {
        if keepsake {
            self.keepsakes.insert(id.into());
        } else {
            self.keepsakes.remove(id);
        }
        if let Some(date) = date {
            self.event_dates.insert(id.into(), date.into());
        } else {
            self.event_dates.remove(id);
        }
    }
    pub(super) fn load(tx: &impl View) -> Result<Self> {
        Ok(tx
            .get(V1_META, "recallSettings")?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default())
    }
    pub(super) fn validate(&self, tx: &impl View) -> Result<()> {
        super::archive::validate_settings(tx, self)?;
        for (id, space) in &self.spaces {
            if record(tx, id)?["kind"] != "memory" || !super::archive::allowed_space(*space) {
                return Err(invalid("Invalid gardening classification."));
            }
        }
        for (id, links) in &self.related {
            if links.is_empty()
                || links.len() > 30
                || links.contains(id)
                || record(tx, id)?["kind"] != "memory"
            {
                return Err(invalid("Invalid related memory list."));
            }
            for peer in links {
                if record(tx, peer)?["kind"] != "memory" {
                    return Err(invalid("Invalid related memory."));
                }
            }
        }
        for (id, review) in &self.privacy {
            contracts::id(id)?;
            let r = record(tx, id)?;
            if r["kind"] != "memory"
                || review.revision == 0
                || review.revision > r["revision"].as_u64().unwrap_or_default()
            {
                return Err(invalid("Invalid privacy review revision."));
            }
        }
        for (alias, project) in &self.aliases {
            if name(alias)? != *alias
                || name(project)? != *project
                || self.aliases.contains_key(project)
            {
                return Err(invalid(
                    "Aliases must point directly to a canonical project.",
                ));
            }
        }
        for id in self.keepsakes.iter().chain(self.event_dates.keys()) {
            contracts::id(id)?;
            record(tx, id)?;
        }
        if self.event_dates.values().any(|d| !valid_date(d)) {
            return Err(invalid("Use a calendar date in YYYY-MM-DD format."));
        }
        Ok(())
    }
    pub(super) fn canonical<'a>(&'a self, name: &'a str) -> &'a str {
        self.aliases.get(name).map_or(name, String::as_str)
    }
    pub(super) fn names<'a>(&'a self, name: &'a str) -> Vec<&'a str> {
        let canonical = self.canonical(name);
        std::iter::once(canonical)
            .chain(
                self.aliases
                    .iter()
                    .filter(|(_, v)| v.as_str() == canonical)
                    .map(|(k, _)| k.as_str()),
            )
            .collect()
    }
    /// Only expand an unambiguous, owner-defined project mentioned in a question.
    pub(super) fn mentioned_project(&self, query: &str) -> Vec<&str> {
        let query = format!(" {query} ");
        let mut projects = self.aliases.iter().filter_map(|(alias, project)| {
            (query.contains(&format!(" {alias} ")) || query.contains(&format!(" {project} ")))
                .then_some(project.as_str())
        });
        let Some(first) = projects.next() else {
            return Vec::new();
        };
        if projects.any(|p| p != first) {
            return Vec::new();
        }
        let names = self.names(first);
        if names.len() <= 32 { names } else { Vec::new() }
    }
    pub(super) fn hidden(&self, id: &str) -> bool {
        self.keepsake(id) || self.archives.contains_key(id)
    }
    pub(super) fn keepsake(&self, id: &str) -> bool {
        self.keepsakes.contains(id)
    }
    pub(super) fn archived(&self, r: &Value) -> bool {
        r["id"]
            .as_str()
            .is_some_and(|id| self.archives.contains_key(id))
    }
    pub(super) fn persist(&self, tx: &redb::WriteTransaction) -> Result<()> {
        let value = serde_json::to_value(self)?;
        if serde_json::to_vec(&value)?.len() > 1_048_576 {
            return Err(invalid("Recall settings exceed the workspace limit."));
        }
        put(tx, V1_META, "recallSettings", &value)
    }
    pub(super) fn date(&self, id: &str) -> Option<Value> {
        self.event_dates
            .get(id)
            .map(|d| json!({"value":d,"source":"owner"}))
    }
}

pub(super) fn project_match<'a>(r: &Value, names: &[&'a str]) -> Option<&'a str> {
    for key in ["title", "content"] {
        let normalized = format!(" {} ", words(r[key].as_str().unwrap_or_default()));
        if let Some(name) = names
            .iter()
            .find(|n| normalized.contains(&format!(" {n} ")))
        {
            return Some(*name);
        }
    }
    None
}

impl GardenStore {
    fn edit_recall(
        &self,
        edit: impl FnOnce(&mut Settings, &redb::WriteTransaction) -> Result<()>,
    ) -> Result<Value> {
        let tx = self.db.begin_write().map_err(unavailable)?;
        metadata(&tx, "workspace")?;
        let mut settings = Settings::load(&tx)?;
        edit(&mut settings, &tx)?;
        settings.persist(&tx)?;
        tx.commit().map_err(unavailable)?;
        Ok(json!({"saved":true}))
    }

    /// Register or remove an explicit former project name.
    pub fn project_alias(&self, project: &str, alias: &str, remove: bool) -> Result<Value> {
        let project = name(project)?;
        let alias = name(alias)?;
        self.edit_recall(|s, _| {
            if s.aliases.get(&alias).is_some_and(|p| *p != project) {
                return Err(invalid("This alias belongs to another project."));
            }
            if remove {
                s.aliases.remove(&alias);
            } else {
                if alias == project
                    || s.aliases.contains_key(&project)
                    || s.aliases.values().any(|v| *v == alias)
                {
                    return Err(invalid(
                        "Aliases must point directly to a distinct canonical project.",
                    ));
                }
                s.aliases.insert(alias, project);
            }
            Ok(())
        })
    }
    /// Choose whether an existing record may appear in ordinary recall.
    pub fn set_keepsake(&self, id: &str, enabled: bool) -> Result<Value> {
        self.edit_recall(|s, tx| {
            record(tx, id)?;
            super::curation::advance(tx, id)?;
            if enabled {
                s.keepsakes.insert(id.into());
            } else {
                s.keepsakes.remove(id);
            }
            Ok(())
        })
    }
    /// Set or clear the owner-supplied calendar date of an event.
    pub fn set_event_date(&self, id: &str, date: Option<&str>) -> Result<Value> {
        self.edit_recall(|s, tx| {
            record(tx, id)?;
            super::curation::advance(tx, id)?;
            if let Some(date) = date {
                if !valid_date(date) {
                    return Err(invalid("Use a calendar date in YYYY-MM-DD format."));
                }
                s.event_dates.insert(id.into(), date.into());
            } else {
                s.event_dates.remove(id);
            }
            Ok(())
        })
    }
}
