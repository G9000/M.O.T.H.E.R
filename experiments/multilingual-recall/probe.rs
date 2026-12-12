//! Offline candidate-ranking experiment. Keep judgments out of index and search.
#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "../../examples/memory_eval/dataset.rs"]
mod dataset;
#[allow(dead_code)]
#[path = "../../target/multilingual-recall/encoder.rs"]
mod encoder;
#[allow(dead_code)]
#[path = "../../examples/memory_eval/fixture.rs"]
mod fixture;
mod fusion;
#[path = "../../examples/memory_eval/metrics.rs"]
mod metrics;

use dataset::{Case, Corpus, Suite};
use encoder::ProbeEncoder;
use mother::{config, error};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn dev_questions(mut suite: Suite, corpus: &Corpus) -> Result<Vec<Case>> {
    suite.cases.retain(|case| case.split == "dev");
    dataset::validate(corpus, &suite)?;
    suite.cases.retain(|case| {
        case.gate == "quality" && case.input().operation == "search" && !case.relevant.is_empty()
    });
    for case in &suite.cases {
        let input = case.input();
        if input.principal != "owner" || input.kind.is_some() || !input.args.is_null() {
            return Err("Unexpected visibility or filtering in dev request".into());
        }
    }
    if suite.cases.is_empty() {
        return Err("No answerable dev quality searches".into());
    }
    Ok(suite.cases)
}

struct Document {
    key: String,
    text: String,
    updated: usize,
}

fn current_documents(corpus: &Corpus) -> Result<Vec<Document>> {
    let mut documents = Vec::new();
    for (updated, seed) in corpus.records.iter().enumerate() {
        let record = seed.revisions.last().ok_or("Missing synthetic revision")?;
        match record["status"].as_str() {
            Some("active") => (),
            Some("retracted" | "cancelled" | "superseded") => continue,
            _ => return Err("Unknown synthetic record status".into()),
        }
        let title = record["title"].as_str().ok_or("Missing title")?;
        let content = record["content"].as_str().ok_or("Missing content")?;
        documents.push(Document {
            key: seed.key.clone(),
            text: format!("{title}\n{content}"),
            updated,
        });
    }
    Ok(documents)
}

struct Entry<'a> {
    document: &'a Document,
    vectors: Vec<Vec<f32>>,
}

fn rank(index: &[Entry<'_>], query: &[f32]) -> Vec<(String, f32)> {
    let mut scores = Vec::new();
    for entry in index {
        let best = entry
            .vectors
            .iter()
            .map(|v| v.iter().zip(query).map(|(a, b)| a * b).sum::<f32>())
            .max_by(f32::total_cmp)
            .expect("nonempty index entry");
        scores.push((entry.document, best));
    }
    scores.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(b.updated.cmp(&a.updated)));
    scores
        .into_iter()
        .map(|(doc, score)| (doc.key.clone(), score))
        .collect()
}

