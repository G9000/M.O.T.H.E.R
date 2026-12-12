//! Test-only structured read. The caller supplies the speaker and dates, never
//! the identity of a relative, an employer, an expected revision or a source.
use super::{GENERATION, WORKSPACE};
use chrono::{DateTime, Utc};
use mother::{
    contracts::Auth,
    garden::{contracts::*, store::GardenStore},
};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Debug, PartialEq)]
pub enum Stop {
    Graph(GardenErrorCode),
    Memory(String),
    Incomplete,
    Changed,
    Ambiguous,
}
impl From<GardenError> for Stop {
    fn from(e: GardenError) -> Self {
        Self::Graph(e.code)
    }
}
impl From<mother::error::Error> for Stop {
    fn from(e: mother::error::Error) -> Self {
        Self::Memory(e.code().into())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Citation {
    pub assertion: (String, u64),
    pub subject: String,
    pub object: String,
    pub label: String,
    pub evidence: (String, u64),
    pub original: (String, u64),
    pub contributor: String,
    pub passage: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub valid_at: String,
    pub known_at: Option<String>,
    pub sister_sources: Vec<Citation>,
    pub employers: Vec<Citation>,
}

/// Deliberately small positive grammar for the two supported predicates.
/// Parse a whole declaration independently of the graph, then compare all
/// three fields. Unrecognized, qualified or compound statements abstain.
fn declaration(text: &str) -> Option<(&str, &str, &str)> {
    let sentence = text.trim().strip_suffix('.')?;
    if sentence.contains(['.', '?', '!', ';', ',', '\n']) {
        return None;
    }
    if let Some((subject, object)) = sentence.split_once(" works at ") {
        return Some((subject, "mother:works_at", object));
    }
    let (left, right) = sentence.split_once(" is ")?;
    if let Some((owner, role)) = left.split_once("'s ") {
        return match role {
            "sister" => Some((right, "mother:sister_of", owner)),
            "employer" | "only employer" => Some((owner, "mother:works_at", right)),
            _ => None,
        };
    }
    right
        .strip_suffix("'s sister")
        .map(|owner| (left, "mother:sister_of", owner))
}

/// The exact revision endpoint proves that a snapshot existed. Only a
/// complete listing can rule out an intervening edit before the cutoff.
fn latest_revision(history: &serde_json::Value, cutoff: &str) -> Result<Option<u64>, Stop> {
    let entries = history["revisions"].as_array().ok_or(Stop::Incomplete)?;
    if history["omittedRevisions"] != 0
        || history["missingRevisions"] != json!([])
        || history["currentRevision"] != entries.len()
    {
        return Err(Stop::Incomplete);
    }
    let cutoff = cutoff
        .parse::<DateTime<Utc>>()
        .map_err(|_| Stop::Incomplete)?;
    let mut latest = None;
    let mut prior = None;
    for (i, entry) in entries.iter().rev().enumerate() {
        let rev = i as u64 + 1;
        let at = entry["committedAt"]
            .as_str()
            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
            .ok_or(Stop::Incomplete)?;
        if entry["revision"] != rev
            || entry["currentGeneration"] != true
            || prior.is_some_and(|t| t > at)
        {
            return Err(Stop::Incomplete);
        }
        prior = Some(at);
        if at <= cutoff {
            latest = Some(rev);
        }
    }
    Ok(latest)
}

struct Read<'a> {
    store: &'a GardenStore,
    auth: &'a Auth,
    stamp: Option<(u64, String)>,
    valid_at: &'a str,
    known_at: Option<&'a str>,
    work: u32,
    remaining_pages: usize,
    before_continuation: &'a mut dyn FnMut(),
}

impl Read<'_> {
    fn check(&mut self, coverage: Coverage, epoch: String) -> Result<(), Stop> {
        if !coverage.complete || coverage.truncated {
            return Err(Stop::Incomplete);
        }
        let stamp = (coverage.canonical_watermark, epoch);
        if self.stamp.as_ref().is_some_and(|s| s != &stamp) {
            return Err(Stop::Changed);
        }
        self.stamp = Some(stamp);
        Ok(())
    }

