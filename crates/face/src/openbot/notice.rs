//! Karteczki przy pasku: agent odpowiedział, czeka na człowieka albo skończył pracę. Znikają same, chyba że ktoś trzyma na nich kursor.
//! Okno jest stałe i większe od nich (`src/openbot/notice.rs`): stoją przy tej jego krawędzi, przy której jest pasek, a reszta
//! przepuszcza kliknięcia.

use super::{
    life::{Crew, Who},
    words, Status,
};
use crate::{
    look::Edge,
    theme::{self, Theme},
    Tell,
};
use ::words::pick;
use canvas::{
    color::black,
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat, Rect, Size},
    layout::measure,
    node::*,
    stage::{Cx, View},
};
use serde::Deserialize;

/// Miejsce wokół karteczek na ich cień.
pub const ROOM: Size = Size { w: 8.0, h: 10.0 };
/// Szerokość karteczki przy pasku i pod pigułką, gdzie da się od razu odpisać.
pub const WIDTH: f32 = 340.0;
pub const WIDE: f32 = 470.0;
const LEAVE: f64 = 160.0;
/// Tyle zostają, gdy kursor z nich zejdzie.
const AFTER: f64 = 3000.0;
const GAP: f32 = 8.0;
const BOX: &str = "karteczki";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Answer,
    NeedsPerson,
    Failed,
    Finished,
}

/// Jedna karteczka ze zdarzenia `openbot-notes`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Note {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub kind: Kind,
    #[serde(default)]
    pub text: Option<String>,
    pub number: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// `openbot_show`: rozmowa z agentem w miejscu klikniętej karteczki, w pikselach okna.
    Open { agent: String, area: Rect },
    /// `openbot_note_gone`: karteczka ma zniknąć: minął jej czas albo zamknął ją człowiek. Schodzi z ekranu dopiero z następną listą.
    Gone(u32),
    /// Zeszła ostatnia karteczka i okno można schować.
    Empty,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Open(u32),
    Shut(u32),
}

struct Card {
    note: Note,
    /// Kiedy zniknie sama. `None`: nikt jeszcze nie odlicza albo leży na niej kursor.
    until: Option<f64>,
    asked: bool,
    /// Od kiedy schodzi z ekranu.
    left: Option<f64>,
    leaves: bool,
}

/// `tell` dostaje prośby w trakcie klatki, więc nie może wtedy ruszać tego okna: ma je odłożyć na potem.
pub struct Notice {
    tell: Tell<Act>,
    cards: Vec<Card>,
    crew: Crew,
    over: bool,
    empty: bool,
}

impl Kind {
    fn stay(self) -> f64 {
        match self {
            Kind::Answer | Kind::Failed => 10_000.0,
            Kind::NeedsPerson => 20_000.0,
            Kind::Finished => 6000.0,
        }
    }
}

impl Note {
    fn words(&self) -> String {
        match self.kind {
            Kind::Answer => self.text.clone().unwrap_or_else(|| pick("Gotowe", "Done").into()),
            Kind::NeedsPerson => pick("Czeka na Ciebie w OpenBocie", "Needs you in OpenBot").into(),
            Kind::Failed => pick("Zadanie nie zostało skończone", "The task was not finished").into(),
            Kind::Finished => pick("Praca skończona", "Finished working").into(),
        }
    }
    /// Kto odpowiedział albo skończył, ten się cieszy. Kropki tu nie ma, bo wszystko mówi zdanie obok.
    fn who(&self) -> Who<'_> {
        let status = match self.kind {
            Kind::NeedsPerson => Some(Status::NeedsPerson),
            Kind::Failed => None,
            _ => Some(Status::Finished),
        };
        Who { id: &self.id, status, dot: false, hop: 0.0 }
    }
}

impl Notice {
    pub fn new(tell: Tell<Act>) -> Self {
        Notice { tell, cards: Vec::new(), crew: Crew::default(), over: false, empty: true }
    }

