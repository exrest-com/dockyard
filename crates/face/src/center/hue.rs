//! Własny kolor: pole z odcieniem bieli i czerni, pasek z barwami i wpisany zapis. Otwiera się nad oknem przy swoim guziku.

use super::bits;
use crate::{
    keys as code,
    theme::{self, Dress},
};
use canvas::{
    color::{black, white, Color},
    curve::{over, EASE},
    field::{Field, Input, Told},
    geom::{pt, rect, Edges, Mat, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    node::{blank, column, draw, Drag, Id, Node, Ring, Role},
    stage::{Cx, Key},
};
use words::pick;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Open,
    /// Biel i czerń.
    Shade(Drag),
    /// Barwa.
    Tone(Drag),
    Field(Input),
    Keep,
}

const W: f32 = 208.0;
const HIGH: f32 = 130.0;

pub struct Hue {
    open: bool,
    /// Barwa w stopniach, nasycenie i jasność. Trzymane osobno, bo z czerni i szarości barwy nie da się odczytać.
    h: f32,
    s: f32,
    v: f32,
    field: Field,
}

impl Default for Hue {
    fn default() -> Self {
        Hue { open: false, h: 0.0, s: 0.0, v: 0.0, field: Field::new().most(7).named("kolor") }
    }
}

fn to_hsv(c: Color) -> (f32, f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == c.r { 60.0 * ((c.g - c.b) / d).rem_euclid(6.0) } else if max == c.g { 60.0 * ((c.b - c.r) / d + 2.0) } else { 60.0 * ((c.r - c.g) / d + 4.0) };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> Color {
    let one = |n: f32| {
        let k = (n + h / 60.0).rem_euclid(6.0);
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Color { r: one(5.0), g: one(3.0), b: one(1.0), a: 1.0 }
}

fn hex(c: Color) -> String {
    let one = |v: f32| (v * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", one(c.r), one(c.g), one(c.b))
}

impl Hue {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn shut(&mut self) {
        self.open = false;
    }

    /// `now` to obecny kolor. Oddaje nowy, gdy się zmienił.
    pub fn update(&mut self, message: Msg, now: &str, button: Id, cx: &mut Cx) -> Option<String> {
        match message {
            Msg::Open if self.open => self.shut(),
            Msg::Open => {
                self.open = true;
                self.field.set(now);
                (self.h, self.s, self.v) = Color::parse(now).map_or((0.0, 0.0, 1.0), to_hsv);
                cx.focus(button.of("biel i czerń"));
            }
            Msg::Shade(Drag::Down { x, y, w, h } | Drag::Move { x, y, w, h, .. }) => {
                (self.s, self.v) = ((x / w).clamp(0.0, 1.0), 1.0 - (y / h).clamp(0.0, 1.0));
                return self.picked();
            }
            Msg::Tone(Drag::Down { x, w, .. } | Drag::Move { x, w, .. }) => {
                self.h = (x / w).clamp(0.0, 1.0) * 359.9;
                return self.picked();
            }
            Msg::Shade(_) | Msg::Tone(_) | Msg::Keep => {}
            Msg::Field(input) => {
                if self.field.take(input, cx) == Told::Changed {
                    let words = format!("#{}", self.field.text().trim().trim_start_matches('#').to_lowercase());
                    let color = Color::parse(&words).filter(|_| words.len() == 7 && words[1..].chars().all(|c| c.is_ascii_hexdigit()))?;
                    (self.h, self.s, self.v) = to_hsv(color);
                    return Some(words);
                }
            }
        }
        None
    }

    fn picked(&mut self) -> Option<String> {
        let color = hex(from_hsv(self.h, self.s, self.v));
        self.field.set(&color);
        Some(color)
    }

    /// Strzałki na polu i na pasku, Escape zamyka. `None`: klawisz nie dla nas.
    pub fn key(&mut self, key: &Key, button: Id, cx: &mut Cx) -> Option<Option<String>> {
        let Key::Down(key, _) = key else { return None };
        if !self.open {
            return None;
        }
        if *key == code::ESCAPE {
            self.shut();
            cx.focus(button);
            return Some(None);
        }
        let by = match *key {
            code::LEFT => (-0.02, 0.0),
            code::RIGHT => (0.02, 0.0),
            code::UP => (0.0, 0.02),
            code::DOWN => (0.0, -0.02),
            _ => return None,
        };
        if cx.focused(button.of("biel i czerń")) {
            (self.s, self.v) = ((self.s + by.0).clamp(0.0, 1.0), (self.v + by.1).clamp(0.0, 1.0));
        } else if cx.focused(button.of("barwa")) {
            self.h = (self.h + (by.0 + by.1) * 180.0).clamp(0.0, 359.9);
        } else {
            return None;
        }
        Some(self.picked())
    }

    /// Karta nad oknem o rozmiarze `room`. Zamyka się sama, gdy klawiatura pójdzie gdzie indziej.
    pub fn node<M: Clone + 'static>(&mut self, cx: &mut Cx, button: Id, room: Rect, say: impl Fn(Msg) -> M + Clone + 'static) -> Option<Node<M>> {
        if !self.open {
            return None;
        }
        let (shade, tone) = (button.of("biel i czerń"), button.of("barwa"));
        let ours = [shade, tone, self.field.id(), button].iter().any(|id| cx.focused(*id));
        let Some(at) = cx.place(button).filter(|_| ours && cx.active()) else {
            self.open = false;
            return None;
        };
        let theme = theme::now();
        let (h, s, v) = (self.h, self.s, self.v);
        let ring = |at: canvas::geom::Point, r: f32, color: Color| {
            let ball = |r: f32| Shape::Oval(rect(at.x - r, at.y - r, 2.0 * r, 2.0 * r));
            vec![Cmd::Fill(ball(r), color.into()), Cmd::Line(ball(r), white(1.0).into(), pen(2.0)), Cmd::Line(ball(r + 1.5), black(0.35).into(), pen(1.0))]
        };
        let field = draw(W, HIGH, move |r: Rect, _| {
            let across = |to: Color| Paint::Linear { from: pt(r.x, r.y), to: pt(r.right(), r.y), stops: vec![(0.0, white(1.0)), (1.0, to)] };
            let down = Paint::Linear { from: pt(r.x, r.y), to: pt(r.x, r.bottom()), stops: vec![(0.0, black(0.0)), (1.0, black(1.0))] };
            let mut all = vec![Cmd::Fill(Shape::Box(r, [10.0; 4]), across(from_hsv(h, 1.0, 1.0))), Cmd::Fill(Shape::Box(r, [10.0; 4]), down)];
            all.extend(ring(pt(r.x + s * r.w, r.y + (1.0 - v) * r.h), 6.0, from_hsv(h, s, v)));
            all
        });
        let line = draw(W, 14.0, move |r: Rect, _| {
            let stops = (0..=6).map(|at| (at as f32 / 6.0, from_hsv(at as f32 * 60.0 % 360.0, 1.0, 1.0))).collect();
            let mut all = vec![Cmd::Fill(Shape::Box(r, [7.0; 4]), Paint::Linear { from: pt(r.x, r.y), to: pt(r.right(), r.y), stops })];
            all.extend(ring(pt(r.x + (h / 360.0) * r.w, r.y + 7.0), 7.0, from_hsv(h, 1.0, 1.0)));
            all
        });
        let (one, two, three, keep) = (say.clone(), say.clone(), say.clone(), say(Msg::Keep));
        let field = blank().id(shade).size(W, HIGH).kid(field).round(10.0).ring(Ring::Usual).drag(move |drag| one(Msg::Shade(drag))).role(Role::Slider, pick("Nasycenie i jasność", "Saturation and brightness")).value(format!("{:.0}%, {:.0}%", s * 100.0, v * 100.0));
        let line = blank().id(tone).size(W, 14.0).kid(line).round(7.0).ring(Ring::Usual).drag(move |drag| two(Msg::Tone(drag))).role(Role::Slider, pick("Barwa", "Hue")).value(format!("{h:.0}°"));
        let words = bits::field(cx, &mut self.field, W, "#000000", move |input| three(Msg::Field(input)));
        let (w, tall) = (W + 24.0, HIGH + 14.0 + 30.0 + 2.0 * 10.0 + 24.0);
        let up = at.bottom() + 8.0 + tall > room.bottom() - 8.0;
        let y = if up { (at.y - 8.0 - tall).max(room.y + 8.0) } else { at.bottom() + 8.0 };
        let x = (at.right() - w).clamp(room.x + 8.0, (room.right() - 8.0 - w).max(room.x + 8.0));
        let far = cx.enter(button.of("otwarte"), 0.0, 1.0, over(160.0, EASE));
        let small = 0.97 + 0.03 * far;
        Some(column([field, line, words]).gap(10.0).pad(Edges::all(12.0)).at(x, y).size(w, tall).round(16.0).glassy(&theme).shadow(0.0, 12.0, 34.0, black(0.34)).opacity(far.max(0.01)) // przezroczysta zgubiłaby klawiaturę i zaraz się zamknęła
            .mat(Mat::scale(small, small).then(&Mat::shift(0.0, (if up { 6.0 } else { -6.0 }) * (1.0 - far)))).drag(move |_| keep.clone()).solid().layer())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for one in ["#4fb0fe", "#000000", "#ffffff", "#808080", "#ff0000", "#1c7f49", "#a99bff"] {
            let (h, s, v) = to_hsv(Color::parse(one).unwrap());
            assert_eq!(hex(from_hsv(h, s, v)), one);
        }
    }
}
