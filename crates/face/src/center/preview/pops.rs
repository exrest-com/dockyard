//! To, co się otworzy: okienka na niby, okno, które zasłania półkę, poświata asystenta i pasek Windows, który wraca, gdy nie ma naszego.

use super::*;
use canvas::{
    color::rgb,
    geom::Mat,
    gfx::Paint,
};

/// Wskazana część otwiera na podglądzie swoje okienko: szerokość, wysokość i element, przy którym stoi.
fn popup(part: Part) -> Option<(f32, f32, Piece)> {
    Some(match part {
        Part::Start => (210.0, 138.0, Piece::Start),
        Part::Search => (190.0, 116.0, Piece::Search),
        Part::Quick => (136.0, 104.0, Piece::Status),
        Part::Calendar => (132.0, 112.0, Piece::Clock),
        Part::Preview => (192.0, 80.0, Piece::Apps),
        _ => return None,
    })
}

/// Szare klocki w środku okienka, w skali 1. `on`: nasze, a nie z Windows.
fn blocks(part: Part, on: bool, high: f32, skin: &Theme) -> Vec<(Rect, f32, Paint)> {
    let theme = theme::now();
    let raised: Paint = if on || part == Part::Preview { theme.raised } else { white(0.13) }.into();
    let accent: Paint = if on { skin.accent } else { rgb(0x4cc2ff) }.into();
    let mut all: Vec<(Rect, f32, Paint)> = Vec::new();
    match part {
        Part::Start => {
            all.push((rect(13.5, 9.0, 24.0, 24.0), 12.0, accent));
            all.extend((0..4).map(|at| (rect(9.0, 42.0 + 14.0 * at as f32, 33.0, 7.0), 3.0, raised.clone())));
            all.push((rect(50.0, 9.0, 1.0, 120.0), 0.0, theme.line.into()));
            all.extend((0..15).map(|at| (rect(57.0 + 30.2 * (at % 5) as f32, 27.2 + 30.2 * (at / 5) as f32, 23.2, 23.2), 6.0, raised.clone())));
        }
        Part::Search => {
            // W Windows pole szukania stoi na górze, a u nas na dole.
            let from = if on { 9.0 } else { 39.0 };
            all.extend((0..3).map(|at| (rect(9.0, from + 21.0 * at as f32, 172.0, 15.0), 3.0, raised.clone())));
        }
        Part::Quick => {
            all.extend((0..4).map(|at| (rect(9.0 + 62.0 * (at % 2) as f32, 9.0 + 28.0 * (at / 2) as f32, 56.0, 22.0), 8.0, if at == 0 { accent.clone() } else { raised.clone() })));
            for y in [72.0, 90.0] {
                all.push((rect(9.0, y, 118.0, 5.0), 3.0, raised.clone()));
                all.push((rect(9.0, y, 70.8, 5.0), 3.0, accent.clone()));
            }
        }
        Part::Calendar => all.extend((0..35).map(|at| (rect(9.0 + 17.0 * (at % 7) as f32, 16.0 + 17.0 * (at / 7) as f32, 12.0, 12.0), 6.0, if at == 17 { accent.clone() } else { raised.clone() }))),
        _ => {
            for x in [9.0, 99.0] {
                all.push((rect(x, 9.0, 84.0, high - 18.0), 6.0, raised.clone()));
                all.push((rect(x, 9.0, 84.0, 12.0), 6.0, theme.edge.into()));
            }
        }
    }
    all
}

