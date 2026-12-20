//! Twice-daily scans through a per-user launchd agent.
//!
//! launchd runs the job even when the app is closed, and a run missed while
//! the Mac was asleep fires once it wakes up.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

pub const LABEL: &str = "local.diskusage.scan";
pub const DEFAULT_HOURS: [u32; 2] = [9, 21];

fn home() -> PathBuf {
    crate::home_dir()
}

pub fn plist_path() -> PathBuf {
    home()
        .join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

pub fn log_path() -> PathBuf {
    home().join("Library/Logs/disk-usage-scan.log")
}

unsafe extern "C" {
    fn getuid() -> u32;
}

fn domain() -> String {
    format!("gui/{}", unsafe { getuid() })
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn render_plist(cli: &Path, root: &Path, hours: &[u32]) -> String {
    let intervals: String = hours
        .iter()
        .map(|h| format!("    <dict><key>Hour</key><integer>{h}</integer><key>Minute</key><integer>0</integer></dict>\n"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{cli}</string>
    <string>scan</string>
    <string>--quiet</string>
    <string>--trigger</string>
    <string>schedule</string>
    <string>--root</string>
    <string>{root}</string>
  </array>
  <key>StartCalendarInterval</key>
  <array>
{intervals}  </array>
  <key>ProcessType</key><string>Background</string>
  <key>LowPriorityIO</key><true/>
  <key>Nice</key><integer>10</integer>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
        cli = xml_escape(&cli.to_string_lossy()),
        root = xml_escape(&root.to_string_lossy()),
        log = xml_escape(&log_path().to_string_lossy()),
    )
}

/// Write the agent and (re)load it. `cli` is the `diskusage` binary to run.
pub fn install(cli: &Path, root: &Path, hours: &[u32]) -> Result<()> {
    if !cli.is_file() {
        bail!("không tìm thấy {}", cli.display());
    }
    let path = plist_path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, render_plist(cli, root, hours))
        .with_context(|| format!("ghi {}", path.display()))?;
    // Unload any previous version first; failing here just means it wasn't loaded.
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("{}/{LABEL}", domain())])
        .output();
    let out = Command::new("launchctl")
        .args(["bootstrap", &domain()])
        .arg(&path)
        .output()?;
    if !out.status.success() {
        bail!(
            "launchctl bootstrap: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("{}/{LABEL}", domain())])
        .output();
    let path = plist_path();
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

/// Hours of the installed schedule, or `None` when not installed.
pub fn installed_hours() -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(plist_path()).ok()?;
    let mut hours = Vec::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("<key>Hour</key><integer>") {
        rest = &rest[i + "<key>Hour</key><integer>".len()..];
        if let Some(end) = rest.find('<') {
            if let Ok(h) = rest[..end].parse() {
                hours.push(h);
            }
        }
    }
    Some(hours)
}

/// Whether launchd currently has the job loaded.
pub fn is_loaded() -> bool {
    Command::new("launchctl")
        .args(["print", &format!("{}/{LABEL}", domain())])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    #[test]
    fn plist_lists_each_hour() {
        let p = super::render_plist("/a b/diskusage".as_ref(), "/Users/x".as_ref(), &[9, 21]);
        assert!(p.contains("<string>/a b/diskusage</string>"));
        assert_eq!(p.matches("<key>Hour</key>").count(), 2);
        assert!(p.contains("<integer>21</integer>"));
    }
}
