//! Lista, która się nie mieści: kółko, płynny przejazd, dojście z klawiatury i cienki pasek z boku. Pasek leży na treści i nie zabiera
//! jej miejsca.

use crate::theme;
use canvas::{
    curve::{over, Curve, Move, OUT},
    node::{blank, column, Drag, Id, Node, Place},
    stage::Cx,
};

/// Ząbek kółka to tyle co w przeglądarce.
const STEP: f32 = 100.0;
/// Tyle nad i pod pokazanym elementem mieści się jeszcze jego obwódka.
const AROUND: f32 = 3.0;
const SLIDE: Move = over(180.0, OUT);
const AT_ONCE: Move = over(0.0, Curve::Linear);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Roll {
    Turn(f32),
    Bar(Drag),
}

#[derive(Default)]
pub struct Reel {
    to: f32,
    /// Gdzie naprawdę stała w ostatniej klatce.
    seen: f32,
    /// Gdzie lista była, gdy złapano pasek.
    grip: Option<f32>,
    /// Skok bez przejazdu.
    jump: bool,
    /// Treść właśnie się zmieniła, więc wysokość z poprzedniej klatki jeszcze nic nie znaczy.
    fresh: bool,
    /// Element, który trzeba pokazać.
    target: Option<Id>,
    /// Ile widać i ile jest wszystkiego, gdy widok liczy to z góry (`follow`). Bez tego liczy się poprzednia klatka.
    known: Option<(f32, f32)>,
}

impl Reel {
    pub fn top(&mut self) {
        *self = Reel { jump: true, ..Reel::default() };
    }
    pub fn at(&self) -> f32 {
        self.to
    }
    /// Od razu w to miejsce nowej treści, na przykład tam, gdzie ktoś był, zanim otworzył podstronę.
    pub fn put(&mut self, at: f32) {
        *self = Reel { to: at, jump: true, fresh: true, ..Reel::default() };
    }
    fn span(&self, cx: &Cx, id: Id) -> Option<(f32, f32)> {
        self.known.or_else(|| cx.roll(id).map(|(seen, all)| (seen.h, all.h)))
    }
    /// Staje w tym miejscu od razu. Lista może się dopiero narysować: wraca wtedy tam, gdzie już była.
    pub fn go(&mut self, at: f32) {
        *self = Reel { to: at.max(0.0), jump: true, ..Reel::default() };
    }
    fn quick(&self) -> Move {
        if self.jump || self.grip.is_some() { AT_ONCE } else { SLIDE }
    }
    /// Gdzie lista będzie w tej klatce, dla rzeczy, które trzymają się jej brzegu. Trzeba zapytać przed `node`.
    pub fn now(&self, cx: &mut Cx, id: Id) -> f32 {
        let to = if self.span(cx, id).is_some() { self.to.min(self.far(cx, id)) } else { self.to };
        cx.ease(id.of("at"), to, self.quick()).round()
    }
    /// Ile najdalej można przewinąć.
    fn far(&self, cx: &Cx, id: Id) -> f32 {
        self.span(cx, id).map_or(0.0, |(seen, all)| (all - seen).max(0.0))
    }

    /// Rozmowa: kto był na końcu, zostaje na końcu, a z `older` coś przybyło na początku i czytany wiersz stoi w miejscu.
    pub fn follow(&mut self, seen: f32, all: f32, older: bool) {
        let before = self.known.replace((seen, all));
        if before == self.known {
            return;
        }
        let ((had, were), far) = (before.unwrap_or_default(), (all - seen).max(0.0));
        // Prawie koniec to też koniec.
        let to = if older { self.to + all - were } else if (were - had).max(0.0) - self.to < 50.0 { far } else { self.to };
        self.jump |= to != self.to;
        self.to = to.clamp(0.0, far);
    }
    /// Od razu na sam koniec. Tylko z `follow`.
    pub fn end(&mut self) {
        let (seen, all) = self.known.unwrap_or_default();
        (self.to, self.jump) = ((all - seen).max(0.0), true);
    }

    pub fn update(&mut self, cx: &Cx, id: Id, roll: Roll) {
        let far = self.far(cx, id);
        match roll {
            Roll::Turn(notches) => self.to -= notches * STEP,
            Roll::Bar(Drag::Down { .. }) => self.grip = Some(self.to),
            Roll::Bar(Drag::Move { dy, .. }) => {
                if let (Some(from), Some((seen, all))) = (self.grip, self.span(cx, id)) {
                    let room = seen - thumb(seen, all) - 4.0;
                    self.to = from + dy * far / room.max(1.0);
                }
            }
            Roll::Bar(_) => self.grip = None,
        }
        self.to = self.to.clamp(0.0, far);
    }

