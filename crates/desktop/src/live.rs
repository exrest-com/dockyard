//! Testy na prawdziwym oknie, które same tworzą: `cargo test -p desktop -- --ignored --nocapture`.
//! Okna leżą nad widocznym obszarem monitorów i nie są aktywowane, a mysz i klawiatura są w testach
//! wyłączone, więc nie przeszkadzają temu, kto pracuje przy komputerze. Formularz działa w osobnym
//! procesie, bo okien własnego procesu silnik nie rusza.

use crate::{
    engine::Front,
    input::Veil,
    link::{Apartment, Com, Link},
    tree::Reader,
    window, Desktop,
};
use agent_api::{Host, Output, Toolbox};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::channel,
        Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Direct3D9::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
    },
};

const SAVE: u16 = 1;
const DIALOG: u16 = 2;
const DELETE: u16 = 3;
const CLOSE: u16 = 4;
const COMBO: u16 = 13;
const LIST: u16 = 14;
const STATUS: i32 = 50;
/// Każe oknu przestać odpowiadać na 6 sekund.
const HANG: u32 = WM_APP + 1;
/// Tytuł okna dla procesu pomocniczego.
const TITLE: &str = "DOCKYARD_TEST_FORM";
/// Co proces pomocniczy ma pokazać zamiast formularza.
const SCENE: &str = "DOCKYARD_TEST_SCENE";
/// Tytuł zaczynający się tak oznacza puste okno zamiast formularza.
const GAME: &str = "Gra";
const GAME_3D: &str = "Gra 3D";

/// Suma identyfikatorów list, o których zmianie program się dowiedział.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);
/// Okna testowe dzielą ekran i liczniki, więc testy idą po kolei.
pub(crate) static TURN: Mutex<()> = Mutex::new(());

unsafe extern "system" fn proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match (message, w.0 as u16) {
        (WM_COMMAND, SAVE) => say(hwnd, &format!("Zapisano zmiany, listy: {}", CHOSEN.load(Ordering::SeqCst))),
        (WM_COMMAND, DIALOG) => modal(hwnd),
        (WM_COMMAND, DELETE) => say(hwnd, "Usunięto plik"),
        (WM_COMMAND, COMBO | LIST) if w.0 >> 16 == 1 => drop(CHOSEN.fetch_add(w.0 & 0xffff, Ordering::SeqCst)),
        (WM_COMMAND, CLOSE) => drop(DestroyWindow(hwnd)),
        (HANG, _) => thread::sleep(Duration::from_secs(6)),
        (WM_CLOSE, _) => drop(DestroyWindow(hwnd)),
        (WM_DESTROY, _) if GetWindow(hwnd, GW_OWNER).is_err() => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, message, w, l),
    }
    LRESULT(0)
}

unsafe fn say(hwnd: HWND, text: &str) {
    let _ = SetDlgItemTextW(hwnd, STATUS, &HSTRING::from(text));
}

/// Okno modalne z własną pętlą komunikatów: przycisk, który je otworzył, wraca dopiero po zamknięciu.
unsafe fn modal(owner: HWND) {
    let dialog = create(w!("DockyardTest"), "Pytanie", WS_POPUP | WS_CAPTION, [60, above_screens(120), 260, 120], Some(owner), 0);
    create(w!("BUTTON"), "Zamknij pytanie", WS_CHILD | WS_VISIBLE, [20, 20, 160, 30], Some(dialog), CLOSE);
    let _ = EnableWindow(owner, false);
    let _ = ShowWindow(dialog, SW_SHOWNOACTIVATE);
    let mut message = MSG::default();
    while IsWindow(Some(dialog)).as_bool() && GetMessageW(&mut message, None, 0, 0).as_bool() {
        DispatchMessageW(&message);
    }
    let _ = EnableWindow(owner, true);
}

unsafe fn create(class: PCWSTR, text: &str, style: WINDOW_STYLE, at: [i32; 4], parent: Option<HWND>, id: u16) -> HWND {
    let extended = if style.0 & WS_CHILD.0 != 0 { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW };
    let menu = (id != 0).then_some(HMENU(id as usize as *mut _));
    let text = HSTRING::from(text);
    let module = GetModuleHandleW(None).unwrap();
    CreateWindowExW(extended, class, &text, style, at[0], at[1], at[2], at[3], parent, menu, Some(module.into()), None)
        .unwrap()
}

/// Wysokość, na której okno testowe leży całe ponad wszystkimi monitorami.
fn above_screens(height: i32) -> i32 {
    unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) - height - 100 }
}

