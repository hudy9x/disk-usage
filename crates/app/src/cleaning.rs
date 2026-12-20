//! "Dọn dẹp" tab: cleanup suggestions grouped by how safe they are to
//! remove, picked with checkboxes and moved to the Trash together.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use diskusage_core::cleanup::{self, Category, Finding, Safety};
use diskusage_core::{format_ago, format_bytes, home_dir};
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{DiskUsage, Source, icons, now_unix, reveal_in_finder};

/// Cleanup state kept on [`DiskUsage`].
#[derive(Default)]
pub struct CleanupState {
    pub report: cleanup::Report,
    /// Picked findings, by path relative to the root.
    pub picked: BTreeSet<String>,
    /// Safety of every suggested path, for the badges in the browser.
    pub by_path: HashMap<String, Safety>,
    pub show_protected: bool,
    pub scroll: ScrollHandle,
}

/// Colour of a safety tier: green for safe, blue for rebuildable, orange
/// for "look first".
pub fn safety_color(safety: Safety, theme: &Theme) -> Hsla {
    match safety {
        Safety::Safe => theme.success,
        Safety::Rebuildable => theme.primary,
        Safety::Review => theme.warning,
    }
}

/// Short label for the badge on a row of the browser.
pub fn safety_badge(safety: Safety) -> &'static str {
    match safety {
        Safety::Safe => "an toàn",
        Safety::Rebuildable => "tái tạo",
        Safety::Review => "xem lại",
    }
}

impl DiskUsage {
    /// Match the cleanup rules against the tree shown now.
    pub(crate) fn refresh_cleanup(&mut self) {
        let state = &mut self.cleanup;
        state.report = match &self.tree {
            Some(tree) => cleanup::find(tree, &self.root_path, &home_dir()),
            None => cleanup::Report::default(),
        };
        state.by_path = state
            .report
            .findings
            .iter()
            .map(|f| (f.rel_path.clone(), f.category.safety))
            .collect();
        let by_path = &state.by_path;
        state.picked.retain(|p| by_path.contains_key(p));
    }

    fn toggle_pick(&mut self, rel: &str, cx: &mut Context<Self>) {
        let picked = &mut self.cleanup.picked;
        if !picked.remove(rel) {
            picked.insert(rel.to_string());
        }
        cx.notify();
    }

    /// Pick every finding of a tier, or drop them all when all are picked.
    fn toggle_tier(&mut self, safety: Safety, cx: &mut Context<Self>) {
        let state = &mut self.cleanup;
        let tier: Vec<String> = state
            .report
            .findings
            .iter()
            .filter(|f| f.category.safety == safety)
            .map(|f| f.rel_path.clone())
            .collect();
        if tier.iter().all(|p| state.picked.contains(p)) {
            for p in &tier {
                state.picked.remove(p);
            }
        } else {
            state.picked.extend(tier);
        }
        cx.notify();
    }

    fn picked_findings(&self) -> Vec<&Finding> {
        self.cleanup
            .report
            .findings
            .iter()
            .filter(|f| self.cleanup.picked.contains(&f.rel_path))
            .collect()
    }

    /// How a root-relative path is shown: "~/…" under the home folder.
    fn display_path(&self, rel: &str) -> String {
        if self.root_path == home_dir() {
            format!("~/{rel}")
        } else {
            self.root_path.join(rel).to_string_lossy().into_owned()
        }
    }

