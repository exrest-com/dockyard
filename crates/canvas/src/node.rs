//! Elementy, z których składa się widok. Każdy ma układ (`Lay`), wygląd (`Look`), to, na co odpowiada (`On`), i dzieci. Drzewo powstaje
//! od nowa w każdej klatce, więc nie trzeba go nigdy poprawiać. `M` to wiadomości, które widok dostaje po kliknięciu.

use crate::{
    color::{Color, CLEAR},
    field::Input,
    geom::{Edges, Mat, Rect, Size},
    gfx::{Cmd, Paint, Picture},
    svg::Icon,
    text::{Align, Block, Face, Flow, Run, Text, Type, Words},
};
use std::{cell::Cell, rc::Rc};

/// Nazwa elementu: po niej poznaje się go w następnej klatce.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    /// Nazwa wewnątrz innego elementu, na przykład ikona w swoim kafelku.
    pub fn of(self, part: impl Into<Id>) -> Id {
        Id(crate::mix(&[self.0, part.into().0]))
    }
}

impl From<&str> for Id {
    fn from(name: &str) -> Id {
        Id(crate::hash(name.as_bytes()))
    }
}

impl From<&String> for Id {
    fn from(name: &String) -> Id {
        name.as_str().into()
    }
}

impl From<usize> for Id {
    fn from(index: usize) -> Id {
        Id(crate::mix(&[0x1d, index as u64]))
    }
}

impl<A: Into<Id>, B: Into<Id>> From<(A, B)> for Id {
    fn from((a, b): (A, B)) -> Id {
        a.into().of(b)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Dir {
    #[default]
    Row,
    Column,
    /// Dzieci leżą jedno na drugim.
    Stack,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Len {
    #[default]
    Auto,
    Px(f32),
    /// Część miejsca, które daje rodzic.
    Part(f32),
}

impl From<f32> for Len {
    fn from(px: f32) -> Len {
        Len::Px(px)
    }
}

/// Ustawienie dzieci w poprzek kierunku, a w stosie w obu kierunkach.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Side {
    Start,
    #[default]
    Center,
    End,
    Stretch,
}

/// Rozłożenie dzieci wzdłuż kierunku.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Pack {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
}

/// Położenie poza kolejnością, liczone od krawędzi rodzica.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Place {
    pub l: Option<f32>,
    pub t: Option<f32>,
    pub r: Option<f32>,
    pub b: Option<f32>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lay {
    pub dir: Dir,
    pub gap: f32,
    pub pad: Edges,
    pub margin: Edges,
    pub w: Len,
    pub h: Len,
    pub min: Size,
    pub max: Size,
    pub grow: f32,
    pub shrink: f32,
    pub align: Side,
    pub own: Option<Side>,
    pub pack: Pack,
    pub wrap: bool,
    pub at: Option<Place>,
    /// Zawartość jest przesunięta o tyle, a to, co wystaje, jest obcięte.
    pub scroll: Option<(f32, f32)>,
}

impl Default for Lay {
    fn default() -> Self {
        let far = Size { w: f32::INFINITY, h: f32::INFINITY };
        Lay {
            dir: Dir::Row, gap: 0.0, pad: Edges::default(), margin: Edges::default(), w: Len::Auto, h: Len::Auto, min: Size::default(), max: far, grow: 0.0, shrink: 0.0,
            align: Side::Center, own: None, pack: Pack::Start, wrap: false, at: None, scroll: None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: Color,
}

/// Warstwa ma swój obraz, więc jej ruch, znikanie i przycięcie nie wymagają malowania od nowa. Leży nad wszystkim, co jest w warstwie rodzica.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    /// Ile razy dokładniej namalować: dla rzeczy, które się powiększają.
    pub sharp: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    pub fill: Option<Paint>,
    pub round: [f32; 4],
    /// Obwódka wewnątrz krawędzi.
    pub edge: Option<(f32, Color)>,
    /// Jasna kreska pod górną krawędzią.
    pub shine: Option<Color>,
    pub shadow: Vec<Shadow>,
    pub opacity: f32,
    /// Ruch wokół środka elementu.
    pub mat: Mat,
    /// Punkt, wokół którego się rusza, w częściach szerokości i wysokości.
    pub pivot: (f32, f32),
    pub clip: bool,
    pub mask: Option<Paint>,
    /// Kolor napisów i ikon; dziedziczą go dzieci.
    pub ink: Option<Color>,
    pub layer: Option<Layer>,
    pub ring: Ring,
}

/// Obwódka elementu, który ma klawiaturę. Pokazuje się jak `:focus-visible`: po użyciu klawiszy, a na polu tekstowym zawsze.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Ring {
    /// Na zewnątrz, w kolorze okna (`Cx::ring`).
    #[default]
    Usual,
    Outside(Color),
    /// Wewnątrz krawędzi: tam, gdzie rodzic przycina.
    Inside(Color),
    /// Widok rysuje ją sam albo jej nie chce.
    Off,
}

impl Default for Look {
    fn default() -> Self {
        Look { fill: None, round: [0.0; 4], edge: None, shine: None, shadow: Vec::new(), opacity: 1.0, mat: Mat::ID, pivot: (0.5, 0.5), clip: false, mask: None, ink: None, layer: None, ring: Ring::Usual }
    }
}

/// Zmiana części ikony, wybranej po klasie z rysunku.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    pub class: &'static str,
    /// W jednostkach rysunku.
    pub mat: Mat,
    pub opacity: f32,
    pub ink: Option<Color>,
    /// Narysowana tylko taka część linii, od początku.
    pub drawn: f32,
}

