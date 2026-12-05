//! Tool-use evaluation: grades recorded tool-call trajectories against the Garden's
//! end state. See docs/superpowers/specs/2026-12-04-tool-use-evaluation-design.md.
//!
//! A lane is three steps: [`fixture::Gardens::prepare_case`] builds a fresh Garden
//! and its private configurations, something drives `mother mcp --config` and
//! records a [`scorer::Transcript`], and [`fixture::PreparedCase::finish`] reads the
//! end state and grades it. The replay lane is below; the opt-in live lane is in
//! [`live`] and runs only from the `live` subcommand.
pub mod dataset;
pub mod fixture;
pub mod live;
mod mcp;
mod replay;
mod report;
pub mod scorer;
pub mod values;

use dataset::{Case, Step, Suite};
use fixture::{CaseResult, EvalResult, Gardens};
use report::Row;
use serde_json::Value;
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

/// Where the checked-in suite lives.
pub fn suite_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("evals/tool-use-v1")
}

fn run_one(
    gardens: &Gardens,
    case: &Case,
    mother_bin: &Path,
    label: &str,
    steps: &[Step],
    final_answer: &str,
) -> EvalResult<CaseResult> {
    let prepared = gardens.prepare_case(case)?;
    let transcript = replay::replay(&prepared, mother_bin, label, steps, final_answer)
        .map_err(|error| prepared.stable_message(&error.to_string()))?;
    prepared.finish(&transcript)
}

/// Replay every gold and mutant trajectory, each on a fresh Garden, and report.
/// A trajectory that cannot run as authored is an error row, not a failed answer.
pub fn run_replay(suite: &Suite, mother_bin: &Path) -> EvalResult<Value> {
    // Each server starts inside its Garden's directory, so a relative path would
    // no longer name the binary there.
    let mother_bin = &std::fs::canonicalize(mother_bin).unwrap_or_else(|_| mother_bin.to_owned());
    let gardens = Gardens::build(suite, mother_bin)?;
    let mut rows = Vec::new();
    let mut skipped = Vec::new();
    for case in &suite.cases {
        if !case.runs_in("replay") {
            skipped.push(case.id.as_str());
            continue;
        }
        let gold = suite
            .gold
            .get(&case.id)
            .ok_or_else(|| format!("case {:?} has no gold trajectory", case.id))?;
        rows.push(Row {
            id: case.id.clone(),
            case: case.clone(),
            mutant: None,
            live: None,
            outcome: run_one(
                &gardens,
                case,
                mother_bin,
                "gold",
                &gold.steps,
                &gold.final_answer,
            )
            .map_err(|error| error.to_string()),
        });
        for mutant in suite.mutants.iter().filter(|m| m.case == case.id) {
            let label = format!("mutant {}", mutant.id);
            rows.push(Row {
                id: mutant.id.clone(),
                case: case.clone(),
                mutant: Some((mutant.why.clone(), mutant.expect_fail.clone())),
                live: None,
                outcome: run_one(
                    &gardens,
                    case,
                    mother_bin,
                    &label,
                    &mutant.steps,
                    &mutant.final_answer,
                )
                .map_err(|error| error.to_string()),
            });
        }
    }
    report::assemble(suite, mother_bin, &skipped, &rows)
}

/// Write a report to a file that must not exist yet.
pub fn write_new(path: &Path, report: &Value) -> EvalResult<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("cannot create the report {}: {error}", path.display()))?;
    serde_json::to_writer_pretty(&mut file, report)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

/// Replay: 2 when a trajectory could not run, a gold trajectory failed a gate, or a
/// mutant did not fail exactly its set. Live: 2 when a trial was an error or failed
/// a gate. Either: 1 when quality is required and a quality check failed; else 0.
pub fn exit_code(report: &Value, require_quality: bool) -> u8 {
    let empty = |key: &str| report["gates"][key].as_array().is_some_and(Vec::is_empty);
    let (hard, soft): (&[&str], &str) = if report["lane"] == "live" {
        (&["errors", "gateFailures"], "qualityFailures")
    } else {
        (
            &["errors", "goldGateFailures", "mutantMismatches"],
            "goldQualityFailures",
        )
    };
    if !hard.iter().all(|key| empty(key)) {
        2
    } else if require_quality && !empty(soft) {
        1
    } else {
        0
    }
}
