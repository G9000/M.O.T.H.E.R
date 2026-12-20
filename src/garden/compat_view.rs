//! Owner-only read model of the native v1 view for the local memory garden explorer.
//! One read transaction: it never writes, widens a grant, or returns persona or credentials.
use super::{
    ASSIGNMENTS, OPERATIONS, PINS, View, excerpt, memory_controls, metadata, recent, unavailable,
};
use crate::{
    contracts::{self, Kind, string},
    error::{Error, Result, invalid},
    garden::store::GardenStore,
    memory_controls::Area,
    pagination::Filters,
};
use chrono::SecondsFormat;
use redb::{ReadableDatabase, ReadableTable};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Most records one explorer snapshot may carry.
pub const MAX_VIEW_RECORDS: usize = 2_000;
const MAX_VIEW_REVISIONS: usize = 20;
const MAX_VIEW_CONTENT: usize = 4_000;

/// A reading choice within the owner's Garden, independent of the Personal or Work area.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum MemoryView {
    /// Saved accounts and reflections, without working notes or engineering reports.
    Memories,
    /// Every record kind, including operational history.
    All,
    /// Current tasks, handoffs, unresolved actions and selected working notes.
    Working,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Collection {
    #[default]
    Living,
    Archived,
    Consolidated,
}

pub(super) fn memory_space(record: &Value) -> crate::capture::Space {
    let selected = record["content"].as_str().and_then(crate::capture::saved);
    super::spaces::space(record, selected.and_then(|s| s.memory_space))
}

pub(super) fn selected(record: &Value, area: Area, view: Option<MemoryView>) -> bool {
    match view {
        None => super::engineering::show(record, area),
        Some(MemoryView::All) => true,
        Some(MemoryView::Working) => memory_space(record) == crate::capture::Space::Working,
        Some(MemoryView::Memories) => {
            record["kind"] == "memory"
                && memory_space(record) != crate::capture::Space::Working
                && super::engineering::show(record, area)
        }
    }
}

const CHANGED: [&str; 14] = [
    "privacy",
    "tags",
    "tagAliases",
    "title",
    "content",
    "status",
    "references",
    "sources",
    "basis",
    "nextStep",
    "completed",
    "openQuestions",
    "mediaType",
    "destination",
];

pub(super) fn keyed(values: Vec<Value>) -> HashMap<String, Value> {
    values
        .into_iter()
        .filter_map(|v| Some((v["recordId"].as_str()?.to_owned(), v)))
        .collect()
}

/// Keep every ID available during dependency analysis, including IDs that occur
/// only in source URLs. The owner can follow links outside the displayed page.
fn safe_ids(records: &[Value], eligible: impl Fn(&str, &Value) -> bool) -> BTreeSet<String> {
    let mut allowed = records
        .iter()
        .filter_map(|r| {
            let id = r["id"].as_str()?;
            eligible(id, r).then(|| id.to_owned())
        })
        .collect::<BTreeSet<_>>();
    if !allowed.is_empty() {
        memory_controls::exclude_unsafe_derivations(records, &mut allowed);
    }
    allowed
}

/// Both live search paths apply the owner's selection and dependent-record
/// exclusions before any clue, name, date or semantic matching.
pub(super) fn retain_browsable(
    records: &mut Vec<Value>,
    area: &impl Fn(&Value) -> Area,
    wanted: Option<Area>,
    memory_view: Option<MemoryView>,
    settings: &super::settings::Settings,
    include_keepsakes: bool,
    collection: Collection,
) {
    let hidden = |id: &str| !include_keepsakes && settings.keepsake(id);
    if wanted.is_some() || records.iter().any(|r| r["id"].as_str().is_some_and(hidden)) {
        let allowed = safe_ids(records, |id, r| {
            !hidden(id) && wanted.is_none_or(|wanted| super::recallable(r) && area(r) == wanted)
        });
        records.retain(|r| r["id"].as_str().is_some_and(|id| allowed.contains(id)));
    }
    records.retain(|r| {
        let archived = settings.archived(r);
        let selected_collection = match collection {
            Collection::Living => !archived,
            Collection::Archived => archived,
            Collection::Consolidated => r["id"]
                .as_str()
                .is_some_and(|id| settings.consolidated_into.contains_key(id)),
        };
        selected_collection
            && (archived || super::recallable(r))
            && selected(r, area(r), memory_view)
    });
}

