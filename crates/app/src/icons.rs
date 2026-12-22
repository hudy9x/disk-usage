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

const LOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"#;

/// Lucide "lock": browser data the app never removes.
pub fn lock() -> Icon {
    Icon::default().data(LOCK)
}

const NAV_DISK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 5.5A2 2 0 0 1 7.3 4.3h9.4a2 2 0 0 1 1.8 1.2L21.5 13v4.5a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2V13ZM2.5 13h19M17 16.3h.1"/></svg>"#;

/// Navigation: the disk overview.
pub fn nav_disk() -> Icon {
    Icon::default().data(NAV_DISK)
}

const NAV_BROWSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2.5 2.5 0 0 1 2.5-2.5h3.7a2 2 0 0 1 1.5.7l1.2 1.4h6.6A2.5 2.5 0 0 1 21 9.1V17a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17Z"/></svg>"#;

/// Navigation: the folder browser.
pub fn nav_browse() -> Icon {
    Icon::default().data(NAV_BROWSE)
}

const NAV_CHANGES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M5 20v-6M12 20V4M19 20V10"/></svg>"#;

/// Navigation: changes between scans.
pub fn nav_changes() -> Icon {
    Icon::default().data(NAV_CHANGES)
}

const NAV_CLEANUP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M11 4.5 12.7 9a3 3 0 0 0 1.8 1.8l4.5 1.7-4.5 1.7a3 3 0 0 0-1.8 1.8L11 20.5 9.3 16a3 3 0 0 0-1.8-1.8L3 12.5l4.5-1.7A3 3 0 0 0 9.3 9ZM19 3.5v4M21 5.5h-4"/></svg>"#;

/// Navigation: cleanup suggestions.
pub fn nav_cleanup() -> Icon {
    Icon::default().data(NAV_CLEANUP)
}

const CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="m8.5 12.2 2.4 2.4 4.7-5"/></svg>"#;

/// Safe to remove.
pub fn check() -> Icon {
    Icon::default().data(CHECK)
}

const REDO: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 11a8 8 0 1 0-1.6 6M20 4.5V11h-6.5"/></svg>"#;

/// Can be rebuilt.
pub fn redo() -> Icon {
    Icon::default().data(REDO)
}

const EYE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.8"/></svg>"#;

/// Look before removing.
pub fn eye() -> Icon {
    Icon::default().data(EYE)
}

const CLOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>"#;

/// The scan schedule.
pub fn clock() -> Icon {
    Icon::default().data(CLOCK)
}

const BACK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="m15 5-7 7 7 7"/></svg>"#;

/// One screen back.
pub fn back() -> Icon {
    Icon::default().data(BACK)
}

const CHEVRON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="m9 5 7 7-7 7"/></svg>"#;

/// Leads to another screen.
pub fn chevron() -> Icon {
    Icon::default().data(CHEVRON)
}

const CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6 6 18"/></svg>"#;

/// Clear or dismiss.
pub fn close() -> Icon {
    Icon::default().data(CLOSE)
}

const DOTS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><circle cx="19" cy="12" r="1.9"/></svg>"#;

/// More actions.
pub fn dots() -> Icon {
    Icon::default().data(DOTS)
}

const PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M7 4.6c0-1 1.1-1.6 2-1.1l11 7.4c.8.5.8 1.7 0 2.2L9 20.5c-.9.5-2-.1-2-1.1Z"/></svg>"#;

/// Start a scan.
pub fn play() -> Icon {
    Icon::default().data(PLAY)
}

const STOP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2.5"/></svg>"#;

/// Stop the scan.
pub fn stop() -> Icon {
    Icon::default().data(STOP)
}

const SWATCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M3 5a3 3 0 0 1 3-3h7l8 8v9a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3Z"/></svg>"#;

/// Legend swatch: a sheet with a cut corner.
pub fn swatch() -> Icon {
    Icon::default().data(SWATCH)
}
