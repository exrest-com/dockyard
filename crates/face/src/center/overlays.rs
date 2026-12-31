//! Dział Nakładki: kafelek dla każdej części, która zastępuje coś z Windows, a pod nim jej przełącznik i to, co się z nią wiąże.

use super::{bits, desk::Desk, pad::{self, Pad}, pages::{below, Pages}, parts::Part, Section};
use canvas::{
    geom::Edges,
    node::Node,
    stage::{Cx, Key},
};
use words::pick;

/// Prośby tylko tego działu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Wybór programu do półki (`open_popup`, `picker`).
    Picker,
    /// Kursor jest na przycisku, który ją otwiera (`warm_popup`, `picker`).
    Warm,
    /// Nowy separator między ostatnimi ikonami (`add_gap` bez `after`). Kłopot do `Window::answered`, a półka przychodzi zdarzeniem `items`.
    Gap,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Tab(usize),
    Hover(Option<usize>),
    Flip(Part),
    Point(Part, bool),
    Picker,
    Warm,
    Gap,
    Pad(pad::Msg),
}

const TABS: [&[Part]; 8] = [
    &[Part::Bar, Part::Preview], &[Part::Shelf, Part::Always, Part::Trash], &[Part::Start, Part::Winkey], &[Part::Search], &[Part::Quick], &[Part::Calendar], &[Part::Launchpad], &[Part::Files, Part::Fileskey],
];
const PLUS: &str = r#"<path d="M10 4v12M4 10h12"/>"#;
const GAP: &str = r#"<path d="M10 3.5v13"/><rect x="2.8" y="7.3" width="4" height="5.4" rx="1.2"/><rect x="13.2" y="7.3" width="4" height="5.4" rx="1.2"/>"#;

#[derive(Default)]
pub struct Page {
    pages: Pages,
    /// Siatka Launchpada; odpowiedzi programu idą wprost do niej.
    pub pad: Pad,
    stale: bool,
}

impl Page {
    /// Pasek i dok stoją już w nowym miejscu (`landed`), więc siatka Launchpada liczy się od nowa.
    pub fn landed(&mut self) {
        self.stale = true;
    }
}

impl Section for Page {
    type Msg = Msg;

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let parts = TABS[self.pages.at()];
        let card = |cx: &mut Cx, part: Part| desk.card(cx, part, Msg::Flip(part), Msg::Point(part, true), Msg::Point(part, false));
        let mut head = card(cx, parts[0]);
        if parts[0] == Part::Shelf && desk.on(Part::Shelf) {
            for (svg, name, message) in [(PLUS, pick("Dodaj aplikację do półki", "Add an app to the shelf"), Msg::Picker), (GAP, pick("Dodaj separator do półki", "Add a separator to the shelf"), Msg::Gap)] {
                let warm = message == Msg::Picker;
                let button = bits::extra(cx, ("półka", name), svg, name, 30.0, message).margin(Edges::css(0.0, -3.0, 0.0, 0.0));
                head = head.before(button.when(warm, |button| button.enter(Msg::Warm)));
            }
        }
        let mut page = vec![head.tile(cx)];
        if parts.len() > 1 {
            let rest = parts[1..].iter().map(|part| card(cx, *part)).collect();
            page.push(bits::panel(cx, rest).margin(below()));
        }
        if parts[0] == Part::Launchpad {
            if std::mem::take(&mut self.stale) {
                self.pad.ask(desk);
            }
            page.push(bits::sheet(vec![self.pad.node(cx, desk, room).map(Msg::Pad)]).margin(below()));
        }
        let names = TABS.map(|parts| if parts[0] == Part::Quick { pick("Sterowanie", "Controls") } else { parts[0].name() });
        let tabs: Vec<_> = TABS.iter().zip(names).map(|(parts, name)| bits::Tab { name, svg: parts[0].icon(), on: desk.on(parts[0]) }).collect();
        self.pages.node(cx, "nakładki", room, &tabs, page, Msg::Tab, Msg::Hover)
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<super::Act> {
        match message {
            Msg::Tab(at) => self.pages.open(at),
            Msg::Hover(at) => desk.hot = at.map(|at| TABS[at][0]),
            Msg::Flip(part) => desk.toggle(part),
            Msg::Point(part, inside) => desk.point(part, inside),
            Msg::Pad(message) => self.pad.update(message, cx),
            Msg::Picker => return Some(super::Act::Overlays(Act::Picker)),
            Msg::Warm => return Some(super::Act::Overlays(Act::Warm)),
            Msg::Gap => return Some(super::Act::Overlays(Act::Gap)),
        }
        None
    }

    fn key(&mut self, key: &Key, _: &mut Desk, cx: &mut Cx) -> bool {
        self.pages.key(key, cx) || TABS[self.pages.at()][0] == Part::Launchpad && self.pad.key(key, cx)
    }

    fn start(&mut self, _: &mut Desk, _: &mut Cx) {
        self.stale = true;
    }
    fn outrun(&mut self, _: &mut Desk, _: &mut Cx) {
        self.stale = true;
    }
    fn stop(&mut self, desk: &mut Desk, _: &mut Cx) {
        self.pad.flush(desk);
    }
    fn flush(&mut self, desk: &mut Desk, _: f64) {
        self.pad.flush(desk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{center::{parts::Parts, trial::Trial, Act as Order, Chapter}, keys};
    use canvas::node::Role;

    #[test]
    fn every_tile_opens_a_page_with_the_switches_of_its_parts() {
        let mut trial = Trial::open(Chapter::Overlays);
        for parts in TABS {
            let name = if parts[0] == Part::Quick { "Sterowanie" } else { parts[0].name() };
            trial.press(name);
            for part in TABS.concat() {
                let seen = trial.stage.roles().any(|(_, role, said, ..)| matches!(role, Role::Switch(_)) && said == part.name());
                assert_eq!(seen, parts.contains(&part), "{name}: {part:?}");
            }
        }
        trial.rests();
    }

    #[test]
    fn arrows_walk_over_the_tiles_and_a_switch_asks_the_program() {
        let mut trial = Trial::open(Chapter::Overlays);
        trial.press("Pasek");
        trial.key(keys::RIGHT);
        assert_eq!(trial.role("Półka"), Some(Role::Tab(true)));
        trial.key(keys::END);
        assert_eq!(trial.role("Pliki"), Some(Role::Tab(true)));
        trial.press("Szukajka");
        let flip = trial.stage.roles().find(|(_, role, said, ..)| matches!(role, Role::Switch(_)) && *said == Part::Search.name()).and_then(|(id, ..)| id).unwrap();
        trial.said();
        trial.stage.press(flip, trial.now);
        assert_eq!(trial.said(), [Order::Set { part: Part::Search, on: false }]);
    }

    #[test]
    fn the_shelf_takes_an_app_and_a_separator_only_when_it_is_on() {
        let mut trial = Trial::open(Chapter::Overlays);
        trial.press("Półka");
        let (app, gap) = ("Dodaj aplikację do półki", "Dodaj separator do półki");
        trial.said();
        trial.point(app);
        assert_eq!(trial.said(), [Order::Overlays(Act::Warm)]);
        assert_eq!(trial.press(app), [Order::Overlays(Act::Picker)]);
        assert_eq!(trial.press(gap), [Order::Overlays(Act::Gap)]);
        trial.stage.view.parts(Parts::read(&serde_json::json!({ "shelf": false })));
        trial.stage.cx.redraw();
        trial.wait(500.0);
        assert!(!trial.has(app) && !trial.has(gap));
        assert!(trial.has("Kosz"));
    }
}
