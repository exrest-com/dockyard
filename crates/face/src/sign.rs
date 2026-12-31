//! Znaki: na przycisku Start i znak asystenta.
//!
//! Rysunki są w jednostkach 20 × 20, jak w pierwowzorze. Ruch to funkcja stanu i czasu: kursor nad przyciskiem, praca asystenta
//! i głos. Gdy nic się nie dzieje, nie ma klatek. W arkuszach reaguje cały przycisk, a nie sam znak, dlatego obok zwykłych funkcji
//! są takie z `_in`, którym podaje się nazwę przycisku.

use crate::{album::{self, Key}, look::{self, Look}, theme};
use canvas::{
    color::{rgb, white, Color},
    curve::{keys, over, Curve, BOTH, EASE, PLAIN, SPRING},
    geom::{pt, rect, Mat, Point, Rect, Size},
    gfx::{pen, Cmd, Paint, Pen, Picture, Shape},
    node::{draw, icon, part, picture, Id, Node},
    stage::Cx,
    svg::{self, Icon},
    wall::kernel,
};
use std::{cell::OnceCell, f64::consts::TAU};
use words::pick;

/// Środek rysunku.
const MIDDLE: Point = pt(10.0, 10.0);

/// Ile milisekund trwa `yes`. Liczy od zmiany albo od pierwszego pojawienia się.
fn began(cx: &mut Cx, key: Id, yes: bool) -> Option<f64> {
    let changed = cx.since(key, yes as usize);
    yes.then(|| changed.unwrap_or_else(|| cx.age(key.of("first"))))
}

/// Jak wpis `animation` w arkuszu: ile trwa jeden obieg, po ilu milisekundach rusza (ujemne: od razu w środku), ile razy i czy
/// co drugi obieg wraca.
#[derive(Clone, Copy)]
struct Run {
    ms: f64,
    late: f64,
    times: f64,
    back: bool,
}

const fn run(ms: f64) -> Run {
    Run { ms, late: 0.0, times: 1.0, back: false }
}

impl Run {
    const fn late(self, late: f64) -> Run {
        Run { late, ..self }
    }
    const fn times(self, times: f64) -> Run {
        Run { times, ..self }
    }
    const fn always(self) -> Run {
        self.times(f64::INFINITY)
    }
    const fn back(self) -> Run {
        Run { back: true, ..self }
    }
    /// Miejsce w obiegu, od zera do jednego. Przed początkiem i po końcu nic: element wygląda jak bez ruchu.
    fn at(&self, t: f64) -> Option<f32> {
        let k = (t - self.late) / self.ms;
        let turn = k.floor();
        (k >= 0.0 && k < self.times).then(|| if self.back && turn % 2.0 == 1.0 { 1.0 - (k - turn) } else { k - turn } as f32)
    }
    fn over(&self, t: f64) -> bool {
        t >= self.late + self.ms * self.times
    }
}

/// Przejście całego znaku po najechaniu i wciśnięciu przycisku: obrót, skala i uniesienie w pikselach. Wciśnięty kurczy się
/// od razu, a potem wraca na sprężynie.
fn pose(cx: &mut Cx, key: Id, goal: (f32, f32, f32), held: bool) -> Mat {
    let (turn, grow, lift) = if held { (0.0, 0.84, 0.0) } else { goal };
    let how = if held { over(100.0, SPRING.curve) } else { SPRING };
    let (turn, grow, lift) = (cx.ease(key.of("turn"), turn, how), cx.ease(key.of("grow"), grow, how), cx.ease(key.of("lift"), lift, how));
    Mat::scale(grow, grow).then(&Mat::turn(turn)).then(&Mat::shift(0.0, lift))
}

/// Punkt obrotu części rysunku, jak `transform-origin` z `transform-box: fill-box`: w częściach jej własnego prostokąta.
fn pivot(icon: &Icon, class: &str, x: f32, y: f32) -> Point {
    let boxes = icon.parts.iter().filter(|part| part.class.iter().any(|own| own == class)).map(|part| part.path.tight());
    let r = boxes.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y)); // zwykłe `union` pomija kreski, które nie mają szerokości
        rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    }).unwrap_or(rect(MIDDLE.x, MIDDLE.y, 0.0, 0.0));
    pt(r.x + r.w * x, r.y + r.h * y)
}

/* ---- znak Start ---- */

/// Co można wybrać na Start. `Own` to obrazek człowieka, którego kształt przychodzi z programu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartMark {
    Dockyard,
    Windows,
    Apple,
    Dots,
    Rocket,
    Own,
}

const START_DOCKYARD: &str = r#"<rect class="bar0" fill="currentColor" stroke="none" x="3.4" y="6.4" width="3.6" height="6.6" rx="1.1"/><rect class="bar1" fill="currentColor" stroke="none" x="8.2" y="3.4" width="3.6" height="9.6" rx="1.1"/><rect class="bar2" fill="currentColor" stroke="none" x="13" y="8" width="3.6" height="5" rx="1.1"/><rect class="base" fill="currentColor" stroke="none" x="2" y="14.4" width="16" height="2.4" rx="1.2"/>"#;
const START_WINDOWS: &str = r#"<rect class="win" fill="currentColor" stroke="none" x="3" y="3" width="6" height="6" rx="1.6"/><rect class="win" fill="currentColor" stroke="none" x="11" y="3" width="6" height="6" rx="1.6"/><rect class="win" fill="currentColor" stroke="none" x="3" y="11" width="6" height="6" rx="1.6"/><rect class="win" fill="currentColor" stroke="none" x="11" y="11" width="6" height="6" rx="1.6"/>"#;
const START_APPLE: &str = r#"<path class="body" fill="currentColor" stroke="none" d="M10 6.7c1-.9 2.2-1.3 3.4-1.1 2.2.3 3.6 2.2 3.6 4.8 0 3.4-2.2 6.9-4.6 6.9-.9 0-1.5-.5-2.4-.5s-1.5.5-2.4.5C5.2 17.3 3 13.8 3 10.4c0-2.6 1.4-4.5 3.6-4.8 1.2-.2 2.4.2 3.4 1.1Z"/><path class="leaf" fill="currentColor" stroke="none" d="M10.3 5.2c-.1-1.9 1-3.3 3-3.6.1 2-1 3.4-3 3.6Z"/>"#;
const START_DOTS: &str = r#"<circle class="dots" fill="currentColor" stroke="none" cx="4.6" cy="4.6" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="10" cy="4.6" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="15.4" cy="4.6" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="4.6" cy="10" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="10" cy="10" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="15.4" cy="10" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="4.6" cy="15.4" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="10" cy="15.4" r="1.75"/><circle class="dots" fill="currentColor" stroke="none" cx="15.4" cy="15.4" r="1.75"/>"#;
const START_ROCKET: &str = r#"<path class="ship" fill="currentColor" stroke="none" fill-rule="evenodd" d="M10 2c2.5 1.7 3.8 4.2 3.8 7 0 1.5-.3 2.8-.8 4H7c-.5-1.2-.8-2.5-.8-4 0-2.8 1.3-5.3 3.8-7Zm0 4.6a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4Z"/><path class="ship" fill="currentColor" stroke="none" d="M5.2 10.2 3.1 12.8v3.3l2.7-1.9c-.4-1.2-.6-2.5-.6-4ZM14.8 10.2l2.1 2.6v3.3l-2.7-1.9c.4-1.2.6-2.5.6-4Z"/><path class="flame" fill="currentColor" stroke="none" d="M8.5 14.4h3L10 18.2Z"/>"#;

