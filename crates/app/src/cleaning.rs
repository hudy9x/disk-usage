//! "Dọn dẹp" tab: cleanup suggestions grouped by how safe they are to
//! remove. First the groups, then one group's items to pick from.

use std::collections::{BTreeSet, HashMap};

use diskusage_core::cleanup::{self, Category, Finding, Safety};
use diskusage_core::{format_bytes, home_dir};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Palette, Pill, Tint};
use crate::{DiskUsage, Slide, Source, bottom_bar, icons, pick_summary, reveal_in_finder};

/// How far apart the folders of the stack are.
const STACK_STEP: f32 = 66.;

/// A folder of the stack.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Tier(Safety),
    /// Browser data: listed to show it was seen, never offered for removal.
    Protected,
}

impl Group {
    /// Back to front.
    const STACK: [Group; 4] = [
        Group::Protected,
        Group::Tier(Safety::Review),
        Group::Tier(Safety::Rebuildable),
        Group::Tier(Safety::Safe),
    ];

    fn title(self) -> &'static str {
        match self {
            Group::Tier(safety) => safety.title(),
            Group::Protected => "Được bảo vệ",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Group::Tier(safety) => ui::safety_icon(safety),
            Group::Protected => icons::lock(),
        }
    }

    fn tint(self) -> Tint {
        match self {
            Group::Tier(safety) => ui::safety_tint(safety),
            Group::Protected => Tint::Gray,
        }
    }

    /// One line on what removing it costs.
    fn note(self) -> &'static str {
        match self {
            Group::Tier(Safety::Safe) => "Tự tạo lại, không mất dữ liệu",
            Group::Tier(Safety::Rebuildable) => "Mất công build hoặc tải lại",
            Group::Tier(Safety::Review) => "Có thể còn thứ bạn cần",
            Group::Protected => "Dữ liệu trình duyệt, không xoá",
        }
    }
}

/// Cleanup state kept on [`DiskUsage`].
#[derive(Default)]
pub struct CleanupState {
    pub report: cleanup::Report,
    /// Picked findings, by path relative to the root.
    pub picked: BTreeSet<String>,
    /// Safety of every suggested path, for the marks in the browser.
    pub by_path: HashMap<String, Safety>,
    /// The group whose items are on screen.
    pub open: Option<Group>,
    pub scroll: ScrollHandle,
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

    /// Path and size of the items in a group, largest first.
    fn group_items(&self, group: Group) -> Vec<(&str, u64)> {
        let report = &self.cleanup.report;
        match group {
            Group::Tier(safety) => report
                .findings
                .iter()
                .filter(|f| f.category.safety == safety)
                .map(|f| (f.rel_path.as_str(), f.size))
                .collect(),
            Group::Protected => report
                .protected
                .iter()
                .map(|(rel, size)| (rel.as_str(), *size))
                .collect(),
        }
    }

    fn open_group(&mut self, group: Group, cx: &mut Context<Self>) {
        self.cleanup.open = Some(group);
        self.cleanup.scroll = ScrollHandle::new();
        self.go(Slide::Push, cx);
    }

    fn ask_trash_picked(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked_findings();
        let review = picked
            .iter()
            .filter(|f| f.category.safety == Safety::Review)
            .count();
        let items = picked
            .iter()
            .map(|f| (f.rel_path.clone(), f.size))
            .collect();
        self.ask_trash(items, review, cx);
    }

    fn picked_size(&self) -> u64 {
        self.picked_findings().iter().map(|f| f.size).sum()
    }

    pub(crate) fn render_cleanup(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        match self.cleanup.open {
            Some(group) => self.render_group(group, p, cx),
            None => self.render_groups(p, cx),
        }
    }

