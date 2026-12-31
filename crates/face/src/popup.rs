//! Wspólna rama okienek nad paskiem: szkło z cieniem, żywe
//! tło, wejście od strony paska, a w wyspie wyrastanie z pigułki. Okno jest o `ROOM` większe od karty, bo cień rysujemy sami.

use crate::{
    life::Life,
    look::{self, Edge},
    sky::Kind,
    theme,
};
use canvas::{
    color::black,
    curve::{keys, over, Curve, Move, BOTH, EASE},
    geom::{pt, rect, Edges, Mat, Rect},
    layout::measure,
    node::{blank, column, icon, part, Id, Node, Place, Role},
    stage::{Cx, View},
};
use serde::Deserialize;

/// Przezroczysty zapas po bokach oraz nad i pod kartą, taki sam jak `Popup::ROOM` w src/main.rs.
pub const ROOM: (f32, f32) = (8.0, 10.0);
/// Miejsca w pigułce liczą się od krawędzi ekranu, a karta stoi tyle pod nią.
const DROP: f32 = 10.0;
const GROW: f32 = 460.0;
/// Krócej niż `FADE` w src/pill.rs.
const SHUT: f32 = 210.0;
const SMOOTH: Curve = Curve::Bezier(0.22, 1.0, 0.3, 1.0);
const HOP: Curve = Curve::Table(&[
    (0.0, 0.0), (0.025, 0.018), (0.05, 0.07), (0.1, 0.239), (0.15, 0.443), (0.2, 0.641), (0.25, 0.806), (0.3, 0.927), (0.35, 1.004), (0.4, 1.044), (0.45, 1.056), (0.5, 1.05), (0.55, 1.036), (0.6, 1.02), (0.65, 1.007), (0.7, 0.999), (0.77, 0.995),
    (0.85, 0.996), (1.0, 1.0),
]);
/// Wejście i zejście zwykłego okienka.
const COME: Move = over(190.0, Curve::Bezier(0.2, 0.8, 0.2, 1.0));
const GO: f32 = 90.0;

/// Skąd okienko wyrasta (`Seed` z src/pill.rs): pigułka względem środka i górnego brzegu karty.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Seed {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub aside: f32,
    /// Tak szeroka będzie, zanim okienko do niej wróci.
    pub rest: f32,
    pub marks: Marks,
}

