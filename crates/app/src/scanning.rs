//! Scanning screen: a progress ring, and folders sliding up from behind the
//! bottom bar as they are finished.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use diskusage_core::{Progress, format_bytes};
use gpui_kit::component::plot::shape::{Arc as ArcShape, ArcData};
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::ui::{self, Palette, Tint};
use crate::{DiskUsage, TITLE_BAR_HEIGHT};

const RING: f32 = 156.;
const RING_WIDTH: f32 = 12.;

/// How much of each folder on the belt shows above the next one.
const BELT_STEP: f32 = 44.;
/// Time a folder takes to move up one step.
const BELT_PERIOD: f32 = 0.76;
const FOLD_HEIGHT: f32 = 150.;
/// Enough to fill the belt of a tall window.
const BELT_LENGTH: usize = 20;
const BELT_TINTS: [Tint; 4] = [Tint::Blue, Tint::Violet, Tint::Green, Tint::Gray];

/// Folders moving up at a steady pace. A new one enters at the bottom each
/// time the belt has moved a full step; with nothing new it stands still.
struct Belt {
    /// Name and running number, oldest (topmost) first.
    items: VecDeque<(String, usize)>,
    /// How far the newest has come in, 0..=1 steps.
    offset: f32,
    count: usize,
}

impl Belt {
    fn new() -> Self {
        Self {
            items: VecDeque::new(),
            offset: 1.,
            count: 0,
        }
    }

    /// Move on by `dt` seconds. `next` gives the name of a newly finished
    /// folder, if there is one. Returns whether the belt is moving.
    fn advance(&mut self, dt: f32, next: impl FnOnce() -> Option<String>) -> bool {
        self.offset += dt / BELT_PERIOD;
        if self.offset < 1. {
            return true;
        }
        let Some(name) = next() else {
            self.offset = 1.;
            return false;
        };
        self.offset = (self.offset - 1.).min(0.5);
        self.items.push_back((name, self.count));
        self.count += 1;
        if self.items.len() > BELT_LENGTH {
            self.items.pop_front();
        }
        true
    }
}

pub struct ScanState {
    pub progress: Arc<Progress>,
    /// Size of the previous scan of this root (or the used disk space when
    /// there is none); the percentage is measured against it.
    pub expected_bytes: u64,
    started: Instant,
    belt: Belt,
    last_frame: Instant,
    last_seen: u64,
}

impl ScanState {
    pub fn new(progress: Arc<Progress>, expected_bytes: u64) -> Self {
        let now = Instant::now();
        Self {
            progress,
            expected_bytes,
            started: now,
            belt: Belt::new(),
            last_frame: now,
            last_seen: 0,
        }
    }

    /// Move the belt to the current time; whether it needs another frame.
    fn advance_belt(&mut self, reduce_motion: bool) -> bool {
        let now = Instant::now();
        // After a pause, start from where it stopped instead of jumping.
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        let (progress, last_seen) = (&self.progress, &mut self.last_seen);
        let next = || {
            let (seq, path) = progress.last_done()?;
            if seq == *last_seen {
                return None;
            }
            *last_seen = seq;
            Some(path.rsplit('/').next().unwrap_or(&path).to_string())
        };
        if reduce_motion {
            // Whole steps, no faster than the moving belt.
            if (now - self.last_frame).as_secs_f32() >= BELT_PERIOD {
                self.last_frame = now;
                self.belt.advance(BELT_PERIOD, next);
                self.belt.offset = 1.;
            }
            return false;
        }
        self.last_frame = now;
        self.belt.advance(dt, next)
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

/// Progress ring filling its parent; `width` is the stroke thickness.
fn ring(fraction: f32, width: f32, color: Hsla, track: Hsla) -> impl IntoElement {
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
                // Round ends.
                let mid = outer - width / 2.;
                for turn in [0., fraction * TAU] {
                    let r = px(width / 2.);
                    let end = bounds.center() + point(px(turn.sin() * mid), px(-turn.cos() * mid));
                    window.paint_quad(
                        fill(Bounds::new(end - point(r, r), size(r * 2., r * 2.)), color)
                            .corner_radii(r),
                    );
                }
            }
        },
    )
    .absolute()
    .size_full()
}