unsafe fn register() {
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: GetModuleHandleW(None).unwrap().into(),
        lpszClassName: w!("DockyardTest"),
        ..Default::default()
    };
    RegisterClassW(&class);
}

unsafe fn build(title: &str) -> HWND {
    register();
    let main = create(w!("DockyardTest"), title, WS_OVERLAPPEDWINDOW, [40, above_screens(420), 520, 420], None, 0);
    if title.starts_with(GAME) {
        return main;
    }
    let child = |class, text: &str, style: i32, at, id: i32| {
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
        create(class, text, style, at, Some(main), id as u16)
    };
    child(w!("BUTTON"), "Zapisz", BS_PUSHBUTTON, [10, 10, 100, 28], SAVE as i32);
    child(w!("BUTTON"), "Zapytaj", BS_PUSHBUTTON, [120, 10, 100, 28], DIALOG as i32);
    child(w!("BUTTON"), "Usuń plik", BS_PUSHBUTTON, [230, 10, 100, 28], DELETE as i32);
    child(w!("BUTTON"), "Zgoda", BS_AUTOCHECKBOX, [10, 45, 100, 24], 10);
    child(w!("STATIC"), "Imię", 0, [10, 78, 60, 20], 20);
    child(w!("EDIT"), "", WS_BORDER.0 as i32, [80, 75, 200, 24], 11);
    child(w!("STATIC"), "Hasło", 0, [10, 108, 60, 20], 21);
    child(w!("EDIT"), "tajne123", WS_BORDER.0 as i32 | ES_PASSWORD, [80, 105, 200, 24], 12);
    child(w!("STATIC"), "Kraj", 0, [10, 138, 60, 20], 22);
    let combo = child(w!("COMBOBOX"), "", CBS_DROPDOWNLIST | WS_VSCROLL.0 as i32, [80, 135, 200, 200], COMBO as i32);
    let list = child(w!("LISTBOX"), "", LBS_NOTIFY | (WS_VSCROLL | WS_BORDER).0 as i32, [10, 170, 270, 120], LIST as i32);
    child(w!("STATIC"), "Gotowe do pracy", 0, [10, 300, 300, 20], STATUS);
    let add = |hwnd, message, text: &str| {
        let text = HSTRING::from(text);
        SendMessageW(hwnd, message, None, Some(LPARAM(text.as_ptr() as isize)));
    };
    ["Polska", "Czechy", "Niemcy"].iter().for_each(|c| add(combo, CB_ADDSTRING, c));
    (1..=60).for_each(|i| add(list, LB_ADDSTRING, &format!("Pozycja {i}")));
    main
}

