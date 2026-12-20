//! Read-only, structured relationship questions over the authorized graph and its v1 originals.
//! A caller supplies a verified anchor and predicates, never an expected answer or source.
#[path = "linked_source.rs"]
mod source;

use super::super::{
    GardenStore, Principal, envelope, principal_read, query, state_read, storage_error,
};
use super::{memory_controls, metadata, require_principal_scope, settings::Settings};
use crate::{
    access::AccessMode,
    contracts::Auth,
    garden::{
        access::{GardenAccess, GardenAction},
        contracts::{
            AssertionObject, Confidence, Direction, ExternalReference, GardenDraft, GardenError,
            GardenErrorCode, GardenKind, GardenRecord, Lifecycle, RecordRef, SourceLocator,
            ValidTime,
        },
        history, indexes,
    },
};
use redb::{ReadTransaction, ReadableDatabase};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

// Private ceilings apply even if a caller sends enormous limits. Public budgets only
// count paths after both grants have been checked.
const MAX_STEPS: usize = 4;
const MAX_WORK: usize = 1024;
const MAX_BYTES: usize = 256 * 1024;
const MAX_AUTHORIZATION_READS: usize = 100_000;
const MAX_ADJACENT: usize = 4096;

/// One typed edge. A personal role points from the named person to its speaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation<'a> {
    /// Incoming personal relationship, e.g. "brother" or "friend".
    Personal(&'a str),
    /// Outgoing employment relationship to an organization.
    WorksAt,
    /// Outgoing residence relationship to a place.
    LivesIn,
}

impl Relation<'_> {
    fn edge(self) -> Result<(String, Direction, &'static str), Stop> {
        Ok(match self {
            Self::Personal(role)
                if !role.is_empty()
                    && role.len() <= 32
                    && role.bytes().all(|b| b.is_ascii_lowercase()) =>
            {
                (
                    format!("mother:{role}_of"),
                    Direction::Incoming,
                    "mother:person",
                )
            }
            Self::Personal(_) => return Err(Stop::Invalid),
            Self::WorksAt => (
                "mother:works_at".into(),
                Direction::Outgoing,
                "mother:organization",
            ),
            Self::LivesIn => (
                "mother:lives_in".into(),
                Direction::Outgoing,
                "mother:place",
            ),
        })
    }
}

/// A bounded chain of at most four relations. Only people may anchor another step.
#[derive(Clone, Debug)]
pub struct Question<'a> {
    pub workspace_id: &'a str,
    pub generation: &'a str,
    pub anchor: &'a ExternalReference,
    pub path: &'a [Relation<'a>],
    /// UTC instant at which each assertion must apply.
    pub valid_at: &'a str,
    /// Explicit historical knowledge cutoff. None selects the current account.
    pub known_at: Option<&'a str>,
    /// Total visible work across all parts, up to 1,024 units.
    pub max_work: usize,
    /// Total serialized answer bytes, up to 256 KiB.
    pub max_bytes: usize,
}

/// A claim and the exact attributed source behind it. IDs are paired with revisions.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    pub assertion: (String, u64),
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub label: String,
    pub valid_time: ValidTime,
    pub confidence: Option<Confidence>,
    pub evidence: (String, u64),
    pub contributor: String,
    pub locator: String,
    pub original: (String, u64),
    pub original_actor: String,
    pub passage_author: Option<String>,
    pub passage: String,
}

/// One group per requested part. An empty group means unresolved, never evidence of absence.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub valid_at: String,
    pub known_at: Option<String>,
    pub parts: Vec<Vec<Citation>>,
}

/// Failures carry no intermediate answers, raw storage errors or hidden identifiers.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Stop {
    #[error("graph read refused: {0:?}")]
    Graph(GardenErrorCode),
    #[error("memory read refused: {0}")]
    Memory(String),
    #[error("invalid linked question")]
    Invalid,
    #[error("insufficient coverage or budget")]
    Incomplete,
    #[error("visibility or evidence changed during recall")]
    Changed,
    #[error("multiple possible subjects require clarification")]
    Ambiguous,
}

impl From<GardenError> for Stop {
    fn from(error: GardenError) -> Self {
        match error.code {
            GardenErrorCode::LimitExceeded => Self::Incomplete,
            code => Self::Graph(code),
        }
    }
}
impl From<crate::error::Error> for Stop {
    fn from(error: crate::error::Error) -> Self {
        Self::Memory(error.code().into())
    }
}

struct Authority {
    principal: Principal,
    sequence: u64,
    epoch: u64,
    policy: Value,
    settings: Settings,
}

