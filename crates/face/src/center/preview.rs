//! Podgląd pulpitu nad działami: tapeta, pasek, półka i to, co się na nich otwiera, narysowane według stylu. Kliknięcie włącza i wyłącza,
//! przeciągnięcie przestawia, a brzeg widgetu zmienia jego szerokość. Wszystkie miary są w skali 1, a na ekranie mnoży je `z`.

mod bar;
mod pops;
mod shelf;

use super::{
    desk::{self, Desk},
    parts::Part,
    plan::{self, edges, plan, Plan, Rules, Spot, ROOM, TALL},
    style::{Style, AREAS},
};
use crate::{
    album::{self, Key},
    dock::{Group, Pin},
    life::{sky_of, Life},
    limits::Maker,
    look::{Edge, Glass, Piece},
    music::Track,
    sky::{self, Weather},
    theme::{self, Theme},
    time::Local,
};
use canvas::{
    color::{white, Color},
    curve::{over, EASE, PLAIN},
    geom::{pt, rect, Edges, Point, Rect, Size},
    gfx::{pen, Cmd, Picture, Shape},
    node::{blank, draw, row, stack, text, Drag, Id, Node, Place},
    stage::Cx,
    text::Type,
    wall,
};
use std::collections::HashMap;
use words::pick;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Kursor wszedł na element paska i z niego zszedł.
    Enter(Piece),
    Leave(Piece),
    Press(Piece),
    /// Ruch ręki: za cały element (`0`) albo za lewy (`-1`) i prawy brzeg (`1`).
    Pull(Piece, i8, Drag),
    /// Dwuklik na brzegu: szerokość znowu się dopasowuje.
    Fit(Piece),
    /// Półka: kursor wszedł, zszedł, kliknięcie.
    Over,
    Out,
    Shelf,
    Nothing,
}

const STAGE: &str = "podgląd";

/// Element w ręce.
struct Held {
    piece: Piece,
    side: i8,
    /// Gdzie na podglądzie był wciśnięty.
    from: Point,
    start: Spot,
    moved: bool,
    most: [f32; AREAS],
    core: f32,
    borders: [f32; 2],
    /// Dla każdego miejsca środek elementu, gdyby tam stał.
    spots: Vec<(usize, Style, f32)>,
    over: usize,
    next: Style,
    /// Szerokość, od której zaczął się ruch brzegu.
    width: f64,
    at: (f32, f32),
    /// W trakcie przyszedł inny styl, więc puszczenie niczego nie zmieni.
    outrun: bool,
}

/// Ten sam obrazek bez kolorów.
fn grey(picture: &Picture) -> Picture {
    let mut data = picture.data.to_vec();
    for p in data.chunks_mut(4) {
        let one = (0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32).round() as u8;
        p[..3].fill(one);
    }
    Picture::new(picture.w, picture.h, data)
}

/// Wymiary tej klatki, w skali 1.
#[derive(Clone, Copy)]
struct Geo {
    z: f32,
    room: f32,
    tall: f32,
    /// Góra i wysokość paska.
    top: f32,
    h: f32,
    /// Odstęp półki od dołu.
    low: f32,
    icon: f32,
    /// Zaokrąglenie wysp.
    round: f32,
    up: bool,
    islands: bool,
    island: bool,
}

impl Geo {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        rect(x * self.z, y * self.z, w * self.z, h * self.z)
    }
}

pub struct Preview {
    wall: Option<Picture>,
    /// Ta sama tapeta rozmyta, pod szkło.
    soft: Option<Picture>,
    /// Szare ikony na wyłączonej półce; zwykłe są we wspólnym albumie.
    grey: HashMap<String, Picture>,
    weather: Option<Weather>,
    /// Tytuł i okładka, która leży we wspólnym albumie.
    track: Option<(String, Option<String>)>,
    repo: Option<String>,
    /// Które zegary obciążenia widać.
    gauges: [bool; 3],
    /// Każde konto ma na pasku osobne pole.
    apart: bool,
    items: Vec<Pin>,
    groups: Vec<Group>,
    full: bool,
    time: String,
    life: Life,
    bin: crate::dock::trash::Art,
    held: Option<Held>,
    pointed: Option<Piece>,
    layout: Plan,
    /// Szerokość przy zmienianym elemencie i kiedy zniknie sama.
    size: Option<(Piece, Option<f64>, f64)>,
    room: f32,
    tall: f32,
    z: f32,
}

