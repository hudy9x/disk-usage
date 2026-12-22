//! Look of the app: palette, the folder shape used across screens, buttons
//! and the illustrations.

use std::sync::Arc;

use diskusage_core::cleanup::Safety;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::icons;

/// Colours of the current appearance. Cheap to copy, so closures take their own.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Window gradient, top and bottom.
    pub win_top: Hsla,
    pub win_bottom: Hsla,
    pub card: Hsla,
    /// Raised pills and the selected segment.
    pub raise: Hsla,
    /// Recessed controls, e.g. the segmented control's track.
    pub well: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    /// The main action: ink on light, near-white on dark.
    pub main: Hsla,
    pub main_hover: Hsla,
    pub on_main: Hsla,
    pub accent: Hsla,
    pub selected: Hsla,
    pub red: Hsla,
    pub red_hover: Hsla,
    pub red_text: Hsla,
    pub red_soft: Hsla,
    /// The four largest folders, then the rest of home, the rest of the disk
    /// and free space.
    pub series: [Hsla; 4],
    pub rest_home: Hsla,
    pub rest_disk: Hsla,
    pub free: Hsla,
    pub up: Hsla,
    pub down: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn palette(cx: &App) -> Palette {
    if cx.theme().is_dark() {
        Palette {
            dark: true,
            win_top: c(0x25272c),
            win_bottom: c(0x17181b),
            card: c(0x26282e),
            raise: c(0x34373f),
            well: c(0x111214),
            ink: c(0xf1f2f5),
            muted: c(0xa0a4ad),
            faint: c(0x60646e),
            line: white().opacity(0.09),
            hover: white().opacity(0.055),
            main: c(0xf4f5f7),
            main_hover: white(),
            on_main: c(0x121316),
            accent: c(0x3f8fe0),
            selected: c(0x5aa0f0).opacity(0.22),
            red: c(0xd0414c),
            red_hover: c(0xde5661),
            red_text: c(0xff9ba1),
            red_soft: c(0x43262a),
            series: [c(0x3f8fe0), c(0xd9628f), c(0x8576e6), c(0x2ba189)],
            rest_home: c(0x59606e),
            rest_disk: c(0x7b8392),
            free: c(0x383b43),
            up: c(0xd9647a),
            down: c(0x2ba189),
        }
    } else {
        Palette {
            dark: false,
            win_top: c(0xffffff),
            win_bottom: c(0xecedf0),
            card: c(0xffffff),
            raise: c(0xffffff),
            well: c(0xe6e7eb),
            ink: c(0x121316),
            muted: c(0x666a72),
            faint: c(0xa9adb5),
            line: c(0x12141c).opacity(0.08),
            hover: c(0x12141c).opacity(0.045),
            main: c(0x121316),
            main_hover: c(0x2c2e34),
            on_main: white(),
            accent: c(0x3f8fe0),
            selected: c(0x3f8fe0).opacity(0.14),
            red: c(0xc8323e),
            red_hover: c(0xae2732),
            red_text: c(0xb92a36),
            red_soft: c(0xfbe6e8),
            series: [c(0x3f8fe0), c(0xe8739f), c(0x7c6be0), c(0x2fa98f)],
            rest_home: c(0xb9c2d0),
            rest_disk: c(0x8b93a3),
            free: c(0xdfe1e6),
            up: c(0xde6b7e),
            down: c(0x2fa98f),
        }
    }
}

/// Tint of a folder shape: the tab end and the lighter bottom end.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Green,
    Blue,
    Amber,
    Gray,
    Violet,
}

impl Tint {
    fn colors(self, p: &Palette) -> (Hsla, Hsla) {
        let (a, b) = match (self, p.dark) {
            (Tint::Green, false) => (0xbde5da, 0xe0f4ee),
            (Tint::Blue, false) => (0xbad6f8, 0xe0edfc),
            (Tint::Amber, false) => (0xf8dcad, 0xfdf0d9),
            (Tint::Gray, false) => (0xd6dae2, 0xebedf1),
            (Tint::Violet, false) => (0xcfc9f7, 0xeae7fd),
            (Tint::Green, true) => (0x245f55, 0x1f3b3a),
            (Tint::Blue, true) => (0x2c5490, 0x223553),
            (Tint::Amber, true) => (0x665031, 0x362e22),
            (Tint::Gray, true) => (0x454a56, 0x2b2e36),
            (Tint::Violet, true) => (0x4c4590, 0x2c2a50),
        };
        (c(a), c(b))
    }
}

