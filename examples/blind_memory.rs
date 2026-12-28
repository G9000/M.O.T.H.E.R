//! Private stdin/stdout adapter for experiments/blind-memory. Never consumes a key or qrels.
use chrono::{DateTime, Duration, Utc};
use mother::{
    access::{AccessMode, ClientAccess},
    garden::{
        store::{Clock, GardenStore},
        v1_search::{LocalModel, NativeSearch},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

const WORKSPACE: &str = "11111111-1111-4111-8111-111111111111";
const GENERATION: &str = "22222222-2222-4222-8222-222222222222";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    records: Vec<Seed>,
    questions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seed {
    title: String,
    versions: Vec<String>,
    withdrawn: bool,
    shared: bool,
}

#[derive(Debug)]
struct FixedClock(Mutex<DateTime<Utc>>);
impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().expect("clock")
    }
}

struct Source {
    index: usize,
    saved: Value,
    visible: bool,
}

fn ensure(valid: bool) -> Result<()> {
    if !valid {
        return Err("invalid observation".into());
    }
    Ok(())
}

fn check_page(
    page: &Value,
    sources: &BTreeMap<String, Source>,
    read: impl Fn(&str) -> Result<Value>,
    model: Option<LocalModel>,
) -> Result<Value> {
    let meta = &page["search"];
    ensure(meta["requestedMode"] == "hybrid" && page["omitted"].is_u64())?;
    ensure(if let Some(model) = model {
        meta["semanticUsed"] == true
            && meta["model"] == model.id()
            && meta["profile"] == model.profile().profile
    } else {
        meta["semanticUsed"] == false
            && meta["effectiveMode"] == "literal"
            && meta["reason"] == "model_unavailable"
            && meta["model"].is_null()
    })?;
    let hits = page["records"].as_array().ok_or("page")?;
    ensure(hits.len() <= 5)?;
    let mut candidates = vec![];
    let mut evidence = vec![];
    let mut extractions = vec![];
    let mut reasons = vec![];
    let mut ids = vec![];
    let mut revisions = vec![];
    for hit in hits {
        let id = hit["id"].as_str().ok_or("id")?;
        let source = sources.get(id).ok_or("unknown")?;
        ensure(source.visible && !candidates.contains(&source.index))?;
        let full = read(id)?;
        ensure(
            full == source.saved
                && full["status"] == "active"
                && hit["revision"] == full["revision"]
                && hit["title"] == full["title"],
        )?;
        let body = full["content"].as_str().ok_or("content")?;
        let excerpt = hit["excerpt"].as_str().ok_or("preview")?;
        ensure(
            excerpt.encode_utf16().count() <= 400
                && body.starts_with(excerpt.trim_end_matches('…'))
                && hit["truncated"] == (body.encode_utf16().count() > 400),
        )?;
        if let Some(span) = hit["recallReason"].get("corroboration") {
            let offset = |k: &str| span[k].as_u64().and_then(|v| usize::try_from(v).ok());
            if span["kind"] == "extractive_passage" {
                let from = offset("startByte").ok_or("sentence")?;
                let to = offset("endByte").ok_or("sentence")?;
                let a = offset("answerStartByte").ok_or("answer")?;
                let b = offset("answerEndByte").ok_or("answer")?;
                ensure(
                    from <= a && b <= to && body.get(a..b).is_some_and(|s| !s.trim().is_empty()),
                )?;
                extractions.push(json!([source.index, from, to, a, b]));
            }
            ensure(
                span["source"] == "content"
                    && hit.get("leadOnly").is_none()
                    && offset("startByte")
                        .zip(offset("endByte"))
                        .and_then(|(a, b)| body.get(a..b))
                        .is_some_and(|s| !s.trim().is_empty()),
            )?;
        }
        candidates.push(source.index);
        reasons.push(&hit["leadOnly"]);
        revisions.push(&hit["revision"]);
        if hit.get("leadOnly").is_none() {
            ids.push(id);
            evidence.push(source.index);
        } else {
            ensure(!hit["leadOnly"].is_null())?;
        }
    }
    let abstention = if hits.is_empty() {
        json!("retrieval")
    } else if ids.is_empty() {
        json!("evidence_check")
    } else {
        Value::Null
    };
    let selection = &meta["answerEvidence"];
    ensure(selection["ids"] == json!(ids) && selection.get("abstainedAt") == Some(&abstention))?;
    Ok(
        json!({"candidates":candidates,"evidence":evidence,"revisions":revisions,
              "leadReasons":reasons,"reader":meta["reader"],"extractions":extractions}),
    )
}