/// Rzeczy z pigułki, które przelatują na swoje miejsce w karcie: `[x, y, szerokość, wysokość]` od środka ekranu i jego góry.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Marks {
    pub cover: Option<[f32; 4]>,
    pub clock: Option<[f32; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Cover,
    Clock,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stand {
    Shut,
    Open,
    /// Ile z każdego ruchu zdążyło się stać, zanim kazano wracać: przycięcie, krycie, przelot i wejście.
    Leaving { clip: (Rect, f32), shown: f32, flown: f32 },
}

/// Okienko, które program umie otworzyć i zamknąć.
pub trait Popup: View {
    fn frame(&mut self) -> &mut Frame;
    /// Właśnie się otwiera, więc niech będzie jak nowe: bez starego przewinięcia, zaznaczenia i pytań „Na pewno?”.
    fn opened(&mut self, _cx: &mut Cx) {}
    fn closed(&mut self, _cx: &mut Cx) {}
}

pub struct Frame {
    seed: Option<Seed>,
    stand: Stand,
    since: f64,
    /// Karta tak wysoka jak treść, a nie jak okno (`hug` na stronie).
    pub hug: bool,
    /// Karta węższa niż jej okno, wtedy stoi na jego środku.
    pub wide: Option<f32>,
    life: Life,
    /// Przycięcie i krycie z ostatniej klatki, od których zaczyna się zamykanie.
    clip: (Rect, f32),
    shown: f32,
    flown: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Jak daleko zaszedł ruch o takiej długości i opóźnieniu, w ułamku czasu.
fn part_of(t: f32, how: Move) -> f32 {
    how.curve.at(((t - how.late) / how.ms).clamp(0.0, 1.0))
}

impl Default for Frame {
    fn default() -> Self {
        Frame { seed: None, stand: Stand::Shut, since: 0.0, hug: false, wide: None, life: Life::new(true), clip: (Rect::default(), 0.0), shown: 0.0, flown: 0.0 }
    }
}

impl Frame {
    pub fn hugging() -> Self {
        Frame { hug: true, ..Frame::default() }
    }
    /// `seed`, gdy okienko stoi na pigułce i ma z niej wyrosnąć.
    pub fn open(&mut self, seed: Option<Seed>, cx: &mut Cx) {
        (self.seed, self.stand, self.since) = (seed, Stand::Open, cx.now);
        self.life.show(true);
        // Klawiatura mogła zostać tam, gdzie była przed zamknięciem. Kto ma ją od razu, prosi o nią w `opened`.
        cx.blur();
        cx.redraw();
    }
    pub fn close(&mut self, cx: &mut Cx) {
        if self.stand == Stand::Open {
            (self.stand, self.since) = (Stand::Leaving { clip: self.clip, shown: self.shown, flown: self.flown }, cx.now);
            self.life.show(false);
            cx.blur(); // migający kursor budziłby schowane okienko
            cx.redraw();
        }
    }
    pub fn is_open(&self) -> bool {
        self.stand == Stand::Open
    }
    /// Czy wyrosło z pigułki. Kilka okienek ma wtedy inny układ.
    pub fn grown(&self) -> bool {
        self.seed.is_some()
    }
    pub fn sky(&mut self, sky: Option<(Kind, bool)>) {
        self.life.sky(sky);
    }
    pub fn play(&mut self, on: bool) {
        self.life.play(on);
    }

    fn passed(&self, cx: &Cx) -> f32 {
        (cx.now - self.since) as f32
    }

    /// Karta z treścią. Każde dziecko wchodzi osobno, więc `kids` to te same części, które na stronie były dziećmi `body`;
    /// tej, w której coś przelatuje z pigułki (`fly`), nie wolno przepuszczać przez `enter`.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, kids: Vec<Node<M>>) -> Node<M> {
        let theme = theme::now();
        let look = theme::look();
        cx.ring = theme.focus;
        let top = look.style.bar.edge == Edge::Top;
        let (wide, room) = (self.wide.unwrap_or(cx.size.w - 2.0 * ROOM.0), cx.size.h - 2.0 * ROOM.1);
        // `border: 1px` na stronie zajmuje miejsce, a krawędź tutaj nie.
        let inside = column(kids).pad(Edges::all(1.0)).w(wide);
        let inside = if self.hug { inside.max_h(room) } else { inside.h(room) };
        // Wysokość liczy się od razu, bo z poprzedniej klatki byłaby stara za każdym razem, gdy treść się zmieni.
        let high = if self.hug { rect(0.0, 0.0, wide, measure(&inside, Some(wide), cx.words()).h.min(room)).snap(cx.scale).h } else { room };
        let mut body = column::<M>([]).id("card").w(wide).glass(theme.tint, theme.solid).edge(1.0, theme.edge).round(theme.large).shadow(0.0, 3.0, 9.0, black(0.28)).ink(theme.text);
        body = if self.hug { body.max_h(room) } else { body.h(room) };
        self.life.style(match look.style.life {
            look::Life::None => "none",
            look::Life::Wave => "wave",
            look::Life::Aurora => "aurora",
            look::Life::Light => "light",
            look::Life::Weather => "weather",
        });
        self.life.accent(theme.accent, !theme.light);
        body = body.kid(theme::light(theme.large - 1.0, &theme, look.mac_windows()).place(Place { l: Some(1.0), t: Some(1.0), r: Some(1.0), b: Some(1.0) }));
        body = if self.life.painter().is_some() {
            let behind = self.life.node(cx, "life", wide, high, (0.0, wide)).at(0.0, 0.0).layer();
            body.kid(blank().size(wide, high).round(theme.large).clip().at(0.0, 0.0).layer().kid(behind)).kid(inside.layer())
        } else {
            body.kid(inside)
        };
        let (still, t) = (cx.still, self.passed(cx));
        let away = |far: f32| if top { -far } else { far };
        let pivot = (0.5, if top || self.grown() { 0.0 } else { 1.0 });

        let whole = (rect(-12.0, -14.0, wide + 24.0, high + 30.0), theme.large);
        let (shown, mat, clip, busy) = match (self.stand, &self.seed) {
            (Stand::Shut, _) => (1.0, Mat::ID, None, false),
            (Stand::Open, Some(seed)) => {
                if still {
                    ((t / 120.0).min(1.0), Mat::ID, None, t < 120.0)
                } else {
                    let from = pill(seed, wide, seed.width, seed.aside);
                    let near = SMOOTH.at((t / GROW).min(1.0));
                    let size = keys((t / (GROW + 120.0)).min(1.0), &[(0.0, 1.0), (0.42, 1.011), (0.72, 0.998), (1.0, 1.0)], BOTH, 1.0);
                    self.flown = HOP.at((t / 620.0).min(1.0));
                    ((t / 70.0).min(1.0), Mat::scale(size, size), Some(between(from, whole, near)), t < 660.0)
                }
            }
            (Stand::Open, None) => {
                let near = part_of(t, COME);
                let mat = if still { Mat::ID } else { Mat::scale(mix(0.98, 1.0, near), mix(0.98, 1.0, near)).then(&Mat::shift(0.0, away(14.0) * (1.0 - near))) };
                (near, mat, None, t < COME.ms)
            }
            (Stand::Leaving { clip, shown, .. }, Some(seed)) => {
                if still {
                    (shown * (1.0 - t / GO).max(0.0), Mat::ID, None, t < GO)
                } else {
                    // Rozwinięta pigułka zdążyła się pod okienkiem zwinąć, więc wraca się do niej w spoczynku.
                    let home = pill(seed, wide, if seed.rest > 0.0 { seed.width.min(seed.rest) } else { seed.width }, 0.0);
                    let near = Curve::Bezier(0.4, 0.0, 0.2, 1.0).at((t / SHUT).min(1.0));
                    (1.0 - ((t - SHUT + 60.0) / 60.0).clamp(0.0, 1.0), Mat::ID, Some(between(clip, home, near)), t < SHUT)
                }
            }
            (Stand::Leaving { shown, .. }, None) => {
                let left = (t / GO).min(1.0);
                (shown * (1.0 - left), if still { Mat::ID } else { Mat::shift(0.0, away(8.0) * left) }, None, t < GO)
            }
        };
        if busy {
            cx.soon();
        }
        (self.shown, self.clip) = (shown, clip.unwrap_or(whole));
        // Zupełnie przezroczysta karta nie miałaby miejsc, a pierwsza klatka ma je już znać.
        let body = body.opacity(shown.max(0.01)).mat(mat).pivot(pivot.0, pivot.1).layer();
        let place = pt((cx.size.w - wide) / 2.0, if self.hug && !top { ROOM.1 + room - high } else { ROOM.1 });
        // Okno jest tak wysokie, jak karta może być, więc puste miejsce ma przepuszczać kliknięcia.
        cx.reach = (self.hug && !busy && self.is_open()).then(|| rect(0.0, place.y - ROOM.1, cx.size.w, high + 2.0 * ROOM.1));
        let body = match clip {
            Some((cut, round)) => {
                let body = body.at(-cut.x, -cut.y);
                blank().size(cut.w, cut.h).round(round).clip().layer().at(place.x + cut.x, place.y + cut.y).kid(body)
            }
            // Karta trzyma się paska dolną krawędzią, także w połowie zmiany wysokości.
            None if self.hug && !top => body.place(Place { l: Some(place.x), b: Some(ROOM.1), ..Place::default() }),
            None => body.at(place.x, place.y),
        };
        blank().full().kid(body)
    }

    /// Część karty, która przy wyrastaniu wchodzi z góry, a przy powrocie gaśnie. Bez wyspy nic nie robi.
    pub fn enter<M>(&self, cx: &mut Cx, node: Node<M>) -> Node<M> {
        let t = self.passed(cx);
        match (&self.seed, self.stand) {
            (Some(_), Stand::Open) if !cx.still && t < 360.0 => {
                let near = part_of(t, over(300.0, SMOOTH).after(60.0));
                node.opacity(near.max(0.01)).mat(Mat::shift(0.0, -10.0 * (1.0 - near))).layer()
            }
            (Some(_), Stand::Leaving { .. }) if !cx.still => node.opacity((1.0 - t / 110.0).max(0.01)).layer(),
            _ => node,
        }
    }

    /// Sąsiad rzeczy, która przelatuje: rozjaśnia się obok niej.
    pub fn beside<M>(&self, cx: &mut Cx, node: Node<M>) -> Node<M> {
        let t = self.passed(cx);
        match (&self.seed, self.stand) {
            (Some(_), Stand::Open) if !cx.still && t < 350.0 => node.opacity(part_of(t, over(260.0, Curve::Linear).after(90.0)).max(0.01)).layer(),
            _ => node,
        }
    }

    /// Rzecz, która przylatuje z pigułki i do niej wraca. `id` musi być tylko jej.
    pub fn fly<M: 'static>(&self, cx: &mut Cx, mark: Mark, id: impl Into<Id>, node: Node<M>) -> Node<M> {
        let id = id.into();
        let from = self.seed.as_ref().and_then(|seed| match mark {
            Mark::Cover => seed.marks.cover,
            Mark::Clock => seed.marks.clock,
        });
        let t = self.passed(cx);
        // Ile drogi z karty do pigułki jeszcze zostało albo już minęło.
        let away = match self.stand {
            Stand::Open => 1.0 - HOP.at((t / 620.0).min(1.0)),
            Stand::Leaving { flown, .. } => 1.0 - flown * (1.0 - SMOOTH.at((t / SHUT).min(1.0))),
            Stand::Shut => 0.0,
        };
        let holder = blank().id(id);
        let (Some([x, y, _, high]), Some(to), Some(card), true) = (from, cx.place(id), cx.place("card"), away != 0.0 && !cx.still) else { return holder.kid(node) };
        let scale = high / to.h.max(1.0);
        let mat = Mat::scale(mix(1.0, scale, away), mix(1.0, scale, away)).then(&Mat::shift((x + card.w / 2.0 - (to.x - card.x)) * away, (y - DROP - (to.y - card.y)) * away));
        holder.kid(node.mat(mat).pivot(0.0, 0.0).layer())
    }
}