    /// Element, do którego doszła klawiatura: tyle wystarczy w `View::focused`. Przewinie się w najbliższej klatce, a to, co leży poza
    /// listą, niczego nie rusza.
    pub fn show(&mut self, target: impl Into<Id>) {
        self.target = Some(target.into());
    }

    /// Pokazuje cały element, przewijając tylko tyle, ile trzeba. `false`, gdy trzeba spróbować jeszcze raz, bo był za daleko.
    pub fn reveal(&mut self, cx: &Cx, id: Id, target: Id) -> bool {
        let Some(frame) = cx.place(id) else { return true };
        let far = self.far(cx, id);
        let Some(place) = cx.place(target) else {
            self.to = (self.to + frame.h).min(far);
            return self.to >= far;
        };
        // Lista może być w połowie przejazdu, więc liczy się miejsce w treści, a nie na ekranie.
        let (top, bottom) = (place.y - frame.y + self.seen - AROUND, place.bottom() - frame.y + self.seen + AROUND);
        self.to = if top < self.to { top } else { self.to.max((bottom - frame.h).min(top)) }.clamp(0.0, far);
        true
    }

    /// `inside` to kolumna z całą treścią, a `id` musi być tylko jej.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, id: Id, inside: Node<M>, message: impl Fn(Roll) -> M + Clone + 'static) -> Node<M> {
        if let Some(target) = self.target.take().filter(|target| inside.holds(*target)) {
            if !self.reveal(cx, id, target) {
                self.target = Some(target);
                cx.soon();
            }
        }
        // Dopóki lista się nie ułoży, nie wiadomo, ile jej jest.
        if std::mem::take(&mut self.fresh) {
            cx.soon();
        } else if self.span(cx, id).is_some() {
            self.to = self.to.min(self.far(cx, id));
        }
        let at = cx.ease(id.of("at"), self.to, self.quick());
        self.jump = false;
        self.seen = at.round();
        let mut whole = column([inside.id(id).shrink(1.0).scroll(0.0, self.seen)]).shrink(1.0).layer().wheel({
            let message = message.clone();
            move |by| message(Roll::Turn(by))
        });
        if let Some((seen, all)) = self.span(cx, id).filter(|(seen, all)| *all > seen + 0.5) {
            let high = thumb(seen, all);
            let top = 2.0 + (seen - high - 4.0) * (at / (all - seen)).min(1.0);
            let bar = id.of("bar");
            let hovered = cx.hovered(bar);
            let near = cx.on(bar.of("near"), hovered || self.grip.is_some(), over(140.0, OUT));
            let color = theme::now().edge.mix(theme::now().muted, near * 0.6);
            let line = blank().w(4.0).round(2.0).fill(color).place(Place { t: Some(0.0), b: Some(0.0), r: Some(2.0), l: None });
            whole = whole.kid(blank().id(bar).size(10.0, high).kid(line).drag(move |how| message(Roll::Bar(how))).place(Place { t: Some(top), r: Some(0.0), ..Place::default() }).layer());
        }
        whole
    }
}

