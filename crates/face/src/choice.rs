//! Lista rozwijana: przycisk z obecną nazwą i lista na szkle, którą da się obsłużyć kursorem i klawiaturą.
//!
//! Widok trzyma `Choice` w swoim stanie, stawia `button` w wierszu, a `list` na samym wierzchu okna. Klawisze daje najpierw do `key`,
//! wiadomości do `update`. Wybór przychodzi jako wartość, a ta sama jeszcze raz niczego nie zmienia.

use crate::{
    keys,
    reel::{Reel, Roll},
    theme::{self, Dress},
};
use canvas::{
    color::black,
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat, Rect, Size},
    gfx::Picture,
    layout::measure,
    node::{column, icon, picture, row, stack, text, Drag, Id, Node, Ring, Role},
    stage::{Cx, Key, Mods},
};

const ARROW: &str = r#"<path d="m6 8 4 4 4-4"/>"#;
const TICK: &str = r#"<path d="m4.5 10.5 3.6 3.6 7.4-8"/>"#;
/// Odstęp od przycisku i od brzegu okna.
const GAP: f32 = 6.0;
const EDGE: f32 = 8.0;
const HIGHEST: f32 = 320.0;
const WIDEST: f32 = 360.0;
/// Tyle trwa pisanie jednej nazwy: dwie litery szybko po sobie to początek słowa, a nie dwa skoki.
const TYPING: f64 = 700.0;
const PAGE: isize = 8;

/// Znak przy nazwie.
#[derive(Clone, PartialEq, Debug)]
pub enum Sign {
    /// Nasz własny rysunek w polu 20 × 20.
    Drawn(&'static str),
    Picture(Picture),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Item {
    pub value: String,
    pub name: String,
    pub sign: Option<Sign>,
    pub about: String,
}

/// Sama wartość i nazwa.
pub fn item(value: impl Into<String>, name: impl Into<String>) -> Item {
    Item { value: value.into(), name: name.into(), ..Item::default() }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Przycisk albo wiersz, w którym stoi.
    Press,
    /// Kursor na wierszu listy.
    Point(usize),
    Pick(usize),
    /// Kliknięcie na liście nie zabiera klawiatury przyciskowi.
    Keep,
    Roll(Roll),
}

/// Co lista zrobiła z klawiszem.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Told {
    /// Klawisz był dla niej, więc nikt inny ma go nie dostać.
    pub used: bool,
    pub picked: Option<String>,
}

#[derive(Default)]
pub struct Choice {
    label: String,
    id: Option<Id>,
    items: Vec<Item>,
    now: String,
    /// Przygaszona i nie działa.
    pub off: bool,
    open: bool,
    /// Gdzie stał przycisk, gdy lista się otwarła. Gdy się ruszy, lista się zamyka.
    stood: Option<Rect>,
    active: usize,
    typed: String,
    since: f64,
    reel: Reel,
}

impl Choice {
    pub fn new(label: impl Into<String>) -> Self {
        Choice { label: label.into(), ..Choice::default() }
    }