impl Default for Preview {
    fn default() -> Self {
        let mut life = Life::new(true);
        life.play(true); // na podglądzie Fala płynie także w ciszy, żeby było widać, co się wybiera
        Preview {
            wall: None, soft: None, grey: HashMap::new(), weather: None, track: None, repo: None, gauges: [true; 3], apart: false, items: Vec::new(), groups: Vec::new(), full: false, time: String::new(), life,
            bin: Default::default(), held: None, pointed: None, layout: Plan::default(), size: None, room: ROOM, tall: TALL, z: 1.0,
        }
    }
}

/// Wysokość podglądu w oknie o takiej wysokości i skala, w jakiej się rysuje.
pub fn fit(wide: f32, window: f32) -> (f32, f32) {
    let z = (wide / ROOM).clamp(0.6, 1.5);
    (z, (window * 0.3 / z).clamp(TALL, 250.0).round())
}

impl Preview {
    /* ---- to, co mówi program ---- */

    pub fn backdrop(&mut self, wall: Option<Picture>) {
        // Tyle samo, co `backdrop-filter: blur(9px) saturate(1.3)` na podglądzie szerokim na 844.
        self.soft = wall.as_ref().map(|wall| wall::soft(wall, Size { w: wall.w as f32, h: wall.h as f32 }, false, (9.0 * 480.0 / ROOM, 1.3, 1.0)));
        self.wall = wall;
    }
    pub fn weather(&mut self, weather: Option<Weather>) {
        self.weather = weather;
    }
    pub fn music(&mut self, track: Option<&Track>) {
        self.track = track.map(|track| (track.title.clone(), track.cover.clone()));
    }
    pub fn repo(&mut self, repo: Option<String>) {
        self.repo = repo;
    }
    pub fn gauges(&mut self, gauges: [bool; 3]) {
        self.gauges = gauges;
    }
    pub fn apart(&mut self, apart: bool) {
        self.apart = apart;
    }
    pub fn items(&mut self, items: Vec<Pin>) {
        self.items = items;
    }
    pub fn groups(&mut self, groups: Vec<Group>) {
        self.groups = groups;
    }
    pub fn bin(&mut self, full: bool) {
        self.full = full;
    }
    pub fn clock(&mut self, now: Local) {
        self.time = now.clock();
    }
    /// Nikt nie patrzy, więc obrazków nie trzeba trzymać. Wrócą po `Act::Ask`.
    pub fn forget(&mut self) {
        (self.wall, self.soft) = (None, None);
        self.grey.clear();
    }

    /* ---- układanie ---- */

    fn rules<'a>(&self, desk: &'a Desk, off: &'a [Piece]) -> Rules<'a> {
        let usual = Rules::default();
        let (most, core) = self.held.as_ref().map_or((usual.most, usual.core), |held| (held.most, held.core));
        Rules { room: self.room, gone: desk.gone(), off, auto: desk.auto, most, core }
    }

    /// Miejsce kursora na podglądzie, w skali 1.
    fn hand(&self, cx: &Cx) -> Option<Point> {
        let (p, r) = (cx.pointer?, cx.place(STAGE)?);
        Some(pt((p.x - r.x) / self.z, (p.y - r.y) / self.z))
    }

