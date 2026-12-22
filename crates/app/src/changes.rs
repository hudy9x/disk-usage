//! "Thay đổi" tab: how the total moved since an earlier scan, and which
//! folders grew or shrank most.

use diskusage_core::history::{before_is_estimate, culprits};
use diskusage_core::{
    Baseline, DirDelta, SnapshotInfo, Store, format_bytes, format_delta, format_time,
    format_time_short,
};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Palette};
use crate::{DiskUsage, Slide, icons};

pub const BASELINES: [(Baseline, &str); 4] = [
    (Baseline::Previous, "Lần trước"),
    (Baseline::HoursAgo(24), "24 giờ"),
    (Baseline::HoursAgo(24 * 7), "7 ngày"),
    (Baseline::HoursAgo(24 * 30), "30 ngày"),
];

const LIST_LIMIT: usize = 25;

const PLOT_HEIGHT: f32 = 176.;
/// Space around the curve, for the labels on the left and below.
const PLOT_LEFT: f32 = 54.;
const PLOT_RIGHT: f32 = 8.;
const PLOT_TOP: f32 = 10.;
const PLOT_BOTTOM: f32 = 22.;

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

/// Round axis limits and step (in GB) around `min..=max`. The axis does not
/// start at 0: disk usage moves a few percent at a time.
fn axis(min: f64, max: f64) -> (f64, f64, f64) {
    let raw = (max - min).max(max * 0.01).max(0.03) / 3.;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.]
        .into_iter()
        .map(|m| m * magnitude)
        .find(|s| *s >= raw * 0.999)
        .unwrap_or(10. * magnitude);
    let low = ((min / step).floor() * step).max(0.);
    let mut high = (max / step).ceil() * step;
    if high - low < step {
        high = low + step;
    }
    (low, high, step)
}

/// Maps snapshots to positions in the plot.
#[derive(Clone, Copy)]
struct Scale {
    start: i64,
    end: i64,
    low: f64,
    high: f64,
}

impl Scale {
    fn y(&self, gb: f64) -> f32 {
        let t = ((self.high - gb) / (self.high - self.low)) as f32;
        PLOT_TOP + t * (PLOT_HEIGHT - PLOT_TOP - PLOT_BOTTOM)
    }

    fn x(&self, at: i64, width: f32) -> f32 {
        let t = (at - self.start) as f32 / (self.end - self.start).max(1) as f32;
        PLOT_LEFT + t * (width - PLOT_LEFT - PLOT_RIGHT)
    }
}

fn dot(window: &mut Window, center: Point<Pixels>, color: Hsla, ring: Hsla) {
    for (radius, color) in [(6., ring), (4., color)] {
        let r = px(radius);
        let bounds = Bounds::new(center - point(r, r), size(r * 2., r * 2.));
        window.paint_quad(fill(bounds, color).corner_radii(r));
    }
}

impl DiskUsage {
    pub(crate) fn render_changes(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(changes) = &self.changes else {
            return none("Chưa có lần quét nào", p).into_any_element();
        };
        match self.delta_list {
            Some(growing) => self.render_delta_list(changes, growing, p, cx),
            None => self.render_overview(changes, p, cx),
        }
    }

    fn render_overview(
        &self,
        changes: &Changes,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let baselines = BASELINES.map(|(b, label)| (label, b == self.baseline));
        let picker = ui::segments("baseline", &baselines, p, cx, |this, ix, cx| {
            this.baseline = BASELINES[ix].0;
            this.refresh_changes();
            cx.notify();
        });
        let latest = &changes.latest;
        let headline = v_flex().mt(px(20.)).items_center().text_center();
        let headline = match &changes.base {
            Some(base) => headline
                .child(
                    div()
                        .text_size(px(36.))
                        .line_height(px(40.))
                        .font_weight(FontWeight::BOLD)
                        .child(format_delta(
                            latest.total_bytes as i64 - base.total_bytes as i64,
                        )),
                )
                .child(div().text_color(p.muted).child(format!(
                    "{} lúc {} → {}",
                    format_bytes(base.total_bytes),
                    format_time_short(base.started_at),
                    format_bytes(latest.total_bytes),
                ))),
            None => headline
                .child(
                    div()
                        .text_size(px(36.))
                        .line_height(px(40.))
                        .font_weight(FontWeight::BOLD)
                        .child(format_bytes(latest.total_bytes)),
                )
                .child(
                    div()
                        .text_color(p.muted)
                        .child("Cần ít nhất 2 lần quét để so sánh"),
                ),
        };
        v_flex()
            .size_full()
            .px(px(22.))
            .pt(px(2.))
            .child(picker)
            .child(headline)
            .when(changes.all.len() >= 2, |el| {
                el.child(self.render_plot(changes, p, cx))
            })
            .when(changes.base.is_some(), |el| {
                el.child(
                    h_flex()
                        .mt_auto()
                        .pb(px(16.))
                        .gap(px(12.))
                        .child(delta_tile(true, &changes.grow, p, cx))
                        .child(delta_tile(false, &changes.shrink, p, cx)),
                )
            })
            .into_any_element()
    }