/// Okno z samymi przyciskami albo z listą plików i oknem dialogowym, udające cudze programy.
/// `scene` to rodzaj okna i jego napisy oddzielone kreskami.
unsafe fn build_scene(title: &str, scene: &str) -> HWND {
    register();
    let mut parts = scene.split('|');
    let kind = parts.next().unwrap_or_default();
    let texts: Vec<&str> = parts.collect();
    let main = create(w!("DockyardTest"), title, WS_OVERLAPPEDWINDOW, [40, above_screens(420), 520, 420], None, 0);
    let inside = WS_CHILD | WS_VISIBLE;
    let button = |parent, text: &str, i: usize, id| {
        create(w!("BUTTON"), text, inside, [10, 10 + 32 * i as i32, 300, 28], Some(parent), id)
    };
    // Lista, na której można zaznaczyć kilka pozycji.
    let many = inside | WINDOW_STYLE(LBS_EXTENDEDSEL as u32);
    let fill = |list, names: &[&str]| {
        for name in names {
            let name = HSTRING::from(*name);
            SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(name.as_ptr() as isize)));
        }
    };
    let files = |parent, names: &[&str]| {
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("SHELLDLL_DefView"), ..Default::default() };
        RegisterClassW(&class);
        let view = create(w!("SHELLDLL_DefView"), "", inside, [10, 100, 300, 160], Some(parent), 0);
        fill(create(w!("LISTBOX"), "", many, [0, 0, 280, 150], Some(view), LIST), names);
    };
    let dialog = |title: &str| {
        let style = WS_POPUP | WS_CAPTION | WS_VISIBLE;
        create(w!("#32770"), title, style, [60, above_screens(400), 420, 380], Some(main), 0)
    };
    match kind {
        "przyciski" => texts.iter().enumerate().for_each(|(i, text)| _ = button(main, text, i, 100 + i as u16)),
        "pliki" => files(main, &texts),
        // pozycje listy w zwykłym programie
        "lista" => fill(create(w!("LISTBOX"), "", many, [10, 100, 300, 150], Some(main), LIST), &texts),
        "drzewo" => {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("SysTreeView32"), ..Default::default() };
            RegisterClassW(&class);
            create(w!("SysTreeView32"), texts[0], inside, [10, 10, 200, 200], Some(main), 0);
        }
        // pole na wiele wierszy i przyciski obok
        "czat" => {
            let many = inside | WINDOW_STYLE((ES_MULTILINE | ES_WANTRETURN) as u32);
            create(w!("EDIT"), "", many, [10, 200, 300, 60], Some(main), 91);
            texts.iter().enumerate().for_each(|(i, text)| _ = button(main, text, i, 101 + i as u16));
        }
        // podpis pola i jego odsłonięta treść
        "pole" => {
            create(w!("STATIC"), texts[0], inside, [10, 10, 100, 20], Some(main), 90);
            create(w!("EDIT"), texts[1], inside, [120, 10, 200, 24], Some(main), 91);
        }
        // przycisk obok pola, przycisk dalej w formularzu
        "formularz" => {
            let group = create(w!("DockyardTest"), "Dane", inside, [10, 100, 400, 80], Some(main), 0);
            create(w!("EDIT"), "", inside, [10, 40, 300, 24], Some(group), 91);
            button(group, texts[0], 0, 101);
            button(main, texts[1], 0, 102);
        }
        // nazwa w polu, domyślny przycisk, pliki
        "wybór" => {
            let dialog = dialog("Otwieranie");
            create(w!("EDIT"), texts[0], inside, [10, 60, 300, 24], Some(dialog), 1_148);
            button(dialog, texts[1], 0, 1);
            files(dialog, &texts[2..]);
            SendMessageW(dialog, WM_USER + 1, Some(WPARAM(1)), None);
        }
        // treść, przyciski; pierwszy jest domyślny
        "pytanie" => {
            let dialog = dialog("Potwierdzenie");
            create(w!("STATIC"), texts[0], inside, [10, 200, 380, 40], Some(dialog), 90);
            texts[1..].iter().enumerate().for_each(|(i, text)| _ = button(dialog, text, i, 1 + i as u16));
            create(w!("EDIT"), "", inside, [10, 160, 300, 24], Some(dialog), 91);
            SendMessageW(dialog, WM_USER + 1, Some(WPARAM(1)), None);
        }
        other => panic!("nieznana scena {other}"),
    }
    main
}

unsafe fn pump() {
    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        DispatchMessageW(&message);
    }
}

/// Czerwony obraz z Direct3D 9, tak jak w starszych grach.
unsafe fn paint_3d(hwnd: HWND) -> IDirect3DDevice9 {
    let direct = Direct3DCreate9(D3D_SDK_VERSION).unwrap();
    let mut settings = D3DPRESENT_PARAMETERS {
        Windowed: true.into(),
        SwapEffect: D3DSWAPEFFECT_DISCARD,
        hDeviceWindow: hwnd,
        ..Default::default()
    };
    let mut device = None;
    let flags = D3DCREATE_SOFTWARE_VERTEXPROCESSING as u32;
    direct.CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, hwnd, flags, &mut settings, &mut device).unwrap();
    let device = device.unwrap();
    for _ in 0..3 {
        device.Clear(0, std::ptr::null(), D3DCLEAR_TARGET as u32, 0xffc0_2020, 1.0, 0).unwrap();
        device.Present(std::ptr::null(), std::ptr::null(), HWND::default(), std::ptr::null()).unwrap();
        thread::sleep(Duration::from_millis(30));
    }
    device
}

/// Proces pomocniczy: pokazuje okno i żyje, dopóki ktoś go nie zamknie. Bez zmiennej nic nie robi.
#[test]
#[ignore = "proces pomocniczy pozostałych testów"]
fn form_process() {
    let Ok(title) = std::env::var(TITLE) else { return };
    // Gdyby test padł bez sprzątania, okno i tak zniknie.
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(60));
        std::process::exit(1);
    });
    unsafe {
        let main = std::env::var(SCENE).map_or_else(|_| build(&title), |scene| build_scene(&title, &scene));
        let _ = ShowWindow(main, SW_SHOWNOACTIVATE);
        let _device = (title == GAME_3D).then(|| paint_3d(main));
        println!("\nokno={}", window::id(main));
        pump();
    }
}

/// Okno testowe w osobnym procesie; znika razem ze zmienną.
pub(crate) struct Form(pub isize, Child);

