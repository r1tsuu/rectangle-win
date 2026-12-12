use std::path::Path;

use super::*;

#[test]
fn task_xml_uses_least_privilege_by_default_and_allows_battery() {
    let xml = build_task_xml(Path::new(r"C:\Users\dev\bin\rect.exe"), false);
    assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
    assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
    assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    assert!(xml.contains(r"<Command>C:\Users\dev\bin\rect.exe</Command>"));
    assert!(xml.contains("<Arguments>start --daemon</Arguments>"));
}

#[test]
fn task_xml_sets_highest_available_and_escapes_special_chars() {
    let xml = build_task_xml(Path::new(r"C:\Tools & Utils\rect's.exe"), true);
    assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(xml.contains(r"<Command>C:\Tools &amp; Utils\rect&apos;s.exe</Command>"));
}