impl StartMark {
    /// Bez wyboru decyduje styl: na wyspach okienka, a na pasie znak programu.
    pub fn natural(glass: look::Glass) -> Self {
        if glass == look::Glass::Strip { StartMark::Dockyard } else { StartMark::Windows }
    }
}

/// Rysunek znaku Start (bez obrazka człowieka).
fn start_svg(mark: StartMark) -> &'static str {
    match mark {
        StartMark::Dockyard | StartMark::Own => START_DOCKYARD,
        StartMark::Windows => START_WINDOWS,
        StartMark::Apple => START_APPLE,
        StartMark::Dots => START_DOTS,
        StartMark::Rocket => START_ROCKET,
    }
}

/// Znak na Start w kwadracie `size`, który sam reaguje na kursor. `picture_of` to obrazek człowieka, potrzebny tylko dla `Own`;
/// bez niego zostaje znak ze stylu.
pub fn start_sign<M: 'static>(cx: &mut Cx, id: impl Into<Id>, mark: StartMark, size: f32, picture_of: Option<Picture>) -> Node<M> {
    let id: Id = id.into();
    start_sign_in(cx, id, mark, size, picture_of).id(id)
}

/// To samo w przycisku: rusza się, gdy kursor jest nad `tile`, i kurczy, gdy jest on wciśnięty.
pub fn start_sign_in<M: 'static>(cx: &mut Cx, tile: impl Into<Id>, mark: StartMark, size: f32, picture_of: Option<Picture>) -> Node<M> {
    let tile: Id = tile.into();
    let key = tile.of("start-sign");
    let (hover, held) = (cx.hovered(tile), cx.pressed(tile));
    let mark = if mark == StartMark::Own && picture_of.is_none() { StartMark::natural(theme::look().style.bar.look) } else { mark };
    let goal = match mark {
        _ if !hover => (0.0, 1.0, 0.0),
        StartMark::Windows => (90.0, 1.12, 0.0),
        StartMark::Own | StartMark::Dots => (0.0, 1.14, 0.0),
        StartMark::Apple => (-7.0, 1.1, 0.0),
        StartMark::Rocket => (0.0, 1.0, -2.0),
        StartMark::Dockyard => (0.0, 1.0, 0.0),
    };
    // Obrazek człowieka przy wciśnięciu się nie kurczy: w arkuszu kurczą się tylko rysunki.
    let whole = pose(cx, key, goal, held && mark != StartMark::Own);
    if let (StartMark::Own, Some(image)) = (mark, picture_of) {
        return picture(image, size, size).mat(whole);
    }
    let text = start_svg(mark);
    let node = icon(text, size).filled().mat(whole);
    match mark {
        StartMark::Windows => node.ink(theme::now().accent),
        // Słupki podskakują jeden po drugim, podstawa stoi.
        StartMark::Dockyard => ["bar0", "bar1", "bar2"].into_iter().enumerate().fold(node, |node, (i, class)| {
            let lift = cx.ease(key.of(class), if hover { -1.4 } else { 0.0 }, SPRING.after(50.0 * i as f32));
            node.part(part(class).mat(Mat::shift(0.0, lift)))
        }),
        StartMark::Apple => {
            let turn = cx.ease(key.of("leaf"), if hover { 22.0 } else { 0.0 }, SPRING);
            node.part(part("leaf").mat(Mat::turn(turn).around(pivot(&svg::icon(text), "leaf", 0.0, 1.0))))
        }
        StartMark::Rocket => {
            const FLAME: Run = run(220.0).times(4.0).back();
            let Some(t) = began(cx, key.of("flame"), hover).filter(|t| !cx.still && !FLAME.over(*t)) else { return node };
            cx.soon();
            let long = 1.0 + 0.5 * BOTH.at(FLAME.at(t).unwrap_or(0.0));
            node.part(part("flame").mat(Mat::scale(1.0, long).around(pivot(&svg::icon(text), "flame", 0.5, 0.0))))
        }
        StartMark::Dots | StartMark::Own => node,
    }
}

/* ---- znak asystenta ---- */

/// Znaki do wyboru w Centrum; te same i w tej samej kolejności co `Mark` w src/agent_sign.rs. `Own` i `App` to obrazki z komputera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentMark {
    Buddy,
    Smile,
    Voice,
    Spark,
    Comet,
    Bubble,
    Pointer,
    Robot,
    Fluff,
    Kitty,
    Antenna,
    Flicker,
    Ball,
    Own,
    App,
}

