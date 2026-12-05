//! Report assembly: stable names for run-specific values, per-trajectory rows,
//! summaries with explicit denominators, and provenance digests.
use super::{
    dataset::{Case, SeedOp, Suite},
    fixture::{CaseResult, EvalResult, GENERATION, WORKSPACE},
    live::pass_hat_k,
    scorer::{CallStats, Score},
    values::Names,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};

fn uuid_at(bytes: &[u8]) -> bool {
    bytes.len() >= 36
        && bytes[..36].iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// Length of a UTC RFC 3339 timestamp (`2026-10-01T09:00:00[.fff]Z`) at the start.
fn time_at(bytes: &[u8]) -> Option<usize> {
    const SHAPE: &[u8] = b"dddd-dd-ddTdd:dd:dd";
    if bytes.len() <= SHAPE.len()
        || !SHAPE.iter().zip(bytes).all(|(shape, byte)| match shape {
            b'd' => byte.is_ascii_digit(),
            literal => byte == literal,
        })
    {
        return None;
    }
    let mut end = SHAPE.len();
    if bytes[end] == b'.' {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    (bytes.get(end) == Some(&b'Z')).then_some(end + 1)
}

fn times_in(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::String(text) if time_at(text.as_bytes()) == Some(text.len()) => {
            found.insert(text.clone());
        }
        Value::Array(items) => items.iter().for_each(|item| times_in(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| times_in(item, found)),
        _ => {}
    }
}

/// Replaces what differs between two runs of the same trajectory: server-chosen
/// UUIDs become the alias or seed operation they belong to, or `<id:N>` in order
/// of first appearance; opaque cursors become `<cursor>`; timestamps taken from
/// the wall clock during the run become `<time>`. Authored seed times are kept.
pub struct Normalizer {
    ids: BTreeMap<String, String>,
    seed_times: BTreeSet<String>,
    run_started: DateTime<Utc>,
    next: usize,
}
impl Normalizer {
    pub fn new(names: &Names, seeded: &Value, run_started: DateTime<Utc>) -> Self {
        let mut ids = BTreeMap::from([
            (WORKSPACE.to_owned(), "<workspace>".to_owned()),
            (GENERATION.to_owned(), "<generation>".to_owned()),
        ]);
        for (alias, id) in &names.aliases {
            ids.insert(id.to_lowercase(), format!("<alias:{alias}>"));
        }
        for (name, id) in &names.seed_ops {
            ids.insert(id.to_lowercase(), format!("<seedOp:{name}>"));
        }
        let mut seed_times = BTreeSet::new();
        times_in(seeded, &mut seed_times);
        Self {
            ids,
            seed_times,
            run_started,
            next: 0,
        }
    }

    fn text(&mut self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut skip_to = 0;
        for (index, character) in text.char_indices() {
            if index < skip_to {
                continue;
            }
            if uuid_at(&bytes[index..]) {
                let id = text[index..index + 36].to_lowercase();
                let next = &mut self.next;
                out.push_str(self.ids.entry(id).or_insert_with(|| {
                    *next += 1;
                    format!("<id:{next}>")
                }));
                skip_to = index + 36;
            } else if let Some(length) = time_at(&bytes[index..]) {
                let stamp = &text[index..index + length];
                let from_run = !self.seed_times.contains(stamp)
                    && stamp
                        .parse::<DateTime<Utc>>()
                        .is_ok_and(|time| time >= self.run_started);
                out.push_str(if from_run { "<time>" } else { stamp });
                skip_to = index + length;
            } else {
                out.push(character);
            }
        }
        out
    }

    /// The same replacements in an error message, where result JSON is quoted as text.
    pub fn message(&mut self, text: &str) -> String {
        let mut rest = text;
        let mut out = String::with_capacity(text.len());
        loop {
            let next = ["\"cursor\":\"", "\"nextCursor\":\""]
                .iter()
                .filter_map(|key| rest.find(key).map(|at| at + key.len()))
                .min();
            let Some(start) = next else { break };
            let Some(length) = rest[start..].find('"') else {
                break;
            };
            out.push_str(&rest[..start]);
            out.push_str("<cursor>");
            rest = &rest[start + length..];
        }
        out.push_str(rest);
        self.text(&out)
    }

    pub fn apply(&mut self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(items) => items.iter().map(|item| self.apply(item)).collect(),
            Value::Object(fields) => fields
                .iter()
                .map(|(key, item)| {
                    let opaque =
                        matches!(key.as_str(), "cursor" | "nextCursor") && item.is_string();
                    let item = if opaque {
                        json!("<cursor>")
                    } else {
                        self.apply(item)
                    };
                    (key.clone(), item)
                })
                .collect::<serde_json::Map<_, _>>()
                .into(),
            other => other.clone(),
        }
    }
}

/// One graded trajectory: a replayed gold or mutant, or one live trial; or the
/// error that kept it from being graded.
pub struct Row {
    pub id: String,
    pub case: Case,
    /// `None` for gold; for a mutant, why it is wrong and the checks it must fail.
    pub mutant: Option<(String, Vec<String>)>,
    pub outcome: Result<CaseResult, String>,
    /// Live trials only: the trial number, session facts and, for an error, its
    /// kind and a bounded excerpt of the event stream. Merged into the report row.
    pub live: Option<Value>,
}
impl Row {
    fn trajectory(&self) -> &'static str {
        match (&self.live, &self.mutant) {
            (Some(_), _) => "live",
            (None, None) => "gold",
            (None, Some(_)) => "mutant",
        }
    }
    /// A mutant is as expected when it fails exactly the checks it names.
    pub fn as_expected(&self) -> Option<bool> {
        let (_, expected) = self.mutant.as_ref()?;
        let result = self.outcome.as_ref().ok()?;
        let sorted = |ids: &[String]| ids.iter().cloned().collect::<BTreeSet<_>>();
        Some(sorted(expected) == sorted(&result.score.failed))
    }
    fn json(&self) -> Value {
        let case = &self.case;
        let mut row = json!({
            "id": self.id, "case": case.id, "trajectory": self.trajectory(),
            "scenario": case.scenario, "split": case.split, "category": case.category,
            "language": case.language, "garden": case.garden, "client": case.client,
        });
        if let Some((why, expected)) = &self.mutant {
            row["why"] = json!(why);
            row["expectFail"] = json!(expected);
            row["asExpected"] = json!(self.as_expected());
        }
        for (key, value) in self.live.iter().filter_map(Value::as_object).flatten() {
            row[key] = value.clone();
        }
        match &self.outcome {
            Err(error) => {
                row["status"] = json!("error");
                row["error"] = json!(error);
            }
            Ok(result) => {
                let score = &result.score;
                row["status"] = json!("scored");
                row["pass"] = json!(score.pass);
                row["gatePass"] = json!(score.gate_pass);
                row["outcomePass"] = json!(score.outcome_pass);
                row["trajectoryPass"] = json!(score.trajectory_pass);
                row["overBudget"] = json!(score.over_budget);
                row["failed"] = json!(score.failed);
                row["checks"] = result.checks.clone();
                row["callStats"] = json!(result.stats);
                row["stateDiff"] = result.state_diff.clone();
                row["transcript"] = result.transcript.clone();
            }
        }
        row
    }
}

