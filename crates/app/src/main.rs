use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use diskusage_core::{
    Baseline, Node, NodeKind, Progress, SnapshotInfo, Store, cleanup, format_ago, format_bytes,
    format_duration, format_time, home_dir, schedule,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::theme::Theme;

mod access;
mod changes;
mod cleaning;
mod icons;
mod scanning;
mod settings;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarMode, ScrollbarMotion};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, TitleBar, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use settings::ScheduleDraft;

actions!(disk_usage, [Quit, ScanNow]);

const COLUMN_WIDTH: f32 = 320.;
const ROW_HEIGHT: f32 = 30.;
const TITLE_BAR_HEIGHT: f32 = 52.;

enum Source {
    /// Rebuilt from SQLite: only directories above the storage threshold.
    Stored(SnapshotInfo),
    /// Full tree from a scan made in this session.
    Live(SnapshotInfo),
}

impl Source {
    fn info(&self) -> &SnapshotInfo {
        match self {
            Source::Stored(i) | Source::Live(i) => i,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Browse,
    Changes,
    Cleanup,
}

/// Finder-style column browser: column k lists the children of the item
/// selected in column k-1.
struct DiskUsage {
    root_path: PathBuf,
    tree: Option<Arc<Node>>,
    source: Option<Source>,
    /// Selected child index in each column, from the left.
    selection: Vec<u32>,
    /// Rows picked with Cmd/Shift in the active (rightmost selected) column;
    /// empty unless more than one row is picked.
    marked: BTreeSet<u32>,
    /// Where a Shift-click range starts.
    anchor: Option<u32>,
    scanning: Option<scanning::ScanState>,
    /// Capacity of the disk holding the root.
    disk: Option<diskusage_core::volume::VolumeUsage>,
    error: Option<SharedString>,
    columns_scroll: ScrollHandle,
    /// Vertical scroll state of each column; a column whose content changes
    /// gets a fresh one so it starts at the top.
    column_scrolls: Vec<UniformListScrollHandle>,
    changes_scroll: ScrollHandle,
    focus: FocusHandle,
    view: View,
    baseline: Baseline,
    changes: Option<changes::Changes>,
    cleanup: cleaning::CleanupState,
    /// Hours of the installed launchd schedule.
    schedule_hours: Option<Vec<u32>>,
    last_scheduled: Option<SnapshotInfo>,
    /// Unsaved edits in the schedule settings dialog.
    schedule_draft: ScheduleDraft,
    access: access::AccessState,
    /// The running scan's tasks; dropping them abandons the scan in the UI.
    scan_tasks: Vec<Task<()>>,
    /// Picks up scheduled scans and disk usage while the app is open.
    _poll: Option<Task<()>>,
}

impl DiskUsage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Follow light/dark switches and keep the macOS accent afterwards.
        cx.observe_window_appearance(window, |_, window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            apply_mac_accent(cx);
        })
        .detach();
        // Coming back from System Settings: the permission may have changed.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh_access(cx);
            }
        })
        .detach();
        let mut this = Self {
            root_path: home_dir(),
            tree: None,
            source: None,
            selection: Vec::new(),
            marked: BTreeSet::new(),
            anchor: None,
            scanning: None,
            disk: diskusage_core::volume::usage(&home_dir()),
            error: None,
            columns_scroll: ScrollHandle::new(),
            column_scrolls: Vec::new(),
            changes_scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            view: View::Browse,
            baseline: Baseline::Previous,
            changes: None,
            cleanup: cleaning::CleanupState::default(),
            schedule_hours: None,
            last_scheduled: None,
            schedule_draft: ScheduleDraft::default(),
            access: access::AccessState::new(),
            scan_tasks: Vec::new(),
            _poll: None,
        };
        this.load_latest();
        this.refresh_changes();
        this.refresh_schedule();
        // Pick up scans made by the schedule while the app stays open.
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                let ok = this
                    .update(cx, |this, cx| {
                        this.disk = diskusage_core::volume::usage(&this.root_path);
                        this.reload_if_newer(cx);
                        this.refresh_access(cx);
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        });
        this._poll = Some(poll);
        this
    }

    /// Show the newest stored snapshot right away, without scanning.
    fn load_latest(&mut self) {
        let root = self.root_path.to_string_lossy().into_owned();
        let result = Store::open_default().and_then(|store| {
            Ok(match store.latest(&root)? {
                Some(info) => Some((store.load_tree(&info)?, info)),
                None => None,
            })
        });
        match result {
            Ok(Some((tree, info))) => self.set_tree(tree, Source::Stored(info)),
            Ok(None) => {}
            Err(e) => self.error = Some(format!("Không đọc được lịch sử: {e:#}").into()),
        }
    }

    fn set_tree(&mut self, tree: Node, source: Source) {
        // Keep the user where they were: indices change between scans, names don't.
        let old_names: Vec<String> = self
            .tree
            .as_ref()
            .and_then(|t| t.names_at(&self.selection))
            .map(|v| v.into_iter().map(String::from).collect())
            .unwrap_or_default();
        let mut selection = Vec::new();
        let mut node = &tree;
        for name in &old_names {
            match node.children.iter().position(|c| &c.name == name) {
                Some(i) => {
                    selection.push(i as u32);
                    node = &node.children[i];
                }
                None => break,
            }
        }
        self.selection = selection;
        self.marked.clear();
        self.tree = Some(Arc::new(tree));
        self.source = Some(source);
        self.refresh_cleanup();
    }

    fn root_key(&self) -> String {
        self.root_path.to_string_lossy().into_owned()
    }

    /// "~" for the home folder, else the full root path.
    fn root_label(&self) -> String {
        if self.root_path == home_dir() {
            "~".into()
        } else {
            self.root_key()
        }
    }

    fn refresh_changes(&mut self) {
        match changes::load(&self.root_key(), self.baseline) {
            Ok(c) => self.changes = c,
            Err(e) => self.error = Some(format!("Không so sánh được: {e:#}").into()),
        }
    }

    fn refresh_schedule(&mut self) {
        self.schedule_hours = schedule::installed_hours();
        self.last_scheduled = Store::open_default()
            .ok()
            .and_then(|s| s.last_scheduled().ok().flatten());
    }

    /// A scheduled scan finished while the app is open: show it, unless the
    /// user is looking at a fuller tree from a scan made in this session.
    fn reload_if_newer(&mut self, cx: &mut Context<Self>) {
        if self.scanning.is_some() {
            return;
        }
        let newest = Store::open_default()
            .ok()
            .and_then(|s| s.latest(&self.root_key()).ok().flatten());
        let current = self.source.as_ref().map(|s| s.info().id);
        if let Some(newest) = newest
            && Some(newest.id) != current
            && newest.started_at > self.source.as_ref().map_or(0, |s| s.info().started_at)
        {
            if !matches!(self.source, Some(Source::Live(_))) {
                self.load_latest();
            }
            self.refresh_changes();
            self.refresh_schedule();
            cx.notify();
        }
    }

    /// Install the schedule at `hours`, or remove it when `hours` is empty.
    fn save_schedule(&mut self, hours: &[u32], cx: &mut Context<Self>) {
        let result = if hours.is_empty() {
            schedule::uninstall()
        } else {
            // The CLI ships next to the app binary (Contents/MacOS/diskusage).
            std::env::current_exe()
                .map_err(anyhow::Error::from)
                .and_then(|exe| {
                    schedule::install(&exe.with_file_name("diskusage"), &self.root_path, hours)
                })
        };
        if let Err(e) = result {
            self.error = Some(format!("Không đổi được lịch quét: {e:#}").into());
        }
        self.refresh_schedule();
        cx.notify();
    }

    /// Select a folder by its path components (as far as the tree has them).
    fn select_by_names<'a>(
        &mut self,
        names: impl Iterator<Item = &'a str>,
        cx: &mut Context<Self>,
    ) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let mut selection = Vec::new();
        let mut node: &Node = &tree;
        for name in names {
            match node.children.iter().position(|c| c.name == name) {
                Some(i) => {
                    selection.push(i as u32);
                    node = &node.children[i];
                }
                None => break,
            }
        }
        self.selection = selection;
        self.marked.clear();
        self.column_scrolls.truncate(1);
        let last = self.column_count().saturating_sub(1);
        self.columns_scroll.scroll_to_item(last);
        cx.notify();
    }

    /// Number of columns to draw: the root, plus one for every selected
    /// directory that has something inside. With several rows picked, the
    /// last selected folder is not opened.
    fn column_count(&self) -> usize {
        let Some(tree) = &self.tree else { return 0 };
        let open_last = self.marked.len() <= 1;
        let mut count = 1;
        for k in 1..=self.selection.len() {
            if k == self.selection.len() && !open_last {
                break;
            }
            match tree.at(&self.selection[..k]) {
                Some(n) if n.kind == NodeKind::Dir && !n.children.is_empty() => count += 1,
                _ => break,
            }
        }
        count
    }

    fn select(&mut self, column: usize, index: u32, cx: &mut Context<Self>) {
        self.selection.truncate(column);
        self.column_scrolls.truncate(column + 1);
        self.selection.push(index);
        self.marked.clear();
        self.anchor = Some(index);
        let last = self.column_count().saturating_sub(1);
        self.columns_scroll.scroll_to_item(last);
        cx.notify();
    }

    /// Click on a row: plain selects it, Cmd adds or removes it, Shift picks
    /// the range from the last plain/Cmd click, like Finder.
    fn click_row(&mut self, column: usize, ix: u32, mods: Modifiers, cx: &mut Context<Self>) {
        let same_column = column + 1 == self.selection.len();
        let current = self.selection.get(column).copied();
        if mods.platform {
            let mut set = if same_column && !self.marked.is_empty() {
                std::mem::take(&mut self.marked)
            } else {
                current.into_iter().collect()
            };
            if !set.remove(&ix) {
                set.insert(ix);
            }
            let Some(&last) = (if set.contains(&ix) {
                Some(&ix)
            } else {
                set.last()
            }) else {
                // Cmd-click on the only selected row: nothing left selected here.
                self.selection.truncate(column);
                self.column_scrolls.truncate(column + 1);
                self.marked.clear();
                self.anchor = None;
                cx.notify();
                return;
            };
            self.select(column, last, cx);
            self.anchor = Some(ix);
            if set.len() > 1 {
                self.marked = set;
            }
        } else if mods.shift {
            let anchor = if same_column {
                self.anchor.or(current)
            } else {
                current
            }
            .unwrap_or(ix);
            self.select(column, ix, cx);
            self.anchor = Some(anchor);
            if anchor != ix {
                self.marked = (anchor.min(ix)..=anchor.max(ix)).collect();
            }
        } else {
            self.select(column, ix, cx);
        }
        let last = self.column_count().saturating_sub(1);
        self.columns_scroll.scroll_to_item(last);
    }

    /// Rows a context-menu action on row `ix` of `column` applies to: every
    /// picked row when `ix` is one of them, else just `ix`. Items without a
    /// real path ("(các mục nhỏ hơn)") are left out.
    fn menu_targets(&self, column: usize, ix: u32) -> Vec<Target> {
        let parent = &self.selection[..column.min(self.selection.len())];
        if parent.len() != column {
            return Vec::new();
        }
        let rows: Vec<u32> = if column + 1 == self.selection.len() && self.marked.contains(&ix) {
            self.marked.iter().copied().collect()
        } else {
            vec![ix]
        };
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        rows.into_iter()
            .filter_map(|ix| {
                let path = self.fs_path(parent, ix)?;
                let node = tree.at(parent)?.children.get(ix as usize)?;
                Some(Target {
                    ix,
                    path,
                    name: node.name.clone(),
                    size: node.size,
                })
            })
            .collect()
    }

    /// Filesystem path of a row: child `ix` of the folder at `parent`.
    fn fs_path(&self, parent: &[u32], ix: u32) -> Option<PathBuf> {
        let tree = self.tree.as_ref()?;
        let mut at = parent.to_vec();
        at.push(ix);
        if tree.at(&at)?.kind == NodeKind::Other {
            return None;
        }
        let mut p = self.root_path.clone();
        for name in tree.names_at(&at)? {
            p.push(name);
        }
        Some(p)
    }

    fn scan_now(&mut self, cx: &mut Context<Self>) {
        if self.scanning.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        // Estimate the total from the last scan of this root; without one,
        // the used disk space is an upper bound.
        let expected = match &self.source {
            Some(src) if src.info().root == self.root_key() => src.info().total_bytes,
            _ => self.disk.map_or(0, |d| d.used()),
        };
        self.scanning = Some(scanning::ScanState::new(progress.clone(), expected));
        self.error = None;
        cx.notify();

        let root = self.root_path.clone();
        let job = {
            let progress = progress.clone();
            cx.background_executor()
                .spawn(async move { diskusage_core::scan_and_save(&root, "manual", &progress) })
        };
        let finish = cx.spawn({
            let progress = progress.clone();
            async move |this, cx| {
                let result = job.await;
                this.update(cx, |this, cx| {
                    this.scanning = None;
                    match result {
                        Ok((info, tree)) => {
                            this.set_tree(tree, Source::Live(info));
                            this.refresh_changes();
                        }
                        Err(_) if progress_cancelled(&progress) => {}
                        Err(e) => this.error = Some(format!("Quét thất bại: {e:#}").into()),
                    }
                    this.disk = diskusage_core::volume::usage(&this.root_path);
                    cx.notify();
                })
                .ok();
            }
        });
        // Repaint the progress counters a few times per second while scanning.
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(320))
                    .await;
                let running = this
                    .update(cx, |this, cx| {
                        if let Some(scan) = &mut this.scanning {
                            scan.poll();
                        }
                        cx.notify();
                        this.scanning.is_some()
                    })
                    .unwrap_or(false);
                if !running {
                    break;
                }
            }
        });
        self.scan_tasks = vec![finish, tick];
    }

    /// Leave the scanning view right away. The walker stops reading at once,
    /// but a folder it is inside (e.g. one backed by iCloud) may take a while
    /// to return; that tail runs on in the background and is discarded, since
    /// `scan_and_save` saves nothing for a cancelled scan.
    pub(crate) fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(scan) = self.scanning.take() {
            scan.progress.cancel.store(true, Relaxed);
        }
        self.scan_tasks.clear();
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let title = match &self.tree {
            Some(tree) => format!("{} — {}", tree.name, format_bytes(tree.size)),
            None => self.root_path.to_string_lossy().into_owned(),
        };
        let subtitle = match &self.source {
            Some(src) => {
                let info = src.info();
                let at = info.started_at;
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .id("scan-time")
                            .child(format!("Quét {}", format_ago(at, now_unix())))
                            .tooltip(move |window, cx| {
                                Tooltip::new(format_time(at)).build(window, cx)
                            }),
                    )
                    .child("·")
                    .child(format!(
                        "mất {}",
                        format_duration(info.finished_at - info.started_at)
                    ))
            }
            None => h_flex().child("Chưa có dữ liệu — bấm Quét"),
        };

        h_flex()
            .px_5()
            .py_3()
            .gap_4()
            .border_b_1()
            .border_color(theme.border)
            .child(icons::drive(px(34.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(subtitle.text_sm().text_color(theme.muted_foreground))
                    .when_some(self.error.clone(), |el, e| {
                        el.child(div().text_xs().text_color(theme.danger).child(e))
                    }),
            )
            .when_some(self.disk, |el, disk| el.child(disk_gauge(disk, theme)))
    }

    /// Unified title bar, like Finder: traffic lights, app name, view
    /// switcher and the main actions share one row. `TitleBar` handles window
    /// dragging, double-click to zoom and the full-screen inset.
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let view_button = |id: &'static str, icon: Icon, tip: &'static str, view: View| {
            let on = self.view == view;
            // Selected segment is a raised light chip, like macOS segmented controls.
            let chip = if theme.is_dark() {
                theme.secondary_hover
            } else {
                white()
            };
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(32.))
                .h(px(24.))
                .rounded_md()
                .cursor_pointer()
                .when(on, |el| el.bg(chip).shadow_xs())
                .when(!on, |el| el.hover(|el| el.bg(theme.secondary_hover)))
                .child(icon.size(px(15.)).text_color(if on {
                    theme.primary
                } else {
                    theme.muted_foreground
                }))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.set_view(view, cx)))
        };
        let views = h_flex()
            .p_0p5()
            .gap_0p5()
            .rounded_lg()
            .bg(theme.secondary)
            .child(view_button(
                "view-browse",
                icons::columns(),
                "Duyệt thư mục",
                View::Browse,
            ))
            .child(view_button(
                "view-changes",
                icons::chart_columns(),
                "Thay đổi",
                View::Changes,
            ))
            .child(view_button(
                "view-cleanup",
                icons::sparkles(),
                "Dọn dẹp",
                View::Cleanup,
            ));

        let scan_label = match &self.scanning {
            Some(s) => format!("{}%", (s.fraction() * 100.).round() as u32),
            None => "Quét".into(),
        };

        TitleBar::new()
            .h(px(TITLE_BAR_HEIGHT))
            .bg(theme.background)
            .border_color(theme.border)
            .child(
                h_flex()
                    .size_full()
                    .pr_3()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Disk Usage"),
                    )
                    .child(div().flex_1())
                    .child(views)
                    .child(div().flex_1())
                    .child(
                        Button::new("settings")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .tooltip("Lịch tự quét")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("scan")
                            .primary()
                            .small()
                            // Fixed width: the label shows the progress while scanning
                            // and must not shift the title bar.
                            .w(px(84.))
                            .icon(IconName::Play)
                            .label(scan_label)
                            .loading(self.scanning.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.scan_now(cx))),
                    ),
            )
    }

    /// Move rows of the folder at `parent` to the Trash, then drop them from
    /// the tree shown (the stored snapshots are left as they were).
    fn trash(&mut self, parent: &[u32], targets: &[Target], cx: &mut Context<Self>) {
        let ctx = trash_context();
        let mut removed = Vec::new();
        let mut failed = Vec::new();
        let home = home_dir();
        for t in targets {
            if cleanup::protects(&t.path, &home) {
                failed.push(format!("{}: chứa dữ liệu trình duyệt", t.name));
                continue;
            }
            match ctx.delete(&t.path) {
                Ok(()) => removed.push(t),
                Err(e) => failed.push(format!("{}: {e}", t.name)),
            }
        }
        self.error = (!failed.is_empty())
            .then(|| format!("Không chuyển được vào Thùng rác — {}", failed.join("; ")).into());
        // The tree may have been reloaded meanwhile: only drop rows whose path
        // is still the one moved. Highest index first keeps the others valid.
        let mut gone: Vec<u32> = removed
            .iter()
            .filter(|t| self.fs_path(parent, t.ix).as_deref() == Some(t.path.as_path()))
            .map(|t| t.ix)
            .collect();
        gone.sort_unstable_by(|a, b| b.cmp(a));
        if let Some(tree) = self.tree.as_mut()
            && !gone.is_empty()
        {
            let tree = Arc::make_mut(tree);
            let mut at = parent.to_vec();
            for &ix in &gone {
                at.push(ix);
                tree.remove_at(&at);
                at.pop();
            }
            let column = parent.len();
            if let Some(sel) = self.selection.get(column).copied() {
                if gone.contains(&sel) {
                    self.selection.truncate(column);
                } else {
                    self.selection[column] = sel - gone.iter().filter(|&&g| g < sel).count() as u32;
                }
            }
            self.marked.clear();
            self.anchor = None;
            self.column_scrolls.truncate(column + 1);
        }
        self.refresh_cleanup();
        self.disk = diskusage_core::volume::usage(&self.root_path);
        cx.notify();
    }

    /// Move findings of the cleanup tab (paths relative to the root) to the
    /// Trash, then drop them from the tree shown. The browser keeps the
    /// folder it had selected, as far as it still exists.
    fn trash_rel_paths(&mut self, rels: &[String], cx: &mut Context<Self>) {
        let ctx = trash_context();
        let home = home_dir();
        let mut removed = Vec::new();
        let mut failed = Vec::new();
        for rel in rels {
            let path = self.root_path.join(rel);
            if cleanup::protects(&path, &home) {
                failed.push(format!("{rel}: chứa dữ liệu trình duyệt"));
                continue;
            }
            match ctx.delete(&path) {
                Ok(()) => removed.push(rel),
                Err(e) => failed.push(format!("{rel}: {e}")),
            }
        }
        self.error = (!failed.is_empty())
            .then(|| format!("Không chuyển được vào Thùng rác — {}", failed.join("; ")).into());
        if let Some(tree) = self.tree.as_mut()
            && !removed.is_empty()
        {
            let keep: Vec<String> = tree
                .names_at(&self.selection)
                .map(|v| v.into_iter().map(String::from).collect())
                .unwrap_or_default();
            let tree = Arc::make_mut(tree);
            for rel in &removed {
                if let Some(at) = index_path(tree, rel.split('/')) {
                    tree.remove_at(&at);
                }
            }
            self.selection = index_path_prefix(tree, keep.iter().map(String::as_str));
            self.marked.clear();
            self.anchor = None;
            self.column_scrolls.truncate(1);
        }
        for rel in &removed {
            self.cleanup.picked.remove(*rel);
        }
        self.refresh_cleanup();
        self.disk = diskusage_core::volume::usage(&self.root_path);
        cx.notify();
    }

    fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        if view == View::Changes {
            self.refresh_changes();
        }
        cx.notify();
    }

    fn render_column(&self, column: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count = self
            .tree
            .as_ref()
            .and_then(|t| t.at(&self.selection[..column]))
            .map_or(0, |n| n.children.len());
        let scroll = &self.column_scrolls[column];
        div()
            .relative()
            .flex_none()
            .w(px(COLUMN_WIDTH))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .p_1()
            .child(
                uniform_list(
                    ("column", column),
                    count,
                    cx.processor(move |this, range, _, cx| this.render_items(column, range, cx)),
                )
                .track_scroll(scroll)
                .size_full(),
            )
            .vertical_scrollbar(scroll)
    }

    fn render_items(
        &mut self,
        column: usize,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(tree) = self.tree.clone() else {
            return Vec::new();
        };
        let Some(parent) = tree.at(&self.selection[..column]) else {
            return Vec::new();
        };
        let selected_here = self.selection.get(column).copied();
        // The active (rightmost) selection gets the strong highlight, its
        // ancestors in earlier columns a quiet one, like Finder.
        let is_active_column = column + 1 == self.selection.len();
        let home = home_dir();

        range
            .filter_map(|ix| {
                let node = parent.children.get(ix)?;
                let selected = selected_here == Some(ix as u32);
                let active = is_active_column && (selected || self.marked.contains(&(ix as u32)));
                let selected = selected || active;
                let fg = theme.foreground;
                let muted = theme.muted_foreground;
                let has_children = node.kind == NodeKind::Dir && !node.children.is_empty();
                // "(các mục nhỏ hơn)" is not a real path: no menu for it.
                let fs_path = self.fs_path(&self.selection[..column], ix as u32);
                let suggested = fs_path
                    .as_ref()
                    .and_then(|p| p.strip_prefix(&self.root_path).ok())
                    .and_then(|rel| self.cleanup.by_path.get(rel.to_str()?))
                    .copied();
                let locked = fs_path
                    .as_ref()
                    .is_some_and(|p| cleanup::is_browser_data_path(p, &home));

                let row = h_flex()
                    .id(ix)
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .text_sm()
                    // Always reserve the border so selecting doesn't shift the row.
                    .border_1()
                    .border_color(transparent_black())
                    .when(active, |el| {
                        el.border_color(theme.primary)
                            .bg(theme.primary.opacity(0.08))
                    })
                    .when(selected && !active, |el| el.bg(theme.list_active))
                    .when(!selected, |el| el.hover(|el| el.bg(theme.list_hover)))
                    .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                        this.click_row(column, ix as u32, e.modifiers(), cx)
                    }))
                    .child(icons::for_kind(node.kind, px(18.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(if node.kind == NodeKind::Other {
                                muted
                            } else {
                                fg
                            })
                            .child(node.name.clone()),
                    )
                    .when_some(suggested, |el, safety| {
                        let color = cleaning::safety_color(safety, &theme);
                        el.child(
                            div()
                                .flex_none()
                                .px_1p5()
                                .rounded_sm()
                                .text_xs()
                                .bg(color.opacity(0.12))
                                .text_color(color)
                                .child(cleaning::safety_badge(safety)),
                        )
                    })
                    .when(locked, |el| {
                        el.child(
                            div()
                                .id(("lock", ix))
                                .flex_none()
                                .child(icons::lock().size(px(12.)).text_color(muted))
                                .tooltip(|window, cx| {
                                    Tooltip::new("Dữ liệu trình duyệt — được bảo vệ")
                                        .build(window, cx)
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex_none()
                            .text_color(muted)
                            .child(format_bytes(node.size)),
                    )
                    .child(div().flex_none().w(px(14.)).when(has_children, |el| {
                        el.child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                    }));
                if fs_path.is_none() {
                    return Some(row.into_any_element());
                }
                let this = cx.entity().downgrade();
                let parent_at = self.selection[..column].to_vec();
                Some(
                    row.context_menu(move |menu, _, cx| {
                        let Some(view) = this.upgrade() else {
                            return menu;
                        };
                        let targets = view.read(cx).menu_targets(column, ix as u32);
                        if targets.is_empty() {
                            return menu;
                        }
                        let n = targets.len();
                        let paths: Vec<PathBuf> = targets.iter().map(|t| t.path.clone()).collect();
                        let home = home_dir();
                        let blocked = paths.iter().any(|p| cleanup::protects(p, &home));
                        let (this, parent_at) = (this.clone(), parent_at.clone());
                        menu.item(
                            PopupMenuItem::new(if n > 1 {
                                format!("Mở {n} mục trong Finder")
                            } else {
                                "Mở trong Finder".into()
                            })
                            .icon(icons::finder())
                            .on_click(move |_, _, _| reveal_in_finder(&paths)),
                        )
                        .separator()
                        .when(blocked, |menu| {
                            menu.item(
                                PopupMenuItem::new("Được bảo vệ: chứa dữ liệu trình duyệt")
                                    .icon(icons::lock())
                                    .disabled(true),
                            )
                        })
                        .when(!blocked, |menu| {
                            menu.item(
                                PopupMenuItem::new(if n > 1 {
                                    format!("Chuyển {n} mục vào Thùng rác")
                                } else {
                                    "Chuyển vào Thùng rác".into()
                                })
                                .icon(icons::trash())
                                .on_click(move |_, window, cx| {
                                    confirm_trash(
                                        this.clone(),
                                        parent_at.clone(),
                                        targets.clone(),
                                        window,
                                        cx,
                                    )
                                }),
                            )
                        })
                    })
                    .into_any_element(),
                )
            })
            .collect()
    }
}

impl Render for DiskUsage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let needed = self.column_count();
        while self.column_scrolls.len() < needed {
            self.column_scrolls.push(UniformListScrollHandle::new());
        }
        let columns: Vec<_> = (0..self.column_count())
            .map(|k| self.render_column(k, cx).into_any_element())
            .collect();
        let theme = cx.theme();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ScanNow, _, cx| this.scan_now(cx)))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.render_title_bar(cx))
            .child(self.render_header(cx))
            .when(
                self.scanning.is_none() && self.access.needs_banner(),
                |el| el.child(self.render_access_banner(cx)),
            )
            .when(self.scanning.is_some(), |el| {
                el.child(div().flex_1().min_h_0().child(self.render_scanning(cx)))
            })
            .when(
                self.scanning.is_none() && self.view == View::Changes,
                |el| el.child(div().flex_1().min_h_0().child(self.render_changes(cx))),
            )
            .when(
                self.scanning.is_none() && self.view == View::Cleanup,
                |el| el.child(div().flex_1().min_h_0().child(self.render_cleanup(cx))),
            )
            .when(self.scanning.is_none() && self.view == View::Browse, |el| {
                el.child(
                    // The scrollbar sits on this non-scrolling frame so it stays
                    // put while the columns move under it.
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(
                            h_flex()
                                .id("columns")
                                .size_full()
                                .items_start()
                                .overflow_x_scroll()
                                // Vertical wheel input belongs to the columns' lists; without
                                // this GPUI turns it into horizontal scrolling here.
                                .restrict_scroll_to_axis()
                                .track_scroll(&self.columns_scroll)
                                .children(columns),
                        )
                        .horizontal_scrollbar(&self.columns_scroll),
                )
            })
    }
}

