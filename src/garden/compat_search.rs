//! Optional learned v1 retrieval over native canonical records and disposable redb vectors.
#[cfg(test)]
#[path = "memory_query_tests.rs"]
mod memory_query_tests;
use super::{
    View, gardener::index::Requests, metadata, principal, recallable, recent, unavailable,
    unsettled, view::MemoryView, visible_records,
};
use crate::{
    contracts::{self, Auth},
    embedding::{EmbeddingProfile, LocalEmbedder},
    error::{Error, Result, invalid},
    garden::store::GardenStore,
    lexical,
    memory_controls::Area,
    search::{
        self, Mode, Progress, Query, Record, Snapshot, WordLead,
        cache::{self, Entry, Vector},
        question::Phrase,
        terms::{TermKey, Terms},
    },
};
use chrono::SecondsFormat;
use redb::{Durability, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Derived vectors shared by every client: keyed by embedding profile and record ID and
/// valid only for the exact canonical revision and text digest they were computed from.
/// Rows use the binary layout in `search::cache`. Visibility is enforced when a caller's
/// authorized snapshot selects records, never by the cache. Earlier per-client caches
/// lived in `garden_v1_vectors_v1`, and JSON rows in `garden_v1_vectors_v2`.
const VECTORS: TableDefinition<(&str, &str), &[u8]> = TableDefinition::new("garden_v1_vectors_v3");
const PREVIOUS_VECTORS: TableDefinition<(&str, &str), &[u8]> =
    TableDefinition::new("garden_v1_vectors_v2");
const LEGACY_VECTORS: TableDefinition<(&str, &str), &[u8]> =
    TableDefinition::new("garden_v1_vectors_v1");
/// Durable indexing progress and per-record failures; derived and rebuildable.
const INDEX_STATE: TableDefinition<&str, &[u8]> = TableDefinition::new("garden_v1_index_state");
/// A failed record is retried after this long, or at once when its revision changes.
const RETRY_FAILED_AFTER: chrono::Duration = chrono::Duration::hours(6);
/// An idle indexing pass refreshes its recorded run time this often, not on every check.
const IDLE_STATE_REFRESH: chrono::Duration = chrono::Duration::minutes(10);
const MODEL_WAIT: Duration = Duration::from_secs(5);
/// Longest a failed model wait and load may take before a literal fallback reads the
/// records again instead of answering from the snapshot taken before them.
const SNAPSHOT_STILL_FRESH: Duration = Duration::from_millis(50);
const MAX_RECORDS: usize = 8;
const MAX_PASSAGES: usize = 32;

/// One normalized vector with byte offsets into the canonical title-newline-content text.
#[derive(Debug, Clone)]
pub struct EncodedPassage {
    pub start: usize,
    pub end: usize,
    pub values: Vec<f32>,
}
/// Bounded encoder passages and truthful coverage of the canonical record text.
#[derive(Debug, Clone)]
pub struct EncodedPassages {
    pub passages: Vec<EncodedPassage>,
    pub partial: bool,
}
/// Trusted local encoder installed by the host; requests never select models or providers.
pub trait Encoder {
    fn profile(&self) -> EmbeddingProfile;
    fn query(&self, text: &str) -> Result<Vec<f32>>;
    fn passages(&self, text: &str) -> Result<EncodedPassages>;
}
impl Encoder for LocalEmbedder {
    fn profile(&self) -> EmbeddingProfile {
        LocalEmbedder::profile(self)
    }
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        LocalEmbedder::query(self, text)
    }
    fn passages(&self, text: &str) -> Result<EncodedPassages> {
        let plan = LocalEmbedder::passages(self, text)?;
        Ok(EncodedPassages {
            partial: plan.partial,
            passages: plan
                .passages
                .iter()
                .map(|p| {
                    Ok(EncodedPassage {
                        start: p.start,
                        end: p.end,
                        values: self.embed(p)?,
                    })
                })
                .collect::<Result<_>>()?,
        })
    }
}
/// Reapply the same authority on every read, including fallback and post-encoding checks.
/// Only the in-process, authenticated Explorer route selects the owner view.
#[derive(Clone, Copy)]
enum Audience<'a> {
    Client(&'a Auth),
    Explorer(
        Option<Area>,
        Option<MemoryView>,
        Option<super::settings::PrivacyFilter>,
    ),
}

/// A trusted host chooses the pinned asset set. A search request cannot select one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalModel {
    MiniLm,
    MultilingualE5,
}
impl LocalModel {
    pub fn profile(self) -> EmbeddingProfile {
        match self {
            Self::MiniLm => crate::embedding::profile(),
            Self::MultilingualE5 => crate::embedding::e5_profile(),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::MiniLm => crate::embedding::MODEL_ID,
            Self::MultilingualE5 => crate::embedding::E5_ID,
        }
    }

    /// Verify the selected assets without loading a model.
    /// # Errors
    /// Returns a configuration error for a relative directory.
    pub fn status(self, dir: &std::path::Path) -> Result<Value> {
        match self {
            Self::MiniLm => crate::embedding::status(dir),
            Self::MultilingualE5 => crate::embedding::e5_status(dir),
        }
    }
}

/// Reusable optional local model; loading verifies installed assets and never downloads anything.
#[derive(Debug)]
pub struct NativeSearch {
    choice: LocalModel,
    reader: Option<search::reader::Reader>,
    audit_citations: bool,
    model_dir: Option<PathBuf>,
    gate: Mutex<()>,
    model: Mutex<Option<LocalEmbedder>>,
    /// When a search or the indexer last needed the model.
    model_used: Mutex<Instant>,
    /// Set once the installed assets have loaded, so later idle checks need no model.
    model_verified: AtomicBool,
    /// Set while an owner service runs the background indexer.
    background: AtomicBool,
    /// Last model load failure, reported by index status without retrying the load.
    model_error: Mutex<Option<String>>,
    /// Word terms of recently searched records, in memory only.
    terms: Terms,
    /// Vectors of recently searched records, in memory only.
    vectors: Mutex<VectorCache>,
    /// Write transactions the search path has opened.
    search_writes: AtomicU64,
}
impl NativeSearch {
    /// Select explicit local assets without loading them.
    pub fn new(model_dir: PathBuf) -> Self {
        Self::with_model(model_dir, LocalModel::MiniLm)
    }
    /// Explicit host configuration for isolated comparisons. No asset autodetection.
    pub fn with_model(model_dir: PathBuf, choice: LocalModel) -> Self {
        Self::configured(Some(model_dir), choice)
    }
    /// Opt in to offline passage verification. The directory must contain
    /// both pinned models. Unavailable assets leave the ordinary checks intact.
    #[must_use]
    pub fn with_reader(mut self, dir: PathBuf) -> Self {
        self.reader = Some(search::reader::Reader::new(dir));
        self
    }

    /// Verify the first five ranked leads with one pinned local extractive model.
    /// This profile never adds or reranks search results.
    #[must_use]
    pub fn with_compact_reader(mut self, dir: PathBuf) -> Self {
        self.reader = Some(search::reader::Reader::compact(dir));
        self
    }

    /// Check weak citations after ranking. Rejected hits remain available as leads.
    #[must_use]
    pub fn with_citation_audit(mut self) -> Self {
        self.audit_citations = true;
        self
    }

