//! Wyszukiwarka: samo pole przy pasku, a wyniki wyrastają z niego w górę albo, gdy pasek jest u góry, w dół.
//! Najlepsze trafienie leży tuż przy polu, a im dalej od niego, tym słabsze.

use crate::{
    find::{
        icons, lens,
        list::{self, section, Best, Kind, List, Pressed, Shape},
        Act, App, File, Finder,
    },
    look::Edge,
    popup::{Frame, Popup, Seed, ROOM},
    theme, Tell,
};
use canvas::{
    color::black,
    curve::{keys, over, Curve, Move, BOTH, EASE},
    field::{Field, Input, Style, Told},
    geom::{pt, rect, Edges, Mat, Point, Rect},
    node::{blank, icon, row, text, Id, Node, Place, Ring, Role},
    stage::{Cx, Key, View},
    text::Type,
};
use serde_json::Value;
use words::pick;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Say(Input),
    List(list::Msg),
    Focus,
    Away,
}

/// Ile było widać, gdy kazano się zamknąć, i jak karta była wtedy przycięta.
#[derive(Clone, Copy)]
struct Leaving {
    since: f64,
    shown: f32,
    cut: (Rect, f32),
}

pub struct Search {
    tell: Tell<Act>,
    /// Rama pilnuje tylko tego, czy okienko jest otwarte: szkło mają tu osobno pole i wyniki, więc ruch całości jest niżej.
    frame: Frame,
    seed: Seed,
    since: Option<f64>,
    leaving: Option<Leaving>,
    shown: f32,
    cut: (Rect, f32),
    field: Field,
    finder: Finder,
    list: List,
}

const FIELD: f32 = 56.0;
const GAP: f32 = 8.0;
// Te same ruchy co w ramie okienek.
const COME: Move = over(190.0, Curve::Bezier(0.2, 0.8, 0.2, 1.0));
const GO: f32 = 90.0;
const GROW: f32 = 460.0;
const SHUT: f32 = 210.0;
const SMOOTH: Curve = Curve::Bezier(0.22, 1.0, 0.3, 1.0);

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn between(a: (Rect, f32), b: (Rect, f32), t: f32) -> (Rect, f32) {
    (rect(mix(a.0.x, b.0.x, t), mix(a.0.y, b.0.y, t), mix(a.0.w, b.0.w, t).max(0.0), mix(a.0.h, b.0.h, t).max(0.0)), mix(a.1, b.1, t))
}

fn down() -> bool {
    theme::look().style.bar.edge == Edge::Top
}

/// Szkło jak na karcie okienka.
fn glass(w: f32, h: f32, round: f32) -> Node<Msg> {
    let theme = theme::now();
    let light = theme::light(round - 1.0, &theme, theme::look().mac_windows()).place(Place { l: Some(1.0), t: Some(1.0), r: Some(1.0), b: Some(1.0) });
    blank().size(w, h).glass(theme.tint, theme.solid).edge(1.0, theme.edge).round(round).shadow(0.0, 3.0, 9.0, black(0.28)).ink(theme.text).kid(light)
}

impl Search {
    pub fn new(tell: Tell<Act>) -> Self {
        // Zwykła pigułka w spoczynku, dopóki program nie powie, jaka jest naprawdę.
        let seed = Seed { width: 458.0, height: 40.0, ..Seed::default() };
        Search { tell, frame: Frame::default(), seed, since: None, leaving: None, shown: 1.0, cut: Default::default(), field: Field::new().named("szukaj").most(300), finder: Finder::default(), list: List::new("wyniki") }
    }

