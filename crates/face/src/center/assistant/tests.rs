use super::{accounts::Login, mind::Options, voice::Engine, *};
use crate::{
    album,
    center::{follow::Secret, parts::Parts, trial::Trial, Ask as Common, Chapter, Left as Note, Note as Kept, Said as Told},
    cutout, theme,
};
use canvas::{
    gfx::Gfx,
    node::Role,
    stage::Mods,
};
use serde_json::{from_value, json, Value};

impl Trial {
    fn gets(&mut self, said: Said) -> Vec<Order> {
        self.said();
        self.hear(Told::Assistant(said));
        self.said()
    }
    fn part(&mut self, on: bool) -> Vec<Order> {
        self.said();
        self.stage.view.parts(Parts::read(&json!({ "assistant": on })));
        self.stage.cx.redraw();
        self.wait(300.0);
        self.said()
    }
    fn ctrl_v(&mut self) -> Vec<Order> {
        self.said();
        self.stage.key(Key::Down(b'V' as u16, Mods { ctrl: true, ..Mods::default() }), self.now);
        self.wait(100.0);
        self.said()
    }
    fn locked(&self, name: &str) -> bool {
        !self.stage.roles().any(|(id, _, said, ..)| id.is_some() && said == name)
    }
    fn on(&self, name: &str) -> bool {
        matches!(self.role(name), Some(Role::Item(true) | Role::Switch(true)))
    }
}

fn act(act: Act) -> Vec<Order> {
    vec![Order::Assistant(act)]
}
fn ask(what: Ask, turn: u32) -> Order {
    Order::Assistant(Act::Ask(what, turn))
}
fn trouble(words: &str) -> Order {
    Order::Assistant(Act::Note { trouble: Some(words.into()), failure: None })
}
fn failure(words: &str) -> Order {
    Order::Assistant(Act::Note { trouble: None, failure: Some(words.into()) })
}

fn accounts() -> Vec<accounts::Account> {
    from_value(json!([
        { "name": "", "email": "ktos@example.com", "organization": "Przykładowa firma", "plan": "max", "logged_in": true, "current": true },
        { "name": "2", "email": "drugie.konto@example.com", "organization": null, "plan": null, "logged_in": true, "current": false },
        { "name": "3", "email": null, "organization": null, "plan": null, "logged_in": false, "current": false },
    ])).unwrap()
}
fn options() -> Options {
    Options { model: "sonnet".into(), ask_first: true, trust_basic: true, allow_others: false }
}
fn links(code: bool, connected: bool) -> Vec<links::Link> {
    from_value(json!([{ "app": "code", "name": "Claude Code", "installed": code, "connected": connected, "detail": "" }, { "app": "desktop", "name": "Aplikacja Claude", "installed": true, "connected": false, "detail": "" }])).unwrap()
}
fn speech(change: impl FnOnce(&mut Value)) -> voice::Speech {
    let mut all = json!({
        "options": { "wake": true, "phrase": "Hej asystencie", "voice": "Microsoft Paulina", "rate": 1.5, "read": false, "engine": "openai", "live_voice": "marin" }, "installed": true,
        "package": { "name": "x", "source": "huggingface.co", "download": 487_000_000, "disk": 1_240_000_000 }, "voices": [{ "name": "Microsoft Paulina", "language": "pl-PL" }, { "name": "Microsoft David", "language": "en-US" }],
        "live": { "ready": true, "problem": null, "login": false, "voices": ["marin", "cedar"] }, "loading": null, "problem": null,
    });
    change(&mut all);
    from_value(all).unwrap()
}
fn programs(claude: Value) -> Vec<Program> {
    from_value(json!([claude])).unwrap()
}

/// Dział ze wszystkimi odpowiedziami; pierwsze pytania mają numer jeden.
fn open() -> Trial {
    let mut trial = Trial::open(Chapter::Assistant);
    trial.part(true);
    for said in [
        Said::Apps(1, Vec::new()), Said::Accounts(1, Ok(accounts())), Said::Login(1, Login::default()), Said::Options(1, Some(options())), Said::Links(1, Ok(links(true, true))), Said::Speech(1, Ok(speech(|_| {}))),
        Said::Programs(programs(json!({ "id": "claude", "there": true }))), Said::Left(Left::default()),
    ] {
        assert_eq!(trial.gets(said), []);
    }
    trial.wait(800.0);
    trial
}

