//! "Duyệt" tab: one folder at a time, largest first.

use diskusage_core::cleanup::{self, Safety};
use diskusage_core::{Node, NodeKind, format_bytes, home_dir};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Palette};
use crate::{
    DiskUsage, Slide, View, bottom_bar, icons, index_path_prefix, pick_summary, reveal_in_finder,
};

const ROW_HEIGHT: f32 = 40.;

impl DiskUsage {
    /// The folder shown in the browser.
    pub(crate) fn folder(&self) -> Option<&Node> {
        self.tree.as_ref()?.at(&self.path)
    }

    /// Root-relative path of row `ix`; `None` for "(các mục nhỏ hơn)", which
    /// is not a real path.
    fn row_rel(&self, ix: u32) -> Option<String> {
        let node = self.folder()?.children.get(ix as usize)?;
        if node.kind == NodeKind::Other {
            return None;
        }
        let mut names = self.tree.as_ref()?.names_at(&self.path)?;
        names.push(&node.name);
        Some(names.join("/"))
    }

    /// Path and size of the picked rows.
    fn marked_items(&self) -> Vec<(String, u64)> {
        self.items(self.marked.iter().copied())
    }

    /// What an action on row `ix` applies to: every picked row when `ix` is
    /// one of them, else just `ix`.
    fn row_items(&self, ix: u32) -> Vec<(String, u64)> {
        if self.marked.contains(&ix) {
            self.marked_items()
        } else {
            self.items([ix])
        }
    }

    fn items(&self, rows: impl IntoIterator<Item = u32>) -> Vec<(String, u64)> {
        rows.into_iter()
            .filter_map(|ix| {
                let size = self.folder()?.children.get(ix as usize)?.size;
                Some((self.row_rel(ix)?, size))
            })
            .collect()
    }

    /// Click on a row: opens a folder, picks anything else. Cmd adds or
    /// removes the row, Shift picks the range from the last click.
    fn click_row(&mut self, ix: u32, mods: Modifiers, cx: &mut Context<Self>) {
        let Some(folder) = self.folder() else { return };
        let Some(node) = folder.children.get(ix as usize) else {
            return;
        };
        if node.kind == NodeKind::Other {
            return;
        }
        if mods.platform {
            if !self.marked.remove(&ix) {
                self.marked.insert(ix);
            }
            self.anchor = Some(ix);
        } else if mods.shift {
            let anchor = self.anchor.unwrap_or(ix);
            self.marked = (anchor.min(ix)..=anchor.max(ix))
                .filter(|&i| {
                    folder
                        .children
                        .get(i as usize)
                        .is_some_and(|n| n.kind != NodeKind::Other)
                })
                .collect();
            self.anchor = Some(anchor);
        } else if !node.children.is_empty() {
            self.path.push(ix);
            self.clear_marks();
            self.go(Slide::Push, cx);
        } else {
            self.marked = [ix].into();
            self.anchor = Some(ix);
        }
        cx.notify();
    }