    fn confirm_trash_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = self.picked_findings();
        if picked.is_empty() {
            return;
        }
        let total: u64 = picked.iter().map(|f| f.size).sum();
        let review = picked
            .iter()
            .filter(|f| f.category.safety == Safety::Review)
            .count();
        let rels: Vec<String> = picked.iter().map(|f| f.rel_path.clone()).collect();
        let title = format!("Chuyển {} mục vào Thùng rác?", rels.len());
        let mut description = format!(
            "{} sẽ được chuyển vào Thùng rác. Bạn có thể khôi phục lại từ Thùng rác; \
             dung lượng chỉ được giải phóng khi dọn sạch Thùng rác.",
            format_bytes(total)
        );
        if review > 0 {
            description.push_str(&format!(
                " Trong đó có {review} mục thuộc nhóm \u{201c}Cần xem lại\u{201d}."
            ));
        }
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (this, rels) = (this.clone(), rels.clone());
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text("Chuyển vào Thùng rác")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("Huỷ")
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    if let Some(this) = this.upgrade() {
                        this.update(cx, |this, cx| this.trash_rel_paths(&rels, cx));
                    }
                    true
                })
        });
    }

    pub(crate) fn render_cleanup(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let report = &self.cleanup.report;
        if self.tree.is_none() {
            return empty_state("Chưa có dữ liệu — bấm Quét", &theme);
        }
        if report.findings.is_empty() && report.protected.is_empty() {
            return empty_state("Không tìm thấy gì cần dọn", &theme);
        }

        let mut body = v_flex()
            .id("cleanup")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.cleanup.scroll)
            .px_5()
            .py_4()
            .gap_4()
            .child(self.render_cleanup_summary(&theme));
        for safety in Safety::ALL {
            let tier: Vec<&Finding> = report
                .findings
                .iter()
                .filter(|f| f.category.safety == safety)
                .collect();
            if !tier.is_empty() {
                body = body.child(self.render_tier(safety, &tier, &theme, cx));
            }
        }
        if !report.protected.is_empty() {
            body = body.child(self.render_protected(&theme, cx));
        }

        v_flex()
            .size_full()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .vertical_scrollbar(&self.cleanup.scroll),
            )
            .child(self.render_cleanup_bar(&theme, cx))
            .into_any_element()
    }

    fn render_cleanup_summary(&self, theme: &Theme) -> impl IntoElement {
        let report = &self.cleanup.report;
        let scanned = self
            .source
            .as_ref()
            .map(|s| {
                format!(
                    ", theo lần quét {}",
                    format_ago(s.info().started_at, now_unix())
                )
            })
            .unwrap_or_default();
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Có thể dọn {}", format_bytes(report.total()))),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(format!("trong {} mục{scanned}", report.findings.len())),
                    ),
            )
            .when(matches!(self.source, Some(Source::Stored(_))), |el| {
                el.child(div().text_xs().text_color(theme.muted_foreground).child(
                    "Đang dùng dữ liệu đã lưu: chỉ có thư mục từ 50 MB, không có từng file \
                     (như file cài đặt trong Downloads). Bấm Quét để thấy đầy đủ.",
                ))
            })
    }

    fn render_tier(
        &self,
        safety: Safety,
        tier: &[&Finding],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let color = safety_color(safety, theme);
        let total: u64 = tier.iter().map(|f| f.size).sum();
        let all_picked = tier
            .iter()
            .all(|f| self.cleanup.picked.contains(&f.rel_path));

        // Categories, largest first; findings inside are already largest first.
        let mut groups: Vec<(&'static Category, Vec<&Finding>)> = Vec::new();
        for f in tier {
            match groups
                .iter_mut()
                .find(|(c, _)| std::ptr::eq(*c, f.category))
            {
                Some((_, items)) => items.push(f),
                None => groups.push((f.category, vec![f])),
            }
        }
        let group_total = |items: &[&Finding]| items.iter().map(|f| f.size).sum::<u64>();
        groups.sort_by_key(|(_, items)| std::cmp::Reverse(group_total(items)));

        let header = h_flex()
            .gap_3()
            .pb_2()
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_none().size(px(10.)).rounded_full().bg(color))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(safety.title()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(safety.note()),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format_bytes(total)),
            )
            .child(
                Button::new(("tier", safety as usize))
                    .ghost()
                    .small()
                    .label(if all_picked {
                        "Bỏ chọn"
                    } else {
                        "Chọn cả nhóm"
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_tier(safety, cx))),
            );

        let mut card = card(theme).child(header);
        for (category, items) in groups {
            card = card.child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .items_baseline()
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(category.title),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(category.reason),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format_bytes(group_total(&items))),
                    ),
            );
            for f in items {
                card = card.child(self.render_finding(f, theme, cx));
            }
        }
        card
    }

    fn render_finding(
        &self,
        f: &Finding,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let picked = self.cleanup.picked.contains(&f.rel_path);
        let id = SharedString::from(f.rel_path.clone());
        let (rel_click, rel_check, rel_reveal) =
            (f.rel_path.clone(), f.rel_path.clone(), f.rel_path.clone());
        let path: PathBuf = self.root_path.join(&f.rel_path);
        h_flex()
            .id(id.clone())
            .h(px(30.))
            .px_2()
            .gap_2()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .when(picked, |el| el.bg(theme.primary.opacity(0.08)))
            .when(!picked, |el| el.hover(|el| el.bg(theme.list_hover)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_pick(&rel_click, cx)))
            .child(
                Checkbox::new(SharedString::from(format!("pick:{id}")))
                    .checked(picked)
                    .small()
                    // The row toggles too: keep the click from reaching it.
                    .on_click(cx.listener(move |this, _: &bool, _, cx| {
                        cx.stop_propagation();
                        this.toggle_pick(&rel_check, cx);
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.display_path(&f.rel_path)),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(format_bytes(f.size)),
            )
            .child(
                Button::new(SharedString::from(format!("show:{id}")))
                    .ghost()
                    .xsmall()
                    .icon(icons::columns())
                    .tooltip("Xem trong cây thư mục")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.reveal_in_browser(&rel_reveal, cx);
                    })),
            )
            .child(
                Button::new(SharedString::from(format!("finder:{id}")))
                    .ghost()
                    .xsmall()
                    .icon(icons::finder())
                    .tooltip("Mở trong Finder")
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        reveal_in_finder(std::slice::from_ref(&path));
                    }),
            )
    }

    fn render_protected(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let protected = &self.cleanup.report.protected;
        let open = self.cleanup.show_protected;
        let total: u64 = protected.iter().map(|p| p.1).sum();
        let header = h_flex()
            .id("protected-header")
            .gap_3()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.cleanup.show_protected = !this.cleanup.show_protected;
                cx.notify();
            }))
            .child(
                icons::lock()
                    .size(px(14.))
                    .text_color(theme.muted_foreground),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Được bảo vệ"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Dữ liệu trình duyệt: không bao giờ được gợi ý hay cho xoá"),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format_bytes(total)),
            )
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .xsmall()
                .text_color(theme.muted_foreground),
            );
        card(theme).child(header).when(open, |el| {
            el.child(div().h(px(6.)))
                .children(protected.iter().map(|(rel, size)| {
                    h_flex()
                        .h(px(26.))
                        .px_2()
                        .gap_2()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(self.display_path(rel)),
                        )
                        .child(div().flex_none().child(format_bytes(*size)))
                }))
        })
    }

    fn render_cleanup_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let picked = self.picked_findings();
        let total: u64 = picked.iter().map(|f| f.size).sum();
        let label = if picked.is_empty() {
            "Chọn các mục muốn dọn".to_string()
        } else {
            format!("Đã chọn {} mục · {}", picked.len(), format_bytes(total))
        };
        h_flex()
            .flex_none()
            .px_5()
            .py_3()
            .gap_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .when(picked.is_empty(), |el| {
                        el.text_color(theme.muted_foreground)
                    })
                    .when(!picked.is_empty(), |el| {
                        el.font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(label),
            )
            .when(!picked.is_empty(), |el| {
                el.child(
                    Button::new("clear-picked")
                        .ghost()
                        .small()
                        .label("Bỏ chọn tất cả")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cleanup.picked.clear();
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("trash-picked")
                    .danger()
                    .small()
                    .icon(icons::trash())
                    .label("Chuyển vào Thùng rác")
                    .disabled(picked.is_empty())
                    .on_click(
                        cx.listener(|this, _, window, cx| this.confirm_trash_picked(window, cx)),
                    ),
            )
    }
}

fn card(theme: &Theme) -> Div {
    v_flex()
        .p_3()
        .gap_0p5()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
}

fn empty_state(text: &str, theme: &Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.muted_foreground)
        .child(text.to_string())
        .into_any_element()
}
