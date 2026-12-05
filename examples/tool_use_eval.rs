//! Offline tool-use evaluation on synthetic Gardens. The replay lane starts only the
//! local `mother` binary; it makes no harness, provider or network call.
#[path = "tool_use_eval/mod.rs"]
mod evaluation;
use clap::{Parser, Subcommand};
use std::{io::Write, path::PathBuf, process::ExitCode, time::Duration};

#[derive(Parser)]
#[command(about = "Grade recorded tool-call trajectories against the Garden's end state")]
struct Options {
    #[command(subcommand)]
    lane: Option<Lane>,
    /// Directory holding gardens.json, cases.json and trajectories.json.
    #[arg(long, global = true)]
    suite: Option<PathBuf>,
    /// New report file (never overwrites). Omit to print JSON to stdout.
    #[arg(long, global = true)]
    output: Option<PathBuf>,
    /// Also fail on quality misses; gate, fixture and evaluator failures always fail.
    #[arg(long, global = true)]
    require_quality: bool,
    /// The `mother` binary to start. Defaults to the one beside this example's target directory.
    #[arg(long, global = true)]
    mother_bin: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Lane {
    /// Replay the authored gold and mutant trajectories over stdio (the default).
    Replay,
    /// Run a real harness on each live case. Starts the harness, which calls its
    /// model provider with the suite's synthetic content. Never runs by default.
    Live {
        /// The harness to drive; `claude-code` is the only one.
        #[arg(long)]
        harness: String,
        /// The harness executable, if it is not `claude` on PATH.
        #[arg(long, default_value = "claude")]
        harness_bin: PathBuf,
        #[arg(long)]
        model: String,
        /// Sessions per case.
        #[arg(long)]
        trials: usize,
        /// Comma-separated case IDs; all live cases when omitted.
        #[arg(long, value_delimiter = ',')]
        cases: Vec<String>,
        #[arg(long, default_value_t = 1)]
        concurrency: usize,
        /// Limit for one session.
        #[arg(long, default_value_t = 180)]
        timeout_secs: u64,
        /// Session instructions appended to the system prompt. Defaults to adapters/session.md.
        #[arg(long)]
        instructions: Option<PathBuf>,
        /// Debugging: a new directory for each trial's raw event stream.
        #[arg(long)]
        stream_dir: Option<PathBuf>,
    },
}

/// `target/<profile>/examples/tool_use_eval` sits one directory below `mother`.
fn default_mother_bin() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let example = std::env::current_exe()?;
    let profile = example
        .parent()
        .and_then(|examples| examples.parent())
        .ok_or("cannot locate the target directory of this example")?;
    Ok(profile.join(format!("mother{}", std::env::consts::EXE_SUFFIX)))
}

fn main() -> ExitCode {
    let options = Options::parse();
    let result = (|| -> Result<u8, Box<dyn std::error::Error>> {
        let lane = options.lane.unwrap_or(Lane::Replay);
        if matches!(lane, Lane::Live { .. }) && options.output.is_none() {
            return Err("the live lane needs --output <new file>".into());
        }
        // Refuse an existing report before the run rather than after it.
        if let Some(path) = options.output.as_deref().filter(|path| path.exists()) {
            return Err(format!(
                "the report {} already exists; reports are never overwritten",
                path.display()
            )
            .into());
        }
        let suite_dir = options.suite.unwrap_or_else(evaluation::suite_dir);
        let suite = evaluation::dataset::Suite::load_dir(&suite_dir)?;
        let mother_bin = match options.mother_bin {
            Some(path) => path,
            None => default_mother_bin()?,
        };
        let report = match lane {
            Lane::Replay => evaluation::run_replay(&suite, &mother_bin)?,
            Lane::Live {
                harness,
                harness_bin,
                model,
                trials,
                cases,
                concurrency,
                timeout_secs,
                instructions,
                stream_dir,
            } => {
                let live = evaluation::live::LiveOptions {
                    harness,
                    harness_bin,
                    model,
                    trials,
                    cases,
                    concurrency,
                    timeout: Duration::from_secs(timeout_secs),
                    instructions: instructions.unwrap_or_else(|| {
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("adapters/session.md")
                    }),
                    stream_dir,
                };
                evaluation::live::run_live(&suite, &mother_bin, &live)?
            }
        };
        if let Some(path) = &options.output {
            evaluation::write_new(path, &report)?;
        } else {
            let mut out = std::io::stdout().lock();
            serde_json::to_writer_pretty(&mut out, &report)?;
            out.write_all(b"\n")?;
        }
        Ok(evaluation::exit_code(&report, options.require_quality))
    })();
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("Tool-use evaluation failed: {error}");
            ExitCode::from(2)
        }
    }
}
