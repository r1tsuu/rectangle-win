use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

use crate::win32::system::is_process_elevated;

#[cfg(test)]
mod tests;

pub(crate) const TASK_NAME: &str = "RectangleWin";

const RUN_SUBKEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE_NAME: PCWSTR = w!("RectangleWin");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutostartStatus {
    NotInstalled,
    Installed { elevated: bool },
}

/// Installs logon autostart.
///
/// - Standard (non-elevated): writes `HKCU\...\Run\RectangleWin` directly via Win32
///   registry APIs (no Admin privileges and no `schtasks` subprocess needed).
/// - Elevated (`--elevated`): registers a Task Scheduler logon task with
///   `HighestAvailable` (requires an Administrator shell).
pub(crate) fn install(elevated: bool) -> Result<()> {
    let exe = std::env::current_exe().context("failed to locate current executable")?;

    if !elevated {
        let cmd = format_run_command(&exe);
        set_hkcu_run_value(&cmd)?;
        println!(
            "autostart installed (standard, HKCU Run) -> {}",
            exe.display()
        );
        return Ok(());
    }

    if !is_process_elevated() {
        bail!(
            "installing an elevated autostart task requires an Administrator shell; \
             re-run from an elevated PowerShell or omit `--elevated`"
        );
    }

    // Remove standard Run entry so logon does not spawn two instances.
    let _ = delete_hkcu_run_value();

    let xml = build_task_xml(&exe, true);
    let xml_bytes = encode_utf16le_bom(&xml);

    let xml_path = std::env::temp_dir().join(format!("rect-task-{}.xml", std::process::id()));
    fs::write(&xml_path, xml_bytes)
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

    println!(
        "autostart task `{TASK_NAME}` installed (elevated) -> {}",
        exe.display()
    );
    Ok(())
}

/// Removes both the `HKCU\...\Run` entry and (if present) the Task Scheduler logon task.
pub(crate) fn uninstall() -> Result<()> {
    let mut removed_any = delete_hkcu_run_value()?;

    if query_schtasks_elevated().is_some() {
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
        removed_any = true;
    }

    if removed_any {
        println!("autostart removed");
    } else {
        println!("autostart is not installed");
    }
    Ok(())
}

/// Reports whether logon autostart is configured via Task Scheduler or `HKCU\...\Run`.
pub(crate) fn query_status() -> AutostartStatus {
    if let Some(elevated) = query_schtasks_elevated() {
        return AutostartStatus::Installed { elevated };
    }
    if has_hkcu_run_value() {
        return AutostartStatus::Installed { elevated: false };
    }
    AutostartStatus::NotInstalled
}

pub(crate) fn print_status() {
    match query_status() {
        AutostartStatus::NotInstalled => println!("not installed"),
        AutostartStatus::Installed { elevated: true } => println!("installed (elevated)"),
        AutostartStatus::Installed { elevated: false } => println!("installed (standard)"),
    }
}

pub(crate) fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\" start --daemon", exe_path.display())
}

fn query_schtasks_elevated() -> Option<bool> {
    let output = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/XML"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let xml = String::from_utf8_lossy(&output.stdout);
    Some(xml.contains("<RunLevel>HighestAvailable</RunLevel>"))
}

fn set_hkcu_run_value(command: &str) -> Result<()> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &raw mut key,
            None,
        )
        .ok()
        .context("failed to open HKCU Run registry key")?;
    }

    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
    let write_res = unsafe { RegSetValueExW(key, RUN_VALUE_NAME, None, REG_SZ, Some(&bytes)).ok() };
    unsafe {
        let _ = RegCloseKey(key);
    }
    write_res.context("failed to write HKCU Run value")
}

fn delete_hkcu_run_value() -> Result<bool> {
    let mut key = HKEY::default();
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            None,
            KEY_SET_VALUE,
            &raw mut key,
        )
    };
    if open == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    open.ok().context("failed to open HKCU Run registry key")?;

    let delete = unsafe { RegDeleteValueW(key, RUN_VALUE_NAME) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if delete == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    delete.ok().context("failed to remove HKCU Run value")?;
    Ok(true)
}

fn has_hkcu_run_value() -> bool {
    let mut key = HKEY::default();
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            None,
            KEY_QUERY_VALUE,
            &raw mut key,
        )
    };
    if open.is_err() {
        return false;
    }

    let query = unsafe { RegQueryValueExW(key, RUN_VALUE_NAME, None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    query.is_ok()
}

/// Builds a Task Scheduler 1.2 XML definition for starting `rect` at user logon.
///
/// Windows `schtasks /Create /XML` requires `encoding="UTF-16"` written as UTF-16LE
/// with a BOM (`encode_utf16le_bom`).
pub(crate) fn build_task_xml(exe_path: &Path, elevated: bool) -> String {
    let run_level = if elevated {
        "HighestAvailable"
    } else {
        "LeastPrivilege"
    };
    let escaped_exe = escape_xml(&exe_path.display().to_string());

    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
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

/// Encodes text as UTF-16LE with a leading BOM (`0xFF 0xFE`) for `schtasks /XML`.
pub(crate) fn encode_utf16le_bom(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + text.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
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
