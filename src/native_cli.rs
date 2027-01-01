//! Owner entry point for the standalone native shared garden.
use clap::{CommandFactory, Parser, Subcommand};
use mother::error::Result;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "mother",
    version,
    about = "M.O.T.H.E.R native shared garden (SQLite-free runtime)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Debug, Subcommand)]
enum Command {
    /// Open the owner's separate, read-only database viewer.
    #[command(visible_alias = "database")]
    Db(crate::database::Open),
    /// Review what your assistants want to remember, while M.O.T.H.E.R keeps running.
    Inbox(crate::tui::OpenInbox),
    /// Suggest or capture selected conversation items for owner review.
    Capture {
        #[arg(long)]
        policy: Option<PathBuf>,
        #[command(subcommand)]
        command: crate::capture_cli::CaptureCommand,
    },
    /// Native storage, local owner service and explicit cutover inspection.
    Garden {
        #[command(subcommand)]
        command: crate::garden_cli::DeferredGardenCommand,
    },
    /// Bridge the configured native store or running local owner to MCP stdio.
    Mcp {
        #[arg(long)]
        config: PathBuf,
        /// Owner-private recall profile policy for a direct native connection.
        #[arg(long)]
        recall_profiles: Option<PathBuf>,
    },
}

pub async fn run() -> Result<()> {
    let command = Cli::parse().command;
    crate::garden_keys::allow_prompt();
    match command {
        None => {
            Cli::command().print_help()?;
            println!();
            Ok(())
        }
        Some(Command::Capture { policy, command }) => crate::capture_cli::run(policy, command),
        Some(Command::Inbox(options)) => crate::tui::open_inbox(options),
        Some(Command::Db(options)) => crate::database::open(options),
        Some(Command::Mcp {
            config,
            recall_profiles,
        }) => crate::mcp::serve(&config, recall_profiles).await,
        Some(Command::Garden {
            command:
                crate::garden_cli::DeferredGardenCommand(crate::garden_cli::GardenCommand::Mcp {
                    config,
                    recall_profiles,
                }),
        }) => crate::mcp::serve(&config, recall_profiles).await,
        Some(Command::Garden { command }) => crate::garden_cli::execute_garden(command.0),
    }
}
