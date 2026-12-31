//! Tablica w dziale Wygląd: elementy paska w trzech częściach i te schowane. Przeciąga się je albo wybiera i ustawia przyciskami.
//! Sama niczego nie pamięta: co gdzie stoi, wynika ze stylu i z przełączników, a każda zmiana idzie przez `Desk`.

use super::{
    bits::{self, extra, output, slider, span, Tone},
    desk::{self, Desk, Peek, OPTIONAL, SWITCHED},
    plan::{self, edges, PICTURE},
    style::AREAS,
};
use crate::{keys, theme};
use canvas::{
    color::black,
    curve::{over, EASE, PLAIN},
    geom::{pt, rect, Edges, Mat, Point, Rect},
    node::{blank, column, icon, row, stack, text, Cursor, Drag, Id, Node, Pack, Ring, Role},
    stage::{Cx, Key},
    text::Type,
};
use crate::look::Piece;
use words::pick;

const HIDDEN: usize = AREAS;
/// Kawałki tablicy: odstęp od brzegu, między częściami i między elementami, wysokość elementu.
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const NEAR: f32 = 5.0;
const TALL: f32 = 32.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Press(Piece),
    Pull(Piece, Drag),
    Spot(usize),
    Step(i32),
    Width(Option<f64>),
    Fit,
    Bare,
    Away,
}

struct Held {
    piece: Piece,
    by: (f32, f32),
    from: Rect,
    moved: bool,
    start: usize,
    home: (usize, Option<Piece>),
    at: (usize, Option<Piece>),
    /// Co stało na tablicy, gdy ktoś go złapał.
    seen: Lanes,
}

type Lanes = [Vec<Piece>; AREAS + 1];

#[derive(Default)]
pub struct Board {
    chosen: Option<Piece>,
    /// Ostatnio rządziła klawiatura, więc podpowiedź mówi o klawiszach.
    keyed: bool,
    held: Option<Held>,
    /// Gdzie co stoi, gdy skończą się ruchy; liczy się to od rogu tablicy.
    spots: Vec<(Piece, Rect)>,
    columns: [Rect; AREAS],
    tray: f32,
}

fn chip(piece: Piece) -> Id {
    Id::from("element tablicy").of(piece as usize)
}
const BOARD: &str = "tablica";
const WIDTH: &str = "szerokość elementu na tablicy";
fn spot(area: usize) -> Id {
    Id::from("część elementu").of(area)
}

/// Element, który da się schować.
fn hides(piece: Piece) -> bool {
    SWITCHED.contains(&piece) || OPTIONAL.contains(&piece)
}
fn area_name(area: usize) -> &'static str {
    [pick("Z lewej", "Left"), pick("Na środku", "Middle"), pick("Z prawej", "Right")][area]
}

/// To, co stoi w każdej części, i na końcu schowane.
fn see(desk: &Desk) -> Lanes {
    let away = desk.hidden();
    let seen = |area: usize| desk.style().bar.area(area).iter().copied().filter(|piece| !away.contains(piece) && !desk.gone().contains(piece)).collect();
    [seen(0), seen(1), seen(2), away]
}
fn area_of(lanes: &Lanes, piece: Piece) -> Option<usize> {
    lanes.iter().position(|lane| lane.contains(&piece))
}

/* ---- zmiany ---- */

fn put(desk: &mut Desk, piece: Piece, area: usize, next: Option<Piece>, cx: &mut Cx) {
    desk.change(desk.style().put(piece, area, next), cx);
    if let Some(part) = super::parts::Part::of(piece).filter(|_| !desk.stands(piece)) {
        desk.flip(part, true);
    }
}
fn hide(desk: &mut Desk, piece: Piece, cx: &mut Cx) {
    if OPTIONAL.contains(&piece) {
        desk.change(desk.style().without(piece), cx);
    } else if let Some(part) = super::parts::Part::of(piece) {
        desk.flip(part, false);
    }
}
/// Wraca tam, gdzie stał, a taki, którego styl nie stawia, tam, gdzie stawiają go wbudowane style.
fn show(desk: &mut Desk, piece: Piece, cx: &mut Cx) {
    let style = desk.style();
    let next = match piece {
        Piece::Title => style.put(piece, 0, style.bar.left.iter().copied().find(|other| *other != Piece::Start)),
        Piece::Desktop => style.put(piece, 2, None),
        _ => {
            if let Some(part) = super::parts::Part::of(piece) {
                desk.flip(part, true);
            }
            return;
        }
    };
    desk.change(next, cx);
}
/// Te same miejsca, po których chodzą strzałki, bez schowanych.
fn step(desk: &mut Desk, piece: Piece, way: i32, cx: &mut Cx) {
    let unseen: Vec<_> = desk.gone().iter().copied().chain(desk.hidden()).collect();
    desk.step(piece, way, &unseen, cx);
}

