use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use diskusage_core::{
    Baseline, Node, Progress, SnapshotInfo, Store, cleanup, format_bytes, home_dir, schedule,
};
use gpui_kit::component::scroll::{ScrollbarMode, ScrollbarMotion};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

mod access;
mod browse;
mod changes;
mod cleaning;
mod disk;
mod icons;
mod scanning;
mod settings;
mod ui;
use settings::ScheduleDraft;
use ui::{Palette, Pill, palette};

actions!(disk_usage, [Quit, ScanNow, Back]);

const WINDOW: Size<Pixels> = size(px(420.), px(600.));
const WINDOW_MIN: Size<Pixels> = size(px(400.), px(580.));
const TITLE_BAR_HEIGHT: f32 = 54.;
const NAV_HEIGHT: f32 = 84.;
/// Screens stay this narrow in a wider window.
const CONTENT_WIDTH: f32 = 560.;
/// Where our own keys apply.
const KEY_CONTEXT: &str = "DiskUsage";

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
    Disk,
    Browse,
    Changes,
    Cleanup,
}

/// What fills the window. Everything but `View` hides the current tab.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Scanning,
    Schedule,
    Access,
    /// No scan yet.
    Empty,
    View(View),
}

/// How the next screen comes in.
#[derive(Clone, Copy)]
enum Slide {
    /// Deeper: from the right.
    Push,
    /// Back: from the left.
    Pop,
    Fade,
}

/// Items waiting for the user to confirm moving them to the Trash.
struct Ask {
    /// Path relative to the root, and size.
    items: Vec<(String, u64)>,
    /// How many are in the "look first" tier.
    review: usize,
}

struct DiskUsage {
    root_path: PathBuf,
    tree: Option<Arc<Node>>,
    source: Option<Source>,
    /// The four largest folders of the root. Fixed until the next scan, so
    /// each keeps its colour when something is trashed.
    top: Vec<String>,
    view: View,
    /// Child indices of the folder shown in the browser.
    path: Vec<u32>,
    /// Rows picked in that folder.
    marked: BTreeSet<u32>,
    /// Where a Shift-click range starts.
    anchor: Option<u32>,
    /// Scroll state per depth, so going back lands where the user was.
    row_scrolls: Vec<UniformListScrollHandle>,
    scanning: Option<scanning::ScanState>,
    /// Capacity of the disk holding the root.
    disk: Option<diskusage_core::volume::VolumeUsage>,
    error: Option<SharedString>,
    focus: FocusHandle,
    baseline: Baseline,
    changes: Option<changes::Changes>,
    /// The list of changes on screen: `true` for what grew.
    delta_list: Option<bool>,
    delta_scroll: ScrollHandle,
    /// Point of the chart under the pointer, and where the chart is drawn.
    chart_hover: Option<usize>,
    chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    cleanup: cleaning::CleanupState,
    /// Hours of the installed launchd schedule.
    schedule_hours: Option<Vec<u32>>,
    last_scheduled: Option<SnapshotInfo>,
    /// Unsaved edits; the schedule screen is open while this is set.
    schedule_draft: Option<ScheduleDraft>,
    access: access::AccessState,
    ask: Option<Ask>,
    /// Bumped on every screen change, to restart the transition.
    screen_seq: u64,
    slide: Slide,
    /// The running scan's tasks; dropping them abandons the scan in the UI.
    scan_tasks: Vec<Task<()>>,
    /// Picks up scheduled scans and disk usage while the app is open.
    _poll: Option<Task<()>>,
}

