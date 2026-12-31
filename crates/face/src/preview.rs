//! Podgląd okien programu nad jego ikoną, a przy doku z boku ekranu obok niej. Karty rysujemy sami, a żywe miniatury
//! kładzie na nich program, więc przy każdej zmianie mówimy mu, gdzie dokładnie stoją i skąd panel wjeżdża.

use crate::{
    album::{self, Found, Key as Page},
    reel::{Reel, Roll},
    theme, Tell,
};
use canvas::{
    color::black,
    curve::{over, Curve, OUT, PLAIN},
    geom::{pt, rect, Edges, Mat, Point, Rect, Size},
    gfx::Cmd,
    node::{blank, column, draw, icon, picture, row, stack, text, Id, Len, Node, Place, Role, Side},
    stage::{Cx, View},
};
use serde::Deserialize;
use words::pick;

/// Odstęp panelu od krawędzi pasa i tyle, o ile podjeżdża, gdy się pojawia.
const SIDE: f32 = 8.0;
const RISE: f32 = 8.0;
/// Tak samo rusza miniaturami src/preview.rs.
const MOTION: f32 = 120.0;
const SLIDE: Curve = Curve::Bezier(0.33, 1.0, 0.68, 1.0);
/// Rama i margines panelu, a potem margines karty.
const RIM: f32 = 7.0;
const HEAD: f32 = 26.0;
const LIST: (f32, f32) = (340.0, 380.0);

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Card {
    pub id: isize,
    pub title: String,
    pub active: bool,
    /// Rozmiar okna; zera, gdy nie ma z niego obrazu.
    pub width: f32,
    pub height: f32,
}

/// Krawędź ekranu, przy której stoi pasek albo dok.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

/// Zdarzenie `open`: czyje okna pokazać i gdzie leży pas, na którym stoi panel.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub seq: u32,
    /// Panelu nie ma jeszcze na ekranie, więc nie ma skąd przejechać.
    pub fresh: bool,
    pub target: String,
    pub name: String,
    pub windows: Vec<Card>,
    /// Środek ikony w poziomie, liczony od lewej strony pasa.
    pub center: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub below: bool,
    pub side: Edge,
    /// Środek ikony w pionie, gdy dok stoi z boku.
    pub middle: f32,
}

impl Data {
    fn beside(&self) -> bool {
        matches!(self.side, Edge::Left | Edge::Right)
    }
}

/// Miejsce na miniaturę okna, w pikselach pasa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Thumb {
    pub id: isize,
    pub area: Rect,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Placement {
    pub seq: u32,
    pub frame: Rect,
    /// Skąd panel wjeżdża na swoje miejsce; miniatury jadą razem z nim.
    pub shift: (f32, f32),
    pub thumbs: Vec<Thumb>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Gdzie stoi panel i miniatury (`place_preview`). Wychodzi od razu z każdego `set`.
    Place(Placement),
    /// Pokaż to okno (`pick_window`).
    Pick(isize),
    /// Zamknij to okno (`close_window`).
    Shut(isize),
}

/// Karta: szerokość miniatury z miejscem na tytuł, sama miniatura i wysokość, w której stoją wszystkie.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fit {
    width: f32,
    shot: Size,
    stage: f32,
}