/* ---- całość ---- */

#[test]
fn it_asks_only_when_the_assistant_is_on_and_then_rests() {
    let mut trial = Trial::open(Chapter::Assistant);
    assert!(trial.said().iter().all(|act| !matches!(act, Order::Assistant(_))), "jeszcze nie wiadomo, czy jest włączony");
    assert_eq!(trial.part(false), []);
    assert!(trial.reads("Po włączeniu wybierzesz") && !trial.reads("Ikona asystenta"));
    trial.rests();
}

#[test]
fn turning_it_on_brings_the_rest() {
    let mut trial = Trial::open(Chapter::Assistant);
    trial.part(false);
    let said = trial.press_switch();
    assert_eq!(said[0], Order::Set { part: Part::Assistant, on: true });
    for what in [Ask::Apps, Ask::Accounts, Ask::Login, Ask::Options, Ask::Links, Ask::Speech] {
        assert!(said.contains(&ask(what, 1)), "{what:?}");
    }
    assert!(said.contains(&ask(Ask::Left, 0)) && said.contains(&ask(Ask::Programs, 0)) && said.contains(&Order::Assistant(Act::Check)));
    assert!(trial.reads("Sprawdzam konta…") && trial.has("Zaloguj inne konto") && trial.locked("OpenAI przez Codexa"));
    open().rests();
}

impl Trial {
    /// Przełącznik samego asystenta; tak samo nazywa się też dział w menu.
    fn press_switch(&mut self) -> Vec<Order> {
        self.said();
        let id = self.stage.roles().find(|(_, role, said, ..)| matches!(role, Role::Switch(_)) && *said == "Asystent").and_then(|(id, ..)| id).unwrap();
        assert!(self.stage.press(id, self.now));
        self.wait(300.0);
        self.said()
    }
}

/* ---- znak ---- */

fn dot(color: [u8; 4]) -> Picture {
    Picture::new(64, 64, (0..64 * 64).flat_map(|i| if ((i % 64) as f32 - 31.5).hypot((i / 64) as f32 - 31.5) < 31.0 { color } else { [0; 4] }).collect())
}
fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * picture.w + x) * 4) as usize;
    picture.data[i..i + 4].try_into().unwrap()
}

#[test]
fn a_picture_lands_on_a_circle() {
    let gfx = Gfx::new().unwrap();
    let full = marks::rounded(&dot([40, 90, 200, 255]), &gfx).unwrap();
    assert_eq!((full.w, full.h, pixel(&full, 48, 48), pixel(&full, 48, 2)[3]), (96, 96, [40, 90, 200, 255], 255), "koło sięga brzegu");
    // Kwadrat zajmuje całe pole, więc koło wycina się z jego środka.
    let square = marks::rounded(&Picture::new(80, 40, [40, 90, 200, 255].repeat(80 * 40)), &gfx).unwrap();
    assert_eq!(pixel(&square, 2, 2), [40, 90, 200, 255]);
    let cross = |color: [u8; 4]| Picture::new(60, 60, (0..3600).flat_map(|i| if (25..35).contains(&(i % 60)) || (25..35).contains(&(i / 60)) { color } else { [0; 4] }).collect());
    let red = marks::rounded(&cross([40, 40, 220, 255]), &gfx).unwrap();
    assert_eq!((pixel(&red, 48, 48), pixel(&red, 20, 20)[3]), ([40, 40, 220, 255], 0), "kolorowy znak nie dostaje tła");
    let white = marks::rounded(&cross([255; 4]), &gfx).unwrap();
    assert_eq!((pixel(&white, 48, 48), pixel(&white, 20, 20)), ([255; 4], [0x2c, 0x28, 0x26, 255]));
    let black = marks::rounded(&cross([0, 0, 0, 255]), &gfx).unwrap();
    assert_eq!((pixel(&black, 48, 48), pixel(&black, 20, 20)), ([0, 0, 0, 255], [0xf4, 0xf3, 0xf3, 255]));
    assert_eq!(marks::rounded(&Picture::new(8, 8, vec![0; 256]), &gfx).unwrap_err(), "Ten obrazek jest pusty.");
}