impl Authority {
    fn read(tx: &ReadTransaction, auth: &Auth, q: &Question<'_>) -> Result<Self, Stop> {
        let mut principal = principal_read(tx, auth, GardenAction::Read)?;
        require_principal_scope(&principal, "read")?;
        super::narrow_privacy(tx, &mut principal)?;
        if memory_controls::restricted(tx, auth)?
            || (q.known_at.is_some() && principal.access.mode == AccessMode::Shared)
        {
            return Err(Stop::Memory("FORBIDDEN".into()));
        }
        let state = state_read(tx)?;
        envelope(&state, q.workspace_id, q.generation)?;
        let workspace = metadata(tx, "workspace")?;
        if workspace["id"] != state.workspace_id || workspace["generation"] != state.generation {
            return Err(Stop::Changed);
        }
        Ok(Self {
            principal,
            sequence: state.sequence,
            epoch: state.epoch,
            policy: memory_controls::stamp(tx, auth)?,
            settings: Settings::load(tx)?,
        })
    }

    fn unchanged(&self, other: &Self) -> bool {
        self.sequence == other.sequence
            && self.epoch == other.epoch
            && self.policy == other.policy
            && self.settings == other.settings
            && self.principal.access == other.principal.access
            && self.principal.garden == other.principal.garden
    }
}

struct Read<'a> {
    tx: &'a ReadTransaction,
    authority: &'a Authority,
    question: &'a Question<'a>,
    cutoff: u64,
    private_reads: usize,
    remaining_work: usize,
    remaining_bytes: usize,
    sources: source::Sources,
}

impl Read<'_> {
    fn get(&mut self, id: &str) -> Result<Option<GardenRecord>, Stop> {
        Ok(query::authorized_with_budget(
            self.tx,
            &self.authority.principal,
            id,
            self.cutoff,
            self.question.known_at.is_none(),
            &mut self.private_reads,
        )?
        .filter(|r| r.metadata.lifecycle == Lifecycle::Active))
    }

    fn name(&mut self, id: &str, kind: &str) -> Result<Option<String>, Stop> {
        Ok(match self.get(id)?.map(|r| r.draft) {
            Some(GardenDraft::Entity {
                entity_type,
                display_name,
                ..
            }) if entity_type == kind => Some(display_name),
            _ => None,
        })
    }

    fn adjacent(&self, anchor: &str, direction: Direction) -> Result<Vec<String>, Stop> {
        // Restricted callers start from their own allowlist, so adding an invisible
        // neighbor cannot consume a visible page or alter coverage.
        if let GardenAccess::Allowlist { objects } = &self.authority.principal.garden {
            return Ok(objects
                .iter()
                .filter(|r| r.kind == GardenKind::Assertion)
                .map(|r| r.id.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect());
        }
        let page = indexes::candidates(
            self.tx,
            &indexes::CandidateFilter::Adjacent {
                reference: ExternalReference {
                    kind: GardenKind::Entity,
                    id: anchor.into(),
                },
                direction,
            },
            self.cutoff,
            None,
            MAX_ADJACENT,
        )?;
        if page.truncated {
            return Err(Stop::Incomplete);
        }
        Ok(page.ids)
    }

    fn links(&mut self, anchor: &str, step: Relation<'_>) -> Result<Vec<Citation>, Stop> {
        let (predicate, direction, target) = step.edge()?;
        let Some(anchor_name) = self.name(anchor, "mother:person")? else {
            return Ok(Vec::new());
        };
        self.remaining_work = self.remaining_work.checked_sub(1).ok_or(Stop::Incomplete)?;
        let mut citations = Vec::new();
        for id in self.adjacent(anchor, direction)? {
            let Some(record) = self.get(&id)? else {
                continue;
            };
            if !history::valid_at(&record, self.question.valid_at)? {
                continue;
            }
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
                evidence,
                valid_time,
                confidence,
                ..
            } = record.draft
            else {
                continue;
            };
            let incoming = direction == Direction::Incoming;
            let (base, neighbor) = if incoming {
                (&object, &subject)
            } else {
                (&subject, &object)
            };
            if base != anchor || base == neighbor || relation != predicate || evidence.is_empty() {
                continue;
            }
            let Some(label) = self.name(neighbor, target)? else {
                continue;
            };
            let (from, to) = if incoming {
                (&label, &anchor_name)
            } else {
                (&anchor_name, &label)
            };
            // Every listed source must independently support the exact directed fact.
            // A second good citation cannot rescue a stale or inaccessible binding.
            let mut group = Vec::new();
            let mut seen = BTreeSet::new();
            for reference in evidence {
                let RecordRef::Existing {
                    kind: GardenKind::Evidence,
                    id: source_id,
                } = reference
                else {
                    return Err(Stop::Incomplete);
                };
                if !seen.insert(source_id.clone()) {
                    continue;
                }
                let Some(snapshot) = self.get(&source_id)? else {
                    group.clear();
                    break;
                };
                let GardenDraft::Evidence {
                    source: SourceLocator::Uri { uri },
                    excerpt: Some(passage),
                    ..
                } = snapshot.draft
                else {
                    group.clear();
                    break;
                };
                let Some(original) =
                    self.sources
                        .resolve(self.tx, self.authority, self.question, &uri)?
                else {
                    group.clear();
                    break;
                };
                if !original.supports(step, from, to, &passage) {
                    group.clear();
                    break;
                }
                group.push(Citation {
                    assertion: (id.clone(), record.metadata.revision),
                    subject: subject.clone(),
                    object: object.clone(),
                    predicate: predicate.clone(),
                    label: label.clone(),
                    valid_time: valid_time.clone(),
                    confidence: confidence.clone(),
                    evidence: (source_id, snapshot.metadata.revision),
                    contributor: snapshot.metadata.contributor,
                    locator: uri,
                    original: original.key,
                    original_actor: original.actor,
                    passage_author: original.author,
                    passage,
                });
            }
            if group.is_empty() {
                continue;
            }
            self.remaining_work = self
                .remaining_work
                .checked_sub(2 + group.len() * 2)
                .ok_or(Stop::Incomplete)?;
            let bytes = serde_json::to_vec(&group).map_err(storage_error)?.len();
            self.remaining_bytes = self
                .remaining_bytes
                .checked_sub(bytes - 2)
                .ok_or(Stop::Incomplete)?;
            citations.extend(group);
        }
        Ok(citations)
    }

    fn answer(&mut self, mut after_part: impl FnMut()) -> Result<Answer, Stop> {
        let q = self.question;
        let mut answer = Answer {
            valid_at: q.valid_at.into(),
            known_at: q.known_at.map(str::to_owned),
            parts: vec![Vec::new(); q.path.len()],
        };
        let mut anchor = q.anchor.id.clone();
        let mut visited = BTreeSet::new();
        for (index, &step) in q.path.iter().enumerate() {
            if !visited.insert(anchor.clone()) {
                break;
            }
            let claims = self.links(&anchor, step)?;
            after_part();
            let Some(first) = claims.first() else { break };
            if index + 1 < q.path.len() {
                if claims.iter().any(|c| c.subject != first.subject) {
                    return Err(Stop::Ambiguous);
                }
                anchor.clone_from(&first.subject);
            }
            answer.parts[index] = claims;
        }
        if serde_json::to_vec(&answer).map_err(storage_error)?.len() > q.max_bytes.min(MAX_BYTES) {
            return Err(Stop::Incomplete);
        }
        Ok(answer)
    }
}

