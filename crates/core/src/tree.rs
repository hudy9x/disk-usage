//! In-memory size tree produced by a scan (or rebuilt from a stored snapshot).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Dir,
    /// A single file large enough to be shown on its own.
    File,
    /// Aggregate bucket: small files of a directory, or (for trees rebuilt
    /// from a snapshot) everything below the storage threshold.
    Other,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub kind: NodeKind,
    /// Allocated bytes on disk (st_blocks * 512), including all descendants.
    pub size: u64,
    /// Number of files (non-directories) below this node.
    pub files: u64,
    /// Children sorted by size, largest first.
    pub children: Vec<Node>,
}

/// One directory row as persisted in a snapshot.
#[derive(Clone, Debug)]
pub struct DirRow {
    /// Path relative to the scan root, components joined by '/'. "" is the root.
    pub rel_path: String,
    pub depth: u32,
    pub bytes: u64,
    pub files: u64,
}

impl Node {
    pub fn dir(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: NodeKind::Dir,
            size: 0,
            files: 0,
            children: Vec::new(),
        }
    }

    pub fn sort_children(&mut self) {
        self.children
            .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    }

    /// Walk down by child indices.
    pub fn at(&self, path: &[u32]) -> Option<&Node> {
        let mut node = self;
        for &i in path {
            node = node.children.get(i as usize)?;
        }
        Some(node)
    }

    /// Remove the node at an index path (not the root itself) and take its
    /// size and file count off every ancestor. Sibling order is kept.
    pub fn remove_at(&mut self, path: &[u32]) -> Option<Node> {
        let (&last, parents) = path.split_last()?;
        // Check the whole path first so a bad path changes nothing.
        let removed = self.at(path)?;
        let (size, files) = (removed.size, removed.files);
        let mut node = self;
        for &i in parents {
            node.size = node.size.saturating_sub(size);
            node.files = node.files.saturating_sub(files);
            node = &mut node.children[i as usize];
        }
        node.size = node.size.saturating_sub(size);
        node.files = node.files.saturating_sub(files);
        Some(node.children.remove(last as usize))
    }

    /// Names along an index path (excluding the root's own name).
    pub fn names_at(&self, path: &[u32]) -> Option<Vec<&str>> {
        let mut node = self;
        let mut names = Vec::with_capacity(path.len());
        for &i in path {
            node = node.children.get(i as usize)?;
            names.push(node.name.as_str());
        }
        Some(names)
    }

    /// Directories worth persisting: everything at depth <= `always_depth`,
    /// plus any directory of at least `min_bytes`. Because a parent is always at
    /// least as large as its children, the selected set is a connected tree.
    pub fn collect_dirs(&self, always_depth: u32, min_bytes: u64) -> Vec<DirRow> {
        let mut out = Vec::new();
        fn walk(n: &Node, rel: &str, depth: u32, always: u32, min: u64, out: &mut Vec<DirRow>) {
            if n.kind != NodeKind::Dir || (depth > always && n.size < min) {
                return;
            }
            out.push(DirRow {
                rel_path: rel.to_string(),
                depth,
                bytes: n.size,
                files: n.files,
            });
            for c in &n.children {
                let child_rel = if rel.is_empty() {
                    c.name.clone()
                } else {
                    format!("{rel}/{}", c.name)
                };
                walk(c, &child_rel, depth + 1, always, min, out);
            }
        }
        walk(self, "", 0, always_depth, min_bytes, &mut out);
        out
    }

    /// Rebuild a (partial) tree from persisted rows. Space not covered by stored
    /// subdirectories is shown as an "Other" child.
    pub fn from_rows(root_name: &str, mut rows: Vec<DirRow>) -> Node {
        rows.sort_by_key(|r| r.depth);
        let mut root = Node::dir(root_name);
        for row in rows {
            if row.rel_path.is_empty() {
                root.size = row.bytes;
                root.files = row.files;
                continue;
            }
            let comps: Vec<&str> = row.rel_path.split('/').collect();
            let mut node = &mut root;
            for comp in &comps[..comps.len() - 1] {
                let idx = match node.children.iter().position(|c| c.name == *comp) {
                    Some(i) => i,
                    None => {
                        node.children.push(Node::dir(*comp));
                        node.children.len() - 1
                    }
                };
                node = &mut node.children[idx];
            }
            let mut child = Node::dir(*comps.last().unwrap());
            child.size = row.bytes;
            child.files = row.files;
            node.children.push(child);
        }
        fn finish(n: &mut Node) {
            let covered: u64 = n.children.iter().map(|c| c.size).sum();
            let covered_files: u64 = n.children.iter().map(|c| c.files).sum();
            for c in &mut n.children {
                finish(c);
            }
            if n.size > covered {
                n.children.push(Node {
                    name: "(các mục nhỏ hơn)".into(),
                    kind: NodeKind::Other,
                    size: n.size - covered,
                    files: n.files.saturating_sub(covered_files),
                    children: Vec::new(),
                });
            }
            n.sort_children();
        }
        finish(&mut root);
        root
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn remove_at_updates_ancestors() {
        use super::{Node, NodeKind};
        let leaf = |name: &str, size| Node {
            name: name.into(),
            kind: NodeKind::File,
            size,
            files: 1,
            children: vec![],
        };
        let dir = Node {
            name: "d".into(),
            kind: NodeKind::Dir,
            size: 30,
            files: 2,
            children: vec![leaf("a", 20), leaf("b", 10)],
        };
        let mut root = Node {
            name: "r".into(),
            kind: NodeKind::Dir,
            size: 35,
            files: 3,
            children: vec![dir, leaf("c", 5)],
        };
        assert!(root.remove_at(&[0, 5]).is_none());
        assert_eq!(root.size, 35);
        let gone = root.remove_at(&[0, 0]).unwrap();
        assert_eq!(gone.name, "a");
        assert_eq!((root.size, root.files), (15, 2));
        assert_eq!((root.children[0].size, root.children[0].files), (10, 1));
        assert_eq!(root.children[0].children[0].name, "b");
    }

    use super::*;

    fn d(name: &str, size: u64, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            kind: NodeKind::Dir,
            size,
            files: 1,
            children,
        }
    }

    #[test]
    fn rows_roundtrip_keeps_large_dirs() {
        let tree = d(
            "root",
            1000,
            vec![
                d("a", 700, vec![d("a1", 600, vec![]), d("a2", 10, vec![])]),
                d("b", 200, vec![d("b1", 5, vec![])]),
            ],
        );
        let rows = tree.collect_dirs(1, 100);
        let paths: Vec<_> = rows.iter().map(|r| r.rel_path.as_str()).collect();
        assert_eq!(paths, vec!["", "a", "a/a1", "b"]);

        let rebuilt = Node::from_rows("root", rows);
        assert_eq!(rebuilt.size, 1000);
        assert_eq!(rebuilt.children[0].name, "a");
        assert_eq!(rebuilt.children[0].children[0].name, "a1");
        // 1000 - 700 - 200 = 100 uncovered at root
        let other = rebuilt
            .children
            .iter()
            .find(|c| c.kind == NodeKind::Other)
            .unwrap();
        assert_eq!(other.size, 100);
    }
}