/// Secondary text on a tinted folder.
pub fn on_tint_muted(p: &Palette) -> Hsla {
    if p.dark { c(0xd3d9e4) } else { c(0x444c5a) }
}

/// Text and icon colour of a safety tier on the plain background.
pub fn safety_color(safety: Safety, p: &Palette) -> Hsla {
    c(match (safety, p.dark) {
        (Safety::Safe, false) => 0x1e7466,
        (Safety::Rebuildable, false) => 0x2a66c4,
        (Safety::Review, false) => 0x96590f,
        (Safety::Safe, true) => 0x5cc4ae,
        (Safety::Rebuildable, true) => 0x7db2f5,
        (Safety::Review, true) => 0xe3b263,
    })
}

pub fn safety_tint(safety: Safety) -> Tint {
    match safety {
        Safety::Safe => Tint::Green,
        Safety::Rebuildable => Tint::Blue,
        Safety::Review => Tint::Amber,
    }
}

pub fn safety_icon(safety: Safety) -> Icon {
    match safety {
        Safety::Safe => icons::check(),
        Safety::Rebuildable => icons::redo(),
        Safety::Review => icons::eye(),
    }
}

/// How far the body of a folder sits below the top of its tab.
pub const TAB_DROP: f32 = 14.;

/// Outline of a folder with its tab on the left, filling `b`.
fn fold_outline(mut path: PathBuilder, b: Bounds<Pixels>, tab: f32) -> Option<Path> {
    const R: f32 = 18.;
    let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
    let r = R.min(h / 2.);
    let tab = tab.min(w - r - 32.);
    let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
    path.move_to(at(0., r));
    path.curve_to(at(r, 0.), at(0., 0.));
    path.line_to(at(tab, 0.));
    path.cubic_bezier_to(
        at(tab + 28., TAB_DROP),
        at(tab + 13., 0.),
        at(tab + 13., TAB_DROP),
    );
    path.line_to(at(w - r, TAB_DROP));
    path.curve_to(at(w, TAB_DROP + r), at(w, TAB_DROP));
    path.line_to(at(w, h - r));
    path.curve_to(at(w - r, h), at(w, h));
    path.line_to(at(r, h));
    path.curve_to(at(0., h - r), at(0., h));
    path.close();
    path.build().ok()
}

