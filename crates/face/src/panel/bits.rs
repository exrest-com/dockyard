//! Drobne elementy paska: kafelki, ikony programów, głośność, sieć, bateria i zegar.

use super::{helper::Helper, wide, Group, Msg, Status};
use crate::{
    album::{self, Found, Key},
    look::{Edge, Look},
    music::SPEAKER,
    rail::Rail,
    sign::{start_sign_in, Orb, StartMark},
    theme,
    touch::{grown, lit, pose, reach, Pose, REST},
};
use canvas::{
    curve::{keys, over, BOTH, EASE, OUT, PLAIN},
    geom::{pt, Edges, Mat, Rect},
    gfx::{pen, Cmd, Paint, Pen, Shape},
    node::{blank, draw, icon, part, picture, row, stack, text, Id, Node, Place, Role},
    stage::Cx,
    svg::Path,
};
use std::rc::Rc;
use words::{pick, say};

const LENS: &str = r#"<svg viewBox="0 0 20 20"><circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/></svg>"#;
const ARROW: &str = r#"<svg viewBox="0 0 20 20"><path d="m5.5 12 4.5-4.5 4.5 4.5"/></svg>"#;
const WIFI: &str = r#"<svg viewBox="0 0 20 20"><path d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle class="dot" fill="currentColor" stroke="none" cx="10" cy="14.4" r="1.4"/></svg>"#;
const WIRED: &str = r#"<svg viewBox="0 0 20 20"><rect x="3" y="4" width="14" height="9.5" rx="1.6"/><path d="M10 13.5v3M7 16.5h6"/></svg>"#;
const OFFLINE: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="m5.4 5.4 9.2 9.2"/></svg>"#;

pub fn tile(rail: &Rail) -> f32 {
    if rail.low { 32.0 } else { 40.0 }
}
pub fn slim(rail: &Rail) -> f32 {
    if rail.low { 24.0 } else { 26.0 }
}
/// Bok ikony programu.
pub fn picture_side(rail: &Rail) -> f32 {
    (rail.cell - 6.0).min(24.0)
}
fn sign_side(rail: &Rail) -> f32 {
    rail.sign.min(18.0)
}

/// Kafelek: jaśnieje pod kursorem, a na pasie odpowiada na całej wysokości paska.
fn button(cx: &mut Cx, rail: &Rail, id: Id, width: f32, inside: Vec<Node<Msg>>, on: bool, about: &str) -> Node<Msg> {
    let hovered = cx.hovered(id);
    let field = stack(inside).id(id.of("field")).size(width, rail.cell).round(theme::now().small);
    let field = lit(cx, field, id, on || hovered);
    let node = reach(rail, field, id).role(Role::Button, about.replace('\n', ". "));
    if about.is_empty() { node } else { node.tip(about) }
}

pub fn start(cx: &mut Cx, rail: &Rail, look: &Look) -> Node<Msg> {
    let id = Id::from("start");
    let natural = StartMark::natural(look.style.bar.look);
    let stamp = look.sign.get("stamp").map(|stamp| stamp.to_string()).unwrap_or_default();
    let (mark, own) = match look.sign.get("mark").and_then(|mark| mark.as_str()) {
        Some("dockyard") => (StartMark::Dockyard, None),
        Some("windows") => (StartMark::Windows, None),
        Some("apple") => (StartMark::Apple, None),
        Some("dots") => (StartMark::Dots, None),
        Some("rocket") => (StartMark::Rocket, None),
        // Gdy obrazka już nie ma, zostaje znak ze stylu.
        Some("own") => match album::find(&Key::Own(format!("start {stamp}"))).picture() {
            Some(picture) => (StartMark::Own, Some(picture)),
            None => (natural, None),
        },
        _ => (natural, None),
    };
    let sign = start_sign_in(cx, id, mark, rail.sign, own).layer();
    button(cx, rail, id, tile(rail), vec![sign], false, "Start").click(Msg::Popup("start", id))
}

pub fn search(cx: &mut Cx, rail: &Rail) -> Node<Msg> {
    let id = Id::from("search");
    let (hovered, pressed) = (cx.hovered(id), cx.pressed(id));
    let mat = pose(cx, id.of("icon"), hovered, pressed, Pose { turn: -18.0, size: 1.18, ..REST }, grown(0.84));
    let lens = icon(LENS, rail.sign).layer().mat(mat);
    button(cx, rail, id, tile(rail), vec![lens], false, pick("Szukaj", "Search")).click(Msg::Popup("search", id))
}

