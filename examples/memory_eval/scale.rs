//! Literal and hybrid (no model) search latency over a larger synthetic garden. Text is
//! invented and chosen by a counter, so every run builds the same records and asks the
//! same queries.
use super::fixture::{EvalResult, GENERATION, WORKSPACE, owner_store};
use mother::garden::v1_search::NativeSearch;
use serde_json::{Value, json};
use std::time::Instant;

const SUBJECTS: [&str; 8] = [
    "harbor", "orchard", "lantern", "glacier", "workshop", "meadow", "compass", "ferry",
];
const ENGLISH: [&str; 8] = [
    "planted", "repaired", "mapped", "painted", "measured", "sorted", "carried", "counted",
];
const CHINESE: [&str; 8] = [
    "花园里的灯笼",
    "港口的渡船",
    "山谷的果园",
    "冰川的地图",
    "工坊的钟表",
    "草地的篱笆",
    "指南针的盒子",
    "河边的小桥",
];
const JAPANESE: [&str; 8] = [
    "港の灯台",
    "果樹園の梯子",
    "氷河の地図",
    "工房の時計",
    "草原の柵",
    "羅針盤の箱",
    "川辺の橋",
    "渡し船の帆",
];
const QUERIES: usize = 20;

fn text(counter: usize) -> (String, String) {
    let subject = SUBJECTS[counter % 8];
    let verb = ENGLISH[(counter / 8) % 8];
    let chinese = CHINESE[(counter / 3) % 8];
    let japanese = JAPANESE[(counter / 5) % 8];
    (
        format!("Synthetic note {counter} about the {subject}"),
        format!(
            "Invented entry {counter}: the {subject} crew {verb} item {counter}. {chinese}。{japanese}。"
        ),
    )
}

fn queries() -> Vec<String> {
    (0..QUERIES)
        .map(|n| match n % 4 {
            0 => format!("{} crew", SUBJECTS[n % 8]),
            1 => ENGLISH[n % 8].to_owned(),
            2 => CHINESE[n % 8].to_owned(),
            _ => JAPANESE[n % 8].to_owned(),
        })
        .collect()
}

/// Modes timed at each record count. Hybrid is the default mode; with no model it
/// falls back to literal.
const MODES: [&str; 2] = ["literal", "hybrid"];

/// Build `records` synthetic memories in a fresh owned store and time searches in each
/// mode, one row per mode.
pub fn measure(records: usize) -> EvalResult<Vec<Value>> {
    let (dir, store, clock, owner) = owner_store()?;
    for counter in 0..records {
        clock.tick();
        let (title, content) = text(counter);
        store.v1_call(&owner,"mother_write_record",json!({"workspaceId":WORKSPACE,"generation":GENERATION,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":title,"content":content,"basis":"source","status":"active","sources":[{"label":"Synthetic scale fixture","uri":"https://example.invalid/mother-eval/scale"}]}}))?;
    }
    let search = NativeSearch::new(dir.path().join("deliberately-absent-model"));
    let queries = queries();
    let mut rows = Vec::new();
    for mode in MODES {
        let mut times = Vec::new();
        for query in &queries {
            let start = Instant::now();
            search.search(&store, &owner, json!({"query":query,"mode":mode,"limit":5}))?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        rows.push(json!({
            "records":records,
            "mode":mode,
            "queries":queries.len(),
            "p50Ms":super::percentile(&times,50),
            "p95Ms":super::percentile(&times,95),
        }));
    }
    Ok(rows)
}
