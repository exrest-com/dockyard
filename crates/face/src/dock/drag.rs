//! Przeciąganie własnych ikon: zmiana kolejności, zdejmowanie z półki, wrzucanie do Kosza i przypinanie otwartego programu.

use super::{Act, Dock, Item, Kind, SLIDE};
use canvas::{
    curve::{keys, Curve},
    geom::Point,
    gfx::Picture,
    node::{Drag as Pulled, Id},
    stage::Cx,
};
use words::pick;

/// Tyle pikseli ręka może drgnąć przy kliknięciu.
const SLACK: f32 = 8.0;
/// O tyle trzeba wyciągnąć ikonę nad półkę, żeby ją zdjąć.
const PULL: f32 = 26.0;
/// Tyle znika zdjęta ikona.
pub const PUFF: f64 = 180.0;
/// Trzymana ikona jest trochę większa.
pub const HELD: f32 = 1.12;

pub struct Drag {
    pub id: Id,
    from: Point,
    pub at: Point,
    pub moved: bool,
    /// Trzymana nad Koszem.
    pub binned: bool,
}

/// Wielkość i krycie znikającej ikony po `ms` milisekundach.
pub fn puff(ms: f32) -> (f32, f32) {
    let t = ms / PUFF as f32;
    const IN: Curve = Curve::Bezier(0.42, 0.0, 1.0, 1.0);
    (HELD * keys(t, &[(0.0, 1.0), (1.0, 0.2)], IN, 1.0), keys(t, &[(0.0, 0.75), (1.0, 0.0)], IN, 0.0))
}

/// O tyle cień wystaje poza ikonę z każdej strony.
pub const ROOM: usize = 28;

/// Rozmyty czarny kształt obrazka o boku `side` pikseli. Cień jest miękki, więc wystarcza mu zwykła gęstość.
pub fn shade(picture: &Picture, side: usize) -> Picture {
    let whole = side + 2 * ROOM;
    let mut ink = vec![0.0f32; whole * whole];
    let (w, h) = (picture.w as usize, picture.h as usize);
    for y in 0..side {
        for x in 0..side {
            let alpha = picture.data[(y * h / side * w + x * w / side) * 4 + 3];
            ink[(y + ROOM) * whole + x + ROOM] = alpha as f32 / 255.0;
        }
    }
    // Trzy średnie z sąsiadów, wzdłuż i w poprzek, dają prawie to samo co rozmycie Gaussa o promieniu 10.
    const NEAR: usize = 9;
    for step in [1, whole] {
        for _ in 0..3 {
            let old = ink.clone();
            for line in 0..whole {
                let at = |i: usize| line * (whole + 1 - step) + i * step;
                let mut sum: f32 = (0..NEAR).map(|i| old[at(i)]).sum();
                for i in 0..whole {
                    sum += if i + NEAR < whole { old[at(i + NEAR)] } else { 0.0 };
                    ink[at(i)] = sum / (2 * NEAR + 1) as f32;
                    sum -= if i >= NEAR { old[at(i - NEAR)] } else { 0.0 };
                }
            }
        }
    }
    Picture::new(whole as u32, whole as u32, ink.iter().flat_map(|a| [0, 0, 0, (a * 0.35 * 255.0).round() as u8]).collect())
}

impl Dock {
    pub(super) fn pull(&mut self, id: Id, how: Pulled, cx: &mut Cx) {
        let at = cx.pointer.unwrap_or_default();
        match how {
            Pulled::Down { .. } => {
                self.drag = Some(Drag { id, from: at, at, moved: false, binned: false });
            }
            Pulled::Move { .. } => self.drag_to(at, cx),
            Pulled::Up { moved } => {
                // Drobne drgnięcie to dla półki dalej kliknięcie, choć scena już go nie wyśle.
                let clicked = moved && self.drag.as_ref().is_some_and(|drag| !drag.moved);
                self.release(true, cx);
                if clicked && self.at(id).is_some_and(|at| self.list[at].is_app()) {
                    self.activate(id, cx);
                }
            }
            Pulled::Lost => self.release(false, cx),
        }
    }