/// A tinted folder filling its (relative) parent, drawn behind the content.
pub fn fold(tint: Tint, tab: f32, p: &Palette) -> impl IntoElement {
    let (from, to) = tint.colors(p);
    let edge = white().opacity(if p.dark { 0.16 } else { 0.9 });
    // Soft shadow made of widening strokes: paths have no box shadow.
    let shade = black().opacity(if p.dark { 0.07 } else { 0.014 });
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            for width in [3., 6., 10., 15.] {
                if let Some(s) = fold_outline(PathBuilder::stroke(px(width)), b, tab) {
                    window.paint_path(s, shade);
                }
            }
            if let Some(body) = fold_outline(PathBuilder::fill(), b, tab) {
                window.paint_path(
                    body,
                    linear_gradient(
                        180.,
                        linear_color_stop(from, 0.2),
                        linear_color_stop(to, 1.),
                    ),
                );
            }
            if let Some(line) = fold_outline(PathBuilder::stroke(px(1.)), b, tab) {
                window.paint_path(line, edge);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn shadow(y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(225. / 360., 0.28, 0.11, alpha),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

/// Shadow of raised pills and tiles.
pub fn chip_shadow(p: &Palette) -> Vec<BoxShadow> {
    if p.dark {
        vec![shadow(1., 3., 0.35), shadow(5., 14., 0.2)]
    } else {
        vec![shadow(1., 2., 0.08), shadow(5., 14., 0.09)]
    }
}

/// Shadow of things floating over the screen.
pub fn pop_shadow(p: &Palette) -> Vec<BoxShadow> {
    let k = if p.dark { 2.5 } else { 1. };
    vec![shadow(2., 6., 0.1 * k), shadow(20., 50., 0.24 * k)]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pill {
    Main,
    Raised,
    Danger,
    Text,
}

/// Rounded text button. The caller adds the click handler.
pub fn pill(
    id: impl Into<ElementId>,
    label: &'static str,
    kind: Pill,
    p: &Palette,
) -> Stateful<Div> {
    icon_pill(id, None, label, kind, p)
}

fn icon_pill(
    id: impl Into<ElementId>,
    icon: impl Into<Option<Icon>>,
    label: &'static str,
    kind: Pill,
    p: &Palette,
) -> Stateful<Div> {
    let p = *p;
    let (bg, hover, fg) = match kind {
        Pill::Main => (p.main, p.main_hover, p.on_main),
        Pill::Raised => (p.raise, p.raise.blend(p.hover), p.ink),
        Pill::Danger => (p.red, p.red_hover, white()),
        Pill::Text => (transparent_black(), p.hover, p.muted),
    };
    h_flex()
        .id(id)
        .flex_none()
        .h(px(36.))
        .px(px(if kind == Pill::Text { 11. } else { 16. }))
        .gap(px(7.))
        .justify_center()
        .rounded(px(20.))
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |el| el.bg(hover))
        .when(kind == Pill::Raised, |el| el.shadow(chip_shadow(&p)))
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |el| el.border_color(p.accent))
        .children(icon.into())
        .child(label)
}

/// The red button that moves things to the Trash.
pub fn trash_pill(id: impl Into<ElementId>, p: &Palette) -> Stateful<Div> {
    icon_pill(
        id,
        icons::trash().size(px(15.)).text_color(white()),
        "Chuyển vào Thùng rác",
        Pill::Danger,
        p,
    )
}

/// Small round icon button.
pub fn round(id: impl Into<ElementId>, icon: Icon, p: &Palette) -> Stateful<Div> {
    let p = *p;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.))
        .rounded_full()
        .bg(p.raise)
        .shadow(chip_shadow(&p))
        .cursor_pointer()
        .hover(move |el| el.bg(p.raise.blend(p.hover)))
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |el| el.border_color(p.accent))
        .child(icon.size(px(15.)).text_color(p.ink))
}

/// Segmented control: `(label, selected)` for each segment.
pub fn segments<T: 'static>(
    id: &'static str,
    items: &[(&'static str, bool)],
    p: &Palette,
    cx: &mut Context<T>,
    on_pick: impl Fn(&mut T, usize, &mut Context<T>) + Clone + 'static,
) -> Div {
    let p = *p;
    h_flex()
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(14.))
        .bg(p.well)
        .children(items.iter().enumerate().map(|(ix, &(label, on))| {
            let on_pick = on_pick.clone();
            div()
                .id((id, ix))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(28.))
                .rounded(px(11.))
                .text_size(px(12.))
                .whitespace_nowrap()
                .cursor_pointer()
                .role(Role::RadioButton)
                .aria_label(label)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .text_color(if on { p.ink } else { p.muted })
                .when(on, |el| {
                    el.bg(p.raise)
                        .shadow(chip_shadow(&p))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!on, |el| el.hover(move |el| el.text_color(p.ink)))
                .on_click(cx.listener(move |this, _, _, cx| on_pick(this, ix, cx)))
                .child(label)
        }))
}

/// Colour between `a` and `b`; `t` = 0 gives `a`.
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let m = |x: f32, y: f32| x + (y - x) * t.clamp(0., 1.);
    Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
    .into()
}

/// Where the window gradient starts to change.
pub const WINDOW_GRADIENT_START: f32 = 0.25;

/// Nearly invisible backdrop of a picture. Without it the fully transparent
/// pixels next to an edge are black, and scaling blends them into a dark rim.
fn backdrop(color: &str) -> String {
    format!(r#"<rect width="100%" height="100%" fill="{color}" fill-opacity="0.012"/>"#)
}

fn svg_image(svg: String) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

/// How full the disk is, as far as colours care.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    /// From 80% used.
    High,
    /// From 90% used.
    Full,
}

impl Level {
    pub fn of(fraction: f32) -> Self {
        if fraction >= 0.9 {
            Level::Full
        } else if fraction >= 0.8 {
            Level::High
        } else {
            Level::Normal
        }
    }
}