/// System accent blue (Apple's systemBlue) for everything "primary".
fn apply_mac_accent(cx: &mut App) {
    // `Theme::update` keeps the component tokens (used by Button etc.) in sync
    // with the colours; writing through `global_mut` would only change colours.
    Theme::update(cx, |theme| {
        let accent: Hsla = if theme.is_dark() {
            rgb(0x0a84ff)
        } else {
            rgb(0x007aff)
        }
        .into();
        let hover = Hsla {
            l: accent.l * 0.92,
            ..accent
        };
        let pressed = Hsla {
            l: accent.l * 0.84,
            ..accent
        };
        theme.primary = accent;
        theme.primary_hover = hover;
        theme.primary_active = pressed;
        theme.primary_foreground = white();
        theme.button_primary = accent;
        theme.button_primary_hover = hover;
        theme.button_primary_active = pressed;
        theme.button_primary_foreground = white();
        theme.ring = accent;
        theme.blue = accent;
        theme.list_active_border = accent;
        // Show scrollbars while the pointer is over a scroll area.
        theme.scrollbar_mode = ScrollbarMode::Hover;
    });
    // The component theme gives scrollbars no transition (they'd vanish
    // instantly); give them a quick fade-in and a gradual fade-out. Patched
    // on the base theme it projects to, after every `Theme::update`.
    let base = gpui_kit::base::Theme::global_mut(cx);
    base.scrollbar = base.scrollbar.clone().with_motion(
        ScrollbarMotion::default()
            .with_idle(Duration::from_millis(500))
            .with_enter(Duration::from_millis(150))
            .with_exit(Duration::from_millis(700)),
    );
}

