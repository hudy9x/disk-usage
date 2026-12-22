pub mod cleanup;
pub mod history;
pub mod permission;
pub mod scan;
pub mod schedule;
pub mod store;
pub mod tree;
pub mod volume;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};

pub use history::{Baseline, DirDelta, HistoryPoint};
pub use scan::Progress;
pub use store::{SnapshotInfo, Store};
pub use tree::{Node, NodeKind};

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Scan `root`, save the snapshot to the default store, and return it with the
/// full in-memory tree. Shared by the CLI (scheduled runs) and the app.
pub fn scan_and_save(
    root: &Path,
    trigger: &str,
    progress: &Progress,
) -> Result<(SnapshotInfo, Node)> {
    let started_at = now();
    let tree = scan::scan(root, progress)?;
    if progress.cancel.load(Relaxed) {
        bail!("scan cancelled");
    }
    let info = SnapshotInfo {
        id: 0,
        root: tree.name.clone(),
        started_at,
        finished_at: now(),
        total_bytes: tree.size,
        file_count: tree.files,
        error_count: progress.errors.load(Relaxed),
        trigger: trigger.to_string(),
    };
    let info = Store::open_default()?.save(info, &tree)?;
    Ok((info, tree))
}

/// Decimal units, matching what macOS shows (1 GB = 10^9 bytes).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1000.0 && unit < UNITS.len() - 1 {
        v /= 1000.0;
        unit += 1;
    }
    let s = if v >= 100.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    };
    format!("{s} {}", UNITS[unit])
}

/// Signed size, "+1.20 GB" / "−300.0 MB".
pub fn format_delta(delta: i64) -> String {
    let sign = if delta < 0 { "−" } else { "+" };
    format!("{sign}{}", format_bytes(delta.unsigned_abs()))
}

/// Short local time for chart labels, "19/12 08:30".
pub fn format_time_short(unix: i64) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|t| t.format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

/// Local time, "2026-12-19 08:30".
pub fn format_time(unix: i64) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// How long ago `unix` was, relative to `now`: "vừa xong", "2 phút trước",
/// "1 giờ trước", "2 ngày trước".
pub fn format_ago(unix: i64, now: i64) -> String {
    let secs = (now - unix).max(0);
    match secs {
        0..60 => "vừa xong".into(),
        60..3_600 => format!("{} phút trước", secs / 60),
        3_600..86_400 => format!("{} giờ trước", secs / 3_600),
        _ => format!("{} ngày trước", secs / 86_400),
    }
}

/// Compact duration: "45s", "1m16s", "1h02m".
pub fn format_duration(secs: i64) -> String {
    let secs = secs.max(0);
    match secs {
        0..60 => format!("{secs}s"),
        60..3_600 => format!("{}m{:02}s", secs / 60, secs % 60),
        _ => format!("{}h{:02}m", secs / 3_600, secs % 3_600 / 60),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations() {
        assert_eq!(super::format_duration(45), "45s");
        assert_eq!(super::format_duration(76), "1m16s");
        assert_eq!(super::format_duration(1375), "22m55s");
        assert_eq!(super::format_duration(3_720), "1h02m");
    }

    #[test]
    fn ago() {
        let now = 1_000_000;
        assert_eq!(super::format_ago(now - 30, now), "vừa xong");
        assert_eq!(super::format_ago(now - 120, now), "2 phút trước");
        assert_eq!(super::format_ago(now - 1_200, now), "20 phút trước");
        assert_eq!(super::format_ago(now - 3_700, now), "1 giờ trước");
        assert_eq!(super::format_ago(now - 2 * 86_400 - 5, now), "2 ngày trước");
    }
    #[test]
    fn bytes() {
        assert_eq!(super::format_bytes(512), "512 bytes");
        assert_eq!(super::format_bytes(73_420_000_000), "73.42 GB");
        assert_eq!(super::format_bytes(236_900_000_000), "236.9 GB");
    }
}