/// Width / height of [`disk_folder`].
pub const DISK_FOLDER_RATIO: f32 = 242. / 214.;

/// The disk as a frosted folder; the sheet inside turns orange, then red, as
/// the disk fills up.
pub fn disk_folder(level: Level, dark: bool) -> Arc<Image> {
    let (sky_top, sky_bottom, glow) = match level {
        Level::Normal => ("#86BFEA", "#CFE7F8", "#6FA8D8"),
        Level::High => ("#F4C37C", "#FCEBCB", "#D29A45"),
        Level::Full => ("#F2A0A6", "#FBD9DA", "#D4707A"),
    };
    // (front top, its opacity, front bottom, its opacity, edge opacity, back)
    let (glass_a, oa, glass_b, ob, edge, back) = if dark {
        ("#485872", 0.94, "#2A364C", 0.95, 0.32, "#33425A")
    } else {
        ("#FFFFFF", 0.95, "#D6E5F4", 0.93, 1.0, "#D3E1F0")
    };
    let under = backdrop(if dark { "#3A4860" } else { "#FFFFFF" });
    let front = "M10 56Q8 42 22 42H96C112 42 114 50 121 59C128 68 132 71 144 71H219Q233 71 232 85L224 176Q223 190 209 190H33Q19 190 18 176Z";
    svg_image(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="242" height="214" viewBox="0 0 242 214"><defs>
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{sky_top}"/><stop offset="1" stop-color="{sky_bottom}"/></linearGradient>
<linearGradient id="glass" x1="0" y1="0" x2="0.25" y2="1"><stop offset="0" stop-color="{glass_a}" stop-opacity="{oa}"/><stop offset="1" stop-color="{glass_b}" stop-opacity="{ob}"/></linearGradient>
<clipPath id="sheet"><rect x="28" y="14" width="186" height="150" rx="16"/></clipPath><clipPath id="front"><path d="{front}"/></clipPath>
<filter id="soft" x="-0.3" y="-0.6" width="1.6" height="2.2"><feGaussianBlur stdDeviation="6"/></filter><filter id="wide" x="-0.3" y="-2" width="1.6" height="5"><feGaussianBlur stdDeviation="8"/></filter></defs>
{under}<ellipse cx="121" cy="190" rx="88" ry="8" fill="{glow}" opacity="0.5" filter="url(#wide)"/>
<path d="M16 62Q14 50 27 50H214Q228 50 227 64L219 174Q218 186 206 186H36Q24 186 23 174Z" fill="{back}"/>
<rect x="28" y="14" width="186" height="150" rx="16" fill="url(#sky)"/>
<g clip-path="url(#sheet)"><g fill="#fff" filter="url(#soft)"><ellipse cx="140" cy="68" rx="24" ry="13" opacity="0.9"/><ellipse cx="172" cy="56" rx="26" ry="18" opacity="0.95"/><ellipse cx="204" cy="60" rx="24" ry="20" opacity="0.95"/><ellipse cx="60" cy="40" rx="20" ry="5" opacity="0.35"/></g></g>
<path d="{front}" fill="url(#glass)" stroke="#fff" stroke-opacity="{edge}" stroke-width="1.2"/>
<g clip-path="url(#front)"><ellipse cx="172" cy="78" rx="60" ry="20" fill="{sky_top}" opacity="0.28" filter="url(#wide)"/></g>
<path d="M34 166H209M36 177H207" stroke="{glow}" stroke-opacity="0.22"/></svg>"##
    ))
}

/// Text on the front of [`disk_folder`].
pub fn disk_folder_ink(dark: bool) -> Hsla {
    if dark { c(0xc4daf5) } else { c(0x4b6c93) }
}

/// Which picture sits in the disc of a message screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Emblem {
    Folder,
    Lock,
}

pub const EMBLEM_SIZE: (f32, f32) = (280., 240.);