fn thumb(seen: f32, all: f32) -> f32 {
    (seen * seen / all).clamp(24.0_f32.min(seen), seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, Size}, gfx::Gfx, node::text, stage::{Button, Pointer, Stage, View}};
    use std::rc::Rc;

    struct Long(Reel);
    impl View for Long {
        type Msg = Roll;
        fn view(&mut self, cx: &mut Cx) -> Node<Roll> {
            let list = column((0..20usize).map(|i| text(format!("Wiersz {i}")).line(20.0).id(i)));
            column([self.0.node(cx, "list".into(), list, |roll| roll)]).w(100.0).h(100.0)
        }
        fn update(&mut self, roll: Roll, cx: &mut Cx) {
            self.0.update(cx, "list".into(), roll);
        }
    }

    #[test]
    fn a_long_list_rolls_and_then_rests() {
        let mut stage = Stage::new(Long(Reel::default()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0));
        stage.frame(0.0);
        stage.pointer(Pointer::Wheel(-1.0, pt(20.0, 50.0)), 10.0);
        stage.frame(10.0);
        stage.frame(400.0);
        stage.frame(401.0); // pod wskaźnikiem jest już inny wiersz
        assert_eq!((stage.view.0.at(), stage.place_of("Wiersz 5").unwrap().y, stage.due()), (100.0, 0.0, None));
        stage.pointer(Pointer::Wheel(-9.0, pt(20.0, 50.0)), 410.0);
        assert_eq!(stage.view.0.at(), 300.0, "nie dalej niż koniec");
        stage.frame(410.0);
        stage.frame(800.0);
        stage.pointer(Pointer::Down(Button::Left, pt(95.0, 90.0)), 810.0);
        stage.pointer(Pointer::Move(pt(95.0, 0.0)), 820.0);
        stage.frame(820.0);
        stage.frame(830.0);
        assert!(stage.view.0.at() == 0.0 && stage.place_of("Wiersz 0").unwrap().y == 0.0, "pasek ciągnie listę bez zwłoki");
    }

    #[test]
    fn a_list_that_comes_back_stands_where_it_was() {
        let mut stage = Stage::new(Long(Reel::default()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0));
        stage.view.0.go(200.0);
        assert_eq!(stage.view.0.now(&mut stage.cx, "list".into()), 200.0);
        stage.frame(0.0);
        assert_eq!((stage.view.0.at(), stage.place_of("Wiersz 10").unwrap().y), (200.0, 0.0), "od razu na miejscu");
    }

    /// Dwie strony na zmianę w jednym miejscu.
    struct Pages(Reel, usize);
    impl View for Pages {
        type Msg = Roll;
        fn view(&mut self, cx: &mut Cx) -> Node<Roll> {
            let list = column((0..self.1).map(|i| text(format!("Wiersz {i}")).line(20.0).id(i)));
            column([self.0.node(cx, "list".into(), list, |roll| roll)]).w(100.0).h(100.0)
        }
        fn update(&mut self, _: Roll, _: &mut Cx) {}
    }

    #[test]
    fn going_back_to_a_longer_page_lands_where_it_was_left() {
        let mut stage = Stage::new(Pages(Reel::default(), 6), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0));
        stage.frame(0.0);
        for (many, to, lands) in [(20, 200.0, 200.0), (6, 0.0, 0.0), (20, 999.0, 300.0)] {
            stage.view.1 = many;
            stage.view.0.put(to);
            for now in [10.0, 20.0, 30.0] {
                stage.cx.redraw();
                stage.frame(now);
            }
            assert_eq!(stage.view.0.at(), lands);
        }
    }

    #[test]
    fn the_keyboard_brings_a_hidden_row_into_view() {
        let mut stage = Stage::new(Long(Reel::default()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0));
        stage.frame(0.0);
        assert!(!stage.view.0.reveal(&stage.cx, "list".into(), 9usize.into()));
        for now in [1.0, 400.0] {
            stage.cx.redraw();
            stage.frame(now);
        }
        assert!(stage.view.0.reveal(&stage.cx, "list".into(), 9usize.into()));
        assert_eq!(stage.view.0.at(), 103.0);
        // Następny klawisz w połowie przejazdu liczy od miejsca w treści. Gdy coś ma klawiaturę, wiadomo od razu, gdzie stoi każdy wiersz.
        stage.cx.focus(0usize);
        stage.frame(400.0);
        let mut now = 410.0;
        for (row, to) in [(16usize, 243.0), (17, 263.0), (14, 263.0), (3, 57.0), (99, 57.0)] {
            stage.view.0.show(row);
            stage.cx.redraw();
            stage.frame(now);
            assert_eq!(stage.view.0.at(), to, "{row}");
            now += 30.0;
        }
        for now in [now, now + 200.0, now + 201.0] {
            stage.frame(now);
        }
        assert_eq!((stage.place_of("Wiersz 3").unwrap().y, stage.due()), (3.0, None));
    }

    #[test]
    fn what_is_read_in_a_conversation_stays_in_its_place() {
        let cx = Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 100.0 }, 1.0);
        let mut reel = Reel::default();
        reel.follow(100.0, 400.0, false);
        assert_eq!(reel.at(), 300.0);
        reel.follow(100.0, 450.0, false);
        assert_eq!(reel.at(), 350.0, "koniec zostaje końcem");
        reel.update(&cx, "rozmowa".into(), Roll::Turn(2.0));
        reel.follow(100.0, 500.0, false);
        assert_eq!(reel.at(), 150.0, "nowe na dole niczego nie przesuwa");
        reel.follow(100.0, 700.0, true);
        assert_eq!(reel.at(), 350.0, "starsze na górze też nie");
        reel.follow(100.0, 120.0, false);
        assert_eq!(reel.at(), 20.0);
    }

    #[test]
    fn a_short_list_has_no_bar_and_one_that_got_shorter_stays_at_its_end() {
        let mut stage = Stage::new(Long(Reel::default()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 100.0, h: 600.0 }, 1.0));
        stage.frame(0.0);
        stage.frame(1.0);
        assert!(stage.cx.place(Id::from("list").of("bar")).is_none() && stage.due().is_none());
        stage.view.0.to = 100.0;
        stage.cx.redraw();
        stage.frame(2.0);
        assert_eq!(stage.view.0.at(), 0.0);
    }
}