    /// Identify the optional evidence policy without loading an encoder.
    pub fn citation_policy(&self) -> Option<&'static str> {
        self.audit_citations.then_some(search::CITATION_POLICY)
    }

    /// Load and check the exact assets before an isolated comparison.
    pub fn verify_reader(&self) -> Result<&'static str> {
        self.reader
            .as_ref()
            .filter(|r| r.available())
            .map(search::reader::Reader::policy)
            .ok_or_else(|| Error::domain("MODEL_UNAVAILABLE", "Local passage reader unavailable"))
    }

    fn reader_for(&self, query: &Query) -> Option<&search::reader::Reader> {
        self.reader.as_ref().filter(|r| r.for_query(query))
    }
    /// Resolve the configured local model directory without accessing a provider or network.
    pub fn from_environment() -> Self {
        let profile = std::env::var_os("MOTHER_SEARCH_PROFILE");
        let search = match profile.as_deref().map(std::ffi::OsStr::to_str) {
            None | Some(Some("minilm")) => {
                Self::configured(crate::embedding::model_directory().ok(), LocalModel::MiniLm)
            }
            Some(Some("multilingual-e5-small")) => {
                let dir = std::env::var_os("MOTHER_MODEL_DIR")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute());
                Self::configured(dir, LocalModel::MultilingualE5)
            }
            _ => {
                let mut search = Self::configured(None, LocalModel::MiniLm);
                search.model_error = Mutex::new(Some(
                    "Unknown MOTHER_SEARCH_PROFILE. Use minilm or multilingual-e5-small.".into(),
                ));
                return search;
            }
        };
        match std::env::var_os("MOTHER_READER_DIR") {
            Some(path) => search.with_reader(path.into()),
            None => search,
        }
    }
    fn configured(model_dir: Option<PathBuf>, choice: LocalModel) -> Self {
        Self {
            choice,
            reader: None,
            audit_citations: false,
            model_dir,
            gate: Mutex::new(()),
            model: Mutex::new(None),
            model_used: Mutex::new(Instant::now()),
            model_verified: AtomicBool::new(false),
            background: AtomicBool::new(false),
            model_error: Mutex::new(None),
            terms: Terms::default(),
            vectors: Mutex::new(VectorCache::default()),
            search_writes: AtomicU64::new(0),
        }
    }
    /// Write transactions this service's search path has opened. A search with nothing
    /// to publish opens none.
    pub fn write_transactions(&self) -> u64 {
        self.search_writes.load(Ordering::Relaxed)
    }
    /// Search with the pinned local model and a native derived cache.
    pub fn search(&self, store: &GardenStore, auth: &Auth, mut args: Value) -> Result<Value> {
        let auth = auth.with_conversation(&mut args)?;
        self.execute(store, Audience::Client(&auth), Query::parse(args)?)
    }
    /// Retrieve attributed evidence for a question, using only the current visible snapshot.
    ///
    /// # Errors
    /// Returns authorization, invalid request, stale cursor and storage failures.
    pub fn query(&self, store: &GardenStore, auth: &Auth, mut args: Value) -> Result<Value> {
        let auth = auth.with_conversation(&mut args)?;
        self.execute(store, Audience::Client(&auth), Query::question(args)?)
    }
    /// Query the live owner Garden with the same area exclusions as its reading room.
    /// Never dispatch this owner-only method through the client or MCP routes.
    ///
    /// # Errors
    /// Returns validation, stale cursor and storage failures.
    pub fn owner_query(&self, store: &GardenStore, mut args: Value) -> Result<Value> {
        let area = match args.as_object_mut().and_then(|map| map.remove("area")) {
            None => None,
            Some(Value::String(name)) if name == "all" => None,
            Some(value @ Value::String(_)) => Some(serde_json::from_value::<Area>(value)?),
            Some(_) => return Err(invalid("Expected a Garden area name")),
        };
        let view = args
            .as_object_mut()
            .and_then(|map| map.remove("memoryView"))
            .map(serde_json::from_value::<MemoryView>)
            .transpose()?;
        let privacy = args
            .as_object_mut()
            .and_then(|map| map.remove("privacy"))
            .map(serde_json::from_value)
            .transpose()?;
        let all_kinds = matches!(view, Some(MemoryView::Working | MemoryView::All))
            && args.get("kind").is_none();
        let mut query = Query::question(args)?;
        if all_kinds {
            query.kind = None;
        }
        self.execute(store, Audience::Explorer(area, view, privacy), query)
    }
    fn execute(&self, store: &GardenStore, auth: Audience<'_>, mut query: Query) -> Result<Value> {
        query.audit_citations = self.audit_citations;
        let snapshot = capture(store, auth, &query, &self.terms)?;
        if query.mode == Mode::Literal {
            return snapshot.literal_response(&query, None);
        }
        let Ok(_gate) = self.gate.try_lock() else {
            return snapshot.literal_response(&query, Some("model_busy"));
        };
        let since_snapshot = Instant::now();
        let Some(mut model) = self.wait_model(MODEL_WAIT) else {
            return fallback(store, auth, &query, &self.terms, "model_busy");
        };
        if self.load(&mut model).is_err() {
            drop(model);
            if let Some(reader) = self.reader_for(&query) {
                let fingerprint = snapshot.fingerprint.clone();
                let page = snapshot.literal_with_reader(
                    &query,
                    Some("model_unavailable"),
                    Some(reader),
                )?;
                return self.after_read(store, auth, &query, &fingerprint, page);
            }
            // Missing assets fail at once and the snapshot still answers. Waiting for the
            // model or reading invalid weights can take seconds, and a revocation or
            // revision may have landed meanwhile, so then read again.
            if since_snapshot.elapsed() <= SNAPSHOT_STILL_FRESH {
                return snapshot.literal_response(&query, Some("model_unavailable"));
            }
            return fallback(store, auth, &query, &self.terms, "model_unavailable");
        }
        let encoder = model
            .as_ref()
            .ok_or_else(|| Error::domain("MODEL_UNAVAILABLE", "Local model unavailable"))?;
        run(self, store, auth, &query, snapshot, encoder)
    }
    /// Reading can outlast a grant or a revision. Never serve the earlier
    /// ranking when the authorized snapshot changed during inference.
    fn after_read(
        &self,
        store: &GardenStore,
        auth: Audience<'_>,
        query: &Query,
        before: &str,
        page: Value,
    ) -> Result<Value> {
        let current = capture(store, auth, query, &self.terms)?;
        if current.fingerprint != before {
            return current.literal_response(query, Some("workspace_changed"));
        }
        Ok(page)
    }
    fn wait_model(&self, wait: Duration) -> Option<MutexGuard<'_, Option<LocalEmbedder>>> {
        let started = Instant::now();
        loop {
            match self.model.try_lock() {
                Ok(guard) => return Some(guard),
                Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                    return Some(poisoned.into_inner());
                }
                Err(std::sync::TryLockError::WouldBlock) if started.elapsed() < wait => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(std::sync::TryLockError::WouldBlock) => return None,
            }
        }
    }
    /// Load the pinned local model from installed assets only; never downloads.
    fn load(&self, model: &mut Option<LocalEmbedder>) -> Result<()> {
        *self.model_used.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        if model.is_some() {
            return Ok(());
        }
        let loaded = self
            .model_dir
            .as_deref()
            .ok_or_else(|| {
                Error::domain(
                    "MODEL_UNAVAILABLE",
                    "No local embedding model directory is configured",
                )
            })
            .and_then(|path| match self.choice {
                LocalModel::MiniLm => LocalEmbedder::load(path),
                LocalModel::MultilingualE5 => LocalEmbedder::load_e5(path),
            });
        let mut error = self.model_error.lock().unwrap_or_else(|e| e.into_inner());
        match loaded {
            Ok(loaded) => {
                *model = Some(loaded);
                *error = None;
                self.model_verified.store(true, Ordering::Release);
                Ok(())
            }
            Err(e) => {
                *error = Some(e.to_string());
                Err(e)
            }
        }
    }
    /// Mark whether an owner service is running the background indexer.
    pub fn set_background(&self, running: bool) {
        self.background.store(running, Ordering::Release);
    }
    /// Free the model and the vectors held for it once neither searches nor the indexer
    /// have needed them for `idle`. The next use loads the same verified assets again.
    /// Returns whether a loaded model was released.
    pub fn release_idle(&self, idle: Duration) -> bool {
        let used = *self.model_used.lock().unwrap_or_else(|e| e.into_inner());
        if used.elapsed() < idle {
            return false;
        }
        let Ok(mut model) = self.model.try_lock() else {
            return false;
        };
        if model.take().is_none() {
            return false;
        }
        *self.vectors.lock().unwrap_or_else(|e| e.into_inner()) = VectorCache::default();
        true
    }
    /// Index at most one pending record with the installed local model, unlocking the
    /// model afterwards so searches can use it. Returns `None` when the model is busy.
    /// Once the assets have loaded, a pass with nothing to embed does not load them again.
    /// # Errors
    /// `MODEL_UNAVAILABLE` when no verified local model is installed; storage failures.
    pub fn index_next(&self, store: &GardenStore) -> Result<Option<IndexReport>> {
        let Some(mut model) = self.wait_model(Duration::from_millis(200)) else {
            return Ok(None);
        };
        if !self.model_verified.load(Ordering::Acquire) {
            self.load(&mut model)?;
        }
        let slot = &mut *model;
        index_pass(store, &self.choice.profile(), 1, || {
            self.load(slot)?;
            slot.as_ref()
                .map(|encoder| encoder as &dyn Encoder)
                .ok_or_else(|| Error::domain("MODEL_UNAVAILABLE", "Local model unavailable"))
        })
        .map(Some)
    }
    /// Index status over the records `auth` may read (all eligible records for `None`).
    /// # Errors
    /// Authorization and storage failures.
    pub fn index_status(&self, store: &GardenStore, auth: Option<&Auth>) -> Result<Value> {
        let mut status = index_status(store, auth, &self.choice.profile())?;
        let loaded = self.model.try_lock().map(|m| m.is_some()).unwrap_or(true);
        let error = self
            .model_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        status["model"]["state"] = json!(if loaded {
            "loaded"
        } else if self.model_dir.is_none() {
            "not_configured"
        } else if error.is_some() {
            "unavailable"
        } else {
            "not_loaded"
        });
        status["model"]["error"] = json!(error);
        status["backgroundIndexing"] = json!(self.background.load(Ordering::Acquire));
        status["searchWriteTransactions"] = json!(self.write_transactions());
        if !loaded && (self.model_dir.is_none() || error.is_some()) {
            status["limitation"] = json!(
                "No verified local embedding model is installed, so semantic ranking is unavailable. Literal search still covers every authorized record. Mother never downloads models or sends memory content anywhere."
            );
        }
        Ok(status)
    }
    /// `mother_get_context` with this service's term cache. Same contract and result as
    /// `GardenStore::v1_context`; a `query` reuses the cached terms of unchanged records.
    /// # Errors
    /// Authorization, validation and storage failures, as for `v1_context`.
    pub fn context(
        &self,
        store: &GardenStore,
        auth: &Auth,
        args: Value,
        profiles: &crate::recall_profiles::RecallProfiles,
    ) -> Result<Value> {
        store.v1_context_with_terms(auth, args, profiles, Some(&self.terms))
    }
    /// Records the term cache holds, and documents built since this service started.
    pub fn term_cache_stats(&self) -> (usize, u64) {
        self.terms.stats()
    }
    /// Search through an explicitly installed trusted encoder, including synthetic qualification adapters.
    pub fn search_with(
        &self,
        store: &GardenStore,
        auth: &Auth,
        mut args: Value,
        encoder: &dyn Encoder,
    ) -> Result<Value> {
        let auth = auth.with_conversation(&mut args)?;
        let auth = Audience::Client(&auth);
        let query = Query::parse(args)?;
        let snapshot = capture(store, auth, &query, &self.terms)?;
        if query.mode == Mode::Literal {
            return snapshot.literal_response(&query, None);
        }
        let Ok(_gate) = self.gate.try_lock() else {
            return snapshot.literal_response(&query, Some("model_busy"));
        };
        run(self, store, auth, &query, snapshot, encoder)
    }
}