impl DiskUsage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Follow light/dark switches and keep our colours afterwards.
        cx.observe_window_appearance(window, |_, window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            apply_theme(cx);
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
            top: Vec::new(),
            view: View::Disk,
            path: Vec::new(),
            marked: BTreeSet::new(),
            anchor: None,
            row_scrolls: vec![UniformListScrollHandle::new()],
            scanning: None,
            disk: diskusage_core::volume::usage(&home_dir()),
            error: None,
            focus: cx.focus_handle(),
            baseline: Baseline::Previous,
            changes: None,
            delta_list: None,
            delta_scroll: ScrollHandle::new(),
            chart_hover: None,
            chart_bounds: Rc::default(),
            cleanup: cleaning::CleanupState::default(),
            schedule_hours: None,
            last_scheduled: None,
            schedule_draft: None,
            access: access::AccessState::new(),
            ask: None,
            screen_seq: 0,
            slide: Slide::Fade,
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

    fn screen(&self) -> Screen {
        if self.scanning.is_some() {
            Screen::Scanning
        } else if self.schedule_draft.is_some() {
            Screen::Schedule
        } else if self.access.needs_screen() {
            Screen::Access
        } else if self.tree.is_none() {
            Screen::Empty
        } else {
            Screen::View(self.view)
        }
    }

    /// Redraw with the screen coming in from `slide`.
    fn go(&mut self, slide: Slide, cx: &mut Context<Self>) {
        self.slide = slide;
        self.screen_seq += 1;
        cx.notify();
    }

    /// Open a tab; clicking the current one returns to its first screen.
    fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view == view {
            self.path.clear();
            self.delta_list = None;
            self.cleanup.open = None;
        }
        self.view = view;
        self.clear_marks();
        if view == View::Changes {
            self.refresh_changes();
        }
        self.go(Slide::Fade, cx);
    }

    /// Whether the current screen has one behind it.
    fn can_go_back(&self) -> bool {
        match self.screen() {
            Screen::Schedule => true,
            Screen::View(View::Browse) => !self.path.is_empty(),
            Screen::View(View::Changes) => self.delta_list.is_some(),
            Screen::View(View::Cleanup) => self.cleanup.open.is_some(),
            _ => false,
        }
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if !self.can_go_back() {
            return;
        }
        match self.screen() {
            Screen::Schedule => self.schedule_draft = None,
            Screen::View(View::Browse) => {
                self.path.pop();
                self.clear_marks();
            }
            Screen::View(View::Changes) => self.delta_list = None,
            _ => self.cleanup.open = None,
        }
        self.go(Slide::Pop, cx);
    }

    /// Escape: close the topmost thing, one at a time.
    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.ask.take().is_some() {
            cx.notify();
        } else if self.scanning.is_some() {
            // Stopping a scan takes the button: a stray key must not lose it.
        } else if !self.marked.is_empty() {
            self.clear_marks();
            cx.notify();
        } else {
            self.go_back(cx);
        }
    }

    fn clear_marks(&mut self) {
        self.marked.clear();
        self.anchor = None;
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
        let shown = self.shown_names();
        self.path = index_path_prefix(&tree, shown.iter().map(String::as_str));
        self.clear_marks();
        self.top = disk::largest_folders(&tree);
        self.tree = Some(Arc::new(tree));
        self.source = Some(source);
        self.refresh_cleanup();
    }

    /// Names of the folders down to the one shown in the browser.
    fn shown_names(&self) -> Vec<String> {
        self.tree
            .as_ref()
            .and_then(|t| t.names_at(&self.path))
            .map(|v| v.into_iter().map(String::from).collect())
            .unwrap_or_default()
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
        self.go(Slide::Fade, cx);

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
                    this.go(Slide::Fade, cx);
                })
                .ok();
            }
        });
        // Repaint the counters a few times per second; between new folders the
        // conveyor stands still and asks for no frames of its own.
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(320))
                    .await;
                let running = this
                    .update(cx, |this, cx| {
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
        self.go(Slide::Fade, cx);
    }

    /// Ask before moving `items` to the Trash, unless one of them holds
    /// browser data.
    fn ask_trash(&mut self, items: Vec<(String, u64)>, review: usize, cx: &mut Context<Self>) {
        if items.is_empty() || items.iter().any(|(rel, _)| self.is_protected(rel)) {
            return;
        }
        self.ask = Some(Ask { items, review });
        cx.notify();
    }

    /// Whether the item holds, or is part of, browser data.
    fn is_protected(&self, rel: &str) -> bool {
        cleanup::protects(&self.root_path.join(rel), &home_dir())
    }

    /// Move items (paths relative to the root) to the Trash, then drop them
    /// from the tree shown; the stored snapshots are left as they were. The
    /// browser stays in its folder, as far as that still exists.
    fn trash_rel_paths(&mut self, rels: &[String], cx: &mut Context<Self>) {
        let ctx = trash_context();
        let mut removed = Vec::new();
        let mut failed = Vec::new();
        for rel in rels {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            let path = self.root_path.join(rel);
            if self.is_protected(rel) {
                failed.push(format!("{name} (chứa dữ liệu trình duyệt)"));
            } else if path.symlink_metadata().is_err() {
                failed.push(format!("{name} (không còn ở đó, hãy quét lại)"));
            } else if let Err(e) = ctx.delete(&path) {
                failed.push(format!("{name} ({})", trash_reason(&e)));
            } else {
                removed.push(rel);
            }
        }
        self.error = (!failed.is_empty())
            .then(|| format!("Không chuyển được vào Thùng rác: {}", failed.join("; ")).into());
        let shown = self.shown_names();
        if let Some(tree) = self.tree.as_mut()
            && !removed.is_empty()
        {
            let tree = Arc::make_mut(tree);
            for rel in &removed {
                if let Some(at) = index_path(tree, rel.split('/')) {
                    tree.remove_at(&at);
                }
            }
            self.path = index_path_prefix(tree, shown.iter().map(String::as_str));
            self.clear_marks();
        }
        self.refresh_cleanup();
        self.disk = diskusage_core::volume::usage(&self.root_path);
        cx.notify();
    }

    /// Unified title bar: traffic lights, back, the centred title and the
    /// schedule button. `TitleBar` handles window dragging, double-click to
    /// zoom and the full-screen inset.
    fn render_title_bar(&self, screen: Screen, p: &Palette, cx: &mut Context<Self>) -> Div {
        let p = *p;
        let (title, note): (SharedString, Option<String>) = match screen {
            Screen::Scanning => ("Đang quét…".into(), None),
            Screen::Schedule => ("Lịch tự quét".into(), None),
            Screen::Access => ("".into(), None),
            Screen::View(View::Browse) => match self.folder() {
                Some(f) if self.path.is_empty() => {
                    ("Thư mục home".into(), Some(format_bytes(f.size)))
                }
                Some(f) => (f.name.clone().into(), Some(format_bytes(f.size))),
                None => ("Duyệt".into(), None),
            },
            Screen::View(View::Changes) => ("Thay đổi".into(), None),
            Screen::View(View::Cleanup) => ("Dọn dẹp".into(), None),
            Screen::Empty | Screen::View(View::Disk) => ("Disk Usage".into(), None),
        };
        let back = self.can_go_back().then(|| {
            if screen == Screen::View(View::Browse) {
                let names = self.shown_names();
                let parent = match names.len() {
                    0 | 1 => "Home".to_string(),
                    n => names[n - 2].clone(),
                };
                h_flex()
                    .id("back")
                    .h(px(28.))
                    .max_w(px(92.))
                    .pl(px(7.))
                    .pr(px(11.))
                    .gap(px(4.))
                    .rounded(px(14.))
                    .bg(p.raise)
                    .shadow(ui::chip_shadow(&p))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(move |el| el.bg(p.raise.blend(p.hover)))
                    .tab_index(0)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(p.accent))
                    .aria_label(format!("Quay lại {parent}"))
                    .child(icons::back().size(px(12.)).text_color(p.ink))
                    .child(div().min_w_0().truncate().child(parent))
            } else {
                ui::round("back", icons::back(), &p).aria_label("Quay lại")
            }
            .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)))
        });
        let schedule = matches!(screen, Screen::View(_) | Screen::Empty).then(|| {
            ui::round("schedule", icons::clock(), &p)
                .aria_label("Lịch tự quét")
                .tooltip(|window, cx| Tooltip::new("Lịch tự quét").build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| this.open_schedule(cx)))
        });

        div()
            .relative()
            .flex_none()
            .h(px(TITLE_BAR_HEIGHT))
            // Centred on the window, not between the controls.
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .line_height(px(16.))
                    .child(
                        div()
                            .max_w(px(150.))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when_some(note, |el, note| {
                        el.child(div().text_size(px(11.5)).text_color(p.muted).child(note))
                    }),
            )
            .child(
                TitleBar::new()
                    .h(px(TITLE_BAR_HEIGHT))
                    .bg(transparent_black())
                    .border_color(transparent_black())
                    .child(
                        h_flex()
                            .size_full()
                            .pl(px(6.))
                            .pr(px(14.))
                            .children(back)
                            .child(div().flex_1())
                            .children(schedule),
                    ),
            )
    }

    /// Bottom bar: the four tabs around the scan button.
    fn render_nav(&self, screen: Screen, p: &Palette, cx: &mut Context<Self>) -> Div {
        let p = *p;
        let scanning = screen == Screen::Scanning;
        let tab = |id: &'static str, icon: component::Icon, label: &'static str, view: View| {
            let on = !scanning && self.view == view;
            let color = if on { p.ink } else { p.muted };
            v_flex()
                .id(id)
                .flex_1()
                .h(px(58.))
                .items_center()
                .justify_center()
                .gap(px(4.))
                .rounded(px(16.))
                .text_size(px(11.5))
                .text_color(color)
                .border_1()
                .border_color(transparent_black())
                .role(Role::Tab)
                .aria_selected(on)
                .aria_label(label)
                .when(on, |el| el.font_weight(FontWeight::SEMIBOLD))
                .when(scanning, |el| el.opacity(0.38))
                .when(!scanning, |el| {
                    el.cursor_pointer()
                        .hover(move |el| el.bg(p.hover))
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(p.accent))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_view(view, cx)))
                })
                .child(icon.size(px(21.)).text_color(color))
                .child(label)
        };
        let (icon, tip) = if scanning {
            (icons::stop(), "Dừng quét")
        } else {
            (icons::play(), "Quét")
        };
        let scan = div()
            .id("scan")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(58.))
            .mx(px(9.))
            .rounded_full()
            .bg(p.main)
            .shadow(ui::pop_shadow(&p))
            .cursor_pointer()
            .hover(move |el| el.bg(p.main_hover))
            .tab_index(0)
            .border_2()
            .border_color(transparent_black())
            .focus_visible(move |el| el.border_color(p.accent))
            .aria_label(tip)
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                if scanning {
                    this.cancel_scan(cx)
                } else {
                    this.scan_now(cx)
                }
            }))
            .child(icon.size(px(22.)).text_color(p.on_main));
        bottom_bar(&p)
            .px(px(12.))
            .child(tab("tab-disk", icons::nav_disk(), "Ổ đĩa", View::Disk))
            .child(tab(
                "tab-browse",
                icons::nav_browse(),
                "Duyệt",
                View::Browse,
            ))
            .child(scan)
            .child(tab(
                "tab-changes",
                icons::nav_changes(),
                "Thay đổi",
                View::Changes,
            ))
            .child(tab(
                "tab-cleanup",
                icons::nav_cleanup(),
                "Dọn dẹp",
                View::Cleanup,
            ))
    }

    fn render_error(&self, error: SharedString, p: &Palette, cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_none()
            .mx(px(16.))
            .mb(px(8.))
            .py(px(7.))
            .pl(px(14.))
            .pr(px(8.))
            .gap(px(8.))
            .rounded(px(14.))
            .bg(p.red_soft)
            .text_color(p.red_text)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .child(div().flex_1().min_w_0().line_clamp(3).child(error))
            .child(
                div()
                    .id("error-close")
                    .flex_none()
                    .p(px(5.))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|el| el.opacity(0.6))
                    .aria_label("Đóng thông báo")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.error = None;
                        cx.notify();
                    }))
                    .child(icons::close().size(px(12.)).text_color(p.red_text)),
            )
    }

    /// Sheet asking to confirm a move to the Trash.
    fn render_ask(&self, ask: &Ask, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let total: u64 = ask.items.iter().map(|(_, size)| size).sum();
        let title = match ask.items.as_slice() {
            [(rel, _)] => format!(
                "Chuyển \u{201c}{}\u{201d} vào Thùng rác?",
                rel.rsplit('/').next().unwrap_or(rel)
            ),
            many => format!("Chuyển {} mục vào Thùng rác?", many.len()),
        };
        let mut text = format!(
            "Bạn có thể khôi phục lại. {} chỉ được giải phóng khi dọn sạch Thùng rác.",
            format_bytes(total)
        );
        if ask.review > 0 {
            text.push_str(&format!(
                " Có {} mục thuộc nhóm \u{201c}Cần xem lại\u{201d}.",
                ask.review
            ));
        }
        let sheet = v_flex()
            .id("sheet")
            .occlude()
            .w_full()
            .max_w(px(CONTENT_WIDTH))
            .p(px(22.))
            .rounded(px(18.))
            .bg(p.card)
            .shadow(ui::pop_shadow(p))
            .text_center()
            .role(Role::AlertDialog)
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(div().mt(px(7.)).mb(px(18.)).text_color(p.muted).child(text))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        ui::pill("ask-no", "Huỷ", Pill::Raised, p)
                            .flex_1()
                            .h(px(40.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ask = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        ui::trash_pill("ask-yes", p)
                            .h(px(40.))
                            .w(relative(0.62))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ask) = this.ask.take() {
                                    let rels: Vec<String> =
                                        ask.items.into_iter().map(|(rel, _)| rel).collect();
                                    this.trash_rel_paths(&rels, cx);
                                }
                            })),
                    ),
            );
        div()
            .id("ask")
            .occlude()
            .absolute()
            .inset_0()
            .p(px(12.))
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .bg(black().opacity(if p.dark { 0.55 } else { 0.3 }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.ask = None;
                cx.notify();
            }))
            .child(
                sheet
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .with_animation(
                        "sheet-in",
                        Animation::new(Duration::from_millis(240)).with_easing(ease_out_quint()),
                        |el, delta| el.mb(px(-40. * (1. - delta))).opacity(delta),
                    ),
            )
    }
}