    fn get(&mut self, reference: &ExternalReference) -> Result<GardenRecord, Stop> {
        let result = self.store.get(
            self.auth,
            &GetRequest {
                version: 2,
                workspace_id: WORKSPACE.into(),
                generation: GENERATION.into(),
                required_extensions: Default::default(),
                reference: reference.clone(),
                revision: None,
                known_at: self.known_at.map(str::to_owned),
            },
        )?;
        self.check(result.coverage, result.visibility_epoch)?;
        if result.record.metadata.lifecycle != Lifecycle::Active {
            return Err(Stop::Changed);
        }
        Ok(result.record)
    }

    fn edges(
        &mut self,
        start: &ExternalReference,
        predicate: &str,
        direction: Direction,
    ) -> Result<Vec<QueryHit>, Stop> {
        let mut request: QueryRequest = serde_json::from_value(json!({
            "version":2, "workspaceId":WORKSPACE,"generation":GENERATION,"requiredExtensions":{},
            "ids":[],"kinds":[],"limit":1,"predicate":predicate,"validAt":self.valid_at,
            "knownAt":self.known_at,"traversal":{"start":[start],"direction":direction,
            "maxHops":1,"maxEdges":8,"workBudget":self.work}
        }))
        .unwrap();
        let mut hits = Vec::new();
        loop {
            self.remaining_pages = self
                .remaining_pages
                .checked_sub(1)
                .ok_or(Stop::Incomplete)?;
            let page = self.store.query(self.auth, &request)?;
            self.check(page.coverage, page.page.visibility_epoch)?;
            hits.extend(
                page.hits
                    .into_iter()
                    .filter(|h| h.record.draft.kind() == GardenKind::Assertion),
            );
            request.cursor = page.page.next_cursor;
            if request.cursor.is_none() {
                return Ok(hits);
            }
            (self.before_continuation)();
        }
    }

    /// Accept only revision-bound local originals. A readable graph snapshot
    /// never overrides the current v1 grant or a keepsake exclusion.
    fn binding(uri: &str) -> Option<(&str, u64)> {
        let prefix = format!("urn:mother:v1:{WORKSPACE}:{GENERATION}:memory:");
        let (id, revision) = uri.strip_prefix(&prefix)?.split_once(":revision:")?;
        Some((id, revision.parse().ok()?))
    }

    fn verified(&self, id: &str, revision: u64, passage: &str) -> Result<bool, Stop> {
        // relatedTo requires an eligible anchor even when it has no neighbors.
        if let Err(e) = self.store.v1_call(
            self.auth,
            "mother_recall_memories",
            json!({"relatedTo":id,"limit":1}),
        ) {
            return if e.code() == "NOT_FOUND" {
                Ok(false)
            } else {
                Err(e.into())
            };
        }
        let source = if let Some(cutoff) = self.known_at {
            let history = self.store.v1_call(
                self.auth,
                "mother_get_record_history",
                json!({"id":id,"limit":100}),
            )?;
            if latest_revision(&history, cutoff)? != Some(revision) {
                return Ok(false);
            }
            let historical = self.store.v1_call(
                self.auth,
                "mother_get_record_history",
                json!({"id":id,"revision":revision}),
            )?;
            if historical["currentRevision"] != history["currentRevision"]
                || historical["entry"]["currentGeneration"] != true
            {
                return Err(Stop::Changed);
            }
            historical["record"].clone()
        } else {
            self.store
                .v1_call(self.auth, "mother_get_record", json!({"id":id}))?
        };
        Ok(source["id"] == id
            && source["kind"] == "memory"
            && source["revision"] == revision
            && source["status"] == "active"
            && source["basis"] == "owner_statement"
            && source["content"] == passage)
    }