impl AgentMark {
    pub const ALL: [AgentMark; 15] = [
        AgentMark::Buddy, AgentMark::Smile, AgentMark::Voice, AgentMark::Spark, AgentMark::Comet, AgentMark::Bubble, AgentMark::Pointer, AgentMark::Robot, AgentMark::Fluff, AgentMark::Kitty, AgentMark::Antenna,
        AgentMark::Flicker, AgentMark::Ball, AgentMark::Own, AgentMark::App,
    ];
    /// Nazwa w ustawieniach (src/agent_sign.rs).
    pub fn name(self) -> &'static str {
        match self {
            AgentMark::Buddy => "buddy",
            AgentMark::Smile => "smile",
            AgentMark::Voice => "voice",
            AgentMark::Spark => "spark",
            AgentMark::Comet => "comet",
            AgentMark::Bubble => "bubble",
            AgentMark::Pointer => "pointer",
            AgentMark::Robot => "robot",
            AgentMark::Fluff => "fluff",
            AgentMark::Kitty => "kitty",
            AgentMark::Antenna => "antenna",
            AgentMark::Flicker => "flicker",
            AgentMark::Ball => "ball",
            AgentMark::Own => "own",
            AgentMark::App => "app",
        }
    }

    /// Rysunki do wyboru w Centrum, w tej kolejności; pierwszy jest domyślny. Obrazki z komputera wybiera się tam osobno.
    pub fn drawn() -> &'static [AgentMark] {
        &Self::ALL[..13]
    }
    /// Podpis pod znakiem.
    pub fn title(self) -> &'static str {
        match self {
            AgentMark::Buddy => pick("Kumpel", "Buddy"),
            AgentMark::Smile => pick("Uśmiech", "Smile"),
            AgentMark::Voice => pick("Głos", "Voice"),
            AgentMark::Spark => pick("Iskra", "Spark"),
            AgentMark::Comet => pick("Kometa", "Comet"),
            AgentMark::Bubble => pick("Dymek", "Bubble"),
            AgentMark::Pointer => pick("Kursor", "Pointer"),
            AgentMark::Robot => pick("Robot", "Robot"),
            AgentMark::Fluff => pick("Kłębek", "Fluff"),
            AgentMark::Kitty => pick("Kotek", "Kitty"),
            AgentMark::Antenna => pick("Antenka", "Antenna"),
            AgentMark::Flicker => pick("Iskierka", "Flicker"),
            AgentMark::Ball => pick("Kula", "Ball"),
            AgentMark::Own => pick("Własny obrazek", "Own picture"),
            AgentMark::App => pick("Z programu", "From a program"),
        }
    }
    /// Znak o tej nazwie. Nieznany, na przykład z nowszej wersji, zastępuje domyślny.
    pub fn read(name: &str) -> AgentMark {
        Self::ALL.into_iter().find(|mark| mark.name() == name).unwrap_or(AgentMark::Buddy)
    }

    /// Rysunek w jednostkach 20 × 20, bez `<svg>`. `None` dla kuli i obrazków, które rysuje się osobno. Klasa mówi, jak część się
    /// rusza; słupki i kropki mają numery, bo każdy ma swój czas.
    fn drawing(self) -> Option<&'static str> {
        Some(match self {
            AgentMark::Buddy => r#"<path class="skin" d="M8.7 2.7h2.6a6.3 6.3 0 0 1 6.3 6.3v2a6.3 6.3 0 0 1-6.3 6.3H4.6a2.2 2.2 0 0 1-2.2-2.2V9a6.3 6.3 0 0 1 6.3-6.3Z"/><g class="gaze"><path fill="none" stroke="currentColor" class="line hole lids" d="M7.5 7.7v3.2M12.5 7.7v3.2"/></g>"#,
            AgentMark::Smile => r#"<g class="gaze"><path fill="none" stroke="currentColor" class="line hue lids" d="M6 4.5v3.4M14 4.5v3.4" stroke-width="2.7"/></g><path fill="none" stroke="currentColor" class="line lips" d="M3.6 11.8c1.3 2.8 3.5 4.3 6.4 4.3s5.1-1.5 6.4-4.3"/>"#,
            AgentMark::Voice => r#"<path fill="none" stroke="currentColor" class="line beam0" d="M4 8.3v3.4"/><path fill="none" stroke="currentColor" class="line beam1 hue" d="M8 4v12"/><path fill="none" stroke="currentColor" class="line beam2" d="M12 6.4v7.2"/><path fill="none" stroke="currentColor" class="line beam3" d="M16 8.7v2.6"/>"#,
            AgentMark::Spark => r#"<path class="star" d="M8.3 5.3C9.3 8.3 11.4 10.4 14.4 11.4C11.4 12.4 9.3 14.5 8.3 17.5C7.3 14.5 5.2 12.4 2.2 11.4C5.2 10.4 7.3 8.3 8.3 5.3Z"/><path class="hue twin" d="M15.6 2C16 3.3 16.8 4.1 18.1 4.5C16.8 4.9 16 5.7 15.6 7C15.2 5.7 14.4 4.9 13.1 4.5C14.4 4.1 15.2 3.3 15.6 2Z"/>"#,
            AgentMark::Comet => r#"<g class="orbit"><path d="M15.2 4.3C13.9 3.2 12.4 2.6 10.8 2.5C9.2 2.4 7.7 2.8 6.3 3.6C5 4.4 4 5.6 3.4 7C2.8 8.4 2.7 10 3 11.4C3.4 12.9 4.2 14.2 5.3 15.1C6.4 16.1 7.8 16.6 9.2 16.8C10.6 16.9 12 16.5 13.2 15.8C14.4 15.1 15.4 14 15.9 12.7L15.4 12.5C14.9 13.7 13.9 14.6 12.8 15.1C11.7 15.7 10.5 15.9 9.3 15.7C8.1 15.5 7.1 14.9 6.2 14.1C5.4 13.3 4.9 12.2 4.7 11.1C4.5 10 4.7 8.8 5.2 7.8C5.7 6.8 6.5 6.1 7.5 5.6C8.4 5.1 9.5 4.9 10.5 5.1C11.6 5.2 12.5 5.7 13.2 6.4Z"/><circle class="hue" cx="14.2" cy="5.4" r="2.5"/></g>"#,
            AgentMark::Bubble => r#"<path fill="none" stroke="currentColor" class="line" stroke-width="1.5" d="M6.2 3.3h7.6a3.5 3.5 0 0 1 3.5 3.5v4a3.5 3.5 0 0 1-3.5 3.5h-3.5l-3.2 2.5c-.4.3-.9 0-.9-.5v-2a3.5 3.5 0 0 1-3.5-3.5v-4a3.5 3.5 0 0 1 3.5-3.5Z"/><circle class="hue dot0" cx="6.6" cy="8.8" r="1.25"/><circle class="hue dot1" cx="10" cy="8.8" r="1.25"/><circle class="hue dot2" cx="13.4" cy="8.8" r="1.25"/>"#,
            AgentMark::Pointer => r#"<path class="arrow" d="M3 6.9 6.9 17c.4 1 1.7 1 2.1.1l1.9-4.2 4.2-1.9c.9-.4.9-1.7-.1-2.1L4.5 5.4C3.5 5 2.6 5.9 3 6.9Z"/><path class="hue twin" d="M15.6 2C16 3.3 16.8 4.1 18.1 4.5C16.8 4.9 16 5.7 15.6 7C15.2 5.7 14.4 4.9 13.1 4.5C14.4 4.1 15.2 3.3 15.6 2Z"/>"#,
            AgentMark::Robot => r#"<path fill-rule="evenodd" d="M6 3.8h8a3.3 3.3 0 0 1 3.3 3.3v5.8a3.3 3.3 0 0 1-3.3 3.3H6a3.3 3.3 0 0 1-3.3-3.3V7.1A3.3 3.3 0 0 1 6 3.8Zm1 3a2.5 2.5 0 0 0-2.5 2.5v.6A2.5 2.5 0 0 0 7 12.4h6a2.5 2.5 0 0 0 2.5-2.5v-.6A2.5 2.5 0 0 0 13 6.8Z"/><g class="gaze"><path fill="none" stroke="currentColor" class="line hue lids" stroke-width="2" d="M7.7 9.1v1M12.3 9.1v1"/></g><path fill="none" stroke="currentColor" class="line" stroke-width="1.5" d="M.9 8.7v2.6M19.1 8.7v2.6"/>"#,
            AgentMark::Fluff => r#"<path class="skin puff" d="M7.7 4.4A2.4 2.4 0 0 1 12.3 4.4A2.4 2.4 0 0 1 15.7 7.3A2.4 2.4 0 0 1 16.5 11.7A2.4 2.4 0 0 1 14.2 15.7A2.4 2.4 0 0 1 10 17.2A2.4 2.4 0 0 1 5.8 15.7A2.4 2.4 0 0 1 3.5 11.7A2.4 2.4 0 0 1 4.3 7.3A2.4 2.4 0 0 1 7.7 4.4Z"/><path fill="none" stroke="currentColor" class="line hue" stroke-width="2.2" d="M7.6 18.6h.2M12.2 18.6h.2"/><g class="gaze"><g class="lids"><path fill="none" stroke="currentColor" class="line hole" stroke-width="4" d="M7.3 10h.1M12.7 10h.1"/><path fill="none" stroke="currentColor" class="line" stroke-width="1.7" d="M7.8 10.2h.1M12.3 10.2h.1"/></g></g>"#,
            AgentMark::Kitty => r#"<g class="tilt"><path class="skin" d="M3.4 3.2c0-.9 1-1.3 1.7-.8L8 4.6c1.3-.3 2.7-.3 4 0l2.9-2.2c.7-.5 1.7-.1 1.7.8l.3 4.5c.5 1 .7 2.1.7 3.4 0 3.7-3 6.2-7.6 6.2s-7.6-2.5-7.6-6.2c0-1.3.2-2.4.7-3.4Z"/><path fill="none" stroke="currentColor" class="line hole lids" stroke-width="2" d="M6.6 9.3v1.7M13.4 9.3v1.7"/><path fill="none" stroke="currentColor" class="line hole lips" stroke-width="1.2" d="M8 13.2c.2 1.2 1.8 1.2 2 0 .2 1.2 1.8 1.2 2 0"/></g>"#,
            AgentMark::Antenna => r#"<g class="mast"><path fill="none" stroke="currentColor" class="line" stroke-width="1.5" d="M10 7.6 12.2 4"/><circle class="hue bulb" cx="12.8" cy="2.9" r="2"/></g><path class="skin" d="M6.3 6.9h7.4c1.1 0 2 .8 2.2 1.9l1.3 6.2c.3 1.5-.8 2.9-2.3 2.9H5.1c-1.5 0-2.6-1.4-2.3-2.9l1.3-6.2c.2-1.1 1.1-1.9 2.2-1.9Z"/><g class="gaze"><g class="lids"><path fill="none" stroke="currentColor" class="line hole" stroke-width="3.6" d="M7.3 11h.1"/><path fill="none" stroke="currentColor" class="line hole" stroke-width="2.2" d="M12.8 11h.1"/></g></g><path fill="none" stroke="currentColor" class="line hole lips" stroke-width="1.3" d="M8 14.6c.9 1.1 3.1 1.1 4 0"/>"#,
            AgentMark::Flicker => r#"<path class="skin puff" d="M10.9 1.7c.2 2.5 1.7 3.9 3.2 5.5 1.4 1.5 2.3 3.1 2.3 5a6.4 6.4 0 0 1-12.8 0c0-2.1.9-3.7 2.2-4.9.2 1.1.7 1.8 1.5 2.2-.3-3.1 1-5.8 3.6-7.8Z"/><g class="gaze"><path fill="none" stroke="currentColor" class="line hole lids" stroke-width="1.9" d="M7.7 11.2v1.5M12.3 11.2v1.5"/></g><path class="hue twin" d="M16.7 1.6C17 2.7 17.6 3.3 18.7 3.6C17.6 3.9 17 4.5 16.7 5.6C16.4 4.5 15.8 3.9 14.7 3.6C15.8 3.3 16.4 2.7 16.7 1.6Z"/>"#,
            AgentMark::Ball | AgentMark::Own | AgentMark::App => return None,
        })
    }
}