    /// Nowa zawartość. Gdy zniknęło to, co wybrane, wybrane jest pierwsze. Otwarta lista zostaje otwarta.
    pub fn fill(&mut self, items: Vec<Item>) {
        self.items = items;
        if self.at(&self.now).is_none() {
            self.now = self.items.first().map(|item| item.value.clone()).unwrap_or_default();
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        self.open &= !self.items.is_empty();
    }
    /// Wartość z programu; takiej, której nie ma na liście, nie da się pokazać, więc zostaje pusto.
    pub fn set(&mut self, value: &str) {
        self.now = if self.at(value).is_some() { value.into() } else { String::new() };
    }
    pub fn value(&self) -> &str {
        &self.now
    }
    pub fn items(&self) -> &[Item] {
        &self.items
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn shut(&mut self) {
        self.open = false;
    }

    fn at(&self, value: &str) -> Option<usize> {
        self.items.iter().position(|item| item.value == value)
    }

    fn show(&mut self, cx: &mut Cx) {
        let Some(id) = self.id.filter(|_| !self.open && !self.off && !self.items.is_empty()) else { return };
        (self.open, self.stood) = (true, cx.place(id));
        self.typed.clear();
        self.reel.top();
        self.mark(self.at(&self.now).unwrap_or(0) as isize);
    }

    fn mark(&mut self, index: isize) {
        self.active = index.clamp(0, self.items.len() as isize - 1) as usize;
        if let Some(id) = self.id {
            self.reel.show(id.of("row").of(self.active));
        }
    }

    fn pick(&mut self, index: usize) -> Option<String> {
        self.open = false;
        let item = self.items.get(index).filter(|item| item.value != self.now)?;
        self.now = item.value.clone();
        Some(self.now.clone())
    }

    /// Następna nazwa, która tak się zaczyna. Ta sama litera kilka razy chodzi po kolejnych.
    fn spell(&mut self, letter: &str, now: f64) {
        if now - self.since > TYPING {
            self.typed.clear();
        }
        self.typed.push_str(&letter.to_lowercase());
        self.since = now;
        let first: String = self.typed.chars().take(1).collect();
        let wanted = if self.typed.chars().all(|c| first.starts_with(c)) { first } else { self.typed.clone() };
        let start = self.active + (wanted.chars().count() == 1) as usize;
        let count = self.items.len();
        if let Some(index) = (0..count).map(|step| (start + step) % count).find(|index| self.items[*index].name.to_lowercase().starts_with(&wanted)) {
            self.mark(index as isize);
        }
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<String> {
        let id = self.id?;
        match message {
            Msg::Press if self.open => self.open = false,
            Msg::Press => {
                cx.focus(id);
                self.show(cx);
            }
            Msg::Point(index) => self.active = index,
            Msg::Pick(index) => return self.pick(index),
            Msg::Keep => cx.focus(id),
            Msg::Roll(roll) => {
                cx.focus(id);
                self.reel.update(cx, id.of("list"), roll);
            }
        }
        None
    }

    /// Klawisze, gdy klawiaturę ma przycisk.
    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> Told {
        if self.off || !self.id.is_some_and(|id| cx.focused(id)) {
            return Told::default();
        }
        let used = Told { used: true, picked: None };
        let spelling = self.open && !self.typed.is_empty() && cx.now - self.since < TYPING;
        match key {
            Key::Typed(letter) if letter == " " && !spelling => {}
            Key::Typed(letter) => {
                self.show(cx);
                if self.open {
                    self.spell(letter, cx.now);
                }
            }
            Key::Down(_, Mods { ctrl: true, .. }) => return Told::default(),
            Key::Down(keys::SPACE, _) if spelling => {}
            Key::Down(code, mods) if self.open => {
                let at = self.active as isize;
                match *code {
                    keys::ESCAPE => self.open = false,
                    keys::UP if mods.alt => return Told { picked: self.pick(self.active), ..used },
                    keys::ENTER | keys::SPACE => return Told { picked: self.pick(self.active), ..used },
                    keys::TAB => return Told { used: false, picked: self.pick(self.active) }, // przechodzi dalej jak zwykle
                    keys::DOWN => self.mark(at + 1),
                    keys::UP => self.mark(at - 1),
                    keys::PAGE_DOWN => self.mark(at + PAGE),
                    keys::PAGE_UP => self.mark(at - PAGE),
                    keys::HOME => self.mark(0),
                    keys::END => self.mark(isize::MAX),
                    _ => return Told::default(),
                }
            }
            Key::Down(code @ (keys::ENTER | keys::SPACE | keys::DOWN | keys::UP | keys::HOME | keys::END), _) => {
                self.show(cx);
                match *code {
                    keys::HOME => self.mark(0),
                    keys::END => self.mark(isize::MAX),
                    _ => {}
                }
            }
            _ => return Told::default(),
        }
        used
    }

    fn sign<M>(sign: &Sign) -> Node<M> {
        match sign {
            Sign::Drawn(svg) => icon(svg, 16.0).stroke(1.5),
            Sign::Picture(one) => picture(one.clone(), 16.0, 16.0),
        }
    }

    /// Przycisk z obecną nazwą. `id` musi być jedyne w oknie.
    pub fn button<M: Clone + 'static>(&mut self, cx: &mut Cx, id: impl Into<Id>, message: impl Fn(Msg) -> M) -> Node<M> {
        let (id, theme) = (id.into(), theme::now());
        self.id = Some(id);
        let hot = (cx.hovered(id) || self.open) && !self.off;
        let fill = cx.tint(id.of("fill"), if hot { theme.edge } else { theme.raised }, over(150.0, PLAIN));
        let turn = 180.0 * cx.on(id.of("turn"), self.open, over(250.0, EASE));
        let low = cx.on(id.of("low"), hot && !self.open, over(250.0, EASE));
        let now = self.at(&self.now).map(|at| &self.items[at]);
        let name = now.map_or("", |item| item.name.as_str());
        let arrow = icon(ARROW, 16.0).stroke(1.7).ink(theme.muted).mat(Mat::turn(turn).then(&Mat::shift(0.0, low)));
        row(now.and_then(|item| item.sign.as_ref()).map(|sign| Self::sign(sign).margin(Edges::css(0.0, 1.0, 0.0, 0.0)))).kid(text(name).font(12.5, 400).shrink(1.0).grow(1.0)).kid(arrow)
            .id(id).gap(6.0).h(30.0).max_w(190.0).pad(Edges::css(0.0, 7.0, 0.0, 12.0)).round(15.0).fill(fill).role(Role::Button, self.label.clone()).value(name)
            .when(self.off, |node| node.opacity(0.5)).when(!self.off, |node| node.click(message(Msg::Press)))
    }

    /// Otwarta lista, do położenia na samym wierzchu okna. `card` to miejsce, poza które nie wolno jej wyjść. Zamyka się sama, gdy
    /// przycisk się ruszył, stracił klawiaturę albo okno przestało być używane.
    pub fn list<M: Clone + 'static>(&mut self, cx: &mut Cx, card: Rect, message: impl Fn(Msg) -> M + Clone + 'static) -> Option<Node<M>> {
        let id = self.id.filter(|_| self.open)?;
        let button = cx.place(id);
        // Inna nazwa zmienia tylko szerokość, więc jeden z boków stoi.
        let near = |a: Rect, b: Rect| (a.y - b.y).abs() < 1.0 && ((a.x - b.x).abs() < 1.0 || (a.right() - b.right()).abs() < 1.0);
        let Some(button) = button.filter(|button| !self.off && cx.focused(id) && cx.active() && self.stood.is_none_or(|stood| near(stood, *button))) else {
            self.open = false;
            return None;
        };
        self.stood = Some(button);
        let theme = theme::now();
        let room = card.grow(-EDGE);
        let gutter = self.items.iter().any(|item| item.sign.is_some()); // nazwy stoją równo, także przy tych bez znaku
        let rows = column(self.items.iter().enumerate().map(|(at, item)| {
            let (one, on) = (id.of("row").of(at), item.value == self.now);
            let words = column([text(item.name.clone()).font(12.5, if on { 600 } else { 400 }).line(17.0)]).flex()
                .when(!item.about.is_empty(), |node| node.kid(text(item.about.clone()).font(11.5, 400).line(15.0).ink(theme.muted)));
            let (point, pick, keep) = (message(Msg::Point(at)), message(Msg::Pick(at)), message(Msg::Keep));
            row([icon(TICK, 15.0).stroke(2.1).ink(if on { theme.accent } else { theme.accent.alpha(0.0) })]).when(gutter, |node| node.kid(stack(item.sign.as_ref().map(Self::sign)).size(16.0, 16.0))).kid(words)
                .id(one).gap(8.0).min_h(32.0).pad(Edges::css(5.0, 13.0, 5.0, 8.0)).round(11.0).when(at == self.active, |node| node.fill(theme.raised))
                .enter(point).click(pick).drag(move |_: Drag| keep.clone()).ring(Ring::Off).role(Role::Item(on), item.name.clone())
        }).collect::<Vec<_>>());
        let free = measure(&rows, None, cx.words());
        let wide = (free.w + 10.0).clamp(button.w.min(room.w), WIDEST.min(room.w));
        let high = (measure(&rows, Some(wide - 10.0), cx.words()).h + 10.0).min(HIGHEST);
        let (place, up) = stand(button, room, Size { w: wide, h: high });
        let roll = message.clone();
        let inside = self.reel.node(cx, id.of("list"), rows, move |by| roll(Msg::Roll(by)));
        if cx.place(id.of("list")).is_none() {
            // Dopiero ułożona lista wie, dokąd się przewinąć, żeby od razu było widać wybraną.
            self.reel.top();
            self.reel.show(id.of("row").of(self.active));
            cx.soon();
        }
        let far = cx.enter(id.of("open"), 0.0, 1.0, over(160.0, EASE));
        let small = 0.97 + 0.03 * far;
        let keep = message(Msg::Keep);
        let mat = Mat::scale(small, small).then(&Mat::shift(0.0, (if up { 6.0 } else { -6.0 }) * (1.0 - far)));
        Some(column([inside]).id(id.of("card")).at(place.x, place.y).size(place.w, place.h).pad(Edges::all(5.0)).round(16.0).glassy(&theme).shadow(0.0, 12.0, 34.0, black(0.34)).opacity(far).pivot(0.5, if up { 1.0 } else { 0.0 }).mat(mat)
            .drag(move |_| keep.clone()).solid().layer())
    }
}

/// Pod przyciskiem, a gdy nie ma tam miejsca, nad nim. Zwraca miejsce i czy stoi nad.
fn stand(button: Rect, room: Rect, size: Size) -> (Rect, bool) {
    let (below, above) = (room.bottom() - button.bottom() - GAP, button.y - GAP - room.y);
    let up = size.h > below && above > below;
    // Przycisk zasłonięty do połowy przez przewijanie nie ma obok siebie miejsca; lista zostaje wtedy w karcie.
    let tall = size.h.min((if up { above } else { below }).max(80.0));
    let left = if button.x + size.w > room.right() { button.right() - size.w } else { button.x };
    let top = if up { button.y - GAP - tall } else { button.bottom() + GAP };
    (canvas::geom::rect(left.min(room.right() - size.w).max(room.x), top.min(room.bottom() - tall).max(room.y), size.w, tall), up)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, rect}, gfx::Gfx, stage::{Button, Pointer, Stage, View}};
    use std::rc::Rc;