/// Rozmiary kart mieszczących się obok siebie albo, gdy `stacked`, jedna pod drugą. Nic, gdy nawet zmniejszone się nie mieszczą.
fn fit(windows: &[Card], room: f32, stacked: bool) -> Option<Vec<Fit>> {
    [1.0, 0.9, 0.8, 0.7, 0.6].into_iter().find_map(|zoom| {
        let (w, h) = (240.0 * zoom, 150.0 * zoom);
        let mut fits: Vec<Fit> = windows.iter().map(|card| {
            // Małych okien nie powiększamy; brak obrazu dostaje kafelek z ikoną.
            let shot = if card.width > 0.0 && card.height > 0.0 {
                let scale = (w / card.width).min(h / card.height).min(1.0);
                Size { w: card.width * scale, h: card.height * scale }
            } else {
                Size { w: w * 0.75, h }
            };
            // Pod wąskim oknem ma się zmieścić kawałek tytułu.
            Fit { width: shot.w.max(150.0).round(), shot: Size { w: shot.w.round().max(1.0), h: shot.h.round().max(1.0) }, stage: shot.h.round().max(1.0) }
        }).collect();
        let most = |size: fn(&Fit) -> f32| fits.iter().map(size).fold(0.0, f32::max);
        let total = if stacked {
            // Wspólna szerokość, żeby karty miały równe brzegi.
            let wide = most(|fit| fit.width);
            fits.iter_mut().for_each(|fit| fit.width = wide);
            fits.iter().map(|fit| fit.stage + 52.0).sum::<f32>()
        } else {
            // Wspólna wysokość, żeby miniatury stały w jednej linii.
            let high = most(|fit| fit.stage);
            fits.iter_mut().for_each(|fit| fit.stage = high);
            fits.iter().map(|fit| fit.width + 22.0).sum()
        };
        (total + 14.0 <= room).then_some(fits)
    })
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Pick(isize),
    Shut(isize),
    Roll(Roll),
}

pub struct Preview {
    tell: Tell<Act>,
    data: Data,
    /// Bez rozmiarów panel jest listą samych tytułów.
    fits: Option<Vec<Fit>>,
    panel: Rect,
    shown: bool,
    /// Wskaźnik ruszył się nad panelem. Wcześniej podświetlenie karty byłoby pozostałością po poprzednim razie.
    live: bool,
    /// Środek panelu wzdłuż paska albo doku, żeby następny wjechał z tamtego miejsca.
    middle: Option<f32>,
    shift: (f32, f32),
    since: f64,
    reel: Reel,
}

impl Preview {
    pub fn new(tell: Tell<Act>) -> Self {
        Preview { tell, data: Data::default(), fits: None, panel: Rect::default(), shown: false, live: false, middle: None, shift: (0.0, 0.0), since: f64::NEG_INFINITY, reel: Reel::default() }
    }

    /// Okna do pokazania (`open`). Okno widoku ma mieć rozmiar pasa.
    pub fn set(&mut self, data: Data, cx: &mut Cx) {
        if data.fresh {
            self.leave(cx);
        }
        let same = self.shown && data.target == self.data.target;
        let beside = data.beside();
        self.fits = fit(&data.windows, if beside { data.height } else { data.width } - 2.0 * SIDE, beside);
        let count = data.windows.len() as f32;
        let gaps = 2.0 * (count - 1.0).max(0.0) + 2.0 * RIM;
        let size = match &self.fits {
            Some(fits) if beside => Size { w: fits.first().map_or(0.0, |fit| fit.width + 20.0) + 2.0 * RIM, h: fits.iter().map(|fit| fit.stage + 50.0).sum::<f32>() + gaps },
            Some(fits) => Size { w: fits.iter().map(|fit| fit.width + 20.0).sum::<f32>() + gaps, h: fits.first().map_or(0.0, |fit| fit.stage + 50.0) + 2.0 * RIM },
            None => Size { w: LIST.0, h: (count * (HEAD + 10.0) + gaps).min(LIST.1) },
        };
        let within = |center: f32, size: f32, room: f32| (center - size / 2.0).max(SIDE).min(room - SIDE - size).round();
        let left = match data.side {
            Edge::Left => SIDE,
            Edge::Right => data.width - SIDE - size.w,
            _ => within(data.center, size.w, data.width),
        };
        let top = if beside {
            within(data.middle, size.h, data.height)
        } else if data.below {
            SIDE
        } else {
            data.height - SIDE - size.h
        };
        self.panel = rect(left, top, size.w, size.h);
        let now = if beside { top + size.h / 2.0 } else { left + size.w / 2.0 };
        self.shift = match self.middle {
            _ if same => (0.0, 0.0),
            // Od strony paska albo doku.
            None => match data.side {
                Edge::Left => (-RISE, 0.0),
                Edge::Right => (RISE, 0.0),
                _ => (0.0, if data.below { -RISE } else { RISE }),
            },
            Some(was) if beside => (0.0, was - now),
            Some(was) => (was - now, 0.0),
        };
        if self.shift != (0.0, 0.0) {
            self.since = cx.now;
        }
        if !same {
            self.reel.top();
        }
        (self.middle, self.shown, self.data) = (Some(now), true, data);
        (self.tell)(Act::Place(Placement { seq: self.data.seq, frame: self.panel, shift: self.shift, thumbs: self.thumbs() }));
        cx.redraw();
    }

