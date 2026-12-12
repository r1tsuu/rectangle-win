use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[cfg(test)]
mod tests;

const LOG_FILE_PREFIX: &str = "rect.log";

/// Resolves `%LOCALAPPDATA%\rect\data\logs` (or platform equivalent) for rotating daemon logs.
pub(crate) fn log_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("", "", "rect")
        .context("could not resolve local application data directory")?;
    Ok(dirs.data_local_dir().join("logs"))
}

/// Initializes tracing for the daemon (`to_stdout` enables terminal output alongside
/// the daily rotating log file in `%LOCALAPPDATA%\rect\data\logs`).
pub(crate) fn init_daemon_logging(to_stdout: bool) -> Result<WorkerGuard> {
    let dir = log_dir()?;
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create log directory {}", dir.display()))?;

    let file_appender = tracing_appender::rolling::daily(&dir, LOG_FILE_PREFIX);
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(non_blocking);

    if to_stdout {
        tracing_subscriber::registry()
            .with(filter)
            .with(file_layer)
            .with(tracing_subscriber::fmt::layer())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(filter)
            .with(file_layer)
            .init();
    }

    Ok(guard)
}

/// Initializes lightweight terminal logging for one-shot CLI subcommands.
pub(crate) fn init_cli_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// Finds the newest daily log file in `dir` and returns its last `max_lines` lines.
pub(crate) fn tail_latest_log(
    dir: &Path,
    max_lines: usize,
) -> Result<Option<(PathBuf, Vec<String>)>> {
    let Some(path) = latest_log_file(dir)? else {
        return Ok(None);
    };
    let contents = fs::read_to_string(&path)
        .with_context(|| format!("failed to read log file {}", path.display()))?;
    let all_lines: Vec<&str> = contents.lines().collect();
    let start = all_lines.len().saturating_sub(max_lines);
    let tail = all_lines[start..].iter().map(|s| (*s).to_owned()).collect();
    Ok(Some((path, tail)))
}

fn latest_log_file(dir: &Path) -> Result<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir)
        .with_context(|| format!("failed to read log directory {}", dir.display()))?
    {
        let path = entry?.path();
        let is_rect_log = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.starts_with(LOG_FILE_PREFIX));
        if path.is_file() && is_rect_log {
            candidates.push(path);
        }
    }

    // Daily filenames (`rect.log.YYYY-MM-DD`) sort chronologically by name.
    candidates.sort();
    Ok(candidates.pop())
}