/// Picture of the message screens: an emblem on a glowing disc, with a halo
/// of dots around it.
pub fn emblem(kind: Emblem, dark: bool) -> Arc<Image> {
    let dot = if dark { "#2F3138" } else { "#F0F1F3" };
    let mut dots = String::new();
    for (radius, count, size, turn) in [(92., 16, 6.5, 0.), (122., 18, 9.5, 0.17)] {
        for i in 0..count {
            let a = i as f32 / count as f32 * std::f32::consts::TAU + turn
                - std::f32::consts::FRAC_PI_2;
            let (x, y): (f32, f32) = (140. + a.cos() * radius, 134. + a.sin() * radius);
            if y < 218. {
                dots.push_str(&format!(
                    r#"<circle cx="{x:.1}" cy="{y:.1}" r="{size}" fill="{dot}"/>"#
                ));
            }
        }
    }
    let (top, bottom, glow, glow_alpha) = match (kind, dark) {
        (Emblem::Lock, false) => ("#FDF3DF", "#F8E2BA", "#E2AC4A", 0.36),
        (Emblem::Lock, true) => ("#4A3D25", "#352C1C", "#E2AC4A", 0.3),
        (Emblem::Folder, false) => ("#F1F7FD", "#D8E8F7", "#508CC8", 0.3),
        (Emblem::Folder, true) => ("#2E3B4C", "#232D3A", "#508CC8", 0.3),
    };
    let ring = if dark { "#3A3D45" } else { "#FFFFFF" };
    let picture = match kind {
        Emblem::Folder => {
            let (back, a, b, edge) = if dark {
                ("#4C7FB0", "#86B4DA", "#4F83B4", "#3A3E48")
            } else {
                ("#8FBFE6", "#C4DDF2", "#8DBAE0", "#FFFFFF")
            };
            format!(
                r##"<defs><linearGradient id="pic" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>
<g transform="translate(97 96) scale(0.573) rotate(-9 75 65)"><path d="M20 28q0-12 12-12h28q6 0 10 5l5 6h44q12 0 12 12v62q0 13-13 13H33q-13 0-13-13Z" fill="{back}" stroke="{edge}" stroke-width="11" stroke-linejoin="round"/><path d="M20 28q0-12 12-12h28q6 0 10 5l5 6h44q12 0 12 12v62q0 13-13 13H33q-13 0-13-13Z" fill="{back}"/><path d="M20 50q0-11 11-11h89q11 0 11 11v51q0 13-13 13H33q-13 0-13-13Z" fill="url(#pic)"/></g>"##
            )
        }
        Emblem::Lock => r##"<defs><linearGradient id="pic" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFD06B"/><stop offset="1" stop-color="#EE9E25"/></linearGradient></defs>
<g transform="translate(99 93) scale(0.911) rotate(-9 45 45)"><path d="M29 42V30a16 16 0 0 1 32 0v12" fill="none" stroke="#A5ABB6" stroke-width="7.5" stroke-linecap="round"/><rect x="19" y="39" width="52" height="40" rx="12" fill="url(#pic)"/><circle cx="45" cy="56" r="5" fill="#5D430F"/><rect x="42.5" y="57" width="5" height="11" rx="2.5" fill="#5D430F"/></g>"##
            .to_string(),
    };
    let (w, h) = EMBLEM_SIZE;
    let under = backdrop(dot);
    svg_image(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs><linearGradient id="disc" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient><filter id="glow" x="-0.5" y="-0.5" width="2" height="2"><feGaussianBlur stdDeviation="14"/></filter></defs>{under}{dots}<circle cx="140" cy="148" r="62" fill="{glow}" opacity="{glow_alpha}" filter="url(#glow)"/><circle cx="140" cy="134" r="65" fill="url(#disc)" stroke="{ring}" stroke-width="2"/>{picture}</svg>"##
    ))
}

/// Centred picture, title and text, with room for buttons below.
pub fn message(kind: Emblem, title: &'static str, text: &'static str, p: &Palette) -> Div {
    let (w, h) = EMBLEM_SIZE;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(px(36.))
        .pb(px(18.))
        .text_center()
        .child(img(emblem(kind, p.dark)).flex_none().w(px(w)).h(px(h)))
        .child(
            div()
                .max_w(px(330.))
                .text_size(px(19.))
                .line_height(px(25.))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .child(
            div()
                .mt(px(6.))
                .max_w(px(350.))
                .text_color(p.muted)
                .child(text),
        )
}