    #[derive(Clone)]
    enum Told2 {
        One(Msg),
        Two(Msg),
    }
    /// Karta z dwiema listami i czymś do kliknięcia obok.
    struct Card {
        one: Choice,
        two: Choice,
        down: f32,
        picked: Vec<String>,
    }
    impl View for Card {
        type Msg = Told2;
        fn view(&mut self, cx: &mut Cx) -> Node<Told2> {
            let one = self.one.button(cx, "one", Told2::One);
            let two = self.two.button(cx, "two", Told2::Two);
            let page = column([row([one]), row([two])]).gap(8.0).pad(Edges::css(20.0 + self.down, 20.0, 0.0, 200.0));
            let card = rect(0.0, 0.0, cx.size.w, cx.size.h);
            let list = self.one.list(cx, card, Told2::One).or_else(|| self.two.list(cx, card, Told2::Two));
            stack([page]).align(canvas::node::Side::Start).full().kids(list)
        }
        fn update(&mut self, message: Told2, cx: &mut Cx) {
            let picked = match message {
                Told2::One(message) => self.one.update(message, cx),
                Told2::Two(message) => self.two.update(message, cx),
            };
            self.picked.extend(picked);
        }
        fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
            let mut told = self.one.key(&key, cx);
            if told == Told::default() {
                told = self.two.key(&key, cx);
            }
            self.picked.extend(told.picked);
            told.used
        }
    }

    struct Desk(Stage<Card>, f64);
    impl Desk {
        fn open() -> Self {
            let mut one = Choice::new("Odtwarzacz");
            one.fill(vec![Item { about: "Lekki odtwarzacz".into(), sign: Some(Sign::Drawn(TICK)), ..item("aeri", "Aeri") }, item("edge", "Microsoft Edge"), item("chrome", "Chrome"), Item { about: "Bez kart i paska adresu".into(), ..item("own", "Osobne okno") }]);
            one.set("edge");
            let mut two = Choice::new("Głos");
            two.fill((0..30).map(|i| item(format!("v{i}"), format!("Głos {}", i + 1))).collect());
            two.set("v20");
            let mut stage = Stage::new(Card { one, two, down: 0.0, picked: Vec::new() }, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 420.0, h: 420.0 }, 1.0));
            stage.focus(true, 0.0);
            let mut desk = Desk(stage, 0.0);
            desk.rest();
            desk
        }
        fn rest(&mut self) {
            for _ in 0..40 {
                self.1 += 20.0;
                self.0.frame(self.1);
            }
        }
        fn click(&mut self, id: impl Into<Id>) {
            let p = self.0.cx.place(id.into()).expect("jest na ekranie").center();
            self.click_at(p.x, p.y);
        }
        fn click_at(&mut self, x: f32, y: f32) {
            for what in [Pointer::Move(pt(x, y)), Pointer::Down(Button::Left, pt(x, y)), Pointer::Up(Button::Left, pt(x, y))] {
                self.0.pointer(what, self.1);
                self.0.frame(self.1);
            }
            self.rest();
        }
        fn down(&mut self, code: u16) -> bool {
            let used = self.0.key(Key::Down(code, Mods::default()), self.1);
            self.0.frame(self.1);
            used
        }
        fn letter(&mut self, letter: &str) {
            self.0.key(Key::Typed(letter.into()), self.1);
            self.0.frame(self.1);
        }
        fn one(&self) -> &Choice {
            &self.0.view.one
        }
        fn active(&self) -> &str {
            let one = if self.0.view.two.open { &self.0.view.two } else { &self.0.view.one };
            &one.items[one.active].name
        }
        fn row(at: usize) -> Id {
            Id::from("one").of("row").of(at)
        }
    }

    #[test]
    fn a_click_opens_it_at_the_chosen_one_and_another_chooses() {
        let mut desk = Desk::open();
        assert!(!desk.one().open && desk.0.said().any(|words| words == "Microsoft Edge"));
        desk.click("one");
        assert!(desk.one().open && desk.active() == "Microsoft Edge" && desk.0.cx.focused("one"));
        let (button, list) = (desk.0.cx.place("one").unwrap(), desk.0.cx.place(Id::from("one").of("card")).unwrap());
        assert!((list.y - button.bottom() - GAP).abs() < 0.6 && list.right() <= 412.0, "{button:?} {list:?}");
        let last = desk.0.cx.place(Desk::row(3)).unwrap().center();
        desk.0.pointer(Pointer::Move(last), desk.1);
        assert_eq!(desk.active(), "Osobne okno", "kursor zaznacza");
        desk.click(Desk::row(3));
        assert!(!desk.one().open && desk.one().value() == "own" && desk.0.view.picked == ["own"] && desk.0.cx.focused("one"));
        desk.click("one");
        desk.click(Desk::row(3));
        assert!(!desk.one().open && desk.0.view.picked.len() == 1, "ta sama jeszcze raz niczego nie zmienia");
        desk.click("one");
        desk.click("one");
        assert!(!desk.one().open, "drugie kliknięcie w przycisk zamyka");
        assert_eq!(desk.0.due(), None, "w spoczynku nic się nie rysuje");
    }

    #[test]
    fn everything_beside_closes_it() {
        let mut desk = Desk::open();
        desk.click("one");
        desk.click_at(100.0, 400.0);
        assert!(!desk.one().open, "kliknięcie obok");
        desk.click("one");
        desk.0.view.down = 40.0;
        desk.0.cx.redraw();
        desk.rest();
        assert!(!desk.one().open, "przewinięta strona");
        desk.click("one");
        desk.0.focus(false, desk.1);
        desk.rest();
        assert!(!desk.one().open, "okno bez klawiatury");
        desk.0.focus(true, desk.1);
        desk.0.view.one.off = true;
        desk.rest();
        assert!(!desk.0.press("one", desk.1), "wyłączona się nie otwiera");
        desk.0.view.one.off = false;
        desk.0.view.one.fill(Vec::new());
        desk.click("one");
        assert!(!desk.one().open, "pusta też nie");
        desk.click("two");
        assert!(desk.0.view.two.open);
        let row = desk.0.cx.place(Id::from("two").of("row").of(20usize)).unwrap();
        let card = desk.0.cx.place(Id::from("two").of("card")).unwrap();
        assert!(row.y >= card.y && row.bottom() <= card.bottom(), "długa lista otwiera się przy wybranej: {row:?} {card:?}");
        desk.0.pointer(Pointer::Wheel(1.0, card.center()), desk.1);
        desk.rest();
        assert!(desk.0.view.two.open, "przewijanie samej listy jej nie zamyka");
    }

    #[test]
    fn the_keyboard_does_it_all() {
        let mut desk = Desk::open();
        desk.0.cx.focus("one");
        desk.rest();
        for code in [keys::ENTER, keys::SPACE, keys::DOWN, keys::UP] {
            assert!(desk.down(code) && desk.one().open && desk.active() == "Microsoft Edge", "{code}");
            assert!(desk.down(keys::ESCAPE) && !desk.one().open && desk.0.view.picked.is_empty());
        }
        assert!(!desk.down(keys::ESCAPE), "przy zamkniętej liście Escape jest dla okna");
        desk.down(keys::ENTER);
        let mut seen = Vec::new();
        for code in [keys::DOWN, keys::DOWN, keys::DOWN, keys::HOME, keys::UP, keys::END, keys::PAGE_UP] {
            desk.down(code);
            seen.push(desk.active().to_owned());
        }
        assert_eq!(seen, ["Chrome", "Osobne okno", "Osobne okno", "Aeri", "Aeri", "Osobne okno", "Aeri"]);
        desk.down(keys::SPACE);
        desk.letter(" ");
        assert!(!desk.one().open && desk.one().value() == "aeri", "spacja, która wybrała, nie otwiera listy od nowa");
        desk.letter("o");
        assert!(desk.one().open && desk.active() == "Osobne okno" && desk.one().value() == "aeri");
        desk.down(keys::ENTER);
        assert_eq!(desk.0.view.picked, ["aeri", "own"]);
        desk.down(keys::ENTER);
        desk.letter("m");
        desk.letter("i");
        assert_eq!(desk.active(), "Microsoft Edge");
        desk.down(keys::TAB);
        desk.0.frame(desk.1);
        assert!(!desk.one().open && desk.one().value() == "edge" && desk.0.cx.focused("two"), "Tab wybiera i idzie dalej");
        desk.1 += 800.0;
        desk.down(keys::ENTER);
        assert_eq!(desk.active(), "Głos 21");
        desk.letter("g");
        desk.letter("g");
        assert_eq!(desk.active(), "Głos 23", "ta sama litera chodzi po kolejnych");
        desk.down(keys::PAGE_DOWN);
        assert_eq!(desk.active(), "Głos 30");
        desk.down(keys::ESCAPE);
        desk.0.key(Key::Down(0x41, Mods { ctrl: true, ..Mods::default() }), desk.1);
        assert!(!desk.0.view.two.open, "skrót to nie litera");
    }

    #[test]
    fn it_is_filled_and_set_like_a_native_one() {
        let mut one = Desk::open().0.view.one;
        one.set("nie ma");
        assert_eq!(one.value(), "");
        one.set("chrome");
        one.fill(vec![item("x", "Iks"), item("chrome", "Chrome 2")]);
        assert_eq!(one.value(), "chrome");
        one.fill(vec![item("x", "Iks")]);
        assert_eq!(one.value(), "x");
        one.fill(Vec::new());
        assert_eq!(one.value(), "");
        let mut desk = Desk::open();
        desk.click("one");
        desk.0.view.one.fill(vec![item("a", "Nowa"), item("b", "Druga")]);
        desk.rest();
        assert!(desk.one().open);
        assert!(desk.one().value() == "a" && desk.0.said().any(|words| words == "Druga"), "zmieniona zostaje otwarta");
    }

    #[test]
    fn it_never_leaves_the_card() {
        let room = rect(0.0, 0.0, 420.0, 420.0).grow(-EDGE);
        let size = Size { w: 200.0, h: 170.0 };
        let (low, up) = stand(rect(200.0, 370.0, 120.0, 30.0), room, size);
        assert!(up && low.bottom() == 370.0 - GAP);
        assert_eq!(stand(rect(16.0, 60.0, 70.0, 30.0), room, size), (rect(16.0, 96.0, 200.0, 170.0), false));
        assert_eq!(stand(rect(332.0, 60.0, 70.0, 30.0), room, size).0.right(), 402.0);
        let tiny = rect(0.0, 0.0, 230.0, 190.0).grow(-EDGE);
        let (there, _) = stand(rect(20.0, 80.0, 120.0, 30.0), tiny, Size { w: 150.0, h: 320.0 });
        assert!(there.h >= 80.0 && there.y >= 8.0 && there.bottom() <= 182.0, "{there:?}");
    }
}