/// One decoded vector row.
struct Row {
    revision: u64,
    digest: String,
    entry: Entry,
}
fn decode_row(bytes: &[u8], dimensions: usize) -> Result<Row> {
    let (revision, digest, entry) = cache::decode(bytes, dimensions)?;
    Ok(Row {
        revision,
        digest,
        entry,
    })
}

/// A row's size and header, enough to tell whether it is current.
struct RowHead {
    bytes: usize,
    header: cache::Header,
}

/// Vectors of recently searched records for one embedding profile, reused only for
/// the exact revision and digest they were read or written for. Derived, in memory,
/// bounded by the profile's byte limit and emptied when the profile changes.
#[derive(Debug, Default)]
struct VectorCache {
    scope: String,
    entries: HashMap<String, Held>,
    bytes: usize,
}
#[derive(Debug)]
struct Held {
    revision: u64,
    digest: Arc<str>,
    entry: Arc<Entry>,
    bytes: usize,
}
impl VectorCache {
    /// Start over when the embedding profile changed.
    fn for_scope(&mut self, scope: &str) {
        if self.scope != scope {
            *self = Self {
                scope: scope.to_owned(),
                ..Self::default()
            };
        }
    }
    /// Keep entries, emptying first when one would pass the byte limit.
    fn remember(&mut self, scope: &str, limit: usize, rows: Vec<(String, Held)>) {
        self.for_scope(scope);
        for (id, held) in rows {
            if let Some(old) = self.entries.remove(&id) {
                self.bytes -= old.bytes;
            }
            if held.bytes > limit {
                continue;
            }
            if self.bytes + held.bytes > limit {
                self.entries.clear();
                self.bytes = 0;
            }
            self.bytes += held.bytes;
            self.entries.insert(id, held);
        }
    }
}
/// Estimated memory one held entry takes: its row bytes and its key.
fn held_bytes(id: &str, row_bytes: usize) -> usize {
    row_bytes + id.len() + 64
}

/// Running totals of one profile's vector rows, kept beside indexing state.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Usage {
    bytes: usize,
    passages: usize,
}
fn usage_key(scope: &str) -> String {
    format!("usage:{scope}")
}
/// The scope's totals, rebuilt by one scan of its rows when missing or unreadable.
/// Opens and closes the vector table itself, so call it before holding that table.
fn read_usage(tx: &redb::WriteTransaction, scope: &str) -> Result<Usage> {
    {
        let state = tx.open_table(INDEX_STATE).map_err(unavailable)?;
        if let Some(row) = state.get(usage_key(scope).as_str()).map_err(unavailable)?
            && let Ok(usage) = serde_json::from_slice::<Usage>(row.value())
        {
            return Ok(usage);
        }
    }
    let table = tx.open_table(VECTORS).map_err(unavailable)?;
    let mut usage = Usage::default();
    for row in table.range((scope, "")..).map_err(unavailable)? {
        let (key, value) = row.map_err(unavailable)?;
        if key.value().0 != scope {
            break;
        }
        usage.bytes = usage.bytes.saturating_add(value.value().len());
        usage.passages = usage
            .passages
            .saturating_add(cache::passages_in(value.value()));
    }
    Ok(usage)
}
fn write_usage(tx: &redb::WriteTransaction, scope: &str, usage: Usage) -> Result<()> {
    let mut state = tx.open_table(INDEX_STATE).map_err(unavailable)?;
    state
        .insert(
            usage_key(scope).as_str(),
            serde_json::to_vec(&usage)?.as_slice(),
        )
        .map_err(unavailable)?;
    Ok(())
}