    /// Ktoś przeciąga element albo jego brzeg.
    pub fn busy(&self) -> bool {
        self.held.is_some()
    }
    /// Styl zmienił ktoś inny.
    pub fn outrun(&mut self) {
        if let Some(held) = &mut self.held {
            held.outrun = true;
        }
    }
    /// Odkłada trzymany element na miejsce.
    pub fn cancel(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.settle(false, desk, cx);
    }
    /// Kursor i ręka nic już tu nie robią, bo pokazuje się inny dział.
    pub fn stop(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.settle(false, desk, cx);
        self.pointed = None;
        desk.steady = None;
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        match message {
            Msg::Enter(piece) => {
                self.pointed = Some(piece);
                if desk.stands(piece) {
                    desk.steady = Some(piece);
                }
                desk.hot = Part::of(piece).or(desk.hot);
            }
            Msg::Leave(piece) => {
                if self.pointed == Some(piece) {
                    (self.pointed, desk.steady) = (None, None);
                }
                if desk.hot.is_some() && desk.hot == Part::of(piece) {
                    desk.hot = (piece == Piece::Apps && desk.docked() && cx.hovered(shelf::ID)).then_some(Part::Shelf);
                }
            }
            Msg::Press(piece) => {
                if let Some(part) = Part::of(piece) {
                    desk.toggle(part);
                }
            }
            Msg::Pull(piece, side, drag) => self.pull(piece, side, drag, desk, cx),
            Msg::Fit(piece) => {
                desk.talk.change_now(desk.style().sized(piece, None), cx);
                self.measure(piece, None, cx);
            }
            Msg::Over => desk.hot = Some(Part::Shelf),
            Msg::Out => desk.hot = desk.hot.filter(|hot| *hot != Part::Shelf),
            Msg::Shelf => desk.toggle(Part::Shelf),
            Msg::Nothing => {}
        }
    }

    /// Pokazuje szerokość przy elemencie; zniknie sama.
    fn measure(&mut self, piece: Piece, width: Option<f64>, cx: &Cx) {
        self.size = Some((piece, width, cx.now + 1100.0));
    }

    fn pull(&mut self, piece: Piece, side: i8, drag: Drag, desk: &mut Desk, cx: &mut Cx) {
        match drag {
            Drag::Down { .. } => {
                let (Some(from), Some(start), None) = (self.hand(cx), self.layout.get(piece), &self.held) else { return };
                desk.talk.hold();
                self.held = Some(Held {
                    piece, side, from, start, moved: false, most: self.layout.k, core: 0.0, borders: [0.0; 2], spots: Vec::new(), over: start.area, next: desk.style().clone(), width: desk.width(piece), at: (start.x, 0.0), outrun: false,
                });
            }
            Drag::Move { .. } => {
                let Some(p) = self.hand(cx) else { return };
                let Some(held) = self.held.as_ref().filter(|held| held.piece == piece && held.side == side) else { return };
                let by = (p.x - held.from.x, p.y - held.from.y);
                if !held.moved {
                    if by.0.hypot(by.1) < if side == 0 { 4.0 } else { 2.0 } {
                        return;
                    }
                    self.lift(desk);
                }
                if side == 0 { self.carry(by, p.x, desk) } else { self.stretch(by.0, desk) }
            }
            Drag::Up { .. } => self.settle(true, desk, cx),
            Drag::Lost => self.settle(false, desk, cx),
        }
    }

    fn lift(&mut self, desk: &Desk) {
        let held = self.held.as_mut().expect("ktoś go trzyma");
        held.moved = true;
        if held.side != 0 {
            return;
        }
        // Nawet pusty środek dostaje na ten czas trochę miejsca, a boki się przed nim rozsuwają, tak jak na pasku.
        held.core = plan::CORE;
        let (piece, off) = (held.piece, desk.off());
        let rules = self.rules(desk, &off);
        let borders = plan(&desk.style().without(piece), rules).core;
        let spots = plan::places(desk.style(), piece, desk.gone()).into_iter().filter_map(|(area, next)| {
            let spot = plan(&next, rules).get(piece)?;
            Some((area, next, spot.x + spot.w / 2.0))
        }).collect();
        let held = self.held.as_mut().expect("ktoś go trzyma");
        (held.borders, held.spots) = (borders, spots);
    }

