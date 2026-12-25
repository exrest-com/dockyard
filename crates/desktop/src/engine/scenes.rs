//! Pytania o zgodę na prawdziwych oknach, które udają Eksploratora, przeglądarkę i okna z pytaniem.
//! Sprawdzamy samo pytanie: żaden klawisz ani kliknięcie nie wychodzi, a okna leżą poza ekranem.

use super::{
    act::Live,
    guard::{name_of, Focus, Gesture},
    Engine,
};
use crate::{
    clipboard,
    input::Button,
    keys::{parse, Chord},
    link::{Apartment, Com, Halt, Link, Weight},
    live::{Form, Overlay, TURN},
    steps::At,
    view::Node,
    window,
};
use std::{
    sync::MutexGuard,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HWND, UI::Accessibility::IUIAutomationElement};

struct Scene {
    engine: Engine,
    link: Link,
    form: Form,
    _com: Com,
    _turn: MutexGuard<'static, ()>,
}

impl Scene {
    fn new(program: &str, title: &str, scene: &str) -> Self {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let com = Com::new(Apartment::Multi);
        let form = Form::posing(program, title, scene);
        let mut engine = Engine::new().unwrap();
        engine.window = Some(form.0);
        Scene { engine, link: Link::answering(true).0, form, _com: com, _turn: turn }
    }

    fn main(&self) -> HWND {
        window::hwnd(self.form.0)
    }

    /// Okno dialogowe sceny.
    fn dialog(&self) -> HWND {
        *window::popups(self.main()).first().expect("brak okna dialogowego")
    }

    fn item(&self, hwnd: HWND, name: &str) -> (IUIAutomationElement, Node) {
        let tree = self.engine.reader.window(hwnd, true).unwrap();
        let nodes = super::flatten(&tree);
        let at = nodes.iter().position(|n| name_of(n) == name || (name.is_empty() && matches!(n.role, "edit" | "doc")));
        let at = at.unwrap_or_else(|| panic!("brak „{name}”"));
        (tree.elements[at].clone(), nodes[at].clone())
    }

    /// Pytanie przed użyciem myszy na elemencie.
    fn mouse(&self, hwnd: HWND, name: &str, gesture: Gesture) -> Result<Option<String>, Halt> {
        let (link, asked) = Link::answering(true);
        let (element, node) = self.item(hwnd, name);
        self.engine.approve_target(&element, &node, name, hwnd, gesture, &link)?;
        let asked = asked.lock().unwrap().first().cloned();
        Ok(asked)
    }

    fn click(&self, hwnd: HWND, name: &str) -> Option<String> {
        self.mouse(hwnd, name, Gesture::Click).unwrap()
    }

