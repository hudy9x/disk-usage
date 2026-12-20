//! Parallel filesystem walker measuring allocated (on-disk) size.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::tree::{Node, NodeKind};

/// Files at least this large appear as their own row; smaller files of a
/// directory are folded into one aggregate row.
pub const MIN_FILE_NODE: u64 = 1024 * 1024;

/// Live counters, readable from another thread while a scan runs.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    /// Entries that could not be read (usually missing Full Disk Access).
    pub errors: AtomicU64,
    pub cancel: AtomicBool,
    /// Most recently finished folder (relative path, at most
    /// [`REPORTED_DEPTH`] deep) with a sequence number, for live display.
    last_done: Mutex<Option<(u64, String)>>,
    done_seq: AtomicU64,
}

/// Folders down to this depth are reported through [`Progress::last_done`];
/// deeper ones finish far too often to be readable.
pub const REPORTED_DEPTH: usize = 3;

impl Progress {
    fn record_done(&self, rel: String) {
        let seq = self.done_seq.fetch_add(1, Relaxed) + 1;
        *self.last_done.lock().unwrap() = Some((seq, rel));
    }

    /// The latest finished folder and its sequence number (increases with
    /// every report, so a caller can tell whether it changed).
    pub fn last_done(&self) -> Option<(u64, String)> {
        self.last_done.lock().unwrap().clone()
    }
}

struct Ctx<'a> {
    dev: u64,
    seen_inodes: Mutex<HashSet<(u64, u64)>>,
    progress: &'a Progress,
}

/// Allocated size, which is what Finder/Storage settings report. Sparse files
/// (e.g. Docker.raw) and APFS clones would be over-counted by `len()`.
fn allocated(meta: &Metadata) -> u64 {
    meta.blocks() * 512
}

/// Scan `root` without following symlinks or crossing onto other volumes.
pub fn scan(root: &Path, progress: &Progress) -> std::io::Result<Node> {
    let meta = fs::symlink_metadata(root)?;
    let ctx = Ctx {
        dev: meta.dev(),
        seen_inodes: Mutex::default(),
        progress,
    };
    Ok(scan_dir(
        root,
        root.to_string_lossy().into_owned(),
        Some(String::new()),
        &meta,
        &ctx,
    ))
}

/// `rel` is the path relative to the root, tracked only while shallow enough
/// to be reported.
fn scan_dir(path: &Path, name: String, rel: Option<String>, meta: &Metadata, ctx: &Ctx) -> Node {
    let p = ctx.progress;
    p.dirs.fetch_add(1, Relaxed);
    let mut node = Node::dir(name);
    let own = allocated(meta);

    let entries = match fs::read_dir(path) {
        Ok(rd) => rd,
        Err(_) => {
            p.errors.fetch_add(1, Relaxed);
            node.size = own;
            return node;
        }
    };

    let mut subdirs = Vec::new();
    let (mut small_bytes, mut small_count, mut file_bytes) = (0u64, 0u64, 0u64);

    for entry in entries {
        if p.cancel.load(Relaxed) {
            break;
        }
        let Ok(entry) = entry else {
            p.errors.fetch_add(1, Relaxed);
            continue;
        };
        // DirEntry::metadata does not follow symlinks.
        let Ok(m) = entry.metadata() else {
            p.errors.fetch_add(1, Relaxed);
            continue;
        };
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        if m.is_dir() {
            if m.dev() == ctx.dev {
                subdirs.push((entry.path(), entry_name, m));
            }
            continue;
        }
        let mut size = allocated(&m);
        if m.nlink() > 1 && !ctx.seen_inodes.lock().unwrap().insert((m.dev(), m.ino())) {
            size = 0; // hard link already counted elsewhere
        }
        p.files.fetch_add(1, Relaxed);
        p.bytes.fetch_add(size, Relaxed);
        node.files += 1;
        file_bytes += size;
        if size >= MIN_FILE_NODE {
            node.children.push(Node {
                name: entry_name,
                kind: NodeKind::File,
                size,
                files: 1,
                children: Vec::new(),
            });
        } else {
            small_bytes += size;
            small_count += 1;
        }
    }

    let kids: Vec<Node> = subdirs
        .into_par_iter()
        .map(|(path, name, m)| {
            let child_rel = rel.as_deref().and_then(|r| {
                let depth = if r.is_empty() {
                    1
                } else {
                    r.matches('/').count() + 2
                };
                (depth <= REPORTED_DEPTH).then(|| {
                    if r.is_empty() {
                        name.clone()
                    } else {
                        format!("{r}/{name}")
                    }
                })
            });
            scan_dir(&path, name, child_rel, &m, ctx)
        })
        .collect();

    node.size = own + file_bytes;
    for k in kids {
        node.size += k.size;
        node.files += k.files;
        node.children.push(k);
    }
    if small_count > 0 {
        node.children.push(Node {
            name: format!("({small_count} tệp nhỏ)"),
            kind: NodeKind::Other,
            size: small_bytes,
            files: small_count,
            children: Vec::new(),
        });
    }
    node.sort_children();
    if let Some(rel) = rel.filter(|r| !r.is_empty()) {
        p.record_done(rel);
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn scans_temp_tree() {
        let base = std::env::temp_dir().join(format!("du-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("big/inner")).unwrap();
        fs::create_dir_all(base.join("small")).unwrap();
        let mut f = fs::File::create(base.join("big/inner/blob.bin")).unwrap();
        f.write_all(&vec![1u8; 2 * 1024 * 1024]).unwrap();
        fs::write(base.join("small/a.txt"), b"hello").unwrap();
        // hard link must not double count
        fs::hard_link(base.join("big/inner/blob.bin"), base.join("small/link.bin")).unwrap();

        let progress = Progress::default();
        let tree = scan(&base, &progress).unwrap();
        fs::remove_dir_all(&base).unwrap();

        assert_eq!(tree.files, 3);
        // Whichever link is reached first carries the size; the other counts 0.
        assert!(tree.size >= 2 * 1024 * 1024);
        assert!(
            tree.size < 3 * 1024 * 1024,
            "hard link counted twice: {}",
            tree.size
        );
    }
}