    /// Wygrywa najbliższe miejsce w części pod kursorem, więc nic nie miga na granicy.
    fn carry(&mut self, (dx, dy): (f32, f32), pointer: f32, desk: &Desk) {
        let (room, geo) = (self.room, self.geo(desk));
        let Some(held) = &mut self.held else { return };
        held.over = held.borders.iter().filter(|border| pointer >= **border).count();
        let x = (held.start.x + dx).min(room - held.start.w - 4.0).max(4.0);
        held.at = (x, dy.min(geo.tall - geo.h - geo.top - 4.0).max(4.0 - geo.top));
        let (middle, over) = (x + held.start.w / 2.0, held.over);
        if let Some((_, next, _)) = held.spots.iter().filter(|(area, ..)| *area == over).min_by(|a, b| (a.2 - middle).abs().total_cmp(&(b.2 - middle).abs())) {
            held.next = next.clone();
        }
    }

    fn stretch(&mut self, dx: f32, desk: &Desk) {
        let Some(held) = &mut self.held else { return };
        let k = held.most[held.start.area].max(0.05);
        let width = plan::fitting(held.piece, held.width + (held.side as f32 * dx / k) as f64);
        held.next = desk.style().sized(held.piece, Some(width));
        self.size = Some((held.piece, Some(width), f64::INFINITY));
    }

    /// Puszcza element. Po rezygnacji nic nie idzie do programu, a po zmianie stylu z zewnątrz też nie, bo cofnęłoby ją.
    fn settle(&mut self, keep: bool, desk: &mut Desk, cx: &mut Cx) {
        let Some(held) = self.held.take() else { return };
        if held.side != 0 {
            self.size = None;
        }
        let new = keep && held.moved && !held.outrun && held.next != *desk.style();
        desk.talk.release(!new);
        if new {
            desk.talk.change_now(held.next, cx);
        }
    }

    /// Strzałki przesuwają element, który ma klawiaturę, a z Shiftem zmieniają jego szerokość.
    pub fn key(&mut self, code: u16, shift: bool, desk: &mut Desk, cx: &mut Cx) -> bool {
        let way = match code {
            crate::keys::LEFT => -1,
            crate::keys::RIGHT => 1,
            _ => return false,
        };
        let Some(piece) = self.keyed(cx).filter(|_| self.held.is_none()) else { return false };
        if !shift {
            desk.step(piece, way, desk.gone(), cx);
        } else if let Some(width) = desk.stretch(piece, way, cx) {
            self.measure(piece, Some(width), cx);
        }
        true
    }

    /// Element, na którym stoi klawiatura.
    fn keyed(&self, cx: &Cx) -> Option<Piece> {
        self.layout.at.iter().map(|spot| spot.piece).find(|piece| cx.focused(bit(*piece)))
    }

    /* ---- napis na podglądzie ---- */

    /// Co da się zrobić z elementem pod kursorem albo pod klawiaturą. `true` na końcu: mowa o klawiszach.
    fn hint(&self, desk: &Desk, cx: &Cx) -> Option<(&'static str, String, bool)> {
        let keyed = self.keyed(cx).filter(|piece| cx.ringed(bit(*piece)));
        let piece = self.pointed.or(keyed).filter(|piece| desk.on(Part::Bar) && !desk.gone().contains(piece))?;
        let wide = edges(piece).is_some() && !desk.off().contains(&piece);
        let keys = self.pointed.is_none();
        let (move_it, widen) = if keys {
            (pick("strzałki przesuwają", "arrow keys move"), pick(", a z Shiftem zmieniają szerokość", ", and Shift changes the width"))
        } else {
            (pick("złap i przesuń", "grab and drag"), pick(", a za brzeg zmień szerokość", ", and the edge changes the width"))
        };
        Some((desk::name(piece), format!("{move_it}{}", if wide { widen } else { "" }), keys))
    }