/// Stan znaku asystenta: co pokazać, jak duży i czy coś robi.
#[derive(Clone, Debug, PartialEq)]
pub struct Orb {
    pub mark: AgentMark,
    /// Obrazek człowieka albo programu, gdy `mark` to `Own` lub `App`.
    pub picture: Option<Picture>,
    pub size: f32,
    /// Asystent pracuje: znak się rusza sam.
    pub working: bool,
    /// Słucha: znak rośnie i reaguje na głos (0–1).
    pub listening: bool,
    pub level: f32,
    /// Kolor napisu, jak `currentColor` w CSS.
    pub ink: Color,
    /// Kolor akcentu: części `hue` i skóra podczas pracy.
    pub accent: Color,
    /// Prześwit w plamach (`hole`), czyli kolor tła.
    pub solid: Color,
}

impl Orb {
    pub fn new(mark: AgentMark, size: f32, ink: Color, accent: Color, solid: Color) -> Self {
        Orb { mark, picture: None, size, working: false, listening: false, level: 0.0, ink, accent, solid }
    }
    /// Ten znak w kolorach stylu. Obrazek człowieka albo programu daje się w `picture`.
    pub fn of(mark: AgentMark, size: f32) -> Self {
        let theme = theme::now();
        Orb::new(mark, size, theme.text, theme.accent, theme.solid)
    }
    /// Znak wybrany w Centrum. O obrazek pyta album kluczem `Own("agent <znak> <numer zmiany>")`, a dopóki go nie ma, stoi domyślny.
    pub fn chosen(look: &Look, size: f32) -> Self {
        let name = look.agent.as_str().unwrap_or_default();
        let mark = AgentMark::read(name);
        let mut orb = Orb::of(mark, size);
        if matches!(mark, AgentMark::Own | AgentMark::App) {
            let stamp = look.agent_picture.get("stamp").map(|stamp| stamp.to_string()).unwrap_or_default();
            orb.picture = album::find(&Key::Own(format!("agent {name} {stamp}"))).picture();
        }
        orb
    }
    pub fn working(self, working: bool) -> Self {
        Orb { working, ..self }
    }
    /// Słucha tak głośnego głosu (0–1), a przy `None` nie słucha.
    pub fn hearing(self, level: Option<f32>) -> Self {
        Orb { listening: level.is_some(), level: level.unwrap_or(0.0), ..self }
    }
}