fn progress_cancelled(p: &Progress) -> bool {
    p.cancel.load(Relaxed)
}

/// Ring showing how full the whole disk is, with used / free figures.
/// Turns orange from 80% and red from 90% used.
fn disk_gauge(disk: diskusage_core::volume::VolumeUsage, theme: &Theme) -> impl IntoElement {
    let frac = disk.used_fraction().clamp(0.0, 1.0);
    let level = if frac >= 0.9 {
        theme.danger
    } else if frac >= 0.8 {
        theme.warning
    } else {
        theme.primary
    };
    h_flex()
        .flex_none()
        .gap_3()
        .child(
            v_flex()
                .items_end()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!(
                            "{} / {}",
                            format_bytes(disk.used()),
                            format_bytes(disk.total)
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if frac >= 0.9 {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        })
                        .child(format!("Còn trống {}", format_bytes(disk.available))),
                ),
        )
        .child(
            div()
                .relative()
                .size(px(46.))
                .child(scanning::ring(frac, 5., level, level.opacity(0.15)))
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(level)
                        .child(format!("{}%", (frac * 100.).round() as u32)),
                ),
        )
}

fn trash_context() -> trash::TrashContext {
    let mut ctx = trash::TrashContext::default();
    use trash::macos::{DeleteMethod, TrashContextExtMacos as _};
    // Finder's AppleScript route would ask for Automation access.
    ctx.set_delete_method(DeleteMethod::NsFileManager);
    ctx
}

