//! Cleanup suggestions: folders of a scanned tree that are known to be safe
//! (or reasonable) to remove, grouped by how safe that is, and the browser
//! data that must never be suggested.
//!
//! Matching works on the tree alone, except project folders (`target`,
//! `node_modules`…), which are only suggested when the file marking their
//! project (`Cargo.toml`, `package.json`…) sits next to them on disk.

use std::path::{Component, Path};

use crate::tree::{Node, NodeKind};

/// Smallest folder or file worth suggesting.
pub const MIN_FINDING: u64 = 10 * 1000 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Safety {
    /// Recreated by its owner on demand; nothing is lost.
    Safe,
    /// Can be rebuilt or downloaded again, at the cost of time.
    Rebuildable,
    /// May hold something the user still wants; look before removing.
    Review,
}

impl Safety {
    pub const ALL: [Safety; 3] = [Safety::Safe, Safety::Rebuildable, Safety::Review];

    pub fn title(self) -> &'static str {
        match self {
            Safety::Safe => "An toàn",
            Safety::Rebuildable => "Tái tạo được",
            Safety::Review => "Cần xem lại",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Safety::Safe => "Tự tạo lại khi cần, không mất dữ liệu",
            Safety::Rebuildable => "Lấy lại được, nhưng mất thời gian build hoặc tải lại",
            Safety::Review => "Có thể còn thứ bạn cần, xem kỹ trước khi xoá",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Category {
    pub id: &'static str,
    pub title: &'static str,
    /// Why it can go, and what removing it costs.
    pub reason: &'static str,
    pub safety: Safety,
}

#[derive(Clone, Debug)]
pub struct Finding {
    /// Path relative to the scan root, components joined by '/'.
    pub rel_path: String,
    pub size: u64,
    pub category: &'static Category,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Largest first.
    pub findings: Vec<Finding>,
    /// Browser data found in the tree (relative path, size), largest first.
    pub protected: Vec<(String, u64)>,
}

impl Report {
    pub fn total(&self) -> u64 {
        self.findings.iter().map(|f| f.size).sum()
    }
}

macro_rules! category {
    ($name:ident, $id:literal, $title:literal, $safety:ident, $reason:literal) => {
        pub static $name: Category = Category {
            id: $id,
            title: $title,
            reason: $reason,
            safety: Safety::$safety,
        };
    };
}

category!(
    APP_CACHE,
    "app-cache",
    "Cache ứng dụng",
    Safe,
    "Ứng dụng tự tạo lại khi cần"
);
category!(
    LOGS,
    "logs",
    "Nhật ký (log)",
    Safe,
    "Chỉ dùng để chẩn đoán lỗi"
);
category!(
    XCODE_DERIVED,
    "xcode-derived",
    "Xcode DerivedData",
    Safe,
    "Kết quả build và index, Xcode tự tạo lại"
);
category!(
    SIM_CACHE,
    "sim-cache",
    "Cache Simulator",
    Safe,
    "Simulator tự tạo lại khi cần"
);
category!(
    DEVICE_SUPPORT,
    "device-support",
    "Dữ liệu hỗ trợ thiết bị (Xcode)",
    Rebuildable,
    "Xcode chép lại khi bạn cắm thiết bị vào máy"
);
category!(
    TOOL_CACHE,
    "tool-cache",
    "Cache công cụ lập trình",
    Rebuildable,
    "npm, Cargo, Gradle, Go, pip… tải lại gói khi cần"
);
category!(
    RUST_TARGET,
    "rust-target",
    "Thư mục build Rust (target)",
    Rebuildable,
    "cargo build tạo lại, mất thời gian biên dịch"
);
category!(
    NODE_MODULES,
    "node-modules",
    "node_modules",
    Rebuildable,
    "npm/pnpm/yarn install tạo lại"
);
category!(
    WEB_BUILD_CACHE,
    "web-build-cache",
    "Cache build web (.next, .turbo…)",
    Rebuildable,
    "Lần build sau tạo lại"
);
category!(
    PODS,
    "pods",
    "CocoaPods (Pods)",
    Rebuildable,
    "pod install tạo lại"
);
category!(
    PY_VENV,
    "py-venv",
    "Môi trường ảo Python",
    Rebuildable,
    "Tạo lại từ file khai báo thư viện của project"
);
category!(
    AI_MODELS,
    "ai-models",
    "Mô hình AI đã tải",
    Review,
    "Tải lại rất lâu; chỉ xoá những model không còn dùng"
);
category!(
    INSTALLERS,
    "installers",
    "File cài đặt và file nén đã tải",
    Review,
    "Thường không cần nữa sau khi đã cài hoặc giải nén"
);
category!(
    XCODE_ARCHIVES,
    "xcode-archives",
    "Xcode Archives",
    Review,
    "Bản build đã phát hành, cần nếu còn phải đọc crash log của bản đó"
);
category!(
    SIM_DEVICES,
    "sim-devices",
    "Thiết bị Simulator",
    Review,
    "Chứa app và dữ liệu thử nghiệm; nên dùng xcrun simctl delete unavailable"
);
category!(
    IOS_BACKUPS,
    "ios-backups",
    "Bản sao lưu iPhone/iPad",
    Review,
    "Bản sao lưu cũ trên máy; kiểm tra đã có bản trên iCloud chưa"
);
category!(
    COWORK_VM,
    "cowork-vm",
    "Máy ảo Cowork (app Claude)",
    Review,
    "Tạo lại khi bạn dùng Cowork; thoát Claude trước khi xoá"
);
category!(
    DOCKER_DISK,
    "docker-disk",
    "Ổ đĩa ảo Docker",
    Review,
    "Xoá là mất mọi image và container; nên dùng docker system prune"
);

enum Match {
    /// The folder at this home-relative path.
    At(&'static [&'static str]),
    /// Each folder inside this home-relative folder.
    EachIn(&'static [&'static str]),
    /// A folder with one of these names, anywhere, next to one of the marker files.
    Project {
        names: &'static [&'static str],
        markers: &'static [&'static str],
    },
    /// Files with one of these extensions directly in this home-relative folder.
    FilesIn {
        dir: &'static [&'static str],
        exts: &'static [&'static str],
    },
}