    /// Z jakiej pigułki wyrasta (`grow`): to samo, co dostaje rama, tylko tuż przed otwarciem.
    pub fn seed(&mut self, seed: Seed) {
        self.seed = seed;
    }
    /// Programy z menu Start (`list_apps`).
    pub fn apps(&mut self, apps: Vec<App>, cx: &mut Cx) {
        if self.finder.set_apps(apps) && !self.finder.query().is_empty() {
            self.results(false, cx.now);
            cx.redraw();
        }
    }
    /// Pliki znalezione dla zapytania z `Act::Files` (`find_files`).
    pub fn files(&mut self, query: &str, files: Vec<File>, cx: &mut Cx) {
        if self.finder.set_files(query, files) {
            self.results(false, cx.now);
            cx.redraw();
        }
    }
    /// Asystent: `assistant` z `center_state` i `problem` z `agent_state`.
    pub fn assistant(&mut self, on: bool, problem: Option<&Value>) {
        self.finder.set_assistant(on, problem);
    }

    fn results(&mut self, fresh: bool, now: f64) {
        if fresh {
            self.list.forget();
        }
        if self.finder.query().is_empty() {
            return self.list.show(Vec::new(), Best::None, now);
        }
        let (mut groups, down) = (self.finder.groups(), down());
        groups.files.truncate(if groups.apps.is_empty() { 8 } else { 4 });
        let mut all = vec![
            section(pick("Wynik", "Result"), Kind::Rows, groups.sums),
            section(pick("Aplikacje", "Apps"), Kind::Rows, groups.apps),
            section(pick("Ustawienia", "Settings"), Kind::Rows, groups.pages),
            section(pick("Pliki i foldery", "Files and folders"), Kind::Rows, groups.files),
            section(pick("Więcej", "More"), Kind::Rows, groups.more),
        ];
        if !down {
            all.reverse();
            all.iter_mut().for_each(|one| one.items.reverse());
        }
        self.list.show(all, if down { Best::First } else { Best::Last }, now);
        if down { self.list.jump(0.0) } else { self.list.end() }
    }

    fn typed(&mut self, cx: &mut Cx) {
        let query = self.field.text().trim().to_owned();
        self.finder.typed(&query, cx);
        self.results(true, cx.now);
        cx.redraw();
    }

    /// Całość przy wchodzeniu i schodzeniu: ile jej widać, jak jest przekształcona i do czego przycięta.
    fn stands(&mut self, cx: &mut Cx, wide: f32, high: f32) -> (f32, Mat, Option<(Rect, f32)>) {
        if self.frame.is_open() {
            self.leaving = None;
        } else if self.since.take().is_some() {
            self.leaving = Some(Leaving { since: cx.now, shown: self.shown, cut: self.cut });
        }
        let away = |far: f32| if down() { -far } else { far };
        let pill = |width: f32, aside: f32| {
            let side = (wide - width) / 2.0;
            let (left, right) = ((side + aside).max(0.0), (side - aside).max(0.0));
            (rect(left, self.seed.top, wide - left - right, self.seed.height), self.seed.height / 2.0)
        };
        let whole = (rect(-12.0, -14.0, wide + 24.0, high + 30.0), theme::now().large);
        let (still, grown) = (cx.still, self.frame.grown());
        let (shown, mat, cut, busy) = match (self.since, self.leaving) {
            (Some(since), _) => {
                let t = (cx.now - since) as f32;
                if grown && still {
                    ((t / 120.0).min(1.0), Mat::ID, None, t < 120.0)
                } else if grown {
                    let size = keys((t / (GROW + 120.0)).min(1.0), &[(0.0, 1.0), (0.42, 1.011), (0.72, 0.998), (1.0, 1.0)], BOTH, 1.0);
                    ((t / 70.0).min(1.0), Mat::scale(size, size), Some(between(pill(self.seed.width, self.seed.aside), whole, SMOOTH.at((t / GROW).min(1.0)))), t < GROW + 120.0)
                } else {
                    let near = COME.curve.at((t / COME.ms).min(1.0));
                    let size = mix(0.98, 1.0, near);
                    (near, if still { Mat::ID } else { Mat::scale(size, size).then(&Mat::shift(0.0, away(14.0) * (1.0 - near))) }, None, t < COME.ms)
                }
            }
            (None, Some(from)) => {
                let t = (cx.now - from.since) as f32;
                if grown && !still {
                    let home = pill(if self.seed.rest > 0.0 { self.seed.width.min(self.seed.rest) } else { self.seed.width }, 0.0);
                    let near = Curve::Bezier(0.4, 0.0, 0.2, 1.0).at((t / SHUT).min(1.0));
                    (1.0 - ((t - SHUT + 60.0) / 60.0).clamp(0.0, 1.0), Mat::ID, Some(between(from.cut, home, near)), t < SHUT)
                } else {
                    let left = (t / GO).min(1.0);
                    (from.shown * (1.0 - left), if still { Mat::ID } else { Mat::shift(0.0, away(8.0) * left) }, None, t < GO)
                }
            }
            (None, None) => (1.0, Mat::ID, None, false),
        };
        if busy {
            cx.soon();
        }
        (self.shown, self.cut) = (shown, cut.unwrap_or(whole));
        (shown, mat, cut)
    }
}