/// Frame of the bar at the bottom of the window.
fn bottom_bar(p: &Palette) -> Div {
    h_flex()
        .flex_none()
        .h(px(NAV_HEIGHT))
        .border_t_1()
        .border_color(p.line)
        .bg(p.win_bottom)
}

/// Count and size at the start of the bar shown while things are picked.
fn pick_summary(title: String, bytes: u64, p: &Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .w_full()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(p.muted)
                .child(format_bytes(bytes)),
        )
}

impl Render for DiskUsage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let screen = self.screen();
        // The focused button went away with its screen: keep the keys working.
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        self.row_scrolls
            .resize_with(self.path.len() + 1, UniformListScrollHandle::new);
        let body = match screen {
            Screen::Scanning => self.render_scanning(&p, window, cx),
            Screen::Schedule => self.render_schedule(&p, cx),
            Screen::Access => self.render_access(&p, cx),
            Screen::Empty => ui::message(
                ui::Emblem::Folder,
                "Chưa có lần quét nào",
                "Bấm nút Quét ở giữa thanh dưới để biết thứ gì đang chiếm chỗ.",
                &p,
            )
            .into_any_element(),
            Screen::View(View::Disk) => self.render_disk(&p, window, cx),
            Screen::View(View::Browse) => self.render_browse(&p, cx),
            Screen::View(View::Changes) => self.render_changes(&p, cx),
            Screen::View(View::Cleanup) => self.render_cleanup(&p, cx),
        };
        let from = match self.slide {
            Slide::Push => 34.,
            Slide::Pop => -34.,
            Slide::Fade => 0.,
        };
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .justify_center()
            .child(div().w_full().max_w(px(CONTENT_WIDTH)).h_full().child(body))
            .with_animation(
                ("screen", self.screen_seq),
                Animation::new(Duration::from_millis(240)).with_easing(ease_out_quint()),
                move |el, delta| el.opacity(delta).left(px(from * (1. - delta))),
            );
        let bottom = match screen {
            Screen::Schedule | Screen::Access => None,
            Screen::View(View::Browse) if !self.marked.is_empty() => {
                Some(self.render_browse_picks(&p, cx))
            }
            Screen::View(View::Cleanup)
                if self.cleanup.open.is_some() && !self.cleanup.picked.is_empty() =>
            {
                Some(self.render_cleanup_picks(&p, cx))
            }
            _ => Some(self.render_nav(screen, &p, cx)),
        };
        let error = self
            .error
            .clone()
            .filter(|_| matches!(screen, Screen::View(_) | Screen::Empty));

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .bg(linear_gradient(
                180.,
                linear_color_stop(p.win_top, ui::WINDOW_GRADIENT_START),
                linear_color_stop(p.win_bottom, 1.),
            ))
            .text_color(p.ink)
            .text_size(px(13.))
            .line_height(px(18.))
            .child(self.render_title_bar(screen, &p, cx))
            .when_some(error, |el, e| el.child(self.render_error(e, &p, cx)))
            .child(body)
            .children(bottom)
            .when_some(self.ask.as_ref(), |el, ask| {
                el.child(self.render_ask(ask, &p, cx))
            })
    }
}