pub(super) struct BrowseSafety {
    keepsake_safe: BTreeSet<String>,
    area_safe: BTreeSet<String>,
}

impl BrowseSafety {
    /// A fixed pass per area, independent of the number of links in a reading.
    pub(super) fn new(
        records: &[Value],
        settings: &super::settings::Settings,
        area: &impl Fn(&Value) -> Area,
    ) -> Self {
        let keepsake_safe = safe_ids(records, |id, _| !settings.keepsake(id));
        let mut area_safe = BTreeSet::new();
        for wanted in [Area::Personal, Area::Work, Area::Mixed, Area::Unclassified] {
            area_safe.extend(safe_ids(records, |_, r| {
                area(r) == wanted && super::recallable(r)
            }));
        }
        Self {
            keepsake_safe,
            area_safe,
        }
    }

    pub(super) fn label(&self, id: &str, out: &mut Value) {
        out["keepsakeSafe"] = json!(self.keepsake_safe.contains(id));
        out["areaSafe"] = json!(self.area_safe.contains(id));
    }
}

struct Search<'a> {
    collection: Collection,
    clue: &'a str,
    by_save_date: bool,
    area: Option<Area>,
    memory_view: Option<MemoryView>,
    include_keepsakes: bool,
    privacy: super::settings::PrivacyFilter,
    offset: usize,
    limit: usize,
    kind: Option<Kind>,
    filters: Filters,
}

/// Byte position in the lowercased text. Avoid accidental matches such as "red" in
/// "prepared", while allowing a phrase within Chinese, Japanese or Thai prose.
pub(super) fn position(lower: &str, word: &str) -> Option<usize> {
    if word.chars().any(crate::lexical::spaceless) {
        return lower.find(word);
    }
    lower.match_indices(word).find_map(|(at, _)| {
        let before = lower[..at].chars().next_back();
        let after = lower[at + word.len()..].chars().next();
        (!before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric))
            .then_some(at)
    })
}

/// Lowercasing can change byte lengths. Recover the original boundary before slicing.
fn match_excerpt(text: &str, at: usize) -> String {
    let mut lower_offset = 0;
    let original = text
        .char_indices()
        .find_map(|(i, c)| {
            if lower_offset >= at {
                return Some(i);
            }
            lower_offset += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            None
        })
        .unwrap_or(text.len());
    let start = text[..original]
        .char_indices()
        .rev()
        .nth(51)
        .map_or(0, |(i, _)| i);
    let mut snippet = excerpt(&text[start..], 440);
    if start + snippet.len() < text.len() {
        snippet.push('…');
    }
    if start > 0 {
        snippet.insert(0, '…');
    }
    snippet
}

impl<'a> Search<'a> {
    fn parse(request: &'a Value) -> Result<Self> {
        contracts::strict(
            request,
            &[
                "clue",
                "collection",
                "area",
                "memoryView",
                "includeKeepsakes",
                "privacy",
                "offset",
                "limit",
                "kind",
                "actor",
                "tags",
                "basis",
                "order",
            ],
        )?;
        let clue = string(request, "clue")?;
        let by_save_date = match request.get("order") {
            None => false,
            Some(order) if order == "saved" && clue.trim().is_empty() => true,
            _ => return Err(invalid("Saved order requires an empty clue")),
        };
        if clue.len() > 320 {
            return Err(invalid("Use a clue up to 320 bytes."));
        }
        let area = match string(request, "area")? {
            "all" => None,
            _ => Some(serde_json::from_value(request["area"].clone())?),
        };
        let include_keepsakes = request["includeKeepsakes"]
            .as_bool()
            .ok_or_else(|| invalid("Expected a keepsake selection."))?;
        let kind = request
            .get("kind")
            .map(|_| Kind::parse(string(request, "kind")?))
            .transpose()?;
        let offset = contracts::integer(request, "offset", 0, u32::MAX.into())? as usize;
        let limit = request
            .get("limit")
            .map(|_| contracts::integer(request, "limit", 1, 100))
            .transpose()?
            .unwrap_or(50) as usize;
        Ok(Self {
            collection: request
                .get("collection")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default(),
            clue,
            by_save_date,
            area,
            memory_view: request
                .get("memoryView")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?,
            include_keepsakes,
            privacy: request
                .get("privacy")
                .cloned()
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default(),
            kind,
            offset,
            limit,
            filters: Filters::parse(request)?,
        })
    }