fn capture(
    store: &GardenStore,
    auth: Audience<'_>,
    query: &Query,
    terms: &Terms,
) -> Result<Snapshot> {
    let tx = store.db.begin_read().map_err(unavailable)?;
    capture_in(&tx, store, auth, query, terms)
}
fn capture_in(
    tx: &impl View,
    store: &GardenStore,
    auth: Audience<'_>,
    query: &Query,
    terms: &Terms,
) -> Result<Snapshot> {
    let workspace = metadata(tx, "workspace")?;
    let mut fingerprint = Sha256::new();
    fingerprint.update(workspace.to_string().as_bytes());
    let settings = super::settings::Settings::load(tx)?;
    let (access_binding, access, persona, values) = match auth {
        Audience::Client(auth) => {
            let mut caller = principal(tx, auth, "read")?;
            super::memory_controls::narrow(tx, auth, &mut caller)?;
            let access = caller.access;
            let persona =
                if query.plan.is_some() || access.mode == crate::access::AccessMode::Shared {
                    Value::Null
                } else {
                    metadata(tx, "persona")?
                };
            for part in [
                persona.to_string(),
                serde_json::to_string(&access)?,
                // Equal grants can see the same ranking, but a continuation belongs to the
                // client whose previous page ended at that position, with any response budget.
                serde_json::to_string(&auth.client_id)?,
                serde_json::to_string(&auth.conversation_id)?,
                super::memory_controls::stamp(tx, auth)?.to_string(),
            ] {
                fingerprint.update(part.as_bytes());
            }
            let mut values = if query.args["includeArchived"] == true {
                let mut values = super::summary_review::records(tx, |id| {
                    access.allows(id) && !settings.keepsake(id)
                })?;
                for r in &mut values {
                    if settings.archived(r) {
                        let id = contracts::string(r, "id")?.to_owned();
                        settings.label_lifecycle(&access, &id, r);
                    }
                }
                values
            } else {
                visible_records(tx, &access, &settings)?
            };
            values.retain(recallable);
            if query.kind.as_deref() == Some("memory") {
                let area = super::memory_controls::owner_areas(tx)?;
                values.retain(|r| super::engineering::show(r, area(r)));
            }
            (
                serde_json::to_value(&access)?,
                access.metadata(),
                persona,
                values,
            )
        }
        Audience::Explorer(wanted, view, privacy) => {
            let area = super::memory_controls::owner_areas(tx)?;
            let mut values = super::summary_review::records(tx, |_| true)?;
            super::view::retain_browsable(
                &mut values,
                &area,
                wanted,
                view,
                &settings,
                false,
                super::view::Collection::Living,
            );
            let mut access = json!({"mode":"owner","area":wanted.map_or(json!("all"),|a|json!(a))});
            if let Some(view) = view {
                access["memoryView"] = json!(view);
            }
            if let Some(privacy) = privacy {
                values.retain(|r| privacy.matches(&settings, r));
                access["privacy"] = json!(privacy);
            }
            fingerprint.update(access.to_string().as_bytes());
            (access.clone(), access, Value::Null, values)
        }
    };
    let query_name = super::settings::words(&query.text);
    let names = settings.names(&query_name);
    fingerprint.update(serde_json::to_string(&names)?.as_bytes());
    let mentioned = if query.mode == Mode::Hybrid && access["mode"] != "shared" {
        settings.mentioned_project(&query_name)
    } else {
        Vec::new()
    };
    let intent = search::dialogue::Intent::new(query, &mentioned);
    if intent.is_some() {
        fingerprint.update(serde_json::to_vec(&mentioned)?);
    }
    // Word statistics come only from the records this caller can read and recall.
    let (values, date_coverage) = if let Some(plan) = &query.plan {
        super::memory_query::select(query, plan, &settings, values)?
    } else {
        (values, None)
    };
    if let Some(coverage) = &date_coverage {
        fingerprint.update(serde_json::to_vec(coverage)?);
    }
    let mut texts = Vec::with_capacity(values.len());
    for value in &values {
        let title = contracts::string(value, "title")?;
        let content = contracts::string(value, "content")?;
        texts.push((
            contracts::string(value, "id")?.to_owned(),
            contracts::integer(value, "revision", 1, 9007199254740991)?,
            title.len(),
            format!("{title}\n{content}"),
        ));
    }
    let keys = texts
        .iter()
        .map(|(id, revision, title_len, text)| TermKey {
            id,
            revision: *revision,
            text,
            title_len: *title_len,
        })
        .collect::<Vec<_>>();
    let prepared = terms.prepare(&keys);
    drop(keys);
    let words = lexical::Query::new(&query.text);
    let statistics = lexical::Statistics::new(prepared.iter().map(|p| p.document.as_ref()), &words);
    let focus = query
        .plan
        .as_ref()
        .and_then(|p| p.focus.as_deref())
        .map(|text| {
            search::question::Focus::new(text, prepared.iter().map(|p| p.document.as_ref()))
        });
    let mut records = Vec::with_capacity(values.len());
    let anchors = search::working::Anchors::new(query);
    let mut buffer = Vec::new();
    for ((value, prepared), (id, revision, _, text)) in values.into_iter().zip(prepared).zip(texts)
    {
        buffer.clear();
        serde_json::to_writer(&mut buffer, &value)?;
        fingerprint.update(&buffer);
        let matched = query.phrase(&prepared.lowered);
        let phrase = matched == Phrase::Match;
        let (focused, alternate) = focus
            .as_ref()
            .map(|f| f.score(&prepared))
            .unwrap_or_default();
        let lexical = statistics.score(&prepared.document, &words).or(alternate);
        let support = intent
            .as_ref()
            .filter(|_| query.includes_value(&value))
            .and_then(|i| i.assess(&prepared.lowered, &value));
        let alias = (!phrase && !focused && lexical.is_none() && names.len() > 1)
            .then(|| super::settings::project_match(&value, &names))
            .flatten()
            .map(str::to_owned);
        let word_lead =
            if phrase || focused || lexical.is_some() || alias.is_some() || support.is_some() {
                None
            } else {
                statistics
                    .score_forms(&prepared.document, &words)
                    .map(WordLead::Form)
                    .or_else(|| (matched == Phrase::Fragment).then_some(WordLead::Fragment))
            };
        let mut record = Record {
            id,
            revision,
            digest: prepared.digest,
            text,
            literal: phrase
                || focused
                || lexical.is_some()
                || word_lead.is_some()
                || alias.is_some()
                || matches!(support, Some(search::dialogue::Support::Related { .. })),
            support,
            focused,
            value,
            phrase,
            lexical,
            word_lead,
            alias,
        };
        if record.value["kind"] == "checkpoint" && query.mode != Mode::Literal {
            search::working::append_steps(&mut record.text, &record.value);
            record.digest = contracts::hash(&record.text).into();
        }
        if query.mode == Mode::Hybrid
            && (!anchors.is_empty() || record.value["kind"] == "checkpoint")
            && query.includes(&record)
            && super::view::memory_space(&record.value) == crate::capture::Space::Working
            && let Some(lead) = anchors
                .find(&record)
                .or_else(|| search::working::step_lead(query, &words, &record))
        {
            record.literal = true;
            record.support = Some(lead);
        }
        records.push(record);
    }
    search::include_cross_language(query, &mut records);
    let mut base = json!({"workspace":workspace,"access":access,
        "capturedAt":store.clock.now().to_rfc3339_opts(SecondsFormat::Millis,true)});
    if query.plan.is_some() {
        if let Some(coverage) = date_coverage {
            base["dateCoverage"] = coverage;
        }
        base["note"] = json!(
            "Use mother_get_record with each id to verify the revision and sources. Missing event dates are unknown. Match counts describe accessible evidence only."
        );
    } else {
        let mut work = records
            .iter()
            .filter(|r| unsettled(&r.value))
            .map(|r| &r.value)
            .collect::<Vec<_>>();
        work.sort_unstable_by(|a, b| recent(a, b));
        base["unsettledWorkTruncated"] = json!(work.len() > 20);
        base["unsettledWork"] = Value::Array(
            work.into_iter()
                .take(20)
                .map(|r| json!({"id":r["id"],"kind":r["kind"],"status":r["status"]}))
                .collect(),
        );
        base["note"] = json!(
            "Excerpts and similarity scores are navigation, not evidence of truth. Resolve full records before editing or acting. A handoff does not pause running jobs."
        );
        if access["mode"] != "shared" && query.view.include_persona {
            base["persona"] = persona;
            base["contextSections"] = json!({"persona":"included","pinned":"not_applicable"});
        } else if access["mode"] != "shared" {
            base["contextSections"] = json!({"persona":"excluded","pinned":"not_applicable"});
        }
    }
    Ok(Snapshot {
        access_binding,
        records,
        base,
        fingerprint: format!("{:x}", fingerprint.finalize()),
    })
}
fn fallback(
    store: &GardenStore,
    auth: Audience<'_>,
    query: &Query,
    terms: &Terms,
    reason: &str,
) -> Result<Value> {
    capture(store, auth, query, terms)?.literal_response(query, Some(reason))
}
/// One derived index per embedding profile, shared by all clients. Vectors are a pure
/// function of the canonical text and never select which records a caller may see.
fn scope(profile: &EmbeddingProfile) -> String {
    contracts::hash(&format!(
        "garden-v1-shared-vectors|{}",
        profile.fingerprint()
    ))
}
fn validate_profile(profile: &EmbeddingProfile) -> Result<()> {
    if profile.version != 1
        || profile.dimensions == 0
        || profile.dimensions > 4096
        || profile.model.trim().is_empty()
        || profile.model.len() > 200
        || profile.profile.trim().is_empty()
        || profile.profile.len() > 200
    {
        return Err(invalid("Invalid native embedding profile"));
    }
    Ok(())
}
fn validate_vector(values: &[f32], dimensions: usize) -> Result<()> {
    let norm: f64 = values.iter().map(|v| f64::from(*v).powi(2)).sum();
    if values.len() != dimensions
        || values.iter().any(|v| !v.is_finite())
        || !(0.98..=1.02).contains(&norm)
    {
        return Err(Error::domain(
            "MODEL_UNAVAILABLE",
            "Invalid normalized local embedding",
        ));
    }
    Ok(())
}
fn validate_entry(entry: &Entry, text: &str, dimensions: usize) -> Result<()> {
    if entry.vectors.len() > 32 {
        return Err(invalid("Too many native embedding passages"));
    }
    for vector in &entry.vectors {
        if vector.start >= vector.end
            || vector.end > text.len()
            || !text.is_char_boundary(vector.start)
            || !text.is_char_boundary(vector.end)
        {
            return Err(invalid("Invalid native embedding span"));
        }
        validate_vector(&vector.values, dimensions)?;
    }
    Ok(())
}
/// Vectors for the snapshot's records: from memory when held for the same revision and
/// digest, otherwise read from disk and then held. A damaged row that is read fails the
/// load; rows that are not read are never examined.
fn load_cached(
    search: &NativeSearch,
    store: &GardenStore,
    scope: &str,
    snapshot: &Snapshot,
    profile: &EmbeddingProfile,
) -> Result<HashMap<String, Arc<Entry>>> {
    let mut cached = HashMap::new();
    let mut missing = Vec::new();
    {
        let mut memory = search.vectors.lock().unwrap_or_else(|e| e.into_inner());
        memory.for_scope(scope);
        for r in &snapshot.records {
            match memory.entries.get(&r.id) {
                Some(held) if held.revision == r.revision && *held.digest == *r.digest => {
                    cached.insert(r.id.clone(), Arc::clone(&held.entry));
                }
                _ => missing.push(r),
            }
        }
    }
    if missing.is_empty() {
        return Ok(cached);
    }
    let tx = store.db.begin_read().map_err(unavailable)?;
    let table = match tx.open_table(VECTORS) {
        Ok(t) => t,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(cached),
        Err(e) => return Err(unavailable(e)),
    };
    let mut loaded = Vec::new();
    for r in missing {
        if let Some(bytes) = table.get((scope, r.id.as_str())).map_err(unavailable)? {
            let row = decode_row(bytes.value(), profile.dimensions)?;
            if row.revision == r.revision && *row.digest == *r.digest {
                validate_entry(&row.entry, &r.text, profile.dimensions)?;
                let entry = Arc::new(row.entry);
                cached.insert(r.id.clone(), Arc::clone(&entry));
                loaded.push((
                    r.id.clone(),
                    Held {
                        revision: r.revision,
                        digest: Arc::clone(&r.digest),
                        entry,
                        bytes: held_bytes(&r.id, bytes.value().len()),
                    },
                ));
            }
        }
    }
    drop((table, tx));
    search
        .vectors
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remember(scope, cache::limits(profile.dimensions).bytes, loaded);
    Ok(cached)
}
fn run(
    search: &NativeSearch,
    store: &GardenStore,
    auth: Audience<'_>,
    query: &Query,
    initial: Snapshot,
    encoder: &dyn Encoder,
) -> Result<Value> {
    let terms = &search.terms;
    let profile = encoder.profile();
    if validate_profile(&profile).is_err() {
        return fallback(store, auth, query, terms, "embedding_failed");
    }
    let scope = scope(&profile);
    let limits = cache::limits(profile.dimensions);
    let mut cached = match load_cached(search, store, &scope, &initial, &profile) {
        Ok(cached) => cached,
        Err(_) => return fallback(store, auth, query, terms, "cache_unavailable"),
    };
    let alternate = query
        .plan
        .as_ref()
        .and_then(|p| p.focus.as_deref())
        .filter(|s| *s != query.text);
    let mut vectors = Vec::new();
    for text in std::iter::once(query.text.as_str()).chain(alternate) {
        match encoder.query(text).and_then(|v| {
            validate_vector(&v, profile.dimensions)?;
            Ok(v)
        }) {
            Ok(v) => vectors.push(v),
            Err(_) => return fallback(store, auth, query, terms, "embedding_failed"),
        }
    }
    let mut staged = Vec::new();
    let mut progress = Progress::default();
    for r in &initial.records {
        if cached.contains_key(&r.id) {
            continue;
        }
        if progress.new_records >= MAX_RECORDS {
            break;
        }
        let plan = match encoder.passages(&r.text) {
            Ok(plan) => plan,
            Err(_) => return fallback(store, auth, query, terms, "embedding_failed"),
        };
        if plan.passages.len() > 32 {
            return fallback(store, auth, query, terms, "embedding_failed");
        }
        if progress.new_passages + plan.passages.len() > MAX_PASSAGES {
            break;
        }
        let entry = Entry {
            partial: plan.partial,
            vectors: plan
                .passages
                .into_iter()
                .map(|v| Vector {
                    start: v.start,
                    end: v.end,
                    values: v.values,
                })
                .collect(),
        };
        if validate_entry(&entry, &r.text, profile.dimensions).is_err() {
            return fallback(store, auth, query, terms, "embedding_failed");
        }
        progress.new_records += 1;
        progress.new_passages += entry.vectors.len();
        let entry = Arc::new(entry);
        if query.plan.is_some() || r.value["lifecycle"]["state"] == "archived" {
            cached.insert(r.id.clone(), entry);
            continue;
        }
        let Ok(bytes) = cache::encode(r.revision, &r.digest, &entry) else {
            return fallback(store, auth, query, terms, "embedding_failed");
        };
        staged.push((
            r.id.clone(),
            r.revision,
            Arc::clone(&r.digest),
            Arc::clone(&entry),
            bytes,
        ));
        cached.insert(r.id.clone(), entry);
    }
    // Recheck grants and revisions in the publishing transaction. Read-only
    // searches can recheck without queuing behind the single writer.
    let mut published = Vec::new();
    let publication = (|| -> Result<(Snapshot, bool)> {
        if staged.is_empty() {
            let tx = store.db.begin_read().map_err(unavailable)?;
            let current = capture_in(&tx, store, auth, query, terms)?;
            let changed = current.fingerprint != initial.fingerprint;
            return Ok((current, changed));
        }
        search.search_writes.fetch_add(1, Ordering::Relaxed);
        let mut tx = store.db.begin_write().map_err(unavailable)?;
        tx.set_durability(Durability::Immediate)
            .map_err(unavailable)?;
        let current = capture_in(&tx, store, auth, query, terms)?;
        if current.fingerprint != initial.fingerprint {
            return Ok((current, true));
        }
        let mut usage = read_usage(&tx, &scope)?;
        {
            let mut table = tx.open_table(VECTORS).map_err(unavailable)?;
            for (id, revision, digest, entry, bytes) in staged.drain(..) {
                let old = table
                    .get((scope.as_str(), id.as_str()))
                    .map_err(unavailable)?
                    .map(|old| (old.value().len(), cache::passages_in(old.value())))
                    .unwrap_or_default();
                let next = Usage {
                    bytes: usage
                        .bytes
                        .saturating_sub(old.0)
                        .saturating_add(bytes.len()),
                    passages: usage
                        .passages
                        .saturating_sub(old.1)
                        .saturating_add(entry.vectors.len()),
                };
                if bytes.len() > limits.bytes / 64
                    || next.bytes > limits.bytes
                    || next.passages > limits.passages
                {
                    progress.capacity = true;
                    progress.new_records -= 1;
                    progress.new_passages -= entry.vectors.len();
                    cached.remove(&id);
                    continue;
                }
                table
                    .insert((scope.as_str(), id.as_str()), bytes.as_slice())
                    .map_err(unavailable)?;
                usage = next;
                let held = held_bytes(&id, bytes.len());
                published.push((
                    id,
                    Held {
                        revision,
                        digest,
                        entry,
                        bytes: held,
                    },
                ));
            }
        }
        write_usage(&tx, &scope, usage)?;
        tx.commit().map_err(unavailable)?;
        Ok((current, false))
    })();
    let mut current = match publication {
        Ok((snapshot, true)) => {
            return snapshot.literal_response(query, Some("workspace_changed"));
        }
        Ok((snapshot, false)) => snapshot,
        Err(e) if matches!(e.code(), "UNAUTHORIZED" | "FORBIDDEN") => return Err(e),
        Err(_) => return fallback(store, auth, query, terms, "cache_unavailable"),
    };
    search
        .vectors
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remember(&scope, limits.bytes, published);
    let temporary = query.plan.as_ref().map(|_| std::mem::take(&mut progress));
    let reader = search.reader_for(query);
    let before = reader.map(|_| current.fingerprint.clone());
    if profile != crate::embedding::profile() {
        current.fingerprint.push_str(&scope);
    }
    let mut response = search::semantic_response_validated(
        current, query, &cached, &vectors, &progress, &profile, reader,
    )?;
    if let Some(temporary) = temporary {
        response["search"]["temporaryRecords"] = json!(temporary.new_records);
        response["search"]["semanticPhrasings"] = json!(vectors.len());
    }
    if let Some(fingerprint) = before {
        return search.after_read(store, auth, query, &fingerprint, response);
    }
    Ok(response)
}