pub fn assistant(cx: &mut Cx, rail: &Rail, look: &Look, helper: &Helper) -> Node<Msg> {
    let id = Id::from("assistant");
    let theme = theme::now();
    let mut inside = Vec::new();
    if helper.foreign() {
        inside.push(halt(cx, id, picture_side(rail)));
    } else {
        let orb = Orb::chosen(look, rail.sign).working(helper.works());
        inside.push(orb.node_in(cx, id).layer());
    }
    if helper.mic() {
        // Pasek Windows jest schowany, więc tylko ta kropka i podpowiedź mówią, że mikrofon działa.
        let (top, right, side) = if rail.low { (0.0, 4.0, 7.0) } else { (4.0, 6.0, 8.0) };
        let ring = blank().size(side + 4.0, side + 4.0).round(side / 2.0 + 2.0).fill(theme.solid).kid(blank().at(2.0, 2.0).size(side, side).round(side / 2.0).fill(theme.good));
        inside.push(ring.place(Place { t: Some(top - 2.0), r: Some(right - 2.0), ..Place::default() }).layer());
    }
    let click = if helper.foreign() { Msg::Stop } else { Msg::Assistant };
    button(cx, rail, id, tile(rail), inside, false, &helper.about()).click(click)
}

/// Gdy steruje inna aplikacja, znak asystenta zastępuje kwadrat „stop” w kręcącym się pierścieniu.
fn halt(cx: &mut Cx, id: Id, side: f32) -> Node<Msg> {
    let theme = theme::now();
    let turn = if cx.still { 0.0 } else { cx.round(900.0, 16.0) * 360.0 };
    let (line, accent) = (theme.line, theme.accent);
    let ring = draw(side, side, move |r: Rect, _| {
        let c = pt(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let arc = |from: f32, sweep: f32| Shape::Path(Rc::new(Path::arc(c, r.w / 2.0 - 1.0, from, sweep)), Mat::ID);
        let flat = Pen { square: true, ..pen(2.0) };
        vec![Cmd::Line(arc(45.0, 270.0), Paint::Solid(line), flat.clone()), Cmd::Line(arc(-45.0, 90.0), Paint::Solid(accent), flat)]
    });
    stack([ring.id(id.of("ring")).layer().mat(Mat::turn(turn)), blank().size(8.0, 8.0).round(2.0).fill(theme.text).place(Place::default()).layer()]).size(side, side)
}

/// Otwarty program. Kreska pod ikoną: krótka to otwarty, długa aktywny, a podwójna kilka okien.
pub fn app(cx: &mut Cx, rail: &Rail, group: &Group, previews: bool) -> Node<Msg> {
    let id = Id::from("app").of(group.target.as_str());
    let theme = theme::now();
    let side = picture_side(rail);
    let (hovered, pressed) = (cx.hovered(id), cx.pressed(id));
    let mut mat = pose(cx, id.of("icon"), hovered, pressed, Pose { y: -1.0, size: 1.1, ..REST }, grown(0.84));
    if let Some(since) = cx.since(id.of("jiggle"), hovered as usize).filter(|since| hovered && *since < 500.0 && !cx.still) {
        cx.soon();
        mat = mat.then(&Mat::turn(keys(since as f32 / 500.0, &[(0.25, -7.0), (0.55, 5.0), (0.8, -2.0)], OUT, 0.0)));
    }
    let image = match album::find(&Key::Icon(group.target.clone())) {
        Found::Here(image) => picture(image, side, side),
        // Dopóki nie ma obrazka, zastępuje go litera, żeby miejsce nigdy nie było puste.
        found => {
            let age = cx.age(id.of("letter"));
            if matches!(found, Found::Soon) && age < 250.0 {
                cx.later(250.0 - age);
                blank().size(side, side)
            } else {
                let letter: String = group.name.trim().chars().take(1).flat_map(char::to_uppercase).collect();
                stack([text(letter).font(13.0, 600)]).size(side, side).round(side * 0.25).fill(theme.raised)
            }
        }
    };
    let many = group.windows.len() > 1;
    let (high, low) = if rail.low { (2.0, 0.0) } else { (2.5, 1.0) };
    let long = cx.ease(id.of("mark"), if group.active { 16.0 } else { 5.0 }, over(180.0, EASE));
    let ink = cx.tint(id.of("ink"), if group.active { theme.accent } else { theme.muted }, over(180.0, PLAIN));
    let line = |width: f32, color| blank().size(width, high).round(high.min(2.0)).fill(color);
    let mut mark = row([line(long, ink)]).gap(2.0).place(Place { b: Some(low), ..Place::default() });
    if many {
        mark = mark.kid(line(5.0, if group.active { theme.accent } else { theme.muted }));
    }
    let label = if many { say!("{} (okna: {})", "{} (windows: {})", group.name, group.windows.len()) } else { group.windows.first().map_or(group.name.clone(), |window| window.title.clone()) };
    let node = button(cx, rail, id, tile(rail), vec![image.layer().mat(mat), mark], group.active, if many && previews { "" } else { &label });
    node.role(Role::Button, label).click(Msg::App(group.target.clone(), id)).context(Msg::AppMenu(group.target.clone())).enter(Msg::AppOver(group.target.clone(), id))
}

pub fn tray(cx: &mut Cx, rail: &Rail) -> Node<Msg> {
    let id = Id::from("tray");
    let (hovered, pressed) = (cx.hovered(id), cx.pressed(id));
    // Okienko otwiera się w dół, więc i strzałka wskazuje w dół.
    let up = if rail.edge == Edge::Top { -1.0 } else { 1.0 };
    let mat = Mat::scale(1.0, up).then(&pose(cx, id.of("icon"), hovered, pressed, Pose { y: -2.0 * up, ..REST }, grown(0.84)));
    let arrow = icon(ARROW, 16.0).ink(theme::now().muted).layer().mat(mat);
    button(cx, rail, id, slim(rail), vec![arrow], false, pick("Ukryte ikony", "Hidden icons")).click(Msg::Popup("tray", id))
}

/// Praca na plikach, tylko w wyspie.
pub fn copying(cx: &mut Cx, rail: &Rail, percent: f32) -> Node<Msg> {
    let id = Id::from("copying");
    let accent = theme::now().accent;
    let part = cx.ease(id.of("part"), percent / 100.0, over(300.0, canvas::curve::Curve::Linear));
    let ring = draw(20.0, 20.0, move |r: Rect, _| {
        let c = pt(r.x + 10.0, r.y + 10.0);
        let mut list = vec![Cmd::Line(Shape::Oval(Rect { x: c.x - 7.5, y: c.y - 7.5, w: 15.0, h: 15.0 }), Paint::Solid(accent.fade(0.22)), pen(2.6))];
        if part > 0.0 {
            list.push(Cmd::Line(Shape::Path(Rc::new(Path::arc(c, 7.5, 0.0, 360.0 * part.min(0.9999))), Mat::ID), Paint::Solid(accent), pen(2.6)));
        }
        list
    });
    let about = say!("Praca na plikach: {}%", "Working on files: {}%", percent.round());
    stack([ring.layer()]).size(tile(rail), rail.cell).id(id).tip(about.clone()).role(Role::Meter, about)
}

/* ---- stan komputera ---- */

pub fn status_wide(rail: &Rail, status: &Status) -> f32 {
    18.0 + 2.0 * sign_side(rail) + 8.0 + if status.battery.is_some() { 30.0 } else { 0.0 }
}

pub fn status(cx: &mut Cx, rail: &Rail, status: &Status, turning: bool) -> Node<Msg> {
    let id = Id::from("status");
    let theme = theme::now();
    let side = sign_side(rail);
    let hovered = cx.hovered(id) && !cx.still;
    let pulse = |cx: &mut Cx, late: f64| {
        if !hovered {
            return 1.0;
        }
        let since = cx.since(id.of("pulse"), 1usize).unwrap_or(0.0) - late;
        cx.soon();
        if since < 0.0 { 1.0 } else { keys((since / 1000.0).fract() as f32, &[(0.4, 0.25)], BOTH, 1.0) }
    };
    if !hovered {
        cx.since(id.of("pulse"), 0usize);
    }
    let (near, far) = (pulse(cx, 0.0), pulse(cx, 180.0));
    let volume = status.volume.filter(|_| !status.muted).unwrap_or(0);
    let network = if turning {
        // Liczba staje w miejscu ikony sieci, więc nic obok się nie przesuwa.
        let level = match status.volume { None => "–".to_owned(), Some(_) if status.muted => "0".into(), Some(level) => level.to_string() };
        stack([text(level).font(12.0, 600).tabular()]).w(18.0).margin(Edges::sides(0.0, (side - 18.0) / 2.0))
    } else {
        match status.network.as_str() {
            "wifi" => icon(WIFI, side).part(part("dot").opacity(near)),
            "wired" => icon(WIRED, side),
            _ => icon(OFFLINE, side),
        }
    };
    let show = |yes: bool, opacity: f32| if yes { opacity } else { 0.0 };
    let sound = icon(SPEAKER, side).part(part("low").opacity(show(volume > 0, near))).part(part("high").opacity(show(volume >= 50, far))).part(part("mute").opacity(show(volume == 0, 1.0)));
    let mut inside = row([network, sound]).gap(8.0).pad(Edges::sides(0.0, 9.0));
    if let Some(battery) = status.battery {
        let color = if status.charging { theme.accent } else if battery <= 20 { theme.danger } else { theme.text };
        let fill = blank().at(3.0, 3.0).size(16.0 * battery.min(100) as f32 / 100.0, 5.0).round(1.0).fill(color);
        inside = inside.kid(blank().size(22.0, 11.0).round(3.5).edge(1.5, theme.text).kid(fill));
    }
    // Dymek wyskakuje przy kursorze, więc podczas kręcenia zasłaniałby głośność.
    let hint = if turning { String::new() } else { about(status) };
    let node = button(cx, rail, id, status_wide(rail, status), vec![inside.layer()], false, &hint);
    node.role(Role::Button, pick("Centrum sterowania", "Control center")).click(Msg::Popup("quick", id)).wheel(Msg::Turn)
}

fn about(status: &Status) -> String {
    let network = match status.network.as_str() {
        "wifi" => "Wi-Fi",
        "wired" => pick("Sieć przewodowa", "Wired network"),
        _ => pick("Brak internetu", "No internet"),
    };
    let sound = match status.volume {
        None => pick("Brak urządzenia audio", "No audio device").to_owned(),
        Some(_) if status.muted => pick("Dźwięk wyciszony", "Sound muted").to_owned(),
        Some(level) => say!("Głośność {}%", "Volume {}%", level),
    };
    let battery = status.battery.map(|level| say!("Bateria {}%", "Battery {}%", level) + if status.charging { pick(", ładuje się", ", charging") } else { "" });
    [Some(pick("Centrum sterowania", "Control center").to_owned()), Some(network.to_owned()), Some(sound), battery].into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/* ---- zegar ---- */

fn clock_size(rail: &Rail) -> f32 {
    if rail.island { 14.0 } else if rail.low { 13.0 } else { 15.0 }
}

pub fn clock_wide(cx: &Cx, rail: &Rail, time: &str, date: &str) -> f32 {
    let size = clock_size(rail);
    // Rozstrzelenie o setną część wielkości liter dochodzi po każdym znaku.
    let time = wide(cx, time, size, 600, true) + time.chars().count() as f32 * size * 0.01;
    (18.0 + time + if rail.island { 0.0 } else { 8.0 + wide(cx, date, 13.0, 400, true) }).ceil()
}

pub fn clock(cx: &mut Cx, rail: &Rail, time: &str, date: &str, about: &str) -> Node<Msg> {
    let id = Id::from("clock");
    let width = clock_wide(cx, rail, time, date);
    let mut inside = row([text(time).font(clock_size(rail), 600).spacing(0.01).tabular().id("time").shrink(0.0)]).gap(8.0);
    if !rail.island {
        inside = inside.kid(text(date).tabular().ink(theme::now().muted).shrink(0.0));
    }
    let node = button(cx, rail, id, width, vec![inside], false, about);
    node.role(Role::Button, pick("Kalendarz", "Calendar")).value(time).click(Msg::Popup("calendar", id))
}