    fn render_groups(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let p = *p;
        let report = &self.cleanup.report;
        let stack = Group::STACK.into_iter().enumerate().map(|(ix, group)| {
            let items = self.group_items(group);
            let picked = items
                .iter()
                .filter(|(rel, _)| self.cleanup.picked.contains(*rel))
                .count();
            let note = if picked > 0 {
                format!("Đã chọn {picked} trong {} mục", items.len())
            } else {
                group.note().into()
            };
            let top = ix as f32 * STACK_STEP;
            let inset = 12. + (Group::STACK.len() - 1 - ix) as f32 * 10.;
            div()
                .id(("group", ix))
                .absolute()
                .top(px(top))
                // The nav covers the bottom edge.
                .bottom(px(-20.))
                .left(px(inset))
                .right(px(inset))
                .occlude()
                .cursor_pointer()
                .hover(move |el| el.top(px(top - 6.)))
                .tab_index(0)
                .aria_label(group.title())
                .on_click(cx.listener(move |this, _, _, cx| this.open_group(group, cx)))
                .child(ui::fold(group.tint(), 150., &p))
                .child(group_tab(group, &p))
                .child(
                    div()
                        .absolute()
                        .left(px(18.))
                        .right(px(120.))
                        .top(px(35.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(ui::on_tint_muted(&p))
                        .child(note),
                )
                .child(
                    h_flex()
                        .absolute()
                        .right(px(18.))
                        .top(px(28.))
                        .gap(px(8.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format_bytes(items.iter().map(|(_, size)| size).sum()))
                        .child(
                            icons::chevron()
                                .size(px(10.))
                                .text_color(p.ink.opacity(0.55)),
                        ),
                )
        });
        let float = (!self.cleanup.picked.is_empty()).then(|| {
            h_flex()
                .occlude()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .bottom(px(12.))
                .h(px(52.))
                .pl(px(18.))
                .pr(px(8.))
                .gap(px(8.))
                .rounded(px(26.))
                .bg(p.card)
                .shadow(ui::pop_shadow(&p))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!(
                            "{} mục · {}",
                            self.cleanup.picked.len(),
                            format_bytes(self.picked_size())
                        )),
                )
                .child(
                    ui::trash_pill("trash-picked", &p)
                        .on_click(cx.listener(|this, _, _, cx| this.ask_trash_picked(cx))),
                )
        });
        v_flex()
            .relative()
            .size_full()
            .child(
                v_flex()
                    .flex_none()
                    .pt(px(10.))
                    .px(px(22.))
                    .items_center()
                    .text_center()
                    .child(
                        div()
                            .text_size(px(36.))
                            .line_height(px(40.))
                            .font_weight(FontWeight::BOLD)
                            .child(format_bytes(report.total())),
                    )
                    .child(
                        div()
                            .text_color(p.muted)
                            .child(format!("có thể dọn, trong {} mục", report.findings.len())),
                    )
                    .when(matches!(self.source, Some(Source::Stored(_))), |el| {
                        el.child(
                            div()
                                .mt(px(6.))
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child(
                                    "Dữ liệu đã lưu chỉ có thư mục từ 50 MB. \
                                     Quét lại để thấy đủ.",
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .mt(px(16.))
                    .children(stack),
            )
            .children(float)
            .into_any_element()
    }

    fn render_group(&self, group: Group, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let p = *p;
        let items = self.group_items(group);
        let total: u64 = items.iter().map(|(_, size)| size).sum();
        let toggle_all = match group {
            Group::Tier(safety) if !items.is_empty() => {
                let all = items
                    .iter()
                    .all(|(rel, _)| self.cleanup.picked.contains(*rel));
                let label = if all { "Bỏ chọn" } else { "Chọn hết" };
                Some(
                    ui::pill("pick-all", label, Pill::Raised, &p)
                        .h(px(30.))
                        .px(px(13.))
                        .text_size(px(12.))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_tier(safety, cx))),
                )
            }
            _ => None,
        };
        let mut list = v_flex()
            .id("group-items")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.cleanup.scroll)
            .px(px(6.))
            .pt(px(4.))
            .pb(px(8.));
        match group {
            _ if items.is_empty() => {
                list = list.child(
                    div()
                        .py(px(40.))
                        .text_center()
                        .text_color(p.muted)
                        .child("Nhóm này không còn gì để dọn"),
                );
            }
            Group::Tier(safety) => {
                for (category, findings) in by_category(&self.cleanup.report.findings, safety) {
                    list = list.child(category_header(category, &findings, &p));
                    for f in findings {
                        list = list.child(self.finding_row(f, &p, cx));
                    }
                }
            }
            Group::Protected => {
                list = list.children(items.iter().map(|(rel, size)| {
                    item_row()
                        .child(icons::lock().size(px(15.)).text_color(p.muted))
                        .child(self.item_name(rel, &p))
                        .child(item_size(*size, &p).pr(px(8.)))
                }));
            }
        }

        div()
            .size_full()
            .px(px(12.))
            .pt(px(4.))
            .pb(px(12.))
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .pt(px(44.))
                    .px(px(8.))
                    .pb(px(8.))
                    .child(ui::fold(group.tint(), 150., &p))
                    .child(group_tab(group, &p))
                    .child(
                        h_flex()
                            .flex_none()
                            .px(px(10.))
                            .pb(px(12.))
                            .gap(px(12.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .line_height(px(27.))
                                            .font_weight(FontWeight::BOLD)
                                            .child(format_bytes(total)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(ui::on_tint_muted(&p))
                                            .child(match group {
                                                Group::Tier(safety) => safety.note(),
                                                Group::Protected => group.note(),
                                            }),
                                    ),
                            )
                            .children(toggle_all),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .rounded(px(13.))
                            .overflow_hidden()
                            .bg(p.card)
                            .child(list)
                            .vertical_scrollbar(&self.cleanup.scroll),
                    ),
            )
            .into_any_element()
    }

    /// Name of an item over the folder it is in.
    fn item_name(&self, rel: &str, p: &Palette) -> Div {
        let (parent, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let parent = if parent.is_empty() {
            self.root_label()
        } else {
            format!("{}/{parent}", self.root_label())
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .line_height(px(17.))
            .child(div().w_full().truncate().child(name.to_string()))
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .child(parent),
            )
    }

    fn finding_row(&self, f: &Finding, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *p;
        let on = self.cleanup.picked.contains(&f.rel_path);
        let rel: SharedString = f.rel_path.clone().into();
        let toggle = rel.clone();
        let this = cx.entity().downgrade();
        let path = self.root_path.join(&f.rel_path);
        let more = Button::new("more")
            .ghost()
            .size(px(30.))
            .rounded(px(10.))
            .icon(icons::dots().size(px(16.)).text_color(p.faint))
            .accessibility_label(format!("Thao tác với {rel}"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (this, rel, path) = (this.clone(), rel.clone(), path.clone());
                menu.item(
                    PopupMenuItem::new("Xem trong cây thư mục")
                        .icon(icons::nav_browse())
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.reveal_in_browser(&rel, cx))
                                .ok();
                        }),
                )
                .item(
                    PopupMenuItem::new("Mở trong Finder")
                        .icon(icons::finder())
                        .on_click(move |_, _, _| reveal_in_finder(std::slice::from_ref(&path))),
                )
            });
        item_row()
            .id(SharedString::from(f.rel_path.clone()))
            .when(on, |el| el.bg(p.selected))
            .when(!on, |el| el.hover(move |el| el.bg(p.hover)))
            .child(
                h_flex()
                    .id("pick")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .role(Role::CheckBox)
                    .aria_label(f.rel_path.clone())
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .tab_index(0)
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |el| el.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_pick(&toggle, cx)))
                    .child(tick_box(on, &p))
                    .child(self.item_name(&f.rel_path, &p))
                    .child(item_size(f.size, &p)),
            )
            .child(div().flex_none().w(px(33.)).child(more))
    }

    /// Bottom bar of a group while things are picked, in any group.
    pub(crate) fn render_cleanup_picks(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        bottom_bar(p)
            .pl(px(22.))
            .pr(px(16.))
            .gap(px(8.))
            .child(pick_summary(
                format!("{} mục", self.cleanup.picked.len()),
                self.picked_size(),
                p,
            ))
            .child(
                ui::pill("unpick", "Bỏ chọn", Pill::Text, p).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.cleanup.picked.clear();
                        cx.notify();
                    },
                )),
            )
            .child(
                ui::trash_pill("trash-picked", p)
                    .on_click(cx.listener(|this, _, _, cx| this.ask_trash_picked(cx))),
            )
    }
}

