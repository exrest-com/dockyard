//! Wygląd limitów w dziale Widgety: próbka na żywo, trzy gotowe wyglądy i to, co można do nich dołożyć.

use super::Act;
use crate::{
    center::{
        bits::{self, line},
        desk::Desk,
        follow::Known,
        pages::{below, option},
        Act as Order,
    },
    limits::{rings, Data, Detail, Limits, Maker, Options, Size, Source, Windows},
    look::Edge,
    rail::Rail,
    theme,
};
use canvas::{
    curve::SPRING,
    geom::{Edges, Mat},
    node::{column, row, text, Id, Node, Pack, Side},
    stage::Cx,
    text::Align,
};
use serde::Serialize;
use words::pick;

/// Jedna zmiana, zapisana tak samo jak `Detail` w src/limits.rs.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase", tag = "option", content = "value")]
pub enum Change {
    Detail(&'static str),
    Windows(&'static str),
    Size(&'static str),
    Reset(bool),
    Name(bool),
    Brand(bool),
    Apart(bool),
}

const DETAILS: [(Detail, &str); 3] = [(Detail::Rings, "rings"), (Detail::Numbers, "numbers"), (Detail::Full, "full")];
const WINDOWS: [(Windows, &str); 3] = [(Windows::Both, "both"), (Windows::Session, "session"), (Windows::Week, "week")];
const SIZES: [(Size, &str); 3] = [(Size::Small, "small"), (Size::Normal, "normal"), (Size::Large, "large")];

const RINGS: &str = r#"<path d="M10 2.800a7.200 7.200 0 1 1-6.700 4.600"/><path d="M10 6.300a3.700 3.700 0 1 1-3.500 4.900"/>"#;
const SIDES: &str = r#"<circle cx="6" cy="12.500" r="3"/><circle cx="13" cy="8.500" r="4.500"/>"#;
const APART: &str = r#"<rect x="2.5" y="5" width="6.500" height="10" rx="2.500"/><rect x="11" y="5" width="6.500" height="10" rx="2.500"/>"#;
const BRAND: &str = r#"<path d="M10 3a7 7 0 1 0 0 14c1.4 0 1.9-.9 1.5-1.9-.5-1.3.2-2.4 1.6-2.4h1.500c1.500 0 2.400-1 2.400-2.600C17 6.100 13.900 3 10 3Z"/>"#;
const RESET: &str = r#"<circle cx="10" cy="10" r="6.8"/><path d="M10 6v4.200l2.700 1.600"/>"#;
const NAME: &str = r#"<circle cx="10" cy="7" r="3"/><path d="M4.500 16.500c.6-3 2.700-4.500 5.500-4.500s4.900 1.500 5.500 4.500"/>"#;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Detail(usize),
    Windows(usize),
    Size(usize),
    Apart,
    Brand,
    Reset,
    Name,
    /// Próbka na niczym nie zależy, więc i nie słucha.
    Nothing,
}

/// Kółka na kafelkach wyglądu, zawsze z tymi samymi liczbami.
fn example() -> Source {
    Source { id: String::new(), kind: Maker::Claude, on: true, chosen: false, who: None, usage: Some(crate::limits::Usage::default()), trouble: None, seen: None, busy: false }
}

#[derive(Default)]
pub struct Look {
    sample: Limits,
}

impl Look {
    /// Nowe liczby albo inny wygląd.
    pub fn set(&mut self, data: Data) {
        self.sample.set(data);
    }

    pub fn update(&mut self, message: Msg, data: &mut Known<Data>, desk: &mut Desk) {
        let Some(options) = data.now.as_ref().map(|data| data.options) else { return };
        let (next, change) = match message {
            Msg::Detail(at) => (Options { detail: DETAILS[at].0, ..options }, Change::Detail(DETAILS[at].1)),
            Msg::Windows(at) => (Options { windows: WINDOWS[at].0, ..options }, Change::Windows(WINDOWS[at].1)),
            Msg::Size(at) => (Options { size: SIZES[at].0, ..options }, Change::Size(SIZES[at].1)),
            Msg::Apart => (Options { apart: !options.apart, ..options }, Change::Apart(!options.apart)),
            Msg::Brand => (Options { brand: !options.brand, ..options }, Change::Brand(!options.brand)),
            Msg::Reset => (Options { reset: !options.reset, ..options }, Change::Reset(!options.reset)),
            Msg::Name => (Options { name: !options.name, ..options }, Change::Name(!options.name)),
            Msg::Nothing => return,
        };
        data.change(|data| data.options = next);
        self.sample.set(data.now.clone().expect("stan jest znany"));
        desk.tell(Order::Widgets(Act::Limits(change)));
    }

    /// Prawdziwy widget na szkle, zawsze w najszerszej postaci. Nic w nim nie działa.
    pub fn sample(&mut self, cx: &mut Cx, room: f32) -> Node<Msg> {
        let theme = theme::now();
        let rail = Rail { height: 48.0, cell: 38.0, high: 48.0, sign: 20.0, picture: 36.0, low: false, strip: false, island: false, edge: Edge::Bottom };
        let widget = if self.sample.ready() { row([self.sample.node(cx, &rail, 0).map(|_| Msg::Nothing).off()]) } else { row([]).h(48.0) };
        row([widget]).pack(Pack::Center).w(room).min_h(66.0).pad(Edges::sides(9.0, 12.0)).clip().round(16.0).fill(theme.shade).edge(1.0, theme.line).margin(below())
    }

    /// Trzy gotowe wyglądy.
    pub fn looks(&mut self, cx: &mut Cx, room: f32, options: Option<Options>, called: bool) -> Node<Msg> {
        let theme = theme::now();
        let numbers = |all: [&str; 2], size: f32| column(all.map(|one| text(one).font(size, 600).line(14.0).tabular().text_align(Align::End)));
        let names = [pick("Same pierścienie", "Rings only"), pick("Pierścienie i liczby", "Rings and numbers"), pick("Z podpisami", "With labels")];
        let cards = names.into_iter().enumerate().map(|(at, name)| {
            let id = Id::from("wygląd limitów").of(at);
            let hot = cx.hovered(id);
            let near = 1.0 + 0.07 * cx.on(id.of("near"), hot, SPRING);
            let both = rings(34.0, &example(), Windows::Both, false, [Some(78.0), Some(48.0)], [78.0, 48.0]).mat(Mat::scale(near, near)).layer();
            let beside = match at {
                0 => None,
                1 => Some(numbers(["78", "48"], 12.5)),
                _ => Some(row([column([pick("5 godz.", "5 h"), pick("Tydz.", "Week")].map(|one| text(one).font(11.0, 400).line(14.0).ink(theme.muted))), numbers(["78%", "48%"], 11.0)]).gap(6.0)),
            };
            let on = options.is_some_and(|options| options.detail == DETAILS[at].0);
            let inside = column([row([both]).kids(beside).gap(7.0).h(34.0), text(name).font(12.5, 600)]).align(Side::Center).gap(7.0).pad(Edges::css(12.0, 8.0, 10.0, 8.0)).kids(bits::calling(cx, id, called));
            option(cx, id, name, on, 16.0, options.map(|_| Msg::Detail(at)), inside)
        }).collect();
        bits::grid(room, (room - 16.0) / 3.0, 8.0, false, false, cards).margin(below())
    }

    /// Co widać: okno, wielkość i dodatki.
    pub fn panel(&mut self, cx: &mut Cx, options: Option<Options>, called: bool) -> Node<Msg> {
        let at = |all: [bool; 3]| all.iter().position(|on| *on);
        let windows = options.and_then(|options| at(WINDOWS.map(|(one, _)| one == options.windows)));
        let size = options.and_then(|options| at(SIZES.map(|(one, _)| one == options.size)));
        let windows = bits::segment(cx, "które okno", &[pick("Oba", "Both"), pick("5 godzin", "5 hours"), pick("Tydzień", "Week")], windows, Msg::Windows);
        let size = bits::segment(cx, "wielkość pierścieni", &[pick("Małe", "Small"), pick("Zwykłe", "Normal"), pick("Duże", "Large")], size, Msg::Size);
        let mut rows = vec![
            line("limit", RINGS, pick("Limit", "Limit"), pick("Co pokazują pierścienie", "What the rings show")).control(windows),
            line("wielkość", SIDES, pick("Wielkość", "Size"), pick("Średnica pierścieni", "Diameter of the rings")).control(size),
        ];
        // Przy samych pierścieniach dwóch ostatnich nie ma gdzie pokazać.
        let bare = options.is_some_and(|options| options.detail == Detail::Rings);
        let added: [(&str, &'static str, &str, &str, fn(Options) -> bool, bool, Msg); 4] = [
            ("osobno", APART, pick("Osobno", "Separately"), pick("Każde konto we własnym polu", "Each account in its own field"), |options| options.apart, false, Msg::Apart),
            ("kolor", BRAND, pick("Kolor z logo", "Colour of the logo"), pick("Zamiast koloru ze stylu", "Instead of the style's colour"), |options| options.brand, false, Msg::Brand),
            ("odnowienie", RESET, pick("Odnowienie", "Renewal"), pick("O której limit wróci", "When the limit is back"), |options| options.reset, bare, Msg::Reset),
            ("nazwa", NAME, pick("Nazwa konta", "Account name"), pick("Obok pierścieni", "Next to the rings"), |options| options.name, bare, Msg::Name),
        ];
        rows.extend(added.map(|(id, svg, name, about, on, idle, flip)| {
            let about = if idle { pick("Tylko z liczbami", "Only with numbers") } else { about };
            line(("limity", id), svg, name, about).stuck(idle).switch(cx, options.map(on), flip).off(idle)
        }));
        let panel = bits::panel(cx, rows);
        panel.kids(bits::calling(cx, "co widać".into(), called))
    }
}
