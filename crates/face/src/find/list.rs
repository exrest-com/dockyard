//! Lista pozycji do otwarcia: ikony, zaznaczenie i strzałki, wspólna dla Startu i wyszukiwarki.
//! Miejsca liczy sama i tylko wtedy, gdy coś się zmieni, a w drzewie jest tylko to, co widać, więc setki programów nic nie kosztują.

use super::{icons, keys, Act, App};
use crate::theme;
use canvas::{
    curve::{keys as frames, over, Curve, Move, BOTH, OUT, PLAIN, SPRING},
    field::Field,
    geom::{pt, rect, Edges, Mat, Point, Rect},
    node::{blank, column, icon, row, stack, text, Drag, Id, Node, Place, Ring, Role},
    stage::{Cx, Key},
    text::Align,
};
use std::collections::HashMap;
use words::pick;

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Image {
    /// Ikona tego, co pozycja otwiera.
    #[default]
    Own,
    /// Ikona czegoś innego.
    Of(String),
    Drawing(&'static str),
    /// Grupa programów: do czterech małych ikon zamiast jednej.
    Bunch(Vec<App>),
}

/// Co robi kliknięcie.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Does {
    #[default]
    Open,
    Copy(String),
    Ask(String),
    /// Wejście do grupy albo wyjście z niej.
    Enter(Option<String>),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Item {
    pub name: String,
    pub target: String,
    pub place: String,
    pub icon: Image,
    /// Nie ma menu pod prawym przyciskiem.
    pub fixed: bool,
    /// Program jest otwarty.
    pub runs: bool,
    pub does: Does,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rows,
    Columns,
    Tiles,
    /// Sam duży nagłówek.
    Title,
    /// Guzik powrotu z grupy.
    Back,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Section {
    pub title: String,
    pub kind: Kind,
    pub items: Vec<Item>,
}

pub fn section(title: impl Into<String>, kind: Kind, items: Vec<Item>) -> Section {
    Section { title: title.into(), kind, items }
}

/// Które trafienie jest najlepsze i większe od innych.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Best {
    #[default]
    None,
    First,
    Last,
}

/// To, czym listy różnią się między okienkami.
#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub pad: Edges,
    /// Odstępy nagłówka działu.
    pub head: Edges,
    pub title: Edges,
    /// Duży nagłówek wygląda jak zwykły.
    pub calm: bool,
    pub columns: usize,
    pub icon: f32,
    pub gap: f32,
    pub tile: Edges,
    pub best: Best,
    /// Bez osobnych warstw: tam, gdzie całość ma maskę.
    pub flat: bool,
    /// Pasek przewijania.
    pub bar: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            pad: Edges::default(), head: Edges::css(14.0, 12.0, 6.0, 12.0), title: Edges::css(22.0, 12.0, 0.0, 12.0), calm: false, columns: 6, icon: 40.0, gap: 8.0, tile: Edges::css(13.0, 6.0, 10.0, 6.0),
            best: Best::None, flat: false, bar: false,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Run(Id),
    Menu(Id),
    Back,
    Wheel(f32),
    Bar(Drag),
}

/// Co zrobił klawisz.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pressed {
    Nothing,
    Used,
    /// Pole jest już puste, więc zapytanie jest nowe.
    Cleared,
}

struct Spot {
    id: Id,
    /// Dział i miejsce w nim.
    at: (usize, usize),
    r: Rect,
    best: bool,
}

struct Head {
    section: usize,
    y: f32,
    big: bool,
}

pub struct List {
    id: Id,
    sections: Vec<Section>,
    shape: Shape,
    wide: f32,
    laid: bool,
    spots: Vec<Spot>,
    heads: Vec<Head>,
    tall: f32,
    current: Option<usize>,
    /// Zaznaczenie wskazał człowiek, a nie program.
    chosen: bool,
    /// Od kiedy świeci się to, co jest zaznaczone.
    lit: Option<(Id, f64)>,
    /// Dokąd przewinięto i jak tam dojechać.
    to: f32,
    how: Move,
    /// Gdzie lista była w ostatniej klatce i jak wysokie jest jej miejsce.
    y: f32,
    high: f32,
    grip: Option<f32>,
    /// Kafelki wchodzą raz przy każdym otwarciu: od tej chwili, każdy ze swoim początkiem i miejscem w kolejce.
    fresh: Option<f64>,
    begun: HashMap<Id, (f64, usize)>,
}