/// Obroty i skale jednej części. `base` to jej wysokość bez tego ruchu, czyli od głosu.
fn moved(class: &str, k: f32, base: f32, working: bool, icon: &Icon) -> Mat {
    let tall = |y: f32| Mat::scale(1.0, y).around(pivot(icon, class, 0.5, 0.5));
    match class {
        "lids" => tall(keys(k, &[(0.44, 1.0), (0.485, 0.12), (0.53, 1.0), (1.0, 1.0)], BOTH, base)),
        "beam0" | "beam1" | "beam2" | "beam3" => tall(base + (0.4 - base) * BOTH.at(k)),
        "twin" if !working => {
            let k = EASE.at(k);
            Mat::scale(0.3 + 0.7 * k, 0.3 + 0.7 * k).then(&Mat::turn(-90.0 * (1.0 - k))).around(pivot(icon, class, 0.5, 0.5))
        }
        "star" | "twin" => {
            let k = 1.0 - 0.28 * BOTH.at(k);
            Mat::scale(k, k).around(pivot(icon, class, 0.5, 0.5))
        }
        "dot0" | "dot1" | "dot2" => Mat::shift(0.0, keys(k, &[(0.25, -1.6), (0.5, 0.0), (1.0, 0.0)], BOTH, 0.0)),
        "arrow" => {
            let deep = keys(k, &[(0.4, 1.0), (0.75, 0.0), (1.0, 0.0)], BOTH, 0.0);
            Mat::scale(1.0 - 0.16 * deep, 1.0 - 0.16 * deep).around(pivot(icon, class, 0.5, 0.5)).then(&Mat::shift(-0.8 * deep, -0.8 * deep))
        }
        "puff" => {
            let k = BOTH.at(k);
            Mat::scale(1.0 + 0.05 * k, 1.0 - 0.1 * k).around(pivot(icon, class, 0.5, 1.0))
        }
        "gaze" => Mat::shift(keys(k, &[(0.12, 0.0), (0.18, -1.4), (0.44, -1.4), (0.52, 1.4), (0.82, 1.4), (0.9, 0.0), (1.0, 0.0)], BOTH, 0.0), 0.0),
        "tilt" => Mat::turn(nod(k)).around(pivot(icon, class, 0.5, 1.0)),
        "mast" => Mat::turn(-9.0 + 18.0 * BOTH.at(k)).around(pt(10.0, 7.6)),
        "orbit" => Mat::turn(360.0 * if working { k } else { EASE.at(k) }).around(MIDDLE),
        _ => Mat::ID,
    }
}

/// Kiwnięcie w obie strony, w stopniach.
fn nod(k: f32) -> f32 {
    keys(k, &[(0.25, -7.0), (0.75, 7.0)], BOTH, 0.0)
}

/// Ruchy w trakcie pracy. W rysunku część leży czasem w innej, więc te wewnętrzne są tu pierwsze.
const WORK: [(&str, Run); 16] = [
    ("lids", run(3200.0).always()),
    ("beam0", run(520.0).always().back()),
    ("beam1", run(680.0).late(-400.0).always().back()),
    ("beam2", run(600.0).late(-150.0).always().back()),
    ("beam3", run(460.0).late(-300.0).always().back()),
    ("star", run(1100.0).always().back()),
    ("twin", run(1100.0).late(-1100.0).always().back()),
    ("dot0", run(1200.0).always()),
    ("dot1", run(1200.0).late(140.0).always()),
    ("dot2", run(1200.0).late(280.0).always()),
    ("arrow", run(1100.0).always()),
    ("puff", run(550.0).always().back()),
    ("gaze", run(3200.0).always()),
    ("tilt", run(1500.0).always()),
    ("mast", run(800.0).always().back()),
    ("orbit", run(1100.0).always()),
];

/// Pod kursorem jeden krótki ruch.
const TOUCH: [(&str, Run); 15] = [
    ("lids", run(700.0)),
    ("beam0", run(240.0).times(4.0).back()),
    ("beam1", run(240.0).late(60.0).times(4.0).back()),
    ("beam2", run(240.0).late(120.0).times(4.0).back()),
    ("beam3", run(240.0).late(180.0).times(4.0).back()),
    ("star", run(280.0).times(2.0).back()),
    ("twin", run(700.0)),
    ("dot0", run(700.0)),
    ("dot1", run(700.0).late(90.0)),
    ("dot2", run(700.0).late(180.0)),
    ("arrow", run(500.0)),
    ("puff", run(220.0).times(2.0).back()),
    ("tilt", run(700.0)),
    ("mast", run(200.0).times(4.0).back()),
    ("orbit", run(900.0)),
];

/// Kiwanie obrazka: w pracy bez przerwy, pod kursorem raz.
const SHAKE: [Run; 2] = [run(1500.0).always(), run(700.0)];
/// Światło w kuli wiruje w pracy, a pod kursorem wolniej.
const WHIRL: [f64; 2] = [1300.0, 2400.0];
/// Przerwa między klatkami, gdy asystent pracuje.
const WORKING: f64 = 16.0;

