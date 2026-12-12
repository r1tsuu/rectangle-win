use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::win32::system::is_process_elevated;

#[cfg(test)]
mod tests;

pub(crate) const TASK_NAME: &str = "RectangleWin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutostartStatus {
    NotInstalled,
    Installed { elevated: bool },
}

/// Registers a Windows Task Scheduler logon task running `rect start --foreground`
/// cleanly on both AC and battery power with no 72-hour timeout.
pub(crate) fn install(elevated: bool) -> Result<()> {
    if elevated && !is_process_elevated() {
        bail!(
            "installing an elevated autostart task requires an Administrator shell; \
             re-run from an elevated PowerShell or omit `--elevated`"
        );
    }

    let exe = std::env::current_exe().context("failed to locate current executable")?;
    let xml = build_task_xml(&exe, elevated);

    let xml_path = std::env::temp_dir().join(format!("rect-task-{}.xml", std::process::id()));
    fs::write(&xml_path, xml.as_bytes())
        .with_context(|| format!("failed to write temporary task XML {}", xml_path.display()))?;

    let output = Command::new("schtasks")
        .args(["/Create", "/TN", TASK_NAME, "/XML"])
        .arg(&xml_path)
        .arg("/F")
        .output()
        .context("failed to invoke schtasks.exe")?;

    let _ = fs::remove_file(&xml_path);

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "schtasks /Create failed ({}): {} {}",
            output.status,
            stdout.trim(),
            stderr.trim()
        );
    }

    let level = if elevated { "elevated" } else { "standard" };
    println!(
        "autostart task `{TASK_NAME}` installed ({level}) -> {}",
        exe.display()
    );
    Ok(())
}

/// Removes the Windows Task Scheduler logon task if present.
pub(crate) fn uninstall() -> Result<()> {
    if query_status() == AutostartStatus::NotInstalled {
        println!("autostart task `{TASK_NAME}` is not installed");
        return Ok(());
    }

    let output = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .context("failed to invoke schtasks.exe")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "schtasks /Delete failed ({}): {} {}",
            output.status,
            stdout.trim(),
            stderr.trim()
        );
    }

    println!("autostart task `{TASK_NAME}` removed");
    Ok(())
}

/// Queries Windows Task Scheduler for the `RectangleWin` logon task.
pub(crate) fn query_status() -> AutostartStatus {
    let Ok(output) = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/XML"])
        .output()
    else {
        return AutostartStatus::NotInstalled;
    };

    if !output.status.success() {
        return AutostartStatus::NotInstalled;
    }

    let xml = String::from_utf8_lossy(&output.stdout);
    let elevated = xml.contains("<RunLevel>HighestAvailable</RunLevel>");
    AutostartStatus::Installed { elevated }
}

pub(crate) fn print_status() {
    match query_status() {
        AutostartStatus::NotInstalled => println!("not installed"),
        AutostartStatus::Installed { elevated: true } => println!("installed (elevated)"),
        AutostartStatus::Installed { elevated: false } => println!("installed (standard)"),
    }
}

/// Builds a Task Scheduler 1.2 XML definition for starting `rect` at user logon.
pub(crate) fn build_task_xml(exe_path: &Path, elevated: bool) -> String {
    let run_level = if elevated {
        "HighestAvailable"
    } else {
        "LeastPrivilege"
    };
    let escaped_exe = escape_xml(&exe_path.display().to_string());

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Rectangle window manager daemon for Windows (rect)</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>{run_level}</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Hidden>true</Hidden>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{escaped_exe}</Command>
      <Arguments>start --daemon</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}