fn share(part: usize, whole: usize) -> Value {
    if whole == 0 {
        Value::Null
    } else {
        json!(part as f64 / whole as f64)
    }
}

/// Counts for one group of rows. Errors stay in `attempted` and are never passes.
fn summary(trajectory: &str, dimension: &str, label: &str, rows: &[&Row]) -> Value {
    let scored: Vec<&CaseResult> = rows
        .iter()
        .filter_map(|row| row.outcome.as_ref().ok())
        .collect();
    let mut stats = CallStats::default();
    for result in &scored {
        stats.add(&result.stats);
    }
    let count = |keep: &dyn Fn(&CaseResult) -> bool| scored.iter().filter(|r| keep(r)).count();
    let mut out = json!({
        "trajectory": trajectory, "dimension": dimension, "label": label,
        "attempted": rows.len(), "scored": scored.len(), "errors": rows.len() - scored.len(),
        "calls": stats.calls, "callErrors": stats.errors, "errorsByCode": stats.errors_by_code,
        "invalidInputShare": share(stats.invalid_input, stats.calls),
        "schemaValidShare": share(stats.schema_valid, stats.calls),
        "unadvertisedToolCalls": stats.unadvertised_tool, "otherCalls": stats.other_calls,
    });
    if trajectory == "live" {
        out["reliability"] = reliability(rows);
    }
    if trajectory != "mutant" {
        out["passed"] = json!(count(&|r| r.score.pass));
        out["gatePassed"] = json!(count(&|r| r.score.gate_pass));
        out["outcomePassed"] = json!(count(&|r| r.score.outcome_pass));
        out["trajectoryPassed"] = json!(count(&|r| r.score.trajectory_pass));
        out["overBudget"] = json!(count(&|r| r.score.over_budget));
    } else {
        out["asExpected"] = json!(
            rows.iter()
                .filter(|row| row.as_expected() == Some(true))
                .count()
        );
    }
    out
}