/// Our palette on the component library's own parts: menus, tooltips,
/// switches, scrollbars.
fn apply_theme(cx: &mut App) {
    // `Theme::update` keeps the component tokens in sync with the colours;
    // writing through `global_mut` would only change colours.
    let p = palette(cx);
    Theme::update(cx, |theme| {
        theme.background = p.win_top;
        theme.foreground = p.ink;
        theme.muted_foreground = p.muted;
        theme.border = p.line;
        theme.primary = p.accent;
        theme.primary_hover = p.accent;
        theme.primary_active = p.accent;
        theme.primary_foreground = white();
        theme.ring = p.accent;
        theme.switch_thumb = white();
        theme.popover = p.card;
        theme.popover_foreground = p.ink;
        theme.accent = p.card.blend(p.hover);
        theme.accent_foreground = p.ink;
        theme.radius = px(9.);
        theme.radius_lg = px(14.);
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

fn trash_context() -> trash::TrashContext {
    let mut ctx = trash::TrashContext::default();
    use trash::macos::{DeleteMethod, TrashContextExtMacos as _};
    // Finder's AppleScript route would ask for Automation access.
    ctx.set_delete_method(DeleteMethod::NsFileManager);
    ctx
}

/// What macOS said went wrong, without the library's wrapping.
fn trash_reason(error: &trash::Error) -> String {
    let text = match error {
        trash::Error::Unknown { description } | trash::Error::Os { description, .. } => {
            description.clone()
        }
        other => other.to_string(),
    };
    match text.split_once("failed: ") {
        Some((_, reason)) => reason.trim().to_string(),
        None => text,
    }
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

fn reveal_in_finder(paths: &[PathBuf]) {
    let _ = std::process::Command::new("open")
        .arg("-R")
        .args(paths)
        .spawn();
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
            apply_theme(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-r", ScanNow, None),
                // With a context, so an open menu (deeper) gets the key first.
                KeyBinding::new("escape", Back, Some(KEY_CONTEXT)),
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

            let bounds = Bounds::centered(None, WINDOW, cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(WINDOW_MIN),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Disk Usage".into()),
                        // Centre the traffic lights in the taller title bar.
                        traffic_light_position: Some(point(px(20.), px(20.))),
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
                    // App-wide, so they work whatever has the focus.
                    let this = view.downgrade();
                    cx.on_action(move |_: &ScanNow, cx| {
                        this.update(cx, |this, cx| this.scan_now(cx)).ok();
                    });
                    let this = view.downgrade();
                    cx.on_action(move |_: &Back, cx| {
                        this.update(cx, |this, cx| this.escape(cx)).ok();
                    });
                    view
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

#[cfg(test)]
mod tests {
    use super::trash_reason;

    #[test]
    fn trash_errors_show_only_the_reason() {
        let wrapped = trash::Error::Unknown {
            description: "While deleting '\"/a\"', `trashItemAtURL` failed: No permission".into(),
        };
        assert_eq!(trash_reason(&wrapped), "No permission");
        let plain = trash::Error::Unknown {
            description: "Busy".into(),
        };
        assert_eq!(trash_reason(&plain), "Busy");
    }
}
