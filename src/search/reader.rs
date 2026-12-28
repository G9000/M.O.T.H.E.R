//! Optional local passage reading, downstream of access control and retrieval.
//! Models can only cite concrete spans in eligible fields.
mod grounding;
mod models;
mod passages;

use super::{
    Hit, Mode, Query, Record, Snapshot, claims,
    dialogue::{self, Support},
    working,
};
use models::Models;
use serde_json::{Value, json};
use std::{collections::HashMap, fmt, path::PathBuf, sync::OnceLock};

pub(crate) const POLICY: &str = "multilingual-extractive-v1";
pub(super) const MAX_RECORDS: usize = 5;
const MAX_FIELDS: usize = 10;
pub(super) type Screening = HashMap<usize, std::result::Result<Option<Value>, &'static str>>;

const COMPACT_POLICY: &str = "multilingual-compact-v1";

pub(crate) struct Reader {
    root: PathBuf,
    compact: bool,
    models: OnceLock<Option<Models>>,
}

impl fmt::Debug for Reader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reader")
            .field("profile", &self.policy())
            .finish_non_exhaustive()
    }
}

impl Reader {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            compact: false,
            models: OnceLock::new(),
        }
    }
    pub(crate) fn compact(root: PathBuf) -> Self {
        Self {
            compact: true,
            ..Self::new(root)
        }
    }
    pub(crate) fn policy(&self) -> &'static str {
        if self.compact { COMPACT_POLICY } else { POLICY }
    }
    pub(super) fn is_compact(&self) -> bool {
        self.compact
    }

    pub(super) fn summary(&self, state: &str, checked: usize) -> Value {
        json!({"profile":self.policy(),"state":state,"checkedPassages":checked})
    }

    fn models(&self) -> Option<&Models> {
        self.models
            .get_or_init(|| Models::new(&self.root, self.compact).ok())
            .as_ref()
    }
    pub(crate) fn available(&self) -> bool {
        self.models().is_some()
    }

    pub(crate) fn for_query(&self, q: &Query) -> bool {
        q.mode == Mode::Hybrid
            && !q.is_identifier()
            && q.text.len() <= 512
            && (q.plan.is_some() || dialogue::question(&q.text))
    }

    /// Supplement the ranked list with whole-name leads only when an opted-in
    /// reader is available. Never displace a ranked hit with a name alone.
    pub(super) fn prepare(&self, snapshot: &mut Snapshot, q: &Query, hits: &mut Vec<Hit>) {
        if hits.len() >= MAX_RECORDS {
            return;
        }
        let names = working::Anchors::new(q);
        if names.candidates().is_empty() {
            return;
        }
        let mut seen = vec![false; snapshot.records.len()];
        for h in hits.iter() {
            seen[h.ordinal] = true;
        }
        for (ordinal, r) in snapshot.records.iter_mut().enumerate() {
            if seen[ordinal]
                || !q.includes(r)
                || r.value["kind"] != "memory"
                || !matches!(
                    r.support,
                    None | Some(Support::MissingSubject | Support::MissingTopic)
                )
            {
                continue;
            }
            let Some(text) = r.value["content"].as_str() else {
                continue;
            };
            if text.len() > 4096 || text.trim_start().starts_with(['{', '[']) {
                continue;
            }
            let (_, story) = claims::narrative(text);
            if let Some(name) = working::words(story)
                .map(working::key)
                .find(|k| names.candidates().contains(k))
            {
                if !self.available() {
                    return;
                }
                r.literal = true;
                r.support = Some(Support::Subject(name));
                hits.push(Hit {
                    ordinal,
                    exact_identifier: false,
                    similarity: None,
                    span: None,
                    reader_step: None,
                });
            }
        }
    }

    pub(super) fn screen(
        &self,
        q: &Query,
        records: &[Record],
        head: &mut [Hit],
        screened: &mut Screening,
    ) -> Value {
        let summary = |state: &str, checked| self.summary(state, checked);
        if screened.values().any(|s| s.is_ok()) {
            return summary("already_supported", 0);
        }
        if head.is_empty() {
            return summary("no_candidates", 0);
        }
        let question = dialogue::core_question(&q.text);
        let names = working::Anchors::new(q);
        let checks = self
            .compact
            .then(|| grounding::Grounding::new(question, names.candidates()));
        let mut checked = 0;
        let mut proof = None;
        let mut groups = HashMap::<Option<&str>, Vec<(usize, f32)>>::new();
        let mut suggestions = Vec::new();
        for (position, h) in head.iter().take(MAX_RECORDS).enumerate() {
            let r = &records[h.ordinal];
            let Some(Err(reason)) = screened.get(&h.ordinal) else {
                continue;
            };
            if !passages::eligible(r, reason) {
                continue;
            }
            let semantic_work =
                *reason == "meaning_only" && r.value["kind"] == "checkpoint" && h.span.is_some();
            let mut best = None;
            for field in passages::fields(r, h) {
                if !field.matches(&names) || checks.as_ref().is_some_and(|g| !g.matches(field.text))
                {
                    continue;
                }
                if checked == MAX_FIELDS {
                    return summary("limit", checked);
                }
                let Some(models) = self.models() else {
                    return summary("unavailable", checked);
                };
                checked += 1;
                let Ok(result) = models.check(question, field.text, field.anchored_topics(r))
                else {
                    return summary("unavailable", checked);
                };
                if let Some(Support::Work {
                    name,
                    completed: Some(i),
                }) = &r.support
                    && field.step == Some(*i)
                    && let Some(score) = result.relevance
                {
                    groups
                        .entry(Some(name))
                        .or_default()
                        .push((position, score));
                } else if semantic_work
                    && let Some(score) = result.relevance
                    && best.is_none_or(|(old, _)| score > old)
                {
                    best = Some((score, field.step));
                }
                if let Some(range) = result.answer
                    && checks.as_ref().is_none_or(|g| g.allows(field.text, &range))
                    && let Some(citation) = field.citation(range, question, &names, r)
                {
                    if proof.is_some() {
                        return summary("ambiguous", checked);
                    }
                    proof = Some((h.ordinal, citation, !result.provisional));
                }
            }
            if let Some((score, Some(index))) = best {
                groups.entry(None).or_default().push((position, score));
                if score > 0.0 {
                    suggestions.push((position, index));
                }
            }
        }
        let mut status = if let Some((ordinal, citation, true)) = proof {
            screened.insert(ordinal, Ok(Some(citation)));
            summary("supported", checked)
        } else {
            summary("abstained", checked)
        };
        let mut reranked = 0;
        for (position, index) in suggestions {
            if matches!(screened.get(&head[position].ordinal), Some(Err(_))) {
                head[position].reader_step = Some(index);
            }
        }
        for group in groups.values().filter(|g| g.len() > 1) {
            rank_steps(head, group);
            reranked += group.len();
        }
        if reranked > 0 {
            status["rankedSteps"] = json!(reranked);
        }
        status
    }
}

/// Compare leads sharing a project separately from purely semantic handoffs.
/// Only exchange slots inside each group. Evidence decisions stay fixed.
fn rank_steps(head: &mut [Hit], group: &[(usize, f32)]) {
    let mut sorted: Vec<_> = group
        .iter()
        .map(|&(slot, score)| (head[slot], score))
        .collect();
    sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (&(slot, _), (hit, _)) in group.iter().zip(sorted) {
        head[slot] = hit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking_two_completed_steps_keeps_other_slots_and_ties_in_order() {
        let mut hits = [0, 1, 2, 3, 4].map(|ordinal| Hit {
            ordinal,
            exact_identifier: false,
            similarity: None,
            span: None,
            reader_step: None,
        });
        rank_steps(&mut hits, &[(0, 1.), (2, 2.), (4, 2.)]);
        assert_eq!(hits.map(|h| h.ordinal), [2, 1, 4, 3, 0]);
    }
}