/// O ile rosną oczy, usta i słupki od głosu: (część, w ciszy, przy najgłośniejszym).
const VOICE: [(&str, f32, f32); 6] = [("lids", 1.0, 0.3), ("lips", 1.0, 0.3), ("beam0", 0.5, 1.4), ("beam1", 0.5, 0.75), ("beam2", 0.5, 1.4), ("beam3", 0.5, 1.4)];

impl Orb {
    /// Znak asystenta, który sam reaguje na kursor. `id` musi być jedyne w oknie.
    pub fn node<M: 'static>(&self, cx: &mut Cx, id: impl Into<Id>) -> Node<M> {
        let id: Id = id.into();
        self.node_in(cx, id).id(id)
    }

    /// To samo w przycisku: pod kursorem jest wtedy, gdy jest nad nim `tile`. W trakcie pracy zmienia się w każdej klatce,
    /// więc kto go wstawia, daje mu własną warstwę (`layer`).
    pub fn node_in<M: 'static>(&self, cx: &mut Cx, tile: impl Into<Id>) -> Node<M> {
        let tile: Id = tile.into();
        let key = tile.of("orb");
        let (hover, held, still) = (cx.hovered(tile), cx.pressed(tile), cx.still);
        let mark = match self.mark {
            AgentMark::Own | AgentMark::App if self.picture.is_none() => AgentMark::Buddy,
            mark => mark,
        };
        let quick = over(if self.listening { 90.0 } else { 0.0 }, Curve::Linear);
        let loud = self.listening && !still;
        let grow = cx.ease(key.of("loud"), if loud { 1.0 + self.level * 0.36 } else { 1.0 }, over(90.0, Curve::Linear));
        let whole = pose(cx, key, (0.0, if hover { 1.14 } else { 1.0 }, 0.0), held).then(&Mat::scale(grow, grow));

        let working = began(cx, key.of("working"), self.working).filter(|_| !still);
        let touched = began(cx, key.of("hover"), hover && !self.working).filter(|_| !still);
        let node = match (mark.drawing(), self.picture.clone()) {
            (Some(shapes), _) => {
                let text = format!(r#"<svg viewBox="0 0 20 20" fill="currentColor" stroke="none" stroke-width="2.1">{shapes}</svg>"#);
                let drawn = svg::icon(&text);
                let skin = cx.tint(key.of("skin"), if self.working { self.accent } else { self.ink }, over(300.0, PLAIN));
                let mut node = icon(&text, self.size).ink(self.ink).part(part("skin").ink(skin)).part(part("hue").ink(self.accent)).part(part("hole").ink(self.solid));
                let has = |class: &str| drawn.parts.iter().any(|part| part.class.iter().any(|own| own == class));
                let mut bases = VOICE.map(|(class, rest, more)| (class, cx.ease(key.of(class), if loud { rest + more * self.level } else { 1.0 }, quick)));
                let (list, t) = if let Some(t) = working { (&WORK[..], t) } else { (&TOUCH[..], touched.unwrap_or(f64::INFINITY)) };
                for (class, how) in list.iter().filter(|(class, _)| has(class)) {
                    if !how.over(t) {
                        if working.is_some() { cx.later(WORKING) } else { cx.soon() }
                    }
                    let Some(k) = how.at(t) else { continue };
                    let base = bases.iter_mut().find(|(name, _)| name == class).map_or(1.0, |(_, tall)| std::mem::replace(tall, 1.0));
                    node = node.part(part(class).mat(moved(class, k, base, working.is_some(), &drawn)));
                }
                for (class, tall) in bases.into_iter().filter(|(class, tall)| *tall != 1.0 && has(class)) {
                    node = node.part(part(class).mat(Mat::scale(1.0, tall).around(pivot(&drawn, class, 0.5, 0.5))));
                }
                node
            }
            (None, Some(image)) if mark != AgentMark::Ball => {
                let (how, t) = if let Some(t) = working { (SHAKE[0], t) } else { (SHAKE[1], touched.unwrap_or(f64::INFINITY)) };
                if !how.over(t) {
                    if working.is_some() { cx.later(WORKING) } else { cx.soon() }
                }
                picture(image, self.size, self.size).cover().round(self.size / 2.0).mat(Mat::turn(how.at(t).map_or(0.0, nod)))
            }
            _ => {
                // Obrót się nie zaczyna od nowa, gdy zmienia się jego powód, tylko zmienia tempo.
                let turn = began(cx, key.of("whirl"), self.working || hover).filter(|_| !still).map_or(0.0, |t| {
                    cx.later(WORKING);
                    (t / WHIRL[hover as usize]).fract() as f32 * 360.0
                });
                ball(self.size, self.working, turn)
            }
        };
        node.mat(whole).when(self.listening && still, |node| node.opacity(0.6 + 0.4 * self.level))
    }
}

/* ---- kula ---- */

/// Barwy dookoła kuli, od czterdziestego stopnia zgodnie z zegarem.
const WHEEL: [Color; 8] = [rgb(0x1746ff), rgb(0x3aa6ff), rgb(0xc9f4ff), rgb(0x46b4ff), rgb(0x8a6bff), rgb(0xff8fd0), rgb(0x5a5cff), rgb(0x1746ff)];
/// Bok obrazka ze światłem i ile razy jest on szerszy od kuli, żeby jego brzegu nie było widać.
const LIGHT: usize = 64;
const WIDER: f32 = 1.2;

thread_local! {
    static INSIDE: OnceCell<Picture> = const { OnceCell::new() };
}