    /// Panel gaśnie na swoim miejscu (`leave`), a następny pojawi się od nowa.
    pub fn leave(&mut self, cx: &mut Cx) {
        (self.shown, self.live, self.middle) = (false, false, None);
        cx.redraw();
    }

    fn thumbs(&self) -> Vec<Thumb> {
        let Some(fits) = &self.fits else { return Vec::new() };
        let mut at = pt(self.panel.x + RIM, self.panel.y + RIM);
        let mut thumbs = Vec::new();
        for (card, fit) in self.data.windows.iter().zip(fits) {
            if card.width > 0.0 && card.height > 0.0 {
                // Przeglądarka stawia element na całych pikselach.
                let aside = (((fit.width - fit.shot.w) / 2.0).round(), ((fit.stage - fit.shot.h) / 2.0).round());
                thumbs.push(Thumb { id: card.id, area: rect(at.x + 10.0 + aside.0, at.y + 8.0 + HEAD + 6.0 + aside.1, fit.shot.w, fit.shot.h) });
            }
            if self.data.beside() { at.y += fit.stage + 52.0 } else { at.x += fit.width + 22.0 }
        }
        thumbs
    }

    /// Ikona programu, a dopóki jej nie ma, pierwsza litera jego nazwy.
    fn image(&self, cx: &mut Cx, id: Id, side: f32) -> Node<Msg> {
        let found = album::find(&Page::Icon(self.data.target.clone()));
        if let Found::Here(image) = found {
            return picture(image, side, side);
        }
        let age = cx.age(id);
        if found == Found::Soon && age < 250.0 {
            cx.later(250.0 - age);
            return blank().size(side, side);
        }
        let letter: String = self.data.name.trim().chars().take(1).flat_map(char::to_uppercase).collect();
        stack([text(letter).font(13.0, 600)]).size(side, side).round(side * 0.25).fill(theme::now().raised)
    }

