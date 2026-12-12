mod actions;
mod autostart;
mod daemon;
mod geometry;
mod keybindings;
mod logging;
mod win32;

use std::io;

use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{Shell, generate};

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
    /// Start the background keyboard hook and window manager daemon
    Start {
        /// Run in the foreground with logs printed to stdout and the log file
        #[arg(long)]
        foreground: bool,
        /// Internal flag used by detached and Task Scheduler launches (logs to file only)
        #[arg(long, hide = true)]
        daemon: bool,
    },
    /// Stop the running background daemon
    Stop,
    /// Restart the background daemon cleanly
    Restart,
    /// Print whether the daemon is currently running
    Status,
    /// Execute a single Rectangle window action on the active window
    Exec {
        #[arg(value_enum)]
        action: WindowAction,
    },
    /// Manage Windows Task Scheduler logon autostart
    Autostart {
        #[command(subcommand)]
        action: AutostartCommand,
    },
    /// Inspect recent daemon log lines or print the log directory path
    Logs {
        /// Number of trailing lines to print from the latest daily log
        #[arg(short = 'n', long, default_value_t = 40)]
        lines: usize,
        /// Print only the log directory path
        #[arg(long)]
        path: bool,
    },
    /// Print shell completion script (for example `rect completions powershell`)
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Diagnose daemon state, elevation, autostart, native Snap, DPI, and monitors
    Doctor,
}

#[derive(Subcommand)]
enum AutostartCommand {
    /// Register a logon task in Windows Task Scheduler
    Install {
        /// Run with highest privileges so elevated (Admin) windows can be managed
        #[arg(long)]
        elevated: bool,
    },
    /// Remove the Windows Task Scheduler logon task
    Uninstall,
    /// Print whether the logon task is installed
    Status,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Start {
            foreground: true, ..
        } => {
            let _guard = logging::init_daemon_logging(true)?;
            daemon::run_daemon()
        }
        Commands::Start { daemon: true, .. } => {
            let _guard = logging::init_daemon_logging(false)?;
            daemon::run_daemon()
        }
        Commands::Start { .. } => {
            logging::init_cli_logging();
            daemon::start_detached()
        }
        Commands::Stop => {
            logging::init_cli_logging();
            daemon::stop_daemon()
        }
        Commands::Restart => {
            logging::init_cli_logging();
            daemon::restart_daemon()
        }
        Commands::Status => {
            logging::init_cli_logging();
            daemon::print_status();
            Ok(())
        }
        Commands::Exec { action } => {
            logging::init_cli_logging();
            daemon::exec_action(action)
        }
        Commands::Autostart { action } => {
            logging::init_cli_logging();
            match action {
                AutostartCommand::Install { elevated } => autostart::install(elevated),
                AutostartCommand::Uninstall => autostart::uninstall(),
                AutostartCommand::Status => {
                    autostart::print_status();
                    Ok(())
                }
            }
        }
        Commands::Logs { lines, path } => {
            let dir = logging::log_dir()?;
            if path {
                println!("{}", dir.display());
                return Ok(());
            }
            match logging::tail_latest_log(&dir, lines)? {
                Some((file, tail)) => {
                    println!("==> {} <==", file.display());
                    for line in tail {
                        println!("{line}");
                    }
                }
                None => {
                    println!("no log files found in {}", dir.display());
                }
            }
            Ok(())
        }
        Commands::Completions { shell } => {
            let mut cmd = Cli::command();
            generate(shell, &mut cmd, "rect", &mut io::stdout());
            Ok(())
        }
        Commands::Doctor => {
            logging::init_cli_logging();
            daemon::run_doctor();
            Ok(())
        }
    }
}