/// What one background indexing step did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexReport {
    pub indexed: usize,
    pub failed: usize,
    pub skipped_changed: usize,
    pub pending: usize,
    pub pruned: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexState {
    #[serde(default)]
    last_run_at: Option<String>,
    #[serde(default)]
    last_success_at: Option<String>,
    #[serde(default)]
    last_error: Option<String>,
    #[serde(default)]
    failures: BTreeMap<String, Failure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    revision: u64,
    digest: String,
    error: String,
    at: String,
}

struct Eligible {
    id: String,
    revision: u64,
    digest: String,
    text: String,
    updated_at: String,
}

fn eligible_record(value: &Value) -> Result<Eligible> {
    let mut text = format!(
        "{}\n{}",
        contracts::string(value, "title")?,
        contracts::string(value, "content")?
    );
    search::working::append_steps(&mut text, value);
    Ok(Eligible {
        id: contracts::string(value, "id")?.into(),
        revision: contracts::integer(value, "revision", 1, 9007199254740991)?,
        digest: contracts::hash(&text),
        text,
        updated_at: value["updatedAt"].as_str().unwrap_or_default().into(),
    })
}

fn eligible(tx: &impl View, allowed: impl Fn(&str) -> bool) -> Result<Vec<Eligible>> {
    let settings = super::settings::Settings::load(tx)?;
    super::summary_review::living(tx, &settings, |id| allowed(id) && !settings.keepsake(id))?
        .iter()
        .filter(|r| recallable(r))
        .map(eligible_record)
        .collect()
}

