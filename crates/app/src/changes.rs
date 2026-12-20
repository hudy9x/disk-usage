//! "Thay đổi" tab: which folders grew since an earlier scan, and size charts.

use diskusage_core::history::{before_is_estimate, culprits};
use diskusage_core::{
    Baseline, DirDelta, HistoryPoint, SnapshotInfo, Store, format_bytes, format_delta, format_time,
    format_time_short,
};
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{DiskUsage, View};

pub const BASELINES: [(Baseline, &str); 4] = [
    (Baseline::Previous, "Lần quét trước"),
    (Baseline::HoursAgo(24), "24 giờ"),
    (Baseline::HoursAgo(24 * 7), "7 ngày"),
    (Baseline::HoursAgo(24 * 30), "30 ngày"),
];

const LIST_LIMIT: usize = 25;
/// Bars per chart; more would make the labels unreadable.
const BAR_LIMIT: usize = 10;
const BAR_MAX_HEIGHT: f32 = 150.;

pub struct Changes {
    pub latest: SnapshotInfo,
    pub base: Option<SnapshotInfo>,
    /// Every snapshot of the root, oldest first (for the total chart).
    pub all: Vec<SnapshotInfo>,
    pub grow: Vec<DirDelta>,
    pub shrink: Vec<DirDelta>,
}

pub fn load(root: &str, baseline: Baseline) -> anyhow::Result<Option<Changes>> {
    let store = Store::open_default()?;
    let Some(latest) = store.latest(root)? else {
        return Ok(None);
    };
    let all = store.all_for_root(root)?;
    let base = store.baseline(&latest, baseline)?;
    let (grow, shrink) = match &base {
        Some(base) => {
            let deltas = store.diff(base, &latest)?;
            (
                culprits(&deltas, true, LIST_LIMIT),
                culprits(&deltas, false, LIST_LIMIT),
            )
        }
        None => Default::default(),
    };
    Ok(Some(Changes {
        latest,
        base,
        all,
        grow,
        shrink,
    }))
}

/// Area chart of sizes over time. `axis` adds time labels (for the big chart).
pub fn size_chart(id: &'static str, points: Vec<HistoryPoint>, axis: bool, cx: &App) -> AnyElement {
    let accent = cx.theme().primary;
    // Zoom the y axis onto the data: disk usage moves a few percent at a
    // time, which is invisible on an axis starting at 0.
    let gb = |p: &HistoryPoint| p.bytes as f64 / 1e9;
    let min = points.iter().map(gb).fold(f64::INFINITY, f64::min);
    let max = points.iter().map(gb).fold(0.0, f64::max);
    let pad = ((max - min) * 0.15).max(max * 0.005).max(0.01);
    let label_count = points.len().min(6);
    AreaChart::new(points)
        .id(id)
        .x(|p: &HistoryPoint| format_time_short(p.started_at))
        .y(gb)
        .stroke(accent)
        .fill(accent.opacity(0.15))
        .linear()
        .y_domain((min - pad).max(0.0), max + pad)
        .x_axis(axis)
        .x_tick_count(label_count)
        .y_axis(axis)
        .y_tick_count(4)
        .y_tick_format(|v: f64| format!("{v:.1} GB"))
        .grid(axis)
        .tooltip_title(|p: &HistoryPoint| format_time(p.started_at).into())
        .tooltip_value(|p: &HistoryPoint, _, _| format_bytes(p.bytes).into())
        .into_any_element()
}