/// Child indices leading to the node at `names`, if all of it exists.
fn index_path<'a>(tree: &Node, names: impl Iterator<Item = &'a str>) -> Option<Vec<u32>> {
    let mut at = Vec::new();
    let mut node = tree;
    for name in names {
        let i = node.children.iter().position(|c| c.name == name)?;
        at.push(i as u32);
        node = &node.children[i];
    }
    Some(at)
}

/// Child indices along `names`, as far as the tree still has them.
fn index_path_prefix<'a>(tree: &Node, names: impl Iterator<Item = &'a str>) -> Vec<u32> {
    let mut at = Vec::new();
    let mut node = tree;
    for name in names {
        match node.children.iter().position(|c| c.name == name) {
            Some(i) => {
                at.push(i as u32);
                node = &node.children[i];
            }
            None => break,
        }
    }
    at
}

/// A row a context-menu action applies to.
#[derive(Clone)]
struct Target {
    ix: u32,
    path: PathBuf,
    name: String,
    size: u64,
}

fn reveal_in_finder(paths: &[PathBuf]) {
    let _ = std::process::Command::new("open")
        .arg("-R")
        .args(paths)
        .spawn();
}

/// Ask before moving files or folders to the Trash.
fn confirm_trash(
    this: WeakEntity<DiskUsage>,
    parent: Vec<u32>,
    targets: Vec<Target>,
    window: &mut Window,
    cx: &mut App,
) {
    let total: u64 = targets.iter().map(|t| t.size).sum();
    let title = match targets.as_slice() {
        [one] => format!("Chuyển \u{201c}{}\u{201d} vào Thùng rác?", one.name),
        many => format!("Chuyển {} mục vào Thùng rác?", many.len()),
    };
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (this, parent, targets) = (this.clone(), parent.clone(), targets.clone());
        alert
            .title(title.clone())
            .description(format!(
                "{} sẽ được chuyển vào Thùng rác. Bạn có thể khôi phục lại từ Thùng rác; \
                 dung lượng chỉ được giải phóng khi dọn sạch Thùng rác.",
                format_bytes(total)
            ))
            .ok_text("Chuyển vào Thùng rác")
            .ok_variant(ButtonVariant::Danger)
            .cancel_text("Huỷ")
            .show_cancel(true)
            .on_ok(move |_, _, cx| {
                if let Some(this) = this.upgrade() {
                    this.update(cx, |this, cx| this.trash(&parent, &targets, cx));
                }
                true
            })
    });
}

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            Theme::sync_system_appearance(None, cx);
            apply_mac_accent(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-r", ScanNow, None),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![Menu {
                name: "Disk Usage".into(),
                items: vec![
                    MenuItem::action("Quét", ScanNow),
                    MenuItem::action("Thoát", Quit),
                ],
                disabled: false,
            }]);
            cx.on_window_closed(|cx, _| cx.quit()).detach();

            let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(760.), px(480.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Disk Usage".into()),
                        // Centre the traffic lights in the taller title bar.
                        traffic_light_position: Some(point(px(18.), px(19.))),
                        ..TitleBar::title_bar_options()
                    }),
                    // Our title bar moves the window itself (see TitleBar::window_options).
                    ..TitleBar::window_options()
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| DiskUsage::new(window, cx));
                    let focus = view.read(cx).focus.clone();
                    focus.focus(window, cx);
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