impl Preview {
    /// Okienko wskazanej części i czy zasłania półkę, która stoi w `shelf`.
    pub(super) fn pops(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, size: Size, shelf: Rect) -> (Vec<Node<Msg>>, bool) {
        let held = self.held.as_ref().is_some_and(|held| held.moved);
        let docked = desk.docked();
        let (mut all, mut covered) = (Vec::new(), false);
        for part in [Part::Start, Part::Search, Part::Quick, Part::Calendar, Part::Preview] {
            let on = desk.on(part);
            let hot = desk.hot == Some(part) && desk.on(Part::Bar);
            // Podgląd okien z Windows nie istnieje, więc wyłączony nic nie otwiera.
            let open = hot && !held && (on || part != Part::Preview);
            let id = Id::from("okienko podglądu").of(part as usize);
            let seen = cx.on(id.of("widać"), open, over(160.0, PLAIN));
            let come = cx.on(id.of("wchodzi"), open, over(300.0, EASE));
            let Some((w, mut h, piece)) = popup(part) else { continue };
            if !hot && seen <= 0.0 {
                continue;
            }
            let under_dock = part == Part::Preview && docked;
            if under_dock {
                h = 66.0;
            }
            let place = self.layout.get(piece);
            let mut x = match place {
                Some(spot) if spot.area != 1 && !geo.island => (spot.x + (spot.w - w) / 2.0).min(self.room - w - 10.0).max(10.0),
                _ => (self.room - w) / 2.0,
            };
            let mut y = if geo.up { geo.top + geo.h + 8.0 } else { geo.top - 7.0 - h };
            if under_dock {
                y = geo.tall - (geo.low + geo.icon + 22.0) - h;
            }
            if let (Some(side), Part::Preview) = (desk.side(), part) {
                (x, y) = (if side == crate::look::Side::Left { shelf.right() + 8.0 } else { shelf.x - w - 8.0 }, shelf.y + shelf.h / 2.0 - 33.0);
            }
            if hot {
                let beside = x > shelf.right() || x + w < shelf.x;
                let above = desk.side().is_none() && geo.up && geo.top + geo.h + 8.0 + h < shelf.y;
                covered = !beside && !above && !under_dock;
            }
            if seen <= 0.0 {
                continue;
            }
            let (z, r) = (geo.z, geo.r(x, y, w, h));
            let small = 0.96 + 0.04 * come;
            let down = if geo.up && !under_dock { -12.0 } else { 12.0 } * (1.0 - come) * z;
            let round = if on { 12.0 } else { 4.0 } * z;
            let glass = if on { self.pane(r, round, skin.tint, Some(theme::now().edge), size).at(0.0, 0.0) } else { blank().over().round(round).fill(rgb(0x26262a)).edge(1.0, theme::now().edge) };
            let blocks = blocks(part, on, h, skin);
            let field = (part == Part::Search).then(|| (rect(9.0, if on { h - 33.0 } else { 9.0 }, w - 18.0, 24.0), if on { skin.accent } else { rgb(0x4cc2ff) }));
            let inside = draw(r.w, r.h, move |at: Rect, _| {
                let put = |one: Rect| rect(at.x + one.x * z, at.y + one.y * z, one.w * z, one.h * z);
                let mut all: Vec<Cmd> = blocks.iter().map(|(one, round, paint)| Cmd::Fill(Shape::Box(put(*one), [round * z; 4]), paint.clone())).collect();
                all.extend(field.map(|(one, color)| Cmd::Line(Shape::Box(put(one).grow(-0.75 * z), [11.25 * z; 4]), color.into(), pen(1.5 * z))));
                all
            });
            // Czyje to okienko, gdy nie nasze.
            let badge = (!on).then(|| row([text("Windows").font(10.5 * z, 400).line(14.0 * z)]).pad(Edges::css(1.0 * z, 7.0 * z, 1.0 * z, 7.0 * z)).corners([0.0, 3.0 * z, 0.0, 6.0 * z]).fill(rgb(0x0067c0)).ink(white(1.0)).place(Place { t: Some(0.0), r: Some(0.0), ..Place::default() }));
            all.push(stack([glass, inside]).kids(badge).at(r.x, r.y).size(r.w, r.h).off().opacity(seen).pivot(0.5, if geo.up && !under_dock { 0.0 } else { 1.0 }).mat(Mat::scale(small, small).then(&Mat::shift(0.0, down))).layer().id(id));
        }
        (all, covered)
    }