fn evaluate(path: &Path, e5: bool, documents: &[Document], cases: &[Case]) -> Result<Value> {
    let (name, revision) = if e5 {
        (encoder::E5_ID, encoder::E5_REVISION)
    } else {
        (encoder::MODEL_ID, encoder::MODEL_REVISION)
    };
    eprintln!("Verifying and loading {name}");
    let start = Instant::now();
    let model = ProbeEncoder::load(path, e5)?;
    let load_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let mut index = Vec::new();
    let mut passages = 0;
    let mut partial = 0;
    for document in documents {
        let (vectors, truncated) = model.vectors(&document.text)?;
        if vectors.is_empty() {
            return Err("Empty synthetic record embedding".into());
        }
        passages += vectors.len();
        partial += usize::from(truncated);
        index.push(Entry { document, vectors });
    }
    let index_ms = start.elapsed().as_millis();
    eprintln!("Indexed {passages} passages in {index_ms} ms");
    let mut times = Vec::new();
    let mut rows = Vec::new();
    let mut groups = BTreeMap::<String, Vec<metrics::Ranking>>::new();
    for case in cases {
        let start = Instant::now();
        let query = model.query_vector(case.query.as_deref().ok_or("No query")?)?;
        let hits = rank(&index, &query);
        times.push(start.elapsed().as_micros());
        let keys: Vec<_> = hits.iter().map(|(key, _)| key.clone()).collect();
        let metrics = metrics::rank(&keys, &case.relevant, 5).ok_or("No judgments")?;
        let ranks: Vec<_> = keys
            .iter()
            .enumerate()
            .filter(|(_, key)| case.relevant.contains_key(*key))
            .map(|(i, _)| i + 1)
            .collect();
        if ranks.len() != case.relevant.len() {
            return Err("Judged source absent from candidate universe".into());
        }
        rows.push(
            json!({"id":case.id, "requiredRanks":ranks, "topScore":hits[0].1, "at5":metrics}),
        );
        for key in [
            "all".to_owned(),
            format!("category/{}", case.category),
            format!("language/{}", case.language),
        ] {
            groups.entry(key).or_default().push(metrics.clone());
        }
    }
    let summary = groups
        .into_iter()
        .map(|(key, values)| {
            let n = values.len() as f64;
            (
                key,
                json!({
                    "cases":values.len(),
                    "recallAt5":values.iter().map(|m|m.recall).sum::<f64>()/n,
                    "allAt5":values.iter().filter(|m|m.all_evidence).count(),
                    "mrrAt5":values.iter().map(|m|m.reciprocal_rank).sum::<f64>()/n,
                    "ndcgAt5":values.iter().map(|m|m.ndcg).sum::<f64>()/n,
                }),
            )
        })
        .collect::<BTreeMap<_, _>>();
    times.sort_unstable();
    Ok(json!({
        "model":name, "revision":revision, "summary":summary, "rows":rows,
        "passages":passages, "partialRecords":partial, "loadMs":load_ms, "indexMs":index_ms,
        "queryAndRankUs":{"p50":times[times.len().div_ceil(2)-1],
            "p95":times[(times.len()*95).div_ceil(100)-1]}
    }))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err(
            "usage: probe <absolute MiniLM directory | --fusion> <absolute E5 directory>".into(),
        );
    }
    let corpus: Corpus = serde_json::from_str(dataset::CORPUS)?;
    let cases = dev_questions(serde_json::from_str(dataset::CASES)?, &corpus)?;
    let documents = current_documents(&corpus)?;
    if args[0] == "--fusion" {
        return fusion::compare(Path::new(&args[1]), &corpus, &documents, &cases);
    }
    let minilm = evaluate(Path::new(&args[0]), false, &documents, &cases)?;
    let e5 = evaluate(Path::new(&args[1]), true, &documents, &cases)?;
    let digest = |s: &str| format!("{:x}", Sha256::digest(s.replace("\r\n", "\n").as_bytes()));
    let result = json!({
        "experiment":"dev-quality-answerable-raw-cosine-v1",
        "corpusSha256Lf":digest(dataset::CORPUS), "casesSha256Lf":digest(dataset::CASES),
        "records":documents.len(), "queries":cases.len(), "minilm":minilm, "e5":e5,
    });
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_answerable_dev_quality_searches_and_current_active_records() {
        let corpus: Corpus = serde_json::from_str(dataset::CORPUS).unwrap();
        let cases = dev_questions(serde_json::from_str(dataset::CASES).unwrap(), &corpus).unwrap();
        assert_eq!(cases.len(), 64);
        assert!(cases.iter().all(|c| c.split == "dev"
            && c.gate == "quality"
            && c.input().operation == "search"
            && !c.relevant.is_empty()));
        let docs = current_documents(&corpus).unwrap();
        assert_eq!(docs.len(), 79);
        for doc in docs {
            let seed = corpus.records.iter().find(|s| s.key == doc.key).unwrap();
            let revision = seed.revisions.last().unwrap();
            assert_eq!(revision["status"], "active");
            assert_eq!(
                doc.text,
                format!(
                    "{}\n{}",
                    revision["title"].as_str().unwrap(),
                    revision["content"].as_str().unwrap()
                )
            );
        }
    }

    #[test]
    fn best_passage_deduplication_recency_ties_and_no_floor() {
        let doc = |updated| Document {
            key: format!("d{updated}"),
            text: String::new(),
            updated,
        };
        let docs = [doc(1), doc(2), doc(3)];
        let index = [
            Entry {
                document: &docs[0],
                vectors: vec![vec![0.0], vec![1.0]],
            },
            Entry {
                document: &docs[1],
                vectors: vec![vec![-0.5]],
            },
            Entry {
                document: &docs[2],
                vectors: vec![vec![1.0]],
            },
        ];
        assert_eq!(
            rank(&index, &[1.0]),
            [("d3".into(), 1.0), ("d1".into(), 1.0), ("d2".into(), -0.5)]
        );
    }
}
