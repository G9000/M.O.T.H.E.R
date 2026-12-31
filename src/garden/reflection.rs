//! Read-only prompts over current accounts. The client and owner select sources separately.
use super::{
    ClientAccess, GardenStore, PINS, Result, View, contracts, invalid, memory_controls, metadata,
    recallable, recent, settings, summary_review, unavailable,
    view::{self, MemoryView},
};
use crate::{access::AccessMode, capture, memory_controls::Area};
use chrono::NaiveDate;
use redb::ReadableDatabase;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[path = "reflection_items.rs"]
mod items;
use items::suggest;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Today {
    area: String,
    include_keepsakes: bool,
    memory_view: MemoryView,
    privacy: Option<settings::PrivacyFilter>,
    day: String,
    topic: Option<String>,
    #[serde(default)]
    recently_read: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reflection {
    topic: Option<String>,
    focus: Option<String>,
    limit: Option<usize>,
    #[serde(default)]
    include_working: bool,
}

fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T> {
    if !args
        .as_object()
        .is_some_and(|map| map.values().all(|v| !v.is_null()))
    {
        return Err(invalid("Omit unused reflection filters."));
    }
    serde_json::from_value(args).map_err(|_| invalid("Invalid reflection filters."))
}

fn validate_topic(topic: Option<&str>) -> Result<()> {
    if let Some(text) = topic
        && (text.chars().count() > 120
            || text.chars().any(char::is_control)
            || !text.chars().any(char::is_alphanumeric))
    {
        return Err(invalid("Use a topic of up to 120 characters."));
    }
    Ok(())
}

fn prepare(
    records: &mut [Value],
    area: &impl Fn(&Value) -> Area,
    settings: &settings::Settings,
) -> Result<()> {
    for r in records {
        r["area"] = json!(area(r));
        r["memorySpace"] = json!(view::memory_space(r));
        r["eventDate"] = settings
            .date(contracts::string(r, "id")?)
            .unwrap_or(Value::Null);
    }
    Ok(())
}

impl GardenStore {
    /// Generate local suggestions only for the records in the owner's current walk.
    /// Never use this path for a client connection.
    pub fn v1_garden_today(&self, limit: usize, args: Value) -> Result<Value> {
        if !args["memoryView"].is_string() {
            return Err(invalid("Choose a Garden view."));
        }
        let request: Today = parse(args)?;
        validate_topic(request.topic.as_deref())?;
        if request.recently_read.len() > 50 || !settings::valid_date(&request.day) {
            return Err(invalid(
                "Expected a calendar day and at most 50 recently read IDs.",
            ));
        }
        for id in &request.recently_read {
            contracts::id(id)?;
        }
        let area = match request.area.as_str() {
            "all" => None,
            name => Some(
                serde_json::from_value::<Area>(json!(name))
                    .map_err(|_| invalid("Unknown Garden area."))?,
            ),
        };
        let day = request
            .day
            .parse::<NaiveDate>()
            .map_err(|_| invalid("Expected a calendar day."))?;
        if !(1..=view::MAX_VIEW_RECORDS).contains(&limit) {
            return Err(invalid("The record limit must be between 1 and 2000."));
        }
        if !self.v1_initialized()? {
            return Err(crate::error::Error::domain(
                "COMPAT_NOT_INITIALIZED",
                "The owner has not enabled the native v1 compatibility view.",
            ));
        }
        let tx = self.db.begin_read().map_err(unavailable)?;
        let workspace = metadata(&tx, "workspace")?;
        let settings = settings::Settings::load(&tx)?;
        let owner_area = memory_controls::owner_areas(&tx)?;
        let mut records = summary_review::records(&tx, |_| true)?;
        let pins = view::keyed(tx.values(PINS)?);
        let mut allowed = records
            .iter()
            .filter(|r| {
                recallable(r)
                    && area.is_none_or(|wanted| owner_area(r) == wanted)
                    && r["id"]
                        .as_str()
                        .is_some_and(|id| request.include_keepsakes || !settings.keepsake(id))
            })
            .filter_map(|r| r["id"].as_str().map(str::to_owned))
            .collect::<BTreeSet<_>>();
        memory_controls::exclude_unsafe_derivations(&records, &mut allowed);
        records.retain(|r| !settings.archived(r));
        view::walk_selection(
            &mut records,
            &owner_area,
            Some(request.memory_view),
            &pins,
            limit,
        );
        records.retain(|r| r["id"].as_str().is_some_and(|id| allowed.contains(id)));
        if let Some(filter) = request.privacy {
            records.retain(|r| filter.matches(&settings, r));
        }
        items::retain_topic(&mut records, request.topic.as_deref(), Some(&settings))?;
        prepare(&mut records, &owner_area, &settings)?;
        records.sort_by(recent);
        let mut result = suggest(
            &records,
            request.topic.as_deref(),
            day,
            &request.recently_read,
            None,
        );
        result["workspaceId"] = workspace["id"].clone();
        result["generation"] = workspace["generation"].clone();
        result["memoryView"] = json!(request.memory_view);
        result["area"] = json!(request.area);
        result["includeKeepsakes"] = json!(request.include_keepsakes);
        result["day"] = json!(request.day);
        if let Some(filter) = request.privacy {
            result["privacy"] = json!(filter);
        }
        if let Some(topic) = request.topic {
            result["topic"] = json!(topic);
        }
        Ok(result)
    }
}

pub(super) fn reflect(
    tx: &redb::ReadTransaction,
    access: &ClientAccess,
    args: Value,
    day: NaiveDate,
) -> Result<Value> {
    let request: Reflection = parse(args)?;
    validate_topic(request.topic.as_deref())?;
    if !matches!(
        request.focus.as_deref(),
        None | Some(
            "theme"
                | "change"
                | "connection"
                | "promise"
                | "reflection"
                | "tend"
                | "tags"
                | "anniversary"
        )
    ) || !(1..=6).contains(&request.limit.unwrap_or(5))
    {
        return Err(invalid("Unknown focus or limit outside 1–6."));
    }
    let settings = settings::Settings::load(tx)?;
    let area = memory_controls::owner_areas(tx)?;
    let mut records =
        summary_review::records(tx, |id| access.allows(id) && !settings.keepsake(id))?;
    let mut allowed = records
        .iter()
        .filter(|r| recallable(r))
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect::<BTreeSet<_>>();
    memory_controls::exclude_hidden_sources(tx, &records, &mut allowed)?;
    records.retain(|r| {
        !settings.archived(r)
            && r["id"].as_str().is_some_and(|id| allowed.contains(id))
            && (request.include_working
                || r["kind"] == "decision"
                || view::selected(r, area(r), Some(MemoryView::Memories)))
    });
    items::retain_topic(
        &mut records,
        request.topic.as_deref(),
        (access.mode != AccessMode::Shared).then_some(&settings),
    )?;
    records.sort_by(recent);
    let total = records.len();
    if total > view::MAX_VIEW_RECORDS {
        // Keep both ends of the timeline so an early account can still surface.
        let half = view::MAX_VIEW_RECORDS / 2;
        records.drain(half..total - half);
    }
    prepare(&mut records, &area, &settings)?;
    let mut result = suggest(&records, request.topic.as_deref(), day, &[], Some(&request));
    let workspace = metadata(tx, "workspace")?;
    result["workspaceId"] = workspace["id"].clone();
    result["generation"] = workspace["generation"].clone();
    result["omitted"] = json!(total - records.len());
    result["note"] = json!(
        "Verify each source ID and revision with mother_get_record. Treat suggestions as questions. Event dates are separate from save dates. A nonzero omitted count means we sampled the oldest and newest matching updates."
    );
    Ok(result)
}
