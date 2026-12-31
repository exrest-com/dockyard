//! Kolory, szkło i zaokrąglenia w jednym miejscu. Obowiązuje jeden motyw naraz dla wszystkich okien.

use crate::look::Look;
use canvas::{
    color::{black, rgb, white, Color},
    geom::{pt, rect, Edges, Mat, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    node::{blank, draw, Len, Node, Place},
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub light: bool,
    /// Nalot na szkle: im słabszy, tym więcej tapety.
    pub tint: Color,
    /// Gdy pulpit ma jednolity kolor zamiast tapety.
    pub solid: Color,
    pub edge: Color,
    pub shine: Color,
    pub glint: Color,
    pub raised: Color,
    pub shade: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub good: Color,
    pub sun: Color,
    pub cloud: Color,
    pub rain: Color,
    pub island: Color,
    pub glow_blue: Color,
    pub glow_violet: Color,
    pub glow_pink: Color,
    pub focus: Color,
    pub radius: f32,
    pub small: f32,
    pub large: f32,
}

impl Theme {
    pub fn new(look: &Look, light: bool) -> Self {
        let base = if light { Self::light() } else { Self::dark() };
        let style = &look.style;
        let given = if light { &style.colors.light } else { &style.colors.dark };
        let round = |part: f32| (style.corners * part).round();
        let accent = given.accent.as_deref().and_then(Color::parse);
        let tint = given.tint.as_deref().and_then(Color::parse);
        Theme {
            accent: accent.unwrap_or(base.accent),
            on_accent: accent.map_or(base.on_accent, |accent| if accent.is_bright() { rgb(0x07131f) } else { white(1.0) }),
            solid: tint.unwrap_or(base.solid),
            tint: tint.unwrap_or(base.tint).alpha(style.glass.map_or(base.tint.a, |glass| glass / 100.0)),
            radius: round(1.0),
            small: round(2.0 / 3.0),
            large: round(11.0 / 6.0),
            ..base
        }
    }

    fn dark() -> Self {
        Theme {
            light: false,
            tint: rgb(0x141417).alpha(0.76),
            solid: rgb(0x1c1c1e),
            edge: white(0.12),
            shine: white(0.07),
            glint: white(0.34),
            raised: white(0.09),
            shade: black(0.22),
            line: white(0.09),
            text: white(0.94),
            muted: white(0.62),
            accent: rgb(0x4fb0fe),
            on_accent: rgb(0x07131f),
            primary: white(0.92),
            on_primary: rgb(0x161618),
            danger: rgb(0xff8a7a),
            danger_soft: rgb(0xff6b5f).alpha(0.16),
            good: rgb(0x7dcf9f),
            sun: rgb(0xffc65c),
            cloud: rgb(0xf3f4f7),
            rain: rgb(0x7cc4ff),
            island: black(1.0),
            glow_blue: rgb(0x38a8ff),
            glow_violet: rgb(0xa46cf5),
            glow_pink: rgb(0xec4899),
            focus: rgb(0x4d8dff).alpha(0.85),
            radius: 12.0,
            small: 8.0,
            large: 22.0,
        }
    }

    fn light() -> Self {
        Theme {
            light: true,
            tint: rgb(0xfafafb).alpha(0.8),
            solid: rgb(0xf4f4f5),
            edge: black(0.1),
            shine: white(0.85),
            glint: white(1.0),
            raised: black(0.06),
            shade: black(0.03),
            line: black(0.09),
            text: rgb(0x1c1c1e),
            muted: black(0.62),
            accent: rgb(0x0f6fd0),
            on_accent: white(1.0),
            primary: rgb(0x1c1c1e),
            on_primary: white(1.0),
            danger: rgb(0xb9301c),
            danger_soft: rgb(0xc8321f).alpha(0.11),
            good: rgb(0x1c7f49),
            sun: rgb(0xd18b00),
            cloud: rgb(0x7b818d),
            rain: rgb(0x1f6fb2),
            island: white(1.0),
            glow_blue: rgb(0x4bb2ff),
            glow_violet: rgb(0xab7bf7),
            glow_pink: rgb(0xf26bae),
            ..Self::dark()
        }
    }
}

/// Obwódka jak od klawiatury na czymś, co samo jej nie ma: na całym suwaku, gdy ma ją jego uchwyt albo przycisk w środku (`:has`).
pub fn ring<M>(round: f32) -> Node<M> {
    blank().round(round + 2.0).edge(2.0, now().focus).place(Place { l: Some(-2.0), t: Some(-2.0), r: Some(-2.0), b: Some(-2.0) })
}

thread_local! {
    static NOW: RefCell<(Rc<Look>, Rc<Theme>)> = RefCell::new({
        let look = Look::default();
        let theme = Theme::new(&look, false);
        (Rc::new(look), Rc::new(theme))
    });
}

/// Obecny motyw; tylko w wątku okien.
pub fn now() -> Rc<Theme> {
    NOW.with_borrow(|now| now.1.clone())
}

/// Obecny styl.
pub fn look() -> Rc<Look> {
    NOW.with_borrow(|now| now.0.clone())
}

/// Na chwilę zakłada inny styl i zwraca poprzedni. Okno, które właśnie zjeżdża z ekranu, wygląda jeszcze po staremu.
pub fn lend(other: (Rc<Look>, Rc<Theme>)) -> (Rc<Look>, Rc<Theme>) {
    NOW.replace(other)
}

pub fn set(look: Look, light: bool) {
    let theme = Theme::new(&look, light);
    NOW.set((Rc::new(look), Rc::new(theme)));
}

/// To, co wspólne elementom szklanym.
pub trait Dress {
    /// Rozmyta tapeta pod nalotem, cienka krawędź i światło u góry.
    fn glassy(self, theme: &Theme) -> Self;
}

impl<M> Dress for Node<M> {
    fn glassy(self, theme: &Theme) -> Self {
        self.glass(theme.tint, theme.solid).edge(1.0, theme.edge).shine(theme.shine)
    }
}

/// Światło tuż pod krawędzią szkła, do położenia na nim z odstępem jednego piksela. W stylu macOS szkło jest grubsze i światło
/// zbiera się w dwóch rogach (`gleams`).
pub fn light<M: 'static>(round: f32, theme: &Theme, gleams: bool) -> Node<M> {
    if gleams {
        let glint = theme.glint;
        draw(0.0, 0.0, move |r, _| gleam(r, round, glint)).w(Len::Auto).h(Len::Auto)
    } else {
        blank().round(round).shine(theme.shine)
    }
}

