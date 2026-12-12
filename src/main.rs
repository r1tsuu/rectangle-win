mod actions;
mod daemon;
mod geometry;
mod keybindings;
mod win32;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use crate::actions::WindowAction;

#[derive(Parser)]
#[command(
    name = "rect",
    version,
    about = "Headless Rectangle window manager for Windows (US Ctrl+Alt defaults + Windows Snap suppression)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the background keyboard hook & window manager daemon
    Start {
        /// Run in the foreground with logs printed to stdout
        #[arg(long)]
        foreground: bool,
    },
    /// Stop the running background daemon
    Stop,
    /// Print whether the daemon is currently running
    Status,
    /// Execute a single Rectangle window action on the active window
    Exec {
        #[arg(value_enum)]
        action: WindowAction,
    },
    /// Diagnose DPI awareness, monitors, and daemon state
    Doctor,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Start { foreground: true } => daemon::run_foreground(),
        Commands::Start { foreground: false } => daemon::start_detached(),
        Commands::Stop => daemon::stop_daemon(),
        Commands::Status => {
            daemon::print_status();
            Ok(())
        }
        Commands::Exec { action } => daemon::exec_action(action),
        Commands::Doctor => {
            daemon::run_doctor();
            Ok(())
        }
    }
}
