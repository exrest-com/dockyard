//! Miniatura stylu: sam układ paska i półki na rozmytej tapecie.

use super::{
    plan::{docks, lone, plan, Rules, ROOM},
    style::Style,
};
use crate::{
    look::{Edge, Glass, Piece, Side},
    theme::{self, Theme},
};
use canvas::{
    color::Color,
    curve::{over, EASE},
    geom::{pt, rect, Mat, Rect},
    gfx::{Cmd, Paint, Shape},
    node::{draw, stack, Id, Node},
    stage::Cx,
};

const HIGH: f32 = 250.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Pane,
    Mark,
    Main,
}
type Block = (Rect, f32, Kind);

/// Klocki w polu 844 × 250 i strona, którą widać, gdy pole jest za wąskie: od zera (lewa) do jednego.
fn blocks(style: &Style) -> (Vec<Block>, f32) {
    let mut style = style.clone();
    let (island, islands) = (style.bar.island, style.bar.look == Glass::Islands && !style.bar.island);
    if island {
        (style.bar.left, style.bar.right) = (Vec::new(), Vec::new()); // wyspa w spoczynku
    }
    let docked = docks(&style);
    let top = style.bar.edge == Edge::Top;
    let tall = style.bar.height as f32 * 1.1;
    let rim = if islands || island { 14.0 } else { 0.0 };
    let y = if top { rim } else { HIGH - tall - rim };
    let gone: &[Piece] = if docked { &[Piece::Apps] } else { &[] };
    let plan = plan(&style, Rules { gone, ..Rules::default() });
    let corners = style.corners as f32;
    let mut all = Vec::new();
    let mut put = |x: f32, y: f32, w: f32, h: f32, round: f32, kind: Kind| all.push((rect(x, y, w, h), round.min(h / 2.0), kind));
    let round = if island { tall / 2.0 } else if islands { corners * 1.2 } else { 0.0 };
    // Bok pigułki w spoczynku jest schowany, więc na miniaturze jest tylko jej środek.
    for run in plan.runs.iter().filter(|run| !run.faint) {
        put(run.x, y, run.w, tall, round, Kind::Pane);
    }
    for spot in plan.at.iter().filter(|spot| islands && lone(spot.piece)) {
        put(spot.x, y, spot.w, tall, round, Kind::Pane);
    }
    for spot in &plan.at {
        let (size, middle) = (tall * 0.38, y + tall / 2.0);
        match spot.piece {
            Piece::Apps => (0..3).for_each(|at| put(spot.x + 7.0 + at as f32 * 23.0, middle - size / 2.0, size, size, 5.0, Kind::Mark)),
            Piece::Start => put(spot.x + (spot.w - size) / 2.0, middle - size / 2.0, size, size, 5.0, Kind::Main),
            Piece::Desktop => {}
            _ if spot.w < 40.0 => put(spot.x + (spot.w - size) / 2.0, middle - size / 2.0, size, size, size / 2.0, Kind::Mark),
            _ => {
                let wide = (spot.w - 8.0).min(spot.w * 0.7);
                put(spot.x + (spot.w - wide) / 2.0, middle - tall * 0.1, wide, tall * 0.2, 9.0, Kind::Mark);
            }
        }
    }
    let count = if docked { 8 } else { 5 };
    let side = style.dock.side;
    let beside = docked && side != Side::Bottom;
    let under = y + tall;
    let icon = style.dock.icon as f32 * 1.05;
    let icon = if beside { icon.min((HIGH - under - 32.0) / count as f32 - 8.0) } else { icon };
    let long = count as f32 * (icon + 8.0) + 12.0;
    let (left, low) = if beside {
        (if side == Side::Left { 12.0 } else { ROOM - icon - 32.0 }, (under + HIGH - long) / 2.0)
    } else {
        ((ROOM - long) / 2.0, if top { HIGH - icon - 32.0 } else { y - icon - 28.0 })
    };
    let (wide, deep) = if beside { (icon + 20.0, long) } else { (long, icon + 20.0) };
    put(left, low, wide, deep, corners * 1.5, Kind::Pane);
    for at in 0..count {
        let far = at as f32 * (icon + 8.0);
        let (x, y) = if beside { (left + 10.0, low + 10.0 + far) } else { (left + 10.0 + far, low + 10.0) };
        put(x, y, icon, icon, icon * 0.26, if at > 0 { Kind::Mark } else { Kind::Main });
    }
    // Z boku miniatura jest przycięta, więc pokazuje tę stronę, po której stoi dok.
    (all, match side { Side::Left if beside => 0.0, Side::Right if beside => 1.0, _ => 0.5 })
}