/// Ustawia elementy w wierszach, zebrane po tej stronie, po której stoją na pasku. Zwraca też wysokość.
fn flow(wide: &[f32], room: f32, side: f32) -> (Vec<Point>, f32) {
    let (mut at, mut y, mut from) = (Vec::with_capacity(wide.len()), 0.0, 0);
    while from < wide.len() {
        let (mut to, mut long) = (from, 0.0);
        while to < wide.len() && (to == from || long + NEAR + wide[to].min(room) <= room) {
            long += wide[to].min(room) + if to == from { 0.0 } else { NEAR };
            to += 1;
        }
        let mut x = ((room - long) * side).max(0.0);
        for one in &wide[from..to] {
            at.push(pt(x, y));
            x += one.min(room) + NEAR;
        }
        (from, y) = (to, y + TALL + NEAR);
    }
    (at, (y - NEAR).max(0.0))
}

impl Board {
    /// Ktoś właśnie coś przeciąga.
    pub fn busy(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.moved)
    }
    /// Odkłada trzymany element na miejsce.
    pub fn cancel(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.finish(false, desk, cx);
    }
    pub fn stop(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.finish(false, desk, cx);
        (self.chosen, self.keyed, desk.picked) = (None, false, None);
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        match message {
            Msg::Press(piece) => self.chosen = Some(piece).filter(|piece| self.chosen != Some(*piece)),
            Msg::Pull(piece, drag) => self.pull(piece, drag, desk, cx),
            _ => self.tune(message, desk, cx),
        }
        desk.picked = self.chosen;
    }

    fn tune(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        let Some(piece) = self.chosen else { return };
        let lanes = see(desk);
        let area = area_of(&lanes, piece);
        match message {
            Msg::Spot(to) if area != Some(to) => put(desk, piece, to, if to == 2 { lanes[2].first().copied() } else { None }, cx),
            Msg::Step(way) => step(desk, piece, way, cx),
            Msg::Width(Some(width)) => desk.change(desk.style().sized(piece, Some(plan::fitting(piece, width))), cx),
            Msg::Fit => desk.change(desk.style().sized(piece, None), cx),
            Msg::Bare => desk.change(desk.style().sized(piece, Some(PICTURE)), cx),
            Msg::Away if area == Some(HIDDEN) => show(desk, piece, cx),
            Msg::Away => hide(desk, piece, cx),
            _ => {}
        }
    }

    fn pull(&mut self, piece: Piece, drag: Drag, desk: &mut Desk, cx: &mut Cx) {
        match drag {
            Drag::Down { .. } if self.held.is_none() => {
                self.keyed = false;
                let lanes = see(desk);
                let (Some(start), Some((_, from))) = (area_of(&lanes, piece), self.spots.iter().find(|(one, _)| *one == piece).copied()) else { return };
                let next = lanes[start].iter().skip_while(|one| **one != piece).nth(1).copied();
                self.held = Some(Held { piece, by: (0.0, 0.0), from, moved: false, start, home: (start, next), at: (start, next), seen: lanes });
            }
            Drag::Move { dx, dy, .. } => {
                let (Some(p), Some(board)) = (cx.pointer, cx.place(BOARD)) else { return };
                let Some(held) = self.held.as_mut().filter(|held| held.piece == piece) else { return };
                if !held.moved && dx.hypot(dy) < 4.0 {
                    return;
                }
                (held.moved, held.by) = (true, (dx, dy));
                let at = self.aim(pt(p.x - board.x, p.y - board.y));
                let held = self.held.as_mut().expect("ktoś go trzyma");
                if at != held.at {
                    held.at = at;
                    let shown = at.0 != HIDDEN;
                    let style = if shown { desk.style().put(piece, at.0, at.1) } else if OPTIONAL.contains(&piece) { desk.style().without(piece) } else { desk.style().clone() };
                    desk.peek = Some(Peek { piece, shown, style });
                }
            }
            Drag::Up { .. } => self.finish(true, desk, cx),
            Drag::Lost => self.finish(false, desk, cx),
            _ => {}
        }
    }

    /// Część wybiera miejsce kursora, a kolejność najbliższa szczelina. Liczy się układ bez trwających ruchów, więc nic nie miga.
    fn aim(&self, p: Point) -> (usize, Option<Piece>) {
        let held = self.held.as_ref().expect("ktoś go trzyma");
        if p.y >= self.tray - 5.0 {
            return if !hides(held.piece) || held.start == HIDDEN { held.home } else { (HIDDEN, None) };
        }
        let area = self.columns.iter().position(|column| p.x < column.right() + 4.0).unwrap_or(AREAS - 1);
        let next = self.lanes(&held.seen)[area].iter().copied().filter(|one| *one != held.piece).find(|one| {
            self.spots.iter().any(|(piece, r)| piece == one && (p.y < r.y || p.y <= r.bottom() + 5.0 && p.x < r.x + r.w / 2.0))
        });
        (area, next)
    }

    /// Puszcza element. Bez `keep` wszystko wraca na miejsce i nic nie idzie do programu.
    fn finish(&mut self, keep: bool, desk: &mut Desk, cx: &mut Cx) {
        let Some(held) = self.held.take() else { return };
        desk.peek = None;
        if !held.moved || !keep || held.at == held.home {
            return;
        }
        match held.at.0 {
            HIDDEN => hide(desk, held.piece, cx),
            area => put(desk, held.piece, area, held.at.1, cx),
        }
    }

    /// Klawisze na elemencie i Tab, który przechodzi od wybranego prosto do jego ustawień.
    pub fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        if mods.ctrl || mods.alt || self.held.is_some() {
            return false;
        }
        if let (keys::TAB, Some(chosen)) = (*code, self.chosen) {
            let (from, to) = if mods.shift { (spot(0), chip(chosen)) } else { (chip(chosen), spot(0)) };
            if cx.focused(from) {
                cx.focus(to);
                return true;
            }
            return false;
        }
        if let (true, Some(piece)) = (cx.focused(WIDTH), self.chosen) {
            let (low, high) = edges(piece).unwrap_or_default();
            let Some(width) = span(low, high, 1.0).key(*code, desk.width(piece)) else { return false };
            self.update(Msg::Width(Some(width)), desk, cx);
            return true;
        }
        let Some(piece) = self.spots.iter().map(|spot| spot.0).find(|piece| cx.focused(chip(*piece))) else { return false };
        let hidden = desk.hidden().contains(&piece);
        let way = if *code == keys::LEFT { -1 } else { 1 };
        match *code {
            keys::LEFT | keys::RIGHT if !hidden && mods.shift => _ = desk.stretch(piece, way, cx),
            keys::LEFT | keys::RIGHT if !hidden => step(desk, piece, way, cx),
            // Asystent wyłącza się wtedy cały, więc chowa go tylko przycisk, który to mówi.
            keys::DELETE if hides(piece) && !hidden && piece != Piece::Assistant => hide(desk, piece, cx),
            _ => return false,
        }
        true
    }

    /// Co stoi gdzie, razem z miejscem, w którym stanie trzymany.
    fn lanes(&self, now: &Lanes) -> Lanes {
        let mut lanes = now.clone();
        if let Some(held) = self.held.as_ref().filter(|held| held.moved) {
            lanes.iter_mut().for_each(|lane| lane.retain(|one| *one != held.piece));
            let lane = &mut lanes[held.at.0];
            let at = held.at.1.and_then(|next| lane.iter().position(|one| *one == next)).unwrap_or(lane.len());
            lane.insert(at, held.piece);
        }
        lanes
    }

    pub fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let now = see(desk);
        if self.held.as_ref().is_some_and(|held| held.moved && held.seen != now) {
            self.finish(false, desk, cx); // ktoś inny przestawił pasek w trakcie przeciągania
        }
        if self.chosen.is_some_and(|piece| area_of(&now, piece).is_none()) {
            self.chosen = None;
        }
        desk.picked = self.chosen;
        self.keyed |= self.spots.iter().any(|(piece, _)| cx.ringed(chip(*piece)));
        let theme = theme::now();
        let lanes = self.lanes(&now);
        let moving = self.busy();
        let aim = self.held.as_ref().filter(|held| held.moved).map(|held| held.at.0);

        // Układ liczy się tu, a nie w silniku, bo przeciąganie musi znać miejsca bez trwających ruchów.
        let inner = room - 2.0 * PAD;
        let wide = (inner - 2.0 * GAP) / 3.0;
        let look = Type { size: 12.5, ..Type::default() };
        let width = |cx: &Cx, piece: Piece| (8.0 + 17.0 + 6.0 + cx.words().width(desk::name(piece), look) + 11.0).ceil();
        let lane = wide - 16.0;
        let placed: Vec<_> = (0..AREAS).map(|area| flow(&lanes[area].iter().map(|piece| width(cx, *piece)).collect::<Vec<_>>(), lane, area as f32 / 2.0)).collect();
        const HEAD: f32 = 22.0;
        let tall = placed.iter().map(|(_, high)| high + HEAD + 16.0).fold(118.0, f32::max);
        let about = if moving && self.held.as_ref().is_some_and(|held| held.piece == Piece::Assistant) { pick("Schowane. Asystent też się wyłączy.", "Hidden. The assistant will turn off too.") } else { pick("Schowane", "Hidden") };
        let label = cx.words().width(about, Type { size: 12.0, weight: 600, ..Type::default() }).ceil();
        let (tray, side) = (PAD + tall + GAP, PAD + 12.0 + label + 10.0);
        let (low, deep) = flow(&lanes[HIDDEN].iter().map(|piece| width(cx, *piece)).collect::<Vec<_>>(), room - side - PAD - 12.0, 0.0);
        let deep = (deep + 12.0).max(44.0);

        self.spots.clear();
        for (area, (at, _)) in placed.iter().enumerate() {
            let x = PAD + area as f32 * (wide + GAP);
            self.columns[area] = rect(x, PAD, wide, tall);
            self.spots.extend(lanes[area].iter().zip(at).map(|(piece, p)| (*piece, rect(x + 8.0 + p.x, PAD + 8.0 + HEAD + p.y, width(cx, *piece).min(lane), TALL))));
        }
        self.tray = tray;
        self.spots.extend(lanes[HIDDEN].iter().zip(&low).map(|(piece, p)| (*piece, rect(side + p.x, tray + 6.0 + p.y, width(cx, *piece), TALL))));

        let mut all = Vec::new();
        for (area, lane) in lanes.iter().enumerate() {
            let aimed = aim == Some(area);
            let id = Id::from("część tablicy").of(area);
            let fill = cx.tint(id, if aimed { theme.accent.fade(0.2) } else { theme.raised }, over(150.0, PLAIN));
            let ink = if aimed { theme.text } else { theme.muted };
            let small = |words: &str| text(words).font(12.0, 600).ink(ink);
            let nothing = |words: &str| text(words).font(12.0, 400).ink(theme.muted).lines(0);
            all.push(if area == HIDDEN {
                let firm = moving && self.held.as_ref().is_some_and(|held| !hides(held.piece));
                let faint = cx.on("tacka zamknięta", firm, over(150.0, PLAIN));
                row([small(about)]).when(lane.is_empty(), |node| node.kid(nothing(pick("Nic. Przeciągnij tu to, czego nie chcesz na pasku.", "Nothing. Drag here what you do not want on the bar.")).flex().text_align(canvas::text::Align::Center)))
                    .gap(10.0).pad(Edges::css(0.0, 12.0, 0.0, 12.0)).at(PAD, tray).size(inner, deep).round(14.0).fill(fill).opacity(1.0 - 0.6 * faint).role(Role::None, pick("Schowane", "Hidden"))
            } else {
                let r = self.columns[area];
                let head = row([small(area_name(area))]).pack([Pack::Start, Pack::Center, Pack::End][area]).pad(Edges::css(0.0, 4.0, 0.0, 4.0)).h(16.0);
                column([head]).when(lane.is_empty(), |node| node.kid(stack([nothing(pick("Upuść tutaj", "Drop here"))]).grow(1.0).pad(Edges::css(0.0, 0.0, 14.0, 0.0)))).pad(Edges::all(8.0)).at(r.x, r.y).size(r.w, r.h).round(14.0).fill(fill).role(Role::None, area_name(area))
            });
        }
        let spots = self.spots.clone();
        for (piece, r) in &spots {
            all.push(self.chip(cx, *piece, *r, area_of(&lanes, *piece) == Some(HIDDEN)));
        }
        let ghost = self.held.as_ref().filter(|held| held.moved).map(|held| {
            let r = held.from.shift(held.by.0, held.by.1);
            face(held.piece, desk::name(held.piece), false, 0.0).at(r.x, r.y).size(width(cx, held.piece), TALL).round(11.0).fill(theme.solid).ink(theme.text).shadow(0.0, 10.0, 24.0, black(0.38))
                .kid(blank().round(12.5).edge(1.5, theme.accent).place(canvas::node::Place { l: Some(-1.5), t: Some(-1.5), r: Some(-1.5), b: Some(-1.5) })).mat(Mat::scale(1.05, 1.05)).off().layer().id("element w ręce")
        });
        let table = stack(all).kids(ghost).id(BOARD).size(room, tray + deep);
        column([table, self.settings(cx, desk, &now, inner)]).pad(Edges::css(0.0, 0.0, PAD, 0.0))
    }

    fn chip(&self, cx: &mut Cx, piece: Piece, r: Rect, hidden: bool) -> Node<Msg> {
        let (id, theme) = (chip(piece), theme::now());
        let slot = self.held.as_ref().is_some_and(|held| held.moved && held.piece == piece);
        let picked = self.chosen == Some(piece) && !slot;
        let [x, y, ..] = cx.pose(id.of("miejsce"), [r.x, r.y, 0.0, 0.0], over(220.0, EASE));
        let hot = cx.hovered(id) && !self.busy();
        let fill = cx.tint(id.of("tło"), if slot { theme.accent.fade(0.2) } else if picked { theme.accent.fade(0.26) } else if hot { theme.edge } else { theme.raised }, over(150.0, PLAIN));
        let far = cx.on(id.of("znak"), hot, canvas::curve::SPRING);
        face(piece, desk::name(piece), slot, far).id(id).at(x, y).size(r.w, r.h).round(11.0).fill(fill).ink(if hidden { theme.muted } else { theme.text }).when(picked, |node| node.edge(1.5, theme.accent))
            .drag(move |drag| Msg::Pull(piece, drag)).click(Msg::Press(piece)).cursor(if self.busy() { Cursor::Move } else { Cursor::Hand }).ring(Ring::Usual).role(Role::Item(picked), desk::name(piece)).layer()
    }

    /// Ustawienia wybranego, a gdy nic nie jest wybrane, podpowiedź.
    fn settings(&self, cx: &mut Cx, desk: &Desk, lanes: &Lanes, room: f32) -> Node<Msg> {
        let place = Edges::css(10.0, PAD + 2.0, 0.0, PAD + 2.0);
        let Some((piece, area)) = self.chosen.and_then(|piece| Some((piece, area_of(lanes, piece)?))) else {
            let words = if self.keyed {
                pick("Strzałki przesuwają element, z Shiftem zmieniają szerokość, a Delete go chowa.", "Arrow keys move a piece, Shift changes its width and Delete hides it.")
            } else {
                pick("Przeciągnij element w inne miejsce albo kliknij, żeby go ustawić.", "Drag a piece to another place, or click it to set it up.")
            };
            let more = if desk.style().bar.island { pick(" Boki pigułki wysuwają się pod kursorem, a w spoczynku widać sam środek.", " The sides of the pill slide out under the pointer, and at rest only the middle shows.") } else { "" };
            return row([text(format!("{words}{more}")).font(12.0, 400).ink(theme::now().muted).lines(0).flex()]).pad(Edges::css(0.0, 4.0, 0.0, 4.0)).min_h(32.0).margin(place);
        };
        let hidden = area == HIDDEN;
        let mut all = vec![places(cx, area)];
        if !hidden {
            let arrow = |cx: &mut Cx, at: usize, svg: &str, name: &str, way: i32, end: bool| {
                let node = extra(cx, Id::from("krok elementu").of(at), svg, name, 28.0, Msg::Step(way));
                if end { node.opacity(0.35).off() } else { node }
            };
            all.push(row([
                arrow(cx, 0, r#"<path d="M12 5.500 7.500 10l4.500 4.500"/>"#, pick("Wcześniej", "Earlier"), -1, lanes[area].first() == Some(&piece)),
                arrow(cx, 1, r#"<path d="M8 5.500l4.500 4.500L8 14.500"/>"#, pick("Później", "Later"), 1, lanes[area].last() == Some(&piece)),
            ]).gap(2.0));
        }
        if let Some((low, high)) = edges(piece).filter(|_| !hidden) {
            let (value, auto) = (desk.width(piece), desk.style().widths.get(piece).is_none());
            let said = format!("{value} px");
            let tone = |yes: bool| if yes { Tone::Picked } else { Tone::Quiet };
            let mut wide = vec![
                slider(cx, WIDTH, pick("Szerokość", "Width"), 120.0, span(low, high, 1.0), value, &said, Msg::Width),
                output(said.clone(), 46.0).margin(Edges::css(0.0, 4.0, 0.0, 0.0)),
                bits::button(cx, "dopasuj element", pick("Dopasuj", "Fit"), tone(auto), Some(Msg::Fit)).h(28.0),
            ];
            if piece != Piece::Weather {
                wide.push(bits::button(cx, "sam obrazek", pick("Sam obrazek", "Picture only"), tone(!auto && value == PICTURE), Some(Msg::Bare)).h(28.0));
            }
            all.push(row(wide).gap(6.0));
        }
        // Asystenta nie da się tylko schować: jego przełącznik wyłącza go całego.
        let verb = match (piece == Piece::Assistant, hidden) {
            (true, true) => pick("Włącz", "Turn on"),
            (true, false) => pick("Wyłącz", "Turn off"),
            (false, true) => pick("Pokaż", "Show"),
            (false, false) => pick("Schowaj", "Hide"),
        };
        let away = hides(piece).then(|| bits::button(cx, "schowaj element", verb, Tone::Quiet, Some(Msg::Away)).h(28.0));
        row([row(all).wrap().gap(14.0).w(room - 4.0 - if away.is_some() { 100.0 } else { 0.0 }), canvas::node::spring()]).kids(away).min_h(32.0).margin(place).role(Role::None, desk::name(piece))
    }
}

fn places(cx: &mut Cx, now: usize) -> Node<Msg> {
    let theme = theme::now();
    let all = (0..AREAS).map(|area| {
        let tone = if now == area { Tone::Picked } else { Tone::Quiet };
        let node = bits::button(cx, spot(area), area_name(area), tone, Some(Msg::Spot(area))).role(Role::Item(now == area), area_name(area));
        if bits::mac() { node.h(24.0).round(12.0).when(tone == Tone::Quiet, |node| node.fill(theme.raised.alpha(0.0))) } else { node.h(28.0) }
    }).collect::<Vec<_>>();
    let node = row(all).role(Role::None, pick("Część paska", "Part of the bar"));
    if bits::mac() { node.gap(2.0).pad(Edges::all(2.0)).round(14.0).fill(theme.raised) } else { node.gap(5.0) }
}

/// Znak i nazwa. W śladzie po trzymanym nie widać ani jednego, ani drugiego.
fn face(piece: Piece, name: &str, empty: bool, far: f32) -> Node<Msg> {
    let shown = if empty { 0.0 } else { 1.0 };
    row([icon(desk::sign(piece), 17.0).stroke(1.5).mat(Mat::scale(1.0 + 0.16 * far, 1.0 + 0.16 * far).then(&Mat::turn(-5.0 * far))).opacity(shown), text(name).font(12.5, 400).flex().opacity(shown)]).gap(6.0).pad(Edges::css(0.0, 11.0, 0.0, 8.0))
}