pub fn part(class: &'static str) -> Part {
    Part { class, mat: Mat::ID, opacity: 1.0, ink: None, drawn: 1.0 }
}

impl Part {
    pub fn mat(self, mat: Mat) -> Self {
        Part { mat: self.mat.then(&mat), ..self }
    }
    pub fn opacity(self, opacity: f32) -> Self {
        Part { opacity, ..self }
    }
    pub fn ink(self, ink: Color) -> Self {
        Part { ink: Some(ink), ..self }
    }
    pub fn drawn(self, drawn: f32) -> Self {
        Part { drawn, ..self }
    }
}

/// Własne malowanie: dostaje miejsce i kolor napisu, a oddaje polecenia.
pub type Draw = Rc<dyn Fn(Rect, Color) -> Vec<Cmd>>;

/// Element, który sam się mierzy i maluje, na przykład treść pola tekstowego.
pub trait Own {
    /// `room` to miejsce w poziomie, jeśli już wiadomo.
    fn size(&self, room: Option<f32>, words: &Words) -> Size;
    /// `r` jest we współrzędnych warstwy, a `window` to samo miejsce w oknie.
    fn paint(&self, r: Rect, window: Rect, ink: Color) -> Vec<Cmd>;
    /// Napis dla prób i czytnika.
    fn said(&self) -> Option<String> {
        None
    }
    /// Gdzie po malowaniu stoi kursor, we współrzędnych okna.
    fn caret(&self) -> Option<Rect> {
        None
    }
}

#[derive(Clone)]
pub enum Kind {
    Box,
    Text(Text),
    Icon { icon: Rc<Icon>, width: f32, filled: bool, parts: Vec<Part> },
    Picture { picture: Picture, cover: bool },
    Draw(Draw),
    Own(Rc<dyn Own>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Text,
    Across,
    Down,
    Move,
}

/// Ruch wskaźnika z wciśniętym przyciskiem. Położenia są w pikselach okna.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag {
    /// Wciśnięty, w tym miejscu elementu o takim rozmiarze.
    Down { x: f32, y: f32, w: f32, h: f32 },
    Move { x: f32, y: f32, w: f32, h: f32, dx: f32, dy: f32 },
    Up { moved: bool },
    /// Coś zabrało wskaźnik.
    Lost,
}

/// Czym element jest dla czytnika ekranu.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    #[default]
    None,
    Button,
    Switch(bool),
    Slider,
    Tab(bool),
    Item(bool),
    Link,
    Image,
    Heading,
    Input,
    Meter,
    /// Zwykła treść: tylko do przeczytania.
    Text,
}

/// Liczba, którą element pokazuje, i jej granice.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Range {
    pub now: f32,
    pub min: f32,
    pub max: f32,
}

type Turn<M> = Rc<dyn Fn(f32) -> M>;
type Say<M> = Rc<dyn Fn(Input) -> M>;
type Pull<M> = Rc<dyn Fn(Drag) -> M>;