fn state_key(profile: &EmbeddingProfile) -> String {
    if *profile == crate::embedding::profile() {
        "status".to_owned()
    } else {
        format!("status:{}", scope(profile))
    }
}
fn read_state(tx: &redb::ReadTransaction, profile: &EmbeddingProfile) -> Result<IndexState> {
    let table = match tx.open_table(INDEX_STATE) {
        Ok(table) => table,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(IndexState::default()),
        Err(e) => return Err(unavailable(e)),
    };
    match table
        .get(state_key(profile).as_str())
        .map_err(unavailable)?
    {
        Some(row) => Ok(serde_json::from_slice(row.value())?),
        None => Ok(IndexState::default()),
    }
}

fn write_state(
    tx: &redb::WriteTransaction,
    profile: &EmbeddingProfile,
    state: &IndexState,
) -> Result<()> {
    let mut table = tx.open_table(INDEX_STATE).map_err(unavailable)?;
    table
        .insert(
            state_key(profile).as_str(),
            serde_json::to_vec(state)?.as_slice(),
        )
        .map_err(unavailable)?;
    Ok(())
}

/// The scope's row headers by record ID; `None` for a row that does not decode, which the
/// indexer treats as stale.
fn cached_rows(
    tx: &redb::ReadTransaction,
    scope: &str,
    dimensions: usize,
) -> Result<HashMap<String, Option<RowHead>>> {
    let table = match tx.open_table(VECTORS) {
        Ok(t) => t,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(HashMap::new()),
        Err(e) => return Err(unavailable(e)),
    };
    let mut rows = HashMap::new();
    for row in table.range((scope, "")..).map_err(unavailable)? {
        let (key, value) = row.map_err(unavailable)?;
        let (row_scope, id) = key.value();
        if row_scope != scope {
            break;
        }
        let head = cache::header(value.value(), dimensions).ok();
        rows.insert(
            id.to_owned(),
            head.map(|header| RowHead {
                bytes: value.value().len(),
                header,
            }),
        );
    }
    Ok(rows)
}
/// True when a row exists, decodes and matches the record's revision and digest.
fn row_matches(row: Option<&Option<RowHead>>, revision: u64, digest: &str) -> bool {
    matches!(row, Some(Some(row)) if row.header.revision == revision && row.header.digest == digest)
}