impl Form {
    fn show(title: &'static str) -> Self {
        Form::run(Command::new(std::env::current_exe().unwrap()).env(TITLE, title))
    }

    /// Okno programu o podanej nazwie, np. `chrome.exe`: to kopia testów pod tą nazwą.
    pub(crate) fn posing(program: &str, title: &str, scene: &str) -> Self {
        let folder = scenes();
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join(program);
        if !exe.exists() {
            std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        }
        Form::run(Command::new(exe).env(TITLE, title).env(SCENE, scene))
    }

    fn run(command: &mut Command) -> Self {
        command.args(["live::form_process", "--exact", "--ignored", "--nocapture"]);
        let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
        let id = lines.find_map(|line| line.strip_prefix("okno=").map(|id| id.trim().parse().unwrap())).unwrap();
        // Proces pisze jeszcze podsumowanie, więc ktoś musi je odbierać.
        thread::spawn(move || lines.for_each(drop));
        Form(id, child)
    }
}

impl Drop for Form {
    fn drop(&mut self) {
        window::close(window::hwnd(self.0));
        if !window::within(Duration::from_secs(8), || self.1.try_wait().is_ok_and(|done| done.is_some())) {
            let _ = self.1.kill();
        }
        let _ = self.1.wait();
        // Kopie programu testów. Windows zwalnia plik chwilę po zamknięciu programu, a używanego przez
        // inne okno sceny i tak nie skasuje.
        window::within(Duration::from_millis(500), || !scenes().exists() || std::fs::remove_dir_all(scenes()).is_ok());
    }
}

/// Okno naszego procesu, przezroczyste dla myszy, z cudzym oknem w środku: tak wygląda poświata Dockyard.
pub(crate) struct Overlay(isize, Option<thread::JoinHandle<()>>);

impl Overlay {
    pub(crate) fn around(inside: HWND) -> Self {
        let (tx, rx) = channel();
        let inside = window::id(inside);
        let ui = thread::spawn(move || unsafe {
            register();
            let main = create(w!("DockyardTest"), "Nakładka", WS_POPUP, [40, above_screens(420), 520, 420], None, 0);
            let style = GetWindowLongPtrW(main, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
            SetWindowLongPtrW(main, GWL_EXSTYLE, style);
            SetLayeredWindowAttributes(main, Default::default(), 1, LWA_ALPHA).unwrap();
            let inside = window::hwnd(inside);
            SetWindowLongPtrW(inside, GWL_STYLE, (WS_CHILD | WS_VISIBLE).0 as isize);
            SetParent(inside, Some(main)).unwrap();
            SetWindowPos(inside, None, 0, 0, 520, 420, SWP_NOACTIVATE | SWP_NOZORDER).unwrap();
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            SetWindowPos(main, Some(HWND_TOPMOST), 0, 0, 0, 0, flags).unwrap();
            tx.send(window::id(main)).unwrap();
            pump();
        });
        Overlay(rx.recv().unwrap(), Some(ui))
    }

    pub(crate) fn window(&self) -> HWND {
        window::hwnd(self.0)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        window::close(self.window());
        let _ = self.1.take().map(|ui| ui.join());
    }
}

fn scenes() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("dockyard-sceny-{}", std::process::id()))
}

#[derive(Default)]
struct Person {
    agrees: bool,
    stop: AtomicBool,
    asked: Mutex<Vec<String>>,
    /// Odpowiedzi i dotknięte miejsca, w kolejności.
    said: Mutex<Vec<String>>,
    touched: Mutex<Vec<[i32; 4]>>,
}

impl Host for Person {
    fn step(&self, _: &str) {}
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    fn confirm(&self, question: &str) -> bool {
        self.asked.lock().unwrap().push(question.to_owned());
        self.agrees
    }
    fn say(&self, text: &str) {
        self.said.lock().unwrap().push(text.to_owned());
    }
    fn touch(&self, place: [i32; 4]) {
        self.touched.lock().unwrap().push(place);
    }
}

struct Session {
    desktop: Desktop,
    person: Person,
    form: Form,
    front: Option<HWND>,
    _turn: MutexGuard<'static, ()>,
}

impl Session {
    fn start(title: &'static str) -> Self {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let front = window::foreground();
        let form = Form::show(title);
        Session { desktop: Desktop::new().unwrap(), person: Person::default(), form, front, _turn: turn }
    }

    fn call(&self, tool: &str, args: Value) -> Output {
        let start = Instant::now();
        let output = self.desktop.call(tool, &args, &self.person);
        println!("--- {tool} {args}: {} ms\n{}", start.elapsed().as_millis(), output.text);
        output
    }

