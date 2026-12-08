//! Literal and hybrid (no model) search latency over a larger synthetic garden, with short
//! records and with records of about 2,000 characters. Text is invented and chosen by a
//! counter, so every run builds the same records and asks the same queries.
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
const OBJECTS: [&str; 8] = [
    "ladder", "kettle", "rope", "basket", "bench", "signal", "barrel", "window",
];
const PLACES: [&str; 8] = [
    "north pier",
    "east gate",
    "old mill",
    "river bend",
    "south field",
    "stone bridge",
    "upper terrace",
    "west yard",
];
const QUERIES: usize = 20;
/// Characters a long record reaches before its filler stops.
const LONG_CHARS: usize = 2_000;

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

/// The short text plus varied invented sentences, to about `LONG_CHARS` characters.
fn long_text(counter: usize) -> (String, String) {
    let (title, mut content) = text(counter);
    let mut sentence = 0;
    while title.chars().count() + 1 + content.chars().count() < LONG_CHARS {
        let n = counter * 7 + sentence * 3;
        content.push_str(&format!(
            " On day {} the {} team {} the {} by the {}.",
            n % 31 + 1,
            SUBJECTS[(n / 2) % 8],
            ENGLISH[(n / 5) % 8],
            OBJECTS[(n / 3) % 8],
            PLACES[(n / 7) % 8],
        ));
        sentence += 1;
    }
    (title, content)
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
/// Short records, then records of about `LONG_CHARS` characters.
const LENGTHS: [fn(usize) -> (String, String); 2] = [text, long_text];

/// Build `records` synthetic memories of each length in a fresh owned store and time
/// searches in each mode, one row per length and mode. Each row starts with a fresh
/// search service, so its first query is cold; p50 and p95 are steady-state.
pub fn measure(records: usize) -> EvalResult<Vec<Value>> {
    let mut rows = Vec::new();
    for build in LENGTHS {
        let (dir, store, clock, owner) = owner_store()?;
        let mut chars = 0;
        for counter in 0..records {
            clock.tick();
            let (title, content) = build(counter);
            chars += title.chars().count() + 1 + content.chars().count();
            store.v1_call(&owner,"mother_write_record",json!({"workspaceId":WORKSPACE,"generation":GENERATION,"operationId":uuid::Uuid::new_v4().to_string(),"expectedRevision":0,"record":{"kind":"memory","title":title,"content":content,"basis":"source","status":"active","sources":[{"label":"Synthetic scale fixture","uri":"https://example.invalid/mother-eval/scale"}]}}))?;
        }
        let record_chars = chars.checked_div(records).unwrap_or(0);
        let queries = queries();
        for mode in MODES {
            let search = NativeSearch::new(dir.path().join("deliberately-absent-model"));
            let mut times = Vec::new();
            let mut effective = Vec::new();
            for query in &queries {
                let start = Instant::now();
                let reply =
                    search.search(&store, &owner, json!({"query":query,"mode":mode,"limit":5}))?;
                times.push(start.elapsed().as_secs_f64() * 1000.0);
                let mode = reply["search"]["effectiveMode"].clone();
                if !effective.contains(&mode) {
                    effective.push(mode);
                }
            }
            let first = times.first().copied();
            times.sort_by(f64::total_cmp);
            // Records the term cache holds, and documents it has built: at most one per
            // record when nothing is evicted, however many queries ran.
            let (term_records, term_built) = search.term_cache_stats();
            rows.push(json!({
                "termCacheRecords":term_records,
                "termDocumentsBuilt":term_built,
                "records":records,
                "mode":mode,
                "effectiveMode":if effective.len() == 1 {effective[0].clone()} else {effective.into()},
                "recordChars":record_chars,
                "queries":queries.len(),
                "firstMs":first,
                "p50Ms":super::percentile(&times,50),
                "p95Ms":super::percentile(&times,95),
            }));
        }
    }
    Ok(rows)
}