pub struct On<M> {
    pub click: Option<M>,
    pub double: Option<M>,
    pub context: Option<M>,
    pub middle: Option<M>,
    /// Kółko: ile ząbków, do przodu na plus.
    pub wheel: Option<Turn<M>>,
    pub drag: Option<Pull<M>>,
    pub enter: Option<M>,
    pub leave: Option<M>,
    pub tip: Option<String>,
    pub cursor: Cursor,
    pub role: Role,
    pub name: Option<String>,
    pub value: Option<String>,
    /// Nie reaguje na wskaźnik, także za swoje dzieci.
    pub off: bool,
    /// Zatrzymuje wskaźnik, choć na nic nie odpowiada.
    pub solid: bool,
    /// Belka tytułu: złapana przesuwa okno, a dwuklik je powiększa. Robi to Windows.
    pub grip: bool,
    /// Każdy ruch wskaźnika nad nim to nowa klatka, na przykład dla oczu, które idą za kursorem.
    pub follow: bool,
    /// Dostaje klawisze, gdy ma klawiaturę: pole tekstowe.
    pub typing: Option<Say<M>>,
    /// Treść nie może trafić do czytnika ani do schowka.
    pub secret: bool,
    pub range: Option<Range>,
    /// Ustawienie liczby bez wskaźnika.
    pub slide: Option<Turn<M>>,
    /// Tab go omija.
    pub skip: bool,
}

impl<M> Default for On<M> {
    fn default() -> Self {
        On {
            click: None, double: None, context: None, middle: None, wheel: None, drag: None, enter: None, leave: None, tip: None, cursor: Cursor::Arrow, role: Role::None, name: None, value: None,
            off: false, solid: false, grip: false, follow: false, typing: None, secret: false, range: None, slide: None, skip: false,
        }
    }
}

impl<M> On<M> {
    pub fn is_empty(&self) -> bool {
        self.click.is_none() && self.double.is_none() && self.context.is_none() && self.middle.is_none() && self.wheel.is_none() && self.drag.is_none() && self.enter.is_none() && self.leave.is_none()
            && self.tip.is_none() && self.role == Role::None && !self.solid && !self.grip && !self.follow && self.typing.is_none() && self.slide.is_none()
    }
}

pub struct Node<M> {
    pub id: Option<Id>,
    pub kind: Kind,
    pub lay: Lay,
    pub look: Look,
    pub on: On<M>,
    pub kids: Vec<Node<M>>,
    /// Zmierzony rozmiar dla szerokości; w jednej klatce pyta się o niego kilka razy.
    pub(crate) memo: Cell<[Option<(f32, Size)>; 2]>,
}

fn node<M>(kind: Kind, lay: Lay) -> Node<M> {
    Node { id: None, kind, lay, look: Look::default(), on: On::default(), kids: Vec::new(), memo: Cell::default() }
}

impl<M: 'static> Node<M> {
    /// Ten sam element w większym widoku: jego wiadomości zamienia na wiadomości całości.
    pub fn map<N: 'static>(self, change: impl Fn(M) -> N + 'static) -> Node<N> {
        self.turned(&(Rc::new(change) as Rc<dyn Fn(M) -> N>))
    }

    fn turned<N: 'static>(self, f: &Rc<dyn Fn(M) -> N>) -> Node<N> {
        let Node { id, kind, lay, look, on, kids, memo } = self;
        let (turn, pull, say, slide) = (f.clone(), f.clone(), f.clone(), f.clone());
        let on = On {
            click: on.click.map(|m| f(m)),
            double: on.double.map(|m| f(m)),
            context: on.context.map(|m| f(m)),
            middle: on.middle.map(|m| f(m)),
            wheel: on.wheel.map(|wheel| Rc::new(move |by| turn(wheel(by))) as Turn<N>),
            drag: on.drag.map(|drag| Rc::new(move |how| pull(drag(how))) as Pull<N>),
            enter: on.enter.map(|m| f(m)),
            leave: on.leave.map(|m| f(m)),
            tip: on.tip,
            cursor: on.cursor,
            role: on.role,
            name: on.name,
            value: on.value,
            off: on.off,
            solid: on.solid,
            grip: on.grip,
            follow: on.follow,
            typing: on.typing.map(|typing| Rc::new(move |what| say(typing(what))) as Say<N>),
            secret: on.secret,
            range: on.range,
            slide: on.slide.map(|set| Rc::new(move |to| slide(set(to))) as Turn<N>),
            skip: on.skip,
        };
        Node { id, kind, lay, look, on, kids: kids.into_iter().map(|kid| kid.turned(f)).collect(), memo }
    }
}