/// Pigułka jako przycięcie karty o szerokości `wide`; to, co wystaje poza kartę, zostaje na jej brzegu.
fn pill(seed: &Seed, wide: f32, width: f32, aside: f32) -> (Rect, f32) {
    let side = (wide - width) / 2.0;
    let (left, right) = ((side + aside).max(0.0), (side - aside).max(0.0));
    (rect(left, seed.top, wide - left - right, seed.height), seed.height / 2.0)
}

fn between(a: (Rect, f32), b: (Rect, f32), t: f32) -> (Rect, f32) {
    (rect(mix(a.0.x, b.0.x, t), mix(a.0.y, b.0.y, t), mix(a.0.w, b.0.w, t).max(0.0), mix(a.0.h, b.0.h, t).max(0.0)), mix(a.1, b.1, t))
}

const GEAR: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><g class="gear"><path d="M8.63 4.26 8.82 2.19H11.18L11.37 4.26A5.9 5.9 0 0 1 13.09 4.97L14.69 3.64 16.36 5.31 15.03 6.91A5.9 5.9 0 0 1 15.74 8.63L17.81 8.82V11.18L15.74 11.37A5.9 5.9 0 0 1 15.03 13.09L16.36 14.69 14.69 16.36 13.09 15.03A5.9 5.9 0 0 1 11.37 15.74L11.18 17.81H8.82L8.63 15.74A5.9 5.9 0 0 1 6.91 15.03L5.31 16.36 3.64 14.69 4.97 13.09A5.9 5.9 0 0 1 4.26 11.37L2.19 11.18V8.82L4.26 8.63A5.9 5.9 0 0 1 4.97 6.91L3.64 5.31 5.31 3.64 6.91 4.97A5.9 5.9 0 0 1 8.63 4.26Z"/><circle cx="10" cy="10" r="2.4"/></g></svg>"#;