    /// Lista z programu.
    pub fn set(&mut self, notes: Vec<Note>) {
        for card in &mut self.cards {
            card.leaves |= !notes.iter().any(|note| note.number == card.note.number);
        }
        for note in notes {
            if !self.cards.iter().any(|card| card.note.number == note.number) {
                self.cards.push(Card { note, until: None, asked: false, left: None, leaves: false });
                self.empty = false;
            }
        }
    }

    /// Odlicza czas karteczek i usuwa te, które już zeszły.
    fn count(&mut self, cx: &mut Cx) {
        let now = cx.now;
        let over = cx.hovered(BOX) && !self.cards.is_empty();
        let changed = std::mem::replace(&mut self.over, over) != over;
        self.cards.retain(|card| card.left.is_none_or(|left| now - left < LEAVE));
        for card in &mut self.cards {
            if card.leaves {
                let left = *card.left.get_or_insert(now);
                cx.later(left + LEAVE - now);
                continue;
            }
            if over {
                card.until = None;
                continue;
            }
            let until = *card.until.get_or_insert(now + if changed { AFTER } else { card.note.kind.stay() });
            if until > now {
                cx.later(until - now);
            } else if !std::mem::replace(&mut card.asked, true) {
                (self.tell)(Act::Gone(card.note.number));
            }
        }
    }
}

fn stacked(cards: &[f32]) -> f32 {
    (cards.iter().sum::<f32>() + GAP * (cards.len() - 1) as f32).ceil()
}