    fn look(&self) -> String {
        self.call("look", json!({ "window": self.form.0 })).text
    }

    /// Nasze kroki nie mogły wyciągnąć okna testowego na wierzch.
    fn left_focus_alone(&self) -> bool {
        window::foreground() == self.front || window::foreground().is_none_or(|h| window::pid(h) != self.form.1.id())
    }
}

/// Numer elementu, którego linia zawiera podany tekst.
fn at(view: &str, text: &str) -> usize {
    let line = view.lines().find(|l| l.trim_start().starts_with('#') && l.contains(text));
    let line = line.unwrap_or_else(|| panic!("brak {text} w:\n{view}"));
    line.trim_start()[1..].split(' ').next().unwrap().parse().unwrap()
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn fills_a_form_in_one_call() {
    let s = Session::start("Formularz testowy");
    let view = s.look();
    assert!(view.contains("[password]") && !view.contains("tajne"), "{view}");
    let steps = json!({ "steps": [
        { "do": "set", "at": at(&view, "edit \"Imię\""), "text": "Zażółć gęślą jaźń" },
        { "do": "click", "at": at(&view, "\"Zgoda\"") },
        { "do": "select", "at": at(&view, "combo"), "option": "czechy" },
        { "do": "click", "at": at(&view, "\"Pozycja 3\"") },
        { "do": "click", "at": at(&view, "\"Zapisz\"") },
        { "do": "wait", "for": "Zapisano", "ms": 1000 }
    ]});
    let done = s.call("act", steps);
    assert!(!done.failed);
    for expected in ["= \"Zażółć gęślą jaźń\"", "\"Zgoda\" [checked]", "= \"Czechy\"", "\"Pozycja 3\" [selected]", "Zapisano zmiany, listy: 27"] {
        assert!(done.text.contains(expected), "brak: {expected}");
    }
    assert_eq!(s.person.touched.lock().unwrap().len(), 5);
    let field = s.call("read", json!({ "at": at(&done.text, "edit \"Imię\"") }));
    assert_eq!(field.text, "Zażółć gęślą jaźń");
    assert!(s.left_focus_alone());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn refuses_what_it_must_not_do() {
    let mut s = Session::start("Formularz ostrożny");
    let view = s.look();
    let (delete, password) = (at(&view, "\"Usuń plik\""), at(&view, "[password]"));

    let refused = s.call("act", json!({ "steps": [{ "do": "set", "at": password, "text": "x" }], "look": false }));
    assert!(refused.failed && refused.text.contains("password"));
    assert!(s.call("read", json!({ "at": password })).failed);

    let steps = json!({ "steps": [{ "do": "click", "at": delete }, { "do": "wait", "ms": 1 }], "look": false });
    let declined = s.call("act", steps);
    assert!(declined.failed && declined.text.contains("declined") && declined.text.contains("Steps done: 0"));
    assert!(!s.look().contains("Usunięto"));
    assert_eq!(s.person.asked.lock().unwrap().len(), 1);

    s.person.agrees = true;
    let steps = json!({ "steps": [{ "do": "click", "at": at(&s.look(), "\"Usuń plik\"") }] });
    assert!(s.call("act", steps).text.contains("Usunięto plik"));
    assert!(s.left_focus_alone());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn modal_window_does_not_block_the_engine() {
    let s = Session::start("Formularz z pytaniem");
    let view = s.look();
    let start = Instant::now();
    let opened = s.call("act", json!({ "steps": [{ "do": "click", "at": at(&view, "\"Zapytaj\"") }] }));
    assert!(!opened.failed && opened.text.contains("Zamknij pytanie"));
    assert!(start.elapsed() < Duration::from_millis(2_500));
    let closed = s.call("act", json!({ "steps": [{ "do": "click", "at": at(&opened.text, "Zamknij pytanie") }] }));
    assert!(!closed.failed && !closed.text.contains("Zamknij pytanie"));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn new_windows_are_followed_only_when_our_step_opened_them() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let forms = (Form::show("Okno robocze"), Form::show("Okno użytkownika"));
    let (working, other) = (window::hwnd(forms.0 .0), window::hwnd(forms.1 .0));
    let before = |front| Front { visible: Vec::new(), front: Some(front), presses: 0 };
    assert!(before(working).explains(other, working));
    assert!(before(other).explains(working, working));
    // Człowiek pracował gdzie indziej, więc nowe okno innego programu jest jego.
    assert!(!before(other).explains(other, working));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn old_numbers_never_hit_something_else() {
    let s = Session::start("Formularz numerowany");
    let old = at(&s.look(), "\"Zapisz\"");
    let view = s.look();
    let stale = s.call("act", json!({ "steps": [{ "do": "click", "at": old }], "look": false }));
    assert!(stale.failed && stale.text.contains(&format!("element #{old} already gone, look again")));

    // Element zmienił nazwę po obejrzeniu.
    let save = at(&view, "\"Zapisz\"");
    let text = LPARAM(w!("Wyślij").as_ptr() as isize);
    unsafe { SendDlgItemMessageW(window::hwnd(s.form.0), SAVE as i32, WM_SETTEXT, WPARAM(0), text) };
    let renamed = s.call("act", json!({ "steps": [{ "do": "click", "at": save }], "look": false }));
    assert!(renamed.failed && renamed.text.contains("already gone") && renamed.text.contains("Wyślij"));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn scrolls_a_list_without_the_mouse() {
    let s = Session::start("Formularz z listą");
    let view = s.look();
    assert!(!view.contains("Pozycja 40"));
    let list = at(&view, "list ");
    let down = s.call("act", json!({ "steps": [{ "do": "scroll", "at": list, "by": 100 }] }));
    assert!(!down.failed && down.text.contains("Pozycja 60"));
    let again = s.call("act", json!({ "steps": [{ "do": "scroll", "by": 1 }], "look": false }));
    assert!(again.text.contains("already at the bottom"));
    let found = s.call("look", json!({ "window": s.form.0, "find": "pozycja 7" }));
    assert!(found.text.contains("\"Pozycja 7\""));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn stops_within_a_moment() {
    let s = Session::start("Formularz przerywany");
    s.look();
    let start = Instant::now();
    let output = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            s.person.stop.store(true, Ordering::SeqCst);
        });
        s.call("act", json!({ "steps": [{ "do": "wait", "ms": 5000 }] }))
    });
    assert!(output.failed && output.text.contains("Stopped by the user after 0 of 1"));
    assert!(start.elapsed() < Duration::from_millis(300));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn screenshot_of_the_test_window() {
    let s = Session::start("Formularz do zrzutu");
    let shot = s.call("screenshot", json!({ "window": s.form.0 }));
    let image = shot.image.unwrap();
    assert_eq!(image.mime, "image/jpeg");
    assert!(image.bytes.starts_with(&[0xff, 0xd8]) && image.bytes.len() > 3_000);
    println!("{} bajtów", image.bytes.len());
    if let Ok(path) = std::env::var("DESKTOP_SHOT") {
        std::fs::write(path, image.bytes).unwrap();
    }
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn own_window_on_top_lets_the_mouse_through() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    // Zasłona w naszym procesie, cel w cudzym.
    let form = Form::show("Cel pod zasłoną");
    let target = window::hwnd(form.0);
    let (tx, rx) = channel();
    let ui = thread::spawn(move || unsafe {
        register();
        let cover = create(w!("DockyardTest"), "Zasłona", WS_POPUP, [100, above_screens(200), 60, 60], None, 0);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE;
        SetWindowPos(cover, Some(HWND_TOPMOST), 0, 0, 0, 0, flags).unwrap();
        tx.send(window::id(cover)).unwrap();
        pump();
    });
    let cover = window::hwnd(rx.recv().unwrap());
    let (x, y) = (130, above_screens(200) + 30);
    let top = || unsafe { window::root(WindowFromPoint(POINT { x, y })) };
    let style = || unsafe { GetWindowLongPtrW(cover, GWL_EXSTYLE) };
    // Windows nie zawsze pozwala procesowi w tle wejść na wierzch, więc to cel schodzi pod zasłonę.
    unsafe { SetWindowPos(target, Some(cover), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
    let original = style();
    assert_eq!(top(), cover);
    let mut veil = Veil::default();
    veil.lift(x, y);
    let through = top();
    drop(veil);
    let restored = (top(), style());
    // Pytanie zdejmuje zasłonę samo: kliknięcie człowieka w „Tak” nie może trafić w program pod spodem.
    let mut veil = Veil::default();
    veil.lift(x, y);
    Link::answering(true).0.confirm("Na pewno?".into(), crate::link::Weight::Serious).unwrap();
    let asked = (top(), style(), veil.is_up());
    drop(veil);
    // Krąg w miejscu kliknięcia: cały czas przezroczysty dla myszy, ale UI Automation mimo to go widzi.
    unsafe { SetWindowLongPtrW(cover, GWL_EXSTYLE, original | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize) };
    let _com = Com::new(Apartment::Multi);
    let seen = Reader::new().unwrap().at_point(x, y).map(|(element, _)| unsafe { element.CurrentProcessId() }.unwrap());
    window::close(cover);
    ui.join().unwrap();
    assert_eq!(through, target);
    assert_eq!(restored, (cover, original));
    assert_eq!(asked, (cover, original, false));
    assert_eq!(seen, Some(form.1.id() as i32));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn own_windows_are_out_of_reach() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (tx, rx) = channel();
    let ui = thread::spawn(move || unsafe {
        let main = build("Asystent testowy");
        // Zwykłe okno aplikacji, żeby na pewno pominęła je lista, a nie jego styl.
        SetWindowLongPtrW(main, GWL_EXSTYLE, WS_EX_APPWINDOW.0 as isize);
        let _ = ShowWindow(main, SW_SHOWNOACTIVATE);
        tx.send(window::id(main)).unwrap();
        pump();
    });
    let id = rx.recv().unwrap();
    let (desktop, person) = (Desktop::new().unwrap(), Person { agrees: true, ..Default::default() });
    let call = |tool: &str, args: Value| desktop.call(tool, &args, &person);
    let mut outputs = Vec::new();
    for wanted in [json!(id), json!("Asystent testowy")] {
        outputs.push(call("look", json!({ "window": wanted })));
        outputs.push(call("screenshot", json!({ "window": wanted })));
        for action in ["activate", "minimize", "maximize", "restore", "close"] {
            outputs.push(call("windows", json!({ "do": action, "id": wanted })));
        }
    }
    let listing = call("windows", json!({})).text;
    let alive = window::exists(window::hwnd(id)) && !window::is_minimized(window::hwnd(id));
    window::close(window::hwnd(id));
    ui.join().unwrap();
    for output in outputs {
        assert!(output.failed && output.text.contains("`dockyard`") && output.image.is_none(), "{}", output.text);
    }
    assert!(alive && !listing.contains("Asystent testowy"));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn plans_ahead_by_name() {
    let s = Session::start("Formularz po nazwach");
    s.look();
    let steps = json!({
        "steps": [
            { "do": "set", "on": "imie", "text": "Ala" },
            { "do": "select", "on": "kraj", "option": "niemcy" },
            { "do": "click", "on": "zapytaj" },
            { "do": "click", "on": "zamknij pytanie" },
            { "do": "click", "on": "zapisz" }
        ],
        "say": "Zapisuję."
    });
    let done = s.call("act", steps);
    assert!(!done.failed, "{}", done.text);
    for expected in ["Step 4: used button \"Zamknij pytanie\"", "= \"Ala\"", "= \"Niemcy\"", "Zapisano zmiany"] {
        assert!(done.text.contains(expected), "brak: {expected}");
    }
    assert_eq!(*s.person.said.lock().unwrap(), ["Zapisuję."]);

    // Zgoda dotyczy prawdziwej nazwy, a nie słów modelu.
    let declined = s.call("act", json!({ "steps": [{ "do": "click", "on": "plik" }], "say": "Gotowe." }));
    assert!(declined.failed && declined.text.contains("declined") && !declined.text.contains("Usunięto"));
    assert!(s.person.asked.lock().unwrap()[0].contains("Usuń plik"));

    let start = Instant::now();
    let missing = s.call("act", json!({ "steps": [{ "do": "click", "on": "drukuj" }], "look": false, "say": "Drukuję." }));
    assert!(missing.failed && missing.text.contains("\"drukuj\"") && missing.text.contains("\"Zapytaj\""));
    assert!(start.elapsed() > Duration::from_millis(2_900));
    assert_eq!(s.person.said.lock().unwrap().len(), 1);
    assert!(s.left_focus_alone());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn missing_text_at_the_end_is_not_a_failure() {
    let s = Session::start("Formularz z czekaniem");
    s.look();
    let wait = json!({ "do": "wait", "for": "Nie ma tego", "ms": 200 });
    let last = s.call("act", json!({ "steps": [wait], "say": "Jest." }));
    assert!(!last.failed && last.text.contains("did not appear") && last.text.contains("\"Zapisz\""));
    let middle = s.call("act", json!({ "steps": [wait, { "do": "click", "on": "Zapisz" }], "say": "Jest." }));
    assert!(middle.failed && !middle.text.contains("Zapisano"));
    assert!(s.person.said.lock().unwrap().is_empty());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn drag_asks_first_and_is_never_a_click() {
    let s = Session::start("Formularz do przeciągania");
    let view = s.look();
    let (save, delete) = (at(&view, "\"Zapisz\""), at(&view, "\"Usuń plik\""));
    let same = s.call("act", json!({ "steps": [{ "do": "drag", "at": delete, "to": delete }], "look": false }));
    assert!(same.failed && same.text.contains("same place"));
    for (from, to) in [(delete, save), (save, delete)] {
        let asked = s.call("act", json!({ "steps": [{ "do": "drag", "at": from, "to": to }], "look": false }));
        assert!(asked.failed && asked.text.contains("declined"), "{}", asked.text);
    }
    assert_eq!(s.person.asked.lock().unwrap().len(), 2);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn hung_window_does_not_block_the_engine() {
    let s = Session::start("Formularz zawieszony");
    unsafe { PostMessageW(Some(window::hwnd(s.form.0)), HANG, WPARAM(0), LPARAM(0)) }.unwrap();
    thread::sleep(Duration::from_millis(100));
    let start = Instant::now();
    let shot = s.call("screenshot", json!({ "window": s.form.0 }));
    assert!(shot.failed && shot.text.contains("does not respond"));
    assert!(start.elapsed() < Duration::from_millis(1_500));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn game_asks_once_for_the_whole_window() {
    let mut s = Session::start("Gra bez napisów");
    let view = s.look();
    assert!(view.contains("probably a game") && view.contains("screenshot"), "{view}");
    let hold = json!({ "steps": [{ "do": "hold", "keys": "w+shift", "ms": 300 }], "look": false });
    let declined = s.call("act", hold.clone());
    assert!(declined.failed && declined.text.contains("declined"));
    let question = "Pozwolić asystentowi sterować grą „Gra bez napisów”?";
    assert_eq!(*s.person.asked.lock().unwrap(), [question]);

    s.person.agrees = true;
    for steps in [hold, json!({ "steps": [{ "do": "type", "text": "a\n" }, { "do": "key", "keys": "delete" }], "look": false })] {
        // Dalej test nie pójdzie, bo nie wolno mu wyciągnąć okna na wierzch.
        assert!(s.call("act", steps).text.contains("could not bring"));
    }
    assert_eq!(s.person.asked.lock().unwrap().len(), 2);
    assert!(s.left_focus_alone());
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn returns_a_picture_instead_of_text() {
    let s = Session::start("Formularz na obrazie");
    s.look();
    let pause = json!({ "steps": [{ "do": "click", "on": "Zapisz" }], "picture": true });
    let done = s.call("act", pause);
    let image = done.image.expect("brak obrazu");
    assert!(!done.failed && done.text.contains("taken in") && !done.text.contains("edit"), "{}", done.text);
    assert!(image.bytes.starts_with(&[0xff, 0xd8]));
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn undrawn_direct3d_window_is_not_passed_off_as_a_picture() {
    let s = Session::start(GAME_3D);
    assert!(s.look().contains("probably a game"));
    let done = s.call("act", json!({ "steps": [{ "do": "wait", "ms": 1 }], "picture": true }));
    // Poza monitorami nie ma czego skopiować z ekranu, a PrintWindow daje tu samą biel zamiast czerwieni.
    assert!(!done.failed && done.image.is_none() && done.text.contains("no picture"), "{}", done.text);
    assert!(s.call("screenshot", json!({ "window": s.form.0 })).failed);
}

#[test]
#[ignore = "otwiera prawdziwe okno"]
fn repeats_steps_until_stopped_or_failed() {
    let s = Session::start("Formularz z powtórzeniami");
    s.look();
    let repeat = |times: u32, step: Value| json!({ "steps": [{ "do": "repeat", "times": times, "steps": [step] }], "look": false });
    let done = s.call("act", repeat(3, json!({ "do": "click", "on": "Zgoda" })));
    assert!(!done.failed && s.look().contains("\"Zgoda\" [checked]")); // nieparzyście
    let failed = s.call("act", repeat(3, json!({ "do": "click", "on": "Usuń plik" })));
    assert!(failed.failed && failed.text.contains("round 1 of 3, its step 1") && failed.text.contains("declined"));
    let start = Instant::now();
    let stopped = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            s.person.stop.store(true, Ordering::SeqCst);
        });
        s.call("act", repeat(50, json!({ "do": "wait", "ms": 1000 })))
    });
    assert!(stopped.failed && stopped.text.contains("Stopped by the user"));
    assert!(start.elapsed() < Duration::from_millis(300));
}
