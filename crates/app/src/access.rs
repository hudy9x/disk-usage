//! Banner that walks the user through granting Full Disk Access once, so
//! macOS stops asking for permission on every scan.

use std::path::PathBuf;

use diskusage_core::permission;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{DiskUsage, icons, reveal_in_finder};

pub(crate) struct AccessState {
    pub granted: bool,
    /// The user went to System Settings: show the follow-up steps.
    opened_settings: bool,
    /// Hidden until the next launch.
    dismissed: bool,
}

impl AccessState {
    pub fn new() -> Self {
        Self {
            granted: permission::has_full_disk_access(),
            opened_settings: false,
            dismissed: false,
        }
    }

    pub fn needs_banner(&self) -> bool {
        !self.granted && !self.dismissed
    }
}

/// The enclosing `.app`, or `None` when run straight from `target/`.
fn bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(PathBuf::from)
}

impl DiskUsage {
    /// Re-check the permission, e.g. when coming back from System Settings.
    pub(crate) fn refresh_access(&mut self, cx: &mut Context<Self>) {
        let granted = permission::has_full_disk_access();
        if granted != self.access.granted {
            self.access.granted = granted;
            cx.notify();
        }
    }

    pub(crate) fn render_access_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let opened = self.access.opened_settings;
        let (title, text) = if opened {
            (
                "Bật công tắc “Disk Usage” trong Cài đặt hệ thống",
                "Không thấy trong danh sách? Bấm “Hiện app trong Finder” rồi kéo Disk Usage vào đó. \
                 Bật xong mà thông báo này vẫn còn thì bấm “Mở lại app”.",
            )
        } else {
            (
                "Cấp quyền một lần để macOS không hỏi lại",
                "Thiếu quyền Truy cập toàn bộ ổ đĩa (Full Disk Access), macOS sẽ hỏi lại ở mỗi lần \
                 quét, kể cả khi tự quét, và lần quét có thể bị treo đến khi bạn trả lời.",
            )
        };
        h_flex()
            .px_5()
            .py_3()
            .gap_4()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.warning.opacity(0.1))
            .child(
                div()
                    .flex_none()
                    .child(icons::lock().size(px(18.)).text_color(theme.warning)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(text),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .when(!opened, |el| {
                        el.child(
                            Button::new("access-later")
                                .small()
                                .ghost()
                                .label("Để sau")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.access.dismissed = true;
                                    cx.notify();
                                })),
                        )
                    })
                    .when_some(bundle_path().filter(|_| opened), |el, app| {
                        el.child(
                            Button::new("access-reveal")
                                .small()
                                .outline()
                                .label("Hiện app trong Finder")
                                .on_click(move |_, _, _| {
                                    reveal_in_finder(std::slice::from_ref(&app))
                                }),
                        )
                        .child(
                            Button::new("access-restart")
                                .small()
                                .outline()
                                .label("Mở lại app")
                                .on_click(|_, _, cx| cx.restart()),
                        )
                    })
                    .child(
                        Button::new("access-open")
                            .small()
                            .primary()
                            .label("Mở Cài đặt")
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.open_url(permission::SETTINGS_URL);
                                this.access.opened_settings = true;
                                cx.notify();
                            })),
                    ),
            )
    }
}