    fn select(
        &self,
        mut records: Vec<Value>,
        area: &impl Fn(&Value) -> Area,
        settings: &super::settings::Settings,
        pins: &HashMap<String, Value>,
    ) -> Result<(usize, Vec<Value>)> {
        retain_browsable(
            &mut records,
            area,
            self.area,
            self.memory_view,
            settings,
            self.include_keepsakes,
            self.collection,
        );

        records.retain(|r| self.privacy.matches(settings, r));
        let phrase = self.clue.trim().to_lowercase();
        let normalized = super::settings::words(&phrase);
        let mut seen = HashSet::new();
        let terms: Vec<_> = super::moments::clue_terms(&normalized)
            .filter(|t| seen.insert(*t))
            .collect();
        if !phrase.is_empty() && terms.is_empty() {
            return Ok((0, Vec::new()));
        }
        let mut ranked = Vec::new();
        for r in records {
            if self.kind.is_some_and(|kind| r["kind"] != kind.name()) || !self.filters.matches(&r) {
                continue;
            }
            let id = string(&r, "id")?;
            if terms.is_empty() {
                ranked.push(((false, 0, pins.contains_key(id)), None, r));
                continue;
            }
            let title = string(&r, "title")?.to_lowercase();
            let content = crate::capture::search_content(string(&r, "content")?).to_lowercase();
            let mut in_title = 0;
            let mut first = None;
            let qualifies = terms.iter().all(|word| {
                if position(&title, word).is_some() {
                    in_title += 1;
                    true
                } else if let Some(at) = position(&content, word) {
                    first.get_or_insert(at);
                    true
                } else {
                    false
                }
            });
            if qualifies {
                let exact = position(&content, &phrase);
                let score = (
                    exact.is_some() || position(&title, &phrase).is_some(),
                    in_title,
                    pins.contains_key(id),
                );
                ranked.push((score, exact.or(first), r));
            }
        }
        if self.by_save_date {
            ranked.sort_by(|a, b| {
                b.2["createdAt"]
                    .as_str()
                    .cmp(&a.2["createdAt"].as_str())
                    .then_with(|| recent(&a.2, &b.2))
            });
        } else {
            ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| recent(&a.2, &b.2)));
        }
        let total = ranked.len();
        let mut page = Vec::new();
        for (_, at, mut record) in ranked.into_iter().skip(self.offset).take(self.limit) {
            record["matchedWords"] = json!(terms);
            let text = crate::capture::search_content(string(&record, "content")?);
            record["matchExcerpt"] = json!(match_excerpt(&text, at.unwrap_or(0)));
            page.push(record);
        }
        Ok((total, page))
    }
}

pub(super) fn walk_selection(
    records: &mut Vec<Value>,
    area: &impl Fn(&Value) -> Area,
    view: Option<MemoryView>,
    pins: &HashMap<String, Value>,
    limit: usize,
) -> usize {
    records.retain(|r| selected(r, area(r), view));
    records.sort_by(recent);
    records.sort_by_key(|r| !r["id"].as_str().is_some_and(|id| pins.contains_key(id)));
    let total = records.len();
    records.truncate(limit);
    total
}

impl GardenStore {
    /// Bounded snapshot of current v1 records with pins, handoffs and recent revision history.
    /// Pinned records come first, then the most recently updated, up to `limit`.
    pub fn v1_garden_view(&self, limit: usize) -> Result<Value> {
        self.v1_garden_view_for(limit, None)
    }

    /// Apply an explicit memory selection before the pinned and recent snapshot limit.
    /// An omitted selection retains the original owner view.
    pub fn v1_garden_view_for(&self, limit: usize, view: Option<MemoryView>) -> Result<Value> {
        if limit == 0 || limit > MAX_VIEW_RECORDS {
            return Err(Error::domain(
                "INVALID_INPUT",
                "The record limit must be between 1 and 2000.",
            ));
        }
        self.garden_page(limit, view, None)
    }

