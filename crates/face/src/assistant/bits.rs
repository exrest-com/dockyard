//! Drobiazgi wspólne rozmowie i wyspie: znaczki kroków, promienie, przewijany napis i połysk.

use super::{event::Phase, sphere::Mood};
use crate::theme;
use canvas::{
    color::CLEAR,
    curve::{over, Move, EASE, PLAIN},
    geom::{pt, rect, Edges, Mat, Rect},
    gfx::{Cmd, Paint, Shape},
    layout::measure,
    node::{blank, draw, icon, part, row, stack, Id, Node, Pack, Ring, Role, Side},
    stage::Cx,
};
use canvas::node::text;
use words::{pick, plural};

/// Przerwa między klatkami ruchu, który trwa tylko w czasie pracy.
pub const FLOW: f64 = 33.0;

const TICK: &str = r#"<svg viewBox="0 0 20 20"><path d="m4.5 10.5 3.6 3.6 7.4-8"/></svg>"#;
const HALTED: &str = r#"<svg viewBox="0 0 20 20"><rect x="6" y="6" width="8" height="8" rx="2" fill="currentColor" stroke="none"/></svg>"#;
const BAD: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 5.5v5.5M10 14.3h.01"/></svg>"#;
pub const CHEVRON: &str = r#"<svg viewBox="0 0 20 20"><path d="m6 8 4 4 4-4"/></svg>"#;

