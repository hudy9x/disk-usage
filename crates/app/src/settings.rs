//! "Lịch tự quét" dialog: turn the twice-a-day schedule on or off and pick
//! the hours it runs at.

use diskusage_core::{format_ago, format_time, schedule};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{DiskUsage, now_unix};

/// Edits made in the dialog, applied only on "Lưu".
#[derive(Clone, Default)]
pub(crate) struct ScheduleDraft {
    pub enabled: bool,
    /// Sorted hours of the day, 0–23.
    pub hours: Vec<u32>,
}

impl DiskUsage {
    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.schedule_draft = match &self.schedule_hours {
            Some(hours) => ScheduleDraft {
                enabled: true,
                hours: hours.clone(),
            },
            None => ScheduleDraft {
                enabled: false,
                hours: schedule::DEFAULT_HOURS.to_vec(),
            },
        };
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let Some(this) = this.upgrade() else {
                return dialog;
            };
            dialog
                .title("Lịch tự quét")
                .w(px(420.))
                .child(settings_body(&this, cx))
                .footer(settings_footer(&this, cx))
        });
    }
}

/// Update the draft and redraw the dialog (it lives in the window's dialog
/// layer, outside this view).
fn edit_draft(
    this: &Entity<DiskUsage>,
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut ScheduleDraft),
) {
    this.update(cx, |this, cx| {
        f(&mut this.schedule_draft);
        cx.notify();
    });
    window.refresh();
}

fn settings_body(this: &Entity<DiskUsage>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let state = this.read(cx);
    let draft = state.schedule_draft.clone();
    let last = state.last_scheduled.as_ref().map(|s| s.started_at);

    let hours = (0..24u32).map(|h| {
        let on = draft.hours.contains(&h);
        let this = this.clone();
        Button::new(("hour", h))
            .small()
            .w(px(56.))
            .label(format!("{h:02}:00"))
            .map(|b| if on { b.primary() } else { b.outline() })
            .disabled(!draft.enabled)
            .on_click(move |_, window, cx| {
                edit_draft(&this, window, cx, |d| {
                    match d.hours.iter().position(|x| *x == h) {
                        Some(i) => {
                            d.hours.remove(i);
                        }
                        None => {
                            d.hours.push(h);
                            d.hours.sort_unstable();
                        }
                    }
                })
            })
    });

    let summary = if !draft.enabled {
        "Chỉ quét khi bạn bấm nút Quét.".to_string()
    } else if draft.hours.is_empty() {
        "Chọn ít nhất một giờ để tự quét.".to_string()
    } else {
        let list: Vec<String> = draft.hours.iter().map(|h| format!("{h:02}:00")).collect();
        format!("Quét mỗi ngày lúc {}.", list.join(", "))
    };

    let toggle = {
        let this = this.clone();
        Switch::new("schedule-enabled")
            .checked(draft.enabled)
            .on_click(move |checked: &bool, window, cx| {
                let checked = *checked;
                edit_draft(&this, window, cx, |d| d.enabled = checked)
            })
    };

    v_flex()
        .gap_4()
        .child(
            h_flex()
                .justify_between()
                .child(
                    v_flex()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Tự động quét"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("Chạy nền kể cả khi app đang đóng"),
                        ),
                )
                .child(toggle),
        )
        .child(
            h_flex()
                .flex_wrap()
                .gap_1p5()
                .when(!draft.enabled, |el| el.opacity(0.5))
                .children(hours),
        )
        .child(
            v_flex()
                .gap_0p5()
                .text_xs()
                .child(
                    div()
                        .text_color(if draft.enabled && draft.hours.is_empty() {
                            theme.danger
                        } else {
                            theme.foreground
                        })
                        .child(summary),
                )
                .when_some(last, |el, at| {
                    el.child(div().text_color(theme.muted_foreground).child(format!(
                        "Lần tự quét gần nhất: {} ({})",
                        format_ago(at, now_unix()),
                        format_time(at)
                    )))
                }),
        )
}

fn settings_footer(this: &Entity<DiskUsage>, cx: &App) -> impl IntoElement {
    let draft = &this.read(cx).schedule_draft;
    let invalid = draft.enabled && draft.hours.is_empty();
    let save = {
        let this = this.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                let d = this.schedule_draft.clone();
                let hours = if d.enabled { d.hours } else { Vec::new() };
                this.save_schedule(&hours, cx);
            });
            window.close_dialog(cx);
        }
    };
    h_flex()
        .w_full()
        .justify_end()
        .gap_2()
        .child(
            Button::new("settings-cancel")
                .ghost()
                .label("Huỷ")
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(
            Button::new("settings-save")
                .primary()
                .label("Lưu")
                .disabled(invalid)
                .on_click(save),
        )
}
