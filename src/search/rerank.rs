//! Experimental second stage for E5. The ordinary ranker chooses the pool.
//! Only winning passages from eligible hits contribute, once per record.
use super::{Entry, HashMap, Hit, Mode, Query, Snapshot, Value, json, question};
use std::sync::Arc;

// Development depth found 63 of 64 complete source sets here, up from 58 at five.
const BUDGET: usize = 20;

pub(super) fn apply(
    snapshot: &Snapshot,
    query: &Query,
    hits: &mut [Hit],
    cache: &HashMap<String, Arc<Entry>>,
) -> Value {
    let count = BUDGET.min(hits.len());
    let head = &mut hits[..count];
    let phrase = query.text.to_lowercase();
    let exact = |hit: &Hit| {
        let record = &snapshot.records[hit.ordinal];
        record.phrase
            && (question::whole_phrase(
                &record.value["title"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase(),
                &phrase,
            ) || question::whole_phrase(
                &crate::capture::search_content(
                    record.value["content"].as_str().unwrap_or_default(),
                )
                .to_lowercase(),
                &phrase,
            ))
    };
    // Semantic candidates still have to clear the original similarity floor.
    // Hybrid already protects phrases and its word ranking stays intact.
    if query.mode == Mode::Semantic {
        head.sort_by_cached_key(|h| !exact(h));
    }
    let passage = |hit: &Hit| {
        let (from, to) = hit.span?;
        cache
            .get(&snapshot.records[hit.ordinal].id)?
            .vectors
            .iter()
            .find(|v| (v.start, v.end) == (from, to))
            .map(|v| v.values.as_slice())
    };
    let passages: Vec<_> = head
        .iter()
        .enumerate()
        .filter_map(|(i, hit)| Some((i, hit.similarity?, passage(hit)?)))
        .collect();
    // A local comparison needs a proper subset of the other passages.
    if passages.len() >= 4 {
        let slots: Vec<_> = passages
            .iter()
            .filter(|(i, _, _)| {
                let hit = &head[*i];
                if query.mode == Mode::Hybrid {
                    !snapshot.records[hit.ordinal].literal
                } else {
                    !exact(hit)
                }
            })
            .skip(1) // keep the strongest remaining meaning hit
            .map(|&(i, similarity, v)| {
                let peers = passages
                    .iter()
                    .filter(|(j, _, _)| *j != i)
                    .map(|(_, _, other)| {
                        v.iter()
                            .zip(*other)
                            .map(|(&a, &b)| f64::from(a) * f64::from(b))
                            .sum()
                    })
                    .collect();
                (i, Contrast::new(similarity, peers))
            })
            .collect();
        promote(head, &slots);
    }
    json!({"method":"consensus-contrast-v2","budget":BUDGET,"candidates":count,"vectors":passages.len()})
}

#[derive(Clone, Copy)]
struct Contrast {
    typical: f64,
    local: f64,
}

impl Contrast {
    // Use the same 2*cosine - commonality scale for both estimates.
    // The median resists isolated extremes. The nearest peers expose tight
    // clusters even when they make up a minority of the search results.
    fn new(similarity: f32, mut peers: Vec<f64>) -> Self {
        peers.sort_by(|a, b| b.total_cmp(a));
        let n = peers.len();
        let median = (peers[(n - 1) / 2] + peers[n / 2]) / 2.0;
        let k = (n - 1).isqrt() + 1; // ceil(sqrt(n)) neighbours, excluding self
        let nearest = peers[..k].iter().sum::<f64>() / k as f64;
        let score = 2.0 * f64::from(similarity);
        Self {
            typical: score - median,
            local: score - nearest,
        }
    }

    fn beats(self, other: Self) -> bool {
        self.typical > other.typical && self.local > other.local
    }
}

// One insertion preserves every other pair's order. Stop at the first
// disagreement, including ties. Among supported moves, prefer the largest
// reciprocal-rank gain, using absolute positions before pagination.
fn promote(head: &mut [Hit], slots: &[(usize, Contrast)]) {
    let mut best = (0.0, 0, 0);
    for (from, &(start, score)) in slots.iter().enumerate().skip(1) {
        let mut to = from;
        while to > 0 && score.beats(slots[to - 1].1) {
            to -= 1;
        }
        let end = slots[to].0;
        let gain = (start - end) as f64 / ((start + 1) * (end + 1)) as f64;
        if gain > best.0 {
            best = (gain, to, from);
        }
    }
    let (_, to, from) = best;
    for i in (to..from).rev() {
        head.swap(slots[i].0, slots[i + 1].0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Record, cache::Vector};

    #[test]
    fn dense_minority_needs_support_from_both_estimates() {
        let cluster = Contrast::new(0.75, vec![0.5, 1., 0., 1., 0.5]);
        let ordinary = Contrast::new(0.75, vec![0.75; 5]);
        assert!(cluster.typical > ordinary.typical);
        assert!(ordinary.local > cluster.local);
        assert!(!cluster.beats(ordinary));
        assert!(!ordinary.beats(cluster));
        assert!(!cluster.beats(cluster));
    }

    #[test]
    fn choose_one_early_gain_without_crossing_a_disagreement_or_moving_locked_slots() {
        let mut hits: Vec<_> = (0..8)
            .map(|ordinal| Hit {
                ordinal,
                exact_identifier: false,
                similarity: None,
                span: None,
            })
            .collect();
        let slots = [
            (1, 0.9, 0.3),
            (2, 0.2, 0.2),
            (4, 0.8, 0.8),
            (5, 0.3, 0.3),
            (6, 0.4, 0.4),
            (7, 0.7, 0.7),
        ]
        .map(|(position, typical, local)| (position, Contrast { typical, local }));
        promote(&mut hits, &slots);
        // 5th to 3rd wins over 8th to 6th. The fourth position is locked.
        assert_eq!(
            hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(),
            [0, 1, 4, 3, 2, 5, 6, 7]
        );
    }

    #[test]
    fn several_outliers_cannot_displace_the_same_hit_repeatedly() {
        let query = Query::parse(json!({"query":"river crossing","mode":"hybrid"})).unwrap();
        let mut snapshot = Snapshot {
            records: vec![],
            access_binding: json!({}),
            fingerprint: "synthetic".into(),
            base: json!({}),
        };
        let mut cache = HashMap::new();
        let mut hits = Vec::new();
        for ordinal in 0..BUDGET {
            let id = format!("note{ordinal}");
            let cosine = 0.85 - ordinal as f32 * 0.001;
            let side = if matches!(ordinal, 8 | 9) { -1. } else { 1. };
            let vector = Vector {
                start: 0,
                end: 4,
                values: vec![cosine, side * (1.0 - cosine * cosine).sqrt()],
            };
            cache.insert(
                id.clone(),
                Arc::new(Entry {
                    partial: false,
                    vectors: vec![vector],
                }),
            );
            snapshot.records.push(Record {
                id,
                revision: 1,
                digest: "synthetic".into(),
                text: "note".into(),
                value: json!({"title":"note","content":""}),
                literal: ordinal == 0,
                phrase: false,
                focused: false,
                lexical: None,
                alias: None,
            });
            hits.push(Hit {
                ordinal,
                exact_identifier: false,
                similarity: Some(cosine),
                span: Some((0, 4)),
            });
        }
        apply(&snapshot, &query, &mut hits, &cache);
        // Keep the word slot and strongest meaning result, promote the
        // stronger outlier, and preserve every other pair's original order.
        let mut expected: Vec<_> = (0..BUDGET).collect();
        expected[2..=8].rotate_right(1);
        assert_eq!(hits.iter().map(|h| h.ordinal).collect::<Vec<_>>(), expected);
    }
}
