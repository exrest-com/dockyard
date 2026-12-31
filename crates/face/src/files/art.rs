//! Obrazki okna „Pliki”: własne ikony, foldery w kolorze akcentu, miniatury i ikony z Windows. O te ostatnie okno prosi tylko dla tego,
//! co widać, najwyżej o cztery naraz.

use super::{
    data::*,
    words::{ending, room_of},
    Msg, Window,
};
use crate::theme::Theme;
use canvas::{
    color::{black, rgb, white, Color},
    curve::{keys, over, EASE, SPRING},
    geom::{pt, rect, Mat, Point},
    gfx::Picture,
    node::{blank, icon, part, stack, Id, Node},
    stage::Cx,
    svg::Icon,
};
use std::{collections::HashMap, rc::Rc};

/* ---- własne ikony ---- */

macro_rules! line {
    ($shape:expr) => {
        concat!(r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">"#, $shape, "</svg>")
    };
}

/// Klasy w środku mówią, która część rusza się po najechaniu.
fn shape(name: &str) -> &'static str {
    match name {
        "back" => line!(r#"<path class="left" d="m12 5-5 5 5 5"/>"#),
        "next" => line!(r#"<path class="right" d="m8 5 5 5-5 5"/>"#),
        "up" => line!(r#"<path class="rise" d="m5 9 5-5 5 5M10 4v12"/>"#),
        "home" => line!(r#"<path class="hop" d="M3.5 9.5 10 4l6.500 5.500V16h-4.200v-4H7.700v4H3.500z"/>"#),
        "recent" => line!(r#"<circle cx="10" cy="10" r="6.800" fill="currentColor" stroke="none" opacity=".16"/><circle cx="10" cy="10" r="6.800"/><path class="hand" d="M10 6.300V10l2.600 1.600"/>"#),
        "desktop" => line!(r#"<rect class="hop" x="2.800" y="4" width="14.400" height="9.600" rx="1.900" fill="currentColor" stroke="none" opacity=".16"/><rect class="hop" x="2.800" y="4" width="14.400" height="9.600" rx="1.900"/><path d="M7.300 16.500h5.400M10 13.600v2.900"/>"#),
        "documents" => line!(r#"<g class="hop"><path d="M5 4.600A1.600 1.600 0 0 1 6.600 3h4.600L15 6.800v8.600a1.600 1.600 0 0 1-1.600 1.600H6.600A1.600 1.600 0 0 1 5 15.400z" fill="currentColor" stroke="none" opacity=".16"/><path d="M5 4.600A1.600 1.600 0 0 1 6.600 3h4.600L15 6.800v8.600a1.600 1.600 0 0 1-1.600 1.600H6.600A1.600 1.600 0 0 1 5 15.400z"/><path d="M11 3.200V7h3.800M7.800 10.200h4.400M7.800 13h3"/></g>"#),
        "downloads" => line!(r#"<path class="sink" d="M10 3.200v8.300M6.700 8.400l3.300 3.300 3.300-3.300"/><path d="M3.200 12.600v2.300a1.900 1.900 0 0 0 1.900 1.900h9.800a1.900 1.900 0 0 0 1.900-1.900v-2.300" fill="currentColor" stroke="none" opacity=".16"/><path d="M3.200 12.600v2.300a1.900 1.900 0 0 0 1.900 1.900h9.800a1.900 1.900 0 0 0 1.900-1.900v-2.300"/>"#),
        "pictures" => line!(r#"<rect x="2.800" y="4" width="14.400" height="12" rx="2" fill="currentColor" stroke="none" opacity=".16"/><rect x="2.800" y="4" width="14.400" height="12" rx="2"/><path class="hop" d="m3.400 14.300 3.800-4 2.900 2.900 2.200-2.200 4.200 4"/><path class="blink" d="M13 7.600h.01"/>"#),
        "music" => line!(r#"<g class="tilt"><path d="M7.600 14.600a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0zM16.200 13a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0z" fill="currentColor" stroke="none" opacity=".16"/><path d="M7.600 14.600a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0zM16.200 13a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0z"/><path d="M7.600 14.600V5.200l8.600-1.800V13M7.600 8.200l8.600-1.800"/></g>"#),
        "videos" => line!(r#"<rect x="2.800" y="4.500" width="14.400" height="11" rx="2" fill="currentColor" stroke="none" opacity=".16"/><rect x="2.800" y="4.500" width="14.400" height="11" rx="2"/><path class="grow" d="M8.500 7.700v4.600l3.900-2.300z"/>"#),
        "drive" => line!(r#"<path d="M3 11.200 5.100 5.400a1.700 1.700 0 0 1 1.600-1.100h6.600a1.700 1.700 0 0 1 1.600 1.100L17 11.200"/><path d="M3 11.200h14v2.900a1.700 1.700 0 0 1-1.700 1.700H4.700A1.700 1.700 0 0 1 3 14.100z" fill="currentColor" stroke="none" opacity=".16"/><path d="M3 11.200h14v2.900a1.700 1.700 0 0 1-1.700 1.700H4.700A1.700 1.700 0 0 1 3 14.100z"/><path class="blink" d="M11.700 13.500h.01M14.200 13.500h.01"/>"#),
        "removable" => line!(r#"<path class="hop" d="M7 8V3.300h6V8M9 5.600h.01M11 5.600h.01"/><path d="M5.300 9.600A1.600 1.600 0 0 1 6.900 8h6.200a1.600 1.600 0 0 1 1.600 1.600V14a2.800 2.800 0 0 1-2.800 2.800H8.100A2.800 2.800 0 0 1 5.300 14z" fill="currentColor" stroke="none" opacity=".16"/><path d="M5.300 9.600A1.600 1.600 0 0 1 6.900 8h6.200a1.600 1.600 0 0 1 1.600 1.600V14a2.800 2.800 0 0 1-2.800 2.800H8.100A2.800 2.800 0 0 1 5.300 14z"/>"#),
        "network" => line!(r#"<path d="M4.300 7.200 5.600 3.900a1.400 1.400 0 0 1 1.300-.9h6.200a1.400 1.400 0 0 1 1.300.9l1.300 3.300"/><path d="M4.300 7.200h11.400v2.200a1.500 1.500 0 0 1-1.500 1.500H5.800a1.500 1.500 0 0 1-1.500-1.500z" fill="currentColor" stroke="none" opacity=".16"/><path d="M4.300 7.200h11.400v2.200a1.500 1.500 0 0 1-1.500 1.500H5.800a1.500 1.500 0 0 1-1.500-1.500z"/><path d="M10 10.900v3.300M3 16h4.700M12.300 16H17"/><circle class="grow" cx="10" cy="16" r="1.800"/>"#),
        "portable" => line!(r#"<rect x="4" y="3" width="12" height="9.800" rx="2" fill="currentColor" stroke="none" opacity=".16"/><rect x="4" y="3" width="12" height="9.800" rx="2"/><path class="blink" d="M7 10h.01"/><path d="M9.500 10h3.500"/><path class="sink" d="M10 12.800v1.900a2 2 0 0 0 2 2h4.200"/>"#),
        "disc" => line!(r#"<circle cx="10" cy="10" r="6.800" fill="currentColor" stroke="none" opacity=".16"/><circle cx="10" cy="10" r="6.800"/><circle class="grow" cx="10" cy="10" r="2"/><path class="turn" d="M6.300 10A3.700 3.700 0 0 1 10 6.300"/>"#),
        "computer" => line!(r#"<rect class="hop" x="4" y="4" width="12" height="8.800" rx="1.800" fill="currentColor" stroke="none" opacity=".16"/><rect class="hop" x="4" y="4" width="12" height="8.800" rx="1.800"/><path d="M2.500 15.800h15"/>"#),
        "search" => line!(r#"<g class="tilt"><circle cx="8.800" cy="8.800" r="4.700"/><path d="m12.300 12.300 3.900 3.900"/></g>"#),
        "grid" => line!(r#"<rect class="nw" x="4" y="4" width="5" height="5" rx="1.200"/><rect class="ne" x="11" y="4" width="5" height="5" rx="1.200"/><rect class="sw" x="4" y="11" width="5" height="5" rx="1.200"/><rect class="se" x="11" y="11" width="5" height="5" rx="1.200"/>"#),
        "list" => line!(r#"<path class="right" d="M4 5.500h12"/><path d="M4 10h12"/><path class="left" d="M4 14.500h12"/>"#),
        "columns" => line!(r#"<rect x="3" y="4" width="14" height="12" rx="1.800"/><path class="left" d="M7.700 4v12"/><path class="right" d="M12.300 4v12"/>"#),
        "gallery" => line!(r#"<rect class="grow" x="3" y="4" width="14" height="8" rx="1.600"/><path d="M4 15.500h2M9 15.500h2M14 15.500h2"/>"#),
        "sort" => line!(r#"<path class="sink" d="M6 4v12m-2.500-2.500L6 16l2.500-2.500"/><path class="rise" d="M14 16V4m-2.500 2.500L14 4l2.500 2.500"/>"#),
        "share" => line!(r#"<path class="rise" d="M10 12V3.500M7 6.300l3-2.800 3 2.800"/><path d="M6 9H5a.8.8 0 0 0-.8.8v5.900a.8.8 0 0 0 .8.800h10a.8.8 0 0 0 .8-.8V9.800A.8.8 0 0 0 15 9h-1"/>"#),
        "bin" => line!(r#"<path class="lid" d="M4 5.800h12M8 5.800V4.300A1.100 1.100 0 0 1 9.100 3.200h1.800A1.100 1.100 0 0 1 12 4.300v1.500"/><path d="m5.500 5.800.7 9.500a1.600 1.600 0 0 0 1.600 1.500h4.400a1.600 1.600 0 0 0 1.600-1.500l.7-9.500" fill="currentColor" stroke="none" opacity=".16"/><path d="m5.500 5.800.7 9.500a1.600 1.600 0 0 0 1.600 1.500h4.400a1.600 1.600 0 0 0 1.600-1.500l.7-9.500"/><path d="M8.500 9v4.500M11.500 9v4.500"/>"#),
        "close" => line!(r#"<path class="turn" d="m5.500 5.500 9 9m0-9-9 9"/>"#),
        "copy" => line!(r#"<rect class="sink" x="7.500" y="7" width="8.500" height="9.500" rx="1.600"/><path d="M12.500 7V5A1.500 1.500 0 0 0 11 3.500H5.500A1.500 1.500 0 0 0 4 5v6.500A1.500 1.500 0 0 0 5.500 13h2"/>"#),
        "tick" => line!(r#"<path d="m5 10.500 3.300 3.300L15 7"/>"#),
        "dots" => line!(r#"<path d="M5 10h.01M10 10h.01M15 10h.01"/>"#),
        _ => line!(r#"<path class="hop" d="M3 7a2 2 0 0 1 2-2h3l2 2h5a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#),
    }
}

pub(super) fn sign<M>(name: &str, size: f32) -> Node<M> {
    icon(shape(name), size)
}

/// Punkt we własnym prostokącie części rysunku, jak `transform-origin` z `transform-box: fill-box`.
fn pivot(icon: &Icon, class: &str, x: f32, y: f32) -> Point {
    let boxes = icon.parts.iter().filter(|part| part.class.iter().any(|own| own == class)).map(|part| part.path.tight());
    let r = boxes.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    }).unwrap_or(rect(10.0, 10.0, 0.0, 0.0));
    pt(r.x + r.w * x, r.y + r.h * y)
}

const MOVES: [&str; 16] = ["left", "right", "rise", "sink", "hop", "grow", "tilt", "turn", "blink", "hand", "lid", "nw", "ne", "sw", "se", "none"];

/// Ikona rusza się raz, zgodnie z tym, co przedstawia, gdy wskaźnik wejdzie na jej przycisk `id`, a wciśnięta trochę maleje.
pub(super) fn lively<M: 'static>(cx: &mut Cx, id: Id, name: &str, size: f32) -> Node<M> {
    let (hot, held) = (cx.hovered(id) || cx.ringed(id), cx.pressed(id));
    let small = 1.0 - 0.12 * cx.on(id.of("held"), held, over(180.0, EASE));
    let mut node = sign(name, size);
    if let Some(t) = cx.play(id.of("move"), hot as usize, 600.0).filter(|_| hot && !cx.still) {
        let drawn = canvas::svg::icon(shape(name));
        let far = keys(t, &[(0.4, 1.0)], EASE, 0.0);
        for class in MOVES.into_iter().filter(|class| drawn.parts.iter().any(|part| part.class.iter().any(|own| own == class))) {
            let turn = |degrees: f32, x: f32, y: f32| Mat::turn(degrees).around(pivot(&drawn, class, x, y));
            let shift = |x: f32, y: f32| Mat::shift(x * far, y * far);
            node = node.part(match class {
                "left" => part(class).mat(shift(-3.0, 0.0)),
                "right" => part(class).mat(shift(3.0, 0.0)),
                "rise" => part(class).mat(shift(0.0, -3.0)),
                "sink" => part(class).mat(shift(0.0, 3.0)),
                "nw" => part(class).mat(shift(-1.5, -1.5)),
                "ne" => part(class).mat(shift(1.5, -1.5)),
                "sw" => part(class).mat(shift(-1.5, 1.5)),
                "se" => part(class).mat(shift(1.5, 1.5)),
                "hop" => {
                    let up = keys(t, &[(0.35, 1.0)], EASE, 0.0);
                    part(class).mat(Mat::scale(1.0 + 0.04 * up, 1.0 + 0.04 * up).around(pivot(&drawn, class, 0.5, 0.5)).then(&Mat::shift(0.0, -2.0 * up)))
                }
                "grow" => part(class).mat(Mat::scale(1.0 - 0.32 * far, 1.0 - 0.32 * far).around(pivot(&drawn, class, 0.5, 0.5))),
                "tilt" => part(class).mat(turn(keys(t, &[(0.3, -12.0), (0.65, 8.0)], EASE, 0.0), 0.5, 0.5)),
                "turn" => part(class).mat(turn(90.0 * EASE.at(t), 0.5, 0.5)),
                "hand" => part(class).mat(turn(360.0 * EASE.at(t), 0.0, 1.0)),
                "lid" => part(class).mat(Mat::shift(0.0, -far).then(&turn(14.0 * far, 1.0, 1.0))),
                "blink" => part(class).opacity(keys(t, &[(0.25, 0.0), (0.5, 1.0), (0.75, 0.0)], EASE, 1.0)),
                _ => part(class),
            });
        }
    }
    if small < 1.0 { node.mat(Mat::scale(small, small)) } else { node }
}

/* ---- foldery, dyski i kartka ---- */

const FOLD: &str = r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><path class="rear" d="M4 11a6 6 0 0 1 6-6h13.400a6 6 0 0 1 4.400 1.900L32 11.400h22a6 6 0 0 1 6 6V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><g class="front"><path class="face" d="M4 20.500a5 5 0 0 1 5-5h46a5 5 0 0 1 5 5V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><path class="rim" fill="none" stroke="#fff" stroke-width="1" opacity=".45" d="M4.500 20.500A5 5 0 0 1 9 16h46a5 5 0 0 1 4.500 4.500"/></g></svg>"##;
/// Dopóki nie ma ikony z Windows i gdy jej zabraknie.
const SHEET: &str = r##"<svg fill="#f4f5f7" stroke="none" viewBox="0 0 48 60"><path d="M5 7a5 5 0 0 1 5-5h20l13 13v38a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5z"/><path fill="#cfd4dc" d="m30 2 13 13H34a4 4 0 0 1-4-4z"/><path fill="none" stroke="#b9c0ca" stroke-width="2.2" d="M13 26h22M13 33h22M13 40h14"/></svg>"##;

/// Duże dyski, każdy rodzaj inny.
fn large(name: &str) -> &'static str {
    match name {
        "drive" => r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><path class="rear" d="M13.500 9.500A6 6 0 0 1 19 6h26a6 6 0 0 1 5.500 3.500L60 31H4z"/><path class="face" d="M4 30a3 3 0 0 1 3-3h50a3 3 0 0 1 3 3v10a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><circle class="lamp" cx="51" cy="36.500" r="2.400"/><path class="rim" fill="none" stroke="#fff" stroke-width="1" opacity=".45" d="M10 36.500h16"/></svg>"##,
        "portable" => r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><path class="rear" d="M30 40h4v3a5 5 0 0 0 5 5h17v3H38a8 8 0 0 1-8-8z"/><rect class="face" x="11" y="3" width="42" height="38" rx="7"/><path class="rim" fill="none" stroke="#fff" stroke-width="1" opacity=".45" d="M11.500 10A6.500 6.500 0 0 1 18 3.500h28a6.500 6.500 0 0 1 6.500 6.500M19 33h13"/><circle class="lamp" cx="45" cy="33" r="2.400"/></svg>"##,
        "removable" => r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><path class="rear" d="M42 15h14a3 3 0 0 1 3 3v16a3 3 0 0 1-3 3H42z"/><path class="lamp" d="M49 20h5v4h-5zM49 28h5v4h-5z"/><rect class="face" x="5" y="10" width="40" height="32" rx="9"/><path class="rim" fill="none" stroke="#fff" stroke-width="1" opacity=".45" d="M5.500 19a8.500 8.500 0 0 1 8.500-8.500h22a8.500 8.500 0 0 1 8.500 8.500"/><circle class="lamp" cx="15" cy="26" r="2.600"/></svg>"##,
        "network" => r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><path class="rear" d="M17 5.500A5 5 0 0 1 21.500 3h21A5 5 0 0 1 47 5.500L54 20H10zM30.500 34h3v7h-3zM8 44h17v3H8zM39 44h17v3H39z"/><path class="face" d="M10 19.500a3 3 0 0 1 3-3h38a3 3 0 0 1 3 3V29a5 5 0 0 1-5 5H15a5 5 0 0 1-5-5z"/><circle class="lamp" cx="46.500" cy="25.500" r="2.200"/><circle class="face" cx="32" cy="45.500" r="5.500"/></svg>"##,
        "disc" => r##"<svg fill="currentColor" stroke="none" viewBox="0 0 64 52"><circle class="face" cx="32" cy="26" r="22"/><path class="rim" fill="none" stroke="#fff" stroke-width="1" opacity=".45" d="M16 26a16 16 0 0 1 16-16M22 26a10 10 0 0 1 10-10"/><circle class="rear" cx="32" cy="26" r="7.500"/><circle class="lamp" cx="32" cy="26" r="2.600"/></svg>"##,
        _ => FOLD,
    }
}

/// Który obrazek ma dysk, mały i duży.
pub(super) fn shape_of(drive: &Drive) -> &'static str {
    match drive.kind {
        DriveKind::Fixed if drive.portable => "portable",
        DriveKind::Fixed => "drive",
        DriveKind::Removable => "removable",
        DriveKind::Network => "network",
        DriveKind::Disc => "disc",
    }
}

/// Folder w kolorze akcentu szerokości `w`. `open` to uchylenie przodu, a `on` kolor napisu na zaznaczeniu w kolorze akcentu.
fn fold<M>(theme: &Theme, w: f32, drive: Option<&str>, open: f32, on: Option<Color>) -> Node<M> {
    let night = rgb(0x0b2a4a);
    let (rear, face) = on.map_or((theme.accent.mix(night, 0.28), theme.accent.mix(white(1.0), 0.12)), |on| (on.fade(0.62), on));
    let front = Mat { c: (-7.0 * open).to_radians().tan(), ..Mat::ID };
    let front = Mat::scale(1.0, 1.0 - 0.1 * open).then(&front).around(pt(32.0, 47.0));
    icon(drive.map_or(FOLD, large), w).size(w, w * 52.0 / 64.0).part(part("rear").ink(rear)).part(part("face").ink(face)).part(part("lamp").ink(theme.accent.mix(night, 0.65))).part(part("front").mat(front))
}

/// Pasek zajętości dysku.
pub(super) fn meter<M: 'static>(cx: &mut Cx, id: Id, theme: &Theme, drive: &Drive, h: f32, low: bool) -> Option<Node<M>> {
    let used = room_of(drive).used?;
    let used = cx.ease(id.of("used"), if used > 0.0 { used.max(0.02) } else { 0.0 }, over(500.0, EASE));
    let fill = if low { theme.text } else { theme.accent };
    Some(blank().h(h).round(h / 2.0).fill(theme.raised).clip().kid(blank().w(canvas::node::Len::Part(used)).h(h).round(h / 2.0).fill(fill).at(0.0, 0.0)))
}

/* ---- kolejka ---- */

const AT_ONCE: usize = 4;
/// Tyle bajtów obrazków trzymamy; starsze wczytają się od nowa.
const ROOM: usize = 24 << 20;

enum Thing {
    Picture(Option<Picture>),
    Info(Option<Rc<Info>>),
}

struct Kept {
    thing: Thing,
    used: u64,
}

impl Kept {
    fn weight(&self) -> usize {
        match &self.thing {
            Thing::Picture(Some(picture)) => picture.data.len(),
            _ => 300,
        }
    }
}

#[derive(Default)]
pub(super) struct Art {
    kept: HashMap<String, Kept>,
    /// Czekające i te, na które program właśnie odpowiada. Ostatnio dopisane jest tym, na co człowiek właśnie patrzy.
    jobs: Vec<(String, Act, bool)>,
    wanted: Vec<(String, Act)>,
    frame: u64,
}

impl Art {
    fn want(&mut self, key: String, act: impl FnOnce(String) -> Act) -> Option<&Thing> {
        let frame = self.frame;
        if self.kept.contains_key(&key) {
            return self.kept.get_mut(&key).map(|kept| {
                kept.used = frame;
                &kept.thing
            });
        }
        let act = act(key.clone());
        self.wanted.push((key, act));
        None
    }
    fn picture(&mut self, key: String, path: &str, size: u32, kind: Image) -> Option<Option<Picture>> {
        match self.want(key, |key| Act::Image { key, path: path.into(), size, kind }) {
            Some(Thing::Picture(picture)) => Some(picture.clone()),
            _ => None,
        }
    }
    fn put(&mut self, key: String, thing: Thing) {
        self.jobs.retain(|job| job.0 != key);
        self.kept.insert(key, Kept { thing, used: self.frame });
    }
    /// Brak ikony to chwilowy kłopot, więc w nowym miejscu pytamy jeszcze raz.
    pub fn forgive(&mut self) {
        self.kept.retain(|key, kept| !(key.starts_with('i') && matches!(kept.thing, Thing::Picture(None))));
    }

    /// Koniec klatki: o to, czego nikt już nie potrzebuje, nie ma po co pytać. Oddaje prośby do wysłania.
    pub fn settle(&mut self) -> Vec<Act> {
        let wanted = std::mem::take(&mut self.wanted);
        self.jobs.retain(|(key, _, running)| *running || wanted.iter().any(|each| each.0 == *key));
        for (key, act) in wanted {
            if !self.jobs.iter().any(|job| job.0 == key) {
                self.jobs.push((key, act, false));
            }
        }
        let mut free = AT_ONCE.saturating_sub(self.jobs.iter().filter(|job| job.2).count());
        let mut acts = Vec::new();
        for job in self.jobs.iter_mut().rev().filter(|job| !job.2) {
            if free == 0 {
                break;
            }
            (job.2, free) = (true, free - 1);
            acts.push(job.1.clone());
        }
        self.trim();
        self.frame += 1;
        acts
    }
    fn trim(&mut self) {
        let mut weight: usize = self.kept.values().map(Kept::weight).sum();
        if weight <= ROOM {
            return;
        }
        let mut old: Vec<(u64, String)> = self.kept.iter().filter(|(_, kept)| kept.used < self.frame).map(|(key, kept)| (kept.used, key.clone())).collect();
        old.sort();
        for (_, key) in old {
            if weight <= ROOM {
                break;
            }
            weight -= self.kept.remove(&key).map_or(0, |kept| kept.weight());
        }
    }
    #[cfg(test)]
    pub fn weight(&self) -> usize {
        self.kept.values().map(Kept::weight).sum()
    }
}

/* ---- rysowanie ---- */

/// Tych ikon nie da się pamiętać dla rozszerzenia, bo każdy plik ma swoją.
const OWN: [&str; 4] = ["exe", "lnk", "ico", "url"];
/// Tu miniatury nie bywa, więc nie ma po co pytać.
const PLAIN: [&str; 32] = [
    "exe", "lnk", "ico", "url", "dll", "sys", "msi", "bat", "cmd", "ps1", "txt", "log", "ini", "cfg", "json", "xml", "yml", "yaml", "toml", "zip", "rar", "7z", "gz", "tar", "iso", "ttf", "otf", "woff", "woff2", "db",
    "dat", "bin",
];
const PHOTOS: [&str; 18] = ["jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "raw", "cr2", "nef", "arw", "dng", "svg"];
const MEDIA: [&str; 15] = ["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "mp3", "flac", "m4a", "wav", "ogg", "opus", "wma", "aac"];

pub(super) fn is_media(end: &str) -> bool {
    MEDIA.contains(&end)
}
pub(super) fn is_seen(end: &str) -> bool {
    PHOTOS.contains(&end) || is_media(end)
}

fn mark(entry: &Entry) -> String {
    format!("{}|{}", entry.path, entry.changed.map_or(String::new(), |at| at.to_string()))
}

/// Co narysować w miejscu pliku.
pub(super) enum Seen {
    Fold(Option<&'static str>),
    /// Miniatura: `sheet` to wysoki dokument, a `whole` obrazek, którego nie wolno przyciąć.
    Thumb { picture: Picture, sheet: bool, whole: bool },
    Sign(Picture),
    Doc,
    Wait,
}

impl Seen {
    /// Folder rusza się inaczej niż pliki.
    pub fn is_fold(&self) -> bool {
        matches!(self, Seen::Fold(_))
    }

    /// Obrazek z pudełkami, w których się mieści: folder, miniatura, ikona i kartka.
    pub fn small(self, theme: &Theme, fold_w: f32, thumb: (f32, f32, f32), icon_side: f32, on: Option<Color>) -> Node<Msg> {
        match self {
            Seen::Fold(drive) => fold(theme, fold_w, drive, 0.0, on),
            Seen::Thumb { picture, .. } => pictured(picture, thumb.0, thumb.1).round(thumb.2).cover(),
            Seen::Sign(picture) => pictured(picture, icon_side, icon_side),
            Seen::Doc => doc(icon_side, icon_side),
            Seen::Wait => blank(),
        }
    }
}

pub(super) fn pictured<M>(picture: Picture, w: f32, h: f32) -> Node<M> {
    canvas::node::picture(picture, w, h)
}
pub(super) fn doc<M>(w: f32, h: f32) -> Node<M> {
    icon(SHEET, w).size(w, h).ink(white(1.0)) // przezroczystość napisów nie jest dla kartek
}
/// Rozmiar obrazka zmniejszonego tak, żeby się zmieścił; mniejszy zostaje, jaki jest.
pub(super) fn fit(picture: &Picture, w: f32, h: f32, scale: f32) -> (f32, f32) {
    let (pw, ph) = (picture.w as f32 / scale, picture.h as f32 / scale);
    let k = (w / pw).min(h / ph).min(1.0);
    (pw * k, ph * k)
}
/// Folder z cieniem pod przodem, bo cień rzuca tylko prostokąt.
pub(super) fn shaded_fold<M>(theme: &Theme, w: f32, drive: Option<&str>, open: f32, (y, blur, dark): (f32, f32, f32)) -> Node<M> {
    let k = w / 64.0;
    stack([blank().size(56.0 * k, 32.0 * k).at(4.0 * k, 15.0 * k).round(6.0 * k).shadow(0.0, y, blur, black(dark)), fold(theme, w, drive, open, None).at(0.0, 0.0)]).size(w, w * 52.0 / 64.0)
}
/// Jak folder uchyla się i unosi pod wskaźnikiem: (uchylenie, unoszenie).
pub(super) fn lift(cx: &mut Cx, id: Id, hot: bool) -> f32 {
    cx.on(id.of("lift"), hot, SPRING)
}

impl Window {
    fn pixels(size: f32, scale: f32) -> u32 {
        (((size * scale) / 32.0).ceil() as u32 * 32).clamp(32, 1600)
    }

    /// `large` to miniatura, `small` ikona, w pikselach okna. `drive` to dysk, gdy rysujemy jego.
    pub(super) fn seen(&mut self, entry: &Entry, (large, small): (f32, f32), drive: Option<&Drive>, scale: f32) -> Seen {
        if entry.folder {
            return Seen::Fold(drive.map(shape_of));
        }
        let end = ending(entry);
        if !PLAIN.contains(&end.as_str()) && end != "tmp" {
            let size = Self::pixels(large, scale);
            match self.art.picture(format!("t{size}|{}", mark(entry)), &entry.path, size, Image::Thumb) {
                None => return Seen::Wait,
                Some(Some(picture)) => {
                    let shape = picture.w as f32 / picture.h.max(1) as f32;
                    // Dokument jest wysoki: przycięty do poziomego kafelka straciłby treść.
                    let sheet = shape < 0.9 && !PHOTOS.contains(&end.as_str());
                    return Seen::Thumb { picture, sheet, whole: !(1.15..=2.1).contains(&shape) };
                }
                Some(None) => {}
            }
        }
        let size = Self::pixels(small, scale);
        let key = if OWN.contains(&end.as_str()) { format!("i{size}|{}", mark(entry)) } else { format!("i{size}|.{end}") };
        match self.art.picture(key, &entry.path, size, Image::Icon) {
            Some(Some(picture)) => Seen::Sign(picture),
            _ => Seen::Doc,
        }
    }

    /// Szczegóły pliku przez tę samą kolejkę; nic, dopóki nie przyjdą albo gdy ich nie ma.
    pub(super) fn info_of(&mut self, entry: &Entry) -> Option<Rc<Info>> {
        match self.art.want(format!("f|{}", mark(entry)), |key| Act::Info { key, path: entry.path.clone() }) {
            Some(Thing::Info(info)) => info.clone(),
            _ => None,
        }
    }

    /// Odpowiedź na `Act::Image`; nic, gdy obrazka nie ma. Przychodzi zawsze, bo okno czeka na najwyżej cztery naraz.
    pub fn picture(&mut self, key: &str, picture: Option<Picture>, cx: &mut Cx) {
        if !self.peeked(key, &picture) {
            self.art.put(key.into(), Thing::Picture(picture));
        }
        cx.redraw();
    }
    /// Odpowiedź na `Act::Info`; nic, gdy się nie udało. Też przychodzi zawsze.
    pub fn facts(&mut self, key: &str, info: Option<Info>, cx: &mut Cx) {
        self.art.put(key.into(), Thing::Info(info.map(Rc::new)));
        cx.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(art: &mut Art, name: usize) -> bool {
        art.picture(format!("t{name}"), "x", 32, Image::Thumb).is_some()
    }

    #[test]
    fn four_are_asked_at_once_newest_first_and_what_left_the_screen_is_dropped() {
        let mut art = Art::default();
        (0..10).for_each(|n| _ = ask(&mut art, n));
        let keys = |acts: Vec<Act>| acts.into_iter().map(|act| match act { Act::Image { key, .. } => key, _ => unreachable!() }).collect::<Vec<_>>();
        assert_eq!(keys(art.settle()), ["t9", "t8", "t7", "t6"]);
        (4..8).for_each(|n| _ = ask(&mut art, n));
        assert!(art.settle().is_empty(), "wszystkie cztery miejsca są zajęte");
        art.put("t9".into(), Thing::Picture(None));
        (4..8).for_each(|n| _ = ask(&mut art, n));
        assert_eq!(keys(art.settle()), ["t5"]);
        assert_eq!(art.jobs.len(), 5);
    }

    #[test]
    fn far_pictures_are_forgotten_but_never_the_seen_ones() {
        let mut art = Art::default();
        let big = || Thing::Picture(Some(Picture::new(1024, 1024, vec![0; 4 << 20])));
        for n in 0..10 {
            art.put(format!("t{n}"), big());
            art.settle();
        }
        assert_eq!(art.weight(), ROOM);
        assert!(!ask(&mut art, 0) && ask(&mut art, 9));
        art.settle();
        for n in 20..30 {
            art.put(format!("t{n}"), big());
        }
        (20..30).for_each(|n| assert!(ask(&mut art, n)));
        art.settle();
        assert_eq!(art.weight(), 10 * (4 << 20));
    }
}