    fn drag_to(&mut self, p: Point, cx: &mut Cx) {
        let Some(drag) = &mut self.drag else { return };
        if !drag.moved && (p.x - drag.from.x).hypot(p.y - drag.from.y) < SLACK {
            return;
        }
        let (id, first) = (drag.id, !drag.moved);
        (drag.at, drag.moved) = (p, true);
        let Some(at) = self.at(id) else { return };
        if first {
            self.away();
            self.list[at].hand = Some(Point::default());
            self.list[at].back = None;
            let picture = self.art.get(&self.list[at].target).and_then(|art| art.picture.as_ref()).filter(|_| self.list[at].is_app());
            let shade = picture.map(|picture| shade(picture, self.icon.round() as usize));
            self.list[at].shade = shade;
        }
        let (pinned, gap, left) = (self.list[at].is_pinned(), self.list[at].kind == Kind::Gap, self.list[at].leaving);
        let glass = self.glass();
        let pulled = self.side.far(&glass, p) > PULL;
        let binned = pinned && !pulled && self.over_bin(self.side.onto(&glass, p), left, cx.now);
        let leaving = pinned && (binned || pulled);
        self.drag.as_mut().unwrap().binned = binned;
        if leaving != left {
            self.list[at].leaving = leaving;
            if leaving {
                let words = if gap { pick("Puść, żeby usunąć separator", "Release to remove the separator") } else { pick("Puść, żeby zdjąć z półki", "Release to take it off the shelf") };
                self.label.say(words, None);
            } else {
                self.label.hide();
            }
        }
        if pinned && !leaving {
            let along = self.side.along(p);
            let other = self.pin_spans().into_iter().find(|(other, start, end)| {
                // Wąska kreska po zamianie z ikoną dalej jest nad nią, więc zamienia się dopiero za jej środkiem.
                let past = || if *other > at { along > (start + end) / 2.0 } else { along < (start + end) / 2.0 };
                *other != at && along > *start && along < *end && (!gap || past())
            });
            if let Some((other, ..)) = other {
                let before = self.spots(cx.now);
                let cell = self.list.remove(at);
                self.list.insert(other, cell); // po wyjęciu ta sama liczba znaczy: za nią w prawo, przed nią w lewo
                self.glide(before, cx);
            }
        }
    }

    fn pins_now(&self) -> Vec<String> {
        self.list.iter().filter(|cell| cell.is_pinned()).map(|cell| cell.target.clone()).collect()
    }

    /// Otwarty program puszczony przed końcem ostatniego skrótu, a gdy nic nie jest przypięte, wyciągnięty z półki.
    fn pins_here(&self, p: Point) -> bool {
        match self.pin_spans().last() {
            Some((_, _, end)) => self.side.along(p) < end + 8.0,
            None => self.side.far(&self.glass(), p) > PULL,
        }
    }

    pub(super) fn release(&mut self, released: bool, cx: &mut Cx) {
        let Some(drag) = self.drag.take() else { return };
        let Some(at) = self.at(drag.id).filter(|_| drag.moved) else { return };
        if self.list[at].kind == Kind::Run {
            self.list[at].hand = None;
            if let Some(group) = self.list[at].group.clone().filter(|_| released && self.pins_here(drag.at)) {
                let mut order = self.pins_now();
                order.insert(self.drop_index(drag.at), group.target.clone());
                self.tell(Act::Pin { item: Item { name: group.name, target: group.target }, order });
            }
            return self.arrange(&[], cx);
        }
        self.label.hide();
        if self.list[at].leaving && released {
            self.list[at].puff = Some(cx.now); // znika w miejscu puszczenia, dopiero potem schodzi z listy
            return;
        }
        let cell = &mut self.list[at];
        (cell.hand, cell.leaving, cell.back) = (None, false, Some(SLIDE));
        // Nowa kolejność obowiązuje, zanim program ją potwierdzi.
        let order = self.pins_now();
        self.pins = order.iter().filter_map(|target| self.pins.iter().find(|pin| pin.target == *target).cloned()).collect();
        self.arrange(&[], cx);
        self.tell(Act::Order(order));
    }

    /// Nie udało się zdjąć pozycji z `Act::Unpin`: została na liście, więc wraca na miejsce.
    pub fn kept(&mut self, target: &str, reason: impl Into<String>, cx: &mut Cx) {
        self.problem(reason, cx);
        if let Some(cell) = self.list.iter_mut().find(|cell| cell.target == target && cell.puff.is_some()) {
            (cell.puff, cell.hand, cell.leaving) = (None, None, false);
        }
        self.arrange(&[], cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shade_is_soft_and_keeps_its_ink() {
        let solid = Picture::new(8, 8, vec![255; 8 * 8 * 4]);
        let shade = shade(&solid, 32);
        let ink = |x: usize, y: usize| shade.data[(y * shade.w as usize + x) * 4 + 3];
        let middle = shade.w as usize / 2;
        assert!(ink(middle, middle) > 40 && ink(0, middle) == 0 && ink(ROOM, middle) < ink(middle, middle));
        assert_eq!(ink(ROOM + 3, middle), ink(middle, ROOM + 3), "tak samo w obu kierunkach");
        assert!((ink(ROOM + 3, middle) as i32 - ink(shade.w as usize - ROOM - 4, middle) as i32).abs() <= 1);
        let all: f32 = shade.data.chunks(4).map(|p| p[3] as f32).sum();
        assert!((all / (32.0 * 32.0 * 0.35 * 255.0) - 1.0).abs() < 0.03, "{all}");
    }

    #[test]
    fn a_taken_off_icon_shrinks_away() {
        assert_eq!(puff(0.0), (HELD, 0.75));
        assert!((puff(180.0).0 - HELD * 0.2).abs() < 1e-3 && puff(180.0).1 == 0.0);
    }
}