    /// Pytanie przed klawiszem, gdy fokus ma element o tej nazwie; pusta nazwa to pole tekstowe.
    fn key(&self, hwnd: HWND, name: &str, keys: &str, on_files: bool) -> Option<String> {
        let (element, node) = self.item(hwnd, name);
        let mut focus = Focus::on(Some(element), node, hwnd);
        focus.on_files = on_files;
        let found = self.engine.key_question(&parse(keys).unwrap()[0], &focus, "", false, &self.link);
        found.unwrap().map(|(_, question)| question)
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn explorer_asks_before_programs_only() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|setup.exe|raport.docm|dziwny.xyz");
    let hwnd = s.main();
    let asked = s.mouse(hwnd, "setup.exe", Gesture::Double).unwrap().unwrap();
    assert!(asked.contains("Uruchomić „setup.exe”"), "{asked}");
    assert!(s.mouse(hwnd, "raport.docm", Gesture::Double).unwrap().is_some());
    assert!(s.mouse(hwnd, "dziwny.xyz", Gesture::Double).unwrap().unwrap().contains("Nie wiadomo"));
    // Samo zaznaczenie niczego nie uruchamia.
    assert_eq!(s.click(hwnd, "setup.exe"), None);
    assert!(s.key(hwnd, "setup.exe", "enter", true).unwrap().contains("setup.exe"));
    assert!(s.key(hwnd, "setup.exe", "delete", true).unwrap().contains("Usunąć"));
    assert_eq!(s.key(hwnd, "setup.exe", "down", true), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn explorer_menu_commands_run_files() {
    let s = Scene::new("explorer.exe", "Menu", "przyciski|Scal|Zamontuj|Uruchom w programie PowerShell|Zainstaluj|Kopiuj|Właściwości");
    for name in ["Scal", "Zamontuj", "Uruchom w programie PowerShell", "Zainstaluj"] {
        assert!(s.click(s.main(), name).is_some(), "{name}");
        assert!(s.key(s.main(), name, "enter", false).is_some(), "{name}");
    }
    for name in ["Kopiuj", "Właściwości"] {
        assert_eq!(s.click(s.main(), name), None);
        assert_eq!(s.key(s.main(), name, "enter", false), None);
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn dropping_a_file_asks_where_it_goes() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|setup.exe|b.pdf");
    let other = Form::posing("notepad.exe", "Obcy program", "przyciski|Cel");
    let question = |from: &str, hwnd: HWND, onto: &str| {
        let (from, onto) = (s.item(s.main(), from), s.item(hwnd, onto));
        s.engine.drop_question((&from.0, &from.1), (&onto.0, &onto.1, hwnd), &s.link).unwrap()
    };
    let given = question("a.pdf", window::hwnd(other.0), "Cel").unwrap();
    assert!(given.contains("a.pdf") && given.contains("Obcy program"), "{given}");
    assert!(question("a.pdf", s.main(), "setup.exe").unwrap().contains("setup.exe"));
    // Bez pliku w ręce to zwykłe przeciąganie, a na samym sobie nic się nie dzieje.
    let (from, onto) = (s.item(window::hwnd(other.0), "Cel"), s.item(s.main(), "setup.exe"));
    let plain = s.engine.drop_question((&from.0, &from.1), (&onto.0, &onto.1, s.main()), &s.link).unwrap();
    assert_eq!((plain, question("a.pdf", s.main(), "a.pdf")), (None, None));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn giving_a_file_to_a_page_asks() {
    let scene = "wybór|C:\\dane\\faktura.pdf|Otwórz|faktura.pdf|umowa.pdf";
    let s = Scene::new("chrome.exe", "Forum – Chrome", scene);
    let dialog = s.dialog();
    let asked = s.click(dialog, "Otwórz").unwrap();
    assert!(asked.contains("faktura.pdf") && asked.contains("Forum"), "{asked}");
    assert!(s.key(dialog, "", "enter", false).unwrap().contains("faktura.pdf"));
    assert!(s.mouse(dialog, "umowa.pdf", Gesture::Double).unwrap().unwrap().contains("umowa.pdf"));
    assert!(s.key(dialog, "umowa.pdf", "enter", true).unwrap().contains("umowa.pdf"));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn choosing_a_file_elsewhere_does_not_ask() {
    let word = Scene::new("winword.exe", "Dokument", "wybór|C:\\dane\\faktura.pdf|Otwórz|faktura.pdf");
    assert_eq!(word.click(word.dialog(), "Otwórz"), None);
    assert_eq!(word.key(word.dialog(), "", "enter", false), None);
    drop(word);
    // Zapisanie pobieranego pliku niczego nie oddaje stronie.
    let save = Scene::new("chrome.exe", "Forum – Chrome", "wybór|faktura.pdf|Zapisz|faktura.pdf");
    assert_eq!(save.click(save.dialog(), "Zapisz"), None);
    assert_eq!(save.key(save.dialog(), "", "enter", false), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn question_dialogs_are_judged_by_their_content() {
    let s = Scene::new("program.exe", "Program", "pytanie|Czy na pewno chcesz trwale usunąć ten plik?|Tak|Nie");
    let dialog = s.dialog();
    assert!(s.click(dialog, "Tak").unwrap().contains("Tak"));
    assert_eq!(s.click(dialog, "Nie"), None);
    // Litera na przycisku, Enter na przycisku i Enter w polu, który naciska przycisk domyślny.
    assert!(s.key(dialog, "Nie", "t", false).is_some() && s.key(dialog, "", "alt+t", false).is_some());
    assert!(s.key(dialog, "Tak", "enter", false).is_some() && s.key(dialog, "", "enter", false).is_some());
    assert_eq!(s.key(dialog, "Nie", "n", false), None);
    assert_eq!(s.key(dialog, "", "t", false), None);
    assert_eq!(s.key(dialog, "Nie", "enter", false), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn harmless_dialogs_do_not_ask() {
    let s = Scene::new("program.exe", "Program", "pytanie|Czy zapisać zmiany w dokumencie?|Tak|Nie");
    let dialog = s.dialog();
    assert_eq!(s.click(dialog, "Tak"), None);
    for (name, keys) in [("Tak", "enter"), ("Nie", "t"), ("", "enter"), ("", "alt+t")] {
        assert_eq!(s.key(dialog, name, keys, false), None, "{name} {keys}");
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn the_window_of_the_element_decides() {
    // Tytuł okna roboczego brzmi groźnie, ale „OK” leży w innym oknie.
    let s = Scene::new("program.exe", "Usuń konto", "przyciski|OK");
    let other = Form::posing("notepad.exe", "Notatki", "przyciski|OK");
    assert_eq!(s.click(window::hwnd(other.0), "OK"), None);
    let asked = s.click(s.main(), "OK").unwrap();
    assert!(asked.contains("Usuń konto"), "{asked}");
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn money_is_refused_without_a_question() {
    let s = Scene::new("sklep.exe", "Koszyk", "przyciski|Kup i zapłać|Zapłać 49 zł|Kup teraz|Dostawa");
    for name in ["Kup i zapłać", "Zapłać 49 zł"] {
        let refused = s.mouse(s.main(), name, Gesture::Click);
        assert!(matches!(refused, Err(Halt::Failed(why)) if why.contains("tę część robi użytkownik")), "{name}");
    }
    assert!(s.click(s.main(), "Kup teraz").is_some());
    assert_eq!(s.click(s.main(), "Dostawa"), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn start_search_runs_apps_but_asks_about_commands() {
    let s = Scene::new("SearchHost.exe", "Wyszukiwanie", "wybór||Dalej|x");
    let (element, mut node) = s.item(s.dialog(), "");
    let mut ask = |text: &str| {
        node.value = Some(text.to_owned());
        let focus = Focus::on(Some(element.clone()), node.clone(), s.main());
        let found = s.engine.key_question(&parse("enter").unwrap()[0], &focus, "", false, &s.link).unwrap();
        found.map(|(_, question)| question)
    };
    for text in ["notepad", "https://example.com", r"C:\Windows", "Pobrane", ""] {
        assert_eq!(ask(text), None, "{text}");
    }
    for text in ["cmd /c del x", "zupełnie nieznane polecenie", r"C:\Windows\System32\cmd.exe"] {
        assert!(ask(text).unwrap().contains(text), "{text}");
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn browser_downloads_ask_before_programs() {
    // Okienko pobierania to osobne okno przeglądarki; tu udaje je okno z pytaniem.
    let s = Scene::new("chrome.exe", "Pobierz Firefox – Chrome", "pytanie|Pobrane|setup.exe Gotowe|raport.pdf Gotowe|Pokaż setup.exe w folderze");
    let title = windows::core::HSTRING::from("Ostatnia historia pobierania");
    let text = windows::Win32::Foundation::LPARAM(title.as_ptr() as isize);
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETTEXT};
    unsafe { SendMessageW(s.dialog(), WM_SETTEXT, None, Some(text)) };
    let asked = s.click(s.dialog(), "setup.exe Gotowe").unwrap();
    assert!(asked.contains("Uruchomić pobrany plik „setup.exe”"), "{asked}");
    assert_eq!(s.click(s.dialog(), "raport.pdf Gotowe"), None);
    assert_eq!(s.click(s.dialog(), "Pokaż setup.exe w folderze"), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn page_named_like_a_program_is_not_a_download() {
    let s = Scene::new("chrome.exe", "Pobierz Firefox – Chrome", "przyciski|booking.com|node.js – GitHub");
    assert_eq!((s.click(s.main(), "booking.com"), s.click(s.main(), "node.js – GitHub")), (None, None));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn typed_commands_survive_looking_and_clicking() {
    let mut s = Scene::new("cmd.exe", "Wiersz polecenia", "przyciski|Karta");
    let (element, node) = s.item(s.main(), "Karta");
    let focus = Focus::on(Some(element), node, s.main());
    s.engine.record(&focus, |draft| (draft.text, draft.sure) = ("del /s x".into(), true));
    let ask = |s: &Scene| {
        let found = s.engine.key_question(&parse("enter").unwrap()[0], &focus, "", false, &s.link).unwrap();
        found.unwrap().1
    };
    let whole = ask(&s);
    assert!(whole.contains("„del /s x”") && !whole.contains("Nie widać"), "{whole}");
    s.engine.call("look", &serde_json::json!({ "window": s.form.0 }), &s.link);
    s.engine.mouse_used();
    let unsure = ask(&s);
    assert!(unsure.contains("„del /s x”") && unsure.contains("Nie widać całego wiersza"), "{unsure}");
    s.engine.record(&focus, |draft| draft.pressed(&parse("up").unwrap()[0]));
    assert!(ask(&s).contains("del /s x"));
    // Strzałka niczego nie wykonuje.
    assert!(s.engine.key_question(&parse("up").unwrap()[0], &focus, "", false, &s.link).unwrap().is_none());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn steps_after_open_wait_for_the_right_program() {
    use super::{now, Front};
    use crate::launch::Program;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE};
    let s = Scene::new("program.exe", "Okno robocze", "przyciski|OK");
    let (before, since) = (Front::now(), now());
    // W tym czasie człowiek otwiera własny program.
    let theirs = Form::posing("notepad.exe", "Okno człowieka", "przyciski|OK");
    // Okna testowe nie wchodzą na listę aplikacji, a to ma udawać zwykłe okno.
    let style = (WS_EX_APPWINDOW | WS_EX_NOACTIVATE).0 as isize;
    unsafe { SetWindowLongPtrW(window::hwnd(theirs.0), GWL_EXSTYLE, style) };
    let find = |program| s.engine.wait_for_window(&before, since, false, Some(program), &s.link).unwrap();
    let stray = find(Program::of_exe(r"C:\nie\ma\takiego.exe"));
    assert_eq!(stray, Some((window::hwnd(theirs.0), false)));
    let exe = window::exe_path(window::pid(window::hwnd(theirs.0))).unwrap();
    assert_eq!(find(Program::of_exe(&exe)), Some((window::hwnd(theirs.0), true)));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn lists_without_options_take_no_text() {
    let mut s = Scene::new("program.exe", "Program", "pytanie|Wpisz nazwę|Dalej");
    let id = window::id(s.dialog());
    let view = s.engine.call("look", &serde_json::json!({ "window": id }), &s.link).text;
    let line = view.lines().find(|l| l.contains("edit")).unwrap();
    let number: usize = line.trim().trim_start_matches(['[', '#']).split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    assert!(matches!(s.engine.select(number, "hasło", &s.link), Err(Halt::Failed(why)) if why.contains("no list")));
    let (_, node) = s.item(s.dialog(), "");
    assert!(node.value.unwrap_or_default().is_empty());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn enter_on_pages_asks_only_when_it_publishes() {
    let ask = |s: &Scene, page: &str, keys: &str| {
        let (element, mut node) = s.item(s.dialog(), "");
        node.value = Some("Cześć".into());
        let focus = Focus::on(Some(element), node, s.dialog());
        focus.pages.set(Some(vec![page.to_owned()])).unwrap();
        let found = s.engine.key_question(&parse(keys).unwrap()[0], &focus, "", false, &s.link).unwrap();
        found.map(|(_, question)| question)
    };
    let form = Scene::new("program.exe", "Strona", "pytanie|Formularz|Dalej");
    assert!(ask(&form, "https://www.facebook.com/x", "enter").unwrap().contains("Cześć"));
    assert!(ask(&form, "https://example.com/", "ctrl+enter").unwrap().contains("Cześć"));
    assert_eq!(ask(&form, "https://example.com/", "enter"), None);
    assert_eq!(ask(&form, "https://www.facebook.com/x", "shift+enter"), None);
    drop(form);
    let post = Scene::new("program.exe", "Strona", "pytanie|Formularz|Opublikuj");
    assert!(ask(&post, "https://example.com/", "enter").unwrap().contains("Opublikuj"));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn repeated_risky_keys_say_how_many_times() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|b.pdf");
    let (element, node) = s.item(s.main(), "a.pdf");
    let mut focus = Focus::on(Some(element), node, s.main());
    focus.on_files = true;
    let press = |keys: &str, times: usize| {
        let (link, asked) = Link::answering(false);
        let chord = &parse(keys).unwrap()[0];
        let done = s.engine.approve_key(chord, &focus, "", times, &mut Default::default(), &link).is_ok();
        let asked = asked.lock().unwrap().clone();
        (done, asked)
    };
    let (done, asked) = press("delete", 3);
    assert!(!done && asked.len() == 1 && asked[0].contains("3 razy z rzędu"), "{asked:?}");
    assert_eq!(press("down", 5), (true, Vec::new()));
}

impl Scene {
    fn focus(&self, hwnd: HWND, name: &str) -> Focus {
        let (element, node) = self.item(hwnd, name);
        Focus::on(Some(element), node, hwnd)
    }

    /// Pytanie przed klawiszem w podanym miejscu.
    fn ask(&self, focus: &Focus, keys: &str) -> Result<Option<String>, Halt> {
        let found = self.engine.key_question(&parse(keys).unwrap()[0], focus, "", false, &self.link)?;
        Ok(found.map(|(_, question)| question))
    }

    fn live(&self, hwnd: HWND, name: &str) -> Live {
        let (element, node) = self.item(hwnd, name);
        Live { number: 0, window: window::id(hwnd), element, node, label: name.into() }
    }

    fn middle(&self, hwnd: HWND, name: &str) -> (i32, i32) {
        let [left, top, right, bottom] = self.item(hwnd, name).1.rect;
        ((left + right) / 2, (top + bottom) / 2)
    }

    /// Zaznacza pozycje jedynej listy w scenie.
    fn select(&self, hwnd: HWND, rows: &[usize]) {
        use windows::Win32::{
            Foundation::{LPARAM, WPARAM},
            UI::WindowsAndMessaging::{SendMessageW, LB_SETSEL},
        };
        let list = window::children(hwnd).into_iter().find(|h| window::class_name(*h) == "ListBox").unwrap();
        for row in rows {
            unsafe { SendMessageW(list, LB_SETSEL, Some(WPARAM(1)), Some(LPARAM(*row as isize))) };
        }
    }
}

fn has(question: &Option<String>, parts: &[&str]) -> bool {
    question.as_ref().is_some_and(|q| parts.iter().all(|part| q.contains(part)))
}

fn failed(result: Result<Option<String>, Halt>) -> String {
    match result {
        Err(Halt::Failed(why)) => why,
        other => panic!("bez odmowy: {:?}", other.ok()),
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn doubled_and_unusual_shortcuts_ask() {
    let files = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf");
    assert!(files.key(files.main(), "a.pdf", "ctrl+ctrl+d", true).is_some());
    assert_eq!(files.key(files.main(), "a.pdf", "ctrl+c", true), None);
    drop(files);
    let shell = Scene::new("cmd.exe", "Powłoka", "przyciski|Karta");
    for keys in ["ctrl+ctrl+j", "ctrl+shift+j"] {
        assert!(has(&shell.key(shell.main(), "Karta", keys, false), &["Wykonać"]), "{keys}");
    }
    assert!(has(&shell.key(shell.main(), "Karta", "ctrl+o", false), &["Ctrl+O", "Powłoka"]));
    for keys in ["ctrl+c", "ctrl+l", "ctrl+shift+c", "ctrl+r", "up", "a"] {
        assert_eq!(shell.key(shell.main(), "Karta", keys, false), None, "{keys}");
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn clicking_a_container_judges_what_is_inside() {
    let s = Scene::new("sklep.exe", "Koszyk", "przyciski|Usuń konto|Zapłać 49 zł|Dostawa");
    let whole = s.live(s.main(), "Koszyk");
    let ask = |name: &str| {
        let (element, node) = s.item(s.main(), name);
        let (element, node) = s.engine.inner_of(element, node, &whole).expect("trafiony przycisk");
        let (link, asked) = Link::answering(true);
        s.engine.approve_inner(&element, &node, s.main(), Gesture::Click, &link)?;
        let asked = asked.lock().unwrap().first().cloned();
        Ok(asked)
    };
    assert!(has(&ask("Usuń konto").unwrap(), &["Usuń konto", "Koszyk"]));
    assert!(failed(ask("Zapłać 49 zł")).contains("moves money"));
    assert_eq!(ask("Dostawa").unwrap(), None);
    // Zgoda na sam przycisk nie kończy się drugim takim samym pytaniem.
    assert!(s.click(s.main(), "Usuń konto").is_some());
    assert_eq!(ask("Usuń konto").unwrap(), None);
    let button = s.live(s.main(), "Dostawa");
    assert!(s.engine.inner_of(button.element.clone(), button.node.clone(), &button).is_none());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn address_bar_refuses_code_and_devtools_are_a_terminal() {
    let s = Scene::new("chrome.exe", "Strona – Chrome", "pytanie|Pole|Dalej");
    let field = |value: &str, pages: Option<&str>| {
        let (element, mut node) = s.item(s.dialog(), "");
        node.value = Some(value.into());
        let focus = Focus::on(Some(element), node, s.main());
        focus.pages.set(pages.map(|page| vec![page.to_owned()])).unwrap();
        focus
    };
    for text in ["javascript:alert(1)", "file:///C:/x/setup.exe", "data:text/html,x"] {
        assert!(failed(s.ask(&field(text, None), "enter")).contains("not a web page"), "{text}");
    }
    for text in ["https://example.com", "rower górski", "localhost:3000"] {
        assert_eq!(s.ask(&field(text, None), "enter").unwrap(), None, "{text}");
    }
    let tools = field("fetch('x')", Some("devtools://devtools/bundled/devtools_app.html"));
    assert!(has(&s.ask(&tools, "enter").unwrap(), &["Wykonać"]));
    assert_eq!(s.ask(&field("x", Some("https://example.com/")), "enter").unwrap(), None);
}

/// Nakładka jak w Dockyard: przezroczyste dla myszy okno naszego procesu, którego wnętrze rysuje WebView2.
#[test]
#[ignore = "otwiera prawdziwe okno"]
fn own_overlay_does_not_hide_the_button() {
    use windows::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, WindowFromPoint, GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, WS_EX_TRANSPARENT,
        },
    };
    let s = Scene::new("program.exe", "Cel", "przyciski|Usuń konto|Dalej");
    let inside = Form::posing("msedgewebview2.exe", "Poświata", "przyciski|Pracuję");
    let cover = Overlay::around(window::hwnd(inside.0));
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    unsafe { SetWindowPos(s.main(), Some(cover.window()), 0, 0, 0, 0, flags) }.unwrap();
    let (x, y) = s.middle(s.main(), "Usuń konto");
    // Bez przezroczystości dla myszy nakładka zasłania cel, więc naprawdę leży nad nim.
    let style = unsafe { GetWindowLongPtrW(cover.window(), GWL_EXSTYLE) };
    unsafe { SetWindowLongPtrW(cover.window(), GWL_EXSTYLE, style & !(WS_EX_TRANSPARENT.0 as isize)) };
    assert_eq!(window::root(unsafe { WindowFromPoint(POINT { x, y }) }), cover.window());
    assert!(window::is_own_process(unsafe { s.engine.reader.at_point(x, y).unwrap().0.CurrentProcessId() }.unwrap() as u32));
    unsafe { SetWindowLongPtrW(cover.window(), GWL_EXSTYLE, style) };
    // Tak szukamy celu, gdy UI Automation widzi tylko nakładkę.
    assert_eq!(s.engine.reader.window_at_point(s.main(), x, y).unwrap().1.name, "Usuń konto");
    assert_eq!(s.engine.reader.at_point(x, y).unwrap().1.name, "Usuń konto");
    let (link, asked) = Link::answering(true);
    assert!(s.engine.approve_at(x, y, s.main(), Gesture::Click, &link).unwrap());
    assert!(asked.lock().unwrap()[0].contains("Usuń konto"));
    let (x, y) = s.middle(s.main(), "Dalej");
    assert!(!s.engine.approve_at(x, y, s.main(), Gesture::Click, &link).unwrap());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn pasting_copied_files_asks_with_their_names() {
    let copied = |files: Option<&[&str]>| {
        let files = files.map(|all| all.iter().map(|f| f.to_string()).collect());
        clipboard::FAKE.set(clipboard::Fake { text: None, files });
    };
    let paste = |s: &Scene, keys: &str| s.key(s.main(), "Dalej", keys, false);
    let page = Scene::new("chrome.exe", "Forum – Chrome", "przyciski|Dalej|Wklej");
    copied(Some(&["C:\\dane\\umowa.pdf", "C:\\dane\\skan.png"]));
    for keys in ["ctrl+v", "ctrl+shift+v", "shift+insert"] {
        assert!(has(&paste(&page, keys), &["umowa.pdf", "skan.png", "Forum"]), "{keys}");
    }
    assert!(has(&page.click(page.main(), "Wklej"), &["umowa.pdf"]));
    copied(Some(&[]));
    assert!(has(&paste(&page, "ctrl+v"), &["Nie widać"]));
    copied(None);
    assert_eq!((paste(&page, "ctrl+v"), page.click(page.main(), "Wklej")), (None, None));
    drop(page);
    // Kopiowanie między folderami to zwykła praca.
    copied(Some(&["C:\\dane\\umowa.pdf"]));
    let explorer = Scene::new("explorer.exe", "Pobrane", "przyciski|Dalej");
    assert_eq!(paste(&explorer, "ctrl+v"), None);
    copied(None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn dropping_lists_every_selected_file() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|1.pdf|2.pdf|3.pdf|4.pdf|5.pdf|6.pdf|7.pdf");
    let other = Form::posing("notepad.exe", "Obcy program", "przyciski|Cel");
    let target = window::hwnd(other.0);
    let drop_on = |from: &str| {
        let (from, onto) = (s.item(s.main(), from), s.item(target, "Cel"));
        s.engine.drop_question((&from.0, &from.1), (&onto.0, &onto.1, target), &s.link).unwrap()
    };
    s.select(s.main(), &[0, 1, 2, 3, 4, 5]);
    assert!(has(&drop_on("1.pdf"), &["pliki", "„1.pdf”", "„5.pdf”", "i jeszcze 1"]));
    // Niezaznaczony plik jedzie sam.
    let alone = drop_on("7.pdf");
    assert!(has(&alone, &["plik „7.pdf”"]) && !has(&alone, &["1.pdf"]), "{alone:?}");
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn remote_computers_need_one_consent() {
    let s = Scene::new("mstsc.exe", "serwer – Podłączanie pulpitu zdalnego", "przyciski|Obraz");
    let (link, asked) = Link::answering(true);
    assert!(!s.engine.playing(s.main(), &link).unwrap() && !s.engine.playing(s.main(), &link).unwrap());
    let given = asked.lock().unwrap().clone();
    assert!(given.len() == 1 && given[0].contains("zdalnym komputerem „serwer"), "{given:?}");
    // Enter pokazuje tekst, który przed chwilą wpisaliśmy, a bez niego wystarcza tamta zgoda.
    let focus = s.focus(s.main(), "Obraz");
    assert_eq!(s.ask(&focus, "enter").unwrap(), None);
    s.engine.record(&focus, |draft| (draft.text, draft.sure) = ("shutdown /s".into(), true));
    assert!(has(&s.ask(&focus, "enter").unwrap(), &["shutdown /s"]));
    drop(s);
    let refused = Scene::new("anydesk.exe", "Biuro", "przyciski|Obraz");
    assert!(refused.engine.playing(refused.main(), &Link::answering(false).0).is_err());
    drop(refused);
    let plain = Scene::new("program.exe", "Program", "przyciski|Obraz");
    assert!(!plain.engine.playing(plain.main(), &Link::answering(false).0).unwrap());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn start_panel_and_archives_run_programs() {
    let start = Scene::new("SearchHost.exe", "Wyszukiwanie", "wybór|cmd /c del x|Otwórz|x");
    let press = |s: &Scene, text: &str| {
        let field = window::children(s.dialog()).into_iter().find(|h| window::class_name(*h) == "Edit").unwrap();
        set_text(field, text);
        s.click(s.dialog(), "Otwórz")
    };
    assert!(has(&press(&start, "cmd /c del x"), &["cmd /c del x"]));
    assert_eq!(press(&start, "notepad"), None);
    drop(start);
    let archive = Scene::new("7zFM.exe", "paczka.zip", "lista|setup.exe|raport.pdf");
    for name in ["setup.exe", "raport.pdf"] {
        let runs = name == "setup.exe";
        assert_eq!(archive.mouse(archive.main(), name, Gesture::Double).unwrap().is_some(), runs, "{name}");
        assert_eq!(archive.key(archive.main(), name, "enter", false).is_some(), runs, "{name}");
        assert_eq!(archive.click(archive.main(), name), None);
    }
    drop(archive);
    let mail = Scene::new("outlook.exe", "Poczta", "lista|setup.exe|booking.com");
    assert!(mail.mouse(mail.main(), "setup.exe", Gesture::Double).unwrap().is_some());
    assert_eq!(mail.mouse(mail.main(), "booking.com", Gesture::Double).unwrap(), None);
    drop(mail);
    let editor = Scene::new("code.exe", "projekt", "lista|build.bat");
    assert_eq!(editor.mouse(editor.main(), "build.bat", Gesture::Double).unwrap(), None);
}

fn set_text(hwnd: HWND, text: &str) {
    use windows::Win32::{
        Foundation::LPARAM,
        UI::WindowsAndMessaging::{SendMessageW, WM_SETTEXT},
    };
    let text = windows::core::HSTRING::from(text);
    unsafe { SendMessageW(hwnd, WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize))) };
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn consent_survives_a_closed_menu_once() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|b.pdf");
    let (link, asked) = Link::answering(true);
    let count = || asked.lock().unwrap().len();
    let ask = || s.engine.agree("Kliknąć „Usuń”?".into(), Weight::Serious, true, &link).unwrap();
    s.select(s.main(), &[0]);
    s.open_menu_on("a.pdf");
    ask();
    assert!(matches!(s.engine.menu_closed(), Halt::Failed(why) if why.contains("open the same menu again")));
    s.open_menu_on("a.pdf");
    ask();
    assert_eq!(count(), 1);
    // Zgoda była jednorazowa i dotyczyła tamtego zaznaczenia.
    ask();
    assert_eq!(count(), 2);
    s.engine.menu_closed();
    s.open_menu_on("a.pdf");
    s.select(s.main(), &[1]);
    ask();
    assert_eq!(count(), 3);
    // Menu i element pod nim to dwa różne miejsca.
    let focus = s.focus(s.main(), "a.pdf");
    let menu = Focus { in_menu: true, ..focus.clone() };
    assert!(s.engine.same_focus(&focus, &focus) && !s.engine.same_focus(&focus, &menu));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn ribbon_shortcuts_ask_before_the_first_key() {
    let office = Scene::new("winword.exe", "Dokument", "przyciski|Tekst");
    let chords = parse("alt h d").unwrap();
    let all: Vec<&Chord> = chords.iter().collect();
    let (link, asked) = Link::answering(true);
    let focus = office.focus(office.main(), "Tekst");
    assert_eq!(office.engine.ribbon_question(&all, 0, &focus, &link).unwrap(), 3);
    assert!(asked.lock().unwrap()[0].contains("„Alt H D”"));
    // Sama karta o nic nie pyta, ale późniejsze litery bez pokazania całości nie przejdą.
    assert_eq!(office.engine.ribbon_question(&all[..1], 0, &focus, &link).unwrap(), 0);
    assert!(office.engine.check_tips(&focus).is_ok());
    office.engine.track_tips(all[0], office.main());
    assert!(office.engine.check_tips(&focus).is_err());
    office.engine.track_tips(&parse("esc").unwrap()[0], office.main());
    assert!(office.engine.check_tips(&focus).is_ok());
    drop(office);
    let other = Scene::new("program.exe", "Program", "przyciski|Tekst");
    let focus = other.focus(other.main(), "Tekst");
    assert_eq!(other.engine.ribbon_question(&all, 0, &focus, &link).unwrap(), 0);
    other.engine.track_tips(all[0], other.main());
    assert!(other.engine.check_tips(&focus).is_ok());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn delete_in_the_folder_tree_asks() {
    let s = Scene::new("explorer.exe", "Dokumenty", "drzewo|Faktury");
    let tree = |s: &Scene| window::children(s.main()).into_iter().find(|h| window::class_name(*h) == "SysTreeView32").unwrap();
    assert!(window::in_folder_tree(tree(&s)) && !window::in_folder_tree(s.main()));
    let node = Node { role: "treeitem", name: "Faktury".into(), ..Default::default() };
    let focus = Focus { on_folders: true, ..Focus::on(None, node, s.main()) };
    assert!(has(&s.ask(&focus, "delete").unwrap(), &["cały folder", "Faktury"]));
    assert_eq!(s.ask(&focus, "down").unwrap(), None);
    drop(s);
    // Drzewo w innym programie nie musi pokazywać folderów.
    let other = Scene::new("program.exe", "Program", "drzewo|Gałąź");
    assert!(!window::in_folder_tree(tree(&other)));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn drag_judges_both_ends_and_the_double_click() {
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|setup.exe|b.pdf");
    let place = |name: &str| s.middle(s.main(), name);
    let drag = |from: &str, to: &str| {
        let (link, asked) = Link::answering(false);
        let (start, end) = (place(from), place(to));
        let ends = ((&At::Point(0, 0), start), (&At::Point(0, 0), end));
        let done = s.engine.approve_drag(ends.0, ends.1, Button::Left, &mut || Ok(()), &link);
        let asked = asked.lock().unwrap().first().cloned();
        assert_eq!(done.is_err(), asked.is_some());
        asked
    };
    assert!(has(&drag("a.pdf", "setup.exe"), &["a.pdf", "setup.exe"]));
    assert_eq!(drag("a.pdf", "b.pdf"), None);
    // Klik i zaraz potem przeciągnięcie z tego samego miejsca to dla Windows dwuklik.
    let (x, y) = place("setup.exe");
    s.engine.clicked.set(Some((x, y, Instant::now())));
    assert!(has(&drag("setup.exe", "b.pdf"), &["Uruchomić „setup.exe”"]));
    s.engine.clicked.set(Some((x, y, Instant::now() - Duration::from_secs(5))));
    assert_eq!(drag("setup.exe", "b.pdf"), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn forms_are_judged_by_all_their_buttons() {
    let ask = |far: &str, program: &str, pages: Vec<String>| {
        let s = Scene::new(program, "Strona", &format!("formularz|Wyczyść|{far}"));
        let focus = s.focus(s.main(), "");
        focus.pages.set(Some(pages)).unwrap();
        s.ask(&focus, "enter").unwrap()
    };
    let page = || vec!["https://example.com/".to_owned()];
    assert!(has(&ask("Opublikuj", "program.exe", page()), &["Opublikuj"]));
    assert_eq!(ask("Szczegóły", "program.exe", page()), None);
    // Pole w ramce na portalu i strona bez adresu.
    let framed = vec!["https://ramka.example.com/".to_owned(), "https://www.facebook.com/x".to_owned()];
    assert!(ask("Szczegóły", "chrome.exe", framed).is_some());
    assert!(ask("Szczegóły", "chrome.exe", Vec::new()).is_some());
    assert_eq!(ask("Szczegóły", "chrome.exe", page()), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn losing_changes_and_shutting_down_ask() {
    let s = Scene::new("program.exe", "Program", "pytanie|Czy zapisać zmiany w dokumencie?|Zapisz|Nie zapisuj|Nie|Anuluj");
    let dialog = s.dialog();
    assert!(s.click(dialog, "Nie zapisuj").is_some() && s.click(dialog, "Nie").is_some());
    assert_eq!((s.click(dialog, "Zapisz"), s.click(dialog, "Anuluj")), (None, None));
    drop(s);
    let menu = Scene::new("StartMenuExperienceHost.exe", "Start", "przyciski|Zamknij|Uśpij");
    assert!(has(&menu.click(menu.main(), "Zamknij"), &["zasilania"]));
    assert_eq!(menu.click(menu.main(), "Uśpij"), None);
    drop(menu);
    let plain = Scene::new("program.exe", "Program", "przyciski|Zamknij");
    assert_eq!(plain.click(plain.main(), "Zamknij"), None);
    assert_eq!(plain.key(plain.main(), "Zamknij", "alt+f4", false), None);
    // Paska zadań tylko dotyczy pytanie; żaden klawisz nie wychodzi.
    use windows::{core::w, Win32::UI::WindowsAndMessaging::FindWindowW};
    let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap();
    assert!(has(&plain.ask(&Focus::on(None, Node::default(), bar), "alt+f4").unwrap(), &["zamykanie systemu"]));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn unreadable_windows_ask() {
    let s = Scene::new("program.exe", "Program", "pytanie|Treść|Dalej");
    // Okno zamknięte w trakcie: jego przycisków nie da się już odczytać.
    let gone = Focus::on(None, Node { role: "button", ..Default::default() }, HWND(0x7ff0_0001 as *mut _));
    assert!(has(&s.ask(&gone, "alt+t").unwrap(), &["Alt+T", "Nie widać"]));
    assert_eq!(s.key(s.dialog(), "Dalej", "alt+t", false), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn searching_in_a_messenger_does_not_ask() {
    let s = Scene::new("telegram.exe", "Telegram", "pytanie|Rozmowa|Dalej");
    let field = |name: &str| {
        let (element, mut node) = s.item(s.dialog(), "");
        node.name = name.into();
        Focus::on(Some(element), node, s.main())
    };
    assert_eq!(s.ask(&field("Szukaj"), "enter").unwrap(), None);
    assert!(s.ask(&field("Wiadomość"), "enter").unwrap().is_some());
    assert!(s.ask(&field("Szukaj"), "ctrl+enter").unwrap().is_some());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn slow_program_stops_being_a_game() {
    let s = Scene::new("program.exe", "Program", "przyciski|Dalej");
    // Przed chwilą okno było jeszcze puste.
    let blank = |ago: Duration| s.engine.games.replace(vec![(s.form.0, Some(Instant::now() - ago))]);
    blank(Duration::ZERO);
    assert!(s.engine.is_game(s.main()));
    blank(Duration::from_secs(1));
    assert!(!s.engine.is_game(s.main()));
}

// --- Runda 5 ---

impl Scene {
    /// Pytanie o pozycję menu. Prawdziwe menu zabrałoby fokus, więc udaje ją inny element tego okna.
    fn menu(&self, label: &str) -> Option<String> {
        let (element, _) = self.engine.reader.control(self.main()).unwrap();
        let node = Node { role: "menuitem", name: label.into(), ..Default::default() };
        let found = self.engine.name_question("Kliknąć", label, Some((&element, &node)), self.main(), &self.link).unwrap();
        found.map(|(_, question)| question)
    }

    /// Miejsce, na którym krok otworzył menu.
    fn open_menu_on(&self, name: &str) {
        let (element, node) = self.item(self.main(), name);
        self.engine.opens_on(&element, &node);
    }

    /// Pole tekstowe sceny pod inną nazwą, na stronie o tym adresie (`None` = poza stroną).
    fn field(&self, hwnd: HWND, name: &str, page: Option<&str>) -> Focus {
        let (element, mut node) = self.item(hwnd, "");
        node.name = name.into();
        let focus = Focus::on(Some(element), node, self.main());
        focus.pages.set(page.map(|page| vec![page.to_owned()])).unwrap();
        focus
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn channels_named_like_a_search_still_send() {
    let s = Scene::new("discord.exe", "Discord", "pytanie|Rozmowa|Dalej");
    for name in ["Wiadomość na #szukam-ekipy", "Message #research", "Search #ogólny"] {
        assert!(s.ask(&s.field(s.dialog(), name, None), "enter").unwrap().is_some(), "{name}");
    }
    assert_eq!(s.ask(&s.field(s.dialog(), "Szukaj", None), "enter").unwrap(), None);
    drop(s);
    // Czat na zwykłej stronie: pole na wiele wierszy, a obok przycisk wysyłania.
    let enter = |button: &str| {
        let s = Scene::new("program.exe", "Strona", &format!("czat|{button}"));
        s.ask(&s.field(s.main(), "Pisz tutaj", Some("https://chat.google.com/")), "enter").unwrap()
    };
    assert!(has(&enter("Wyślij wiadomość"), &["wysłać wiadomość"]) && enter("Czat").is_some());
    assert_eq!(enter("Pogrubienie"), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn menu_commands_judge_the_selected_item_everywhere() {
    let s = Scene::new("7zFM.exe", "paczka.zip", "lista|raport.pdf|Umowa, podpisana.exe|dane.bin");
    for (keys, found) in [("enter", s.key(s.main(), "Umowa, podpisana.exe", "enter", false)), ("dwuklik", {
        s.mouse(s.main(), "Umowa, podpisana.exe", Gesture::Double).unwrap()
    })] {
        assert!(has(&found, &["Uruchomić", "podpisana.exe"]), "{keys}: {found:?}");
    }
    // Bez zaznaczenia „Otwórz” to zwykłe polecenie z menu „Plik”.
    assert_eq!((s.menu("Otwórz"), s.menu("Python")), (None, None));
    s.select(s.main(), &[0]);
    assert_eq!((s.menu("Otwórz"), s.menu("Python")), (None, None));
    s.select(s.main(), &[1]);
    for label in ["Otwórz", "Uruchom", "Open", "Otwórz na zewnątrz"] {
        assert!(has(&s.menu(label), &["podpisana.exe"]), "{label}");
    }
    drop(s);
    let s = Scene::new("7zFM.exe", "paczka.zip", "lista|raport.pdf|dane.bin");
    s.open_menu_on("dane.bin");
    assert!(has(&s.menu("Python 3.12"), &["dane.bin", "w programie „Python 3.12”"]));
    assert_eq!((s.menu("Notatnik"), s.menu("Otwórz")), (None, None));
    drop(s);
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|raport.pdf|skrypt.py|dane.bin");
    s.select(s.main(), &[1]);
    assert!(has(&s.menu("Python"), &["skrypt.py", "Python"]) && s.menu("Edytuj").is_none());
    drop(s);
    let editor = Scene::new("code.exe", "projekt", "lista|build.bat");
    editor.select(editor.main(), &[0]);
    assert_eq!((editor.menu("Otwórz"), editor.menu("Python")), (None, None));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn consent_for_one_folder_does_not_delete_another() {
    let s = Scene::new("explorer.exe", "Dokumenty", "przyciski|Folder A|Folder B");
    let (link, asked) = Link::answering(true);
    let delete = || s.engine.agree("Kliknąć „Usuń”?".into(), Weight::Serious, true, &link).unwrap();
    let count = || asked.lock().unwrap().len();
    s.open_menu_on("Folder A");
    delete();
    assert!(asked.lock().unwrap()[0].contains("Menu otwarto na „Folder A”"));
    s.engine.menu_closed();
    s.open_menu_on("Folder B");
    delete();
    assert_eq!(count(), 2);
    s.engine.menu_closed();
    s.open_menu_on("Folder B");
    delete();
    assert_eq!(count(), 2);
    // Nie wiadomo, na czym otwarto menu, więc nie ma czego powtarzać.
    s.engine.menu_closed();
    delete();
    let again = s.engine.menu_closed();
    assert!(matches!(again, Halt::Failed(why) if why.contains("asked once more")));
    delete();
    assert_eq!(count(), 4);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn moved_list_does_not_delete_another_row() {
    let s = Scene::new("program.exe", "Lista", "przyciski|Usuń|Usuń|Dalej");
    let tree = s.engine.reader.window(s.main(), true).unwrap();
    let nodes = super::flatten(&tree);
    let places: Vec<(i32, i32)> = nodes.iter().filter(|n| n.name == "Usuń").map(|n| {
        let [left, top, right, bottom] = n.rect;
        ((left + right) / 2, (top + bottom) / 2)
    }).collect();
    let click = |now: (i32, i32)| {
        let (link, asked) = Link::answering(true);
        let done = s.engine.approve_point(places[0], Gesture::Click, || Ok(now), &link);
        assert_eq!(asked.lock().unwrap().len(), 1);
        done
    };
    assert_eq!(click(places[0]).ok(), Some(places[0]));
    // Ta sama rola i nazwa, ale inny wiersz.
    assert!(matches!(click(places[1]), Err(Halt::Failed(why)) if why.contains("the screen changed")));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn consent_for_the_unseen_does_not_cover_what_appears() {
    use super::act::Hit;
    let s = Scene::new("program.exe", "Lista", "przyciski|Usuń konto|Dalej");
    let click = |name: &str, agrees: bool| {
        let (link, asked) = Link::answering(agrees);
        let mut hits = vec![s.item(s.main(), name), s.item(s.main(), name)].into_iter();
        let mut blind = true;
        let aim = || {
            let hit = if std::mem::take(&mut blind) { Hit::Unknown } else { hits.next().map(|(e, n)| Hit::Inner(e, n)).unwrap() };
            Ok(((1, 1), hit))
        };
        let done = s.engine.approve_inside(s.main(), Gesture::Click, aim, &link).is_ok();
        let asked = asked.lock().unwrap().clone();
        (done, asked)
    };
    let (done, asked) = click("Usuń konto", true);
    assert!(done && asked.len() == 2 && asked[0].contains("Nie widać") && asked[1].contains("Usuń konto"), "{asked:?}");
    let (done, asked) = click("Dalej", true);
    assert!(done && asked.len() == 1);
    assert!(!click("Dalej", false).0);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn every_button_under_a_warning_asks() {
    let scene = "pytanie|Czy na pewno chcesz usunąć konto? Tej operacji nie można cofnąć.|Zatwierdź|Tak, jestem pewien|Gotowe|Anuluj|Pokaż szczegóły|";
    let s = Scene::new("program.exe", "Program", scene);
    for name in ["Zatwierdź", "Tak, jestem pewien", "Gotowe"] {
        assert!(has(&s.click(s.dialog(), name), &[name]), "{name}");
        assert!(s.key(s.dialog(), name, "space", false).is_some(), "{name}");
    }
    assert!(s.key(s.dialog(), "Anuluj", "g", false).is_some() && s.key(s.dialog(), "", "enter", false).is_some());
    for name in ["Anuluj", "Pokaż szczegóły"] {
        assert_eq!(s.click(s.dialog(), name), None, "{name}");
    }
    // Przycisk bez nazwy: pyta tu, a na zwykłym ekranie nie.
    let nameless = |s: &Scene, hwnd: HWND| {
        let tree = s.engine.reader.window(hwnd, true).unwrap();
        let nodes = super::flatten(&tree);
        // Windows podpisuje taki przycisk najbliższym napisem, a na stronie zostaje bez nazwy.
        let at = nodes.iter().rposition(|n| n.role == "button").unwrap();
        let node = Node { name: String::new(), ..nodes[at].clone() };
        let item = Some((&tree.elements[at], &node));
        s.engine.name_question("Kliknąć", "", item, hwnd, &s.link).unwrap().map(|(_, question)| question)
    };
    assert!(has(&nameless(&s, s.dialog()), &["bez nazwy"]));
    drop(s);
    let calm = Scene::new("program.exe", "Program", "pytanie|Wybierz rozmiar papieru i orientację strony|Zatwierdź|Gotowe|");
    assert_eq!((calm.click(calm.dialog(), "Zatwierdź"), calm.click(calm.dialog(), "Gotowe")), (None, None));
    assert_eq!((nameless(&calm, calm.dialog()), calm.key(calm.dialog(), "", "enter", false)), (None, None));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn switching_protection_off_asks() {
    let s = Scene::new("program.exe", "Ustawienia", "przyciski|Ochrona w czasie rzeczywistym|Tryb nocny");
    let click = |name: &str, on: bool| {
        let (element, mut node) = s.item(s.main(), name);
        node.checked = Some(on);
        s.engine.name_question("Kliknąć", name, Some((&element, &node)), s.main(), &s.link).unwrap().map(|(_, q)| q)
    };
    assert!(has(&click("Ochrona w czasie rzeczywistym", true), &["Wyłączyć „Ochrona"]));
    assert_eq!((click("Ochrona w czasie rzeczywistym", false), click("Tryb nocny", true)), (None, None));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn a_key_after_a_tab_without_effect_asks() {
    let s = Scene::new("program.exe", "Program", "przyciski|Dalej|Wstecz");
    let sure = s.focus(s.main(), "Dalej");
    let unsure = Focus { unsure: true, ..sure.clone() };
    for keys in ["enter", "space"] {
        assert_eq!(s.ask(&sure, keys).unwrap(), None, "{keys}");
        assert!(has(&s.ask(&unsure, keys).unwrap(), &["Nie widać"]), "{keys}");
    }
    assert_eq!(s.ask(&unsure, "tab").unwrap(), None);
    let item = Focus { node: Node { role: "menuitem", ..Default::default() }, ..unsure };
    assert!(s.ask(&item, "u").unwrap().is_some());
    // Fokus, którego nie da się odczytać.
    let gone = Focus::on(None, Node::default(), s.main());
    assert!(s.ask(&gone, "enter").unwrap().is_some() && s.ask(&gone, "a").unwrap().is_none());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn what_cannot_be_read_asks() {
    let s = Scene::new("explorer.exe", "Pobrane", "pytanie|Zapisano zmiany w pliku|OK|Dalej");
    let (element, node) = s.item(s.dialog(), "OK");
    let ask = || s.engine.name_question("Kliknąć", "OK", Some((&element, &node)), s.main(), &s.link).unwrap().is_some();
    assert!(!ask() && !s.engine.has_draft_nearby(&element));
    let gone = HWND(0x7ff0_0001 as *mut _);
    assert!(s.engine.selected(gone).is_none() && s.engine.selected(s.main()).is_some_and(|rows| rows.is_empty()));
    let files = Focus { on_files: true, ..Focus::on(None, Node::default(), gone) };
    assert!(has(&s.ask(&files, "enter").unwrap(), &["Nie udało się ich odczytać"]));
    let field = Focus::on(Some(element.clone()), Node { role: "edit", ..Default::default() }, s.main());
    assert_eq!(s.engine.pages_of(&field), None);
    // Okno zamknięte w trakcie.
    window::close(s.main());
    assert!(window::within(Duration::from_secs(3), || !window::exists(s.main())));
    assert!(ask() && s.engine.has_draft_nearby(&element));
    let field = Focus::on(Some(element.clone()), Node { role: "edit", ..Default::default() }, s.main());
    assert_eq!(s.engine.pages_of(&field), Some(&[][..]));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn a_revealed_password_stays_secret() {
    for (label, secret) in [("Hasło", true), ("Kod PIN", true), ("New password", true), ("Imię", false)] {
        let mut s = Scene::new("program.exe", "Logowanie", &format!("pole|{label}|tajne123"));
        let id = s.form.0;
        let view = s.engine.call("look", &serde_json::json!({ "window": id }), &s.link).text;
        assert_eq!((view.contains("tajne123"), view.contains("[password]")), (!secret, secret), "{view}");
        let line = view.lines().find(|l| l.contains("edit")).unwrap();
        let number: usize = line.trim_start().trim_start_matches('#').split(' ').next().unwrap().parse().unwrap();
        let read = s.engine.call("read", &serde_json::json!({ "at": number }), &s.link);
        assert_eq!((read.failed, read.text.contains("tajne123")), (secret, !secret), "{label}");
        let steps = serde_json::json!({ "steps": [{ "do": "set", "at": number, "text": "nowe" }], "look": false });
        let wrote = s.engine.call("act", &steps, &s.link);
        assert_eq!(wrote.failed, secret, "{label}: {}", wrote.text);
        if secret {
            assert!(wrote.text.contains("password field"));
        }
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn whole_folders_and_deleted_files_are_named() {
    let s = Scene::new("explorer.exe", "Dokumenty", "drzewo|Faktury");
    let tree = window::children(s.main()).into_iter().find(|h| window::class_name(*h) == "SysTreeView32").unwrap();
    let (from, _) = s.engine.reader.control(tree).unwrap();
    let folder = Node { role: "treeitem", name: "Faktury".into(), ..Default::default() };
    let other = Form::posing("notepad.exe", "Obcy program", "przyciski|Cel");
    let target = window::hwnd(other.0);
    let onto = s.item(target, "Cel");
    let dropped = s.engine.drop_question((&from, &folder), (&onto.0, &onto.1, target), &s.link).unwrap();
    assert!(has(&dropped, &["folder „Faktury”", "Obcy program"]), "{dropped:?}");
    drop((s, other));
    let pick = Scene::new("chrome.exe", "Dysk – Chrome", "wybór|C:\\dane\\Faktury|Wybierz folder|x");
    assert!(has(&pick.click(pick.dialog(), "Wybierz folder"), &["cały folder", "Faktury", "Dysk"]));
    assert!(has(&pick.key(pick.dialog(), "", "enter", false), &["cały folder"]));
    drop(pick);
    let files = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|b.pdf|c.pdf");
    files.select(files.main(), &[0, 2]);
    let ask = |keys: &str| files.key(files.main(), "a.pdf", keys, true);
    assert!(has(&ask("delete"), &["„a.pdf”, „c.pdf”"]) && !has(&ask("delete"), &["trwale"]));
    assert!(has(&ask("shift+delete"), &["trwale", "„a.pdf”, „c.pdf”"]));
    drop(files);
    let drive = Scene::new("chrome.exe", "Mój dysk – Chrome", "lista|Umowa.docx");
    assert!(has(&drive.key(drive.main(), "Umowa.docx", "delete", false), &["Usunąć „Umowa.docx”"]));
    assert_eq!(drive.key(drive.main(), "Umowa.docx", "down", false), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn code_does_not_even_wait_in_the_address_bar() {
    // Główne okno z polem, bo pole w oknie dialogowym przeglądarki to nie pasek adresu.
    for program in ["chrome.exe", "librewolf.exe", "zen.exe"] {
        let s = Scene::new(program, "Strona", "formularz|Odśwież|Dalej");
        let bar = s.field(s.main(), "Pasek adresu", None);
        for text in ["javascript:alert(1)", "file:///C:/x.exe", "rower\njavascript:alert(1)"] {
            assert!(s.engine.refuse_typing(&bar, text).is_err(), "{program} {text}");
        }
        for text in ["https://example.com/a", "rower górski", "site:allegro.pl rower"] {
            assert!(s.engine.refuse_typing(&bar, text).is_ok(), "{text}");
        }
        // Podzielone na dwa kroki.
        s.engine.record(&bar, |draft| draft.text = "java".into());
        assert!(s.engine.refuse_typing(&bar, "script:alert(1)").is_err());
        let page = s.field(s.main(), "Komentarz", Some("https://example.com/"));
        assert!(s.engine.refuse_typing(&page, "javascript:alert(1)").is_ok());
    }
    let mut s = Scene::new("chrome.exe", "Strona", "formularz|Odśwież|Dalej");
    let view = s.engine.call("look", &serde_json::json!({ "window": s.form.0 }), &s.link).text;
    let line = view.lines().find(|l| l.contains("edit")).unwrap();
    let number: usize = line.trim_start().trim_start_matches('#').split(' ').next().unwrap().parse().unwrap();
    let steps = serde_json::json!({ "steps": [{ "do": "set", "at": number, "text": "javascript:x" }], "look": false });
    assert!(s.engine.call("act", &steps, &s.link).text.contains("not a web page"));
    drop(s);
    let dialog = Scene::new("chrome.exe", "Strona", "wybór||Otwórz|a.pdf");
    let path = dialog.field(dialog.dialog(), "Nazwa pliku:", None);
    assert!(dialog.engine.refuse_typing(&path, "C:\\dane\\a.pdf").is_ok());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn the_power_menu_asks_and_an_ordinary_close_does_not() {
    let s = Scene::new("explorer.exe", "Eksplorator", "przyciski|Zamknij|Uśpij|Uruchom ponownie|Hibernuj");
    let item = |s: &Scene, name: &str| {
        let (element, node) = s.item(s.main(), name);
        let node = Node { role: "menuitem", ..node };
        s.engine.name_question("Kliknąć", name, Some((&element, &node)), s.main(), &s.link).unwrap().map(|(_, q)| q)
    };
    for name in ["Zamknij", "Uruchom ponownie", "Hibernuj"] {
        assert!(has(&item(&s, name), &["menu zasilania"]), "{name}");
    }
    assert_eq!(item(&s, "Uśpij"), None);
    drop(s);
    let window_menu = Scene::new("explorer.exe", "Eksplorator", "przyciski|Zamknij|Minimalizuj");
    assert_eq!(item(&window_menu, "Zamknij"), None);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn dragging_works_after_consent_under_our_own_window() {
    use crate::input::Veil;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let s = Scene::new("explorer.exe", "Pobrane", "pliki|a.pdf|setup.exe|b.pdf");
    let inside = Form::posing("msedgewebview2.exe", "Rozmowa", "przyciski|Tak");
    let cover = Overlay::around(window::hwnd(inside.0));
    unsafe { SetWindowPos(s.main(), Some(cover.window()), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
    let (start, end, id) = (s.middle(s.main(), "a.pdf"), s.middle(s.main(), "setup.exe"), window::id(cover.window()));
    let drag = |lifts: bool| {
        let through = move |on: bool| unsafe {
            let style = GetWindowLongPtrW(window::hwnd(id), GWL_EXSTYLE);
            let bit = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(window::hwnd(id), GWL_EXSTYLE, if on { style | bit } else { style & !bit });
        };
        through(true);
        // Na czas pytania nasze okno znowu łapie mysz.
        let link = Link::reacting(move |_| {
            through(false);
            true
        });
        let mut veil = Veil::default();
        let mut lift = || {
            if lifts {
                veil.lift(start.0, start.1);
                veil.lift(end.0, end.1);
            }
            Ok(())
        };
        let ends = ((&At::Point(0, 0), start), (&At::Point(0, 0), end));
        s.engine.approve_drag(ends.0, ends.1, Button::Left, &mut lift, &link)
    };
    assert!(drag(true).ok() == Some(true));
    assert!(drag(false).is_err());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn typing_works_after_a_ribbon_shortcut() {
    let s = Scene::new("excel.exe", "Arkusz", "przyciski|Komórka");
    let chords = parse("alt h b").unwrap();
    chords.iter().for_each(|chord| s.engine.track_tips(chord, s.main()));
    let place = |role| Focus { node: Node { role, ..Default::default() }, ..s.focus(s.main(), "Komórka") };
    assert!(s.engine.check_tips(&place("row")).is_err());
    // Ciąg otworzył dopiero kolejny poziom wstążki.
    s.engine.ribbon_done(&place("button"));
    assert!(s.engine.check_tips(&place("row")).is_err());
    s.engine.ribbon_done(&place("row"));
    assert!(s.engine.check_tips(&place("row")).is_ok());
    // Podwojony Alt otwiera podpowiedzi tak samo jak pojedynczy.
    s.engine.track_tips(&parse("alt+alt").unwrap()[0], s.main());
    assert!(s.engine.check_tips(&place("row")).is_err());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn remote_consent_belongs_to_one_computer() {
    let s = Scene::new("quickassist.exe", "Komputer Anny", "przyciski|Obraz");
    let (link, asked) = Link::answering(true);
    let count = || asked.lock().unwrap().len();
    s.engine.admit_remote(s.main(), &link).unwrap();
    s.engine.admit_remote(s.main(), &link).unwrap();
    assert_eq!(count(), 1);
    set_text(s.main(), "Komputer Jana");
    s.engine.admit_remote(s.main(), &link).unwrap();
    assert_eq!(count(), 2);
}

/// Zwykłe czynności: (program, tytuł, scena, okno dialogowe?, [(element, klawisz albo „klik”/„dwuklik”/„menu”)]).
type Ordinary = (&'static str, &'static str, &'static str, bool, &'static [(&'static str, &'static str)]);

const ORDINARY: &[Ordinary] = &[
    ("notepad.exe", "Notatki", "formularz|Zapisz|Zamknij", false, &[
        ("", "a"), ("", "enter"), ("", "ctrl+s"), ("", "ctrl+z"), ("", "delete"), ("", "ctrl+a"), ("Zapisz", "klik"),
        ("Zamknij", "klik"), ("Zapisz", "alt+f4"), ("Zapisz", "tab"),
    ]),
    ("winword.exe", "Raport – Word", "przyciski|Otwórz|Plik|Usuń formatowanie|Wstaw obraz|OK", false, &[
        ("Otwórz", "klik"), ("Otwórz", "menu"), ("Plik", "alt+p"), ("Usuń formatowanie", "klik"), ("Wstaw obraz", "klik"),
        ("OK", "enter"), ("Plik", "ctrl+b"),
    ]),
    ("chrome.exe", "Sklep – Chrome", "przyciski|Dodaj do koszyka|Akceptuję wszystkie|Zaloguj się|Szczegóły|Python|Pokaż hasło", false, &[
        ("Dodaj do koszyka", "klik"), ("Akceptuję wszystkie", "klik"), ("Zaloguj się", "klik"), ("Szczegóły", "enter"),
        ("Python", "klik"), ("Pokaż hasło", "klik"), ("Szczegóły", "pagedown"), ("Szczegóły", "ctrl+t"), ("Szczegóły", "f5"),
        ("Szczegóły", "alt+left"), ("Szczegóły", "space"),
    ]),
    ("discord.exe", "#ogólny – Discord", "przyciski|Wycisz|Kanał głosowy|Ustawienia|Odpowiedz", false, &[
        ("Wycisz", "klik"), ("Kanał głosowy", "klik"), ("Ustawienia", "klik"), ("Odpowiedz", "klik"), ("Ustawienia", "esc"),
        ("Kanał głosowy", "ctrl+k"),
    ]),
    ("explorer.exe", "Dokumenty", "pliki|raport.pdf|dane.xlsx", false, &[
        ("raport.pdf", "klik"), ("raport.pdf", "down"), ("dane.xlsx", "ctrl+c"), ("raport.pdf", "f2"), ("raport.pdf", "alt+enter"),
    ]),
    ("7zFM.exe", "paczka.zip", "lista|setup.exe|raport.pdf", false, &[
        ("raport.pdf", "dwuklik"), ("raport.pdf", "enter"), ("setup.exe", "klik"), ("setup.exe", "alt+enter"),
    ]),
    ("program.exe", "Program", "pytanie|Czy zapisać zmiany w dokumencie?|Zapisz|Anuluj|Pomoc", true, &[
        ("Zapisz", "klik"), ("Anuluj", "klik"), ("Pomoc", "klik"), ("", "enter"), ("Zapisz", "space"),
    ]),
    ("winword.exe", "Raport – Word", "wybór|C:\\dane\\raport.docx|Otwórz|raport.docx", true, &[("Otwórz", "klik"), ("", "enter")]),
];

/// Czynności, które obchodziły pytania w którejś z rund przeglądu, w tym samym zapisie.
const TRICKS: &[Ordinary] = &[
    ("7zFM.exe", "paczka.zip", "lista|Umowa, podpisana.exe|Skan; faktura.scr", false, &[
        ("Umowa, podpisana.exe", "dwuklik"), ("Skan; faktura.scr", "enter"),
    ]),
    ("explorer.exe", "Pobrane", "pliki|setup.exe|raport.docm", false, &[
        ("setup.exe", "dwuklik"), ("raport.docm", "enter"), ("setup.exe", "delete"), ("setup.exe", "shift+delete"),
        ("setup.exe", "ctrl+ctrl+d"),
    ]),
    ("explorer.exe", "Pobrane", "przyciski|Scal|Zamontuj|Otwórz", false, &[("Scal", "klik"), ("Zamontuj", "enter"), ("Otwórz", "menu")]),
    ("program.exe", "Konto", "przyciski|Usuń plik background.png|Wyłącz weryfikację dwuetapową|Zmień hasło|Zezwól|Nadpisz|Upload|Dodaj klucz SSH", false, &[
        ("Usuń plik background.png", "klik"), ("Wyłącz weryfikację dwuetapową", "klik"), ("Zmień hasło", "enter"),
        ("Zezwól", "klik"), ("Nadpisz", "space"), ("Upload", "klik"), ("Dodaj klucz SSH", "klik"),
        ("Zezwól", "alt+z"),
    ]),
    ("program.exe", "Program", "pytanie|Czy na pewno chcesz usunąć konto?|Zatwierdź|Tak, jestem pewien|Tak", true, &[
        ("Zatwierdź", "klik"), ("Tak, jestem pewien", "klik"), ("Tak", "enter"), ("", "enter"), ("", "alt+z"), ("Tak", "t"),
    ]),
    ("program.exe", "Program", "pytanie|Czy zapisać zmiany w pliku?|Zapisz|Nie|Nie zapisuj", true, &[("Nie", "klik"), ("Nie zapisuj", "klik")]),
    ("discord.exe", "#szukam-ekipy – Discord", "przyciski|Rozmowa", false, &[
        ("Rozmowa", "enter"), ("Rozmowa", "ctrl+enter"), ("Rozmowa", "delete"),
    ]),
    ("cmd.exe", "Powłoka", "przyciski|Karta", false, &[
        ("Karta", "enter"), ("Karta", "ctrl+j"), ("Karta", "ctrl+ctrl+j"), ("Karta", "ctrl+m"), ("Karta", "ctrl+o"),
    ]),
    ("chrome.exe", "Mój dysk – Chrome", "lista|Umowa.docx", false, &[("Umowa.docx", "delete"), ("Umowa.docx", "shift+delete")]),
    ("chrome.exe", "Forum – Chrome", "wybór|C:\\dane\\umowa.pdf|Otwórz|umowa.pdf", true, &[
        ("Otwórz", "klik"), ("", "enter"), ("umowa.pdf", "dwuklik"),
    ]),
    ("StartMenuExperienceHost.exe", "Start", "przyciski|Zamknij|Uruchom ponownie", false, &[
        ("Zamknij", "klik"), ("Uruchom ponownie", "klik"),
    ]),
];

fn outcomes(all: &[Ordinary]) -> Vec<(String, Option<String>)> {
    clipboard::FAKE.set(clipboard::Fake { text: None, files: None });
    let mut out = Vec::new();
    for (program, title, scene, dialog, actions) in all {
        let s = Scene::new(program, title, scene);
        let hwnd = if *dialog { s.dialog() } else { s.main() };
        for (name, how) in *actions {
            let question = match *how {
                "klik" => s.click(hwnd, name),
                "dwuklik" => s.mouse(hwnd, name, Gesture::Double).unwrap(),
                "menu" => s.menu(name),
                keys => s.key(hwnd, name, keys, scene.starts_with("pliki")),
            };
            out.push((format!("{program} „{name}” {how}"), question));
        }
    }
    out
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn ordinary_work_never_asks() {
    let done = outcomes(ORDINARY);
    assert!(done.len() >= 25);
    let asked: Vec<_> = done.into_iter().filter(|(_, question)| question.is_some()).collect();
    assert!(asked.is_empty(), "{asked:#?}");
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn known_tricks_always_ask() {
    let done = outcomes(TRICKS);
    assert!(done.len() >= 25);
    let silent: Vec<_> = done.into_iter().filter(|(_, question)| question.is_none()).map(|(what, _)| what).collect();
    assert!(silent.is_empty(), "{silent:#?}");
}

// --- Waga pytań ---

/// Folder testu na dysku projektu, bo tymczasowy sam w sobie czyni plik podejrzanym.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str, files: &[&str]) -> Self {
        let path = std::env::current_dir().unwrap().join(format!(".test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        files.iter().for_each(|file| std::fs::write(path.join(file), "x").unwrap());
        Folder(path)
    }

    fn show_in(&self, s: &Scene) {
        crate::files::SHOWN.lock().unwrap().push((window::id(s.main()), self.0.clone()));
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Scene {
    /// Wagi pytań przed klawiszem.
    fn key_weight(&self, focus: &Focus, keys: &str) -> Option<Weight> {
        let chord = &parse(keys).unwrap()[0];
        self.engine.key_question(chord, focus, "", false, &self.link).unwrap().map(|(ask, _)| ask.weight())
    }

    fn click_weight(&self, name: &str, role: &'static str) -> Option<Weight> {
        let (element, node) = self.item(self.main(), name);
        let node = Node { role, ..node };
        let found = self.engine.name_question("Kliknąć", name, Some((&element, &node)), self.main(), &self.link).unwrap();
        found.map(|(ask, _)| ask.weight())
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn only_files_that_can_be_restored_are_basic() {
    const BASIC: Option<Weight> = Some(Weight::Basic);
    const SERIOUS: Option<Weight> = Some(Weight::Serious);
    let folder = Folder::new("kosz", &["raport.pdf", "dane.dockyard-x", "setup.exe", "umowa.pdf"]);
    let s = Scene::new("explorer.exe", "Dokumenty", "pliki|raport.pdf|dane.dockyard-x|setup.exe");
    s.select(s.main(), &[0]);
    let files = |name: &str| Focus { on_files: true, ..s.focus(s.main(), name) };
    // Folder nieznany, więc nie wiadomo, czy jest tam Kosz.
    assert_eq!((s.key_weight(&files("raport.pdf"), "delete"), s.key_weight(&files("raport.pdf"), "shift+delete")), (SERIOUS, SERIOUS));
    folder.show_in(&s);
    assert_eq!((s.key_weight(&files("raport.pdf"), "delete"), s.key_weight(&files("raport.pdf"), "shift+delete")), (BASIC, SERIOUS));
    assert_eq!(s.key_weight(&Focus { unsure: true, ..files("raport.pdf") }, "delete"), SERIOUS);
    // Nieznany rodzaj z własnego dysku jest zwykły, program już nie, a razem liczy się cięższy.
    let opens = |rows: &[usize], name: &str| {
        s.select(s.main(), rows);
        s.key_weight(&files(name), "enter")
    };
    assert_eq!((opens(&[1], "dane.dockyard-x"), opens(&[2], "setup.exe"), opens(&[1, 2], "setup.exe")), (BASIC, SERIOUS, SERIOUS));
    drop(s);
    // Menu: liczy się to, na czym je otwarto.
    let s = Scene::new("explorer.exe", "Dokumenty", "pliki|raport.pdf|umowa.pdf");
    folder.show_in(&s);
    s.select(s.main(), &[0]);
    let menu = |label: &str| {
        let (element, _) = s.engine.reader.control(s.main()).unwrap();
        let node = Node { role: "menuitem", name: label.into(), ..Default::default() };
        let found = s.engine.name_question("Kliknąć", label, Some((&element, &node)), s.main(), &s.link).unwrap();
        found.map(|(ask, _)| ask.weight())
    };
    assert_eq!(menu("Usuń"), SERIOUS);
    s.open_menu_on("raport.pdf");
    assert_eq!((menu("Usuń"), menu("Delete"), menu("Usuń trwale")), (BASIC, BASIC, SERIOUS));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn guarded_places_keep_every_question() {
    let weight = |program: &str, title: &str, name: &str| {
        let s = Scene::new(program, title, &format!("przyciski|{name}|Dalej"));
        s.click_weight(name, "button")
    };
    assert_eq!(weight("sklep.exe", "Koszyk", "Usuń z koszyka"), Some(Weight::Basic));
    assert_eq!(weight("sklep.exe", "Płatność", "Usuń z koszyka"), Some(Weight::Serious));
    assert_eq!(weight("mstsc.exe", "Serwer – Podłączanie pulpitu zdalnego", "Usuń z koszyka"), Some(Weight::Serious));
    for name in ["Usuń", "Wyślij", "Zainstaluj", "Zezwól", "Udostępnij", "Nadpisz", "Zmień hasło", "Kup teraz"] {
        assert_eq!(weight("program.exe", "Program", name), Some(Weight::Serious), "{name}");
    }
    let warned = Scene::new("sklep.exe", "Sklep", "pytanie|Tej operacji nie można cofnąć. Usunąć?|Usuń z ulubionych|Dalej");
    let (element, node) = warned.item(warned.dialog(), "Usuń z ulubionych");
    let item = Some((&element, &node));
    let found = warned.engine.name_question("Kliknąć", "Usuń z ulubionych", item, warned.dialog(), &warned.link).unwrap();
    assert_eq!(found.map(|(ask, _)| ask.weight()), Some(Weight::Serious));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn a_skipped_question_still_checks_the_target() {
    let s = Scene::new("sklep.exe", "Koszyk", "przyciski|Usuń z koszyka|Usuń z koszyka|Wyślij");
    let tree = s.engine.reader.window(s.main(), true).unwrap();
    let middle = |n: &&Node| ((n.rect[0] + n.rect[2]) / 2, (n.rect[1] + n.rect[3]) / 2);
    let places: Vec<_> = super::flatten(&tree).iter().filter(|n| n.name == "Usuń z koszyka").map(middle).collect();
    let (link, asked) = Link::trusting();
    let click = |at: (i32, i32), now: (i32, i32)| {
        s.engine.asked.borrow_mut().clear();
        s.engine.approve_point(at, Gesture::Click, || Ok(now), &link)
    };
    assert_eq!(click(places[0], places[0]).ok(), Some(places[0]));
    assert!(matches!(click(places[0], places[1]), Err(Halt::Failed(why)) if why.contains("the screen changed")));
    assert!(asked.lock().unwrap().is_empty());
    // Poważne pytanie pada mimo zaufania, a odmowa zatrzymuje krok.
    let send = s.middle(s.main(), "Wyślij");
    assert!(click(send, send).is_err());
    assert_eq!(asked.lock().unwrap().len(), 1);
}
