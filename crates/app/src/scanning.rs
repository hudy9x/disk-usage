//! Full-window scanning view: a progress ring and a ticker of finished folders
//! that slide up as new ones arrive.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use diskusage_core::{NodeKind, Progress, format_bytes};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::plot::shape::{Arc as ArcShape, ArcData};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::{DiskUsage, icons};

const RING: f32 = 200.;
const RING_WIDTH: f32 = 12.;
const TICKER_ROWS: usize = 5;
const TICKER_ROW_HEIGHT: f32 = 30.;

pub struct ScanState {
    pub progress: Arc<Progress>,
    /// Size of the previous scan of this root (or the used disk space when
    /// there is none); the percentage is measured against it.
    pub expected_bytes: u64,
    pub started: Instant,
    /// Shown folder names, oldest first; the newest is at the bottom.
    pub ticker: VecDeque<String>,
    /// Bumped on every new ticker entry, to restart the slide animation.
    pub ticker_seq: u64,
    last_seen: u64,
}

impl ScanState {
    pub fn new(progress: Arc<Progress>, expected_bytes: u64) -> Self {
        Self {
            progress,
            expected_bytes,
            started: Instant::now(),
            ticker: VecDeque::new(),
            ticker_seq: 0,
            last_seen: 0,
        }
    }

    /// Take the latest finished folder, if it changed since the last poll.
    /// Called a few times per second, so the ticker moves at a readable
    /// pace instead of showing every one of thousands of folders.
    pub fn poll(&mut self) {
        if let Some((seq, name)) = self.progress.last_done()
            && seq != self.last_seen
        {
            self.last_seen = seq;
            self.ticker.push_back(name);
            // One extra row stays to slide out at the top.
            while self.ticker.len() > TICKER_ROWS + 1 {
                self.ticker.pop_front();
            }
            self.ticker_seq += 1;
        }
    }

    /// 0..=1. Capped below 1 until the scan really ends, since the estimate
    /// comes from the previous scan.
    pub fn fraction(&self) -> f32 {
        if self.expected_bytes == 0 {
            return 0.0;
        }
        (self.progress.bytes.load(Relaxed) as f64 / self.expected_bytes as f64).min(0.99) as f32
    }
}

/// Thick progress ring drawn on a canvas.
/// Progress ring filling its parent; `width` is the stroke thickness.
pub(crate) fn ring(fraction: f32, width: f32, color: Hsla, track: Hsla) -> impl IntoElement {
    canvas(
        |bounds, _, _| bounds,
        move |_, bounds: Bounds<Pixels>, window, _| {
            let outer = bounds.size.width.min(bounds.size.height).as_f32() / 2.;
            let arc = ArcShape::new()
                .inner_radius(outer - width)
                .outer_radius(outer);
            arc.paint(&ArcData::new(&(), 0, 100., 0., TAU), track, &bounds, window);
            if fraction > 0. {
                arc.paint(
                    &ArcData::new(&(), 1, fraction * 100., 0., fraction * TAU),
                    color,
                    &bounds,
                    window,
                );
            }
        },
    )
    .absolute()
    .size_full()
}

impl DiskUsage {
    pub(crate) fn render_scanning(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(scan) = &self.scanning else {
            return div().into_any_element();
        };
        let p = &scan.progress;
        let fraction = scan.fraction();
        let elapsed = scan.started.elapsed().as_secs();

        let center = v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}%", (fraction * 100.).round() as u32)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format_bytes(p.bytes.load(Relaxed))),
            );

        let row_count = scan.ticker.len();
        let rows = scan.ticker.iter().enumerate().map(|(i, name)| {
            // Newest (bottom) row is solid; older rows fade towards the top.
            let age = row_count - 1 - i;
            let opacity = (1.0 - age as f32 * 0.22).max(0.08);
            let newest = age == 0;
            h_flex()
                .h(px(TICKER_ROW_HEIGHT))
                .gap_2()
                .justify_center()
                .opacity(opacity)
                .text_sm()
                .child(icons::for_kind(NodeKind::Dir, px(16.)))
                .child(
                    div()
                        .max_w(px(460.))
                        .truncate()
                        .text_color(if newest {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(format!("{}/{name}", self.root_label())),
                )
        });
        // Each new entry restarts this animation: the stack starts one row
        // lower and slides up, pushing the oldest row out of the clip.
        let ticker = div()
            .h(px(TICKER_ROW_HEIGHT * TICKER_ROWS as f32))
            .w(px(520.))
            .overflow_hidden()
            .child(
                v_flex()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .children(rows)
                    .with_animation(
                        ElementId::NamedInteger("ticker".into(), scan.ticker_seq),
                        Animation::new(Duration::from_millis(260)).with_easing(ease_out_quint()),
                        |el, delta| el.bottom(px(-TICKER_ROW_HEIGHT * (1.0 - delta))),
                    ),
            )
            .relative();

        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_6()
            .child(
                div()
                    .relative()
                    .size(px(RING))
                    .child(ring(
                        fraction,
                        RING_WIDTH,
                        theme.primary,
                        theme.primary.opacity(0.12),
                    ))
                    .child(center),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "Đã quét {} tệp · {} thư mục · {}:{:02}",
                        p.files.load(Relaxed),
                        p.dirs.load(Relaxed),
                        elapsed / 60,
                        elapsed % 60
                    )),
            )
            .child(ticker)
            .child(
                Button::new("cancel-scan")
                    .small()
                    .ghost()
                    .label("Dừng quét")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
            )
            .into_any_element()
    }
}