impl GardenStore {
    /// Resolve a bounded path on one snapshot, then recheck both grants and all dependencies together.
    ///
    /// # Errors
    /// Returns a payload-free error on revocation, ambiguity, changes or incomplete coverage.
    pub fn linked_recall(&self, auth: &Auth, q: &Question<'_>) -> Result<Answer, Stop> {
        self.linked_recall_observed(auth, q, || {})
    }

    /// Trusted synthetic instrumentation at part boundaries. No intermediate data escapes.
    #[doc(hidden)]
    pub fn linked_recall_observed(
        &self,
        auth: &Auth,
        q: &Question<'_>,
        after_part: impl FnMut(),
    ) -> Result<Answer, Stop> {
        if q.path.is_empty() || q.path.len() > MAX_STEPS || q.anchor.kind != GardenKind::Entity {
            return Err(Stop::Invalid);
        }
        q.anchor.validate()?;
        history::instant(q.valid_at)?;
        for (i, step) in q.path.iter().enumerate() {
            step.edge()?;
            if i + 1 < q.path.len() && !matches!(step, Relation::Personal(_)) {
                return Err(Stop::Invalid);
            }
        }
        let tx = self.db.begin_read().map_err(storage_error)?;
        let authority = Authority::read(&tx, auth, q)?;
        let cutoff = match q.known_at {
            Some(at) => history::sequence_at(&tx, at)?,
            None => authority.sequence,
        };
        let max_bytes = q.max_bytes.min(MAX_BYTES);
        let mut read = Read {
            tx: &tx,
            authority: &authority,
            question: q,
            cutoff,
            private_reads: MAX_AUTHORIZATION_READS,
            remaining_work: q.max_work.min(MAX_WORK),
            remaining_bytes: max_bytes,
            sources: source::Sources::default(),
        };
        // Even a clarification or a limit error could reveal something after revocation.
        let result = read.answer(after_part);
        // This second snapshot is the disclosure point. No per-record read transaction,
        // cursor lease, or persistent result cache can outlive a revoked grant.
        let last = self.db.begin_read().map_err(storage_error)?;
        if !authority.unchanged(&Authority::read(&last, auth, q)?)
            || !read.sources.unchanged(&last)?
        {
            return Err(Stop::Changed);
        }
        result
    }
}
