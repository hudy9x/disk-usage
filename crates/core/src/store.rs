//! SQLite history of scans. Each snapshot keeps aggregate sizes of the
//! directories that matter (see `Node::collect_dirs`), not every file, so the
//! database stays small after years of twice-daily scans.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::tree::{DirRow, Node};

/// Directories at depth <= this are always stored.
pub const ALWAYS_DEPTH: u32 = 2;
/// Deeper directories are stored only when at least this large.
pub const MIN_STORED_BYTES: u64 = 50 * 1000 * 1000;

#[derive(Clone, Debug)]
pub struct SnapshotInfo {
    pub id: i64,
    pub root: String,
    /// Unix seconds.
    pub started_at: i64,
    pub finished_at: i64,
    pub total_bytes: u64,
    pub file_count: u64,
    pub error_count: u64,
    /// "manual" | "schedule" | "cli"
    pub trigger: String,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// ~/Library/Application Support/disk-usage/history.db
    pub fn default_path() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join("Library/Application Support/disk-usage/history.db")
    }

    pub fn open_default() -> Result<Self> {
        Self::open(&Self::default_path())
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS snapshots (
                 id          INTEGER PRIMARY KEY,
                 root        TEXT NOT NULL,
                 started_at  INTEGER NOT NULL,
                 finished_at INTEGER NOT NULL,
                 total_bytes INTEGER NOT NULL,
                 file_count  INTEGER NOT NULL,
                 error_count INTEGER NOT NULL,
                 trigger     TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS dir_sizes (
                 snapshot_id INTEGER NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
                 path        TEXT NOT NULL,
                 depth       INTEGER NOT NULL,
                 bytes       INTEGER NOT NULL,
                 files       INTEGER NOT NULL,
                 PRIMARY KEY (snapshot_id, path)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS dir_sizes_path ON dir_sizes(path, snapshot_id);",
        )?;
        Ok(Self { conn })
    }

    pub fn save(&mut self, mut info: SnapshotInfo, tree: &Node) -> Result<SnapshotInfo> {
        let rows = tree.collect_dirs(ALWAYS_DEPTH, MIN_STORED_BYTES);
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO snapshots (root, started_at, finished_at, total_bytes, file_count, error_count, trigger)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                info.root,
                info.started_at,
                info.finished_at,
                info.total_bytes as i64,
                info.file_count as i64,
                info.error_count as i64,
                info.trigger
            ],
        )?;
        info.id = tx.last_insert_rowid();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO dir_sizes (snapshot_id, path, depth, bytes, files) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for r in &rows {
                stmt.execute(params![
                    info.id,
                    r.rel_path,
                    r.depth,
                    r.bytes as i64,
                    r.files as i64
                ])?;
            }
        }
        tx.commit()?;
        Ok(info)
    }

    fn row_to_info(r: &rusqlite::Row) -> rusqlite::Result<SnapshotInfo> {
        Ok(SnapshotInfo {
            id: r.get(0)?,
            root: r.get(1)?,
            started_at: r.get(2)?,
            finished_at: r.get(3)?,
            total_bytes: r.get::<_, i64>(4)? as u64,
            file_count: r.get::<_, i64>(5)? as u64,
            error_count: r.get::<_, i64>(6)? as u64,
            trigger: r.get(7)?,
        })
    }

    const COLS: &'static str =
        "id, root, started_at, finished_at, total_bytes, file_count, error_count, trigger";

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn query_one_snapshot(
        &self,
        where_clause: &str,
        params: impl rusqlite::Params,
    ) -> Result<Option<SnapshotInfo>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM snapshots {where_clause}", Self::COLS),
                params,
                Self::row_to_info,
            )
            .optional()?)
    }

    /// Every snapshot of `root`, oldest first.
    pub fn all_for_root(&self, root: &str) -> Result<Vec<SnapshotInfo>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} FROM snapshots WHERE root = ?1 ORDER BY started_at",
            Self::COLS
        ))?;
        let rows = stmt.query_map([root], Self::row_to_info)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Newest snapshot made by the launchd schedule.
    pub fn last_scheduled(&self) -> Result<Option<SnapshotInfo>> {
        self.query_one_snapshot(
            "WHERE trigger = 'schedule' ORDER BY started_at DESC LIMIT 1",
            [],
        )
    }

    pub fn list(&self, limit: usize) -> Result<Vec<SnapshotInfo>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} FROM snapshots ORDER BY started_at DESC LIMIT ?1",
            Self::COLS
        ))?;
        let rows = stmt.query_map([limit as i64], Self::row_to_info)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Option<SnapshotInfo>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM snapshots WHERE id = ?1", Self::COLS),
                [id],
                Self::row_to_info,
            )
            .optional()?)
    }

    pub fn latest(&self, root: &str) -> Result<Option<SnapshotInfo>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM snapshots WHERE root = ?1 ORDER BY started_at DESC LIMIT 1",
                    Self::COLS
                ),
                [root],
                Self::row_to_info,
            )
            .optional()?)
    }

    pub fn load_tree(&self, info: &SnapshotInfo) -> Result<Node> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, depth, bytes, files FROM dir_sizes WHERE snapshot_id = ?1")?;
        let rows = stmt
            .query_map([info.id], |r| {
                Ok(DirRow {
                    rel_path: r.get(0)?,
                    depth: r.get(1)?,
                    bytes: r.get::<_, i64>(2)? as u64,
                    files: r.get::<_, i64>(3)? as u64,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Node::from_rows(&info.root, rows))
    }
}