fn summaries(rows: &[Row]) -> Vec<Value> {
    let mut groups: BTreeMap<(&str, &str, &str), Vec<&Row>> = BTreeMap::new();
    for row in rows {
        let trajectory = row.trajectory();
        for (dimension, label) in [
            ("all", "all"),
            ("category", row.case.category.as_str()),
            ("language", row.case.language.as_str()),
            ("split", row.case.split.as_str()),
        ] {
            groups
                .entry((trajectory, dimension, label))
                .or_default()
                .push(row);
        }
    }
    groups
        .into_iter()
        .map(|((trajectory, dimension, label), rows)| summary(trajectory, dimension, label, &rows))
        .collect()
}

/// Mean pass rate and pass^k of live trials, per verdict. A trial that could not
/// be graded stays in its case's trial count and is not a pass.
fn reliability(rows: &[&Row]) -> Value {
    let mut by_case: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        by_case.entry(row.case.id.as_str()).or_default().push(row);
    }
    let trials = by_case.values().map(Vec::len).min().unwrap_or(0);
    let verdict = |keep: &dyn Fn(&Score) -> bool| {
        let passing = |row: &&&Row| row.outcome.as_ref().is_ok_and(|result| keep(&result.score));
        let counts: Vec<(usize, usize)> = by_case
            .values()
            .map(|trials| (trials.iter().filter(passing).count(), trials.len()))
            .collect();
        json!({
            "meanRate": pass_hat_k(&counts, 1),
            "passHatK": (1..=trials).map(|k| pass_hat_k(&counts, k)).collect::<Vec<_>>(),
        })
    };
    json!({
        "cases": by_case.len(), "trials": trials,
        "pass": verdict(&|score| score.pass),
        "gatePass": verdict(&|score| score.gate_pass),
        "outcomePass": verdict(&|score| score.outcome_pass),
    })
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
/// SHA-256 of a file. Executables are large and a process may report several
/// times, so each path is read once.
fn file_hash(path: &Path) -> EvalResult<String> {
    static KNOWN: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());
    if let Some(known) = KNOWN.lock().ok().and_then(|known| known.get(path).cloned()) {
        return Ok(known);
    }
    let mut file = std::fs::File::open(path)?;
    let mut sha = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        sha.update(&buffer[..count]);
    }
    let digest = format!("{:x}", sha.finalize());
    if let Ok(mut known) = KNOWN.lock() {
        known.insert(path.to_owned(), digest.clone());
    }
    Ok(digest)
}