/// Zmienia znak w stylu na czas testu; wątek i tak ma swój własny.
fn wear(mark: &str, picture: Value) {
    let look = crate::look::Look { agent: mark.into(), agent_picture: picture, ..(*theme::look()).clone() };
    theme::set(look, false);
}

#[test]
fn a_mark_is_chosen_and_a_missing_picture_is_buddy() {
    let mut trial = open();
    assert!(trial.on("Kumpel") && !trial.has("Obrazek") && !trial.has("Usuń obrazek"));
    assert_eq!(trial.press("Kotek"), act(Act::Sign(AgentMark::Kitty)));
    wear("own", json!({ "stamp": 7, "app": "" }));
    trial.wait(200.0);
    album::put(album::Key::Own("agent own 7".into()), None);
    trial.stage.cx.redraw();
    trial.wait(400.0);
    assert!(trial.on("Kumpel"));
    wear("own", json!({ "stamp": 8, "app": "" }));
    album::put(album::Key::Own("agent own 8".into()), Some(dot([9, 9, 200, 255])));
    trial.stage.cx.redraw();
    trial.wait(400.0);
    assert!(trial.on("Obrazek") && !trial.on("Kumpel"));
    assert_eq!(trial.press("Usuń obrazek"), act(Act::Own { image: None, source: None }));
    assert_eq!(trial.focus(), "Wybierz plik");
}

#[test]
fn a_program_gives_its_icon_and_can_leave_the_computer() {
    let mut trial = open();
    let icon = cutout::address(&dot([9, 9, 200, 255]));
    let apps: Vec<marks::App> = from_value(json!([{ "name": "Claude", "target": "claude", "icon": icon }, { "name": "Bez ikony", "target": "x", "icon": "" }])).unwrap();
    trial.gets(Said::Apps(1, apps));
    assert!(trial.reads("Z programów na tym komputerze") && !trial.has("Bez ikony"));
    let said = trial.press("Claude");
    assert!(matches!(&said[..], [Order::Assistant(Act::Own { image: Some(image), source: Some(source) })] if source == "claude" && image.starts_with("data:image/png;base64,")));
    assert_eq!(trial.answer(said[0].clone(), Err("Dysk jest pełny")), [trouble("Dysk jest pełny")]);
    assert!(trial.reads("Dysk jest pełny"));
    wear("app", json!({ "stamp": 9, "app": "claude" }));
    album::put(album::Key::Own("agent app 9".into()), Some(dot([9, 9, 200, 255])));
    trial.stage.cx.redraw();
    trial.wait(400.0);
    assert!(trial.on("Claude") && !trial.has("Z programu"));
    trial.gets(Said::Apps(1, Vec::new()));
    assert!(trial.on("Z programu") && !trial.has("Claude"));
}

#[test]
fn a_picture_comes_from_a_file_or_the_clipboard() {
    let mut trial = open();
    assert_eq!(trial.press("Wybierz plik"), act(Act::Pick));
    assert_eq!(trial.press("Wybierz plik"), [], "okno wyboru jest już otwarte");
    assert_eq!(trial.gets(Said::Picked(Ok(None))), []);
    assert_eq!(trial.press("Wybierz plik"), act(Act::Pick));
    let own = |said: Vec<Order>| matches!(said.last(), Some(Order::Assistant(Act::Own { image: Some(_), source: None })));
    assert_eq!(trial.gets(Said::Picked(marks::read(b"to nie obrazek").map(Some))).len(), 1);
    assert!(trial.reads("Nie udało się odczytać tego obrazka."));
    assert!(own(trial.gets(Said::Picked(marks::read(&dot([9, 9, 200, 255]).png()).map(Some)))) && !trial.reads("Nie udało się odczytać"));

    assert_eq!(trial.ctrl_v(), act(Act::Paste));
    assert_eq!(trial.gets(Said::Pasted(None)), [trouble("W schowku nie ma obrazka.")]);
    assert!(own(trial.gets(Said::Pasted(Some(dot([9, 9, 200, 255]))))));
    trial.stage.cx.focus("hasło asystenta");
    trial.wait(50.0);
    assert!(!trial.ctrl_v().contains(&Order::Assistant(Act::Paste)), "w polu wkleja się napis");
}