/// "1234567" as "1.234.567".
fn group_digits(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

impl DiskUsage {
    pub(crate) fn render_scanning(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *p;
        let reduce_motion = cx.reduce_motion();
        let Some(scan) = &mut self.scanning else {
            return div().into_any_element();
        };
        if scan.advance_belt(reduce_motion) {
            window.request_animation_frame();
        }
        let fraction = scan.fraction();
        let elapsed = scan.started.elapsed().as_secs();
        let progress = &scan.progress;

        let figures = v_flex()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(px(34.))
                    .line_height(px(39.))
                    .font_weight(FontWeight::BOLD)
                    .child(format!("{}%", (fraction * 100.).round() as u32)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(format_bytes(progress.bytes.load(Relaxed))),
            );

        let newest = scan.belt.items.len();
        let offset = scan.belt.offset;
        let folds = scan.belt.items.iter().enumerate().map(|(i, (name, n))| {
            // Steps moved up since coming in at the bottom edge.
            let up = (newest - 1 - i) as f32 + offset;
            let inset = 14. + (up - 1.).max(0.) * 9.;
            div()
                .absolute()
                .left(px(inset))
                .right(px(inset))
                .h(px(FOLD_HEIGHT))
                .bottom(px(up * BELT_STEP - FOLD_HEIGHT))
                .child(ui::fold(BELT_TINTS[n % BELT_TINTS.len()], 210., &p))
                .child(
                    div()
                        .absolute()
                        .left(px(18.))
                        .right(px(18.))
                        .top(px(10.))
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.clone()),
                )
        });

        // The belt fades into the window's background at the top.
        let height = window.viewport_size().height.as_f32();
        let belt_top = TITLE_BAR_HEIGHT + RING + 48.;
        let start = ui::WINDOW_GRADIENT_START;
        let shade = ui::mix(
            p.win_top,
            p.win_bottom,
            (belt_top / height.max(1.) - start) / (1. - start),
        );
        v_flex()
            .size_full()
            .items_center()
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(px(RING))
                    .mt(px(4.))
                    .mb(px(12.))
                    .child(ring(fraction, RING_WIDTH, p.accent, p.free))
                    .child(figures),
            )
            .child(div().flex_none().text_color(p.muted).child(format!(
                "{} tệp · {} thư mục · {}:{:02}",
                group_digits(progress.files.load(Relaxed)),
                group_digits(progress.dirs.load(Relaxed)),
                elapsed / 60,
                elapsed % 60
            )))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .mt(px(14.))
                    .overflow_hidden()
                    .children(folds)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(relative(0.58))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(shade, 0.),
                                linear_color_stop(shade.opacity(0.), 1.),
                            )),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{BELT_LENGTH, BELT_PERIOD, Belt, group_digits};

    #[test]
    fn belt_moves_in_steps_and_waits_for_names() {
        let mut belt = Belt::new();
        // Nothing finished yet.
        assert!(!belt.advance(0.1, || None));
        assert!(belt.items.is_empty());
        // The first folder starts at the bottom edge and moves in.
        assert!(belt.advance(0., || Some("a".into())));
        assert_eq!(belt.offset, 0.);
        assert!(belt.advance(BELT_PERIOD / 2., || panic!("still coming in")));
        assert!((belt.offset - 0.5).abs() < 1e-4);
        // It stops once it is in and nothing follows.
        assert!(!belt.advance(BELT_PERIOD, || None));
        assert_eq!((belt.items.len(), belt.offset), (1, 1.));
        for i in 0..BELT_LENGTH + 5 {
            belt.advance(BELT_PERIOD, || Some(i.to_string()));
            belt.advance(BELT_PERIOD, || None);
        }
        assert_eq!(belt.items.len(), BELT_LENGTH);
    }

    #[test]
    fn digits_are_grouped() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_234_567), "1.234.567");
    }
}