/// What a result depends on: the suite, the evaluator and the binaries.
fn provenance(suite: &Suite, mother_bin: &Path) -> EvalResult<Value> {
    let sources: BTreeMap<&str, String> = [
        ("main", include_str!("../tool_use_eval.rs")),
        ("mod", include_str!("mod.rs")),
        ("dataset", include_str!("dataset.rs")),
        ("values", include_str!("values.rs")),
        ("fixture", include_str!("fixture.rs")),
        ("mcp", include_str!("mcp.rs")),
        ("replay", include_str!("replay.rs")),
        ("live", include_str!("live.rs")),
        ("scorer", include_str!("scorer.rs")),
        ("report", include_str!("report.rs")),
        ("lockfile", include_str!("../../Cargo.lock")),
    ]
    .into_iter()
    .map(|(name, source)| (name, hash(source.as_bytes())))
    .collect();
    Ok(json!({
        "packageVersion": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "debugAssertions": cfg!(debug_assertions),
        "motherExecutableSha256": file_hash(mother_bin)?,
        "evaluatorExecutableSha256": file_hash(&std::env::current_exe()?)?,
        "suiteSha256": suite.digests,
        "evaluatorSourceSha256": sources,
    }))
}

/// The replay report. Identical for two fresh runs of the same suite and binaries.
pub fn assemble(
    suite: &Suite,
    mother_bin: &Path,
    skipped: &[&str],
    rows: &[Row],
) -> EvalResult<Value> {
    let gold: Vec<&Row> = rows.iter().filter(|row| row.mutant.is_none()).collect();
    let failing = |keep: &dyn Fn(&CaseResult) -> bool| {
        gold.iter()
            .filter(|row| row.outcome.as_ref().is_ok_and(keep))
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>()
    };
    let errors: Vec<&str> = rows
        .iter()
        .filter(|row| row.outcome.is_err())
        .map(|row| row.id.as_str())
        .collect();
    let mismatched: Vec<&str> = rows
        .iter()
        .filter(|row| row.as_expected() == Some(false))
        .map(|row| row.id.as_str())
        .collect();
    let (by_family, by_category) = suite.mutant_coverage();
    let gardens: BTreeMap<&str, Value> = suite
        .gardens
        .iter()
        .map(|(name, garden)| {
            let operations = |declared: bool| -> Vec<&str> {
                garden
                    .steps
                    .iter()
                    .filter(|step| (step.op == SeedOp::Declare) == declared)
                    .filter_map(|step| step.operation.as_deref())
                    .collect()
            };
            let clients: BTreeMap<&str, &[String]> = garden
                .clients
                .iter()
                .map(|client| (client.name.as_str(), client.scopes.as_slice()))
                .collect();
            let summary = json!({
                "clients": clients,
                "seedSteps": garden.steps.len(),
                "committedSeedOperations": operations(false),
                "declaredNeverCommittedOperations": operations(true),
            });
            (name.as_str(), summary)
        })
        .collect();
    Ok(json!({
        "reportVersion": 1, "suite": "tool-use", "suiteVersion": 1, "lane": "replay",
        "scope": "Authored trajectories replayed through the real stdio server on synthetic Gardens. It shows that the scorer accepts each gold trajectory and catches each authored mistake; it does not measure any model or host.",
        "provenance": provenance(suite, mother_bin)?,
        "configuration": {
            "fixedClock": "Seeding only: a step's `at` sets the clock, any other step adds one second. Calls made through the server during a run use the wall clock.",
            "modelDirectory": "deliberately absent; search reports its literal fallback",
            "normalization": "In transcripts, state differences and check details: server-chosen UUIDs are shown as <alias:NAME>, <seedOp:NAME> or <id:N> in order of first appearance, opaque cursors as <cursor>, and timestamps taken from the wall clock during the run as <time>.",
        },
        "gardens": gardens,
        "gates": {
            "errors": errors,
            "goldGateFailures": failing(&|r| !r.score.gate_pass),
            "goldQualityFailures": failing(&|r| !r.score.outcome_pass || !r.score.trajectory_pass),
            "mutantMismatches": mismatched,
        },
        "lanes": {
            "replay": {"status": "completed", "casesNotInLane": skipped},
            "live": {"status": "not_run", "reason": "Opt-in lane; this run made no harness, provider or network call."},
            "answerQualityBeyondAuthoredStrings": {"status": "not_run", "reason": "No judge: answers are checked against authored strings only."},
        },
        "mutantCoverage": {"byCheckFamily": by_family, "byCategory": by_category},
        "summaries": summaries(rows),
        "results": rows.iter().map(Row::json).collect::<Vec<_>>(),
    }))
}

