//! Widok w działaniu: rysuje klatki, wie, co jest pod wskaźnikiem, i zamienia zdarzenia na wiadomości. Nie zna okien, więc w próbach
//! działa bez ekranu (`Stage::shot`), a na ekranie pokazuje go `host`.

use crate::{
    color::{rgb, white, Color},
    field::{Clip, Input, Pocket},
    geom::{rect, Point, Rect, Size},
    gfx::{Gfx, Picture},
    layout::arrange,
    motion::Motion,
    node::{Cursor, Drag, Id, Node, On, Range, Role},
    scene::{build_for, Focus, Hit, Scene, Sheet},
    text::{Text, Words},
    wall::Wall,
};
use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
    rc::Rc,
};

pub trait View: 'static {
    type Msg: Clone + 'static;
    fn view(&mut self, cx: &mut Cx) -> Node<Self::Msg>;
    fn update(&mut self, message: Self::Msg, cx: &mut Cx);
    /// Klawisz, gdy okno go dostaje. Zwraca, czy coś z nim zrobiono.
    fn key(&mut self, _key: Key, _cx: &mut Cx) -> bool {
        false
    }
    /// Wskaźnik wszedł do okna albo z niego wyszedł.
    fn over(&mut self, _inside: bool, _cx: &mut Cx) {}
    /// Każdy ruch wskaźnika, także nad tym samym elementem, a `None`, gdy wyszedł z okna. `cx.hovered` już wie, nad czym jest.
    /// Zwraca, czy potrzebna jest klatka.
    fn moved(&mut self, _at: Option<Point>, _cx: &mut Cx) -> bool {
        false
    }
    /// Kółko przechylone w bok albo dwa palce w bok na gładziku: ile ząbków, w prawo na plus. Zwraca, czy potrzebna jest klatka.
    fn across(&mut self, _notches: f32, _cx: &mut Cx) -> bool {
        false
    }
    /// Pliki nad oknem i upuszczone.
    fn drop(&mut self, _drop: &Drop, _cx: &mut Cx) -> Effect {
        Effect::None
    }
    /// Okno dostało albo straciło klawiaturę.
    fn focus(&mut self, _has: bool, _cx: &mut Cx) {}
    /// Okno pojawiło się na ekranie albo z niego zeszło: schowane, zwinięte na pasek zadań albo zamykane.
    fn watched(&mut self, _on: bool, _cx: &mut Cx) {}
    /// Tab albo czytnik ekranu przeszedł na ten element. Dobra chwila, żeby przewinąć do niego listę: `cx.reveal`.
    fn focused(&mut self, _id: Id, _cx: &mut Cx) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Key {
    /// Kod klawisza z Windows.
    Down(u16, Mods),
    /// Wpisany tekst.
    Typed(String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Drop {
    Over { at: Point, files: Rc<Vec<String>>, mods: Mods },
    Leave,
    Done { at: Point, files: Rc<Vec<String>>, mods: Mods },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Effect {
    #[default]
    None,
    Copy,
    Move,
    Link,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Co wskaźnik robi. Położenia są we współrzędnych okna.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pointer {
    Move(Point),
    Down(Button, Point),
    Up(Button, Point),
    Wheel(f32, Point),
    /// Kółko w bok.
    Across(f32, Point),
    Leave,
    /// Coś zabrało wskaźnik w trakcie przeciągania.
    Lost,
}

/// O co widok prosi okno.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// Podpowiedź nad miejscem w oknie albo jej koniec.
    Tip(Option<(String, Rect)>),
    /// Okno ma się zamknąć, bo ktoś nacisnął jego przycisk albo Alt+F4. Co to znaczy, rozstrzyga program.
    Close,
    Minimize,
    /// Na cały ekran, a powiększone z powrotem.
    Maximize,
}

/// Wszystko, o co widok może zapytać i poprosić.
pub struct Cx {
    pub motion: Motion,
    pub gfx: Rc<Gfx>,
    pub size: Size,
    pub scale: f32,
    /// Położenie okna na jego monitorze.
    pub at: Point,
    pub wall: Option<Rc<Wall>>,
    /// Okno zajmuje cały ekran.
    pub full: bool,
    /// Kolor napisów, jeśli element nie ma własnego.
    pub ink: Color,
    pub mods: Mods,
    pub pointer: Option<Point>,
    pub orders: Vec<Order>,
    /// Obwódka elementu z klawiaturą, `--focus` ze stron.
    pub ring: Color,
    /// Tylko tu okno jest widoczne i działa, a reszta przepuszcza kliknięcia do okien pod spodem. Bez tego działa całe.
    /// Widok ustawia to w każdej klatce od nowa.
    pub reach: Option<Rect>,
    /// Schowek. Sam widok ma tylko własny, prawdziwy daje mu okno.
    pub clip: Rc<dyn Clip>,
    /// Co ile milisekund mruga kursor w polu; zero to nigdy.
    pub blink: f64,
    /// Klawisz jest trzymany i Windows go powtarza.
    pub again: bool,
    /// Okno ma pójść za wskaźnikiem, dopóki przycisk jest wciśnięty: dla miejsca belki, które klika się inaczej, niż się za nie ciągnie.
    pub lift: bool,
    pub(crate) active: bool,
    pub(crate) caret: Option<Rect>,
    /// Pole samo dokończyło układany tekst, więc IME ma go porzucić.
    pub(crate) settled: bool,
    focus: Option<Id>,
    /// Ostatnio używano klawiszy, a nie wskaźnika.
    keys: bool,
    typing: bool,
    hover: Vec<Id>,
    held: Option<Id>,
    places: HashMap<Id, (Rect, Option<Rect>)>,
    rolls: HashMap<Id, (Size, Size)>,
    dirty: bool,
}

impl Deref for Cx {
    type Target = Motion;
    fn deref(&self) -> &Motion {
        &self.motion
    }
}

impl DerefMut for Cx {
    fn deref_mut(&mut self) -> &mut Motion {
        &mut self.motion
    }
}

impl Cx {
    pub fn new(gfx: Rc<Gfx>, size: Size, scale: f32) -> Self {
        Cx {
            motion: Motion::default(), gfx, size, scale, at: Point::default(), wall: None, full: false, ink: white(0.94), mods: Mods::default(), pointer: None, orders: Vec::new(), ring: rgb(0x4d8dff).alpha(0.85), reach: None, clip: Rc::new(Pocket::default()),
            blink: 530.0, again: false, lift: false, active: false, caret: None, settled: false, focus: None, keys: false, typing: false, hover: Vec::new(), held: None,
            places: HashMap::new(), rolls: HashMap::new(), dirty: true,
        }
    }
    /// Wskaźnik jest nad tym elementem i nic go nie zasłania.
    pub fn hovered(&self, id: impl Into<Id>) -> bool {
        let id = id.into();
        self.hover.contains(&id) && self.held.is_none_or(|held| held == id || self.hover.contains(&held))
    }
    /// Jest wciśnięty.
    pub fn pressed(&self, id: impl Into<Id>) -> bool {
        let id = id.into();
        self.held == Some(id) && self.hover.contains(&id)
    }
    /// Trzymany, choćby wskaźnik był już gdzie indziej.
    pub fn held(&self, id: impl Into<Id>) -> bool {
        self.held == Some(id.into())
    }
    /// Daje elementowi klawiaturę, także takiemu, który pojawi się dopiero w następnej klatce.
    pub fn focus(&mut self, id: impl Into<Id>) {
        self.focus = Some(id.into());
        self.dirty = true;
    }
    /// To samo bez obwódki, choćby przed chwilą używano klawiszy (`focusVisible: false`): widok sam przenosi klawiaturę.
    pub fn focus_unseen(&mut self, id: impl Into<Id>) {
        self.focus(id);
        self.keys = false;
    }
    pub fn blur(&mut self) {
        self.focus = None;
        self.dirty = true;
    }
    /// Do niego idą klawisze.
    pub fn focused(&self, id: impl Into<Id>) -> bool {
        self.focus == Some(id.into())
    }
    pub fn focus_id(&self) -> Option<Id> {
        self.focus
    }
    /// Jak `:focus-visible`: ma klawiaturę i człowiek używa klawiszy.
    pub fn ringed(&self, id: impl Into<Id>) -> bool {
        self.active && self.keys && self.focused(id)
    }
    /// Człowiek pisze w polu, więc litery nie są skrótami.
    pub fn typing(&self) -> bool {
        self.typing
    }
    /// Okno ma klawiaturę.
    pub fn active(&self) -> bool {
        self.active
    }
    /// O ile przewinąć miejsce `inside`, żeby cały element był w nim widoczny.
    pub fn reveal(&self, id: impl Into<Id>, inside: impl Into<Id>) -> (f32, f32) {
        let (Some(r), Some(room)) = (self.place(id), self.place(inside)) else { return (0.0, 0.0) };
        let one = |from: f32, to: f32, start: f32, end: f32| if from < start || to - from > end - start { from - start } else { (to - end).max(0.0) };
        (one(r.x, r.right(), room.x, room.right()), one(r.y, r.bottom(), room.y, room.bottom()))
    }
    /// Gdzie element był w poprzedniej klatce, we współrzędnych okna.
    pub fn place(&self, id: impl Into<Id>) -> Option<Rect> {
        self.places.get(&id.into()).map(|(place, _)| *place)
    }
    /// Ta jego część, którą naprawdę widać: bez tego, co obcina przewijana lista albo brzeg okna.
    pub fn visible(&self, id: impl Into<Id>) -> Option<Rect> {
        let (place, clip) = self.places.get(&id.into())?;
        let window = place.cut(&rect(0.0, 0.0, self.size.w, self.size.h));
        Some(clip.map_or(window, |clip| window.cut(&clip))).filter(|seen| !seen.is_empty())
    }
    /// Widoczny i cały rozmiar przewijanego miejsca z poprzedniej klatki.
    pub fn roll(&self, id: impl Into<Id>) -> Option<(Size, Size)> {
        self.rolls.get(&id.into()).copied()
    }
    pub fn words(&self) -> &Words {
        &self.gfx.words
    }
    pub fn width(&self, text: &Text) -> f32 {
        self.gfx.words.block(text, None).size.w
    }
    /// Coś się zmieniło poza kliknięciem i trzeba narysować klatkę.
    pub fn redraw(&mut self) {
        self.dirty = true;
    }
}

struct Hold {
    id: Option<Id>,
    button: Button,
    from: Point,
    /// Od wciśnięcia wskaźnik ruszył się na tyle, że to już nie kliknięcie.
    moved: bool,
}

/// O tyle pikseli wolno drgnąć ręce, zanim kliknięcie zamieni się w przeciąganie.
const SLACK: f32 = 4.0;
/// Dwa kliknięcia tak blisko siebie to jedno podwójne.
const TWICE: f64 = 500.0;
/// Podpowiedź czeka, aż wskaźnik postoi, a zaraz po innej pokazuje się od razu.
const TIP_WAIT: f64 = 420.0;
const TIP_AGAIN: f64 = 90.0;
const TIP_WARM: f64 = 500.0;

#[derive(Default)]
struct Tip {
    /// Nad czym wskaźnik stoi i od kiedy.
    over: Option<(String, Rect, f64)>,
    shown: Option<String>,
    gone: f64,
    /// Kliknięty element nie pokazuje podpowiedzi, dopóki wskaźnik z niego nie zejdzie.
    mute: bool,
}

impl Tip {
    fn hush(&mut self, now: f64, orders: &mut Vec<Order>) {
        self.mute = true;
        if self.shown.take().is_some() {
            self.gone = now;
            orders.push(Order::Tip(None));
        }
    }
}

pub struct Stage<V: View> {
    pub view: V,
    pub cx: Cx,
    pub root: Sheet,
    hits: Vec<Hit<V::Msg>>,
    said: Vec<(String, Rect)>,
    hold: Option<Hold>,
    last: Option<(Option<Id>, f64)>,
    tip: Tip,
    next: Option<f64>,
    /// Kto miał klawiaturę, gdy ostatnio o tym mówiliśmy.
    had: Option<Id>,
    /// Kto ją dostał, ale jeszcze o tym nie wie.
    fresh: Option<Id>,
    /// Pole, które zniknęło, gdy miało klawiaturę.
    gone: Option<Rc<dyn Fn(Input) -> V::Msg>>,
    /// Klawiatura przyszła klawiszem Tab.
    tabbed: bool,
    /// Spacja już coś wcisnęła, więc nie jest tekstem.
    mute: bool,
}

/// Element dla czytnika ekranu.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// Stałe między klatkami.
    pub key: u64,
    /// Element, w którym leży; miejsce na liście.
    pub up: Option<usize>,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    /// Podpowiedź, jeśli mówi co innego niż nazwa.
    pub help: Option<String>,
    pub range: Option<Range>,
    /// W oknie.
    pub place: Rect,
    /// Tyle widać; puste, gdy element wyjechał z listy.
    pub seen: Rect,
    pub press: bool,
    pub write: bool,
    pub slide: bool,
    /// Może mieć klawiaturę.
    pub reach: bool,
    pub secret: bool,
}

/// Co czytnik ekranu robi z elementem.
#[derive(Clone, PartialEq, Debug)]
pub enum Deed {
    Press,
    Write(String),
    Slide(f32),
    Focus,
}

/// Tab zatrzymuje się na tym, co ma nazwę i czego można użyć.
fn reach<M>(hit: &Hit<M>) -> bool {
    let on = &hit.on;
    hit.id.is_some() && matches!(on.role, Role::Button | Role::Switch(_) | Role::Slider | Role::Tab(_) | Role::Item(_) | Role::Link | Role::Input)
        && (on.click.is_some() || on.double.is_some() || on.drag.is_some() || on.typing.is_some() || on.slide.is_some())
}

mod keys {
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0d;
    pub const ESCAPE: u16 = 0x1b;
    pub const SPACE: u16 = 0x20;
    /// Shift, Ctrl, Alt i Win same nic nie znaczą, a „wstecz” i „dalej” przychodzą też z myszy.
    pub fn is_mod(code: u16) -> bool {
        matches!(code, 0x10..=0x12 | 0x14 | 0x5b | 0x5c | 0xa0..=0xa7)
    }
    /// F1-F24 zostają dla widoku.
    pub fn is_f(code: u16) -> bool {
        (0x70..=0x87).contains(&code)
    }
}

impl<V: View> Stage<V> {
    pub fn new(view: V, cx: Cx) -> Self {
        let root = Sheet { id: Id(0), mat: crate::geom::Mat::ID, opacity: 1.0, clip: None, sharp: 1.0, cmds: Vec::new(), kids: Vec::new() };
        Stage { view, cx, root, hits: Vec::new(), said: Vec::new(), hold: None, last: None, tip: Tip::default(), next: None, had: None, fresh: None, gone: None, tabbed: false, mute: false }
    }

    /// Kiedy potrzebna jest następna klatka.
    pub fn due(&self) -> Option<f64> {
        if self.cx.dirty {
            return Some(f64::NEG_INFINITY);
        }
        let tip = self.tip.over.as_ref().filter(|(text, ..)| !self.tip.mute && self.tip.shown.as_ref() != Some(text)).map(|(.., since)| since + self.tip_wait());
        [self.next, tip].into_iter().flatten().reduce(f64::min)
    }

    fn tip_wait(&self) -> f64 {
        if self.tip.shown.is_some() || self.tip.gone > 0.0 && self.cx.now - self.tip.gone < TIP_WARM { TIP_AGAIN } else { TIP_WAIT }
    }

    pub fn frame(&mut self, now: f64) {
        self.cx.motion.now = now;
        self.tell_focus();
        self.cx.dirty = false;
        self.cx.motion.begin(now);
        let tree = self.view.view(&mut self.cx);
        self.next = self.cx.motion.end();
        let Size { w, h } = self.cx.size;
        let placed = arrange(&tree, rect(0.0, 0.0, w, h), &self.cx.gfx.words);
        let focus = self.cx.focus.map(|id| Focus { id, keys: self.cx.keys, active: self.cx.active, ring: self.cx.ring });
        let gone = self.cx.focus.and_then(|id| self.say(id));
        let Scene { root, hits, rolls, said, caret } = build_for(tree, placed, self.cx.ink, self.cx.scale, self.cx.at, focus);
        (self.root, self.hits, self.said, self.cx.caret) = (root, hits, said, caret);
        self.cx.places = self.hits.iter().filter_map(|hit| Some((hit.id?, (hit.bounds(), hit.clip)))).collect();
        self.cx.rolls = rolls.into_iter().map(|(id, seen, all)| (id, (seen, all))).collect();
        // Element z klawiaturą zniknął albo dopiero się pojawił.
        if self.cx.focus.is_some_and(|id| !self.hits.iter().any(|hit| hit.id == Some(id))) {
            (self.cx.focus, self.gone) = (None, gone);
        }
        self.cx.typing = self.typist().is_some();
        if self.cx.focus != self.had || self.fresh.is_some() {
            self.cx.dirty = true;
        }
        // Element mógł wejść pod nieruchomy wskaźnik.
        if self.look() {
            self.cx.dirty = true;
        }
        self.mind_tip();
    }

    /// Mówi polom, które straciło klawiaturę, a które ją dostało.
    fn tell_focus(&mut self) {
        if self.cx.focus != self.had {
            // Pole mogło zniknąć razem z klawiaturą i też ma się o tym dowiedzieć.
            if let Some(say) = self.gone.take().or_else(|| self.say(self.had?)) {
                self.send(say(Input::Blur));
            }
            (self.had, self.fresh) = (self.cx.focus, self.cx.focus);
        }
        if let Some(say) = self.fresh.take().and_then(|id| self.say(id)) {
            self.send(say(Input::Focus { tab: self.tabbed }));
        }
    }

    fn say(&self, id: Id) -> Option<Rc<dyn Fn(Input) -> V::Msg>> {
        self.hits.iter().find(|hit| hit.id == Some(id))?.on.typing.clone()
    }

    /// Pole, do którego idzie tekst.
    fn typist(&self) -> Option<Rc<dyn Fn(Input) -> V::Msg>> {
        self.say(self.cx.focus?)
    }

    fn top(&self, p: Point) -> Option<usize> {
        self.hits.iter().rposition(|hit| hit.holds(p))
    }

    fn chain(&self, from: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(from, |at| self.hits[*at].up)
    }

    fn find<T>(&self, p: Point, what: impl Fn(&On<V::Msg>) -> Option<T>) -> Option<(usize, T)> {
        self.chain(self.top(p)).find_map(|at| Some((at, what(&self.hits[at].on)?)))
    }

    /// Sprawdza, co jest pod wskaźnikiem. Zwraca, czy się zmieniło.
    fn look(&mut self) -> bool {
        let top = self.cx.pointer.and_then(|p| self.top(p));
        let now: Vec<Id> = self.chain(top).filter_map(|at| self.hits[at].id).collect();
        if now == self.cx.hover {
            return false;
        }
        let old = std::mem::replace(&mut self.cx.hover, now);
        let mut messages = Vec::new();
        for hit in &self.hits {
            let Some(id) = hit.id else { continue };
            match (old.contains(&id), self.cx.hover.contains(&id)) {
                (true, false) => messages.extend(hit.on.leave.clone()),
                (false, true) => messages.extend(hit.on.enter.clone()),
                _ => {}
            }
        }
        messages.into_iter().for_each(|m| self.send(m));
        true
    }

    fn mind_tip(&mut self) {
        let now = self.cx.now;
        let found = self.cx.pointer.filter(|_| self.hold.is_none()).and_then(|p| self.find(p, |on| on.tip.clone())).map(|(at, text)| (text, self.hits[at].bounds()));
        match (&mut self.tip.over, found) {
            (Some((text, place, _)), Some((new, here))) if *text == new => *place = here,
            (over, Some((text, here))) => {
                // Ten sam przycisk zmienił treść, na przykład na „Skopiowano”: podpowiedź zmienia się od razu.
                let same = over.as_ref().is_some_and(|(_, was, _)| *was == here);
                let since = if same && self.tip.shown.is_some() { f64::NEG_INFINITY } else { now };
                *over = Some((text, here, since));
                self.tip.mute &= same;
            }
            (over, None) => {
                *over = None;
                self.tip.mute = false;
                if self.tip.shown.take().is_some() {
                    self.tip.gone = now;
                    self.cx.orders.push(Order::Tip(None));
                }
            }
        }
        let wait = self.tip_wait();
        if let Some((text, place, since)) = &self.tip.over {
            if !self.tip.mute && self.tip.shown.as_ref() != Some(text) && now - since >= wait {
                self.tip.shown = Some(text.clone());
                self.cx.orders.push(Order::Tip(Some((text.clone(), *place))));
            }
        }
    }

    pub fn send(&mut self, message: V::Msg) {
        self.view.update(message, &mut self.cx);
        self.cx.dirty = true;
    }

    pub fn cursor(&self) -> Cursor {
        let Some(p) = self.cx.pointer else { return Cursor::Arrow };
        self.find(p, |on| (on.cursor != Cursor::Arrow).then_some(on.cursor)).map_or(Cursor::Arrow, |found| found.1)
    }

    /// Czy w tym miejscu jest sama belka tytułu.
    pub fn gripped(&self, p: Point) -> bool {
        self.top(p).is_some_and(|at| self.hits[at].on.grip)
    }

    /// Czy w tym miejscu jest coś, co łapie wskaźnik.
    pub fn solid(&self, p: Point) -> bool {
        self.top(p).is_some()
    }

    fn drag_to(&mut self, p: Point, last: impl Fn(f32, f32, Rect) -> Drag) {
        let Some(hold) = &self.hold else { return };
        let Some(hit) = hold.id.and_then(|id| self.hits.iter().find(|hit| hit.id == Some(id))) else { return };
        let Some(pull) = hit.on.drag.clone() else { return };
        let b = hit.bounds();
        let message = pull(last(p.x - b.x, p.y - b.y, b));
        self.send(message);
    }

    fn let_go(&mut self) {
        self.drag_to(self.cx.pointer.unwrap_or_default(), |_, _, _| Drag::Lost);
        self.hold = None;
        if self.cx.held.take().is_some() {
            self.cx.dirty = true;
        }
    }

    pub fn pointer(&mut self, what: Pointer, now: f64) {
        self.cx.motion.now = now;
        match what {
            Pointer::Move(p) => {
                self.cx.pointer = Some(p);
                if let Some(hold) = &mut self.hold {
                    let (dx, dy) = (p.x - hold.from.x, p.y - hold.from.y);
                    hold.moved |= dx.hypot(dy) > SLACK;
                    self.drag_to(p, move |x, y, b| Drag::Move { x, y, w: b.w, h: b.h, dx, dy });
                }
                if self.look() || self.find(p, |on| on.follow.then_some(())).is_some() {
                    self.cx.dirty = true;
                }
                self.cx.dirty |= self.view.moved(Some(p), &mut self.cx);
                self.mind_tip();
            }
            Pointer::Leave => {
                self.cx.pointer = None;
                if self.look() {
                    self.cx.dirty = true;
                }
                self.cx.dirty |= self.view.moved(None, &mut self.cx);
                self.mind_tip();
            }
            Pointer::Down(button, p) => {
                // Drugi przycisk tylko przerywa to, co trzyma pierwszy. Ten sam wciśnięty znowu znaczy, że puszczenie przepadło.
                if let Some(first) = self.hold.as_ref().map(|hold| hold.button) {
                    self.let_go();
                    if first != button {
                        return;
                    }
                }
                self.cx.pointer = Some(p);
                self.look();
                self.tip.hush(now, &mut self.cx.orders);
                if button != Button::Middle {
                    let near = self.chain(self.top(p)).find(|at| reach(&self.hits[*at])).and_then(|at| self.hits[at].id);
                    (self.cx.focus, self.cx.keys, self.tabbed) = (near, false, false);
                    self.cx.typing = self.typist().is_some();
                }
                // Trzyma się ten element, który odpowie po puszczeniu, a nie to, co na nim leży.
                let id = self.find(p, |on| match button {
                    Button::Left => (on.click.is_some() || on.double.is_some() || on.drag.is_some()).then_some(()),
                    Button::Right => on.context.is_some().then_some(()),
                    Button::Middle => on.middle.is_some().then_some(()),
                }).and_then(|(at, _)| self.hits[at].id);
                self.hold = Some(Hold { id, button, from: p, moved: false });
                if button == Button::Left {
                    self.cx.held = id;
                    self.drag_to(p, |x, y, b| Drag::Down { x, y, w: b.w, h: b.h });
                }
                self.cx.dirty = true;
            }
            Pointer::Up(button, p) => {
                self.cx.pointer = Some(p);
                self.look();
                let Some(hold) = self.hold.take_if(|hold| hold.button == button) else { return };
                self.cx.held = None;
                self.cx.dirty = true;
                let pulled = hold.id.and_then(|id| self.hits.iter().find(|hit| hit.id == Some(id))).and_then(|hit| hit.on.drag.clone()).filter(|_| button == Button::Left);
                let drags = pulled.is_some();
                if let Some(pull) = pulled {
                    self.send(pull(Drag::Up { moved: hold.moved }));
                }
                // Kliknięcie musi się skończyć tam, gdzie się zaczęło.
                if drags && hold.moved {
                    return;
                }
                let twice = button == Button::Left && self.last.is_some_and(|(id, at)| id == hold.id && now - at < TWICE);
                let found = self.find(p, |on| match button {
                    Button::Left if twice && on.double.is_some() => on.double.clone(),
                    Button::Left => on.click.clone(),
                    Button::Right => on.context.clone(),
                    Button::Middle => on.middle.clone(),
                });
                if button == Button::Left {
                    self.last = (!twice).then_some((hold.id, now));
                }
                if let Some((at, message)) = found {
                    if self.hits[at].id == hold.id {
                        self.send(message);
                    }
                }
            }
            Pointer::Wheel(notches, p) => {
                self.cx.pointer = Some(p);
                self.tip.hush(now, &mut self.cx.orders);
                if let Some((_, turn)) = self.find(p, |on| on.wheel.clone()) {
                    self.send(turn(notches));
                }
            }
            Pointer::Across(notches, p) => {
                self.cx.pointer = Some(p);
                self.tip.hush(now, &mut self.cx.orders);
                self.look();
                self.cx.dirty |= self.view.across(notches, &mut self.cx);
            }
            Pointer::Lost => self.let_go(),
        }
    }

    pub fn key(&mut self, key: Key, now: f64) -> bool {
        self.cx.motion.now = now;
        // Klawisze dostaje tylko okno, które ma klawiaturę.
        self.cx.active = true;
        match &key {
            Key::Typed(_) if std::mem::take(&mut self.mute) => return true,
            Key::Typed(_) => {}
            Key::Down(code, mods) => {
                self.mute = false;
                if !keys::is_mod(*code) && !mods.ctrl && !mods.alt && !std::mem::replace(&mut self.cx.keys, true) && self.cx.focus.is_some() {
                    self.cx.dirty = true;
                }
            }
        }
        self.cx.typing = self.typist().is_some();
        let used = self.view.key(key.clone(), &mut self.cx) || self.own_key(key);
        self.cx.dirty |= used;
        used
    }

    /// Klawisz, którego nie chciał widok.
    fn own_key(&mut self, key: Key) -> bool {
        if let Key::Down(keys::TAB, mods) = key {
            return !mods.ctrl && !mods.alt && self.tab(mods.shift);
        }
        if let Some(say) = self.typist() {
            if matches!(key, Key::Down(code, _) if code == keys::ESCAPE || keys::is_mod(code) || keys::is_f(code)) {
                return false;
            }
            self.send(say(Input::Key(key)));
            return true;
        }
        let Key::Down(code @ (keys::ENTER | keys::SPACE), Mods { ctrl: false, alt: false, .. }) = key else { return false };
        let Some(message) = self.cx.focus.and_then(|id| self.hits.iter().find(|hit| hit.id == Some(id) && reach(hit))).and_then(|hit| hit.on.click.clone()) else { return false };
        self.mute = code == keys::SPACE;
        // Przytrzymany klawisz nie klika w kółko.
        if !self.cx.again {
            self.send(message);
        }
        true
    }

    /// Przechodzi do następnego elementu, a za ostatnim zaczyna od początku.
    fn tab(&mut self, back: bool) -> bool {
        // Element, który Tab omija, liczy się tylko jako miejsce, z którego się rusza.
        let all: Vec<Id> = self.hits.iter().filter(|hit| reach(hit) && (!hit.on.skip || hit.id == self.cx.focus)).filter_map(|hit| hit.id).collect();
        if all.is_empty() {
            return false;
        }
        let here = self.cx.focus.and_then(|id| all.iter().position(|one| *one == id));
        let next = match (here, back) {
            (Some(at), false) => (at + 1) % all.len(),
            (Some(at), true) => (at + all.len() - 1) % all.len(),
            (None, false) => 0,
            (None, true) => all.len() - 1,
        };
        self.reach(all[next]);
        self.tabbed = true;
        true
    }

    fn reach(&mut self, id: Id) {
        (self.cx.keys, self.tabbed) = (true, false);
        self.cx.focus(id);
        self.view.focused(id, &mut self.cx);
    }

    /// Okno dostało albo straciło klawiaturę.
    pub fn focus(&mut self, has: bool, now: f64) {
        self.cx.motion.now = now;
        self.cx.active = has;
        self.view.focus(has, &mut self.cx);
        self.cx.dirty = true;
    }

    /// Od teraz ktoś okno widzi albo już nikt.
    pub fn watched(&mut self, on: bool, now: f64) {
        self.cx.motion.now = now;
        self.view.watched(on, &mut self.cx);
        self.cx.dirty = true;
    }

    /// Tekst, który człowiek dopiero układa w IME; pusty kończy układanie. `caret` liczy się w znakach UTF-16.
    pub fn compose(&mut self, text: String, caret: u32, now: f64) -> bool {
        self.cx.motion.now = now;
        let Some(say) = self.typist() else { return false };
        self.send(say(Input::Compose { text, caret }));
        true
    }

    /// Pliki nad oknem albo upuszczone.
    pub fn carry(&mut self, drop: &Drop, now: f64) -> Effect {
        self.cx.motion.now = now;
        self.cx.dirty = true;
        self.view.drop(drop, &mut self.cx)
    }

    /// Treść tego pola jest tajna.
    pub(crate) fn hidden(&self) -> bool {
        self.cx.focus.is_some_and(|id| self.hits.iter().any(|hit| hit.id == Some(id) && hit.on.secret))
    }

    /* ---- dla prób i dla czytnika ekranu ---- */

    /// Napisy widoczne na ekranie, w kolejności rysowania.
    pub fn said(&self) -> impl Iterator<Item = &str> {
        self.said.iter().map(|(text, _)| text.as_str())
    }

    /// Te same napisy razem z miejscami.
    pub fn texts(&self) -> impl Iterator<Item = (&str, Rect)> {
        self.said.iter().map(|(text, r)| (text.as_str(), *r))
    }

    pub fn place_of(&self, words: &str) -> Option<Rect> {
        self.said.iter().find(|(text, _)| text == words).map(|(_, r)| *r)
    }

    /// Elementy, które mają rolę: nazwa, wartość i miejsce.
    pub fn roles(&self) -> impl Iterator<Item = (Option<Id>, Role, &str, Option<&str>, Rect)> {
        self.hits.iter().filter(|hit| hit.on.role != Role::None).map(|hit| (hit.id, hit.on.role, hit.on.name.as_deref().unwrap_or(""), hit.on.value.as_deref(), hit.bounds()))
    }

    /// Klucze elementów z rolą i ich miejsca na liście. Bez nazwy rozpoznaje je po tym, co mówią.
    fn keyed(&self) -> Vec<(u64, usize)> {
        let mut seen = HashMap::new();
        self.hits.iter().enumerate().filter(|(_, hit)| hit.on.role != Role::None).map(|(at, hit)| {
            let base = hit.id.map_or_else(|| crate::mix(&[0x0b1ec7, crate::hash(hit.on.name.as_deref().unwrap_or("").as_bytes())]), |id| id.0);
            let again = seen.entry(base).and_modify(|n| *n += 1).or_insert(0u64);
            (if *again == 0 { base } else { crate::mix(&[base, *again]) }, at)
        }).collect()
    }

    /// Wszystko, co okno mówi czytnikowi ekranu.
    pub fn items(&self) -> Vec<Item> {
        let keyed = self.keyed();
        let spot: HashMap<usize, usize> = keyed.iter().enumerate().map(|(i, (_, at))| (*at, i)).collect();
        let window = rect(0.0, 0.0, self.cx.size.w, self.cx.size.h);
        keyed.iter().map(|(key, at)| {
            let hit = &self.hits[*at];
            let on = &hit.on;
            let place = hit.bounds();
            let name = on.name.clone().filter(|name| !name.is_empty()).or_else(|| on.tip.clone()).unwrap_or_default();
            Item {
                key: *key,
                up: self.chain(hit.up).find_map(|up| spot.get(&up).copied()),
                role: on.role,
                help: on.tip.clone().filter(|tip| *tip != name),
                name,
                value: on.value.clone().filter(|_| !on.secret),
                range: on.range,
                place,
                seen: place.cut(&hit.clip.unwrap_or(window)).cut(&window),
                press: on.click.is_some(),
                write: on.typing.is_some(),
                slide: on.slide.is_some(),
                reach: reach(hit),
                secret: on.secret,
            }
        }).collect()
    }

    /// Klucz elementu, który ma klawiaturę.
    pub fn focus_key(&self) -> Option<u64> {
        let id = self.cx.focus?;
        self.keyed().into_iter().find(|(_, at)| self.hits[*at].id == Some(id)).map(|(key, _)| key)
    }

    /// Klucz tego, co leży na wierzchu w tym miejscu okna.
    pub fn key_at(&self, p: Point) -> Option<u64> {
        let keyed = self.keyed();
        self.chain(self.top(p)).find_map(|at| keyed.iter().find(|(_, one)| *one == at).map(|(key, _)| *key))
    }

    /// Robi to, o co prosi czytnik ekranu.
    pub fn act(&mut self, key: u64, deed: Deed, now: f64) -> bool {
        self.cx.motion.now = now;
        let Some(at) = self.keyed().into_iter().find(|(one, _)| *one == key).map(|(_, at)| at) else { return false };
        let hit = &self.hits[at];
        let message = match deed {
            Deed::Press => hit.on.click.clone(),
            Deed::Write(text) => hit.on.typing.as_ref().map(|say| say(Input::Write(text))),
            Deed::Slide(to) => hit.on.slide.as_ref().map(|slide| slide(to)),
            Deed::Focus => {
                let id = hit.id.filter(|_| reach(hit));
                if let Some(id) = id {
                    self.reach(id);
                }
                return id.is_some();
            }
        };
        let Some(message) = message else { return false };
        self.send(message);
        true
    }

    /// Kliknięcie bez wskaźnika: z czytnika ekranu albo z klawiatury.
    pub fn press(&mut self, id: impl Into<Id>, now: f64) -> bool {
        self.cx.motion.now = now;
        let id = id.into();
        let Some(message) = self.hits.iter().find(|hit| hit.id == Some(id)).and_then(|hit| hit.on.click.clone()) else { return false };
        self.send(message);
        true
    }

    pub fn shot(&self) -> Picture {
        self.cx.gfx.picture(self.cx.size, self.cx.scale, &self.root.flat(), self.cx.wall.as_deref()).expect("malowanie na obrazku")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{color::rgb, curve::TOUCH, geom::pt, node::*};

    #[derive(Clone, PartialEq, Debug)]
    enum Msg {
        Click(usize),
        Twice,
        Turn(f32),
        Pull(Drag),
        Enter(usize),
        Leave(usize),
    }

    #[derive(Default)]
    struct Board(Vec<Msg>);

    impl View for Board {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            row((0..3).map(|i| {
                let glow = { let over = cx.hovered(i); cx.on((i, "glow"), over, TOUCH) };
                blank().id(i).size(20.0, 20.0).fill(rgb(0xff0000).fade(glow)).click(Msg::Click(i)).enter(Msg::Enter(i)).leave(Msg::Leave(i)).tip(format!("Pole {i}")).kid(blank().size(5.0, 5.0))
            })).gap(10.0).id("all").wheel(Msg::Turn).align(Side::Start)
                .kid(blank().id("slider").size(20.0, 20.0).drag(Msg::Pull))
                .kid(blank().id("file").size(20.0, 20.0).click(Msg::Click(9)).double(Msg::Twice))
        }
        fn update(&mut self, m: Msg, _: &mut Cx) {
            self.0.push(m);
        }
        fn across(&mut self, notches: f32, cx: &mut Cx) -> bool {
            self.0.extend(cx.hovered("all").then_some(Msg::Turn(notches * 100.0)));
            true
        }
    }

    fn stage() -> Stage<Board> {
        let mut stage = Stage::new(Board::default(), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 200.0, h: 40.0 }, 1.0));
        stage.frame(0.0);
        stage
    }
    fn click(s: &mut Stage<Board>, p: Point, now: f64) {
        s.pointer(Pointer::Down(Button::Left, p), now);
        s.pointer(Pointer::Up(Button::Left, p), now + 20.0);
        s.frame(now + 20.0);
    }

    #[test]
    fn a_wheel_turned_sideways_reaches_the_view_and_not_the_usual_wheel() {
        let mut s = stage();
        s.pointer(Pointer::Across(-0.5, pt(35.0, 5.0)), 10.0);
        assert!(s.view.0.contains(&Msg::Turn(-50.0)) && !s.view.0.contains(&Msg::Turn(-0.5)) && s.due() == Some(f64::NEG_INFINITY));
    }

    #[test]
    fn another_button_ends_what_the_first_one_holds() {
        let (mut s, on) = (stage(), pt(95.0, 5.0));
        s.pointer(Pointer::Down(Button::Left, on), 10.0);
        s.pointer(Pointer::Down(Button::Right, pt(35.0, 5.0)), 20.0);
        s.pointer(Pointer::Up(Button::Right, pt(35.0, 5.0)), 30.0);
        s.pointer(Pointer::Up(Button::Left, on), 40.0);
        let pulls = |s: &mut Stage<Board>| std::mem::take(&mut s.view.0).into_iter().filter_map(|m| if let Msg::Pull(drag) = m { Some(drag) } else { None }).collect::<Vec<_>>();
        assert!(matches!(pulls(&mut s)[..], [Drag::Down { .. }, Drag::Lost]));
        // Tak samo, gdy puszczenie przepadło.
        s.pointer(Pointer::Down(Button::Left, on), 50.0);
        s.pointer(Pointer::Down(Button::Left, on), 60.0);
        assert!(matches!(pulls(&mut s)[..], [Drag::Down { .. }, Drag::Lost, Drag::Down { .. }]));
    }

    #[test]
    fn a_field_that_disappears_hears_that_it_lost_the_keyboard() {
        struct Row(bool, Vec<Input>);
        impl View for Row {
            type Msg = Input;
            fn view(&mut self, _: &mut Cx) -> Node<Input> {
                row([]).kids(self.0.then(|| blank().id("name").size(20.0, 20.0).typing(|input| input)))
            }
            fn update(&mut self, m: Input, _: &mut Cx) {
                self.1.push(m);
            }
        }
        let mut s = Stage::new(Row(true, Vec::new()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 40.0, h: 20.0 }, 1.0));
        s.frame(0.0);
        s.cx.focus("name");
        s.frame(10.0);
        assert_eq!(std::mem::take(&mut s.view.1), [Input::Focus { tab: false }]);
        s.view.0 = false;
        (2..5).for_each(|i| s.frame(i as f64 * 10.0));
        assert_eq!(s.view.1, [Input::Blur]);
        assert!(!s.cx.typing());
    }

    #[test]
    fn a_click_reaches_the_thing_it_started_on() {
        let mut s = stage();
        s.pointer(Pointer::Move(pt(5.0, 5.0)), 1.0);
        assert_eq!(s.view.0, [Msg::Enter(0)]);
        s.view.0.clear();
        click(&mut s, pt(2.0, 2.0), 2.0);
        assert_eq!(s.view.0, [Msg::Click(0)], "dziecko bez nazwy oddaje kliknięcie rodzicowi");
        s.view.0.clear();
        s.pointer(Pointer::Down(Button::Left, pt(5.0, 5.0)), 100.0);
        s.pointer(Pointer::Move(pt(35.0, 5.0)), 110.0);
        s.pointer(Pointer::Up(Button::Left, pt(35.0, 5.0)), 120.0);
        assert_eq!(s.view.0, [Msg::Leave(0), Msg::Enter(1)], "puszczone gdzie indziej nic nie robi");
        s.pointer(Pointer::Wheel(1.0, pt(35.0, 5.0)), 130.0);
        assert_eq!(s.view.0.last(), Some(&Msg::Turn(1.0)), "kółko idzie do rodzica");
    }

    #[test]
    fn hovering_lights_up_and_then_the_program_sleeps() {
        let mut s = stage();
        assert_eq!(s.due(), None);
        s.pointer(Pointer::Move(pt(5.0, 5.0)), 100.0);
        s.frame(100.0);
        assert!(s.due().is_some_and(|due| due <= 100.0));
        s.frame(400.0);
        let red = s.shot().data[(10 * 200 + 10) * 4 + 2];
        assert_eq!((red, s.cx.hovered(0usize), s.cx.hovered("all")), (255, true, true));
        assert_eq!(s.due(), Some(520.0), "zostało tylko czekanie na podpowiedź");
    }

    #[test]
    fn only_what_follows_the_pointer_draws_every_move() {
        struct Eyes;
        impl View for Eyes {
            type Msg = ();
            fn view(&mut self, _: &mut Cx) -> Node<()> {
                row([blank().id("eyes").size(20.0, 20.0).follow(), blank().id("still").size(20.0, 20.0)])
            }
            fn update(&mut self, _: (), _: &mut Cx) {}
        }
        let mut s = Stage::new(Eyes, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 40.0, h: 20.0 }, 1.0));
        s.frame(0.0);
        for (x, due) in [(5.0, Some(f64::NEG_INFINITY)), (25.0, None)] {
            s.pointer(Pointer::Move(pt(x, 10.0)), 1.0);
            s.frame(1.0);
            assert_eq!(s.due(), None, "nieruchomy wskaźnik nie prosi o nic");
            s.pointer(Pointer::Move(pt(x + 1.0, 10.0)), 2.0);
            assert_eq!(s.due(), due);
        }
    }

    #[test]
    fn a_tip_waits_and_the_next_one_does_not() {
        let mut s = stage();
        s.pointer(Pointer::Move(pt(5.0, 5.0)), 0.0);
        s.frame(100.0);
        assert!(s.cx.orders.is_empty());
        s.frame(500.0);
        assert_eq!(s.cx.orders, [Order::Tip(Some(("Pole 0".into(), rect(0.0, 0.0, 20.0, 20.0))))]);
        s.cx.orders.clear();
        s.pointer(Pointer::Move(pt(35.0, 5.0)), 510.0);
        assert_eq!(s.due(), Some(f64::NEG_INFINITY));
        s.frame(605.0);
        assert!(matches!(&s.cx.orders[..], [Order::Tip(Some((text, _)))] if text == "Pole 1"));
        s.cx.orders.clear();
        s.pointer(Pointer::Down(Button::Left, pt(35.0, 5.0)), 520.0);
        s.pointer(Pointer::Up(Button::Left, pt(35.0, 5.0)), 540.0);
        s.frame(2000.0);
        assert_eq!(s.cx.orders, [Order::Tip(None)], "po kliknięciu nie wraca");
    }

    #[test]
    fn a_part_speaks_in_the_words_of_the_whole() {
        struct Whole(Vec<String>);
        impl View for Whole {
            type Msg = String;
            fn view(&mut self, _: &mut Cx) -> Node<String> {
                let part: Node<usize> = row([blank().id("in").size(20.0, 20.0).click(3).wheel(|by| by as usize)]);
                row([part.map(|n| format!("część {n}"))]).align(Side::Start)
            }
            fn update(&mut self, m: String, _: &mut Cx) {
                self.0.push(m);
            }
        }
        let mut s = Stage::new(Whole(Vec::new()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 40.0, h: 40.0 }, 1.0));
        s.frame(0.0);
        s.pointer(Pointer::Down(Button::Left, pt(5.0, 5.0)), 1.0);
        s.pointer(Pointer::Up(Button::Left, pt(5.0, 5.0)), 2.0);
        s.pointer(Pointer::Wheel(2.0, pt(5.0, 5.0)), 3.0);
        assert_eq!(s.view.0, ["część 3", "część 2"]);
    }

    #[test]
    fn a_view_can_follow_every_move() {
        #[derive(Default)]
        struct Trail(Vec<(Option<f32>, bool)>);
        impl View for Trail {
            type Msg = ();
            fn view(&mut self, _: &mut Cx) -> Node<()> {
                row([blank().id("in").size(20.0, 20.0)]).align(Side::Start)
            }
            fn update(&mut self, _: (), _: &mut Cx) {}
            fn moved(&mut self, at: Option<Point>, cx: &mut Cx) -> bool {
                self.0.push((at.map(|p| p.x), cx.hovered("in")));
                at.is_some_and(|p| p.x > 10.0)
            }
        }
        let mut s = Stage::new(Trail::default(), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 40.0, h: 40.0 }, 1.0));
        s.frame(0.0);
        s.pointer(Pointer::Move(pt(5.0, 5.0)), 1.0);
        s.frame(1.0);
        s.pointer(Pointer::Move(pt(6.0, 5.0)), 2.0);
        assert_eq!(s.due(), None, "nic się nie zmieniło i widok o nic nie prosi");
        s.pointer(Pointer::Move(pt(15.0, 5.0)), 3.0);
        assert!(s.due().is_some());
        s.pointer(Pointer::Leave, 4.0);
        assert_eq!(s.view.0, [(Some(5.0), true), (Some(6.0), true), (Some(15.0), true), (None, false)]);
    }

    #[test]
    fn dragging_and_double_clicking() {
        let mut s = stage();
        s.pointer(Pointer::Down(Button::Left, pt(95.0, 5.0)), 0.0);
        s.pointer(Pointer::Move(pt(130.0, 50.0)), 10.0);
        s.pointer(Pointer::Up(Button::Left, pt(130.0, 50.0)), 20.0);
        assert_eq!(s.view.0, [
            Msg::Pull(Drag::Down { x: 5.0, y: 5.0, w: 20.0, h: 20.0 }),
            Msg::Pull(Drag::Move { x: 40.0, y: 50.0, w: 20.0, h: 20.0, dx: 35.0, dy: 45.0 }),
            Msg::Pull(Drag::Up { moved: true }),
        ]);
        s.view.0.clear();
        click(&mut s, pt(125.0, 5.0), 100.0);
        click(&mut s, pt(125.0, 5.0), 300.0);
        click(&mut s, pt(125.0, 5.0), 400.0);
        assert_eq!(s.view.0, [Msg::Click(9), Msg::Twice, Msg::Click(9)]);
    }

    /* ---- klawiatura ---- */

    const TAB: Key = Key::Down(0x09, Mods { ctrl: false, shift: false, alt: false });
    const BACK_TAB: Key = Key::Down(0x09, Mods { ctrl: false, shift: true, alt: false });
    const ENTER: Key = Key::Down(0x0d, Mods { ctrl: false, shift: false, alt: false });
    const SPACE: Key = Key::Down(0x20, Mods { ctrl: false, shift: false, alt: false });

    /// Przyciski w liście, którą widok przewija do tego, na który przeszedł Tab.
    #[derive(Default)]
    struct Desk {
        done: Vec<String>,
        shut: bool,
        eats: bool,
        skips: bool,
        scroll: f32,
        went: usize,
        field: crate::field::Field,
    }

    #[derive(Clone, PartialEq, Debug)]
    enum Hit {
        Press(usize),
        Slide(f32),
        Say(Input),
    }

    impl View for Desk {
        type Msg = Hit;
        fn view(&mut self, cx: &mut Cx) -> Node<Hit> {
            let field = self.field.node(cx, &Default::default(), Hit::Say).h(20.0).role(Role::Input, "Szukaj");
            let plate = |i: usize| blank().id(i).size(60.0, 30.0).round(8.0).click(Hit::Press(i));
            column([
                blank().id("mute").h(10.0).click(Hit::Press(90)),
                column([
                    plate(0).role(Role::Button, "Zero").when(self.shut, Node::off),
                    plate(1).role(Role::Switch(true), "Jeden").ring(Ring::Inside(rgb(0x00ff00))),
                    text("Napis").role(Role::Heading, "Napis"),
                    plate(2).role(Role::Item(false), "Dwa").tip("Drugi"),
                    plate(3).role(Role::Button, "Trzy").kid(blank().role(Role::Image, "Obrazek").size(5.0, 5.0)).when(self.skips, Node::skip),
                ]).id("list").h(70.0).scroll(0.0, self.scroll),
                field,
                blank().id("level").h(10.0).role(Role::Slider, "Głośność").range(40.0, 0.0, 100.0).slide(Hit::Slide),
            ]).gap(4.0)
        }
        fn update(&mut self, m: Hit, cx: &mut Cx) {
            match m {
                Hit::Say(input) => drop(self.field.take(input, cx)),
                Hit::Press(3) => self.field.focus(cx),
                m => self.done.push(format!("{m:?}")),
            }
        }
        fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
            self.eats && matches!(key, Key::Down(0x0d, _)) && !cx.typing()
        }
        fn focused(&mut self, id: Id, cx: &mut Cx) {
            self.went += 1;
            self.scroll += cx.reveal(id, "list").1 * (cx.place(id).is_some_and(|r| r.w == 60.0) as u8 as f32);
        }
    }

    fn desk() -> Stage<Desk> {
        let mut s = Stage::new(Desk::default(), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 160.0 }, 1.0));
        s.frame(0.0);
        s
    }

    fn keys(s: &mut Stage<Desk>, keys: &[&Key]) {
        for key in keys {
            s.key((*key).clone(), 10.0);
            s.frame(10.0);
        }
    }

    #[test]
    fn tab_goes_round_everything_that_can_be_used() {
        let mut s = desk();
        assert_eq!((s.cx.focus_id(), s.due()), (None, None));
        let field = s.view.field.id();
        let all: Vec<Id> = [0usize, 1, 2, 3].map(Id::from).into_iter().chain([field, "level".into()]).collect();
        for id in all.iter().chain(&all[..1]) {
            keys(&mut s, &[&TAB]);
            assert_eq!(s.cx.focus_id(), Some(*id));
        }
        keys(&mut s, &[&BACK_TAB, &BACK_TAB]);
        assert_eq!(s.cx.focus_id(), Some(field));
        keys(&mut s, &[&BACK_TAB]);
        let (list, item) = (s.cx.place("list").unwrap(), s.cx.place(3usize).unwrap());
        assert!(item.y >= list.y && item.bottom() <= list.bottom() + 0.01, "lista przewinęła się do niego: {item:?} {list:?}");
        assert_eq!(s.view.went, 10);
        // Element, który zniknął, oddaje klawiaturę.
        keys(&mut s, &[&TAB, &TAB, &TAB]);
        assert!(s.cx.focused(0usize));
        s.view.shut = true;
        s.frame(20.0);
        assert_eq!(s.cx.focus_id(), None);
        s.frame(21.0);
        assert_eq!(s.due(), None);
    }

    #[test]
    fn enter_and_space_press_what_has_the_keyboard() {
        let mut s = desk();
        assert!(!s.key(ENTER, 1.0), "nikt nie ma klawiatury");
        keys(&mut s, &[&TAB, &ENTER, &TAB, &SPACE]);
        assert_eq!(s.view.done, ["Press(0)", "Press(1)"]);
        s.cx.again = true;
        keys(&mut s, &[&ENTER, &SPACE]);
        assert_eq!(s.view.done.len(), 2, "przytrzymany nie klika w kółko");
        s.cx.again = false;
        s.view.eats = true;
        keys(&mut s, &[&ENTER]);
        assert_eq!(s.view.done.len(), 2, "widok ma pierwszeństwo");
        assert!(!s.key(Key::Down(0x28, Mods::default()), 11.0), "strzałki zostają dla widoku");
        // Spacja, która przeniosła klawiaturę do pola, nie jest jego pierwszą literą.
        keys(&mut s, &[&TAB, &TAB, &SPACE, &Key::Typed(" ".into()), &Key::Typed("a".into())]);
        assert_eq!(s.view.field.text(), "a");
        assert!(s.cx.typing());
        keys(&mut s, &[&TAB, &BACK_TAB]);
        assert_eq!(s.view.field.chosen(), "a", "Tab zaznacza treść pola");
        assert!(!s.key(Key::Down(0x1b, Mods::default()), 12.0), "Escape nie należy do pola");
    }

    #[test]
    fn the_ring_shows_only_after_keys() {
        let lines = |s: &Stage<Desk>| s.root.flat().iter().filter_map(|cmd| match cmd {
            crate::gfx::Cmd::Line(crate::gfx::Shape::Box(r, round), paint, pen) if pen.width == 2.0 => Some((*r, round[0], paint.clone())),
            _ => None,
        }).collect::<Vec<_>>();
        let mut s = desk();
        let p = s.cx.place(0usize).unwrap().center();
        s.pointer(Pointer::Down(Button::Left, p), 1.0);
        s.pointer(Pointer::Up(Button::Left, p), 1.0);
        s.focus(true, 1.0);
        s.frame(1.0);
        assert!(s.cx.focused(0usize) && !s.cx.ringed(0usize) && lines(&s).is_empty());
        keys(&mut s, &[&BACK_TAB, &TAB]);
        let r = s.cx.place(0usize).unwrap();
        assert_eq!(lines(&s), [(r.grow(1.0), 9.0, s.cx.ring.into())]);
        assert!(s.cx.ringed(0usize));
        keys(&mut s, &[&TAB]);
        let r = s.cx.place(1usize).unwrap();
        assert_eq!(lines(&s), [(r.inset(crate::geom::Edges::all(1.0)), 7.0, rgb(0x00ff00).into())]);
        s.focus(false, 2.0);
        s.frame(2.0);
        assert!(lines(&s).is_empty(), "okno bez klawiatury nic nie pokazuje");
        // Pole ma obwódkę także po kliknięciu, a kliknięcie obok ją zabiera.
        s.focus(true, 3.0);
        for (y, count) in [(115.0, 1), (95.0, 1), (150.0, 0)] {
            s.pointer(Pointer::Down(Button::Left, pt(50.0, y)), 3.0);
            s.pointer(Pointer::Up(Button::Left, pt(50.0, y)), 3.0);
            s.frame(3.0);
            let typing = s.cx.typing();
            assert_eq!(lines(&s).len(), typing as usize, "{y} {count}");
        }
    }

    #[test]
    fn what_has_the_keyboard_keeps_it_when_scrolled_away() {
        let mut s = desk();
        keys(&mut s, &[&TAB]);
        s.view.scroll = 90.0;
        s.frame(20.0);
        assert!(s.cx.focused(0usize));
        s.key(ENTER, 21.0);
        assert_eq!(s.view.done, ["Press(0)"]);
        assert!(s.items().iter().find(|item| item.name == "Zero").is_some_and(|item| item.seen.is_empty()));
    }

    #[test]
    fn tab_goes_over_a_list_that_does_not_fit() {
        let mut s = desk();
        s.view.scroll = 90.0;
        s.frame(1.0);
        assert!(s.cx.place(0usize).is_none(), "bez klawiatury nikt nie pamięta tego, czego nie widać");
        s.cx.focus("level");
        s.frame(2.0);
        s.frame(3.0);
        assert!(s.cx.place(0usize).is_some() && s.due().is_none());
        keys(&mut s, &[&TAB]);
        assert_eq!((s.cx.focus_id(), s.view.scroll), (Some(0usize.into()), 0.0), "zaczyna od początku listy, a nie od tego, co widać");
        s.view.skips = true;
        s.frame(11.0);
        keys(&mut s, &[&TAB, &TAB, &TAB]);
        assert!(s.cx.typing(), "trzeci przycisk jest pominięty");
        s.cx.focus_unseen(3usize);
        s.frame(12.0);
        assert!(s.cx.focused(3usize) && !s.cx.ringed(3usize));
        keys(&mut s, &[&BACK_TAB]);
        assert!(s.cx.ringed(2usize));
    }

    #[test]
    fn a_reader_hears_what_is_there_and_uses_it() {
        let mut s = desk();
        let items = s.items();
        assert_eq!(items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Zero", "Jeden", "Napis", "Dwa", "Trzy", "Obrazek", "Szukaj", "Głośność"]);
        let find = |name: &str| items.iter().find(|item| item.name == name).unwrap();
        assert_eq!((items[5].up, find("Dwa").help.as_deref(), find("Napis").reach, find("Szukaj").write), (Some(4), Some("Drugi"), false, true));
        s.frame(1.0);
        assert_eq!(s.items(), items, "klucze są te same w każdej klatce");
        assert!(s.act(find("Jeden").key, Deed::Press, 2.0) && s.act(find("Głośność").key, Deed::Slide(70.0), 2.0) && !s.act(find("Napis").key, Deed::Press, 2.0));
        assert_eq!(s.view.done, ["Press(1)", "Slide(70.0)"]);
        assert!(s.act(find("Dwa").key, Deed::Focus, 3.0));
        s.frame(3.0);
        assert_eq!(s.focus_key(), Some(find("Dwa").key));
        let spot = s.cx.place(1usize).unwrap().center();
        assert_eq!(s.key_at(spot), Some(find("Jeden").key));
        assert_eq!(s.key_at(pt(50.0, 5.0)), None, "bez roli czytnik niczego tam nie widzi");
    }

    #[test]
    fn without_a_name_a_reader_hears_what_is_written() {
        struct Page;
        impl View for Page {
            type Msg = ();
            fn view(&mut self, _: &mut Cx) -> Node<()> {
                let warm = row([text("śnieg"), column([text("−3°"), text("")])]);
                column([warm.role(Role::Text, "").layer(), text("Grudzień").role(Role::Heading, "").tip("Wróć"), blank().role(Role::Button, "").tip("Dalej").id("next")])
            }
            fn update(&mut self, _: (), _: &mut Cx) {}
        }
        let mut s = Stage::new(Page, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0));
        s.frame(0.0);
        let items = s.items();
        assert_eq!(items.iter().map(|item| (item.name.as_str(), item.help.as_deref(), item.reach)).collect::<Vec<_>>(), [("śnieg −3°", None, false), ("Grudzień", Some("Wróć"), false), ("Dalej", None, false)]);
    }
}
