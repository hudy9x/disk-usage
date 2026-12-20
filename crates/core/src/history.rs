//! Comparing snapshots: which folders grew, and how one folder changed over time.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::params;

use crate::store::{MIN_STORED_BYTES, SnapshotInfo, Store};

/// Size change of one directory between two snapshots.
#[derive(Clone, Debug)]
pub struct DirDelta {
    /// Relative to the scan root, '/'-separated. "" is the root.
    pub path: String,
    pub depth: u32,
    /// `None`: not stored in that snapshot, i.e. it was below
    /// [`MIN_STORED_BYTES`] (or did not exist).
    pub before: Option<u64>,
    pub after: Option<u64>,
}

impl DirDelta {
    pub fn delta(&self) -> i64 {
        self.after.unwrap_or(0) as i64 - self.before.unwrap_or(0) as i64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HistoryPoint {
    pub snapshot_id: i64,
    pub started_at: i64,
    pub bytes: u64,
}

/// Which earlier snapshot to compare the newest one against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Baseline {
    Previous,
    HoursAgo(i64),
}

/// Changes smaller than this are noise (caches ticking, logs).
pub const MIN_REPORTED_DELTA: i64 = 10 * 1000 * 1000;
/// A folder is "explained" by its children when together they account for
/// this share of its change.
const EXPLAINED_SHARE: f64 = 0.8;

impl Store {
    /// Size of one directory in every snapshot of `root`, oldest first.
    pub fn dir_history(&self, root: &str, rel_path: &str) -> Result<Vec<HistoryPoint>> {
        let mut stmt = self.conn().prepare(
            "SELECT s.id, s.started_at, d.bytes FROM dir_sizes d
             JOIN snapshots s ON s.id = d.snapshot_id
             WHERE s.root = ?1 AND d.path = ?2
             ORDER BY s.started_at",
        )?;
        let rows = stmt.query_map(params![root, rel_path], |r| {
            Ok(HistoryPoint {
                snapshot_id: r.get(0)?,
                started_at: r.get(1)?,
                bytes: r.get::<_, i64>(2)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The snapshot to compare `latest` against. Falls back to the oldest one
    /// when nothing is old enough; `None` when `latest` is the only snapshot.
    pub fn baseline(
        &self,
        latest: &SnapshotInfo,
        baseline: Baseline,
    ) -> Result<Option<SnapshotInfo>> {
        let before = match baseline {
            Baseline::Previous => latest.started_at - 1,
            Baseline::HoursAgo(h) => latest.started_at - h * 3600,
        };
        let found = self.query_one_snapshot(
            "WHERE root = ?1 AND started_at <= ?2 AND id != ?3 ORDER BY started_at DESC LIMIT 1",
            params![latest.root, before, latest.id],
        )?;
        if found.is_some() {
            return Ok(found);
        }
        self.query_one_snapshot(
            "WHERE root = ?1 AND id != ?2 AND started_at < ?3 ORDER BY started_at ASC LIMIT 1",
            params![latest.root, latest.id, latest.started_at],
        )
    }

    pub fn diff(&self, before: &SnapshotInfo, after: &SnapshotInfo) -> Result<Vec<DirDelta>> {
        let load = |id: i64| -> Result<HashMap<String, (u32, u64)>> {
            let mut stmt = self
                .conn()
                .prepare("SELECT path, depth, bytes FROM dir_sizes WHERE snapshot_id = ?1")?;
            let rows = stmt.query_map([id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get(1)?, r.get::<_, i64>(2)? as u64),
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let old = load(before.id)?;
        let new = load(after.id)?;
        let mut out: Vec<DirDelta> = new
            .iter()
            .map(|(path, &(depth, bytes))| DirDelta {
                path: path.clone(),
                depth,
                before: old.get(path).map(|v| v.1),
                after: Some(bytes),
            })
            .collect();
        out.extend(old.iter().filter(|(p, _)| !new.contains_key(*p)).map(
            |(path, &(depth, bytes))| DirDelta {
                path: path.clone(),
                depth,
                before: Some(bytes),
                after: None,
            },
        ));
        Ok(out)
    }
}

/// The folders that best explain the change, largest first. A folder is left
/// out when its stored children account for most of its change, so the list
/// points at `ws/app/target` rather than at `ws`, `ws/app` and `ws/app/target`.
/// `growing` picks growth (true) or shrinkage (false).
pub fn culprits(deltas: &[DirDelta], growing: bool, limit: usize) -> Vec<DirDelta> {
    let sign = if growing { 1 } else { -1 };
    let signed = |d: &DirDelta| d.delta() * sign;
    let by_path: HashMap<&str, &DirDelta> = deltas.iter().map(|d| (d.path.as_str(), d)).collect();
    let mut children_sum: HashMap<&str, i64> = HashMap::new();
    for d in deltas {
        if d.path.is_empty() {
            continue;
        }
        let parent = d.path.rsplit_once('/').map_or("", |(p, _)| p);
        if by_path.contains_key(parent) {
            *children_sum.entry(parent).or_default() += signed(d).max(0);
        }
    }
    let mut out: Vec<DirDelta> = deltas
        .iter()
        .filter(|d| {
            let own = signed(d);
            own >= MIN_REPORTED_DELTA
                && children_sum
                    .get(d.path.as_str())
                    .is_none_or(|&c| (c as f64) < own as f64 * EXPLAINED_SHARE)
        })
        .cloned()
        .collect();
    // A folder already listed covers its descendants; the root never does,
    // since it is only listed for growth its children don't explain.
    let listed: Vec<String> = out
        .iter()
        .filter(|d| !d.path.is_empty())
        .map(|d| format!("{}/", d.path))
        .collect();
    out.retain(|d| {
        !listed
            .iter()
            .any(|prefix| d.path.starts_with(prefix.as_str()))
    });
    out.sort_by(|a, b| signed(b).cmp(&signed(a)).then_with(|| a.path.cmp(&b.path)));
    out.truncate(limit);
    out
}

/// True when the stored "before" may be understated (folder was under the
/// storage threshold, so only its upper bound is known).
pub fn before_is_estimate(d: &DirDelta) -> bool {
    d.before.is_none() && d.after.is_some_and(|a| a >= MIN_STORED_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(path: &str, before: u64, after: u64) -> DirDelta {
        DirDelta {
            path: path.into(),
            depth: path.matches('/').count() as u32 + 1,
            before: Some(before),
            after: Some(after),
        }
    }

    #[test]
    fn culprits_point_at_the_deepest_explaining_folder() {
        const G: u64 = 1_000_000_000;
        let deltas = vec![
            DirDelta {
                path: "".into(),
                depth: 0,
                before: Some(100 * G),
                after: Some(112 * G),
            },
            d("ws", 50 * G, 60 * G),
            d("ws/app", 20 * G, 30 * G),
            d("ws/app/target", 5 * G, 14 * G),
            d("Library", 30 * G, 32 * G),
            d("Library/Caches", 10 * G, 11 * G),
            d("Library/Mail", 10 * G, 11 * G),
            d("old", 5 * G, 1 * G),
            // grew, not explained by its (small) stored child; the child is covered
            d("cache", 1 * G, 4 * G),
            d("cache/a", 1 * G, 1 * G + 500_000_000),
        ];
        let grow: Vec<_> = culprits(&deltas, true, 10)
            .into_iter()
            .map(|d| d.path)
            .collect();
        // ws/app/target explains ws/app (9 of 10 GB), which explains ws; Library
        // is explained by Caches + Mail together.
        assert_eq!(
            grow,
            vec!["ws/app/target", "cache", "Library/Caches", "Library/Mail"]
        );
        let shrink: Vec<_> = culprits(&deltas, false, 10)
            .into_iter()
            .map(|d| d.path)
            .collect();
        assert_eq!(shrink, vec!["old"]);
    }
}