/* ---- skąd się biorą ---- */

pub fn row<M>(kids: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(Kind::Box, Lay::default()).kids(kids)
}

pub fn column<M>(kids: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(Kind::Box, Lay { dir: Dir::Column, align: Side::Stretch, ..Lay::default() }).kids(kids)
}

pub fn stack<M>(kids: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    node(Kind::Box, Lay { dir: Dir::Stack, ..Lay::default() }).kids(kids)
}

pub fn blank<M>() -> Node<M> {
    node(Kind::Box, Lay::default())
}

/// Puste miejsce, które rozpycha sąsiadów.
pub fn spring<M>() -> Node<M> {
    blank().grow(1.0)
}

pub fn text<M>(words: impl Into<String>) -> Node<M> {
    node(Kind::Text(Text { words: words.into(), ..Text::default() }), Lay { shrink: 1.0, ..Lay::default() })
}

/// Ikona o boku `size`. Linie mają 1,5 piksela rysunku, jak w dotychczasowych arkuszach.
pub fn icon<M>(svg: &str, size: f32) -> Node<M> {
    node(Kind::Icon { icon: crate::svg::icon(svg), width: 1.5, filled: false, parts: Vec::new() }, Lay { w: Len::Px(size), h: Len::Px(size), ..Lay::default() })
}

pub fn picture<M>(picture: Picture, w: f32, h: f32) -> Node<M> {
    node(Kind::Picture { picture, cover: false }, Lay { w: Len::Px(w), h: Len::Px(h), ..Lay::default() })
}

pub fn draw<M>(w: f32, h: f32, paint: impl Fn(Rect, Color) -> Vec<Cmd> + 'static) -> Node<M> {
    node(Kind::Draw(Rc::new(paint)), Lay { w: Len::Px(w), h: Len::Px(h), ..Lay::default() })
}

pub fn own<M>(what: Rc<dyn Own>) -> Node<M> {
    node(Kind::Own(what), Lay { shrink: 1.0, ..Lay::default() })
}

/* ---- jak się je ustawia ---- */