/// Rozmyte światło w środku kuli. Rozmycie rośnie razem z kulą, więc jeden obrazek pasuje do każdego rozmiaru.
fn inside() -> Picture {
    let unit = LIGHT as f32 / WIDER; // tyle punktów ma średnica kuli
    let half = kernel(0.11 * unit);
    let edge = half.len() - 1;
    let side = LIGHT + 2 * edge;
    let mut now: Vec<[f32; 3]> = (0..side * side).map(|i| {
        let (x, y) = ((i % side) as f64 + 0.5 - side as f64 / 2.0, (i / side) as f64 + 0.5 - side as f64 / 2.0);
        let at = (x.atan2(-y) / TAU - 40.0 / 360.0).rem_euclid(1.0) as f32 * 7.0;
        let c = WHEEL[at as usize].mix(WHEEL[at as usize + 1], at.fract());
        [c.b, c.g, c.r]
    }).collect();
    // Dwa razy wierszami, a obraz za każdym razem się obraca, więc za drugim są to kolumny.
    for _ in 0..2 {
        let mut next = vec![[0.0; 3]; side * side];
        for (y, line) in now.chunks_exact(side).enumerate() {
            for x in 0..side {
                let see = |x: isize| line[x.clamp(0, side as isize - 1) as usize];
                next[x * side + y] = std::array::from_fn(|c| half.iter().enumerate().map(|(i, k)| k * if i == 0 { see(x as isize)[c] } else { see(x as isize - i as isize)[c] + see(x as isize + i as isize)[c] }).sum());
            }
        }
        now = next;
    }
    let data = (0..LIGHT * LIGHT).flat_map(|i| {
        let [b, g, r] = now[(i / LIGHT + edge) * side + i % LIGHT + edge].map(|v| (v * 255.0 + 0.5) as u8);
        [b, g, r, 255]
    }).collect();
    Picture::new(LIGHT as u32, LIGHT as u32, data)
}