fn run() -> Result<Value> {
    let input: Input = serde_json::from_reader(io::stdin().lock())?;
    ensure(!input.records.is_empty() && !input.questions.is_empty())?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let audit =
        matches!(args.as_slice(), [mode,_,flag] if mode == "mini" && flag == "--audit-citations");
    let (args, reader_dir) = match args.as_slice() {
        _ if audit => (&args[..2], None),
        [mode, _, flag, root]
            if mode == "mini" && matches!(flag.to_str(), Some("--reader" | "--fixed-reader")) =>
        {
            (&args[..2], Some((PathBuf::from(root), flag != "--reader")))
        }
        args => (args, None),
    };
    let model = match args {
        [] => None,
        [mode, path] if mode == "mini" => Some((LocalModel::MiniLm, PathBuf::from(path))),
        [mode, path] if mode == "e5" => Some((LocalModel::MultilingualE5, PathBuf::from(path))),
        _ => return Err("arguments".into()),
    };
    let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let clock = Arc::new(FixedClock(Mutex::new("2026-01-01T00:00:00Z".parse()?)));
    let db = dir.path().join("synthetic.redb");
    let store = GardenStore::initialize_with_clock(&db, WORKSPACE, GENERATION, clock.clone())?;
    store.v1_initialize("Fictional evaluation.")?;
    let owner = store.v1_grant(
        "test-owner",
        &["read".into(), "memory:write".into()],
        &ClientAccess {
            mode: AccessMode::Companion,
            subject: Some("test-owner".into()),
            records: vec![],
        },
        None,
    )?;
    let mut sources = BTreeMap::new();
    let mut shared = vec![];
    for (index, seed) in input.records.iter().enumerate() {
        ensure(!seed.versions.is_empty())?;
        let mut saved = Value::Null;
        for (n, body) in seed.versions.iter().enumerate() {
            *clock.0.lock().expect("clock") += Duration::seconds(1);
            let status = if seed.withdrawn && n + 1 == seed.versions.len() {
                "retracted"
            } else {
                "active"
            };
            let mut args = json!({
                "workspaceId":WORKSPACE,"generation":GENERATION,
                "operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":n,
                "record":{"kind":"memory","title":seed.title,"content":body,
                "basis":"source","status":status,
                "sources":[{"label":"Fictional source","uri":format!("https://example.invalid/{index}")}]}
            });
            if n > 0 {
                args["id"] = saved["id"].clone();
            }
            let next =
                store.v1_call(&owner, "mother_write_record", args.clone())?["record"].clone();
            ensure(next["revision"] == n + 1 && (n == 0 || saved["id"] == next["id"]))?;
            for key in ["title", "content", "status", "sources", "basis"] {
                ensure(next[key] == args["record"][key])?;
            }
            saved = next;
        }
        let id = saved["id"].as_str().ok_or("seed")?.to_owned();
        if seed.shared {
            shared.push(id.clone());
        }
        let source = Source {
            index,
            saved,
            visible: seed.shared && !seed.withdrawn,
        };
        ensure(sources.insert(id, source).is_none())?;
    }
    let reader = store.v1_grant(
        "test-reader",
        &["read".into()],
        &ClientAccess {
            mode: AccessMode::Shared,
            subject: Some("test-reader".into()),
            records: shared,
        },
        None,
    )?;
    let read = |id: &str| -> Result<Value> {
        Ok(store.v1_call(&reader, "mother_get_record", json!({"id":id}))?)
    };
    for (id, source) in &sources {
        if !input.records[source.index].shared {
            ensure(read(id).is_err())?;
        }
    }
    let started = Instant::now();
    let mut assets = Value::Null;
    let search = if let Some((profile, path)) = &model {
        assets = profile.status(path)?;
        ensure(assets["ready"] == true)?;
        let mut search = NativeSearch::with_model(path.clone(), *profile);
        if audit {
            search = search.with_citation_audit();
            assets["citationPolicy"] = json!(search.citation_policy());
        }
        if let Some((dir, compact)) = reader_dir {
            search = if compact {
                search.with_compact_reader(dir)
            } else {
                search.with_reader(dir)
            };
            assets["reader"] = json!(search.verify_reader()?);
        }
        for _ in 0..=sources.len() {
            let step = search.index_next(&store)?.ok_or("index busy")?;
            ensure(step.failed == 0 && step.skipped_changed == 0)?;
            if step.pending == 0 {
                break;
            }
        }
        let status = search.index_status(&store, None)?;
        ensure(
            status["complete"] == true
                && status["model"]["id"] == profile.id()
                && status["model"]["profile"] == profile.profile().profile,
        )?;
        assets["fingerprint"] = json!(profile.profile().fingerprint());
        assets["vectorBytes"] = status["vectorRowBytes"].clone();
        search
    } else {
        NativeSearch::new(dir.path().join("absent"))
    };
    let index_ms = started.elapsed().as_secs_f64() * 1000.;
    let store_bytes = db.metadata()?.len();
    let mut rows = vec![];
    for pass in 1..=2 {
        for (i, question) in input.questions.iter().enumerate() {
            let request = json!({"mode":"hybrid","query":question,"limit":5});
            let start = Instant::now();
            let result = search.search(&store, &reader, request);
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let mut row = match result {
                Ok(ref page) => check_page(page, &sources, read, model.as_ref().map(|s| s.0))
                    .unwrap_or_else(|_| json!({"error":"contract"})),
                Err(_) => json!({"error":"request"}),
            };
            row["i"] = json!(i);
            row["pass"] = json!(pass);
            row["ms"] = json!(ms);
            rows.push(row);
        }
    }
    Ok(json!({"rows":rows,"indexMs":index_ms,"storeBytes":store_bytes,"assets":assets}))
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(report) if serde_json::to_writer(io::stdout().lock(), &report).is_ok() => {
            std::process::ExitCode::SUCCESS
        }
        _ => {
            eprintln!("blind adapter failed");
            std::process::ExitCode::FAILURE
        }
    }
}