    /// Kolorowa poświata u góry ekranu, gdy ktoś wskazuje włączonego asystenta.
    pub(super) fn glow(&self, cx: &mut Cx, desk: &Desk, size: Size, z: f32) -> Option<Node<Msg>> {
        let seen = cx.on("poświata podglądu", desk.hot == Some(Part::Assistant) && desk.on(Part::Assistant), over(300.0, PLAIN));
        let theme = theme::now();
        let (from, to) = (pt(0.0, 0.0), pt(1.0, 0.0));
        let stops = vec![(0.0, theme.glow_blue), (1.0 / 3.0, theme.glow_violet), (2.0 / 3.0, theme.glow_pink), (1.0, theme.glow_blue)];
        (seen > 0.0).then(|| blank().at(0.0, 0.0).size(size.w, 70.0 * z).fill(Paint::Linear { from, to, stops }).mask(Paint::Linear { from: pt(0.0, 0.0), to: pt(0.0, 1.0), stops: vec![(0.0, white(1.0)), (1.0, white(0.0))] }).opacity(0.75 * seen).off().layer().id("poświata podglądu"))
    }
}

/// Okno, które zasłania miejsce półki: z przełącznikiem „na wierzchu” półka zostaje nad nim.
pub fn window(cx: &mut Cx, desk: &Desk, geo: &Geo) -> Option<Node<Msg>> {
    let seen = cx.on("okno na podglądzie", desk.hot == Some(Part::Always), over(200.0, PLAIN));
    if seen <= 0.0 {
        return None;
    }
    let (theme, z) = (theme::now(), geo.z);
    let (top, low) = if geo.up { (geo.top + geo.h + 8.0, 26.0) } else { (26.0, 50.0) };
    let r = geo.r(geo.room * 0.24, top, geo.room * 0.52, geo.tall - top - low);
    let dots = row((0..3).map(|_| blank().size(8.0 * z, 8.0 * z).round(4.0 * z).fill(theme.muted))).gap(5.0 * z).at(8.0 * z, 8.0 * z);
    let head = blank().at(0.0, 0.0).size(r.w, 24.0 * z).corners([9.0 * z, 9.0 * z, 0.0, 0.0]).fill(theme.edge);
    Some(stack([head, dots]).at(r.x, r.y).size(r.w, r.h).round(9.0 * z).fill(theme.solid).edge(1.0, theme.edge).opacity(seen).off().layer().id("okno na podglądzie"))
}

/// Pasek Windows wjeżdża na miejsce naszego.
pub fn native(cx: &mut Cx, desk: &Desk, geo: &Geo, time: &str) -> Option<Node<Msg>> {
    let seen = cx.on("pasek Windows", !desk.on(Part::Bar), over(450.0, EASE));
    if seen <= 0.0 {
        return None;
    }
    let z = geo.z;
    let logo = stack((0..4).map(|at| blank().at(9.5 * (at % 2) as f32 * z, 9.5 * (at / 2) as f32 * z).size(8.0 * z, 8.0 * z).fill(rgb(0x4cc2ff)))).size(17.5 * z, 17.5 * z);
    let field = blank().size(92.0 * z, 22.0 * z).round(11.0 * z).fill(white(0.12));
    let icons = (0..3).map(|_| blank().size(18.0 * z, 18.0 * z).round(4.0 * z).fill(white(0.2)));
    let clock = row([text(time).font(12.0 * z, 400).tabular()]).place(Place { r: Some(14.0 * z), t: Some(0.0), b: Some(0.0), ..Place::default() });
    let r = geo.r(0.0, geo.tall - 38.0 * seen, geo.room, 38.0);
    Some(row([logo, field]).kids(icons).kid(clock).gap(9.0 * z).pack(canvas::node::Pack::Center).at(r.x, r.y).size(r.w, r.h).fill(rgb(0x1f1f22)).ink(rgb(0xf3f3f3)).off().layer().id("pasek Windows"))
}