    /// Show an item (path relative to the root) in the browser: a top-level
    /// folder opens, anything deeper is picked in its parent.
    pub(crate) fn reveal_in_browser(&mut self, rel: &str, cx: &mut Context<Self>) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        self.view = View::Browse;
        self.clear_marks();
        self.path = index_path_prefix(&tree, rel.split('/').filter(|s| !s.is_empty()));
        self.row_scrolls.clear();
        if self.path.len() > 1
            && let Some(ix) = self.path.pop()
        {
            self.marked = [ix].into();
            self.anchor = Some(ix);
            self.row_scrolls
                .resize_with(self.path.len() + 1, UniformListScrollHandle::new);
            if let Some(scroll) = self.row_scrolls.last() {
                scroll.scroll_to_item(ix as usize, ScrollStrategy::Center);
            }
        }
        self.go(Slide::Push, cx);
    }

    pub(crate) fn render_browse(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let count = self.folder().map_or(0, |n| n.children.len());
        if count == 0 {
            return div()
                .pt(px(40.))
                .text_center()
                .text_color(p.muted)
                .child("Thư mục trống")
                .into_any_element();
        }
        let depth = self.path.len();
        let scroll = &self.row_scrolls[depth];
        div()
            .relative()
            .size_full()
            .px(px(12.))
            .child(
                uniform_list(
                    ("rows", depth),
                    count,
                    cx.processor(|this, range, _, cx| this.render_rows(range, cx)),
                )
                .track_scroll(scroll)
                .size_full(),
            )
            .vertical_scrollbar(scroll)
            .into_any_element()
    }

    fn render_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let p = ui::palette(cx);
        let home = home_dir();
        range
            .filter_map(|ix| {
                let node = self.folder()?.children.get(ix)?;
                let rel = self.row_rel(ix as u32);
                let real = rel.is_some();
                let picked = self.marked.contains(&(ix as u32));
                let tier = rel
                    .as_ref()
                    .and_then(|rel| self.cleanup.by_path.get(rel))
                    .copied();
                let locked = rel.as_ref().is_some_and(|rel| {
                    cleanup::is_browser_data_path(&self.root_path.join(rel), &home)
                });
                let opens = !node.children.is_empty();

                let main = h_flex()
                    .id("main")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(px(9.))
                    .gap(px(10.))
                    .child(icons::for_kind(node.kind, px(20.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(!real, |el| el.text_color(p.muted))
                            .child(node.name.clone()),
                    )
                    .when_some(tier, |el, tier| el.child(tier_mark(tier, &p)))
                    .when(locked, |el| {
                        el.child(mark(
                            "lock",
                            icons::lock().text_color(p.muted),
                            "Dữ liệu trình duyệt, được bảo vệ".into(),
                        ))
                    })
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.muted)
                            .child(format_bytes(node.size)),
                    )
                    .child(div().flex_none().w(px(9.)).when(opens, |el| {
                        el.child(icons::chevron().size(px(9.)).text_color(p.faint))
                    }))
                    .when(real, |el| {
                        el.on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                            this.click_row(ix as u32, e.modifiers(), cx)
                        }))
                    });

                let row = h_flex()
                    .id(("row", ix))
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .rounded(px(12.))
                    .when(picked, |el| el.bg(p.selected))
                    .when(!picked && real, |el| el.hover(move |el| el.bg(p.hover)))
                    .child(main);
                if !real {
                    return Some(row.child(div().w(px(33.))).into_any_element());
                }
                let this = cx.entity().downgrade();
                let menu = {
                    let this = this.clone();
                    move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
                        row_menu(menu, &this, ix as u32, cx)
                    }
                };
                Some(
                    row.child(
                        div().flex_none().w(px(33.)).child(
                            Button::new("more")
                                .ghost()
                                .size(px(30.))
                                .rounded(px(10.))
                                .icon(icons::dots().size(px(16.)).text_color(p.faint))
                                .accessibility_label(format!("Thao tác với {}", node.name))
                                .dropdown_menu_with_anchor(Anchor::TopRight, menu.clone()),
                        ),
                    )
                    .context_menu(menu)
                    .into_any_element(),
                )
            })
            .collect()
    }

    /// Bottom bar while rows are picked.
    pub(crate) fn render_browse_picks(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let items = self.marked_items();
        let title = match items.as_slice() {
            [(rel, _)] => rel.rsplit('/').next().unwrap_or(rel).to_string(),
            many => format!("{} mục", many.len()),
        };
        let blocked = items.iter().any(|(rel, _)| self.is_protected(rel));
        bottom_bar(p)
            .pl(px(22.))
            .pr(px(16.))
            .gap(px(8.))
            .child(pick_summary(
                title,
                items.iter().map(|(_, size)| size).sum(),
                p,
            ))
            .child(
                ui::round("unmark", icons::close(), p)
                    .aria_label("Bỏ chọn")
                    .tooltip(|window, cx| Tooltip::new("Bỏ chọn").build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clear_marks();
                        cx.notify();
                    })),
            )
            .child(
                ui::round("reveal", icons::finder(), p)
                    .aria_label("Mở trong Finder")
                    .tooltip(|window, cx| Tooltip::new("Mở trong Finder").build(window, cx))
                    .on_click(cx.listener(|this, _, _, _| {
                        let paths: Vec<_> = this
                            .marked_items()
                            .iter()
                            .map(|(rel, _)| this.root_path.join(rel))
                            .collect();
                        reveal_in_finder(&paths);
                    })),
            )
            .map(|el| {
                if blocked {
                    el.child(
                        h_flex()
                            .id("blocked")
                            .flex_none()
                            .px(px(10.))
                            .gap(px(7.))
                            .text_color(p.muted)
                            .font_weight(FontWeight::SEMIBOLD)
                            .tooltip(|window, cx| {
                                Tooltip::new("Chứa dữ liệu trình duyệt, không cho xoá")
                                    .build(window, cx)
                            })
                            .child(icons::lock().size(px(15.)).text_color(p.muted))
                            .child("Được bảo vệ"),
                    )
                } else {
                    el.child(ui::trash_pill("trash-marked", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            let items = this.marked_items();
                            this.ask_trash_rows(items, cx);
                        },
                    )))
                }
            })
    }

    fn ask_trash_rows(&mut self, items: Vec<(String, u64)>, cx: &mut Context<Self>) {
        let review = items
            .iter()
            .filter(|(rel, _)| self.cleanup.by_path.get(rel) == Some(&Safety::Review))
            .count();
        self.ask_trash(items, review, cx);
    }
}

/// Small icon with a tooltip at the end of a row.
fn mark(id: &'static str, icon: Icon, tip: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .aria_label(tip.clone())
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(icon.size(px(15.)))
}

/// Says that a row is also a cleanup suggestion, and how safe it is.
fn tier_mark(tier: Safety, p: &Palette) -> Stateful<Div> {
    mark(
        "tier",
        ui::safety_icon(tier).text_color(ui::safety_color(tier, p)),
        format!("Có thể dọn · {}\n{}", tier.title(), tier.note()).into(),
    )
}

/// Actions on row `ix`, or on all picked rows when it is one of them.
fn row_menu(
    menu: PopupMenu,
    this: &WeakEntity<DiskUsage>,
    ix: u32,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(view) = this.upgrade() else {
        return menu;
    };
    let state = view.read(cx);
    let items = state.row_items(ix);
    let n = items.len();
    if n == 0 {
        return menu;
    }
    let blocked = items.iter().any(|(rel, _)| state.is_protected(rel));
    let paths: Vec<_> = items
        .iter()
        .map(|(rel, _)| state.root_path.join(rel))
        .collect();
    let menu = menu.item(
        PopupMenuItem::new(if n > 1 {
            format!("Mở {n} mục trong Finder")
        } else {
            "Mở trong Finder".into()
        })
        .icon(icons::finder())
        .on_click(move |_, _, _| reveal_in_finder(&paths)),
    );
    if blocked {
        return menu.item(
            PopupMenuItem::new("Được bảo vệ: có dữ liệu trình duyệt")
                .icon(icons::lock())
                .disabled(true),
        );
    }
    let this = this.clone();
    menu.item(
        PopupMenuItem::new(if n > 1 {
            format!("Chuyển {n} mục vào Thùng rác")
        } else {
            "Chuyển vào Thùng rác".into()
        })
        .icon(icons::trash())
        .on_click(move |_, _, cx| {
            this.update(cx, |this, cx| this.ask_trash_rows(items.clone(), cx))
                .ok();
        }),
    )
}