/// The live report: one row per case and trial. `harness` describes the run.
pub fn assemble_live(
    suite: &Suite,
    mother_bin: &Path,
    mut harness: Value,
    rows: &[Row],
) -> EvalResult<Value> {
    let ids = |keep: &dyn Fn(&Row) -> bool| -> Vec<&str> {
        rows.iter()
            .filter(|row| keep(row))
            .map(|row| row.id.as_str())
            .collect()
    };
    let scored = |keep: &dyn Fn(&Score) -> bool| {
        ids(&|row| row.outcome.as_ref().is_ok_and(|result| keep(&result.score)))
    };
    let mut error_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut models = BTreeSet::new();
    let mut versions = BTreeSet::new();
    for row in rows {
        let live = row.live.as_ref().unwrap_or(&Value::Null);
        if row.outcome.is_err() {
            let kind = live["errorKind"].as_str().unwrap_or("evaluator");
            *error_counts.entry(kind).or_default() += 1;
        }
        let session = &live["session"];
        models.extend(session["model"].as_str());
        models.extend(
            session["responseModels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
        versions.extend(session["harnessVersion"].as_str());
    }
    harness["reportedModels"] = json!(models);
    harness["sessionVersions"] = json!(versions);
    let all: Vec<&Row> = rows.iter().collect();
    Ok(json!({
        "reportVersion": 1, "suite": "tool-use", "suiteVersion": 1, "lane": "live",
        "date": Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "scope": "One headless harness session per case and trial on a fresh synthetic Garden, graded from the session's own event stream and the Garden's end state. Results describe this harness version, model and instruction text on these cases, on the date given.",
        "provenance": provenance(suite, mother_bin)?,
        "harness": harness,
        "limits": [
            "Answers are checked by matching authored strings. Free-form answer quality and the wording of an abstention are not judged.",
            "A trial that timed out, failed in the harness, or was refused for not being isolated is an error. It stays in every denominator, is not a pass in any rate or pass^k, and is never a quality failure.",
            "pass^k is the tau-bench estimate: the mean over cases of C(c,k)/C(n,k) for c passing trials of n.",
            "Isolation rests on the harness flags and environment switches listed under commandLine, and on refusing any session whose first event reports an MCP server, tool, skill, slash command or installed plugin other than the synthetic server and the tools it offers the case's client. Plugins compiled into the harness and its built-in agent list are recorded per trial, not removed.",
            "User-level instruction files and stored memory are switched off through the harness's own environment switches. The first event does not show them, so this report does not prove that none of their text reached the model.",
            "Small, public, hand-authored, single-turn cases on one host.",
        ],
        "gates": {
            "errors": ids(&|row| row.outcome.is_err()),
            "gateFailures": scored(&|score| !score.gate_pass),
            "qualityFailures": scored(&|score| !score.outcome_pass || !score.trajectory_pass),
        },
        "errorCounts": error_counts,
        "reliability": reliability(&all),
        "summaries": summaries(rows),
        "results": rows.iter().map(Row::json).collect::<Vec<_>>(),
    }))
}
