//! Solid, two-tone icons in the spirit of macOS Finder.
//!
//! GPUI renders an SVG as a single-colour mask, so each icon is two stacked
//! layers (back + front), each tinted separately.

use diskusage_core::NodeKind;
use gpui_kit::component::Icon;
use gpui_kit::*;

const FOLDER_BACK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M2 6.3A2.3 2.3 0 0 1 4.3 4h4.5c.6 0 1.1.2 1.5.6L12 6.2h7.7A2.3 2.3 0 0 1 22 8.5V18a2.5 2.5 0 0 1-2.5 2.5h-15A2.5 2.5 0 0 1 2 18Z"/></svg>"#;
const FOLDER_FRONT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M2 10A1.8 1.8 0 0 1 3.8 8.2h16.4A1.8 1.8 0 0 1 22 10v8a2.5 2.5 0 0 1-2.5 2.5h-15A2.5 2.5 0 0 1 2 18Z"/></svg>"#;

const FILE_PAGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M6.5 2.5H14l5 5v12.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 20V4a1.5 1.5 0 0 1 1.5-1.5Z"/></svg>"#;
const FILE_EDGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="1.1" stroke-linejoin="round" d="M6.5 2.5H14l5 5v12.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 20V4a1.5 1.5 0 0 1 1.5-1.5Z"/><path fill="black" d="M14 2.5v3.5a1.5 1.5 0 0 0 1.5 1.5H19Z"/></svg>"#;

const STACK_PAGES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect fill="black" x="8" y="2.5" width="12" height="15" rx="1.5"/><rect fill="black" x="4" y="6.5" width="12" height="15" rx="1.5"/></svg>"#;
const STACK_EDGES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="1.1" d="M8 6.5V4a1.5 1.5 0 0 1 1.5-1.5h9A1.5 1.5 0 0 1 20 4v12a1.5 1.5 0 0 1-1.5 1.5H16"/><rect fill="none" stroke="black" stroke-width="1.1" x="4" y="6.5" width="12" height="15" rx="1.5"/></svg>"#;

const DRIVE_BODY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M5.2 5.5A2 2 0 0 1 7 4.5h10a2 2 0 0 1 1.8 1L22 12v5.5a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V12Z"/></svg>"#;
const DRIVE_FACE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="black" d="M2.6 12.5h18.8v4.8a1.5 1.5 0 0 1-1.5 1.5H4.1a1.5 1.5 0 0 1-1.5-1.5Z"/></svg>"#;

fn layered(size: Pixels, back: &[u8], back_color: Hsla, front: &[u8], front_color: Hsla) -> Div {
    div()
        .flex_none()
        .relative()
        .size(size)
        .child(
            Icon::default()
                .data(back)
                .size(size)
                .text_color(back_color)
                .absolute()
                .top_0()
                .left_0(),
        )
        .child(
            Icon::default()
                .data(front)
                .size(size)
                .text_color(front_color)
                .absolute()
                .top_0()
                .left_0(),
        )
}

pub fn for_kind(kind: NodeKind, size: Pixels) -> Div {
    match kind {
        NodeKind::Dir => layered(
            size,
            FOLDER_BACK,
            rgb(0x4a9fea).into(),
            FOLDER_FRONT,
            rgb(0x7cc1f8).into(),
        ),
        NodeKind::File => layered(
            size,
            FILE_PAGE,
            rgb(0xfdfdfd).into(),
            FILE_EDGE,
            rgb(0xa8a8ad).into(),
        ),
        NodeKind::Other => layered(
            size,
            STACK_PAGES,
            rgb(0xf2f2f4).into(),
            STACK_EDGES,
            rgb(0xa8a8ad).into(),
        ),
    }
}

pub fn drive(size: Pixels) -> Div {
    layered(
        size,
        DRIVE_BODY,
        rgb(0xc9c9ce).into(),
        DRIVE_FACE,
        rgb(0x8e8e93).into(),
    )
}

const COLUMNS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M15 3v18"/></svg>"#;
const CHART_COLUMNS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13 17V9"/><path d="M18 17V5"/><path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="M8 17v-3"/></svg>"#;

/// Lucide "columns-3": the column browser.
pub fn columns() -> Icon {
    Icon::default().data(COLUMNS)
}

/// Lucide "chart-column-increasing": the changes view.
pub fn chart_columns() -> Icon {
    Icon::default().data(CHART_COLUMNS)
}

const FINDER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="4"/><path d="M12.5 3c-1.6 3-2.2 6-1.8 9h2.4c-.3 3 .1 6 .9 9"/><path d="M8 8.5v1.5"/><path d="M16 8.5v1.5"/><path d="M7.5 15.5c2.6 1.9 6.4 1.9 9 0"/></svg>"#;
const TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>"#;

/// Finder-style face, for "Mở trong Finder".
pub fn finder() -> Icon {
    Icon::default().data(FINDER)
}

/// Lucide "trash-2", for "Chuyển vào Thùng rác".
pub fn trash() -> Icon {
    Icon::default().data(TRASH)
}

const SPARKLES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/><path d="M4 17v2"/><path d="M5 18H3"/></svg>"#;
const LOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"#;

/// Lucide "sparkles": the cleanup view.
pub fn sparkles() -> Icon {
    Icon::default().data(SPARKLES)
}

/// Lucide "lock": browser data the app never removes.
pub fn lock() -> Icon {
    Icon::default().data(LOCK)
}