impl View for Search {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let tell = self.tell.clone();
        self.finder.tick(cx, &*tell);
        let theme = theme::now();
        let (wide, high, down) = (cx.size.w - 2.0 * ROOM.0, cx.size.h - 2.0 * ROOM.1, down());
        let asked = !self.finder.query().is_empty();
        let hint = pick("Szukaj aplikacji, plików i ustawień", "Search apps, files and settings");
        let style = Style { look: Type { size: 18.0, ..Type::default() }, hint: hint.into(), faint: theme.muted, ..Style::default() };
        let words = self.field.node(cx, &style, Msg::Say).flex().ring(Ring::Off).role(Role::Input, hint);
        let enter = asked.then(|| row([text("Enter").font(11.5, 400).ink(theme.muted)]).pad(Edges::css(3.0, 9.0, 3.0, 9.0)).round(8.0).fill(theme.raised));
        let inside = row([icon(lens(), 21.0), words]).kids(enter).gap(14.0).pad(Edges::css(0.0, 22.0, 0.0, 22.0)).at(0.0, 0.0).size(wide, FIELD);
        let field = glass(wide, FIELD, FIELD / 2.0).id("pole").click(Msg::Focus).kid(inside).at(0.0, if down { 0.0 } else { high - FIELD });

        // Panel rośnie i maleje razem z treścią, zamiast skakać, a znika od razu.
        let shape = Shape { pad: Edges::css(4.0, 8.0, 8.0, 8.0), best: if down { Best::First } else { Best::Last }, bar: true, ..Shape::default() };
        let tall = if asked { (self.list.tall(wide - 2.0, &shape) + 2.0).min(high - FIELD - GAP) } else { 0.0 };
        let tall = cx.ease("wysokość", tall, if asked { over(220.0, EASE) } else { over(0.0, Curve::Linear) });
        let results = (asked && tall > 2.0).then(|| {
            let list = self.list.node(cx, wide - 2.0, tall - 2.0, &shape).map(Msg::List).round(23.0).at(1.0, 1.0);
            glass(wide, tall, 24.0f32.min(tall / 2.0)).id("panel").click(Msg::Focus).kid(list).at(0.0, if down { FIELD + GAP } else { high - FIELD - GAP - tall })
        });