/// `over`: kursor nad krzyżykiem i nad polem odpowiedzi.
fn card_of(note: &Note, face: Node<Msg>, theme: &Theme, [shut_over, reply_over]: [bool; 2]) -> Node<Msg> {
    let island = theme::look().style.bar.island;
    let number = note.number;
    let (side, round, pad) = if island { (40.0, 24.0, Edges::css(14.0, 44.0, 14.0, 16.0)) } else { (32.0, 20.0, Edges::css(12.0, 40.0, 12.0, 13.0)) };
    let name = words::named(note.name.as_deref());
    let said = note.words();
    let words = column([
        text(name.clone()).font(13.5, 600),
        text(said).lines(3).line(18.2).ink(if note.kind == Kind::NeedsPerson { theme.accent } else { theme.muted }),
    ]).flex();
    let open = row([face.size(side, side), words]).align(Side::Start).gap(11.0).pad(pad).id(("otwórz", number as usize)).click(Msg::Open(number)).role(Role::Button, name);
    let close = pick("Zamknij", "Close");
    let shut = stack([icon(r#"<svg viewBox="0 0 14 14"><path d="m3 3 8 8M11 3l-8 8"/></svg>"#, 14.0).stroke(1.7)]).size(26.0, 26.0).round(13.0).place(Place { t: Some(8.0), r: Some(8.0), ..Place::default() })
        .ink(if shut_over { theme.text } else { theme.muted }).when(shut_over, |shut| shut.fill(theme.raised)).id(("zamknij", number as usize)).click(Msg::Shut(number)).tip(close).role(Role::Button, close);
    let rim = |by: f32, round: f32| blank().place(Place { l: Some(-by), t: Some(-by), r: Some(-by), b: Some(-by) }).round(round + by);
    // Widać to tylko pod pigułką; rozmowa otwiera się z kursorem w polu wiadomości.
    let reply = (island && note.kind == Kind::Answer).then(|| {
        let words = pick("Odpisz…", "Reply…");
        row([text(words)]).h(38.0).pad(Edges::sides(0.0, 16.0)).margin(Edges::css(0.0, 12.0, 12.0, 12.0)).round(19.0).fill(theme.raised).ink(if reply_over { theme.text } else { theme.muted })
            .when(reply_over, |reply| reply.kid(rim(1.5, 19.0).edge(1.5, theme.focus))).id(("odpisz", number as usize)).click(Msg::Open(number)).cursor(Cursor::Text).role(Role::Button, words)
    });
    column([open]).kids(reply).kid(shut).round(round).fill(theme.island).ink(theme.text).shadow(0.0, 3.0, 8.0, black(0.32)).kid(rim(1.0, round).edge(1.0, theme.edge))
}

impl View for Notice {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        self.count(cx);
        self.crew.begin(cx, self.over);
        let (theme, look) = (theme::now(), theme::look());
        let (bar, width) = (&look.style.bar, cx.size.w - 2.0 * ROOM.w);
        let (mut cards, mut heights) = (Vec::new(), Vec::new());
        for card in &self.cards {
            let number = card.note.number as usize;
            let face = self.crew.face(cx, ("twarz", number), &card.note.who(), if bar.island { 40.0 } else { 32.0 }, true);
            let node = card_of(&card.note, face, &theme, ["zamknij", "odpisz"].map(|part| cx.hovered((part, number))));
            let high = measure(&node, Some(width), cx.words()).h;
            let gone = cx.on(("schodzi", number), card.leaves, over(150.0, PLAIN));
            let come = cx.enter(("wchodzi", number), 0.0, 1.0, over(if bar.island { 420.0 } else { 300.0 }, EASE));
            let node = if bar.island {
                // Wysuwa się spod pigułki.
                let (x, y) = (0.62 + 0.38 * come - 0.08 * gone, 0.5 + 0.5 * come - 0.08 * gone);
                node.pivot(0.5, -30.0 / high).mat(Mat::scale(x, y)).mat(Mat::shift(0.0, -46.0 * (1.0 - come) - 20.0 * gone))
            } else {
                node.mat(Mat::shift(30.0 * (1.0 - come) + 18.0 * gone, 0.0))
            };
            heights.push(high);
            cards.push(node.layer().id(("karteczka", number)).opacity(come * (1.0 - gone)));
        }
        if cards.is_empty() && !std::mem::replace(&mut self.empty, true) {
            (self.tell)(Act::Empty);
        }
        let top = bar.edge == Edge::Top;
        let high = if heights.is_empty() { 0.0 } else { stacked(&heights) + 2.0 * ROOM.h };
        cx.reach = Some(Rect { x: 0.0, y: if top { 0.0 } else { cx.size.h - high }, w: cx.size.w, h: high });
        // Najnowsza stoi najbliżej paska.
        if top {
            cards.reverse();
        }
        let list = (!cards.is_empty()).then(|| column(cards).gap(GAP).id(BOX).solid().follow());
        column(list).pack(if top { Pack::Start } else { Pack::End }).pad(Edges::sides(ROOM.h, ROOM.w)).full()
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Shut(number) => (self.tell)(Act::Gone(number)),
            Msg::Open(number) => {
                let Some(card) = self.cards.iter().find(|card| card.note.number == number) else { return };
                if let Some(area) = cx.place(("karteczka", number as usize)) {
                    (self.tell)(Act::Open { agent: card.note.id.clone(), area });
                }
                (self.tell)(Act::Gone(number));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Point, gfx::Gfx, stage::{Button, Pointer, Stage}};
    use std::{cell::RefCell, rc::Rc};

    type Told = Rc<RefCell<Vec<Act>>>;

    fn note(number: u32, kind: Kind, text: Option<&str>) -> Note {
        Note { id: format!("id-{number}"), name: Some(format!("Agent {number}")), kind, text: text.map(Into::into), number }
    }
    fn stage(notes: Vec<Note>) -> (Stage<Notice>, Told) {
        let told = Told::default();
        let hear = told.clone();
        let mut view = Notice::new(Rc::new(move |act| hear.borrow_mut().push(act)));
        view.set(notes);
        let mut s = Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: WIDTH + 2.0 * ROOM.w, h: 520.0 }, 1.0));
        s.frame(0.0);
        (s, told)
    }
    fn run(s: &mut Stage<Notice>, from: f64, to: f64) {
        let mut now = from;
        while now < to {
            s.frame(now);
            now = s.due().map_or(to, |due| due.max(now + 1.0));
        }
        s.frame(to);
    }

    #[test]
    fn a_note_takes_as_much_as_it_says_and_stands_by_the_bar() {
        let (mut s, told) = stage(vec![note(1, Kind::Finished, None), note(2, Kind::Answer, Some(&"Długa odpowiedź. ".repeat(30)))]);
        let (one, two) = (24.0 + 18.225 + 18.2, 24.0 + 18.225 + 3.0 * 18.2);
        let tall = f32::ceil(one + two + GAP) + 20.0;
        assert_eq!(s.cx.reach, Some(Rect { x: 0.0, y: 520.0 - tall, w: 356.0, h: tall }), "reszta okna przepuszcza kliknięcia");
        assert!(told.borrow().is_empty());
        s.frame(400.0);
        let place = |number: usize| s.cx.place(("karteczka", number)).unwrap();
        assert!((place(2).bottom() - 510.0).abs() < 1.0 && place(1).bottom() < place(2).y, "najnowsza przy pasku");
    }

    #[test]
    fn a_note_leaves_by_itself_unless_the_pointer_holds_it() {
        let (mut s, told) = stage(vec![note(1, Kind::Finished, None), note(2, Kind::NeedsPerson, None)]);
        run(&mut s, 0.0, 5900.0);
        assert!(told.borrow().is_empty());
        run(&mut s, 5900.0, 6100.0);
        assert_eq!(told.borrow().last(), Some(&Act::Gone(1)));
        s.view.set(vec![note(2, Kind::NeedsPerson, None)]);
        s.frame(6200.0);
        s.frame(6280.0);
        assert!(s.root.kids[0].opacity < 0.5 && s.root.kids[0].mat.x > 8.0 + 9.0, "{:?}", s.root.kids[0].mat);
        run(&mut s, 6280.0, 6400.0);
        assert!(s.cx.reach.unwrap().h < 90.0);
        s.pointer(Pointer::Move(Point { x: 100.0, y: 490.0 }), 6500.0);
        run(&mut s, 6500.0, 60_000.0);
        assert!(!told.borrow().contains(&Act::Gone(2)), "kursor ją trzyma");
        s.pointer(Pointer::Leave, 60_000.0);
        run(&mut s, 60_000.0, 62_900.0);
        assert!(!told.borrow().contains(&Act::Gone(2)));
        run(&mut s, 62_900.0, 63_100.0);
        assert_eq!(told.borrow().last(), Some(&Act::Gone(2)));
        s.view.set(Vec::new());
        run(&mut s, 63_100.0, 63_500.0);
        assert_eq!((told.borrow().last(), s.due()), (Some(&Act::Empty), None), "puste okno śpi");
    }

    #[test]
    fn a_click_opens_the_conversation_and_the_cross_only_closes() {
        let (mut s, told) = stage(vec![note(7, Kind::Answer, Some("Gotowe"))]);
        run(&mut s, 0.0, 400.0);
        told.borrow_mut().clear();
        let area = s.cx.place(("karteczka", 7usize)).unwrap();
        let mut click = |x: f32, y: f32| {
            s.pointer(Pointer::Down(Button::Left, Point { x, y }), 500.0);
            s.pointer(Pointer::Up(Button::Left, Point { x, y }), 510.0);
            told.borrow_mut().split_off(0)
        };
        assert_eq!(click(area.right() - 20.0, area.y + 20.0), [Act::Gone(7)]);
        assert_eq!(click(area.x + 100.0, area.y + 20.0), [Act::Open { agent: "id-7".into(), area }, Act::Gone(7)]);
    }

    #[test]
    fn reads_the_list_of_the_program() {
        let notes: Vec<Note> = serde_json::from_str(r#"[{ "id": "a", "name": null, "kind": "needsPerson", "text": null, "number": 3 }]"#).unwrap();
        assert_eq!((notes[0].kind, notes[0].words(), words::named(notes[0].name.as_deref())), (Kind::NeedsPerson, "Czeka na Ciebie w OpenBocie".into(), "Agent bez nazwy".into()));
    }
}
