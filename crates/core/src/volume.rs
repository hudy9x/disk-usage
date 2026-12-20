//! Capacity of the volume holding a path (the whole internal disk for $HOME).

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct VolumeUsage {
    pub total: u64,
    /// Space an ordinary user can still write.
    pub available: u64,
}

impl VolumeUsage {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.used() as f32 / self.total as f32
        }
    }
}

/// On APFS every volume of the container shares its free space, so for
/// $HOME this is the whole internal disk. Purgeable space (which Finder counts
/// as available) is not included.
pub fn usage(path: &Path) -> Option<VolumeUsage> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let block = st.f_bsize as u64;
    Some(VolumeUsage {
        total: st.f_blocks as u64 * block,
        available: st.f_bavail as u64 * block,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn root_volume_has_capacity() {
        let u = super::usage("/".as_ref()).unwrap();
        assert!(u.total > 0 && u.available <= u.total);
    }
}