/// Dawny znak: szklana kula ze światłem w środku, obróconym o `turn` stopni. W trakcie pracy mocniej świeci.
fn ball<M: 'static>(size: f32, working: bool, turn: f32) -> Node<M> {
    let light = INSIDE.with(|kept| kept.get_or_init(inside).clone());
    draw(size, size, move |r: Rect, _| {
        let size = r.w;
        let round = size / 2.0;
        // Rozmiar światła jak `circle` w CSS: do najdalszego rogu.
        let glow = |x: f32, y: f32, far: f32, color: Color| {
            let long = x.max(1.0 - x).hypot(y.max(1.0 - y)) * far * size;
            Cmd::Fill(Shape::Box(r, [0.0; 4]), Paint::Radial { at: pt(r.x + x * size, r.y + y * size), r: Size { w: long, h: long }, stops: vec![(0.0, color), (1.0, color.alpha(0.0))] })
        };
        let ring = 0.045 * size;
        let (blur, halo) = if working { (0.75, rgb(0x56a0ff).alpha(0.75)) } else { (0.4, rgb(0x3f8cff).alpha(0.4)) };
        vec![
            Cmd::Shadow { rect: r, round, blur: blur * size, color: halo },
            Cmd::Push { mat: Mat::ID, clip: Some((r, round)), opacity: 1.0, mask: None },
            Cmd::Push { mat: Mat::turn(turn).around(r.center()), clip: None, opacity: 1.0, mask: None },
            Cmd::Picture { picture: light.clone(), to: r.middle(size * WIDER), round: 0.0, opacity: 1.0, cover: false },
            Cmd::Pop,
            glow(0.5, 1.18, 0.58, rgb(0x080a3c).alpha(0.72)),
            glow(0.33, 0.24, 0.24, white(0.92)),
            Cmd::Line(Shape::Box(r.grow(-ring / 2.0), [round - ring / 2.0; 4]), white(0.28).into(), Pen { square: true, ..pen(ring) }),
            Cmd::Pop,
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, node::{row, Pack}, stage::{Pointer, Stage, View}};
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn every_mark_has_a_drawing_or_is_a_picture_or_a_ball() {
        let marks = [
            AgentMark::Buddy,
            AgentMark::Smile,
            AgentMark::Voice,
            AgentMark::Spark,
            AgentMark::Comet,
            AgentMark::Bubble,
            AgentMark::Pointer,
            AgentMark::Robot,
            AgentMark::Fluff,
            AgentMark::Kitty,
            AgentMark::Antenna,
            AgentMark::Flicker,
            AgentMark::Ball,
            AgentMark::Own,
            AgentMark::App,
        ];
        assert!(marks.iter().all(|&mark| mark.drawing().is_some() || matches!(mark, AgentMark::Ball | AgentMark::Own | AgentMark::App)));
        assert_eq!((AgentMark::drawn().first(), AgentMark::drawn().last()), (Some(&AgentMark::Buddy), Some(&AgentMark::Ball)));
        assert!(marks.iter().all(|mark| AgentMark::read(mark.name()) == *mark) && AgentMark::read("gołąb") == AgentMark::Buddy);
        let names: std::collections::HashSet<_> = marks.iter().map(|mark| mark.name()).collect();
        assert_eq!(names.len(), marks.len(), "nazwy znaków są różne");
    }

    /// Znak w przycisku 40 na 40, jak na pasku.
    struct Tile<F: Fn(&mut Cx) -> Node<()> + 'static>(F);

    impl<F: Fn(&mut Cx) -> Node<()> + 'static> View for Tile<F> {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            let sign = (self.0)(cx);
            row([sign]).size(40.0, 40.0).pack(Pack::Center).click(()).id("tile")
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    fn tile<F: Fn(&mut Cx) -> Node<()> + 'static>(sign: F) -> Stage<Tile<F>> {
        Stage::new(Tile(sign), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 40.0, h: 40.0 }, 1.0))
    }

    /// Idzie klatka po klatce, aż nic się nie rusza, i mówi, ile to trwało.
    fn settle<V: View>(stage: &mut Stage<V>, from: f64) -> f64 {
        let mut now = from;
        stage.frame(now);
        while let Some(due) = stage.due() {
            now = due.max(now + 4.0);
            stage.frame(now);
            assert!(now < from + 5000.0, "nie kończy się samo");
        }
        now - from
    }

    fn orb(mark: AgentMark) -> Orb {
        Orb::new(mark, 20.0, white(0.94), rgb(0x4fb0fe), rgb(0x1c1c1e))
    }

    #[test]
    fn every_mark_moves_once_under_the_pointer_and_only_then() {
        let inside = pt(20.0, 20.0);
        for (mark, long) in [(AgentMark::Buddy, 700.0), (AgentMark::Voice, 1140.0), (AgentMark::Bubble, 880.0), (AgentMark::Comet, 900.0), (AgentMark::Fluff, 700.0), (AgentMark::Pointer, 700.0), (AgentMark::Antenna, 800.0)] {
            let mut stage = tile(move |cx| orb(mark).node_in(cx, "tile"));
            assert_eq!(settle(&mut stage, 1000.0), 0.0, "{mark:?} w spokoju stoi");
            let rest = stage.shot().data;
            stage.pointer(Pointer::Move(inside), 2000.0);
            let took = settle(&mut stage, 2000.0);
            assert!((long..long + 10.0).contains(&took), "{mark:?}: {took}");
            assert_ne!(stage.shot().data, rest, "{mark:?} zostaje większy");
            stage.pointer(Pointer::Leave, 5000.0);
            assert!((550.0..560.0).contains(&settle(&mut stage, 5000.0)), "{mark:?} wraca na sprężynie");
            assert_eq!(stage.shot().data, rest);
        }
    }

    #[test]
    fn a_working_mark_moves_all_the_time_and_stops_with_the_work() {
        for mark in [AgentMark::Buddy, AgentMark::Smile, AgentMark::Voice, AgentMark::Spark, AgentMark::Comet, AgentMark::Bubble, AgentMark::Robot, AgentMark::Kitty, AgentMark::Flicker, AgentMark::Ball] {
            let working = Rc::new(Cell::new(true));
            let see = working.clone();
            let mut stage = tile(move |cx| Orb { working: see.get(), ..orb(mark) }.node_in(cx, "tile"));
            stage.frame(1000.0);
            assert_eq!(stage.due(), Some(1016.0), "{mark:?}");
            stage.cx.motion.still = true;
            stage.frame(1016.0);
            assert_eq!(stage.due(), None, "{mark:?}: animacje wyłączone");
            stage.cx.motion.still = false;
            working.set(false);
            assert!(settle(&mut stage, 1100.0) < 310.0, "{mark:?}: kolor gaśnie, a ruch ustaje od razu");
        }
    }

    #[test]
    fn delays_work_like_in_a_style_sheet() {
        let late = run(700.0).late(90.0);
        assert_eq!((late.at(89.0), late.at(90.0), late.at(790.0), late.over(790.0)), (None, Some(0.0), None, true));
        let ahead = run(680.0).late(-400.0).always().back();
        assert!((ahead.at(0.0).unwrap() - 400.0 / 680.0).abs() < 1e-6 && (ahead.at(280.0).unwrap() - 1.0).abs() < 1e-6 && ahead.at(620.0).unwrap() < 0.51);
        assert!(run(220.0).times(4.0).back().at(879.9).unwrap() < 0.01, "cztery przejścia kończą się na początku");
    }

    #[test]
    fn eyes_close_around_their_own_middle() {
        let drawn = |mark: AgentMark| svg::icon(&format!("<svg>{}</svg>", mark.drawing().unwrap()));
        let buddy = pivot(&drawn(AgentMark::Buddy), "lids", 0.5, 0.5);
        assert!((buddy.x - 10.0).abs() < 1e-3 && (buddy.y - 9.3).abs() < 1e-3, "{buddy:?}");
        let fluff = pivot(&drawn(AgentMark::Fluff), "lids", 0.5, 0.5);
        assert!((fluff.x - 10.05).abs() < 1e-3 && (fluff.y - 10.1).abs() < 1e-3, "obie pary kresek razem: {fluff:?}");
        let shut = moved("lids", 0.485, 1.0, true, &drawn(AgentMark::Buddy));
        assert!((shut.apply(pt(7.5, 7.7)).y - (9.3 - 1.6 * 0.12)).abs() < 1e-3);
        assert!((moved("gaze", 0.3, 1.0, true, &drawn(AgentMark::Buddy)).x + 1.4).abs() < 1e-3);
    }

    #[test]
    fn a_voice_opens_the_mark_and_silence_rests() {
        let level = Rc::new(Cell::new(0.0));
        let see = level.clone();
        let mut stage = tile(move |cx| Orb { listening: true, level: see.get(), ..orb(AgentMark::Voice) }.node_in(cx, "tile"));
        assert_eq!(settle(&mut stage, 1000.0), 0.0);
        let quiet = stage.shot().data;
        level.set(1.0);
        assert!((90.0..100.0).contains(&settle(&mut stage, 2000.0)));
        assert_ne!(stage.shot().data, quiet);
    }

    #[test]
    fn bars_jump_one_after_another_and_the_flame_flickers_four_times() {
        let start = |mark: StartMark| tile(move |cx| start_sign_in(cx, "tile", mark, 20.0, None));
        for (mark, long) in [(StartMark::Dockyard, 650.0), (StartMark::Rocket, 880.0), (StartMark::Windows, 550.0), (StartMark::Apple, 550.0), (StartMark::Dots, 550.0)] {
            let mut stage = start(mark);
            assert_eq!(settle(&mut stage, 1000.0), 0.0, "{mark:?} w spokoju stoi");
            stage.pointer(Pointer::Move(pt(20.0, 20.0)), 2000.0);
            let took = settle(&mut stage, 2000.0);
            assert!((long..long + 10.0).contains(&took), "{mark:?}: {took}");
        }
    }

    #[test]
    fn a_picture_fits_whole_on_start_and_fills_the_circle_of_the_assistant() {
        let tall = Picture::new(10, 20, [40, 80, 200, 255].repeat(200));
        let image = tall.clone();
        let mut start = tile(move |cx| start_sign_in(cx, "tile", StartMark::Own, 20.0, Some(image.clone())));
        start.frame(1000.0);
        let seen = |shot: &Picture, x: usize, y: usize| shot.data[(y * 40 + x) * 4 + 3];
        let shot = start.shot();
        assert_eq!((seen(&shot, 20, 11), seen(&shot, 20, 28), seen(&shot, 12, 20)), (255, 255, 0), "`contain`");
        let mut agent = tile(move |cx| Orb { picture: Some(tall.clone()), ..orb(AgentMark::Own) }.node_in(cx, "tile"));
        agent.frame(1000.0);
        let shot = agent.shot();
        assert_eq!((seen(&shot, 12, 20), seen(&shot, 20, 11), seen(&shot, 11, 11)), (255, 255, 0), "`cover` w kole");
    }

    #[test]
    fn a_missing_picture_gives_the_usual_mark() {
        let shot = |mark: AgentMark| {
            let mut stage = tile(move |cx| orb(mark).node_in(cx, "tile"));
            stage.frame(1000.0);
            stage.shot().data
        };
        assert_eq!(shot(AgentMark::Own), shot(AgentMark::Buddy));
        assert_eq!(StartMark::natural(look::Glass::Islands), StartMark::Windows);
        assert_eq!(StartMark::natural(look::Glass::Strip), StartMark::Dockyard);
    }
}
