use super::{
    super::{
        news::{News, Past},
        program::{Act as Ours, Busy, Edition},
    },
    *,
};

const RENEW: &str = "aktualizuj";

fn state() -> Edition {
    Edition { version: "0.1.0".into(), checked: true, ..Edition::default() }
}
fn news() -> News {
    News { version: "0.2.0".into(), when: "2026-12-25T10:00:00Z".into(), notes: "- Wentylatory z własną krzywą\n- <b>pogrubienie</b> zostaje tekstem".into(), older: Vec::new() }
}
fn waiting() -> Edition {
    Edition { available: Some(news()), ..state() }
}
/// Dział Program po odpowiedzi na wszystkie pytania.
fn program(first: Option<Edition>) -> (Stage<Window>, Said) {
    let (mut stage, said) = awake(1180.0, 800.0);
    stage.press(Chapter::Program.button(), 1000.0);
    stage.view.program.edition(first);
    stage.frame(2000.0);
    stage.frame(2500.0); // strona już weszła
    said.borrow_mut().clear();
    (stage, said)
}
fn sees(stage: &Stage<Window>, words: &str) -> bool {
    stage.place_of(words).is_some()
}
fn asked(said: &Said, act: Ours) -> usize {
    said.borrow().iter().filter(|one| **one == Act::Program(act.clone())).count()
}

#[test]
fn a_check_goes_once_and_shows_a_new_version_with_a_dot_in_the_menu() {
    let (mut stage, said) = program(Some(state()));
    let dot = Chapter::Program.button().of("nowa");
    assert!(sees(&stage, "Masz najnowszą wersję 0.1.0") && sees(&stage, "Sprawdź") && sees(&stage, "Co nowego"));
    assert!(stage.press(RENEW, 3000.0));
    stage.press(RENEW, 3050.0);
    stage.frame(3060.0);
    assert!(sees(&stage, "Sprawdzam…"));
    assert_eq!(asked(&said, Ours::Check), 1);
    stage.view.program.told(waiting());
    stage.view.answered(&Act::Program(Ours::Check), Ok(()));
    stage.view.program.edition(Some(waiting()));
    stage.frame(3400.0);
    stage.frame(3420.0);
    assert!(sees(&stage, "Czeka wersja 0.2.0") && sees(&stage, "Zaktualizuj") && stage.cx.place(dot).is_some());
}

#[test]
fn a_button_that_has_just_changed_does_not_install_and_a_double_click_installs_once() {
    let (mut stage, said) = program(Some(state()));
    stage.view.program.told(waiting());
    stage.frame(3000.0);
    stage.press(RENEW, 3030.0);
    stage.frame(3040.0);
    assert_eq!(asked(&said, Ours::Install), 0);
    stage.frame(3800.0);
    for at in [3810.0, 3830.0] {
        stage.press(RENEW, at);
        stage.frame(at + 5.0);
    }
    assert_eq!(asked(&said, Ours::Install), 1);
    for (busy, words) in [((3.01e6, 7e6), "Pobieram… 43%"), ((7e6, 7e6), "Uruchamiam nową wersję…")] {
        stage.view.program.told(Edition { busy: Some(Busy { done: busy.0, total: busy.1 }), ..waiting() });
        stage.frame(4000.0);
        assert!(sees(&stage, words) && stage.cx.place(RENEW).is_none(), "{words}");
    }
}

#[test]
fn trouble_is_said_until_the_next_try_and_a_failed_check_promises_nothing() {
    let (mut stage, _) = program(Some(state()));
    let trouble = "Brak połączenia z GitHubem. Spróbuj za chwilę.";
    stage.view.program.told(Edition { trouble: Some(trouble.into()), ..state() });
    stage.frame(3000.0);
    assert!(sees(&stage, "Masz wersję 0.1.0") && sees(&stage, trouble));
    stage.press(RENEW, 4000.0);
    stage.frame(4010.0);
    assert!(sees(&stage, "Sprawdzam…") && !sees(&stage, trouble));
}

#[test]
fn an_old_answer_does_not_undo_a_newer_state_and_without_one_there_is_no_row() {
    let (mut stage, _) = program(None);
    assert!(!sees(&stage, "Aktualizacja") && sees(&stage, "Zamknij Dockyard"));
    stage.focus(false, 3000.0);
    stage.focus(true, 3010.0);
    stage.view.program.told(waiting());
    stage.view.program.edition(Some(state()));
    stage.frame(3100.0);
    assert!(sees(&stage, "Czeka wersja 0.2.0"));
}

#[test]
fn what_is_new_is_asked_for_when_opened_and_shown_right_after_an_update() {
    let history = vec![Past { version: Some("0.1.0".into()), notes: "- Pasek i półka".into(), when: String::new() }];
    let (mut stage, said) = program(Some(waiting()));
    assert!(!said.borrow().contains(&Act::Ask(Ask::History)));
    stage.press("co nowego", 3000.0);
    stage.frame(3010.0);
    assert_eq!(said.borrow().iter().filter(|act| **act == Act::Ask(Ask::History)).count(), 1);
    stage.view.program.history(history.clone());
    stage.frame(3100.0);
    assert!(sees(&stage, "Wersja 0.2.0, 25 grudnia 2026") && sees(&stage, "<b>pogrubienie</b> zostaje tekstem") && sees(&stage, "Masz wersję 0.1.0"));

    let (mut stage, said) = awake(1180.0, 800.0);
    stage.view.left(Left { section: Some(1), at: None, news: true }, &mut stage.cx);
    stage.view.program.edition(Some(state()));
    stage.frame(1000.0);
    stage.view.program.history(history);
    stage.frame(1100.0);
    assert!(stage.view.chapter() == Chapter::Program && sees(&stage, "Pasek i półka") && said.borrow().contains(&Act::Note(Note::Greeted)));
}

#[test]
fn closing_dockyard_needs_a_second_click_after_reading_the_question() {
    let (mut stage, said) = program(Some(state()));
    let leave = "zamknij Dockyard";
    for at in [3000.0, 3200.0] {
        stage.press(leave, at);
        stage.frame(at + 10.0);
        assert!(sees(&stage, "Na pewno? Kliknij jeszcze raz") && asked(&said, Ours::Quit) == 0);
    }
    stage.press(leave, 3900.0);
    assert_eq!(asked(&said, Ours::Quit), 1);
}

#[test]
fn the_language_and_autostart_go_to_the_program_and_come_back_when_refused() {
    let (mut stage, said) = program(Some(state()));
    stage.view.program.language("pl");
    stage.frame(3000.0);
    assert!(sees(&stage, "Polski"));
    stage.cx.focus("lista języków");
    stage.press("lista języków", 3100.0);
    stage.frame(3110.0);
    stage.frame(3400.0);
    let english = stage.place_of("English").unwrap().center();
    stage.pointer(Pointer::Move(english), 3410.0);
    stage.frame(3420.0);
    stage.pointer(Pointer::Down(canvas::stage::Button::Left, english), 3430.0);
    stage.pointer(Pointer::Up(canvas::stage::Button::Left, english), 3440.0);
    stage.frame(3800.0);
    assert_eq!(asked(&said, Ours::Language("en".into())), 1);
    said.borrow_mut().clear();
    stage.view.answered(&Act::Program(Ours::Language("en".into())), Err("Nie udało się zapisać ustawień".into()));
    assert!(said.borrow().contains(&Act::Ask(Ask::Language)));

    said.borrow_mut().clear();
    stage.press(desk::tile(Part::Autostart).of("switch"), 4000.0);
    assert_eq!(*said.borrow(), [Act::Set { part: Part::Autostart, on: false }]);
}