impl<M> Node<M> {
    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn kid(mut self, kid: Node<M>) -> Self {
        self.kids.push(kid);
        self
    }
    pub fn kids(mut self, kids: impl IntoIterator<Item = Node<M>>) -> Self {
        self.kids.extend(kids);
        self
    }
    /// Zmiana tylko wtedy, gdy warunek jest spełniony.
    pub fn when(self, yes: bool, change: impl FnOnce(Self) -> Self) -> Self {
        if yes { change(self) } else { self }
    }
    pub fn with<T>(self, given: Option<T>, change: impl FnOnce(Self, T) -> Self) -> Self {
        match given {
            Some(value) => change(self, value),
            None => self,
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.lay.gap = gap;
        self
    }
    pub fn pad(mut self, pad: Edges) -> Self {
        self.lay.pad = pad;
        self
    }
    pub fn margin(mut self, margin: Edges) -> Self {
        self.lay.margin = margin;
        self
    }
    pub fn w(mut self, w: impl Into<Len>) -> Self {
        self.lay.w = w.into();
        self
    }
    pub fn h(mut self, h: impl Into<Len>) -> Self {
        self.lay.h = h.into();
        self
    }
    pub fn size(self, w: f32, h: f32) -> Self {
        self.w(w).h(h)
    }
    pub fn full(self) -> Self {
        self.w(Len::Part(1.0)).h(Len::Part(1.0))
    }
    pub fn min_w(mut self, w: f32) -> Self {
        self.lay.min.w = w;
        self
    }
    pub fn min_h(mut self, h: f32) -> Self {
        self.lay.min.h = h;
        self
    }
    pub fn max_w(mut self, w: f32) -> Self {
        self.lay.max.w = w;
        self
    }
    pub fn max_h(mut self, h: f32) -> Self {
        self.lay.max.h = h;
        self
    }
    pub fn grow(mut self, grow: f32) -> Self {
        self.lay.grow = grow;
        self
    }
    pub fn shrink(mut self, shrink: f32) -> Self {
        self.lay.shrink = shrink;
        self
    }
    /// Bierze wolne miejsce i oddaje swoje, gdy go brakuje.
    pub fn flex(self) -> Self {
        self.grow(1.0).shrink(1.0)
    }
    pub fn align(mut self, align: Side) -> Self {
        self.lay.align = align;
        self
    }
    /// Ustawienie samego elementu, inne niż każe rodzic.
    pub fn own(mut self, own: Side) -> Self {
        self.lay.own = Some(own);
        self
    }
    pub fn pack(mut self, pack: Pack) -> Self {
        self.lay.pack = pack;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.lay.wrap = true;
        self
    }
    /// Poza kolejnością, `left` i `top` od rogu rodzica.
    pub fn at(self, left: f32, top: f32) -> Self {
        self.place(Place { l: Some(left), t: Some(top), ..Place::default() })
    }
    pub fn place(mut self, place: Place) -> Self {
        self.lay.at = Some(place);
        self
    }
    /// Przykrywa całego rodzica.
    pub fn over(self) -> Self {
        self.place(Place { l: Some(0.0), t: Some(0.0), r: Some(0.0), b: Some(0.0) })
    }
    pub fn scroll(mut self, x: f32, y: f32) -> Self {
        self.lay.scroll = Some((x, y));
        self
    }

    pub fn fill(mut self, fill: impl Into<Paint>) -> Self {
        self.look.fill = Some(fill.into());
        self
    }
    pub fn glass(self, tint: Color, solid: Color) -> Self {
        self.fill(Paint::Glass { at: Default::default(), tint, solid })
    }
    pub fn round(mut self, radius: f32) -> Self {
        self.look.round = [radius; 4];
        self
    }
    /// Lewy górny, prawy górny, prawy dolny, lewy dolny.
    pub fn corners(mut self, round: [f32; 4]) -> Self {
        self.look.round = round;
        self
    }
    pub fn edge(mut self, width: f32, color: Color) -> Self {
        self.look.edge = Some((width, color));
        self
    }
    pub fn shine(mut self, color: Color) -> Self {
        self.look.shine = Some(color);
        self
    }
    pub fn shadow(mut self, x: f32, y: f32, blur: f32, color: Color) -> Self {
        self.look.shadow.push(Shadow { x, y, blur, color });
        self
    }
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.look.opacity *= opacity.clamp(0.0, 1.0);
        self
    }
    pub fn mat(mut self, mat: Mat) -> Self {
        self.look.mat = self.look.mat.then(&mat);
        self
    }
    pub fn pivot(mut self, x: f32, y: f32) -> Self {
        self.look.pivot = (x, y);
        self
    }
    pub fn clip(mut self) -> Self {
        self.look.clip = true;
        self
    }
    pub fn mask(mut self, mask: impl Into<Paint>) -> Self {
        self.look.mask = Some(mask.into());
        self
    }
    pub fn ink(mut self, ink: Color) -> Self {
        self.look.ink = Some(ink);
        self
    }
    pub fn layer(self) -> Self {
        self.sharp(1.0)
    }
    pub fn sharp(mut self, sharp: f32) -> Self {
        self.look.layer = Some(Layer { sharp });
        self
    }