    /// Search current owner records beyond the walk's preview and record limits.
    /// Each request reads one fresh snapshot. Opening a hit uses the regular full reader.
    pub fn v1_garden_search(&self, request: Value) -> Result<Value> {
        let search = Search::parse(&request)?;
        self.garden_page(search.limit, search.memory_view, Some(&search))
    }

    fn garden_page(
        &self,
        limit: usize,
        view: Option<MemoryView>,
        search: Option<&Search<'_>>,
    ) -> Result<Value> {
        if !self.v1_initialized()? {
            return Err(Error::domain(
                "COMPAT_NOT_INITIALIZED",
                "The owner has not enabled the native v1 compatibility view.",
            ));
        }
        let tx = self.db.begin_read().map_err(unavailable)?;
        let workspace = metadata(&tx, "workspace")?;
        let generation = string(&workspace, "generation")?;
        let settings = super::settings::Settings::load(&tx)?;
        let area = memory_controls::owner_areas(&tx)?;
        let pins = keyed(tx.values(PINS)?);
        let assignments = keyed(tx.values(ASSIGNMENTS)?);
        let mut records = super::summary_review::records(&tx, |_| true)?;
        let safety = search
            .is_none()
            .then(|| BrowseSafety::new(&records, &settings, &area));
        let (total, records) = if let Some(search) = search {
            search.select(records, &area, &settings, &pins)?
        } else {
            records.retain(|r| !settings.archived(r));
            let total = walk_selection(&mut records, &area, view, &pins, limit);
            (total, records)
        };

        let mut snapshots = if search.is_none() {
            let ids = records.iter().filter_map(|r| r["id"].as_str()).collect();
            revisions(&tx, generation, ids)?
        } else {
            HashMap::new()
        };

        let shown = records
            .into_iter()
            .map(|r| {
                let id = string(&r, "id")?;
                let content = r["content"].as_str().unwrap_or_default();
                let mut out = json!({
                    "id": id,
                    "area": area(&r),
                    "kind": r["kind"],
                    "status": r["status"],
                    "title": r["title"],
                    "content": excerpt(content, MAX_VIEW_CONTENT),
                    "truncated": content.encode_utf16().count() > MAX_VIEW_CONTENT,
                    "revision": r["revision"],
                    "actor": r["actor"],
                    "eventDate":settings.date(id), "keepsake":settings.keepsake(id),
                    "createdAt": r["createdAt"],
                    "updatedAt": r["updatedAt"],
                    "references": r.get("references").cloned().unwrap_or_else(|| json!([])),
                    "sources": r.get("sources").cloned().unwrap_or_else(|| json!([])),
                });
                if r["kind"] == "memory" {
                    settings.label_lifecycle(&super::ClientAccess::default(), id, &mut out);
                    out["privacy"] = json!(settings.privacy(&r));
                    if settings.privacy_default(&r) {
                        out["privacyDefault"] = json!(true);
                    }
                }
                crate::tags::copy(&r, &mut out);
                if view.is_some() {
                    out["memorySpace"] = json!(memory_space(&r));
                }
                if let Some(safety) = &safety {
                    safety.label(id, &mut out);
                    let (history, omitted) =
                        history(snapshots.remove(id), &r, MAX_VIEW_REVISIONS, view);
                    out["history"] = json!(history);
                    out["historyOmitted"] = json!(omitted);
                } else {
                    out["matchedWords"] = r["matchedWords"].clone();
                    out["matchExcerpt"] = r["matchExcerpt"].clone();
                    out["history"] = json!([]);
                    out["historyOmitted"] = r["revision"].clone();
                }
                if let Some(review) = r.get("sourceReview") {
                    out["sourceReview"] = review.clone();
                }
                if content.trim_start().starts_with('{')
                    && let Ok(source) = serde_json::from_str::<Value>(content)
                    && source["format"] == "mother.selected-conversation.v1"
                    && let Some(date) = source["eventDate"].as_str()
                    && super::settings::valid_date(date)
                {
                    out["capturedEventDate"] = json!(date);
                }
                if let Some(basis) = r.get("basis").filter(|v| v.is_string()) {
                    out["basis"] = basis.clone();
                }
                if let Some(next) = r.get("nextStep").filter(|v| v.is_string()) {
                    out["nextStep"] = next.clone();
                }
                if let Some(pin) = pins.get(id) {
                    out["pinned"] = json!({"actor": pin["actor"], "pinnedAt": pin["pinnedAt"]});
                }
                if let Some(a) = assignments.get(id) {
                    out["assignment"] = json!({
                        "assignee": a["assignee"],
                        "assignedBy": a["assignedBy"],
                        "assignedAt": a["assignedAt"],
                    });
                }
                Ok(out)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut page = json!({
            "workspaceId": workspace["id"],
            "generation": generation,
            "generatedAt": self.clock.now().to_rfc3339_opts(SecondsFormat::Millis, true),
            "total": total,
            "shown": shown.len(),
            "records": shown,
        });
        if let Some(view) = view {
            page["memoryView"] = json!(view);
        }
        if let Some(Search { offset, .. }) = search {
            let end = offset.saturating_add(shown.len());
            page["offset"] = json!(offset);
            page["nextOffset"] = json!((end < total).then_some(end));
        }
        Ok(page)
    }
}

/// One record's kept revisions: revision -> (written in the current generation, record as written).
pub(super) type Revisions = BTreeMap<u64, (bool, Value)>;

/// Every kept revision of the named records, from one pass over the immutable receipts.
pub(super) fn revisions(
    tx: &redb::ReadTransaction,
    generation: &str,
    ids: HashSet<&str>,
) -> Result<HashMap<String, Revisions>> {
    let mut snapshots: HashMap<String, Revisions> = ids
        .into_iter()
        .map(|id| (id.to_owned(), BTreeMap::new()))
        .collect();
    for entry in tx
        .open_table(OPERATIONS)
        .map_err(unavailable)?
        .iter()
        .map_err(unavailable)?
    {
        let (_, bytes) = entry.map_err(unavailable)?;
        let mut op: Value = serde_json::from_slice(bytes.value())?;
        let current = op["generation"] == generation;
        let record = op["receipt"]["record"].take();
        let (Some(id), Some(revision)) = (record["id"].as_str(), record["revision"].as_u64())
        else {
            continue;
        };
        let Some(revisions) = snapshots.get_mut(id) else {
            continue;
        };
        if revisions.get(&revision).is_none_or(|kept| !kept.0) {
            revisions.insert(revision, (current, record));
        }
    }
    Ok(snapshots)
}

/// The latest `max` revisions of `record`, oldest first, each with what changed and an excerpt,
/// and how many earlier ones were left out.
pub(super) fn history(
    revisions: Option<Revisions>,
    record: &Value,
    max: usize,
    view: Option<MemoryView>,
) -> (Vec<Value>, usize) {
    let mut revisions = revisions.unwrap_or_default();
    if let Some(revision) = record["revision"].as_u64() {
        revisions.entry(revision).or_insert((true, record.clone()));
    }
    let total = revisions.len();
    if view == Some(MemoryView::Memories) {
        revisions.retain(|_, (_, entry)| memory_space(entry) != crate::capture::Space::Working);
    }
    let history = revisions
        .iter()
        .map(|(revision, (_, s))| {
            let previous = revision.checked_sub(1).and_then(|p| revisions.get(&p));
            let changed = previous.map_or(Value::Null, |(_, p)| {
                json!(
                    CHANGED
                        .into_iter()
                        .filter(|k| p.get(*k) != s.get(*k))
                        .collect::<Vec<_>>()
                )
            });
            json!({
                "revision": revision,
                "actor": s["actor"],
                "at": s["updatedAt"],
                "changed": changed,
                "truncated": s["content"].as_str().unwrap_or_default().encode_utf16().count()>400,
                "excerpt": excerpt(s["content"].as_str().unwrap_or_default(), 400),
            })
        })
        .collect::<Vec<_>>();
    let omitted = history.len().saturating_sub(max);
    (history[omitted..].to_vec(), total - history.len() + omitted)
}