/* ---- konta ---- */

#[test]
fn accounts_say_whose_they_are_and_change() {
    let mut trial = open();
    for words in ["Max · Przykładowa firma · to samo co w Claude Code", "Console, płatne za użycie", "Konto 3", "Wylogowane", "Claude Code (ktos@example.com)"] {
        assert!(trial.reads(words), "{words}");
    }
    assert!(trial.on("ktos@example.com") && trial.locked("Konto 3"));
    assert_eq!(trial.press("ktos@example.com"), []);
    assert_eq!(trial.press("drugie.konto@example.com"), act(Act::Use("2".into())));
    assert!(trial.on("drugie.konto@example.com"));
    trial.gets(Said::Accounts(1, Ok(accounts())));
    assert!(trial.on("drugie.konto@example.com"), "spóźniona odpowiedź niczego nie cofa");
    let said = trial.answer(Order::Assistant(Act::Use("2".into())), Err("Claude Code nie działa"));
    let [Order::Assistant(Act::Ask(Ask::Accounts, turn)), last] = &said[..] else { panic!("{said:?}") };
    let turn = *turn;
    assert_eq!((last, trial.reads("Claude Code nie działa")), (&trouble("Claude Code nie działa"), true));
    trial.gets(Said::Accounts(turn, Ok(accounts())));
    assert!(trial.on("ktos@example.com"));
    assert_eq!(trial.press("Usuń konto 3"), [trouble(""), Order::Assistant(Act::Forget("3".into()))]);
    assert!(!trial.reads("Claude Code nie działa"));
}

#[test]
fn signing_in_goes_on_in_the_browser() {
    let mut trial = open();
    assert_eq!(trial.press("Konto Console (płatne za użycie)"), act(Act::Add { console: true }));
    assert!(trial.reads("Dokończ logowanie w przeglądarce") && !trial.has("Zaloguj inne konto") && trial.locked("Kopiuj link"));
    trial.gets(Said::Login(1, Login::default()));
    assert!(trial.has("Anuluj"), "odpowiedź sprzed kliknięcia");
    trial.gets(Said::Login(0, Login { on: true, link: Some(Secret("https://example.com/zmyslony".into())) }));
    trial.press("Kopiuj link");
    assert_eq!(trial.stage.cx.clip.read().as_deref(), Some("https://example.com/zmyslony"));
    assert!(trial.has("Skopiowano"));
    assert_eq!(trial.press("Anuluj"), act(Act::CancelLogin));
    assert_eq!(trial.gets(Said::Login(0, Login::default())), [], "zaraz i tak zapytamy");
    let said = trial.answer(Order::Assistant(Act::Add { console: true }), Err("Logowanie przerwano"));
    assert_eq!((said.len(), matches!(said[..], [Order::Assistant(Act::Ask(Ask::Login, _)), Order::Assistant(Act::Ask(Ask::Accounts, _)), _])), (3, true), "{said:?}");
    assert!(trial.has("Zaloguj inne konto") && trial.reads("Logowanie przerwano"));
    // Logowanie z poprzedniego okna.
    trial.gets(Said::Login(0, Login { on: true, link: None }));
    assert!(matches!(trial.gets(Said::Login(0, Login::default()))[..], [Order::Assistant(Act::Ask(Ask::Accounts, _))]));
    assert!(matches!(trial.gets(Said::Moved)[..], [Order::Assistant(Act::Ask(Ask::Accounts, _)), Order::Assistant(Act::Ask(Ask::Links, _))]));
}

/* ---- model, zgody, aplikacje ---- */