    /// Total size over time, with time to scale; the two snapshots being
    /// compared are marked.
    fn render_plot(&self, changes: &Changes, p: &Palette, cx: &mut Context<Self>) -> Div {
        let p = *p;
        let gb = |s: &SnapshotInfo| s.total_bytes as f64 / 1e9;
        let points: Vec<(i64, f64)> = changes.all.iter().map(|s| (s.started_at, gb(s))).collect();
        let min = points.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
        let max = points.iter().map(|q| q.1).fold(0., f64::max);
        let (low, high, step) = axis(min, max);
        let scale = Scale {
            start: points[0].0,
            end: points[points.len() - 1].0,
            low,
            high,
        };
        let decimals = if step >= 1. {
            0
        } else if step >= 0.1 {
            1
        } else {
            2
        };
        let ticks: Vec<f64> = (0..=((high - low) / step).round() as usize)
            .map(|i| low + i as f64 * step)
            .collect();
        let label = || {
            div()
                .absolute()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(p.muted)
                .whitespace_nowrap()
        };
        let tick_labels = ticks.iter().map(|&v| {
            label()
                .left_0()
                .w(px(PLOT_LEFT - 8.))
                .text_right()
                .top(px(scale.y(v) - 7.))
                .child(format!("{v:.decimals$} GB"))
        });

        let marked: Vec<(i64, f64)> = changes
            .base
            .iter()
            .chain([&changes.latest])
            .map(|s| (s.started_at, gb(s)))
            .collect();
        let hover = self.chart_hover.and_then(|ix| changes.all.get(ix));
        let hovered = hover.map(|s| (s.started_at, gb(s)));
        let lines: Vec<f32> = ticks.iter().map(|&v| scale.y(v)).collect();
        let bounds_cell = self.chart_bounds.clone();
        let curve = canvas(
            move |bounds, _, _| bounds_cell.set(bounds),
            move |bounds, _, window, _| {
                let width = bounds.size.width.as_f32();
                let at = |(t, v): (i64, f64)| {
                    bounds.origin + point(px(scale.x(t, width)), px(scale.y(v)))
                };
                for y in &lines {
                    let line = Bounds::new(
                        bounds.origin + point(px(PLOT_LEFT), px(*y)),
                        size(px(width - PLOT_LEFT - PLOT_RIGHT), px(1.)),
                    );
                    window.paint_quad(fill(line, p.line));
                }
                let base = bounds.origin.y + px(PLOT_HEIGHT - PLOT_BOTTOM);
                let mut area = PathBuilder::fill();
                let mut line = PathBuilder::stroke(px(2.));
                for (ix, q) in points.iter().enumerate() {
                    let q = at(*q);
                    if ix == 0 {
                        area.move_to(point(q.x, base));
                        line.move_to(q);
                    } else {
                        line.line_to(q);
                    }
                    area.line_to(q);
                    if ix + 1 == points.len() {
                        area.line_to(point(q.x, base));
                        area.close();
                    }
                }
                if let Ok(area) = area.build() {
                    window.paint_path(area, p.accent.opacity(0.12));
                }
                if let Ok(line) = line.build() {
                    window.paint_path(line, p.accent);
                }
                for q in &marked {
                    dot(window, at(*q), p.accent, p.win_top);
                }
                if let Some(q) = hovered {
                    let q = at(q);
                    let top = bounds.origin.y + px(PLOT_TOP);
                    let line = Bounds::new(point(q.x, top), size(px(1.), base - top));
                    window.paint_quad(fill(line, p.faint));
                    dot(window, q, p.accent, p.win_top);
                }
            },
        )
        .size_full();

        let tip = hover.map(|s| {
            // Drawn in the chart rather than at the pointer: it stays on the
            // point it describes, and moves to the other half near an edge.
            let width = self.chart_bounds.get().size.width.as_f32();
            let x = scale.x(s.started_at, width);
            let tip = v_flex()
                .absolute()
                .top_0()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(10.))
                .bg(p.card)
                .shadow(ui::pop_shadow(&p))
                .text_size(px(12.))
                .line_height(px(16.))
                .whitespace_nowrap()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format_bytes(s.total_bytes)),
                )
                .child(div().text_color(p.muted).child(format_time(s.started_at)));
            if x > width / 2. {
                tip.right(px(width - x + 12.))
            } else {
                tip.left(px(x + 12.))
            }
        });

        let times: Vec<i64> = changes.all.iter().map(|s| s.started_at).collect();
        div()
            .flex_none()
            .h(px(PLOT_HEIGHT))
            .mt(px(14.))
            .mb(px(12.))
            .child(
                div()
                    .id("plot")
                    .relative()
                    .size_full()
                    .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                        let bounds = this.chart_bounds.get();
                        let x = (e.position.x - bounds.origin.x).as_f32();
                        let width = bounds.size.width.as_f32();
                        let nearest = (0..times.len()).min_by(|&a, &b| {
                            let d = |ix: usize| (scale.x(times[ix], width) - x).abs();
                            d(a).total_cmp(&d(b))
                        });
                        if this.chart_hover != nearest {
                            this.chart_hover = nearest;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                        if !inside {
                            this.chart_hover = None;
                            cx.notify();
                        }
                    }))
                    .child(curve)
                    .children(tick_labels)
                    .child(
                        label()
                            .left(px(PLOT_LEFT))
                            .bottom_0()
                            .child(format_time_short(scale.start)),
                    )
                    .child(
                        label()
                            .right(px(PLOT_RIGHT))
                            .bottom_0()
                            .child(format_time_short(scale.end)),
                    )
                    .children(tip),
            )
    }

    fn open_delta_list(&mut self, growing: bool, cx: &mut Context<Self>) {
        let slide = if self.delta_list.is_some() {
            Slide::Fade
        } else {
            Slide::Push
        };
        self.delta_list = Some(growing);
        self.delta_scroll = ScrollHandle::new();
        self.go(slide, cx);
    }

    fn render_delta_list(
        &self,
        changes: &Changes,
        growing: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *p;
        let items = if growing {
            &changes.grow
        } else {
            &changes.shrink
        };
        let picker = ui::segments(
            "direction",
            &[("Tăng nhiều nhất", growing), ("Giảm nhiều nhất", !growing)],
            &p,
            cx,
            |this, ix, cx| this.open_delta_list(ix == 0, cx),
        );
        let max = items
            .iter()
            .map(|d| d.delta().unsigned_abs())
            .max()
            .unwrap_or(1)
            .max(1);
        let color = if growing { p.up } else { p.down };
        let root = self.root_label();
        let rows = items.iter().enumerate().map(|(ix, d)| {
            let delta = d.delta();
            let before = match d.before {
                Some(b) => format_bytes(b),
                None if before_is_estimate(d) => "< 50 MB".into(),
                None => "—".into(),
            };
            let after = d.after.map_or("< 50 MB".into(), format_bytes);
            let (parent, name) = split_path(&d.path, &root);
            let full = if d.path.is_empty() {
                root.clone()
            } else {
                format!("{root}/{}", d.path)
            };
            let tip = format!("{full}\n{before} → {after}");
            let path = d.path.clone();
            v_flex()
                .id(("delta", ix))
                .flex_none()
                .w_full()
                .px(px(10.))
                .pt(px(8.))
                .pb(px(9.))
                .gap(px(6.))
                .rounded(px(12.))
                .cursor_pointer()
                .hover(move |el| el.bg(p.hover))
                .tab_index(0)
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |el| el.border_color(p.accent))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.reveal_in_browser(&path, cx)))
                .child(
                    h_flex()
                        .gap(px(14.))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().min_w_0().truncate().text_color(p.muted).child(parent))
                                .child(
                                    div()
                                        .flex_none()
                                        .max_w(relative(0.75))
                                        .truncate()
                                        .child(name),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_color(p.muted)
                                .child(format_delta(delta)),
                        ),
                )
                .child(
                    div()
                        .h(px(7.))
                        .min_w(px(3.))
                        .w(relative(delta.unsigned_abs() as f32 / max as f32))
                        .rounded_r(px(4.))
                        .bg(color),
                )
        });
        v_flex()
            .size_full()
            .child(div().px(px(22.)).pt(px(2.)).pb(px(10.)).child(picker))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("deltas")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.delta_scroll)
                            .px(px(12.))
                            .pb(px(12.))
                            .children(rows)
                            .when(items.is_empty(), |el| {
                                el.child(none("Không có thay đổi đáng kể (≥ 10 MB)", &p))
                            }),
                    )
                    .vertical_scrollbar(&self.delta_scroll),
            )
            .into_any_element()
    }
}

