//! Fixed MOT-45 comparison. No labels enter native search or reciprocal rank fusion.
use super::{Case, Corpus, Document, Entry, ProbeEncoder, Result, fixture::Fixture, metrics, rank};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

const POOL: usize = 20;
const K: usize = 5;

fn literal(f: &Fixture, query: &str, documents: usize) -> Result<Vec<(String, bool)>> {
    let mut args = json!({"mode":"literal","query":query,"limit":5});
    let mut hits = Vec::new();
    loop {
        let page = f.search.search(&f.store, f.auth("owner"), args.clone())?;
        let search = &page["search"];
        let meta = &page["pagination"];
        if search["effectiveMode"] != "literal"
            || search["lexicalRanking"] != "bm25-v4"
            || search["eligibleRecords"] != documents
            || meta["offset"] != hits.len()
        {
            return Err("Inconsistent literal snapshot".into());
        }
        let records = page["records"].as_array().ok_or("Missing records")?;
        for record in records {
            let id = record["id"].as_str().ok_or("Missing record ID")?;
            let key = f.alias(id).ok_or("Unknown literal hit")?;
            if hits.iter().any(|(other, _)| *other == key) {
                return Err("Repeated literal hit".into());
            }
            hits.push((key, record["recallReason"]["lexical"] == "query phrase"));
        }
        if meta["hasMore"] == false && meta["matchingRecords"] == hits.len() {
            return Ok(hits);
        }
        if records.is_empty() || meta["hasMore"] != true || hits.len() >= documents {
            return Err("Incomplete literal ranking".into());
        }
        args["cursor"] = json!(meta["nextCursor"].as_str().ok_or("Missing cursor")?);
    }
}

// Positions refer to the original E5 pool, in descending cosine and then recency order.
fn fuse(pool: &[(String, f32)], literal: &[(String, bool)]) -> (Vec<usize>, Vec<usize>, usize) {
    let words: Vec<_> = literal
        .iter()
        .filter_map(|(key, phrase)| {
            pool.iter()
                .position(|(id, _)| id == key)
                .map(|pos| (pos, *phrase))
        })
        .collect();
    let phrases = words.iter().take_while(|(_, phrase)| *phrase).count();
    let mut meaning_rank = 1;
    let mut scored = Vec::new();
    for (i, (_, score)) in pool.iter().enumerate() {
        if i > 0 && *score != pool[i - 1].1 {
            meaning_rank = i + 1;
        }
        let word = words.iter().position(|(pos, _)| *pos == i);
        let value = 1.0 / (60 + meaning_rank) as f64
            + word.map_or(0.0, |rank| 2.0 / (60 + rank + 1) as f64);
        scored.push((i, word.unwrap_or(usize::MAX), value));
    }
    scored.sort_by(|(a, wa, sa), (b, wb, sb)| {
        if *wa < phrases || *wb < phrases {
            return wa.cmp(wb);
        }
        sb.total_cmp(sa).then(wa.cmp(wb)).then(a.cmp(b))
    });
    (
        scored.iter().map(|s| s.0).collect(),
        words.iter().map(|w| w.0).collect(),
        phrases,
    )
}

fn metrics_at_five(keys: &[String], case: &Case) -> Result<[f64; 3]> {
    let m = metrics::rank(keys, &case.relevant, K).ok_or("Missing judgment")?;
    Ok([m.recall, m.reciprocal_rank, m.ndcg])
}