    /// `keys`: w tym dziale układa się także klawiaturą.
    pub fn caption(&self, desk: &Desk, keys: bool, cx: &Cx) -> String {
        let first = |text: &str, up: bool| {
            let mut all = text.chars();
            all.next().map_or(String::new(), |one| if up { one.to_uppercase().chain(all).collect() } else { one.to_lowercase().chain(all).collect::<String>() })
        };
        let hint = self.hint(desk, cx);
        match (desk.hot, hint) {
            (Some(part), hint) if !hint.as_ref().is_some_and(|hint| hint.2) => match part.needs().filter(|needs| !desk.on(*needs)) {
                Some(needs) => {
                    let what = match needs {
                        Part::Shelf => pick("półkę", "the shelf"),
                        Part::Files => pick("Pliki", "Files"),
                        _ => pick("pasek", "the bar"),
                    };
                    format!("{}: {} {what}", part.name(), pick("najpierw włącz", "turn on first"))
                }
                None => format!("{}: {}{}", part.name(), first(part.about(desk.on(part)), false), hint.map_or(String::new(), |(_, text, _)| format!(". {}", first(&text, true)))),
            },
            (_, Some((name, text, _))) => format!("{name}: {text}"),
            _ if !desk.on(Part::Bar) && !desk.on(Part::Shelf) => pick("Pasek i półka są wyłączone. Centrum wróci, gdy uruchomisz Dockyard jeszcze raz.", "The bar and the shelf are off. The center comes back when you start Dockyard again.").into(),
            _ if !desk.on(Part::Bar) && keys => pick("Pasek jest wyłączony. Włączysz go w dziale Nakładki.", "The bar is off. Turn it on in the Overlays section.").into(),
            _ => pick("Kliknij, żeby włączyć albo wyłączyć. Złap i przesuń, żeby przestawić.", "Click to turn on or off. Grab and drag to move.").into(),
        }
    }

    /* ---- rysowanie ---- */

    fn geo(&self, desk: &Desk) -> Geo {
        let (style, tall) = (desk.style(), self.tall);
        let (up, islands, island) = (style.bar.edge == Edge::Top, style.bar.look == Glass::Islands && !style.bar.island, style.bar.island);
        let h = (style.bar.height as f32 * 0.9).round();
        let rim = if islands || island { 9.0 } else { 0.0 };
        let low = if !desk.on(Part::Bar) { 44.0 } else if up { 9.0 } else { rim + h + 8.0 };
        Geo { z: self.z, room: self.room, tall, top: if up { rim } else { tall - rim - h }, h, low, icon: style.dock.icon as f32 * 0.75, round: style.corners as f32 * 0.83, up, islands, island }
    }