struct Rule {
    when: Match,
    category: &'static Category,
}

/// First match wins, so specific paths come before broad ones.
static RULES: &[Rule] = &[
    Rule {
        when: Match::At(&["Library", "Logs"]),
        category: &LOGS,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "DerivedData"]),
        category: &XCODE_DERIVED,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "iOS DeviceSupport"]),
        category: &DEVICE_SUPPORT,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "watchOS DeviceSupport"]),
        category: &DEVICE_SUPPORT,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "tvOS DeviceSupport"]),
        category: &DEVICE_SUPPORT,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "visionOS DeviceSupport"]),
        category: &DEVICE_SUPPORT,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "Xcode", "Archives"]),
        category: &XCODE_ARCHIVES,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "CoreSimulator", "Caches"]),
        category: &SIM_CACHE,
    },
    Rule {
        when: Match::At(&["Library", "Developer", "CoreSimulator", "Devices"]),
        category: &SIM_DEVICES,
    },
    Rule {
        when: Match::At(&["Library", "Application Support", "MobileSync", "Backup"]),
        category: &IOS_BACKUPS,
    },
    Rule {
        when: Match::At(&["Library", "Application Support", "Claude", "vm_bundles"]),
        category: &COWORK_VM,
    },
    Rule {
        when: Match::At(&["Library", "Containers", "com.docker.docker", "Data", "vms"]),
        category: &DOCKER_DISK,
    },
    Rule {
        when: Match::At(&[".cache", "huggingface"]),
        category: &AI_MODELS,
    },
    Rule {
        when: Match::At(&[".cache", "lm-studio"]),
        category: &AI_MODELS,
    },
    Rule {
        when: Match::At(&[".cache", "whisper"]),
        category: &AI_MODELS,
    },
    Rule {
        when: Match::At(&[".lmstudio", "models"]),
        category: &AI_MODELS,
    },
    Rule {
        when: Match::At(&[".ollama", "models"]),
        category: &AI_MODELS,
    },
    Rule {
        when: Match::At(&[".npm", "_cacache"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&[".npm", "_npx"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&[".cargo", "registry"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&[".gradle", "caches"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&["go", "pkg", "mod"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&[".bun", "install", "cache"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::At(&["Library", "pnpm", "store"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::EachIn(&[".cache"]),
        category: &TOOL_CACHE,
    },
    Rule {
        when: Match::EachIn(&["Library", "Caches"]),
        category: &APP_CACHE,
    },
    Rule {
        when: Match::FilesIn {
            dir: &["Downloads"],
            exts: &[
                "dmg", "pkg", "iso", "xip", "zip", "tar", "gz", "tgz", "7z", "rar",
            ],
        },
        category: &INSTALLERS,
    },
    Rule {
        when: Match::Project {
            names: &["target"],
            markers: &["Cargo.toml"],
        },
        category: &RUST_TARGET,
    },
    Rule {
        when: Match::Project {
            names: &["node_modules"],
            markers: &["package.json"],
        },
        category: &NODE_MODULES,
    },
    Rule {
        when: Match::Project {
            names: &[
                ".next",
                ".nuxt",
                ".turbo",
                ".parcel-cache",
                ".svelte-kit",
                ".angular",
            ],
            markers: &["package.json"],
        },
        category: &WEB_BUILD_CACHE,
    },
    Rule {
        when: Match::Project {
            names: &["Pods"],
            markers: &["Podfile"],
        },
        category: &PODS,
    },
    Rule {
        when: Match::Project {
            names: &[".venv", "venv"],
            markers: &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
        },
        category: &PY_VENV,
    },
];

/// Browser profiles and caches, home-relative. Never suggested, and the app
/// refuses to trash them or any folder holding them.
static BROWSER_DATA: &[&[&str]] = &[
    &["Library", "Safari"],
    &["Library", "Cookies"],
    &["Library", "Containers", "com.apple.Safari"],
    &["Library", "Application Support", "Google"],
    &["Library", "Application Support", "Chromium"],
    &["Library", "Application Support", "BraveSoftware"],
    &["Library", "Application Support", "Microsoft Edge"],
    &["Library", "Application Support", "Arc"],
    &["Library", "Application Support", "Firefox"],
    &["Library", "Application Support", "Vivaldi"],
    &["Library", "Application Support", "com.operasoftware.Opera"],
    &["Library", "Application Support", "Orion"],
    &["Library", "Application Support", "Dia"],
    &["Library", "Application Support", "zen"],
    &["Library", "Application Support", "Comet"],
    &["Library", "Caches", "Google"],
    &["Library", "Caches", "Chromium"],
    &["Library", "Caches", "BraveSoftware"],
    &["Library", "Caches", "Microsoft Edge"],
    &["Library", "Caches", "Arc"],
    &["Library", "Caches", "company.thebrowser.Browser"],
    &["Library", "Caches", "Firefox"],
    &["Library", "Caches", "Mozilla"],
    &["Library", "Caches", "Vivaldi"],
    &["Library", "Caches", "com.operasoftware.Opera"],
    &["Library", "Caches", "com.apple.Safari"],
    &["Library", "Caches", "Dia"],
    &["Library", "Caches", "company.thebrowser.dia"],
    &["Library", "Caches", "zen"],
    &["Library", "Caches", "Comet"],
];

/// Parts of the browser built into Electron apps (sign-ins, site data),
/// protected wherever they sit under `Library/Application Support/<app>`.
static EMBEDDED_BROWSER_PARTS: &[&str] = &[
    "Cookies",
    "Cookies-journal",
    "Local Storage",
    "Session Storage",
    "IndexedDB",
    "Partitions",
    "WebStorage",
    "Service Worker",
    "databases",
];

/// Is this home-relative path browser data, or inside it?
fn is_browser_data(home_rel: &[&str]) -> bool {
    if BROWSER_DATA.iter().any(|p| home_rel.starts_with(p)) {
        return true;
    }
    home_rel.len() >= 4
        && home_rel[..2] == ["Library", "Application Support"]
        && home_rel[3..]
            .iter()
            .any(|c| EMBEDDED_BROWSER_PARTS.contains(c))
}

/// Does removing this home-relative path take browser data with it?
fn holds_browser_data(home_rel: &[&str]) -> bool {
    is_browser_data(home_rel) || BROWSER_DATA.iter().any(|p| p.starts_with(home_rel))
}

/// Folders under `~/Library` or a hidden folder of home (`~/.nvm`,
/// `~/.vscode/extensions`…) belong to installed tools: their `node_modules`
/// and the like are part of the tool, not a project's rebuildable output.
fn inside_installed_tools(home_rel: Option<&[&str]>) -> bool {
    home_rel
        .and_then(|hr| hr.first())
        .is_some_and(|top| *top == "Library" || top.starts_with('.'))
}

fn components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// Whether moving `path` to the Trash would remove browser data. Paths
/// outside `home` are not checked.
pub fn protects(path: &Path, home: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(home) else {
        // The home folder's ancestors hold it all.
        return home.starts_with(path);
    };
    let comps = components(rel);
    let comps: Vec<&str> = comps.iter().map(String::as_str).collect();
    holds_browser_data(&comps)
}

/// Whether `path` is browser data itself (a profile, a browser's cache, or
/// the site data of an app's built-in browser).
pub fn is_browser_data_path(path: &Path, home: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    let comps = components(rel);
    let comps: Vec<&str> = comps.iter().map(String::as_str).collect();
    is_browser_data(&comps)
}

/// Match the rules against `tree`, the scan of `root`.
pub fn find(tree: &Node, root: &Path, home: &Path) -> Report {
    let root_comps = components(root);
    let home_comps = components(home);
    let mut stack: Vec<&str> = root_comps.iter().map(String::as_str).collect();
    let ctx = Walk {
        root,
        root_len: stack.len(),
        home: home_comps.iter().map(String::as_str).collect(),
    };
    let mut report = Report::default();
    ctx.walk(tree, &mut stack, &mut report);
    report.findings.sort_by_key(|f| std::cmp::Reverse(f.size));
    report.protected.sort_by_key(|p| std::cmp::Reverse(p.1));
    report
}

struct Walk<'a> {
    root: &'a Path,
    root_len: usize,
    home: Vec<&'a str>,
}

impl Walk<'_> {
    fn home_rel<'s>(&self, stack: &'s [&'s str]) -> Option<&'s [&'s str]> {
        let n = self.home.len();
        (stack.len() >= n && stack.iter().zip(&self.home).all(|(a, b)| a == b)).then(|| &stack[n..])
    }

    fn rel_path(&self, stack: &[&str]) -> String {
        stack[self.root_len..].join("/")
    }

    fn walk<'n>(&self, node: &'n Node, stack: &mut Vec<&'n str>, report: &mut Report) {
        for child in &node.children {
            if child.kind == NodeKind::Other {
                continue;
            }
            stack.push(&child.name);
            self.visit(child, stack, report);
            stack.pop();
        }
    }

    fn visit<'n>(&self, node: &'n Node, stack: &mut Vec<&'n str>, report: &mut Report) {
        let home_rel = self.home_rel(stack);
        if let Some(hr) = home_rel
            && is_browser_data(hr)
        {
            // Report each protected root once, not every folder inside it.
            if !is_browser_data(&hr[..hr.len() - 1]) && node.size >= MIN_FINDING {
                report.protected.push((self.rel_path(stack), node.size));
            }
            return;
        }
        if let Some(category) = self.matching(node, stack, home_rel) {
            if node.size >= MIN_FINDING {
                report.findings.push(Finding {
                    rel_path: self.rel_path(stack),
                    size: node.size,
                    category,
                });
            }
            // Whatever is inside goes with it.
            return;
        }
        if node.kind == NodeKind::Dir {
            self.walk(node, stack, report);
        }
    }

    fn matching(
        &self,
        node: &Node,
        stack: &[&str],
        home_rel: Option<&[&str]>,
    ) -> Option<&'static Category> {
        let name = node.name.as_str();
        let is_dir = node.kind == NodeKind::Dir;
        RULES.iter().find_map(|rule| {
            let hit = match &rule.when {
                Match::At(at) => is_dir && home_rel == Some(*at),
                Match::EachIn(dir) => {
                    is_dir
                        && home_rel
                            .is_some_and(|hr| hr.len() == dir.len() + 1 && hr.starts_with(dir))
                }
                Match::FilesIn { dir, exts } => {
                    !is_dir
                        && home_rel
                            .is_some_and(|hr| hr.len() == dir.len() + 1 && hr.starts_with(dir))
                        && Path::new(name)
                            .extension()
                            .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
                }
                Match::Project { names, markers } => {
                    is_dir
                        && names.contains(&name)
                        && !inside_installed_tools(home_rel)
                        // Check the size first: it saves a disk lookup per small folder.
                        && node.size >= MIN_FINDING
                        && {
                            let mut dir = self.root.to_path_buf();
                            dir.extend(&stack[self.root_len..stack.len() - 1]);
                            markers.iter().any(|m| dir.join(m).is_file())
                        }
                }
            };
            hit.then_some(rule.category)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const MB: u64 = 1_000_000;

    fn dir(name: &str, size: u64, children: Vec<Node>) -> Node {
        let mut n = Node::dir(name);
        n.size = size;
        n.children = children;
        n
    }

    fn file(name: &str, size: u64) -> Node {
        Node {
            name: name.into(),
            kind: NodeKind::File,
            size,
            files: 1,
            children: Vec::new(),
        }
    }

    #[test]
    fn suggests_known_folders_and_skips_browser_data() {
        let home = std::env::temp_dir().join(format!("du-cleanup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("code/app")).unwrap();
        fs::write(home.join("code/app/package.json"), "{}").unwrap();
        fs::create_dir_all(home.join("code/lib")).unwrap();
        fs::create_dir_all(home.join(".nvm/tool")).unwrap();
        fs::write(home.join(".nvm/tool/package.json"), "{}").unwrap();

        let tree = dir(
            "home",
            0,
            vec![
                dir(
                    "Library",
                    0,
                    vec![
                        dir(
                            "Caches",
                            0,
                            vec![
                                dir("Homebrew", 400 * MB, vec![]),
                                dir("Google", 900 * MB, vec![]),
                                dir("tiny", 2 * MB, vec![]),
                            ],
                        ),
                        dir(
                            "Application Support",
                            0,
                            vec![
                                dir(
                                    "Google",
                                    3_000 * MB,
                                    vec![dir("Chrome", 3_000 * MB, vec![])],
                                ),
                                dir("Slack", 0, vec![dir("IndexedDB", 50 * MB, vec![])]),
                            ],
                        ),
                    ],
                ),
                dir(
                    "code",
                    0,
                    vec![
                        dir(
                            "app",
                            0,
                            vec![dir(
                                "node_modules",
                                600 * MB,
                                vec![dir("pkg", 0, vec![dir("node_modules", 100 * MB, vec![])])],
                            )],
                        ),
                        // No Cargo.toml next to it: someone's own "target" folder.
                        dir("lib", 0, vec![dir("target", 800 * MB, vec![])]),
                    ],
                ),
                dir(
                    "Downloads",
                    0,
                    vec![file("Xcode.xip", 7_000 * MB), file("notes.pdf", 20 * MB)],
                ),
                // A globally installed npm tool: its node_modules is the tool itself.
                dir(
                    ".nvm",
                    0,
                    vec![dir("tool", 0, vec![dir("node_modules", 300 * MB, vec![])])],
                ),
            ],
        );
        let report = find(&tree, &home, &home);
        fs::remove_dir_all(&home).unwrap();

        let got: Vec<(&str, &str)> = report
            .findings
            .iter()
            .map(|f| (f.rel_path.as_str(), f.category.id))
            .collect();
        assert_eq!(
            got,
            vec![
                ("Downloads/Xcode.xip", "installers"),
                ("code/app/node_modules", "node-modules"),
                ("Library/Caches/Homebrew", "app-cache"),
            ]
        );
        let protected: Vec<&str> = report.protected.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(
            protected,
            vec![
                "Library/Application Support/Google",
                "Library/Caches/Google",
                "Library/Application Support/Slack/IndexedDB",
            ]
        );
    }

    #[test]
    fn protects_browser_data_and_what_holds_it() {
        let home = Path::new("/Users/me");
        let p = |s: &str| protects(&home.join(s), home);
        assert!(p("Library/Application Support/Google/Chrome/Default"));
        assert!(p("Library/Application Support"));
        assert!(p("Library"));
        assert!(p("Library/Application Support/Claude/Partitions"));
        assert!(protects(home, home));
        assert!(protects(Path::new("/Users"), home));
        assert!(!p("Library/Application Support/Claude"));
        assert!(!p("Library/Caches/Homebrew"));
        assert!(!p("code/app/node_modules"));
    }
}
