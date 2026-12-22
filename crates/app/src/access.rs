//! Screen that walks the user through granting Full Disk Access once, so
//! macOS stops asking for permission on every scan.

use std::path::PathBuf;

use diskusage_core::permission;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ui::{self, Emblem, Palette, Pill};
use crate::{DiskUsage, Slide, reveal_in_finder};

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

    pub fn needs_screen(&self) -> bool {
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
            self.go(Slide::Fade, cx);
        }
    }

    fn dismiss_access(&mut self, cx: &mut Context<Self>) {
        self.access.dismissed = true;
        self.go(Slide::Fade, cx);
    }

    pub(crate) fn render_access(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let opened = self.access.opened_settings;
        let (title, text) = if opened {
            (
                "Bật “Disk Usage” trong Cài đặt hệ thống",
                "Không thấy trong danh sách? Hiện app trong Finder rồi kéo vào đó. \
                 Bật xong mà vẫn thấy màn hình này thì mở lại app.",
            )
        } else {
            (
                "Cấp quyền một lần để macOS không hỏi lại",
                "Thiếu quyền Truy cập toàn bộ ổ đĩa, macOS sẽ hỏi lại ở mỗi lần quét, \
                 và lần quét có thể bị treo đến khi bạn trả lời.",
            )
        };
        let later = || {
            ui::pill("access-later", "Để sau", Pill::Text, p)
                .on_click(cx.listener(|this, _, _, cx| this.dismiss_access(cx)))
        };
        let open = ui::pill("access-open", "Mở Cài đặt", Pill::Main, p).on_click(cx.listener(
            |this, _, _, cx| {
                cx.open_url(permission::SETTINGS_URL);
                if !this.access.opened_settings {
                    this.access.opened_settings = true;
                    this.go(Slide::Push, cx);
                }
            },
        ));
        ui::message(Emblem::Lock, title, text, p)
            .child(
                h_flex()
                    .mt(px(20.))
                    .gap(px(8.))
                    .flex_wrap()
                    .justify_center()
                    .when(!opened, |el| el.child(later()))
                    .when_some(bundle_path().filter(|_| opened), |el, app| {
                        el.child(
                            ui::pill("access-reveal", "Hiện app trong Finder", Pill::Raised, p)
                                .on_click(move |_, _, _| {
                                    reveal_in_finder(std::slice::from_ref(&app))
                                }),
                        )
                        .child(
                            ui::pill("access-restart", "Mở lại app", Pill::Raised, p)
                                .on_click(|_, _, cx| cx.restart()),
                        )
                    })
                    .child(open),
            )
            .when(opened, |el| el.child(later().mt(px(8.))))
            .into_any_element()
    }
}
