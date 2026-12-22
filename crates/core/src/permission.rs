//! Full Disk Access detection.
//!
//! Without it, macOS asks "would like to access data from other apps" and only
//! remembers the answer while that process runs, so every scan asks again.
//! Full Disk Access is the one grant that persists. It is given to the app
//! bundle and also covers the bundled CLI that launchd runs.

use std::fs::File;
use std::io;

/// Readable by every user, but only with Full Disk Access. Trying to open it
/// never shows a prompt.
const PROBE: &str = "/Library/Application Support/com.apple.TCC/TCC.db";

/// Deep link to System Settings › Privacy & Security › Full Disk Access.
pub const SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Whether this process has Full Disk Access.
pub fn has_full_disk_access() -> bool {
    granted(File::open(PROBE).map(drop))
}

/// Only a refusal means "missing": any other failure says nothing about the
/// permission, and must not nag the user forever.
fn granted(probe: io::Result<()>) -> bool {
    !matches!(probe, Err(e) if e.kind() == io::ErrorKind::PermissionDenied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_refusal_counts_as_missing() {
        assert!(granted(Ok(())));
        assert!(!granted(Err(io::Error::from_raw_os_error(1)))); // EPERM
        assert!(granted(Err(io::ErrorKind::NotFound.into())));
    }
}