/// Summary of one direction: the folder that changed most. Opens the list.
fn delta_tile(
    growing: bool,
    items: &[DirDelta],
    p: &Palette,
    cx: &mut Context<DiskUsage>,
) -> impl IntoElement {
    let p = *p;
    let (id, title, color) = if growing {
        ("grew", "Tăng nhiều nhất", p.up)
    } else {
        ("shrank", "Giảm nhiều nhất", p.down)
    };
    let (delta, name) = match items.first() {
        Some(d) => (format_delta(d.delta()), short_name(&d.path)),
        None => ("0".into(), "Không đáng kể".into()),
    };
    v_flex()
        .id(id)
        .flex_1()
        .min_w_0()
        .px(px(14.))
        .py(px(11.))
        .rounded(px(18.))
        .bg(p.card)
        .shadow(ui::chip_shadow(&p))
        .cursor_pointer()
        .hover(move |el| el.bg(p.card.blend(p.hover)))
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |el| el.border_color(p.accent))
        .on_click(cx.listener(move |this, _, _, cx| this.open_delta_list(growing, cx)))
        .child(
            h_flex()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(p.muted)
                .child(div().flex_none().size(px(9.)).rounded(px(3.)).bg(color))
                .child(div().flex_1().child(title))
                .child(icons::chevron().size(px(10.)).text_color(p.faint)),
        )
        .child(
            div()
                .mt(px(3.))
                .text_size(px(17.))
                .line_height(px(23.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(delta),
        )
        .child(div().w_full().truncate().text_size(px(12.)).child(name))
}

fn none(text: &'static str, p: &Palette) -> Div {
    div()
        .py(px(40.))
        .text_center()
        .text_color(p.muted)
        .child(text)
}

/// The folder and its parent, enough to tell "A" in ".../Versions/A" apart.
fn short_name(path: &str) -> String {
    let (parent, name) = split_path(path, "Home");
    format!("{parent}{name}")
}

/// Parent folder with a trailing "/" (empty at the top), and own name.
fn split_path(path: &str, root: &str) -> (String, String) {
    let mut parts = path.rsplit('/');
    match (parts.next(), parts.next()) {
        (None | Some(""), _) => (String::new(), root.to_string()),
        (Some(name), Some(parent)) => (format!("{parent}/"), name.to_string()),
        (Some(name), None) => (String::new(), name.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{axis, split_path};

    #[test]
    fn axis_covers_the_data_with_round_steps() {
        assert_eq!(axis(212., 338.), (200., 350., 50.));
        assert_eq!(axis(300.2, 304.9), (300., 306., 2.));
        // No change at all still gives a drawable range.
        let (low, high, step) = axis(100., 100.);
        assert!(low <= 100. && high >= 100. && high > low && step > 0.);
    }

    #[test]
    fn paths_split_into_parent_and_name() {
        let split = |p| split_path(p, "~");
        assert_eq!(
            split("Library/Caches/Foo"),
            ("Caches/".into(), "Foo".into())
        );
        assert_eq!(split("Downloads"), (String::new(), "Downloads".into()));
        assert_eq!(split(""), (String::new(), "~".into()));
    }
}