const AT_ONCE: Move = over(0.0, Curve::Linear);
const NOTCH: f32 = 100.0;
const GLIDE: Move = over(150.0, OUT);
/// Skok do litery.
const LEAP: Move = over(420.0, BOTH);
const LETTER: f32 = 13.0;
const ROW: f32 = 42.0;
const BEST: f32 = 60.0;
const FRESH: f64 = 900.0;
const BACK: &str = r#"<svg viewBox="0 0 20 20"><path d="m12 5-5 5 5 5"/></svg>"#;

fn small(size: f32) -> f32 {
    size * 1.35
}

impl List {
    pub fn new(id: impl Into<Id>) -> Self {
        List {
            id: id.into(), sections: Vec::new(), shape: Shape::default(), wide: 0.0, laid: false, spots: Vec::new(), heads: Vec::new(), tall: 0.0, current: None, chosen: false, lit: None, to: 0.0, how: AT_ONCE, y: 0.0,
            high: 0.0, grip: None, fresh: None, begun: HashMap::new(),
        }
    }

    fn item(&self, spot: &Spot) -> &Item {
        &self.sections[spot.at.0].items[spot.at.1]
    }
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.sections.iter().flat_map(|section| &section.items)
    }
    pub fn current(&self) -> Option<&Item> {
        Some(self.item(self.spots.get(self.current?)?))
    }
    /// Cała wysokość treści przy takiej szerokości.
    pub fn tall(&mut self, wide: f32, shape: &Shape) -> f32 {
        self.lay(wide, shape);
        self.tall
    }

    /// Podmienia zawartość. `first` to zaznaczenie, o ile człowiek nie wskazał już czegoś sam: dochodzące pliki tego nie zmienią.
    pub fn show(&mut self, sections: Vec<Section>, first: Best, now: f64) {
        let before = self.current().filter(|_| self.chosen).map(|item| item.target.clone());
        self.sections = sections.into_iter().filter(|one| !one.items.is_empty() || matches!(one.kind, Kind::Title | Kind::Back)).collect();
        self.laid = false;
        let (wide, shape) = (self.wide, self.shape.clone());
        self.lay(wide, &shape);
        let kept = before.and_then(|target| self.spots.iter().position(|spot| self.item(spot).target == target));
        self.select(kept.or(match first {
            Best::None => None,
            Best::First => (!self.spots.is_empty()).then_some(0),
            Best::Last => self.spots.len().checked_sub(1),
        }), now);
        if self.fresh.is_some_and(|start| now - start < FRESH) {
            self.begin(now);
        }
    }

    /// Nowe zapytanie: poprzednie wskazanie przestaje się liczyć.
    pub fn forget(&mut self) {
        self.chosen = false;
    }

    /// Kafelki wskakują jeden po drugim.
    pub fn arrive(&mut self, now: f64) {
        self.fresh = Some(now);
        self.begun.clear();
        self.begin(now);
    }

    fn begin(&mut self, now: f64) {
        let tiles = self.spots.iter().filter(|spot| self.sections[spot.at.0].kind == Kind::Tiles);
        for spot in tiles {
            self.begun.entry(spot.id).or_insert((now, spot.at.1));
        }
    }

    pub fn jump(&mut self, y: f32) {
        (self.to, self.how) = (y, AT_ONCE);
    }
    pub fn end(&mut self) {
        self.jump(f32::MAX);
    }
    /// Płynnie do działu o tym nagłówku.
    pub fn leap(&mut self, title: &str) {
        if let Some(head) = self.heads.iter().find(|head| !head.big && self.sections[head.section].title == title) {
            (self.to, self.how) = (head.y - 6.0, LEAP);
        }
    }

    fn select(&mut self, at: Option<usize>, now: f64) {
        self.current = at;
        let id = at.map(|at| self.spots[at].id);
        if id != self.lit.map(|lit| lit.0) {
            self.lit = id.map(|id| (id, now));
        }
    }

    fn lay(&mut self, wide: f32, shape: &Shape) {
        if self.laid && self.wide == wide && self.shape == *shape {
            return;
        }
        (self.laid, self.wide, self.shape) = (true, wide, shape.clone());
        let (left, room) = (shape.pad.l, wide - shape.pad.across());
        let mut y = shape.pad.t;
        self.heads.clear();
        self.spots.clear();
        let last = self.sections.len().saturating_sub(1);
        for (n, one) in self.sections.iter().enumerate() {
            match one.kind {
                Kind::Title => {
                    y += shape.title.t;
                    self.heads.push(Head { section: n, y, big: true });
                    y += small(if shape.calm { 12.0 } else { 15.0 }) + shape.title.b;
                    continue;
                }
                Kind::Back => {
                    self.heads.push(Head { section: n, y: y + 6.0, big: true });
                    y += 6.0 + 34.0 + 2.0;
                    continue;
                }
                _ => {}
            }
            if !one.title.is_empty() {
                y += shape.head.t;
                self.heads.push(Head { section: n, y, big: false });
                y += small(12.0) + shape.head.b;
            }
            let base = self.id.of((one.title.as_str(), one.kind as usize));
            let mut seen = HashMap::new();
            let (columns, gap) = match one.kind {
                Kind::Tiles => (shape.columns, 2.0),
                Kind::Columns => (2, 6.0),
                _ => (1, 0.0),
            };
            let cell = (room - gap * (columns - 1) as f32) / columns as f32;
            let tile = shape.tile.down() + shape.icon + shape.gap + small(12.0);
            for (i, item) in one.items.iter().enumerate() {
                let icon = match &item.icon {
                    Image::Of(target) => target,
                    _ => "",
                };
                let id = base.of((item.target.as_str(), icon));
                let again = seen.entry(id).and_modify(|n| *n += 1).or_insert(0usize);
                let id = if *again == 0 { id } else { id.of(*again) };
                let best = match shape.best {
                    Best::None => false,
                    Best::First => n == 0 && i == 0,
                    Best::Last => n == last && i + 1 == one.items.len(),
                };
                let high = if one.kind == Kind::Tiles { tile } else if best { BEST } else { ROW };
                let column = i % columns;
                self.spots.push(Spot { id, at: (n, i), r: rect(left + column as f32 * (cell + gap), y, cell, high), best });
                if column + 1 == columns || i + 1 == one.items.len() {
                    y += high + if one.kind == Kind::Tiles && i + 1 < one.items.len() { gap } else { 0.0 };
                }
            }
        }
        self.tall = y + shape.pad.b;
    }

    fn far(&self) -> f32 {
        (self.tall - self.high).max(0.0)
    }

    /// Przewija tylko tyle, żeby było widać całą pozycję.
    fn see(&mut self, at: usize) {
        let r = self.spots[at].r;
        let to = self.to.min(self.far());
        self.jump(if r.y < to { r.y } else { to.max(r.bottom() - self.high) });
    }

    /// Najbliższa pozycja w podanym kierunku; działa tak samo w kafelkach, kolumnach i na liście.
    pub fn step(&mut self, dx: f32, dy: f32, now: f64) {
        self.chosen = true;
        if self.spots.is_empty() {
            return;
        }
        let next = match self.current {
            None => Some(0),
            Some(at) => {
                let from = self.spots[at].r;
                let far = |to: &Rect| {
                    let (x, y) = (to.x - from.x, to.y - from.y);
                    let ahead = if dx != 0.0 { x * dx } else { y * dy };
                    if ahead < 2.0 || dx != 0.0 && y.abs() > 2.0 {
                        return f32::INFINITY;
                    }
                    if dx != 0.0 { ahead } else { ahead * 1000.0 + x.abs() }
                };
                let near = self.spots.iter().enumerate().map(|(at, spot)| (at, far(&spot.r))).min_by(|a, b| a.1.total_cmp(&b.1));
                near.filter(|near| near.1.is_finite()).map(|near| near.0)
            }
        };
        if let Some(at) = next {
            self.select(Some(at), now);
            self.see(at);
        }
    }

    /// Klawiatura pola nad listą: strzałki, Enter i Esc, który najpierw czyści pole, a potem zamyka.
    pub fn key(&mut self, key: &Key, field: &mut Field, cx: &mut Cx, tell: &dyn Fn(Act)) -> (Pressed, Option<Does>) {
        let Key::Down(code, mods) = key else {
            // Litera wraca do pola, choćby klawiaturę miał akurat guzik.
            if let Key::Typed(words) = key {
                if !cx.typing() && !words.trim().is_empty() {
                    field.focus(cx);
                    field.put(words, cx);
                    return (Pressed::Cleared, None);
                }
            }
            return (Pressed::Nothing, None);
        };
        if mods.ctrl || mods.alt {
            return (Pressed::Nothing, None);
        }
        let step = match *code {
            keys::UP => (0.0, -1.0),
            keys::DOWN => (0.0, 1.0),
            keys::LEFT => (-1.0, 0.0),
            keys::RIGHT => (1.0, 0.0),
            keys::ESCAPE if field.is_empty() => {
                tell(Act::Close);
                return (Pressed::Used, None);
            }
            keys::ESCAPE => {
                field.set("");
                return (Pressed::Cleared, None);
            }
            keys::ENTER if cx.focused(field.id()) || cx.focus_id().is_none() => {
                let item = self.current().filter(|_| !cx.again).cloned();
                return (Pressed::Used, item.and_then(|item| self.run(item, cx, tell)));
            }
            _ => return (Pressed::Nothing, None),
        };
        // W tekście strzałki w bok przesuwają kursor, a z Shiftem zaznaczają.
        if mods.shift || step.0 != 0.0 && !field.is_empty() {
            return (Pressed::Nothing, None);
        }
        self.step(step.0, step.1, cx.now);
        (Pressed::Used, None)
    }

    /// Oddaje to, co ma zrobić samo okienko.
    fn run(&mut self, item: Item, cx: &mut Cx, tell: &dyn Fn(Act)) -> Option<Does> {
        match item.does {
            Does::Open => tell(Act::Open(item.target)),
            Does::Ask(text) => tell(Act::Assistant(text)),
            Does::Copy(text) => {
                cx.clip.write(&text);
                tell(Act::Close);
            }
            enter => return Some(enter),
        }
        None
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx, tell: &dyn Fn(Act)) -> Option<Does> {
        let find = |list: &Self, id: Id| list.spots.iter().find(|spot| spot.id == id).map(|spot| list.item(spot).clone());
        match message {
            Msg::Run(id) => {
                let item = find(self, id)?;
                return self.run(item, cx, tell);
            }
            Msg::Back => return Some(Does::Enter(None)),
            Msg::Menu(id) => {
                if let Some(Item { name, target, fixed: false, .. }) = find(self, id) {
                    tell(Act::Menu { name, target });
                }
            }
            Msg::Wheel(notches) => (self.to, self.how) = ((self.to.min(self.far()) - notches * NOTCH).clamp(0.0, self.far()), GLIDE),
            Msg::Bar(Drag::Down { .. }) => self.grip = Some(self.y),
            Msg::Bar(Drag::Move { dy, .. }) => {
                let room = (self.high - self.thumb()).max(1.0);
                let to = self.grip.unwrap_or(self.y) + dy * self.far() / room;
                self.jump(to.clamp(0.0, self.far()));
            }
            Msg::Bar(_) => self.grip = None,
        }
        None
    }

    /// Wskaźnik zaznacza to, nad czym się rusza. Lista, która podjechała pod nieruchomy wskaźnik, niczego nie zmienia.
    pub fn moved(&mut self, at: Option<Point>, cx: &Cx) -> bool {
        let (Some(p), Some(r)) = (at.filter(|_| cx.hovered(self.id) && self.grip.is_none()), cx.place(self.id)) else { return false };
        let p = pt(p.x - r.x, p.y - r.y + self.y);
        let Some(at) = self.spots.iter().position(|spot| spot.r.contains(p)) else { return false };
        self.chosen = true;
        let news = self.current != Some(at);
        self.select(Some(at), cx.now);
        news
    }

    /// Tab albo czytnik ekranu doszedł do pozycji.
    pub fn focused(&mut self, id: Id, cx: &Cx) {
        if let Some(at) = self.spots.iter().position(|spot| spot.id == id) {
            self.chosen = true;
            self.select(Some(at), cx.now);
            self.see(at);
        }
    }

    fn thumb(&self) -> f32 {
        (self.high * self.high / self.tall.max(1.0)).max(24.0).min(self.high)
    }

    pub fn node(&mut self, cx: &mut Cx, wide: f32, high: f32, shape: &Shape) -> Node<Msg> {
        self.lay(wide, shape);
        self.high = high;
        self.to = self.to.clamp(0.0, self.far());
        self.y = cx.ease(self.id.of("y"), self.to, self.how).clamp(0.0, self.far());
        if self.fresh.is_some_and(|start| cx.now - start >= FRESH) {
            self.fresh = None;
            self.begun.clear();
        }
        let theme = theme::now();
        let (from, to) = (self.y - 40.0, self.y + high + 40.0);
        let mut kids = Vec::new();
        for head in &self.heads {
            if head.y < from || head.y > to {
                continue;
            }
            let one = &self.sections[head.section];
            if one.kind == Kind::Back {
                let id = self.id.of("powrót");
                let near = cx.hovered(id) || cx.ringed(id);
                let words = text(one.title.as_str()).font(14.0, 600);
                kids.push(row([icon(BACK, 18.0), words]).gap(6.0).pad(Edges::css(0.0, 14.0, 0.0, 9.0)).h(34.0).round(17.0).when(near, |node| node.fill(theme.raised)).id(id).ring(Ring::Off)
                    .click(Msg::Back).role(Role::Button, one.title.as_str()).at(shape.pad.l + 4.0, head.y));
                continue;
            }
            let (size, ink) = if head.big && !shape.calm { (15.0, theme.text) } else { (12.0, theme.muted) };
            let left = if head.big { shape.title.l } else { shape.head.l };
            kids.push(text(one.title.as_str()).font(size, 600).ink(ink).at(shape.pad.l + left, head.y).role(Role::Heading, one.title.as_str()));
        }
        // Pozycje stoją po kolei z góry na dół, więc widoczne leżą obok siebie.
        let start = self.spots.partition_point(|spot| spot.r.bottom() < from);
        for at in start..self.spots.len() {
            if self.spots[at].r.y > to {
                break;
            }
            kids.push(self.entry(at, cx));
        }
        let inside = blank().at(0.0, -self.y).size(wide, self.tall).kids(kids).when(!shape.flat, |node| node.layer().id(self.id.of("treść")));
        let mut node = blank().id(self.id).size(wide, high).clip().kid(inside);
        if self.far() > 0.0 {
            node = node.wheel(Msg::Wheel);
            if shape.bar {
                let bar = self.id.of("pasek");
                let near = cx.hovered(bar) || self.grip.is_some();
                let near = cx.on(bar.of("jasny"), near, over(140.0, PLAIN));
                let line = blank().place(Place { l: Some(4.0), t: Some(2.0), r: Some(2.0), b: Some(2.0) }).round(2.5).fill(theme.edge.mix(theme.muted, near));
                node = node.kid(blank().id(bar).size(11.0, self.thumb()).at(wide - 11.0, (high - self.thumb()) * self.y / self.far()).kid(line).drag(Msg::Bar).layer());
            }
        }
        node
    }

    fn entry(&self, at: usize, cx: &mut Cx) -> Node<Msg> {
        let spot = &self.spots[at];
        let (one, item, theme) = (&self.sections[spot.at.0], self.item(spot), theme::now());
        let (id, r, shape) = (spot.id, spot.r, &self.shape);
        let current = self.current == Some(at);
        let tiles = one.kind == Kind::Tiles;
        let mac = theme::look().mac_windows();
        // Dział z najlepszym trafieniem ma szersze odstępy.
        let near = shape.best != Best::None && spot.at.0 == if shape.best == Best::First { 0 } else { self.sections.len() - 1 };
        let (side, letter) = if tiles { (shape.icon, LETTER) } else if spot.best { (36.0, 16.0) } else { (24.0, LETTER) };
        let pic = self.image(item, id, side, letter, cx);

        // Ikona pod wskazaniem rośnie i się kołysze.
        let grown = cx.ease(id.of("rośnie"), if current { 1.0 } else { 0.0 }, SPRING);
        let gone = self.lit.filter(|lit| current && lit.0 == id && !cx.still).map(|lit| (cx.now - lit.1) as f32);
        let mut mat = if tiles { Mat::scale(1.0 + 0.14 * grown, 1.0 + 0.14 * grown).then(&Mat::shift(0.0, -3.0 * grown)) } else { Mat::scale(1.0 + 0.16 * grown, 1.0 + 0.16 * grown) };
        if let Some(t) = gone.map(|gone| gone / if tiles { 600.0 } else { 500.0 }).filter(|t| *t < 1.0) {
            cx.soon();
            mat = if tiles {
                let turn = frames(t, &[(0.22, -8.0), (0.46, 6.0), (0.66, -3.0), (0.84, 1.0)], OUT, 0.0);
                mat.then(&Mat::turn(turn)).then(&Mat::shift(0.0, frames(t, &[(0.22, -9.0), (0.46, 0.0), (0.66, -3.0), (0.84, 0.0)], OUT, 0.0)))
            } else {
                mat.then(&Mat::turn(frames(t, &[(0.25, -9.0), (0.55, 6.0), (0.8, -3.0)], OUT, 0.0)))
            };
        }
        let pic = if mat == Mat::ID { pic } else { pic.mat(mat).when(!shape.flat, |pic| pic.sharp(1.2)) };

        let tip = if item.place.is_empty() { item.name.as_str() } else { item.target.as_str() };
        let (fill, ink) = if mac { (theme.accent, theme.on_accent) } else { (theme.raised, theme.text) };
        let mut node = if tiles {
            let name = text(item.name.as_str()).font(12.0, 400).text_align(Align::Center);
            let dot = item.runs.then(|| blank().size(4.0, 4.0).round(2.0).fill(theme.accent).at((r.w - 4.0) / 2.0, r.h - 9.0));
            column([row([pic]).pack(canvas::node::Pack::Center), name]).gap(shape.gap).pad(shape.tile).round(16.0).kids(dot)
        } else {
            let most = if one.kind == Kind::Columns { f32::INFINITY } else { r.w * 0.7 };
            let name = text(item.name.as_str()).font(if spot.best { 16.0 } else { 13.0 }, 400).max_w(most);
            let faint = if current && mac { theme.on_accent.fade(0.8) } else { theme.muted };
            let place = (!item.place.is_empty()).then(|| text(item.place.as_str()).font(12.0, 400).text_align(Align::End).ink(faint).w(0.0).grow(1.0));
            let (gap, pad) = (if spot.best { 16.0 } else { 12.0 }, if near { 14.0 } else { 12.0 });
            row([pic, name]).kids(place).gap(gap).pad(Edges::css(0.0, pad, 0.0, pad)).round(if near { 16.0 } else { 12.0 })
        };
        if let Some((k, seen)) = self.arrives(id, cx) {
            let size = 0.7 + 0.3 * k;
            node = node.opacity(seen).mat(Mat::scale(size, size).then(&Mat::shift(0.0, 16.0 * (1.0 - k)))).when(!shape.flat, Node::layer);
        }
        node.when(current, |node| node.fill(fill).ink(ink)).id(id).at(r.x, r.y).size(r.w, r.h).ring(Ring::Off).click(Msg::Run(id)).context(Msg::Menu(id)).tip(tip).role(Role::Item(current), item.name.as_str())
            .when(!item.place.is_empty(), |node| node.value(item.place.as_str()))
    }

    /// Jak daleko zaszedł kafelek, który właśnie wskakuje, i ile go widać.
    fn arrives(&self, id: Id, cx: &mut Cx) -> Option<(f32, f32)> {
        const LEAP: Curve = Curve::Bezier(0.3, 1.5, 0.5, 1.0);
        let start = self.fresh.filter(|_| !cx.still)?;
        let (begun, n) = *self.begun.get(&id)?;
        let t = (cx.now - begun) as f32 - n as f32 * 24.0;
        if t >= 500.0 {
            return None;
        }
        if t < 0.0 {
            // Dalekie kafelki doczekują końca wejścia i pokazują się razem.
            let left = (-t as f64).min(start + FRESH - cx.now).max(1.0);
            cx.later(left);
            return Some((0.0, 0.0));
        }
        cx.soon();
        let k = LEAP.at(t / 500.0);
        Some((k, k.clamp(0.0, 1.0)))
    }

    fn image(&self, item: &Item, id: Id, side: f32, letter: f32, cx: &mut Cx) -> Node<Msg> {
        match &item.icon {
            Image::Own => icons::icon(cx, id, &item.target, &item.name, side, letter),
            Image::Of(target) => icons::icon(cx, id, target, &item.name, side, letter),
            Image::Drawing(svg) => stack([icon(svg, 20.0)]).size(side, side),
            Image::Bunch(apps) => bunch(cx, id, apps, side),
        }
    }
}

/// Grupa z Launchpada: małe ikony w jednym kafelku.
fn bunch<M: 'static>(cx: &mut Cx, id: Id, apps: &[App], side: f32) -> Node<M> {
    const MINI: f32 = 14.0;
    let step = (side - 14.0 + 4.0) / 2.0;
    // Jeden rząd stoi w środku.
    let lone = if apps.len() < 3 { step / 2.0 } else { 0.0 };
    let kids: Vec<Node<M>> = apps.iter().take(4).enumerate().map(|(n, app)| {
        let away = (step - 4.0 - MINI) / 2.0;
        icons::icon(cx, id.of(n), &app.target, &app.name, MINI, 9.0).at(7.0 + (n % 2) as f32 * step + away, 7.0 + (n / 2) as f32 * step + away + lone)
    }).collect();
    blank().size(side, side).round(13.0).fill(theme::now().raised).kids(kids)
}

/// Napis nad niczym: program jeszcze nie oddał listy.
pub fn waiting() -> &'static str {
    pick("Wczytuję aplikacje…", "Loading apps…")
}