        let kids: Vec<_> = results.into_iter().chain([field]).map(|kid| self.frame.enter(cx, kid)).collect();
        let (shown, mat, cut) = self.stands(cx, wide, high);
        let body = blank().size(wide, high).kids(kids).opacity(shown.max(0.01)).mat(mat).pivot(0.5, if down { 0.0 } else { 1.0 }).layer();
        let place = pt(ROOM.0, ROOM.1);
        let body = match cut {
            Some((cut, round)) => blank().size(cut.w, cut.h).round(round).clip().layer().at(place.x + cut.x, place.y + cut.y).kid(body.at(-cut.x, -cut.y)),
            None => body.at(place.x, place.y),
        };
        // Okno jest większe niż to, co widać, więc kliknięcie obok działa jak kliknięcie poza nim.
        blank().full().id("obok").click(Msg::Away).ring(Ring::Off).kid(body)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let tell = self.tell.clone();
        match message {
            Msg::Say(input) => {
                if self.field.take(input, cx) == Told::Changed {
                    self.typed(cx);
                }
                return;
            }
            Msg::Away => return tell(Act::Close),
            Msg::List(message) => drop(self.list.update(message, cx, &*tell)),
            Msg::Focus => {}
        }
        self.field.focus(cx);
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let tell = self.tell.clone();
        let (pressed, _) = self.list.key(&key, &mut self.field, cx, &*tell);
        if pressed == Pressed::Cleared {
            self.typed(cx);
        }
        pressed != Pressed::Nothing
    }

    fn moved(&mut self, at: Option<Point>, cx: &mut Cx) -> bool {
        self.list.moved(at, cx)
    }

    fn focused(&mut self, id: Id, cx: &mut Cx) {
        self.list.focused(id, cx);
    }
}

impl Popup for Search {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn opened(&mut self, cx: &mut Cx) {
        icons::again();
        self.since = Some(cx.now);
        self.field.set("");
        self.typed(cx);
        self.field.focus(cx);
        self.finder.refresh(cx, &*self.tell);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{find::keys::*, look::Look};
    use canvas::{
        geom::Size,
        gfx::Gfx,
        stage::{Button, Mods, Pointer, Stage},
    };
    use std::{cell::RefCell, rc::Rc};