    pub fn click(mut self, message: M) -> Self {
        self.on.click = Some(message);
        self
    }
    pub fn double(mut self, message: M) -> Self {
        self.on.double = Some(message);
        self
    }
    pub fn context(mut self, message: M) -> Self {
        self.on.context = Some(message);
        self
    }
    pub fn middle(mut self, message: M) -> Self {
        self.on.middle = Some(message);
        self
    }
    pub fn wheel(mut self, message: impl Fn(f32) -> M + 'static) -> Self {
        self.on.wheel = Some(Rc::new(message));
        self
    }
    pub fn drag(mut self, message: impl Fn(Drag) -> M + 'static) -> Self {
        self.on.drag = Some(Rc::new(message));
        self
    }
    pub fn enter(mut self, message: M) -> Self {
        self.on.enter = Some(message);
        self
    }
    pub fn leave(mut self, message: M) -> Self {
        self.on.leave = Some(message);
        self
    }
    pub fn tip(mut self, tip: impl Into<String>) -> Self {
        let tip = tip.into();
        self.on.tip = (!tip.is_empty()).then_some(tip);
        self
    }
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.on.cursor = cursor;
        self
    }
    /// Z pustą nazwą czytnik przeczyta to, co jest w elemencie napisane, a gdy nic, podpowiedź.
    pub fn role(mut self, role: Role, name: impl Into<String>) -> Self {
        self.on.role = role;
        self.on.name = Some(name.into());
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.on.value = Some(value.into());
        self
    }
    pub fn off(mut self) -> Self {
        self.on.off = true;
        self
    }
    pub fn solid(mut self) -> Self {
        self.on.solid = true;
        self
    }
    /// Belka tytułu okna. Przyciski, które na niej leżą, działają zwyczajnie.
    pub fn grip(mut self) -> Self {
        self.on.grip = true;
        self
    }
    pub fn follow(mut self) -> Self {
        self.on.follow = true;
        self
    }
    /// Klawisze i tekst, gdy element ma klawiaturę.
    pub fn typing(mut self, message: impl Fn(Input) -> M + 'static) -> Self {
        self.on.typing = Some(Rc::new(message));
        self
    }
    pub fn secret(mut self) -> Self {
        self.on.secret = true;
        self
    }
    pub fn range(mut self, now: f32, min: f32, max: f32) -> Self {
        self.on.range = Some(Range { now, min, max });
        self
    }
    /// Czytnik ekranu ustawia liczbę wprost, bez przeciągania.
    pub fn slide(mut self, message: impl Fn(f32) -> M + 'static) -> Self {
        self.on.slide = Some(Rc::new(message));
        self
    }
    /// Jak `tabindex="-1"`: Tab go omija, a dochodzi się do niego strzałkami widoku, kliknięciem albo czytnikiem.
    pub fn skip(mut self) -> Self {
        self.on.skip = true;
        self
    }
    /// To on albo coś w nim.
    pub fn holds(&self, id: Id) -> bool {
        self.id == Some(id) || self.kids.iter().any(|kid| kid.holds(id))
    }
    pub fn ring(mut self, ring: Ring) -> Self {
        self.look.ring = ring;
        self
    }

    /* Napisy; na innych elementach nic nie robią. */

    fn text_mut(mut self, change: impl FnOnce(&mut Text)) -> Self {
        if let Kind::Text(text) = &mut self.kind {
            change(text);
        }
        self
    }
    pub fn font(self, size: f32, weight: u16) -> Self {
        self.text_mut(|t| (t.look.size, t.look.weight) = (size, weight))
    }
    pub fn face(self, face: Face) -> Self {
        self.text_mut(|t| t.look.face = face)
    }
    pub fn tabular(self) -> Self {
        self.text_mut(|t| t.look.tabular = true)
    }
    pub fn spacing(self, em: f32) -> Self {
        self.text_mut(|t| t.look.spacing = em)
    }
    /// Wysokość wiersza w pikselach.
    pub fn line(self, px: f32) -> Self {
        self.text_mut(|t| t.look.line = px)
    }
    pub fn lines(self, most: u32) -> Self {
        self.text_mut(|t| t.flow = if most == 0 { Flow::Wrap } else { Flow::Most(most) })
    }
    pub fn text_align(self, align: Align) -> Self {
        self.text_mut(|t| t.look.align = align)
    }
    pub fn runs(self, runs: Vec<Run>) -> Self {
        self.text_mut(|t| t.runs = runs)
    }
    pub fn typed(self, look: Type) -> Self {
        self.text_mut(|t| t.look = look)
    }

    /* Ikony. */

    pub fn stroke(mut self, px: f32) -> Self {
        if let Kind::Icon { width, .. } = &mut self.kind {
            *width = px;
        }
        self
    }
    /// Ikona z wypełnionych kształtów, a nie z linii.
    pub fn filled(mut self) -> Self {
        if let Kind::Icon { filled, .. } = &mut self.kind {
            *filled = true;
        }
        self
    }
    pub fn part(mut self, part: Part) -> Self {
        if let Kind::Icon { parts, .. } = &mut self.kind {
            parts.push(part);
        }
        self
    }
    pub fn cover(mut self) -> Self {
        if let Kind::Picture { cover, .. } = &mut self.kind {
            *cover = true;
        }
        self
    }
}

/// Element na swoim miejscu, we współrzędnych rodzica warstwy.
pub struct Placed {
    pub rect: Rect,
    pub block: Option<Rc<Block>>,
    /// Rozmiar zawartości, także tej, która się nie mieści.
    pub inner: Size,
    pub kids: Vec<Placed>,
}

pub const NONE: Color = CLEAR;
