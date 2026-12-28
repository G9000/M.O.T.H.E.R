//! Offline synthetic evaluation. No live database/credential paths or provider calls.
#[path = "memory_eval/mod.rs"]
mod evaluation;
use clap::Parser;
use mother::garden::v1_search::LocalModel;
use std::{io::Write, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(about = "Evaluate Mother capture and retrieval on isolated synthetic examples")]
struct Options {
    /// New report file (never overwrites). Omit to print JSON to stdout.
    #[arg(long)]
    output: Option<PathBuf>,
    /// Also fail on quality misses; hard/safety/evaluator failures always fail.
    #[arg(long)]
    require_quality: bool,
    /// Compare against a matching report and fail on any per-case regression.
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// Also time literal and hybrid (no model) search at these record counts, e.g. 1000,10000.
    #[arg(long, value_delimiter = ',')]
    scale: Vec<usize>,
    /// Run only these splits, e.g. dev,seen (the default). A holdout runs only when named.
    #[arg(long, value_delimiter = ',')]
    splits: Vec<String>,
    /// Instead of scoring, follow dev search results through ranks 5, 20 and 50.
    #[arg(long, conflicts_with_all = ["require_quality", "baseline", "scale"])]
    candidate_depth: bool,
    /// Use the pinned multilingual E5 assets in MOTHER_EVAL_MODEL_DIR. Requires --splits dev or dev,seen.
    #[arg(long, requires = "splits", conflicts_with = "scale")]
    e5: bool,
    /// Check hybrid leads using the pinned offline models in MOTHER_EVAL_READER_DIR.
    #[arg(long,requires="splits",conflicts_with_all=["scale","candidate_depth"])]
    reader: bool,
    /// Verify ranked leads with the single pinned model in MOTHER_EVAL_COMPACT_READER_DIR.
    #[arg(long,requires="splits",conflicts_with_all=["reader","scale","candidate_depth"])]
    compact_reader: bool,
    /// Verify ordinary accepted citations without changing the ranked results.
    #[arg(long, requires="splits", conflicts_with_all=["reader","compact_reader","scale","candidate_depth"])]
    audit_citations: bool,
}
fn main() -> ExitCode {
    let options = Options::parse();
    let result = (|| -> Result<u8, Box<dyn std::error::Error>> {
        // Only the binary reads the environment, so `cargo test` never loads a model.
        let model_dir = std::env::var_os("MOTHER_EVAL_MODEL_DIR").map(PathBuf::from);
        let model = if options.e5 {
            if model_dir.is_none() {
                return Err("--e5 requires MOTHER_EVAL_MODEL_DIR".into());
            }
            LocalModel::MultilingualE5
        } else {
            LocalModel::MiniLm
        };
        let assets = model_dir.as_deref().map(|dir| (dir, model));
        let mut report = if options.candidate_depth {
            evaluation::depth::run(assets, &options.splits)?
        } else if options.splits.is_empty() {
            match model_dir.as_deref() {
                Some(dir) => evaluation::run_with(Some(dir))?,
                None => evaluation::run()?,
            }
        } else {
            let splits: Vec<&str> = options.splits.iter().map(String::as_str).collect();
            if options.audit_citations {
                evaluation::run_with_evidence(assets, &splits, Some(evaluation::Evidence::Audit))?
            } else if options.compact_reader {
                let root = std::env::var_os("MOTHER_EVAL_COMPACT_READER_DIR")
                    .ok_or("--compact-reader requires MOTHER_EVAL_COMPACT_READER_DIR")?;
                evaluation::run_with_evidence(
                    assets,
                    &splits,
                    Some(evaluation::Evidence::Compact(std::path::Path::new(&root))),
                )?
            } else if options.reader {
                let root = std::env::var_os("MOTHER_EVAL_READER_DIR")
                    .ok_or("--reader requires MOTHER_EVAL_READER_DIR")?;
                evaluation::run_with_evidence(
                    assets,
                    &splits,
                    Some(evaluation::Evidence::Extractive(std::path::Path::new(
                        &root,
                    ))),
                )?
            } else {
                evaluation::run_profile(assets, &splits)?
            }
        };
        if let Some(path) = &options.baseline {
            let baseline = serde_json::from_reader(std::fs::File::open(path)?)?;
            evaluation::compare::against(&mut report, &baseline)?;
        }
        if !options.scale.is_empty() {
            report["scale"] = options
                .scale
                .iter()
                .map(|records| evaluation::scale::measure(*records))
                .collect::<Result<Vec<_>, _>>()?
                .concat()
                .into();
        }
        if let Some(path) = &options.output {
            evaluation::write_new(path, &report)?;
        } else {
            let mut out = std::io::stdout().lock();
            serde_json::to_writer_pretty(&mut out, &report)?;
            out.write_all(b"\n")?;
        }
        if options.candidate_depth {
            return Ok(if report["errors"] == 0 { 0 } else { 2 });
        }
        Ok(evaluation::exit_code(&report, options.require_quality))
    })();
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("Memory evaluation failed: {error}");
            ExitCode::from(2)
        }
    }
}