fn retry_due(failure: &Failure, record: &Eligible, now: chrono::DateTime<chrono::Utc>) -> bool {
    failure.revision != record.revision
        || failure.digest != record.digest
        || chrono::DateTime::parse_from_rfc3339(&failure.at)
            .map(|at| now.signed_duration_since(at) >= RETRY_FAILED_AFTER)
            .unwrap_or(true)
}

/// Remove stale vectors in this profile only. Other profiles may have already
/// indexed a newer revision and maintain independent usage and progress.
fn prune(
    store: &GardenStore,
    scope: &str,
    dimensions: usize,
    keep: &HashMap<String, (u64, String)>,
) -> Result<usize> {
    let tx = store.db.begin_write().map_err(unavailable)?;
    let mut usage = read_usage(&tx, scope)?;
    let removed;
    {
        let mut table = tx.open_table(VECTORS).map_err(unavailable)?;
        let mut stale = Vec::new();
        for row in table.range((scope, "")..).map_err(unavailable)? {
            let (key, value) = row.map_err(unavailable)?;
            let (row_scope, id) = key.value();
            if row_scope != scope {
                break;
            }
            let current = keep.get(id).is_some_and(|(revision, digest)| {
                cache::header(value.value(), dimensions)
                    .is_ok_and(|row| row.revision == *revision && row.digest == *digest)
            });
            if !current {
                usage.bytes = usage.bytes.saturating_sub(value.value().len());
                usage.passages = usage
                    .passages
                    .saturating_sub(cache::passages_in(value.value()));
                stale.push(id.to_owned());
            }
        }
        for id in &stale {
            table.remove((scope, id.as_str())).map_err(unavailable)?;
        }
        removed = stale.len();
    }
    if removed > 0 {
        write_usage(&tx, scope, usage)?;
        tx.commit().map_err(unavailable)?;
    } else {
        tx.abort().map_err(unavailable)?;
    }
    Ok(removed)
}

fn record_index_failure(
    state: &mut IndexState,
    record: &Eligible,
    now: chrono::DateTime<chrono::Utc>,
    error: &Error,
) {
    state.failures.insert(
        record.id.clone(),
        Failure {
            revision: record.revision,
            digest: record.digest.clone(),
            error: error.code().to_owned(),
            at: now.to_rfc3339_opts(SecondsFormat::Secs, true),
        },
    );
    state.last_error = Some(format!("{}: {}", error.code(), error));
}

/// One durable, incremental indexing step through a trusted local encoder: prune stale
/// vectors, then embed up to `max_records` pending records (newest first). Each vector
/// is published only if the record's revision and text are unchanged at commit time.
/// # Errors
/// Storage failures. Encoding and capacity failures are recorded per revision and retried later.
pub fn index_with(
    store: &GardenStore,
    encoder: &dyn Encoder,
    max_records: usize,
) -> Result<IndexReport> {
    index_pass(store, &encoder.profile(), max_records, || Ok(encoder))
}

/// [`index_with`], asking for the encoder only when a record needs embedding.
fn index_pass<'a>(
    store: &GardenStore,
    profile: &EmbeddingProfile,
    max_records: usize,
    encoder: impl FnOnce() -> Result<&'a dyn Encoder>,
) -> Result<IndexReport> {
    validate_profile(profile)?;
    let scope = scope(profile);
    let limits = cache::limits(profile.dimensions);
    let now = store.clock.now();
    let (records, rows, mut state, superseded, refreshes) = {
        let tx = store.db.begin_read().map_err(unavailable)?;
        (
            eligible(&tx, |_| true)?,
            cached_rows(&tx, &scope, profile.dimensions)?,
            read_state(&tx, profile)?,
            has_superseded(&tx)?,
            Requests::load(&tx)?,
        )
    };
    let recorded = (state.failures.len(), state.last_error.clone());
    let mut report = IndexReport::default();
    let keep: HashMap<String, (u64, String)> = records
        .iter()
        .map(|r| (r.id.clone(), (r.revision, r.digest.clone())))
        .collect();
    let stale_rows = rows.iter().any(|(id, row)| {
        keep.get(id)
            .is_none_or(|(revision, digest)| !row_matches(Some(row), *revision, digest))
    });
    if stale_rows || rows.len() > keep.len() {
        report.pruned = prune(store, &scope, profile.dimensions, &keep)?;
    }
    state.failures.retain(|id, f| {
        keep.get(id)
            .is_some_and(|(revision, digest)| *revision == f.revision && *digest == f.digest)
            && !row_matches(rows.get(id), f.revision, &f.digest)
    });
    let mut discard =
        refreshes.stale(|id, rev| keep.get(id).is_some_and(|(active, _)| *active == rev));
    let requested = |r: &Eligible| refreshes.pending(&r.id, r.revision);
    let mut pending: Vec<&Eligible> = records
        .iter()
        .filter(|r| {
            requested(r)
                || (!row_matches(rows.get(&r.id), r.revision, &r.digest)
                    && state
                        .failures
                        .get(&r.id)
                        .is_none_or(|f| retry_due(f, r, now)))
        })
        .collect();
    pending.sort_by(|a, b| {
        requested(b)
            .cmp(&requested(a))
            .then(b.updated_at.cmp(&a.updated_at))
            .then(a.id.cmp(&b.id))
    });
    let batch = &pending[..pending.len().min(max_records)];
    let encoder = if batch.is_empty() {
        None
    } else {
        Some(encoder()?)
    };
    for record in batch {
        let Some(encoder) = encoder else { break };
        let entry = encoder.passages(&record.text).and_then(|plan| {
            if plan.passages.len() > MAX_PASSAGES {
                return Err(invalid("Too many native embedding passages"));
            }
            let entry = Entry {
                partial: plan.partial,
                vectors: plan
                    .passages
                    .into_iter()
                    .map(|v| Vector {
                        start: v.start,
                        end: v.end,
                        values: v.values,
                    })
                    .collect(),
            };
            validate_entry(&entry, &record.text, profile.dimensions)?;
            Ok(entry)
        });
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report.failed += 1;
                record_index_failure(&mut state, record, now, &error);
                if requested(record) {
                    discard.push(&record.id);
                }
                continue;
            }
        };
        let bytes = cache::encode(record.revision, &record.digest, &entry)?;
        let mut tx = store.db.begin_write().map_err(unavailable)?;
        tx.set_durability(Durability::Immediate)
            .map_err(unavailable)?;
        // Publish only for the exact canonical revision and text that were embedded.
        let settings = super::settings::Settings::load(&tx)?;
        let mut current = tx.get(super::RECORDS, &record.id)?;
        if let Some(r) = &mut current {
            super::summary_review::Review::default()
                .annotate(&tx, r, &|id| !settings.keepsake(id))?;
        }
        let current = current
            .filter(|v| recallable(v) && !settings.hidden(&record.id))
            .map(|v| eligible_record(&v))
            .transpose()?;
        if current.is_none_or(|c| c.revision != record.revision || c.digest != record.digest)
            || (requested(record) && !refreshes.consume(&tx, &record.id)?)
        {
            report.skipped_changed += 1;
            tx.abort().map_err(unavailable)?;
            continue;
        }
        let mut usage = read_usage(&tx, &scope)?;
        {
            let mut table = tx.open_table(VECTORS).map_err(unavailable)?;
            let old = table
                .get((scope.as_str(), record.id.as_str()))
                .map_err(unavailable)?
                .map(|old| (old.value().len(), cache::passages_in(old.value())))
                .unwrap_or_default();
            usage.bytes = usage
                .bytes
                .saturating_sub(old.0)
                .saturating_add(bytes.len());
            usage.passages = usage
                .passages
                .saturating_sub(old.1)
                .saturating_add(entry.vectors.len());
            // Check the replacement against the current totals while holding the writer.
            // A rejected row leaves the existing vectors and their counters intact.
            if bytes.len() > limits.bytes / 64
                || usage.bytes > limits.bytes
                || usage.passages > limits.passages
            {
                drop(table);
                tx.abort().map_err(unavailable)?;
                report.failed += 1;
                if requested(record) {
                    discard.push(&record.id);
                }
                record_index_failure(
                    &mut state,
                    record,
                    now,
                    &Error::domain("INDEX_CAPACITY", "Local embedding index capacity reached"),
                );
                continue;
            }
            table
                .insert((scope.as_str(), record.id.as_str()), bytes.as_slice())
                .map_err(unavailable)?;
        }
        write_usage(&tx, &scope, usage)?;
        state.failures.remove(&record.id);
        tx.commit().map_err(unavailable)?;
        report.indexed += 1;
    }
    report.pending = pending.len().saturating_sub(report.indexed + report.failed);
    let refresh = state
        .last_run_at
        .as_deref()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .is_none_or(|at| now.signed_duration_since(at).abs() >= IDLE_STATE_REFRESH);
    state.last_run_at = Some(now.to_rfc3339_opts(SecondsFormat::Secs, true));
    if report.indexed > 0 || (report.pending == 0 && state.failures.is_empty()) {
        state.last_success_at = state.last_run_at.clone();
        if state.failures.is_empty() {
            state.last_error = None;
        }
    }
    let idle = report
        == IndexReport {
            pending: report.pending,
            ..IndexReport::default()
        };
    if idle
        && !refresh
        && discard.is_empty()
        && !superseded
        && recorded == (state.failures.len(), state.last_error.clone())
    {
        return Ok(report);
    }
    let tx = store.db.begin_write().map_err(unavailable)?;
    refreshes.discard(&tx, &discard)?;
    write_state(&tx, profile, &state)?;
    drop_superseded(&tx)?;
    tx.commit().map_err(unavailable)?;
    Ok(report)
}

