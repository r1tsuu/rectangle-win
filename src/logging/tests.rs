use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("rect-log-test-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn tail_latest_log_picks_newest_daily_file_and_slices_tail() {
    let dir = temp_test_dir("tail");
    fs::write(dir.join("rect.log.2026-12-10"), "old1\nold2\n").unwrap();
    fs::write(
        dir.join("rect.log.2026-12-12"),
        "line1\nline2\nline3\nline4\n",
    )
    .unwrap();
    fs::write(dir.join("unrelated.txt"), "ignore\n").unwrap();

    let (path, lines) = tail_latest_log(&dir, 2).unwrap().unwrap();
    assert_eq!(path.file_name().unwrap(), "rect.log.2026-12-12");
    assert_eq!(lines, vec!["line3", "line4"]);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tail_latest_log_returns_none_for_missing_or_empty_dir() {
    let dir = temp_test_dir("empty");
    assert!(tail_latest_log(&dir, 50).unwrap().is_none());
    let _ = fs::remove_dir_all(&dir);
    assert!(tail_latest_log(&dir, 50).unwrap().is_none());
}