    /// Obrazek programu albo pierwsza litera nazwy.
    fn picture<M: 'static>(&mut self, target: &str, name: &str, side: f32, letters: f32, dull: bool) -> Node<M> {
        match album::find(&Key::Icon(target.into())).picture() {
            Some(art) if dull => canvas::node::picture(self.grey.entry(target.into()).or_insert_with(|| grey(&art)).clone(), side, side),
            Some(art) => canvas::node::picture(art, side, side),
            None => {
                let first = name.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
                stack([text(first).font(letters, 600)]).size(side, side).round(side * 0.25).fill(theme::now().raised)
            }
        }
    }

    /// Szkło na podglądzie: rozmyta tapeta w tym samym miejscu, co ostra pod spodem, nalot i cienka krawędź.
    fn pane<M: 'static>(&self, r: Rect, round: f32, tint: Color, edge: Option<Color>, stage: Size) -> Node<M> {
        let soft = self.soft.clone();
        let glass = draw(r.w, r.h, move |at: Rect, _| {
            let mut all = Vec::with_capacity(4);
            if let Some(soft) = &soft {
                let to = sheet(soft, stage).shift(at.x - r.x, at.y - r.y);
                all.push(Cmd::Push { mat: canvas::geom::Mat::ID, clip: Some((at, round)), opacity: 1.0, mask: None });
                all.push(Cmd::Picture { picture: soft.clone(), to, round: 0.0, opacity: 1.0, cover: true });
                all.push(Cmd::Pop);
            }
            all.push(Cmd::Fill(Shape::Box(at, [round; 4]), tint.into()));
            if let Some(edge) = edge {
                all.push(Cmd::Line(Shape::Box(at.grow(-0.5), [(round - 0.5).max(0.0); 4]), edge.into(), pen(1.0)));
            }
            all
        });
        glass.at(r.x, r.y).off()
    }

    /// Cały podgląd szeroki na `wide` pikseli w oknie wysokim na `window`. `keys`: układa się także klawiaturą, a żywe tło się rusza.
    pub fn node(&mut self, cx: &mut Cx, desk: &mut Desk, wide: f32, window: f32, keys: bool) -> Node<Msg> {
        let (z, tall) = fit(wide, window);
        (self.z, self.room, self.tall) = (z, wide / z, tall);
        let light = theme::now().light;
        let shown = desk.peek.as_ref().map(|peek| peek.style.clone());
        let skin = Theme::new(&desk.style().look(), light);
        self.fitted(desk, cx);
        let off = desk.off();
        let what = self.held.as_ref().map(|held| held.next.clone()).or(shown).unwrap_or_else(|| desk.style().clone());
        self.layout = plan(&what, self.rules(desk, &off));
        let geo = self.geo(desk);
        let size = Size { w: wide, h: tall * z };

        let mut all = vec![self.back(size, z)];
        all.extend(self.glow(cx, desk, size, z));
        all.extend(pops::window(cx, desk, &geo));
        let (shelf, place) = self.shelf(cx, desk, &geo, &skin, size);
        let (pop, covered) = self.pops(cx, desk, &geo, &skin, size, place);
        all.extend(pop);
        let seen = cx.on("półka zasłonięta", !covered, over(250.0, EASE));
        all.push(shelf.opacity(seen));
        all.extend(pops::native(cx, desk, &geo, &self.time));
        all.extend(self.bar(cx, desk, &geo, &skin, size, &off, keys));
        all.extend(self.label(cx, &geo, &skin, size));
        all.push(self.words(cx, desk, &geo, &skin, size, keys));
        let line = theme::now().edge;
        all.push(blank().round(16.0 * z).edge(1.0, line).over().off().layer().id("brzeg podglądu"));
        stack([]).id(STAGE).size(size.w, size.h).round(16.0 * z).clip().kids(all)
    }

    /// Szerokości, które biorą się z napisów na prawdziwym pasku.
    fn fitted(&mut self, desk: &mut Desk, cx: &Cx) {
        let wide = |words: &str, weight| cx.words().width(words, Type { size: 13.0, weight, ..Type::default() });
        if let Some(weather) = &self.weather {
            desk.auto.weather = (92.0 + wide(&outside(weather), 400)).round().clamp(64.0, 360.0);
        }
        desk.auto.title = (14.0 + wide(self.title(), 600)).round().clamp(40.0, 110.0);
    }
    fn title(&self) -> &str {
        self.groups.iter().find(|group| group.active).map_or(pick("Program", "Program"), |group| &group.name)
    }

    fn back(&self, size: Size, z: f32) -> Node<Msg> {
        let (wall, shade) = (self.wall.clone(), theme::now().shade);
        draw(size.w, size.h, move |r: Rect, _| {
            let mut all = vec![Cmd::Fill(Shape::Box(r, [16.0 * z; 4]), shade.into())];
            if let Some(wall) = &wall {
                all.push(Cmd::Picture { picture: wall.clone(), to: sheet(wall, size).shift(r.x, r.y), round: 0.0, opacity: 1.0, cover: true });
            }
            all
        }).at(0.0, 0.0).layer().id("tapeta podglądu").off()
    }

    /// Napis stoi z boku, a przy pasku u góry na środku. Podgląd się skaluje, a litery mają zawsze tę samą wielkość.
    fn words(&self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, size: Size, keys: bool) -> Node<Msg> {
        let words = self.caption(desk, keys, cx);
        let wide = (cx.words().width(&words, Type { size: 12.0, ..Type::default() }) + 22.0 * geo.z + 1.0).ceil().min(size.w);
        let high = (16.0 + 10.0 * geo.z).round();
        let (x, y) = if geo.up && desk.on(Part::Bar) { ((size.w - wide) / 2.0, size.h * 0.45) } else { (12.0 * geo.z, 12.0 * geo.z) };
        let at = rect(x.round(), y.round(), wide, high);
        let words = row([text(words).font(12.0, 400)]).pack(canvas::node::Pack::Center).at(at.x, at.y).size(wide, high);
        stack([self.pane(at, 9.0 * geo.z, skin.tint, Some(theme::now().edge), size), words]).over().off().layer().id("napis podglądu")
    }

    /// Szerokość przy zmienianym elemencie.
    fn label(&mut self, cx: &mut Cx, geo: &Geo, skin: &Theme, size: Size) -> Option<Node<Msg>> {
        let live = self.size.is_some_and(|(.., until)| cx.now < until);
        let seen = cx.on("szerokość", live, over(150.0, PLAIN));
        let (piece, width, until) = self.size?;
        if live && until.is_finite() {
            let left = until - cx.now;
            cx.later(left);
        }
        if !live && seen == 0.0 {
            self.size = None;
            return None;
        }
        let words = match width {
            None => pick("dopasowana", "fitted").to_owned(),
            Some(width) if width == plan::PICTURE && piece != Piece::Weather => format!("{width} px, {}", pick("sam obrazek", "picture only")),
            Some(width) => format!("{width} px"),
        };
        let z = geo.z;
        let spot = self.layout.get(piece)?;
        let look = Type { size: 12.0, weight: 600, ..Type::default() };
        let wide = (cx.words().width(&words, look) + 20.0 * z + 2.0).ceil();
        let high = (16.0 + 8.0 * z).round();
        let x = ((spot.x + spot.w / 2.0) * z).clamp(wide / 2.0 + 6.0 * z, (size.w - wide / 2.0 - 6.0 * z).max(wide / 2.0 + 6.0 * z)) - wide / 2.0;
        let y = if geo.up { geo.top + geo.h + 6.0 } else { geo.top - 34.0 } * z + 4.0 * z;
        let at = rect(x.round(), y.round(), wide, high);
        let words = row([text(words).typed(look).tabular()]).pack(canvas::node::Pack::Center).at(at.x, at.y).size(wide, high);
        Some(stack([self.pane(at, 9.0 * z, skin.tint, Some(theme::now().edge), size), words]).over().off().opacity(seen).layer().id("szerokość elementu"))
    }
}