    fn card(&self, cx: &mut Cx, at: usize) -> Node<Msg> {
        let theme = theme::now();
        let card = &self.data.windows[at];
        let id = Id::from("card").of(self.data.target.as_str()).of(card.id as usize);
        let hovered = cx.hovered(id) && self.live;
        let near = cx.on(id.of("near"), hovered, over(120.0, PLAIN));
        let name = text(&*card.title).font(13.0, if card.active { 600 } else { 400 }).ink(if card.active { theme.text } else { theme.muted }).flex();
        let mut header = row([self.image(cx, id.of("small"), 16.0), name]).gap(8.0).h(HEAD);
        if hovered {
            let cross = id.of("cross");
            let over_it = cx.hovered(cross);
            let red = cx.on(cross.of("near"), over_it, over(120.0, PLAIN));
            let name = pick("Zamknij okno", "Close window");
            let sign = icon(r#"<svg viewBox="0 0 12 12"><path d="m2 2 8 8m0-8-8 8"/></svg>"#, 12.0).stroke(1.6).ink(if over_it { theme.on_accent } else { theme.text });
            header = header.kid(stack([sign]).id(cross).size(26.0, 26.0).margin(Edges { r: -4.0, ..Edges::default() }).round(theme.small).fill(theme.danger.fade(red)).click(Msg::Shut(card.id)).role(Role::Button, name));
        }
        let node = match self.fits.as_ref().map(|fits| fits[at]) {
            Some(fit) => {
                let empty = card.width <= 0.0 || card.height <= 0.0;
                // Obraz okna zakrywa ikonę; widać ją tylko wtedy, gdy go nie ma.
                let shot = stack([self.image(cx, id.of("large"), 48.0)]).size(fit.shot.w, fit.shot.h);
                let shot = if empty { shot.round(10.0).fill(theme.raised) } else { shot.kid(shade().over()) };
                column([header.margin(Edges { b: 6.0, ..Edges::default() }), stack([shot]).h(fit.stage)]).w(fit.width + 20.0).pad(Edges::css(8.0, 10.0, 10.0, 10.0)).round(16.0)
            }
            None => column([header]).pad(Edges::sides(5.0, 10.0)).round(12.0),
        };
        node.id(id).fill(theme.raised.fade(near)).click(Msg::Pick(card.id)).middle(Msg::Shut(card.id)).role(Role::Button, &*card.title)
    }
}

/// Cień miniatury, ale tylko wokół niej: pod nią zostaje czyste szkło, dopóki system nie położy obrazu.
fn shade() -> Node<Msg> {
    draw(0.0, 0.0, |r, _| {
        let far = r.grow(24.0);
        let sides = [rect(far.x, far.y, far.w, r.y - far.y), rect(far.x, r.bottom(), far.w, far.bottom() - r.bottom()), rect(far.x, r.y, r.x - far.x, r.h), rect(r.right(), r.y, far.right() - r.right(), r.h)];
        sides.into_iter().flat_map(|side| [Cmd::Push { mat: Mat::ID, clip: Some((side, 0.0)), opacity: 1.0, mask: None }, Cmd::Shadow { rect: r.shift(0.0, 3.0), round: 0.0, blur: 12.0, color: black(0.28) }, Cmd::Pop]).collect()
    }).w(Len::Auto).h(Len::Auto)
}

impl View for Preview {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        let shown = cx.on("shown", self.shown, over(MOTION, OUT));
        if self.data.windows.is_empty() || shown <= 0.0 && !self.shown {
            return blank().full();
        }
        let cards: Vec<_> = (0..self.data.windows.len()).map(|at| self.card(cx, at)).collect();
        let inside = if self.fits.is_none() {
            // Lista przewija się razem z marginesem, jak na stronie.
            let list = column(cards).gap(2.0).pad(Edges::all(RIM - 1.0));
            column([self.reel.node(cx, "list".into(), list, Msg::Roll)]).round(theme.large - 1.0).clip()
        } else {
            (if self.data.beside() { column(cards) } else { row(cards).align(Side::Start) }).gap(2.0).pad(Edges::all(RIM - 1.0))
        };
        let t = ((cx.now - self.since) as f32 / MOTION).clamp(0.0, 1.0);
        let left = if cx.still { 0.0 } else { 1.0 - SLIDE.at(t) };
        if t < 1.0 && !cx.still {
            cx.soon();
        }
        let rim = Place { l: Some(1.0), t: Some(1.0), r: Some(1.0), b: Some(1.0) };
        let panel = blank::<Msg>().id("panel").size(self.panel.w, self.panel.h).glass(theme.tint, theme.solid).edge(1.0, theme.edge).round(theme.large)
            .kid(theme::light(theme.large - 1.0, &theme, theme::look().mac_windows()).place(rim)).kid(inside.place(rim));
        blank().full().kid(panel.at(self.panel.x, self.panel.y).solid().opacity(shown.max(0.01)).mat(Mat::shift(self.shift.0 * left, self.shift.1 * left)).layer())
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Pick(id) => (self.tell)(Act::Pick(id)),
            Msg::Shut(id) => (self.tell)(Act::Shut(id)),
            Msg::Roll(roll) => self.reel.update(cx, "list".into(), roll),
        }
    }

    fn moved(&mut self, at: Option<Point>, _cx: &mut Cx) -> bool {
        at.is_some() && !std::mem::replace(&mut self.live, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::{Button, Pointer, Stage}};
    use serde_json::json;
    use std::{cell::RefCell, rc::Rc};

    struct Rig {
        stage: Stage<Preview>,
        acts: Rc<RefCell<Vec<Act>>>,
        now: f64,
    }

    impl Rig {
        fn new(w: f32, h: f32) -> Self {
            let acts = Rc::new(RefCell::new(Vec::new()));
            let told = acts.clone();
            Rig { stage: Stage::new(Preview::new(Rc::new(move |act| told.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w, h }, 1.0)), acts, now: 0.0 }
        }
        fn wait(&mut self, ms: f64) {
            let end = self.now + ms;
            while self.now < end {
                self.stage.frame(self.now);
                self.now += 10.0;
            }
            self.stage.frame(self.now);
        }
        fn show(&mut self, data: serde_json::Value) -> Placement {
            self.stage.cx.motion.now = self.now;
            self.stage.view.set(serde_json::from_value(data).unwrap(), &mut self.stage.cx);
            let Some(Act::Place(placed)) = self.acts.borrow_mut().pop() else { panic!() };
            placed
        }
    }

    fn windows(count: usize, first: f32) -> serde_json::Value {
        (0..count).map(|id| json!({ "id": id + 1, "title": format!("Okno {}", id + 1), "active": id == 0, "width": 1600, "height": if id == 0 { first } else { 900.0 } })).collect()
    }
    fn near(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|by| by.abs() < 0.51)
    }

    #[test]
    fn previews_stand_by_the_bar_and_come_from_it() {
        for (below, top) in [(false, 952.0), (true, 32.0)] {
            let mut rig = Rig::new(1200.0, 440.0);
            let placed = rig.show(json!({ "seq": 1, "fresh": true, "target": "a", "name": "Notatnik", "windows": windows(2, 900.0), "center": 600, "left": 0, "top": top, "width": 1200, "height": 440, "below": below }));
            assert_eq!((placed.seq, placed.shift), (1, (0.0, if below { -8.0 } else { 8.0 })));
            assert_eq!(placed.frame, rect(332.0, if below { 8.0 } else { 233.0 }, 536.0, 199.0));
            rig.wait(300.0);
            assert_eq!(rig.stage.due(), None, "panel stoi");
            // To, o co prosimy program, jest naprawdę tam, gdzie karty.
            let card = rig.stage.cx.place(Id::from("card").of("a").of(1usize)).unwrap();
            assert_eq!(placed.thumbs[0].area, rect(card.x + 10.0, card.y + 40.0, 240.0, 135.0));
            assert_eq!(rig.stage.cx.place("panel"), Some(placed.frame));
        }
    }

    #[test]
    fn previews_stand_beside_a_dock_at_the_side_and_stay_on_the_screen() {
        for (side, left, inward) in [("left", 98.0, 1.0), ("right", 1450.0, -1.0)] {
            let mut rig = Rig::new(372.0, 1048.0);
            let mut show = |middle: f32, count, seq: u32| {
                let placed = rig.show(json!({ "seq": seq, "fresh": seq == 1, "target": format!("a{seq}"), "name": "Notatnik", "windows": windows(count, 1500.0), "center": 53, "left": left, "top": 32, "width": 372, "height": 1048, "below": false, "side": side, "middle": middle }));
                rig.wait(250.0);
                let cards: Vec<Rect> = rig.stage.roles().filter(|(_, role, ..)| *role == Role::Button).map(|role| role.4).collect();
                (placed, cards)
            };
            let gap = |r: Rect| if side == "left" { r.x } else { 372.0 - r.right() };
            let (two, cards) = show(500.0, 2, 1);
            assert!(gap(two.frame) == 8.0 && (two.frame.center().y - 500.0).abs() <= 1.0 && cards[1].y >= cards[0].bottom() && cards[0].w == cards[1].w && two.thumbs.len() == 2);
            assert_eq!(two.shift, (-8.0 * inward, 0.0));
            let (low, _) = show(1000.0, 3, 2);
            assert!(low.frame.bottom() <= 1040.0 && low.shift.0 == 0.0 && low.shift.1 < 0.0, "{low:?}");
            let (lots, cards) = show(20.0, 12, 3);
            assert!(lots.frame == rect(if side == "left" { 8.0 } else { 24.0 }, 8.0, 340.0, 380.0) && lots.thumbs.is_empty() && cards.len() >= 10, "za dużo okien to lista: {lots:?}");
        }
    }

    #[test]
    fn the_same_program_does_not_slide_and_another_comes_from_its_place() {
        let mut rig = Rig::new(1200.0, 440.0);
        let data = |target: &str, center: f32, count| json!({ "seq": 1, "fresh": false, "target": target, "name": "N", "windows": windows(count, 900.0), "center": center, "width": 1200, "height": 440 });
        assert_eq!(rig.show(data("a", 600.0, 2)).shift, (0.0, 8.0));
        rig.wait(200.0);
        assert_eq!(rig.show(data("a", 600.0, 1)).shift, (0.0, 0.0));
        let next = rig.show(data("b", 300.0, 1));
        assert_eq!(next.shift.1, 0.0);
        assert!((next.shift.0 - 300.0).abs() <= 1.0);
        rig.wait(10.0);
        assert!(rig.stage.cx.place("panel").unwrap().x > next.frame.x + 50.0, "jest w drodze");
        rig.wait(200.0);
        assert!(near(rig.stage.cx.place("panel").unwrap(), next.frame));
        rig.stage.view.leave(&mut rig.stage.cx);
        rig.wait(200.0);
        assert!(rig.stage.cx.place("panel").is_none() && rig.stage.due().is_none());
        assert_eq!(rig.show(data("b", 300.0, 1)).shift, (0.0, 8.0));
    }

    #[test]
    fn a_click_picks_a_window_and_the_cross_or_the_wheel_closes_it() {
        let mut rig = Rig::new(1200.0, 440.0);
        rig.show(json!({ "seq": 1, "target": "a", "name": "N", "windows": windows(2, 900.0), "center": 600, "width": 1200, "height": 440 }));
        rig.wait(200.0);
        let cross = || pick("Zamknij okno", "Close window");
        let place = |rig: &Rig, name: &str| rig.stage.roles().find(|role| role.2 == name).map(|role| role.4.center());
        assert!(place(&rig, cross()).is_none());
        let card = place(&rig, "Okno 2").unwrap();
        rig.stage.pointer(Pointer::Move(card), rig.now);
        rig.wait(200.0);
        rig.stage.frame(rig.now);
        let at = place(&rig, cross()).expect("krzyżyk jest nad kartą pod wskaźnikiem");
        for (button, at) in [(Button::Left, card), (Button::Middle, card), (Button::Left, at)] {
            rig.stage.pointer(Pointer::Down(button, at), rig.now);
            rig.stage.pointer(Pointer::Up(button, at), rig.now);
        }
        assert_eq!(*rig.acts.borrow(), [Act::Pick(2), Act::Shut(2), Act::Shut(2)]);
        rig.wait(300.0);
        assert_eq!(rig.stage.due(), None);
    }

    #[test]
    fn a_window_without_a_picture_keeps_its_place_but_asks_for_nothing() {
        let mut rig = Rig::new(1200.0, 440.0);
        let placed = rig.show(json!({ "seq": 1, "target": "a", "name": "N", "windows": [{ "id": 1, "title": "A", "width": 0, "height": 0 }, { "id": 2, "title": "B", "width": 100, "height": 40 }], "center": 600, "width": 1200, "height": 440 }));
        assert_eq!((placed.thumbs.len(), placed.thumbs[0].id, placed.thumbs[0].area.w, placed.thumbs[0].area.h), (1, 2, 100.0, 40.0), "małe okno zostaje małe");
    }
}
