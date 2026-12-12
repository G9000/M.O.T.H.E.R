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
    let mut center = Vec::new();
    let mut vectors = 0;
    for v in head.iter().filter_map(passage) {
        if vectors == 0 {
            center.resize(v.len(), 0.0_f64);
        }
        for (sum, x) in center.iter_mut().zip(v) {
            *sum += f64::from(*x);
        }
        vectors += 1;
    }
    // Keep all word slots in hybrid, exact phrases in semantic, and the
    // strongest remaining meaning hit. The rest compete for the same slots.
    let mut slots = Vec::new();
    let mut ranked = Vec::new();
    for (position, hit) in head
        .iter()
        .enumerate()
        .filter(|(_, hit)| {
            if query.mode == Mode::Hybrid {
                !snapshot.records[hit.ordinal].literal
            } else {
                !exact(hit)
            }
        })
        .skip(1)
    {
        let (Some(similarity), Some(v)) = (hit.similarity, passage(hit)) else {
            continue;
        };
        // Discount similarity shared by many records in this question's
        // neighbourhood. Preserve the raw cosine and offsets on the card.
        let common: f64 = center
            .iter()
            .zip(v)
            .map(|(sum, x)| sum * f64::from(*x))
            .sum();
        let score = 2.0 * f64::from(similarity) - common / f64::from(vectors);
        slots.push(position);
        ranked.push((*hit, score));
    }
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (position, (hit, _)) in slots.into_iter().zip(ranked) {
        head[position] = hit;
    }
    json!({"method":"local-contrast-v1","budget":BUDGET,"candidates":count,"vectors":vectors})
}