    fn links(
        &mut self,
        anchor: &ExternalReference,
        predicate: &str,
        direction: Direction,
        target_type: &str,
    ) -> Result<Vec<Citation>, Stop> {
        let GardenDraft::Entity {
            entity_type,
            display_name: anchor_name,
            ..
        } = self.get(anchor)?.draft
        else {
            return Err(Stop::Ambiguous);
        };
        if entity_type != "mother:person" {
            return Err(Stop::Ambiguous);
        }
        let mut seen = BTreeSet::new();
        let mut citations = Vec::new();
        for hit in self.edges(anchor, predicate, direction)? {
            let GardenDraft::Assertion {
                subject:
                    RecordRef::Existing {
                        kind: GardenKind::Entity,
                        id: subject,
                    },
                object:
                    AssertionObject::EntityRef {
                        entity_ref:
                            RecordRef::Existing {
                                kind: GardenKind::Entity,
                                id: object,
                            },
                    },
                predicate: relation,
                ..
            } = hit.record.draft
            else {
                continue;
            };
            let (base, neighbor) = if direction == Direction::Incoming {
                (&object, &subject)
            } else {
                (&subject, &object)
            };
            if *base != anchor.id || relation != predicate || base == neighbor {
                continue;
            }
            let endpoint = self.get(&ExternalReference {
                kind: GardenKind::Entity,
                id: neighbor.clone(),
            })?;
            let GardenDraft::Entity {
                entity_type,
                display_name,
                ..
            } = endpoint.draft
            else {
                continue;
            };
            if entity_type != target_type {
                continue;
            }
            // Each authored claim has exactly one supporting passage in this fixture.
            let [source] = hit.sources.as_slice() else {
                return Err(Stop::Incomplete);
            };
            let evidence = self.get(source)?;
            let GardenDraft::Evidence {
                source: SourceLocator::Uri { uri },
                excerpt: Some(passage),
                ..
            } = evidence.draft
            else {
                continue;
            };
            let Some((id, revision)) = Self::binding(&uri) else {
                continue;
            };
            let (from, to) = if direction == Direction::Incoming {
                (display_name.as_str(), anchor_name.as_str())
            } else {
                (anchor_name.as_str(), display_name.as_str())
            };
            if !self.verified(id, revision, &passage)?
                || declaration(&passage) != Some((from, predicate, to))
            {
                continue;
            }
            let claim = hit.record.metadata;
            let assertion = (claim.id, claim.revision);
            if seen.insert(assertion.clone()) {
                citations.push(Citation {
                    assertion,
                    subject,
                    object,
                    label: display_name,
                    evidence: (source.id.clone(), evidence.metadata.revision),
                    original: (id.to_owned(), revision),
                    passage,
                    contributor: evidence.metadata.contributor,
                });
            }
        }
        Ok(citations)
    }
}

/// Fixed question form: resolve a sister by incoming edge, then her employers
/// by outgoing edge. The caller interprets multiple exclusive answers as conflict.
pub fn resolve(
    store: &GardenStore,
    auth: &Auth,
    speaker: &ExternalReference,
    valid_at: &str,
    known_at: Option<&str>,
    work: u32,
    before_continuation: &mut dyn FnMut(),
) -> Result<Answer, Stop> {
    store.require_unscoped_memory_path(auth)?;
    let mut read = Read {
        store,
        auth,
        valid_at,
        known_at,
        work,
        stamp: None,
        remaining_pages: 32,
        before_continuation,
    };
    let sister_sources = read.links(
        speaker,
        "mother:sister_of",
        Direction::Incoming,
        "mother:person",
    )?;
    let employers = match sister_sources.first() {
        Some(s)
            if sister_sources
                .iter()
                .any(|other| other.subject != s.subject) =>
        {
            return Err(Stop::Ambiguous);
        }
        Some(s) => read.links(
            &ExternalReference {
                kind: GardenKind::Entity,
                id: s.subject.clone(),
            },
            "mother:works_at",
            Direction::Outgoing,
            "mother:organization",
        )?,
        None => Vec::new(),
    };
    // A v1 edit or a new keepsake need not change the graph watermark.
    for item in sister_sources.iter().chain(&employers) {
        if !read.verified(&item.original.0, item.original.1, &item.passage)? {
            return Err(Stop::Changed);
        }
    }
    read.get(speaker)?;
    Ok(Answer {
        valid_at: valid_at.into(),
        known_at: known_at.map(str::to_owned),
        sister_sources,
        employers,
    })
}
