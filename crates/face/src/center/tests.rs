use super::*;
use canvas::{
    geom::{pt, Size},
    gfx::Gfx,
    stage::{Mods, Pointer, Stage},
};
use std::{cell::RefCell, rc::Rc};

type Said = Rc<RefCell<Vec<Act>>>;

fn open(w: f32, h: f32) -> (Stage<Window>, Said) {
    let said = Said::default();
    let kept = said.clone();
    let window = Window::new(Rc::new(move |act| kept.borrow_mut().push(act)), || (1_767_000_000_000, 60));
    let mut stage = Stage::new(window, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w, h }, 1.0));
    stage.focus(true, 0.0);
    (stage, said)
}
fn awake(w: f32, h: f32) -> (Stage<Window>, Said) {
    let (mut stage, said) = open(w, h);
    stage.view.wake(&mut stage.cx);
    stage.frame(1.0);
    stage.frame(900.0);
    said.borrow_mut().clear();
    (stage, said)
}
fn chosen(stage: &Stage<Window>) -> Vec<String> {
    stage.roles().into_iter().filter(|(id, role, ..)| *role == Role::Item(true) && Chapter::ALL.iter().any(|one| Some(one.button()) == *id)).map(|(_, _, name, ..)| name.to_owned()).collect()
}

#[test]
fn a_click_in_the_menu_shows_a_section_and_leaves_a_note_of_it() {
    let (mut stage, said) = awake(1180.0, 800.0);
    assert_eq!(chosen(&stage), [Chapter::Look.name()]);
    let (mut now, shown) = (1000.0, Id::from("podgląd"));
    for chapter in Chapter::ALL.into_iter().skip(1) {
        said.borrow_mut().clear();
        assert!(stage.press(chapter.button(), now));
        stage.frame(now + 400.0);
        now += 1000.0;
        assert_eq!(chosen(&stage), [chapter.name()]);
        assert!(said.borrow().contains(&Act::Note(Note::Section(chapter as usize))), "{chapter:?}");
        assert_eq!(stage.cx.place(shown).is_some(), chapter.stage(), "{chapter:?}");
    }
    // Tapeta wraca dopiero z podglądem.
    assert!(said.borrow().contains(&Act::Ask(Ask::Backdrop)));
}

#[test]
fn a_window_that_opens_asks_for_everything_once_and_a_resting_one_for_nothing() {
    let (mut stage, said) = open(1180.0, 800.0);
    stage.frame(0.0);
    assert!(said.borrow().is_empty());
    stage.view.wake(&mut stage.cx);
    stage.view.wake(&mut stage.cx);
    for ask in [Ask::Parts, Ask::Backdrop, Ask::Weather, Ask::Gauges, Ask::Update, Ask::Music, Ask::News, Ask::Items, Ask::Groups, Ask::Trash, Ask::Left] {
        assert_eq!(said.borrow().iter().filter(|act| **act == Act::Ask(ask)).count(), 1, "{ask:?}");
    }
    assert!(said.borrow().contains(&Act::Styles(talk::Order::State)));
    stage.view.rest(&mut stage.cx);
    said.borrow_mut().clear();
    stage.focus(false, 10.0);
    stage.focus(true, 20.0);
    stage.view.section(3, &mut stage.cx);
    stage.frame(30.0);
    assert_eq!(*said.borrow(), [Act::Note(Note::Section(3))]);
    assert_eq!(stage.view.chapter(), Chapter::Connections);
}