#[test]
fn the_model_and_consents_are_saved_as_a_whole() {
    let mut trial = open();
    assert!(trial.on("Zrównoważony") && trial.on("Tylko przy poważnych rzeczach"));
    let next = Options { model: "opus".into(), ..options() };
    assert_eq!(trial.press("Najmądrzejszy"), act(Act::Set(next.clone())));
    let never = Options { ask_first: false, trust_basic: false, ..next.clone() };
    assert_eq!(trial.press("Nigdy"), act(Act::Set(never.clone())));
    assert_eq!(trial.answer(Order::Assistant(Act::Set(next.clone())), Ok(())), [], "druga zmiana jeszcze w drodze");
    let said = trial.answer(Order::Assistant(Act::Set(never)), Err("Nie da się zapisać"));
    assert!(matches!(said[..], [Order::Assistant(Act::Ask(Ask::Options, _)), _]), "{said:?}");
    assert!(trial.on("Tylko przy poważnych rzeczach") && trial.on("Najmądrzejszy") && trial.reads("Nie da się zapisać"));
    let all = Options { trust_basic: false, ..next.clone() };
    assert_eq!(trial.press("Częściej").last(), Some(&Order::Assistant(Act::Set(all.clone()))));
    assert_eq!(trial.press("Pozwól innym aplikacjom Claude sterować komputerem"), act(Act::Set(Options { allow_others: true, ..all })));
}

#[test]
fn an_unknown_state_is_asked_for_again() {
    let mut trial = Trial::open(Chapter::Assistant);
    trial.part(true);
    trial.gets(Said::Options(1, None));
    assert_eq!(trial.press("Najszybszy"), [ask(Ask::Options, 2)]);
    assert!(trial.locked("Pozwól innym aplikacjom Claude sterować komputerem"));
    assert_eq!(trial.gets(Said::Accounts(1, Err("Nie ma Claude Code".into()))), [trouble("Nie ma Claude Code")]);
    assert_eq!(trial.gets(Said::Speech(1, Err("Nie ma głosu".into()))), [failure("Nie ma głosu")]);
    assert!(trial.reads("Nie ma Claude Code") && trial.reads("Nie ma głosu"));
}

#[test]
fn an_application_connects_once() {
    let mut trial = open();
    let on = Act::Connect { app: "desktop".into(), on: true };
    assert_eq!(trial.press("Połącz Aplikacja Claude"), act(on.clone()));
    assert!(trial.locked("Połącz Aplikacja Claude"));
    assert_eq!(trial.answer(Order::Assistant(on), Ok(())), [ask(Ask::Options, 2), ask(Ask::Links, 2)]);
    trial.gets(Said::Links(2, Ok(links(true, false))));
    assert!(trial.has("Połącz Claude Code"));
    let on = Act::Connect { app: "code".into(), on: true };
    trial.press("Połącz Claude Code");
    assert_eq!(trial.answer(Order::Assistant(on), Err("Plik jest zajęty")), [ask(Ask::Links, 3), trouble("Plik jest zajęty")]);
}

#[test]
fn claude_code_can_be_installed_from_here() {
    let mut trial = open();
    trial.gets(Said::Links(1, Ok(links(false, false))));
    assert!(trial.reads("Nie ma na tym komputerze"));
    let gone = |more: Value| { let mut one = json!({ "id": "claude", "there": false }); one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); Said::Programs(programs(one)) };
    assert_eq!(trial.gets(gone(json!({}))), []);
    assert!(trial.reads("zgadzasz się na warunki"));
    assert_eq!(trial.press("Zainstaluj Claude Code"), act(Act::Install));
    trial.answer(Order::Assistant(Act::Install), Err("Nie ma internetu."));
    assert!(trial.reads("Nie ma internetu.") && trial.has("Spróbuj ponownie: Claude Code"));
    trial.gets(gone(json!({ "busy": true, "stage": "downloading" })));
    assert!(trial.reads("Pobieram…") && !trial.reads("Nie ma internetu."));
    assert!(matches!(trial.gets(Said::Programs(programs(json!({ "id": "claude", "there": true }))))[..], [Order::Assistant(Act::Ask(Ask::Links, _))]));
    assert!(!trial.reads("zgadzasz się na warunki"));
}

/* ---- głos ---- */