/// Znaczek kroku poznajemy po czasowniku, od którego silnik zaczyna każdy opis (crate `agent-api`), w obu językach.
// bez tłumaczenia od tego miejsca
const KINDS: [(&[&str], &str); 6] = [
    (&["Klikam", "Najeżdżam", "Wybieram", "Przeciągam", "Clicking", "Double-clicking", "Right-clicking", "Hovering", "Choosing", "Dragging"], r#"<svg viewBox="0 0 20 20"><path d="m5 4 10.5 5.2-4.6 1.5-1.8 4.6Z"/></svg>"#),
    (&["Piszę", "Wypełniam", "Naciskam", "Typing", "Filling", "Pressing"], r#"<svg viewBox="0 0 20 20"><rect x="2.8" y="5.5" width="14.4" height="9" rx="2.2"/><path d="M6 8.5h.01M10 8.5h.01M14 8.5h.01M7.2 11.6h5.6"/></svg>"#),
    (&["Czytam", "Sprawdzam", "Robię zrzut", "Reading", "Checking", "Taking a screenshot"], r#"<svg viewBox="0 0 20 20"><path d="M2.8 10S5.4 5.2 10 5.2 17.2 10 17.2 10 14.6 14.8 10 14.8 2.8 10 2.8 10Z"/><circle cx="10" cy="10" r="2.2"/></svg>"#),
    (&["Otwieram", "Przełączam", "Opening", "Switching"], r#"<svg viewBox="0 0 20 20"><path d="M8.5 4.5H6a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h7.5a2 2 0 0 0 2-2v-2.5M11.5 4H16v4.5M15.6 4.4 9.5 10.5"/></svg>"#),
    (&["Czekam", "Waiting"], r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.4"/><path d="M10 6.4V10l2.4 1.6"/></svg>"#),
    (&["Przewijam", "Scrolling"], r#"<svg viewBox="0 0 20 20"><path d="M10 4v12M6.5 7 10 3.8 13.5 7M6.5 13l3.5 3.2 3.5-3.2"/></svg>"#),
];
// bez tłumaczenia do tego miejsca
const OTHER: &str = r#"<svg viewBox="0 0 20 20"><path d="m10 3.6 1.7 4.7 4.7 1.7-4.7 1.7L10 16.4l-1.7-4.7L3.6 10l4.7-1.7Z"/></svg>"#;

pub fn glyph(step: &str) -> &'static str {
    KINDS.iter().find(|(verbs, _)| verbs.iter().any(|verb| step.starts_with(verb))).map_or(OTHER, |kind| kind.1)
}

/// Znaczek w polu 16 na 16.
pub fn sign<M>(svg: &str) -> Node<M> {
    icon(svg, 16.0)
}
/// Ptaszek, który sam się rysuje. `gone`: ile milisekund temu się pojawił.
pub fn tick<M>(cx: &mut Cx, gone: f64) -> Node<M> {
    let t = ((gone as f32 - 80.0) / 320.0).clamp(0.0, 1.0);
    if t < 1.0 && !cx.still {
        cx.soon();
        return sign(TICK).stroke(1.8).part(part("").drawn(EASE.at(t)));
    }
    sign(TICK).stroke(1.8)
}
pub fn halted<M>() -> Node<M> {
    sign(HALTED)
}
pub fn bad<M>() -> Node<M> {
    sign(BAD)
}

/// Osiem promieni gasnących jeden po drugim: asystent się namyśla.
pub fn rays<M>(cx: &mut Cx) -> Node<M> {
    let accent = theme::now().accent;
    let t = cx.round(900.0, FLOW);
    draw(16.0, 16.0, move |r: Rect, _| {
        let middle = r.center();
        (0..8).flat_map(|ray| {
            let gone = (t + (8 - ray) as f32 / 8.0).fract();
            [
                Cmd::Push { mat: Mat::turn(45.0 * ray as f32).around(middle), clip: None, opacity: 1.0, mask: None },
                Cmd::Fill(Shape::Box(rect(r.x + 7.25, r.y + 1.0, 1.5, 4.5), [0.75; 4]), accent.fade(1.0 - 0.85 * gone).into()),
                Cmd::Pop,
            ]
        }).collect()
    }).layer()
}

/// Z adresu strony zostaje sama nazwa, bo reszta i tak się nie mieści.
pub fn short(step: &str) -> String {
    let Some((at, start)) = ["https://", "http://"].iter().filter_map(|sign| step.find(sign).map(|at| (at, at + sign.len()))).min() else { return step.into() };
    let rest = &step[start..];
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let host = &rest[..rest.find(['/', '?', '#', '”']).unwrap_or(rest.len())];
    if host.is_empty() {
        return step.into();
    }
    let end = rest.find('”').unwrap_or(rest.len());
    format!("{}{host}{}", &step[..at], &rest[end..])
}

pub fn steps(count: usize) -> String {
    format!("{count} {}", plural(count as u64, ["krok", "kroki", "kroków"], ["step", "steps"]))
}
/// Czas trwania słowami: do dziesięciu sekund z jednym miejscem po przecinku.
pub fn seconds(ms: f64) -> String {
    let number = if ms < 10_000.0 { format!("{:.1}", ms / 1000.0) } else { format!("{}", (ms / 1000.0).round()) };
    let number = number.strip_suffix(".0").unwrap_or(&number).replace('.', pick(",", "."));
    format!("{number} s")
}
pub fn clock(ms: f64) -> String {
    let all = (ms / 1000.0).max(0.0) as u64;
    format!("{}:{:02}", all / 60, all % 60)
}

pub fn mood_of(phase: Phase) -> Mood {
    match phase {
        Phase::Listening | Phase::Dictating => Mood::Listen,
        Phase::Thinking => Mood::Think,
        Phase::Speaking => Mood::Speak,
        _ => Mood::Idle,
    }
}

/// Jak daleko zaszło wejście, które trwa tyle milisekund; po nim albo bez animacji nic.
pub fn arrives(cx: &mut Cx, born: f64, ms: f32) -> Option<f32> {
    let gone = (cx.now - born).max(0.0) as f32;
    if gone >= ms || cx.still {
        return None;
    }
    cx.soon();
    Some(EASE.at(gone / ms))
}
/// Element, który wjeżdża od dołu.
pub fn arrive<M>(cx: &mut Cx, node: Node<M>, born: f64, ms: f32, far: f32) -> Node<M> {
    match arrives(cx, born, ms) {
        Some(near) => node.opacity(near.max(0.01)).mat(Mat::shift(0.0, far * (1.0 - near))).layer(),
        None => node,
    }
}

/* ---- napis, który się przewija ---- */

/// Zmienia się tak, że stary odjeżdża do góry, a nowy wjeżdża od dołu.
#[derive(Default)]
pub struct Rolling {
    text: String,
    gone: Vec<(String, f64)>,
    since: f64,
}

const OUT: f32 = 200.0;
const IN: f32 = 320.0;

impl Rolling {
    pub fn new(text: &str) -> Self {
        Rolling { text: text.into(), gone: Vec::new(), since: f64::NEG_INFINITY }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn say(&mut self, text: &str, now: f64) {
        if self.text != text {
            let old = std::mem::replace(&mut self.text, text.into());
            if !old.is_empty() {
                self.gone.push((old, now));
                self.since = now;
            }
        }
    }
    /// Nowa treść bez ruchu, na przykład dalszy ciąg tej samej.
    pub fn put(&mut self, text: &str) {
        self.text = text.into();
        self.gone.clear();
        self.since = f64::NEG_INFINITY;
    }

    /// To samo innymi słowami, na przykład w drugim języku. Ruch, który trwa, idzie dalej.
    pub fn again(&mut self, text: &str) {
        if self.text != text {
            self.text = text.into();
        }
    }

    /// `look` układa napis; `shines` to jego nazwa, gdy ma po nim iść połysk, i najwięcej miejsca, jakie może zająć.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, look: impl Fn(&str) -> Node<M>, shines: Option<(Id, f32)>) -> Node<M> {
        let (now, still) = (cx.now, cx.still);
        self.gone.retain(|(_, at)| !still && now - at < OUT as f64);
        let line = |node: &Node<M>, cx: &Cx| measure(node, None, cx.words()).h;
        let fresh = look(&self.text);
        let high = line(&fresh, cx);
        let ink = fresh.look.ink;
        let fresh = match shines {
            Some((id, most)) => shimmer(cx, id, fresh, most),
            None => fresh,
        };
        let fresh = match arrives(cx, self.since, IN) {
            Some(near) => fresh.opacity(near.max(0.01)).mat(Mat::shift(0.0, 0.65 * high * (1.0 - near))).layer(),
            None => fresh,
        };
        let old: Vec<Node<M>> = self.gone.iter().map(|(text, at)| {
            let near = EASE.at(((now - at) as f32 / OUT).clamp(0.0, 1.0));
            look(text).with(ink, |node, ink| node.ink(ink)).at(0.0, 0.0).opacity((1.0 - near).max(0.01)).mat(Mat::shift(0.0, -0.65 * high * near)).off().layer()
        }).collect();
        if !old.is_empty() {
            cx.soon();
        }
        stack([fresh]).align(Side::Stretch).kids(old).shrink(1.0)
    }
}

/// Po napisie przesuwa się jaśniejsze pasmo, dopóki trwa to, o czym mówi. `most` to najwięcej miejsca w poziomie.
pub fn shimmer<M: 'static>(cx: &mut Cx, id: Id, node: Node<M>, most: f32) -> Node<M> {
    let theme = theme::now();
    let node = node.ink(theme.muted);
    if cx.still {
        return node;
    }
    let size = measure(&node, Some(most), cx.words());
    let (w, h) = (size.w.min(most).max(1.0), size.h.max(1.0));
    let canvas::node::Kind::Text(text) = &node.kind else { return node };
    let words = text.clone();
    let mut bright = canvas::node::text(words.words.clone()).typed(words.look).runs(words.runs.clone());
    if let canvas::node::Kind::Text(text) = &mut bright.kind {
        text.flow = words.flow;
    }
    // Przejście szersze od napisu 2,6 raza, pochylone o dziesięć stopni; pasmo to 12% jego długości w obie strony.
    let (sin, cos) = 100f32.to_radians().sin_cos();
    let wide = 2.6 * w;
    let half = 0.12 * (wide * sin + h * cos.abs());
    let middle = pt((1.3 - 1.6 * cx.round(1800.0, FLOW)) * -1.6 * w + wide / 2.0, h / 2.0);
    let spot = |side: f32| pt((middle.x + side * half * sin) / w, (middle.y - side * half * cos) / h);
    let band = Paint::Linear { from: spot(-1.0), to: spot(1.0), stops: vec![(0.0, CLEAR), (0.5, canvas::color::white(1.0)), (1.0, CLEAR)] };
    let bright = bright.ink(theme.text).mask(band).over().layer().id(id.of("shine")).off();
    stack([node, bright]).align(Side::Stretch).shrink(1.0)
}

/// Element w rzędzie, któremu odstępy robi ujemny margines.
pub fn nudged<M>(node: Node<M>, left: f32, right: f32) -> Node<M> {
    node.margin(Edges::css(0.0, right, 0.0, left))
}

/* ---- przyciski ---- */

const PRESS: Move = over(120.0, PLAIN);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Main,
    Danger,
}

/// Wciśnięty jest odrobinę mniejszy.
pub fn sinks<M>(cx: &mut Cx, id: Id, node: Node<M>) -> Node<M> {
    let down = cx.pressed(id);
    let down = cx.on(id.of("down"), down, PRESS);
    if down > 0.0 { node.mat(Mat::scale(1.0 - 0.03 * down, 1.0 - 0.03 * down)) } else { node }
}
/// Przycisk z napisem, wysoki na 32.
pub fn button<M>(cx: &mut Cx, id: impl Into<Id>, words: &str, tone: Tone, click: M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let near = cx.hovered(id);
    let near = cx.on(id.of("near"), near, PRESS);
    let (fill, ink) = match tone {
        Tone::Plain => (theme.raised.mix(theme.edge, near), theme.text),
        Tone::Main => (theme.primary.mix(theme.text, near), theme.on_primary),
        Tone::Danger => (theme.danger_soft.mix(theme.danger.fade(0.26), near), theme.danger),
    };
    let node = row([text(words).font(13.0, 500).line(18.85)]).pack(Pack::Center).h(32.0).pad(Edges::sides(0.0, 14.0)).round(16.0).fill(fill).ink(ink).shrink(0.0)
        .id(id).click(click).role(Role::Button, words).ring(Ring::Outside(theme.focus));
    sinks(cx, id, node)
}
/// Okrągły przycisk z rysunkiem, który rozjaśnia się pod kursorem i od klawiatury.
pub fn round<M>(cx: &mut Cx, id: impl Into<Id>, svg: &str, name: &str, click: M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let near = cx.hovered(id) || cx.ringed(id);
    let near = cx.on(id.of("near"), near, PRESS);
    blank().id(id).size(32.0, 32.0).round(16.0).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).kid(icon(svg, 18.0).at(7.0, 7.0)).click(click).tip(name).role(Role::Button, name).ring(Ring::Off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_becomes_its_name() {
        assert_eq!(short("Otwieram https://www.example.com/a/b?c=1"), "Otwieram example.com");
        assert_eq!(short("Czytam „https://mail.example.com/inbox#1” w Edge"), "Czytam „mail.example.com” w Edge");
        assert_eq!(short("Klikam „OK”"), "Klikam „OK”");
    }

    #[test]
    fn a_step_is_known_by_its_verb() {
        assert_eq!(glyph("Klikam „OK”"), KINDS[0].1);
        assert_eq!(glyph("Taking a screenshot"), KINDS[2].1);
        assert_eq!(glyph("Codex: Klikam"), OTHER);
    }

    #[test]
    fn times_are_short() {
        assert_eq!((seconds(4200.0), seconds(3000.0), seconds(12_600.0)), ("4,2 s".into(), "3 s".into(), "13 s".into()));
        assert_eq!((clock(0.0), clock(65_400.0)), ("0:00".into(), "1:05".into()));
        assert_eq!((steps(1), steps(3), steps(12)), ("1 krok".into(), "3 kroki".into(), "12 kroków".into()));
    }
}