/// Zębatka w rogu okienka. Kliknięcie prowadzi do ustawień widgetu w Centrum (`widget_settings`), a wejście wskaźnika przygotowuje jego
/// okno (`warm_popup` z nazwą `center-window`).
pub fn gear<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, tip: &str, click: M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let (hovered, ringed) = (cx.hovered(id), cx.ringed(id));
    let near = cx.on(id.of("near"), hovered || ringed, over(140.0, canvas::curve::PLAIN));
    let turn = 45.0 * cx.on(id.of("turn"), hovered, over(500.0, EASE));
    let ink = theme.muted.mix(theme.text, near);
    blank().id(id).size(28.0, 28.0).margin(Edges::css(-5.0, -5.0, -5.0, 0.0)).round(14.0).fill(theme.raised.fade(near)).ink(ink).kid(icon(GEAR, 18.0).part(part("gear").mat(Mat::turn(turn).around(pt(10.0, 10.0)))).at(5.0, 5.0)).click(click).tip(tip).role(Role::Button, tip)
}

/// Przełącznik z ustawień. W stylu macOS jest szerszy, a gałka podłużna.
pub fn switch<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, name: &str, on: bool, click: M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let mac = theme::look().mac_windows();
    let (wide, knob, round) = if mac { (42.0, 24.0, 9.0) } else { (36.0, 18.0, 9.0) };
    let color = cx.tint(id.of("color"), if on { theme.accent } else { theme.edge }, over(160.0, canvas::curve::PLAIN));
    let far = 14.0 * cx.on(id.of("knob"), on, over(220.0, EASE));
    let ball = blank().size(knob, 18.0).round(round).fill(canvas::color::white(1.0)).shadow(0.0, 1.0, 2.0, black(0.35)).at(2.0, 2.0).mat(Mat::shift(far, 0.0)).layer();
    blank().id(id).size(wide, 22.0).round(11.0).fill(color).kid(ball).click(click).role(Role::Switch(on), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx, node::text, stage::Stage};
    use std::rc::Rc;

    struct Card(Frame);
    impl View for Card {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            let clock = self.0.fly(cx, Mark::Clock, "clock", text("13:34").font(28.0, 600));
            let day = self.0.beside(cx, text("pt., 25 gru"));
            let rest = self.0.enter(cx, blank().size(200.0, 100.0).id("rest"));
            self.0.node(cx, vec![column([clock, day]), rest])
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    fn stage(hug: bool) -> Stage<Card> {
        let gfx = Rc::new(Gfx::new().unwrap());
        Stage::new(Card(Frame { hug, ..Frame::default() }), Cx::new(gfx, Size { w: 356.0, h: 420.0 }, 1.0))
    }
    fn seed() -> Seed {
        Seed { width: 500.0, height: 40.0, top: 0.0, aside: 0.0, rest: 300.0, marks: Marks { clock: Some([-120.0, 20.0, 40.0, 19.0]), cover: None } }
    }
    fn go(stage: &mut Stage<Card>, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            stage.frame(now);
            now += 10.0;
        }
    }

    #[test]
    fn a_popup_comes_rests_and_leaves() {
        let mut stage = stage(false);
        stage.frame(10.0);
        stage.view.0.open(None, &mut stage.cx);
        go(&mut stage, 10.0, 400.0);
        assert_eq!(stage.cx.place("card"), Some(rect(8.0, 10.0, 340.0, 400.0)));
        assert_eq!(stage.due(), None, "otwarte okienko stoi");
        stage.cx.motion.now = 400.0;
        stage.view.0.close(&mut stage.cx);
        stage.frame(450.0);
        assert!(stage.view.0.shown < 0.6 && stage.view.0.shown > 0.3);
        go(&mut stage, 460.0, 700.0);
        assert!(stage.view.0.shown == 0.0 && stage.due().is_none() && !stage.view.0.is_open());
    }

    /// Zegar zaczyna tam, gdzie stał w pigułce, i ląduje na swoim miejscu, a przycięcie kończy się na całej karcie z cieniem.
    #[test]
    fn a_popup_grows_out_of_the_pill_and_returns_to_it() {
        let mut stage = stage(true);
        stage.frame(10.0);
        let home = stage.cx.place("clock").unwrap();
        stage.view.0.open(Some(seed()), &mut stage.cx);
        stage.frame(10.0);
        stage.frame(11.0);
        let (clip, round) = stage.view.0.clip;
        assert!(clip.h < 60.0 && round <= 22.0, "{clip:?}");
        go(&mut stage, 20.0, 900.0);
        let card = stage.cx.place("card").unwrap();
        assert_eq!(stage.view.0.clip.0, rect(-12.0, -14.0, card.w + 24.0, card.h + 30.0));
        assert!((stage.cx.place("clock").unwrap().x - home.x).abs() < 0.1 && stage.due().is_none());
        stage.cx.motion.now = 900.0;
        stage.view.0.close(&mut stage.cx);
        go(&mut stage, 900.0, 1110.0);
        let (clip, _) = stage.view.0.clip;
        assert!((clip.w - 300.0).abs() < 1.0 && (clip.h - 40.0).abs() < 1.0, "wraca do pigułki w spoczynku: {clip:?}");
    }

    #[test]
    fn without_movement_a_popup_only_fades() {
        let mut stage = stage(true);
        stage.cx.motion.still = true;
        stage.view.0.open(Some(seed()), &mut stage.cx);
        go(&mut stage, 0.0, 60.0);
        assert!(stage.view.0.shown > 0.3 && stage.view.0.shown < 0.7);
        assert_eq!(stage.view.0.clip.1, theme::now().large);
    }
}