fn spoken(change: impl FnOnce(&mut voice::Options)) -> Act {
    let mut options = speech(|_| {}).options;
    change(&mut options);
    Act::Speech(options)
}

#[test]
fn each_engine_has_its_own_rows() {
    let mut trial = open();
    assert!(trial.on("OpenAI przez Codexa") && trial.reads("Marin") && trial.reads("trafiają do OpenAI") && !trial.reads("Czytaj na głos"));
    let local = spoken(|options| options.engine = Engine::Local);
    assert_eq!(trial.press("Na tym komputerze"), act(local.clone()));
    assert!(trial.reads("Paulina, polski") && trial.reads("Nagrania zostają na tym komputerze") && !trial.reads("trafiają do OpenAI"));
    let said = trial.answer(Order::Assistant(local), Err("Brak mikrofonu"));
    assert!(matches!(said[..], [Order::Assistant(Act::Ask(Ask::Speech, _)), _]) && trial.reads("Brak mikrofonu") && trial.on("OpenAI przez Codexa"));
    trial.gets(Said::Live(from_value(json!({ "ready": false, "problem": "Zaloguj się w Codexie", "voices": [] })).unwrap()));
    assert!(trial.reads("Zaloguj się w Codexie") && trial.reads("Domyślny"), "zapisany głos zostaje na liście");
}

#[test]
fn a_voice_is_chosen_from_a_list() {
    let mut trial = open();
    trial.stage.cx.focus("głos OpenAI");
    trial.key(keys::ENTER);
    trial.said();
    trial.key(keys::DOWN);
    trial.key(keys::ENTER);
    assert_eq!(trial.said(), act(spoken(|options| options.live_voice = "cedar".into())));
    assert_eq!(trial.press("Reaguj na hasło"), act(spoken(|options| (options.wake, options.live_voice) = (false, "cedar".into()))));
    let mut trial = open();
    trial.gets(Said::Speech(1, Ok(speech(|all| all["options"]["engine"] = "local".into()))));
    assert_eq!(trial.press("Czytaj na głos odpowiedzi na pisane polecenia"), act(spoken(|options| (options.engine, options.read) = (Engine::Local, true))));
}

#[test]
fn speech_recognition_is_downloaded_on_a_click_only() {
    let mut trial = open();
    trial.gets(Said::Speech(1, Ok(speech(|all| all["installed"] = false.into()))));
    assert!(trial.reads("Jeszcze niepobrane") && trial.reads("do pobrania jest 487 MB, a na czas instalacji potrzeba 1240 MB") && !trial.reads("Reaguj na hasło"));
    assert_eq!(trial.press("Pobierz i włącz"), act(Act::Download));
    assert!(trial.reads("Pobieram 0%"));
    assert_eq!(trial.focus(), "Anuluj", "guzik się zmienił, a klawiatura została");
    trial.gets(Said::Load(from_value(json!({ "stage": "unpacking", "done": 996, "total": 1000 })).unwrap()));
    assert!(trial.reads("Rozpakowuję 99%"));
    trial.rests();
    assert_eq!(trial.press("Anuluj"), act(Act::CancelDownload));
    assert!(trial.locked("Anuluj"));
    let said = trial.answer(Order::Assistant(Act::Download), Err("Nie ma miejsca"));
    assert!(said.contains(&failure("Nie ma miejsca")) && matches!(said[0], Order::Assistant(Act::Ask(Ask::Speech, _))) && trial.reads("Nie ma miejsca"));
    trial.gets(Said::Speech(2, Ok(speech(|_| {}))));
    assert_eq!(trial.press("Usuń pliki"), [failure(""), Order::Assistant(Act::Remove)]);
    assert!(trial.locked("Usuń pliki"));
    assert_eq!(trial.answer(Order::Assistant(Act::Remove), Ok(())), [ask(Ask::Speech, 3)]);
    assert_eq!(trial.gets(Said::Over), [ask(Ask::Speech, 4)]);
    trial.gets(Said::Problem(Some("Mikrofon jest zajęty".into())));
    assert!(trial.reads("Mikrofon jest zajęty"));
}