pub(super) fn compare(
    path: &Path,
    corpus: &Corpus,
    docs: &[Document],
    cases: &[Case],
) -> Result<()> {
    let fixture = Fixture::new(corpus, None)?;
    let slots: BTreeMap<_, _> = docs
        .iter()
        .map(|doc| (doc.key.clone(), doc.updated + 1))
        .collect();
    let model = ProbeEncoder::load(path, true)?;
    let mut index = Vec::new();
    for doc in docs {
        let (vectors, partial) = model.vectors(&doc.text)?;
        if partial || vectors.is_empty() {
            return Err("Incomplete E5 coverage".into());
        }
        index.push(Entry {
            document: doc,
            vectors,
        });
    }
    let saved: Value = serde_json::from_str(include_str!("dev-results.json"))?;
    let mut rows = Vec::new();
    let mut sums = [[0.0; 3]; 2];
    for (i, case) in cases.iter().enumerate() {
        let query = case.query.as_deref().ok_or("No question")?;
        let hits = rank(&index, &model.query_vector(query)?);
        let pool = &hits[..POOL];
        let words = literal(&fixture, query, docs.len())?;
        let (order, restricted, phrases) = fuse(pool, &words);
        let before: Vec<_> = hits.iter().map(|h| h.0.clone()).collect();
        let after: Vec<_> = order
            .iter()
            .take(K)
            .map(|pos| pool[*pos].0.clone())
            .collect();
        let control = metrics_at_five(&before, case)?;
        let candidate = metrics_at_five(&after, case)?;
        let ranks: Vec<_> = before
            .iter()
            .enumerate()
            .filter(|(_, key)| case.relevant.contains_key(*key))
            .map(|(pos, _)| pos + 1)
            .collect();
        let original = &saved["e5"]["rows"][i];
        if original["id"] != case.id
            || original["requiredRanks"] != json!(ranks)
            || original["topScore"].as_f64().ok_or("Missing saved score")? as f32 != pool[0].1
        {
            return Err("E5 rankings differ from the model-only comparison".into());
        }
        for (j, key) in ["recall", "reciprocalRank", "ndcg"].iter().enumerate() {
            let expected = original["at5"][key]
                .as_f64()
                .ok_or("Missing saved metric")?;
            if (control[j] - expected).abs() > 1e-12 {
                return Err("E5 metrics changed".into());
            }
            sums[0][j] += control[j];
            sums[1][j] += candidate[j];
        }
        // Numeric one-based corpus slots keep titles, text and transient UUIDs out of the report.
        let ids: Vec<_> = pool.iter().map(|(key, _)| slots[key]).collect();
        let slot_list =
            |positions: &[usize]| positions.iter().map(|&pos| ids[pos]).collect::<Vec<_>>();
        let ties: Vec<_> = (1..POOL)
            .filter(|&pos| pool[pos].1 == pool[pos - 1].1)
            .map(|pos| pos + 1)
            .collect();
        rows.push(json!({
            "id":case.id,"pool":ids,"tiedWithPrevious":ties,"literal":slot_list(&restricted),
            "phrases":phrases,"before":ids[..K],"after":slot_list(&order[..K]),
            "e5":control,"rrf":candidate
        }));
    }
    let means = sums.map(|v| v.map(|x| x / cases.len() as f64));
    let header = json!({"strategy":"E5 top 20, restricted bm25-v4, phrase-first RRF 60:2:1",
        "metrics":["recallAt5","reciprocalRankAt5","ndcgAt5"],"cases":rows.len(),
        "e5Mean":means[0],"rrfMean":means[1]});
    // A summary followed by one compact JSON object per dev question.
    println!("{header}");
    for row in rows {
        println!("{row}");
    }
    Ok(())
}

#[test]
fn restriction_preserves_phrase_priority_shared_ranks_and_the_pool() {
    let hits = [
        ("a".into(), 0.9),
        ("b".into(), 0.9),
        ("c".into(), 0.8),
        ("d".into(), 0.7),
    ];
    let literal = [
        ("outside".into(), true),
        ("d".into(), true),
        ("c".into(), false),
    ];
    let (order, words, phrases) = fuse(&hits, &literal);
    assert_eq!(order, [3, 2, 0, 1]);
    assert_eq!(words, [3, 2]);
    assert_eq!(phrases, 1);
    assert_eq!(fuse(&hits, &[]).0, [0, 1, 2, 3]);
}