#[test]
fn the_note_left_for_the_window_leads_to_its_section() {
    let left = |section, at: Option<&str>, news| Left { section, at: at.map(Into::into), news };
    for (note, chapter) in [(left(Some(4), None, false), Chapter::Fans), (left(None, None, true), Chapter::Program), (left(Some(1), Some("music"), true), Chapter::Widgets), (left(Some(99), Some("toString"), false), Chapter::Look)] {
        let (mut stage, said) = awake(1180.0, 800.0);
        stage.view.left(note.clone(), &mut stage.cx);
        assert_eq!(stage.view.chapter(), chapter, "{note:?}");
        assert_eq!(said.borrow().contains(&Act::Note(Note::Greeted)), note.news && note.at.is_none());
        assert_eq!(said.borrow().contains(&Act::Note(Note::Led)), note.at.as_deref() == Some("music"));
    }
    // Kolejna notatka nie wyrywa z działu, w którym ktoś już jest.
    let (mut stage, _) = awake(1180.0, 800.0);
    stage.view.left(left(Some(0), None, false), &mut stage.cx);
    stage.view.section(5, &mut stage.cx);
    stage.view.left(left(Some(1), None, false), &mut stage.cx);
    assert_eq!(stage.view.chapter(), Chapter::Assistant);
}

#[test]
fn a_refused_switch_goes_back_and_says_why() {
    let (mut stage, _) = awake(1180.0, 800.0);
    let act = Act::Set { part: Part::Music, on: false };
    stage.view.desk.flip(Part::Music, false);
    stage.view.answered(&act, Err("Nie teraz".into()));
    stage.frame(1000.0);
    assert!(stage.view.desk.on(Part::Music) && stage.place_of("Nie teraz").is_some());
    stage.view.answered(&act, Ok(()));
    stage.frame(1100.0);
    assert!(stage.place_of("Nie teraz").is_none());
}

#[test]
fn a_change_that_waits_goes_out_before_the_window_closes() {
    let (mut stage, said) = awake(1180.0, 800.0);
    stage.view.styles(Ok(style::State::default()), &mut stage.cx);
    for (at, close) in [true, false].into_iter().enumerate() {
        let mut next = stage.view.desk.style().clone();
        next.corners += 1.0;
        stage.view.desk.change(next, &mut stage.cx);
        if close {
            stage.view.leaving(&mut stage.cx);
        } else {
            stage.key(Key::Down(keys::ALT, Mods { alt: true, ..Mods::default() }), 1000.0 + at as f64);
        }
        assert!(matches!(said.borrow_mut().pop(), Some(Act::Styles(talk::Order::Change(_)))), "{close}");
        stage.view.styles(Err(String::new()), &mut stage.cx);
        stage.view.styles(Ok(style::State::default()), &mut stage.cx);
    }
}

#[test]
fn at_rest_nothing_is_drawn_until_the_next_minute() {
    for size in [(760.0, 520.0), (1180.0, 800.0), (2200.0, 1300.0)] {
        let (mut stage, _) = awake(size.0, size.1);
        stage.pointer(Pointer::Move(pt(3.0, size.1 - 3.0)), 1000.0);
        for at in 1..6 {
            stage.frame(1000.0 + 1000.0 * at as f64);
        }
        assert!(stage.due().is_none_or(|due| due > 10_000.0), "{size:?} {:?}", stage.due());
    }
}

/// Styl, podgląd, tablica i kolory.
mod look;
/// Dział Program.
mod program;

#[test]
fn escape_does_not_close_the_window_but_its_cross_does_after_saving() {
    let (mut stage, said) = awake(1180.0, 800.0);
    assert!(!stage.key(Key::Down(keys::ESCAPE, Mods::default()), 1000.0) && stage.cx.orders.is_empty());
    stage.view.styles(Ok(style::State::default()), &mut stage.cx);
    let mut next = stage.view.desk.style().clone();
    next.corners += 1.0;
    stage.view.desk.change(next, &mut stage.cx);
    said.borrow_mut().clear();
    stage.send(Msg::Frame(frame::Act::Close));
    assert!(matches!(said.borrow()[..], [Act::Styles(talk::Order::Change(_))]) && stage.cx.orders.iter().any(|order| *order == canvas::stage::Order::Close));
}

#[test]
fn the_keyboard_reaches_the_menu_and_opens_a_section() {
    let (mut stage, _) = awake(1180.0, 800.0);
    stage.cx.focus(Chapter::Fans.button());
    stage.frame(1000.0);
    stage.key(Key::Down(keys::ENTER, Mods::default()), 1010.0);
    assert_eq!(stage.view.chapter(), Chapter::Fans);
}
