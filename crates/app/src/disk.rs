//! "Ổ đĩa" tab: how full the disk is and what fills it.

use diskusage_core::{Node, NodeKind, format_ago, format_bytes, format_duration, format_time};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Level, Palette};
use crate::{DiskUsage, WINDOW, icons, now_unix};

/// Height of the folder picture at the default window size.
const HERO_HEIGHT: f32 = 216.;

/// Names of the (up to four) largest folders directly in `tree`.
pub fn largest_folders(tree: &Node) -> Vec<String> {
    tree.children
        .iter()
        .filter(|n| n.kind == NodeKind::Dir)
        .take(4)
        .map(|n| n.name.clone())
        .collect()
}

/// Whole gigabytes, for headline figures.
fn round_gb(bytes: u64) -> String {
    match bytes as f64 / 1e9 {
        gb if gb >= 1000. => format!("{:.1} TB", gb / 1000.),
        gb if gb >= 10. => format!("{gb:.0} GB"),
        _ => format_bytes(bytes),
    }
}

/// One part of the capacity bar.
struct Part {
    name: String,
    size: u64,
    color: Hsla,
    /// Opens this folder in the browser.
    folder: bool,
}

impl DiskUsage {
    fn disk_parts(&self, used: u64, p: &Palette) -> Vec<Part> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let mut parts: Vec<Part> = self
            .top
            .iter()
            .zip(p.series)
            .filter_map(|(name, color)| {
                let node = tree.children.iter().find(|n| &n.name == name)?;
                Some(Part {
                    name: name.clone(),
                    size: node.size,
                    color,
                    folder: true,
                })
            })
            .collect();
        let named: u64 = parts.iter().map(|part| part.size).sum();
        let mut rest = |name: &str, size: u64, color: Hsla| {
            parts.push(Part {
                name: name.into(),
                size,
                color,
                folder: false,
            })
        };
        rest("Home khác", tree.size.saturating_sub(named), p.rest_home);
        rest(
            "Hệ thống, khác",
            used.saturating_sub(tree.size),
            p.rest_disk,
        );
        parts
    }

    pub(crate) fn render_disk(
        &self,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *p;
        let Some(disk) = self.disk else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .child("Không đọc được dung lượng ổ đĩa")
                .into_any_element();
        };
        let fraction = disk.used_fraction().clamp(0., 1.);
        let parts = self.disk_parts(disk.used(), &p);

        // The picture takes up whatever height the window has to spare.
        let spare = (window.viewport_size().height - WINDOW.height).as_f32();
        let banner = if self.error.is_some() { 48. } else { 0. };
        let height = (HERO_HEIGHT + spare - banner).clamp(130., 300.);
        let k = height / 214.;
        let glass = ui::disk_folder_ink(p.dark);
        let hero = div()
            .relative()
            .flex_none()
            .mt(px(2.))
            .mb(px(6.))
            .w(px(height * ui::DISK_FOLDER_RATIO))
            .h(px(height))
            .child(img(ui::disk_folder(Level::of(fraction), p.dark)).size_full())
            .child(
                v_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(96. * k))
                    .items_center()
                    .text_color(glass)
                    .child(
                        div()
                            .text_size(px(42. * k))
                            .line_height(px(46. * k))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{}%", (fraction * 100.).round() as u32)),
                    )
                    .child(div().text_size(px(12.)).child("đã dùng")),
            );

        let total = disk.total.max(1);
        let free = Part {
            name: "Còn trống".into(),
            size: disk.available,
            color: p.free,
            folder: false,
        };
        let count = parts.len() + 1;
        let bar = h_flex()
            .flex_none()
            .w_full()
            .h(px(14.))
            .mt(px(18.))
            .mb(px(12.))
            .gap(px(2.))
            .children(parts.iter().chain([&free]).enumerate().map(|(ix, part)| {
                let share = part.size as f32 / total as f32;
                let tip = format!(
                    "{}\n{} · {:.1}% ổ đĩa",
                    part.name,
                    format_bytes(part.size),
                    share * 100.
                );
                div()
                    .id(("part", ix))
                    .h_full()
                    .min_w(px(3.))
                    .w(relative(share))
                    .bg(part.color)
                    .rounded(px(3.))
                    .when(ix == 0, |el| el.rounded_l(px(7.)))
                    .when(ix + 1 == count, |el| el.rounded_r(px(7.)))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            }));

        let legend =
            div()
                .flex_none()
                .w_full()
                .grid()
                .grid_cols(2)
                .gap_x(px(6.))
                .children(parts.into_iter().enumerate().map(|(ix, part)| {
                    let name = part.name.clone();
                    h_flex()
                        .id(("legend", ix))
                        .min_w_0()
                        .h(px(27.))
                        .px(px(6.))
                        .gap(px(8.))
                        .rounded(px(8.))
                        .child(icons::swatch().size(px(12.)).text_color(part.color))
                        .child(div().flex_1().min_w_0().truncate().child(part.name))
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child(format_bytes(part.size)),
                        )
                        .when(part.folder, |el| {
                            el.cursor_pointer()
                                .hover(move |el| el.bg(p.hover))
                                .tab_index(0)
                                .border_1()
                                .border_color(transparent_black())
                                .focus_visible(move |el| el.border_color(p.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.reveal_in_browser(&name, cx)
                                }))
                        })
                }));

        let scanned = self.source.as_ref().map(|source| {
            let info = source.info();
            let tip = format!(
                "{}, mất {}",
                format_time(info.started_at),
                format_duration(info.finished_at - info.started_at)
            );
            div()
                .id("scan-time")
                .mt_auto()
                .pb(px(13.))
                .text_size(px(12.))
                .text_color(p.muted)
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(format!("Quét {}", format_ago(info.started_at, now_unix())))
        });

        v_flex()
            .size_full()
            .px(px(22.))
            .items_center()
            .child(hero)
            .child(
                div()
                    .flex_none()
                    .text_size(px(28.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .child(format!("Còn trống {}", round_gb(disk.available))),
            )
            .child(div().flex_none().text_color(p.muted).child(format!(
                "Đã dùng {} trên {}",
                round_gb(disk.used()),
                round_gb(disk.total)
            )))
            .child(bar)
            .child(legend)
            .children(scanned)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::round_gb;

    #[test]
    fn headline_sizes_are_rounded() {
        assert_eq!(round_gb(143_600_000_000), "144 GB");
        assert_eq!(round_gb(1_995_000_000_000), "2.0 TB");
        assert_eq!(round_gb(4_250_000_000), "4.25 GB");
    }
}
