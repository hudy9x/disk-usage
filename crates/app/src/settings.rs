//! "Lịch tự quét" screen: turn the daily schedule on or off and pick the
//! hours it runs at.

use diskusage_core::{format_ago, format_time, schedule};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Palette, Pill};
use crate::{DiskUsage, Slide, now_unix};

/// Edits made on the screen, applied only on "Lưu".
#[derive(Clone, Default)]
pub(crate) struct ScheduleDraft {
    pub enabled: bool,
    /// Sorted hours of the day, 0–23.
    pub hours: Vec<u32>,
}

impl ScheduleDraft {
    fn toggle_hour(&mut self, hour: u32) {
        match self.hours.binary_search(&hour) {
            Ok(ix) => {
                self.hours.remove(ix);
            }
            Err(ix) => self.hours.insert(ix, hour),
        }
    }
}

impl DiskUsage {
    pub(crate) fn open_schedule(&mut self, cx: &mut Context<Self>) {
        self.schedule_draft = Some(match &self.schedule_hours {
            Some(hours) => ScheduleDraft {
                enabled: true,
                hours: hours.clone(),
            },
            None => ScheduleDraft {
                enabled: false,
                hours: schedule::DEFAULT_HOURS.to_vec(),
            },
        });
        self.go(Slide::Push, cx);
    }

    fn edit_draft(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut ScheduleDraft)) {
        if let Some(draft) = &mut self.schedule_draft {
            f(draft);
            cx.notify();
        }
    }

    fn save_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.schedule_draft.take() {
            let hours = if draft.enabled {
                draft.hours
            } else {
                Vec::new()
            };
            self.save_schedule(&hours, cx);
            self.go(Slide::Pop, cx);
        }
    }

    pub(crate) fn render_schedule(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let p = *p;
        let Some(draft) = self.schedule_draft.clone() else {
            return div().into_any_element();
        };
        let invalid = draft.enabled && draft.hours.is_empty();
        let summary = if !draft.enabled {
            "Chỉ quét khi bạn bấm nút Quét.".to_string()
        } else if invalid {
            "Chọn ít nhất một giờ để tự quét.".to_string()
        } else {
            let list: Vec<String> = draft.hours.iter().map(|h| format!("{h:02}:00")).collect();
            format!("Quét mỗi ngày lúc {}.", list.join(", "))
        };
        let hours = (0..24u32).map(|h| {
            let on = draft.hours.contains(&h);
            div()
                .id(("hour", h))
                .flex()
                .items_center()
                .justify_center()
                .h(px(38.))
                .rounded(px(13.))
                .bg(if on { p.main } else { p.well })
                .when(on, |el| {
                    el.text_color(p.on_main).font_weight(FontWeight::SEMIBOLD)
                })
                .border_1()
                .border_color(transparent_black())
                .when(draft.enabled, |el| {
                    el.cursor_pointer()
                        .hover(move |el| {
                            el.bg(if on {
                                p.main_hover
                            } else {
                                p.well.blend(p.hover)
                            })
                        })
                        .tab_index(0)
                        .focus_visible(move |el| el.border_color(p.accent))
                        .role(Role::CheckBox)
                        .aria_label(format!("{h:02}:00"))
                        .aria_toggled(if on { Toggled::True } else { Toggled::False })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_draft(cx, |d| d.toggle_hour(h))
                        }))
                })
                .child(format!("{h:02}:00"))
        });
        let last = self.last_scheduled.as_ref().map(|s| {
            let at = s.started_at;
            div()
                .id("last-scheduled")
                .text_color(p.muted)
                .tooltip(move |window, cx| Tooltip::new(format_time(at)).build(window, cx))
                .child(format!(
                    "Lần tự quét gần nhất: {}",
                    format_ago(at, now_unix())
                ))
        });

        v_flex()
            .size_full()
            .px(px(22.))
            .child(
                h_flex()
                    .flex_none()
                    .mt(px(14.))
                    .mb(px(18.))
                    .child(
                        v_flex()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Tự động quét"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.muted)
                                    .child("Chạy nền kể cả khi app đang đóng"),
                            ),
                    )
                    .child(
                        Switch::new("schedule-enabled")
                            .checked(draft.enabled)
                            .accessibility_label("Tự động quét")
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                let checked = *checked;
                                this.edit_draft(cx, |d| d.enabled = checked)
                            })),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .grid()
                    .grid_cols(4)
                    .gap(px(8.))
                    .when(!draft.enabled, |el| el.opacity(0.4))
                    .children(hours),
            )
            .child(
                v_flex()
                    .flex_none()
                    .mt(px(16.))
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if invalid { p.red_text } else { p.ink })
                            .child(summary),
                    )
                    .children(last),
            )
            .child(
                ui::pill("schedule-save", "Lưu", Pill::Main, &p)
                    .mt_auto()
                    .mb(px(20.))
                    .h(px(42.))
                    .map(|el| {
                        if invalid {
                            el.opacity(0.35).cursor_default()
                        } else {
                            el.on_click(cx.listener(|this, _, _, cx| this.save_draft(cx)))
                        }
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::ScheduleDraft;

    #[test]
    fn hours_stay_sorted_when_toggled() {
        let mut draft = ScheduleDraft {
            enabled: true,
            hours: vec![9, 21],
        };
        draft.toggle_hour(12);
        assert_eq!(draft.hours, [9, 12, 21]);
        draft.toggle_hour(9);
        assert_eq!(draft.hours, [12, 21]);
    }
}