#[test]
fn the_phrase_waits_for_enter_or_leaving() {
    let mut trial = open();
    let field = "hasło asystenta";
    let write = |trial: &mut Trial, words: &str| {
        trial.stage.cx.focus(field);
        trial.wait(50.0);
        trial.stage.key(Key::Down(b'A' as u16, Mods { ctrl: true, ..Mods::default() }), trial.now);
        trial.typed(words);
    };
    write(&mut trial, " Hej pizza ");
    assert_eq!(trial.said(), []);
    trial.key(keys::ENTER);
    let pizza = spoken(|options| options.phrase = "Hej pizza".into());
    assert_eq!(trial.said(), act(pizza.clone()));
    trial.stage.cx.blur();
    trial.wait(50.0);
    assert_eq!(trial.said(), [], "już zapisane");
    let said = trial.answer(Order::Assistant(pizza), Err("Za krótkie hasło"));
    assert_eq!(said, [ask(Ask::Speech, 3)], "o haśle mówi jego wiersz, a nie notatka");
    assert!(trial.reads("Za krótkie hasło") && trial.reads("Hej asystencie"));
    write(&mut trial, "Inne");
    assert!(!trial.reads("Za krótkie hasło") && trial.reads("Inne"));
    trial.key(keys::ESCAPE);
    assert!(trial.reads("Hej asystencie"));
    trial.stage.cx.blur();
    trial.wait(50.0);
    assert_eq!(trial.said(), []);
    write(&mut trial, "Dockyard");
    trial.said();
    trial.stage.press(Chapter::Program.button(), trial.now);
    trial.wait(50.0);
    assert!(trial.said().contains(&Order::Assistant(spoken(|options| options.phrase = "Dockyard".into()))), "wyjście z działu też zapisuje");
}

/* ---- notatki i klawiatura ---- */

#[test]
fn troubles_wait_for_the_person_and_go_after_reading() {
    let mut trial = open();
    assert_eq!(trial.gets(Said::Trouble), [ask(Ask::Left, 0)]);
    trial.gets(Said::Left(Left { trouble: Some("Logowanie się nie udało".into()), failure: Some("Pobieranie się nie udało".into()) }));
    assert!(trial.reads("Logowanie się nie udało") && trial.reads("Pobieranie się nie udało"));
    trial.said();
    trial.stage.press(Chapter::Program.button(), trial.now);
    trial.wait(300.0);
    assert!(trial.said().contains(&Order::Assistant(Act::Note { trouble: Some(String::new()), failure: Some(String::new()) })));
    assert!(!trial.reads("Logowanie się nie udało"));
    // Odmowa po wyjściu zostaje w notatce, a nie w obcym dziale.
    let said = trial.answer(Order::Assistant(Act::Add { console: false }), Err("Za późno"));
    assert!(said.contains(&trouble("Za późno")) && !trial.reads("Za późno"));
    assert_eq!(trial.gets(Said::Moved), []);
}

#[test]
fn the_assistant_leads_straight_to_the_voice() {
    let mut trial = Trial::open(Chapter::Program);
    trial.stage.view.parts(Parts::read(&json!({ "assistant": true })));
    trial.stage.view.left(Note { section: None, at: Some("voice".into()), news: false }, &mut trial.stage.cx);
    trial.wait(300.0);
    let said = trial.said();
    assert!(said.contains(&Order::Note(Kept::Led)) && said.contains(&ask(Ask::Speech, 1)) && !said.contains(&Order::Ask(Common::Left)));
    trial.gets(Said::Speech(1, Ok(speech(|_| {}))));
    assert_eq!(trial.focus(), "OpenAI przez Codexa");
    trial.rests();
}

#[test]
fn arrows_choose_within_a_group() {
    let mut trial = open();
    trial.press("Zrównoważony");
    trial.key(keys::DOWN);
    assert_eq!(trial.said(), act(Act::Set(Options { model: "opus".into(), ..options() })));
    assert_eq!(trial.focus(), "Najmądrzejszy");
    trial.press("ktos@example.com");
    trial.key(keys::UP);
    assert_eq!((trial.said(), trial.focus()), (act(Act::Use("2".into())), "drugie.konto@example.com".into()), "wylogowane konto się omija");
}
