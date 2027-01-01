#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::disallowed_methods
    )
)]

mod capture_cli;
#[path = "native_cli.rs"]
mod cli;
mod comparison_tui;
mod connection_check;
mod cutover_cli;
mod database;
mod explorer;
mod garden_cli;
mod garden_keys;
mod garden_open;
mod loopback;
mod mcp;
mod media_cli;
mod relationships;
mod tending;
mod timeline;
mod tui;

/// Clap's generated parser for the full command tree needs more than the 1 MiB Windows
/// main-thread stack in unoptimized builds, so the CLI runs on a thread with an explicit
/// stack.
const CLI_STACK_BYTES: usize = 8 * 1024 * 1024;
/// Async workers only move messages; blocking work has its own threads. Every harness keeps
/// its own bridge process, so one worker per processor core would add up.
const ASYNC_WORKERS: usize = 2;

fn main() {
    #[cfg(windows)]
    if mother_supervisor::identify_component("mother.exe", Some(env!("MOTHER_BUILD_REVISION"))) {
        return;
    }
    let worker = std::thread::Builder::new()
        .name("mother-cli".into())
        .stack_size(CLI_STACK_BYTES)
        .spawn(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(ASYNC_WORKERS)
                .enable_all()
                .build()?;
            runtime.block_on(cli::run())
        });
    let outcome = match worker {
        Ok(worker) => worker.join(),
        Err(error) => {
            eprintln!("Could not start the command thread: {error}");
            std::process::exit(1);
        }
    };
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