    fn app(name: &str) -> App {
        App { name: name.into(), target: format!("C:\\{name}.exe"), used: 0 }
    }
    fn go(stage: &mut Stage<Search>, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            stage.frame(now);
            now += 10.0;
        }
    }
    fn open(style: &str, seed: Option<Seed>) -> (Stage<Search>, Rc<RefCell<Vec<Act>>>) {
        let mut look = Look { style: serde_json::from_str(style).unwrap(), ..Look::default() };
        look.style.life = crate::look::Life::None;
        theme::set(look, false);
        crate::album::asks(|key| crate::album::put(key, None));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let list = asked.clone();
        let mut stage = Stage::new(Search::new(Rc::new(move |act| list.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 676.0, h: 640.0 }, 1.0));
        stage.focus(true, 0.0);
        stage.view.frame().open(seed, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        stage.view.apps(["Notatnik", "Notion", "Kalkulator"].map(app).to_vec(), &mut stage.cx);
        (stage, asked)
    }
    const DOCKYARD: &str = include_str!("../../../styles/dockyard.json");
    const MACOS: &str = include_str!("../../../styles/macos.json");
    const ISLAND: &str = include_str!("../../../styles/island.json");

    #[test]
    fn a_huge_text_does_not_fit_in_the_field() {
        let (mut stage, _) = open(DOCKYARD, None);
        go(&mut stage, 0.0, 300.0);
        stage.key(Key::Typed("(".repeat(100_000)), 300.0);
        go(&mut stage, 310.0, 400.0);
        assert_eq!(stage.view.field.text().len(), 300);
    }

    /// Najlepsze trafienie jest największe i leży przy polu, z której strony by nie stał pasek.
    #[test]
    fn the_best_hit_lies_next_to_the_field() {
        for (style, down) in [(DOCKYARD, false), (MACOS, true)] {
            let (mut stage, asked) = open(style, None);
            go(&mut stage, 0.0, 300.0);
            assert_eq!(asked.take(), [Act::Apps, Act::Assistants]);
            stage.key(Key::Typed("not".into()), 300.0);
            go(&mut stage, 300.0, 800.0);
            assert_eq!(asked.take(), [Act::Files("not".into())]);
            assert_eq!(stage.view.list.current().unwrap().name, "Notion");
            let (field, best, next) = (stage.cx.place("pole").unwrap(), stage.place_of("Notion").unwrap(), stage.place_of("Notatnik").unwrap());
            assert_eq!(field, if down { rect(8.0, 10.0, 660.0, 56.0) } else { rect(8.0, 574.0, 660.0, 56.0) });
            assert!(if down { field.y < best.y && best.y < next.y } else { field.y > best.y && best.y > next.y });
            stage.key(Key::Down(if down { DOWN } else { UP }, Mods::default()), 800.0);
            assert_eq!(stage.view.list.current().unwrap().name, "Notatnik");
            stage.key(Key::Down(ENTER, Mods::default()), 800.0);
            assert_eq!(asked.take(), [Act::Open("C:\\Notatnik.exe".into())]);
            stage.cx.blink = 0.0;
            go(&mut stage, 800.0, 5500.0); // o zgubione ikony pyta się jeszcze dwa razy
            assert_eq!(stage.due(), None);
        }
    }

    #[test]
    fn the_panel_grows_with_its_content_and_goes_at_once() {
        let (mut stage, asked) = open(MACOS, None);
        go(&mut stage, 0.0, 300.0);
        assert!(stage.cx.place("panel").is_none());
        stage.key(Key::Typed("not".into()), 300.0);
        go(&mut stage, 300.0, 340.0);
        let early = stage.cx.place("panel").unwrap().h;
        go(&mut stage, 350.0, 700.0);
        let whole = stage.cx.place("panel").unwrap();
        assert!(early < whole.h * 0.7 && whole.y == 74.0, "{early} {whole:?}");
        let many = (0..9).map(|n| File { name: format!("notatka {n}.txt"), target: format!("C:\\n{n}"), place: "Dokumenty".into() }).collect();
        stage.view.files("not", many, &mut stage.cx);
        go(&mut stage, 700.0, 1100.0);
        assert_eq!(stage.view.list.items().filter(|item| item.target.starts_with("C:\\n")).count(), 4, "obok programów są tylko cztery");
        assert!(stage.cx.place("panel").unwrap().h > whole.h + 4.0 * 42.0 - 1.0);
        asked.take();
        stage.key(Key::Down(ESCAPE, Mods::default()), 1100.0);
        go(&mut stage, 1100.0, 1120.0);
        assert!(stage.cx.place("panel").is_none() && asked.take().is_empty());
        stage.key(Key::Down(ESCAPE, Mods::default()), 1120.0);
        assert_eq!(asked.take(), [Act::Close]);
    }

    #[test]
    fn a_click_beside_the_glass_closes_it() {
        let (mut stage, asked) = open(DOCKYARD, None);
        go(&mut stage, 0.0, 300.0);
        asked.take();
        for p in [pt(300.0, 600.0), pt(300.0, 200.0)] {
            for what in [Pointer::Move(p), Pointer::Down(Button::Left, p), Pointer::Up(Button::Left, p)] {
                stage.pointer(what, 300.0);
                stage.frame(300.0);
            }
        }
        assert_eq!(asked.take(), [Act::Close]);
    }

    #[test]
    fn it_grows_out_of_the_pill_and_back() {
        let seed = Seed { width: 500.0, height: 40.0, rest: 300.0, ..Seed::default() };
        let (mut stage, _) = open(ISLAND, Some(seed.clone()));
        stage.view.seed(seed);
        go(&mut stage, 0.0, 10.0);
        assert!(stage.view.cut.0.w < 540.0 && stage.view.cut.0.h < 110.0, "{:?}", stage.view.cut);
        go(&mut stage, 20.0, 700.0);
        assert_eq!(stage.view.cut.0, rect(-12.0, -14.0, 684.0, 650.0));
        stage.view.frame().close(&mut stage.cx);
        go(&mut stage, 700.0, 910.0);
        assert!((stage.view.cut.0.w - 300.0).abs() < 1.0 && stage.view.shown < 0.1, "{:?}", stage.view.cut);
        go(&mut stage, 920.0, 1000.0);
        assert_eq!(stage.view.shown, 0.0);
    }
}