/// Icon and title on the tab of a folder.
fn group_tab(group: Group, p: &Palette) -> Div {
    h_flex()
        .absolute()
        .left(px(18.))
        .top(px(9.))
        .gap(px(7.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(group.icon().size(px(14.)).text_color(p.ink))
        .child(group.title())
}

/// Findings of one tier by category; both levels largest first.
fn by_category(findings: &[Finding], safety: Safety) -> Vec<(&'static Category, Vec<&Finding>)> {
    let mut groups: Vec<(&'static Category, Vec<&Finding>)> = Vec::new();
    for f in findings.iter().filter(|f| f.category.safety == safety) {
        match groups
            .iter_mut()
            .find(|(c, _)| std::ptr::eq(*c, f.category))
        {
            Some((_, items)) => items.push(f),
            None => groups.push((f.category, vec![f])),
        }
    }
    groups.sort_by_key(|(_, items)| std::cmp::Reverse(items.iter().map(|f| f.size).sum::<u64>()));
    groups
}

fn category_header(category: &Category, findings: &[&Finding], p: &Palette) -> Div {
    let total: u64 = findings.iter().map(|f| f.size).sum();
    v_flex()
        .flex_none()
        .px(px(8.))
        .pt(px(11.))
        .pb(px(5.))
        .child(
            h_flex()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(category.title),
                )
                .child(item_size(total, p).text_size(px(12.))),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(p.muted)
                .child(category.reason),
        )
}

fn item_row() -> Div {
    h_flex()
        .flex_none()
        .w_full()
        .h(px(46.))
        .pl(px(8.))
        .gap(px(10.))
        .rounded(px(12.))
}

fn item_size(size: u64, p: &Palette) -> Div {
    div()
        .flex_none()
        .text_color(p.muted)
        .child(format_bytes(size))
}

fn tick_box(on: bool, p: &Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(18.))
        .rounded(px(6.))
        .border_1()
        .map(|el| {
            if on {
                el.bg(p.accent)
                    .border_color(p.accent)
                    .child(Icon::new(IconName::Check).size(px(13.)).text_color(white()))
            } else {
                el.bg(p.raise).border_color(p.faint)
            }
        })
}