impl DiskUsage {
    pub(crate) fn render_changes(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let selected = BASELINES
            .iter()
            .position(|(b, _)| *b == self.baseline)
            .unwrap_or(0);
        let baseline_bar = TabBar::new("baseline")
            .segmented()
            .selected_index(selected)
            .children(BASELINES.iter().map(|(_, label)| Tab::new().label(*label)))
            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                this.baseline = BASELINES[*ix].0;
                this.refresh_changes();
                cx.notify();
            }));

        let Some(changes) = &self.changes else {
            return empty_state("Chưa có lần quét nào — bấm Quét ngay", &theme);
        };

        let summary = match &changes.base {
            Some(base) => {
                let delta = changes.latest.total_bytes as i64 - base.total_bytes as i64;
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(delta_color(delta, &theme))
                            .child(format_delta(delta)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "từ {} ({}) đến {} ({})",
                                format_time(base.started_at),
                                format_bytes(base.total_bytes),
                                format_time(changes.latest.started_at),
                                format_bytes(changes.latest.total_bytes),
                            )),
                    )
            }
            None => h_flex().child(div().text_sm().text_color(theme.muted_foreground).child(
                "Cần ít nhất 2 lần quét để so sánh. Lịch quét tự động sẽ thêm dữ liệu mỗi ngày.",
            )),
        };

        let total_points: Vec<HistoryPoint> = changes
            .all
            .iter()
            .map(|s| HistoryPoint {
                snapshot_id: s.id,
                started_at: s.started_at,
                bytes: s.total_bytes,
            })
            .collect();
        let chart = card(&theme)
            .child(section_title("Tổng dung lượng theo thời gian", &theme))
            .child(if total_points.len() >= 2 {
                div()
                    .h(px(180.))
                    .child(size_chart("total-chart", total_points, true, cx))
                    .into_any_element()
            } else {
                div()
                    .h(px(60.))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Biểu đồ hiện khi có từ 2 lần quét trở lên.")
                    .into_any_element()
            });

        let root_label = self.root_label();
        let lists = h_flex()
            .gap_4()
            .items_start()
            .child(self.delta_bars("grow", "Tăng nhiều nhất", &changes.grow, &root_label, cx))
            .child(self.delta_bars(
                "shrink",
                "Giảm nhiều nhất",
                &changes.shrink,
                &root_label,
                cx,
            ));

        div()
            .relative()
            .size_full()
            .child(
                v_flex()
                    .id("changes")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.changes_scroll)
                    .px_5()
                    .py_4()
                    .gap_4()
                    .child(h_flex().gap_4().child(baseline_bar).child(summary))
                    .child(chart)
                    .when(changes.base.is_some(), |el| el.child(lists)),
            )
            .vertical_scrollbar(&self.changes_scroll)
            .into_any_element()
    }

    /// Column chart of the folders that changed most: bar height is the size
    /// change, the label under each bar opens that folder in the browser.
    fn delta_bars(
        &self,
        id: &'static str,
        title: &str,
        items: &[DirDelta],
        root_label: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        let card = card(&theme)
            .flex_1()
            .min_w_0()
            .child(section_title(title, &theme));
        if items.is_empty() {
            return card.child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Không có thay đổi đáng kể (≥ 10 MB)"),
            );
        }
        let items = &items[..items.len().min(BAR_LIMIT)];
        let max = items
            .iter()
            .map(|d| d.delta().unsigned_abs())
            .max()
            .unwrap_or(1)
            .max(1);
        let bars = items.iter().enumerate().map(|(ix, d)| {
            let delta = d.delta();
            let color = delta_color(delta, &theme);
            let height = (BAR_MAX_HEIGHT * delta.unsigned_abs() as f32 / max as f32).max(3.);
            let before = match d.before {
                Some(b) => format_bytes(b),
                None if before_is_estimate(d) => "< 50 MB".into(),
                None => "—".into(),
            };
            let after = d
                .after
                .map(format_bytes)
                .unwrap_or_else(|| "< 50 MB".into());
            let full = if d.path.is_empty() {
                root_label.to_string()
            } else {
                format!("{root_label}/{}", d.path)
            };
            let tip = format!("{full}\n{before} → {after} ({})", format_delta(delta));
            let path = d.path.clone();
            v_flex()
                .id((id, ix))
                .group("bar")
                .flex_1()
                .min_w_0()
                .h_full()
                .justify_end()
                .items_center()
                .gap_1()
                .px_1()
                .pt_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.list_hover))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.reveal_in_browser(&path, cx)))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .whitespace_nowrap()
                        .child(format_delta(delta)),
                )
                .child(
                    div()
                        .w_full()
                        .max_w(px(44.))
                        .h(px(height))
                        .rounded_t_md()
                        .bg(color.opacity(0.65))
                        .group_hover("bar", |s| s.bg(color)),
                )
                .child(
                    // One line; long names end in "…" (the tooltip has the full path).
                    div()
                        .w_full()
                        .h(px(20.))
                        .text_xs()
                        .text_center()
                        .truncate()
                        .text_color(theme.foreground)
                        .group_hover("bar", |s| s.text_color(theme.primary))
                        .child(short_name(&d.path, root_label)),
                )
        });
        card.child(
            h_flex()
                .h(px(BAR_MAX_HEIGHT + 54.))
                .items_end()
                .gap_1()
                .border_b_1()
                .border_color(theme.border)
                .children(bars),
        )
    }

    /// Jump to the browse tab with `rel_path` selected.
    pub(crate) fn reveal_in_browser(&mut self, rel_path: &str, cx: &mut Context<Self>) {
        self.view = View::Browse;
        self.select_by_names(rel_path.split('/').filter(|s| !s.is_empty()), cx);
    }
}

/// Growth is what the user watches for, so it is the warning colour.
fn delta_color(delta: i64, theme: &gpui_kit::component::theme::Theme) -> Hsla {
    if delta > 0 {
        theme.danger
    } else if delta < 0 {
        theme.success
    } else {
        theme.muted_foreground
    }
}

fn card(theme: &gpui_kit::component::theme::Theme) -> Div {
    v_flex()
        .p_3()
        .gap_1()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
}

fn section_title(title: &str, theme: &gpui_kit::component::theme::Theme) -> Div {
    div()
        .pb_1()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .child(title.to_string())
}

fn empty_state(text: &str, theme: &gpui_kit::component::theme::Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.muted_foreground)
        .child(text.to_string())
        .into_any_element()
}

/// Label under a bar: the folder's own name, plus its parent when the name
/// alone says little (e.g. "A" in ".../Versions/A").
fn short_name(path: &str, root_label: &str) -> String {
    let mut parts = path.rsplit('/');
    match (parts.next(), parts.next()) {
        (None, _) | (Some(""), _) => root_label.to_string(),
        (Some(last), Some(parent)) if last.chars().count() <= 3 => format!("{parent}/{last}"),
        (Some(last), _) => last.to_string(),
    }
}
