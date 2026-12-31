//! Zaznaczanie i kopiowanie tekstu rozmowy. Napis w silniku nie wie nic o wskaźniku, więc każdy kawałek, który da się zaznaczyć,
//! jest tu zapisany, a miejsca w nim liczą się w znakach UTF-16. Treść nigdzie nie zostaje, dopóki człowiek nie wciśnie Ctrl+C.

use canvas::{
    color::rgb,
    geom::{pt, Point, Rect},
    node::{blank, column, Cursor, Drag, Id, Kind, Node},
    stage::{Cx, Key},
    text::{Block, Text},
};
use std::rc::Rc;

/// Drugie wciśnięcie tak blisko pierwszego zaznacza słowo.
const TWICE: f64 = 500.0;
const NEAR: f32 = 4.0;

type Spot = (Id, usize);

#[derive(Default)]
pub struct Select {
    pieces: Vec<(Id, Text)>,
    /// Z poprzedniej klatki: dopiero one są w komplecie.
    last: Vec<(Id, Text)>,
    from: Option<Spot>,
    to: Option<Spot>,
    clicked: Option<(f64, Point)>,
}

fn laid(cx: &Cx, id: Id, text: &Text) -> Option<(Rect, Rc<Block>)> {
    let place = cx.place(id)?;
    let free = cx.words().block(text, None);
    // Miejsce jest zaokrąglone do piksela, więc to, czy napis się złamał, widać po wysokości, a nie po szerokości.
    Some((place, if place.h < free.size.h + 4.0 { free } else { cx.words().block(text, Some(place.w)) }))
}

impl Select {
    /// Raz na klatkę, przed kawałkami.
    pub fn begin(&mut self) {
        self.last = std::mem::take(&mut self.pieces);
    }
    /// Coś jest zaznaczone albo właśnie się zaznacza.
    pub fn is_on(&self) -> bool {
        self.from.is_some() && self.from != self.to
    }
    pub fn clear(&mut self) {
        (self.from, self.to) = (None, None);
    }

    /// Od którego kawałka i znaku do którego.
    fn span(pieces: &[(Id, Text)], from: Option<Spot>, to: Option<Spot>) -> Option<((usize, usize), (usize, usize))> {
        let find = |spot: Option<Spot>| spot.and_then(|(id, at)| Some((pieces.iter().position(|piece| piece.0 == id)?, at)));
        let (a, b) = (find(from)?, find(to)?);
        (a != b).then_some((a.min(b), a.max(b)))
    }

    /// `node` to sam napis. `id` nie może się powtarzać.
    pub fn piece<M: 'static>(&mut self, cx: &Cx, id: Id, mut node: Node<M>) -> Node<M> {
        let Kind::Text(text) = &node.kind else { return node };
        let (text, own) = (text.clone(), node.lay.own.take());
        let mut marks = Vec::new();
        if let (Some((start, end)), Some(at)) = (Self::span(&self.last, self.from, self.to), self.last.iter().position(|piece| piece.0 == id)) {
            if (start.0..=end.0).contains(&at) {
                let (from, to) = (if at == start.0 { start.1 } else { 0 }, if at == end.0 { end.1 } else { text.words.encode_utf16().count() });
                if let Some((_, block)) = laid(cx, id, &text) {
                    marks = block.range(from, to).into_iter().map(|r| blank().at(r.x, r.y).size(r.w.max(4.0), r.h).fill(rgb(0x4d8dff).alpha(0.45))).collect();
                }
            }
        }
        self.pieces.push((id, text));
        // Zawężony napis ma pudełko tej samej szerokości, bo z niej liczą się miejsca liter.
        column(marks).kid(node).id(id).cursor(Cursor::Text).with(own, |node, own| node.own(own))
    }

    /// Najbliższe miejsce w tekście, także obok niego.
    fn spot(&self, cx: &Cx, p: Point) -> Option<Spot> {
        let away = |r: &Rect| ((r.y - p.y).max(p.y - r.bottom()).max(0.0), (r.x - p.x).max(p.x - r.right()).max(0.0));
        let near = self.pieces.iter().filter_map(|(id, text)| Some((away(&cx.place(*id)?), *id, text))).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))?;
        let (place, block) = laid(cx, near.1, near.2)?;
        // Obok kawałka liczy się jego początek albo koniec, tak jak przy czytaniu.
        let at = if p.y < place.y { 0 } else if p.y > place.bottom() { near.2.words.encode_utf16().count() } else { block.index(pt(p.x - place.x, p.y - place.y)) };
        Some((near.1, at))
    }

    pub fn take(&mut self, cx: &mut Cx, drag: Drag) {
        let Some(p) = cx.pointer else { return };
        match drag {
            Drag::Down { .. } => {
                let twice = self.clicked.take().is_some_and(|(at, old)| cx.now - at < TWICE && (p.x - old.x).hypot(p.y - old.y) < NEAR);
                self.from = self.spot(cx, p);
                self.to = self.from;
                if twice {
                    self.word();
                } else {
                    self.clicked = Some((cx.now, p));
                }
            }
            Drag::Move { dx, dy, .. } if dx.hypot(dy) > NEAR => self.to = self.spot(cx, p),
            _ => {}
        }
        cx.redraw();
    }

    fn word(&mut self) {
        let Some((id, at)) = self.from else { return };
        let Some((_, text)) = self.pieces.iter().find(|piece| piece.0 == id) else { return };
        let (mut start, mut end, mut here) = (0, 0, 0);
        for c in text.words.chars() {
            let next = here + c.len_utf16();
            if c.is_alphanumeric() || c == '_' {
                end = next;
            } else if here >= at {
                break;
            } else {
                (start, end) = (next, next);
            }
            here = next;
        }
        (self.from, self.to) = (Some((id, start)), Some((id, end)));
    }

    /// Ctrl+A i Ctrl+C, gdy nikt nie pisze w polu. Zwraca, czy to było to.
    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        if cx.typing() || !mods.ctrl || mods.alt {
            return false;
        }
        match *code {
            0x41 => self.all(),
            0x43 | 0x2d => {
                let Some(words) = self.text() else { return false };
                cx.clip.write(&words);
            }
            _ => return false,
        }
        true
    }

    pub fn all(&mut self) {
        self.from = self.pieces.first().map(|piece| (piece.0, 0));
        self.to = self.pieces.last().map(|(id, text)| (*id, text.words.encode_utf16().count()));
    }

    /// Zaznaczony tekst, po wierszu na kawałek.
    pub fn text(&self) -> Option<String> {
        let (start, end) = Self::span(&self.pieces, self.from, self.to)?;
        let cut = |(at, (_, text)): (usize, &(Id, Text))| {
            let units: Vec<u16> = text.words.encode_utf16().collect();
            let (from, to) = (if at == start.0 { start.1 } else { 0 }, if at == end.0 { end.1 } else { units.len() });
            String::from_utf16_lossy(&units[from.min(units.len())..to.min(units.len())])
        };
        Some(self.pieces.iter().enumerate().skip(start.0).take(end.0 - start.0 + 1).map(cut).collect::<Vec<_>>().join("\n"))
    }
}