/// `--gleam`: dwa cienie wewnętrzne, przesunięte w przeciwne rogi. Na prostych bokach widać ich połowę, w rogach, w których leżą,
/// prawie cały, a w dwóch pozostałych gasną.
fn gleam(r: Rect, round: f32, glint: Color) -> Vec<Cmd> {
    let (half, q) = (0.5, round.max(1.0));
    let line = r.inset(Edges::all(half));
    let (near, far) = (glint.fade(0.5), glint.fade(0.5 * 0.55));
    let bar = |r: Rect, color: Color| Cmd::Fill(Shape::Box(r, [0.0; 4]), color.into());
    let mut cmds = vec![
        bar(rect(r.x + q, r.y, r.w - 2.0 * q, 1.0), near), bar(rect(r.x, r.y + q, 1.0, r.h - 2.0 * q), near),
        bar(rect(r.x + q, r.bottom() - 1.0, r.w - 2.0 * q, 1.0), far), bar(rect(r.right() - 1.0, r.y + q, 1.0, r.h - 2.0 * q), far),
    ];
    let (left, top, right, bottom) = (r.x, r.y, r.right(), r.bottom());
    let corners = [
        (pt(left, top), pt(left, top + q), pt(left + q, top), [near, glint.fade(0.9), near]),
        (pt(right - q, top), pt(right - q, top), pt(right, top + q), [near, glint.fade(0.0), far]),
        (pt(right - q, bottom - q), pt(right - q, bottom), pt(right, bottom - q), [far, glint.fade(0.9 * 0.55), far]),
        (pt(left, bottom - q), pt(left, bottom - q), pt(left + q, bottom), [near, glint.fade(0.0), far]),
    ];
    for (at, from, to, [a, b, c]) in corners {
        cmds.push(Cmd::Push { mat: Mat::ID, clip: Some((rect(at.x, at.y, q, q), 0.0)), opacity: 1.0, mask: None });
        cmds.push(Cmd::Line(Shape::Box(line, [q - half; 4]), Paint::Linear { from, to, stops: vec![(0.0, a), (0.5, b), (1.0, c)] }, pen(1.0)));
        cmds.push(Cmd::Pop);
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_changes_only_what_it_gives() {
        let mut look = Look::default();
        assert_eq!(Theme::new(&look, false), Theme::dark());
        assert_eq!(Theme::new(&look, true), Theme { radius: 12.0, small: 8.0, large: 22.0, ..Theme::light() });
        look.style.colors.dark.accent = Some("#ffcc00".into());
        look.style.glass = Some(40.0);
        look.style.corners = 6.0;
        let theme = Theme::new(&look, false);
        assert_eq!((theme.accent, theme.on_accent, theme.radius, theme.small, theme.large), (rgb(0xffcc00), rgb(0x07131f), 6.0, 4.0, 11.0));
        assert_eq!(theme.tint, rgb(0x141417).alpha(0.4));
        assert_eq!(theme.text, white(0.94));
    }
}