/// Whether vectors in a layout no longer read still take up space.
fn has_superseded(tx: &redb::ReadTransaction) -> Result<bool> {
    for table in [PREVIOUS_VECTORS, LEGACY_VECTORS] {
        match tx.open_table(table) {
            Ok(_) => return Ok(true),
            Err(redb::TableError::TableDoesNotExist(_)) => {}
            Err(e) => return Err(unavailable(e)),
        }
    }
    Ok(false)
}
fn drop_superseded(tx: &redb::WriteTransaction) -> Result<()> {
    for table in [PREVIOUS_VECTORS, LEGACY_VECTORS] {
        tx.delete_table(table).map_err(unavailable)?;
    }
    Ok(())
}

/// Owner maintenance: discard derived vectors in superseded layouts, then return the
/// file's free pages to the filesystem. Every other table keeps its exact contents.
/// # Errors
/// Storage failures. An interrupted run leaves a complete, usable database.
pub fn compact(store: &mut GardenStore) -> Result<()> {
    let tx = store.db.begin_write().map_err(unavailable)?;
    drop_superseded(&tx)?;
    tx.commit().map_err(unavailable)?;
    store.db.compact().map_err(unavailable)?;
    Ok(())
}

/// Read-only indexing status, scoped to what `auth` may read when given.
/// # Errors
/// Authorization and storage failures.
pub fn index_status(
    store: &GardenStore,
    auth: Option<&Auth>,
    profile: &EmbeddingProfile,
) -> Result<Value> {
    let scope = scope(profile);
    let tx = store.db.begin_read().map_err(unavailable)?;
    let access = auth
        .map(|auth| {
            let mut caller = principal(&tx, auth, "read")?;
            super::memory_controls::narrow(&tx, auth, &mut caller)?;
            Ok::<_, Error>(caller.access)
        })
        .transpose()?;
    let records = eligible(&tx, |id| access.as_ref().is_none_or(|a| a.allows(id)))?;
    let rows = cached_rows(&tx, &scope, profile.dimensions)?;
    let state = read_state(&tx, profile)?;
    let refreshes = Requests::load(&tx)?;
    let requested = records
        .iter()
        .filter(|r| refreshes.pending(&r.id, r.revision))
        .count();
    let (mut indexed, mut partial, mut unembeddable, mut failed, mut pending) = (0, 0, 0, 0, 0);
    let mut failed_ids = Vec::new();
    for r in &records {
        match rows.get(&r.id) {
            Some(Some(row))
                if row.header.revision == r.revision && row.header.digest == r.digest =>
            {
                if row.header.passages == 0 {
                    unembeddable += 1;
                } else if row.header.partial {
                    partial += 1;
                } else {
                    indexed += 1;
                }
            }
            _ => match state.failures.get(&r.id) {
                Some(f) if f.revision == r.revision && f.digest == r.digest => {
                    failed += 1;
                    if failed_ids.len() < 10 {
                        failed_ids.push(
                            json!({"id":r.id,"revision":r.revision,"error":f.error,"at":f.at}),
                        );
                    }
                }
                _ => pending += 1,
            },
        }
    }
    let eligible = records.len();
    let done = indexed + partial + unembeddable;
    let stale: usize = rows
        .iter()
        .filter(|(id, row)| {
            !records
                .iter()
                .any(|r| r.id == **id && row_matches(Some(row), r.revision, &r.digest))
        })
        .count();
    let mut status = json!({
        "eligibleRecords": eligible,
        "indexedRecords": indexed,
        "partiallyIndexedRecords": partial,
        "unembeddableRecords": unembeddable,
        "pendingRecords": pending,
        "failedRecords": failed,
        "failures": failed_ids,
        "staleVectors": if access.is_none() {json!(stale)} else {Value::Null},
        "progress": if eligible == 0 {1.0} else {done as f64 / eligible as f64},
        "complete": pending == 0 && failed == 0 && requested==0,
        "requestedRefreshes": requested,
        "lastRunAt": state.last_run_at,
        "lastSuccessAt": state.last_success_at,
        // A custom encoder's diagnostic may quote a different caller's record.
        // Grant-scoped callers already have filtered failure codes above.
        "lastError": if access.is_none() {state.last_error} else {None},
        "model": {"id": search::model_id(profile),
            "profile": profile.profile, "dimensions": profile.dimensions},
        "scope": if access.is_some() {"authorized_records"} else {"all_recallable_records"},
        "localOnly": true,
    });
    // Owner-only totals of decoded vector payloads. No grant-scoped response
    // should reveal storage consumed by memories the caller cannot read.
    if access.is_none() {
        status["vectorRowBytes"] =
            json!(rows.values().flatten().map(|row| row.bytes).sum::<usize>());
        status["vectorPassages"] = json!(
            rows.values()
                .flatten()
                .map(|row| row.header.passages)
                .sum::<usize>()
        );
    }
    Ok(status)
}

/// Owner repair: discard every derived vector and indexing record so the next indexing
/// pass rebuilds from canonical records. Canonical records are never modified.
/// # Errors
/// Storage failures.
pub fn reset_index(store: &GardenStore) -> Result<Value> {
    let tx = store.db.begin_write().map_err(unavailable)?;
    let mut dropped = Vec::new();
    for (name, table) in [
        ("garden_v1_vectors_v3", VECTORS),
        ("garden_v1_vectors_v2", PREVIOUS_VECTORS),
        ("garden_v1_vectors_v1", LEGACY_VECTORS),
    ] {
        if tx.delete_table(table).map_err(unavailable)? {
            dropped.push(name);
        }
    }
    if tx.delete_table(INDEX_STATE).map_err(unavailable)? {
        dropped.push("garden_v1_index_state");
    }
    tx.commit().map_err(unavailable)?;
    Ok(json!({"reset": true, "droppedDerivedTables": dropped,
        "note": "Derived semantic vectors were discarded. The owner service rebuilds them in the background from canonical records."}))
}