/// Nazwa elementu paska w tym oknie.
pub fn bit(piece: Piece) -> Id {
    Id::from("element paska").of(piece as usize)
}

/// Tapeta wypełnia podgląd i stoi przy jego dolnej krawędzi (`50% 100% / cover`).
fn sheet(picture: &Picture, stage: Size) -> Rect {
    let k = (stage.w / picture.w as f32).max(stage.h / picture.h as f32);
    let (w, h) = (picture.w as f32 * k, picture.h as f32 * k);
    rect((stage.w - w) / 2.0, stage.h - h, w, h)
}

/// Napis obok stopni. Puste, gdy człowiek nic tam nie chce.
fn outside(weather: &Weather) -> String {
    if weather.data.is_some() { sky::beside(weather) } else { pick("Pogoda", "Weather").into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_looking_means_no_pictures() {
        let mut preview = Preview::default();
        preview.backdrop(Some(Picture::new(64, 36, vec![255; 64 * 36 * 4])));
        assert!(preview.wall.is_some() && preview.soft.is_some());
        preview.forget();
        assert!(preview.wall.is_none() && preview.soft.is_none() && preview.grey.is_empty());
    }

    #[test]
    fn a_switched_off_shelf_has_grey_icons() {
        let grey = grey(&Picture::new(1, 1, vec![0, 0, 255, 128]));
        assert_eq!(grey.data[..], [54, 54, 54, 128]);
    }

    #[test]
    fn the_preview_grows_with_the_window() {
        assert_eq!(fit(844.0, 800.0), (1.0, 240.0));
        assert_eq!((fit(300.0, 300.0).0, fit(3000.0, 3000.0)), (0.6, (1.5, 250.0)));
    }
}