/// Miniatura o tej wielkości; `tile` to kafelek, pod którym rośnie. Przycina ją kafelek, bo własne przycięcie zgubiłoby jego rogi.
pub fn sketch<M: 'static>(cx: &mut Cx, tile: Id, style: &Style, w: f32, h: f32) -> Node<M> {
    let theme = theme::now();
    let skin = Theme::new(&style.look(), theme.light);
    let (blocks, from) = blocks(style);
    let hot = cx.hovered(tile);
    let grow = 1.0 + 0.04 * cx.on(tile.of("miniatura"), hot, over(500.0, EASE));
    let wall = cx.wall.clone();
    let raised = theme.raised;
    let color = move |kind: Kind| -> Color { match kind { Kind::Pane => skin.tint, Kind::Mark => skin.text.fade(0.42), Kind::Main => skin.accent } };
    let back = draw(w, h, move |r: Rect, _| match &wall {
        Some(wall) => {
            let (pw, ph) = (wall.picture.w as f32, wall.picture.h as f32);
            let k = (r.w / pw).max(r.h / ph);
            let picture = Cmd::Picture { picture: wall.picture.clone(), to: rect(r.x + (r.w - pw * k) / 2.0, r.y + (r.h - ph * k) / 2.0, pw * k, ph * k), round: 0.0, opacity: 1.0, cover: true };
            vec![Cmd::Push { mat: Mat::ID, clip: Some((r, 0.0)), opacity: 1.0, mask: None }, picture, Cmd::Pop]
        }
        None => vec![Cmd::Fill(Shape::Box(r, [0.0; 4]), Paint::from(raised))],
    });
    let front = draw(w, h, move |r: Rect, _| {
        let k = (r.w / ROOM).max(r.h / HIGH);
        let at = pt(r.x + (r.w - ROOM * k) * from, r.y + (r.h - HIGH * k) / 2.0);
        blocks.iter().map(|(one, round, kind)| Cmd::Fill(Shape::Box(rect(at.x + one.x * k, at.y + one.y * k, one.w * k, one.h * k), [round * k; 4]), color(*kind).into())).collect()
    });
    stack([back, front.mat(Mat::scale(grow, grow)).pivot(0.5, 1.0).layer()]).size(w, h)
}

#[cfg(test)]
mod tests {
    use super::{super::style::tests::built_in, *};

    #[test]
    fn a_sketch_shows_what_makes_each_style_different() {
        let count = |name: &str, kind: Kind| blocks(&built_in(name)).0.iter().filter(|one| one.2 == kind).count();
        // Pas i dok to dwa kawałki szkła, pigułka i dok też, a wysp jest więcej.
        assert_eq!((count("macos", Kind::Pane), count("island", Kind::Pane)), (2, 2));
        assert!(count("dockyard", Kind::Pane) > 5);
        let mut mac = built_in("macos");
        mac.dock.side = Side::Right;
        assert_eq!(blocks(&mac).1, 1.0);
        for name in ["dockyard", "macos", "island"] {
            assert!(blocks(&built_in(name)).0.iter().all(|(r, ..)| r.y >= 0.0 && r.bottom() <= HIGH), "{name}");
        }
    }
}
