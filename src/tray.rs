//! Zasobnik systemowy we własnym pasku.
//!
//! Programy wysyłają swoje ikony (`Shell_NotifyIcon`) do okna klasy `Shell_TrayWnd`. Wystawiamy
//! własne okno tej klasy przed systemowym, zapamiętujemy ikony i przekazujemy każdy komunikat
//! Eksploratorowi. Dzięki temu po wyjściu z programu zasobnik Windows jest nadal aktualny,
//! a powiadomienia działają bez zmian.

use crate::{config::Store, native, shell, win};
use serde::Serialize;
use std::{
    slice,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{AppHandle, Manager};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW,
            FindWindowW, GetCursorPos, GetMessageW, GetWindowRect, IsWindow, PostMessageW,
            RegisterClassW, RegisterWindowMessageW, SendMessageTimeoutW, SendNotifyMessageW,
            SetTimer, SetWindowPos, HICON, HWND_BOTTOM, HWND_BROADCAST, HWND_TOPMOST, MSG,
            SMTO_ABORTIFHUNG, SWP_NOACTIVATE, WINDOW_EX_STYLE, WM_COMMAND, WM_CONTEXTMENU,
            WM_COPYDATA, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WM_USER, WNDCLASSW, WS_CHILD, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_POPUP,
        },
    },
};

const TIMER_MS: u32 = 250;
const NIN_SELECT: u32 = WM_USER;
/// Tyle najdłużej czekamy na Eksploratora. Ktoś mógł go w ogóle nie uruchamiać.
const EXPLORER: Duration = Duration::from_secs(60);

#[derive(Clone)]
struct TrayIcon {
    id: String,
    hwnd: isize,
    uid: u32,
    callback: u32,
    version: u32,
    hidden: bool,
    tip: String,
    image: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct TrayView {
    pub id: String,
    pub tip: String,
    pub image: String,
}

#[derive(Default)]
pub struct Tray(Mutex<Vec<TrayIcon>>);

impl Tray {
    pub fn view(&self) -> Vec<TrayView> {
        let icons = self.0.lock().unwrap();
        let shown = icons.iter().filter(|i| !i.hidden);
        shown
            .filter_map(|i| {
                Some(TrayView { id: i.id.clone(), tip: i.tip.clone(), image: i.image.clone()? })
            })
            .collect()
    }
}

/// Procedura okna nie dostaje kontekstu, a program ma tylko jedno takie okno.
static APP: OnceLock<AppHandle> = OnceLock::new();

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    thread::spawn(|| {
        // Przy logowaniu bywamy przed Eksploratorem. Okno tej klasy ma najpierw postawić on: po nim poznaje, że pulpit już jest.
        let since = Instant::now();
        while native::bars().is_empty() && since.elapsed() < EXPLORER {
            thread::sleep(Duration::from_millis(50));
        }
        if let Err(e) = unsafe { host() } {
            eprintln!("zasobnik: {e}");
        }
    });
}

unsafe fn host() -> windows::core::Result<()> {
    let module = GetModuleHandleW(None)?.into();
    for class in [w!("Shell_TrayWnd"), w!("TrayNotifyWnd")] {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module,
            lpszClassName: class,
            ..Default::default()
        });
    }
    let create = |class: PCWSTR, ex: WINDOW_EX_STYLE, style, parent: Option<HWND>| {
        CreateWindowExW(ex, class, None, style, 0, 0, 0, 0, parent, None, Some(module), None)
    };
    let hwnd = create(w!("Shell_TrayWnd"), WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP, None)?;
    // Część programów szuka tego okna, żeby ustawić przy nim swoje menu.
    create(w!("TrayNotifyWnd"), WINDOW_EX_STYLE::default(), WS_CHILD, Some(hwnd))?;
    SetTimer(Some(hwnd), 1, TIMER_MS, None);

    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        DispatchMessageW(&message);
    }
    Ok(())
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            let copy = &*(l.0 as *const COPYDATASTRUCT);
            let answer = forward(msg, w, l);
            if copy.dwData == 1 && !copy.lpData.is_null() {
                let bytes = slice::from_raw_parts(copy.lpData as *const u8, copy.cbData as usize);
                // Eksplorator odrzuca powtórne dodanie ikony; dla programu liczy się nasza odpowiedź.
                if Notice::parse(bytes).is_some_and(apply) {
                    return LRESULT(1);
                }
            }
            answer
        }
        WM_TIMER => {
            keep_in_front(hwnd);
            prune();
            LRESULT(0)
        }
        WM_COMMAND => forward(msg, w, l),
        _ if (WM_USER..0x8000).contains(&msg) => forward(msg, w, l),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe fn forward(msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let mut answer = 0usize;
    if let Some(system) = native::bars().first() {
        SendMessageTimeoutW(*system, msg, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    LRESULT(answer as isize)
}

/// Programy trafiają do pierwszego okna klasy `Shell_TrayWnd`, więc nasze musi być na wierzchu.
/// Gdy użytkownik wróci do paska systemowego, ustępujemy mu miejsca.
unsafe fn keep_in_front(hwnd: HWND) {
    let Some(app) = APP.get() else { return };
    let Some(system) = native::bars().first().copied() else { return };
    let wanted = app.state::<Store>().peek(|config| config.replace_taskbar);
    let in_front = FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|first| first == hwnd);
    // Ten sam prostokąt co pasek systemowy: programy pytają o niego, żeby ustawić swoje okienka.
    let (mut theirs, mut ours) = (RECT::default(), RECT::default());
    let _ = GetWindowRect(system, &mut theirs);
    let _ = GetWindowRect(hwnd, &mut ours);
    if wanted != in_front || theirs != ours {
        let order = if wanted { HWND_TOPMOST } else { HWND_BOTTOM };
        let (width, height) = (theirs.right - theirs.left, theirs.bottom - theirs.top);
        let flags = SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, Some(order), theirs.left, theirs.top, width, height, flags);
    }

    static ASKED: AtomicBool = AtomicBool::new(false);
    if wanted != ASKED.swap(wanted, Relaxed) && wanted {
        // Prośba do działających programów, żeby wysłały swoje ikony jeszcze raz.
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
    }
}

/// Usuwa ikony programów, które zniknęły bez pożegnania.
fn prune() {
    let Some(app) = APP.get() else { return };
    let tray = app.state::<Tray>();
    let mut icons = tray.0.lock().unwrap();
    let before = icons.len();
    icons.retain(|i| unsafe { IsWindow(Some(HWND(i.hwnd as _))) }.as_bool());
    let changed = icons.len() != before;
    drop(icons);
    if changed {
        publish(app);
    }
}

fn publish(app: &AppHandle) {
    let _ = app.emit("tray", app.state::<Tray>().view());
}

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;
const NIF_STATE: u32 = 0x8;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 0x1;

/// Treść komunikatu `Shell_NotifyIcon`.
#[derive(Debug, PartialEq)]
struct Notice {
    action: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    callback: u32,
    icon: isize,
    tip: String,
    state: u32,
    state_mask: u32,
    version: u32,
    guid: u128,
}

impl Notice {
    const SIGNATURE: u32 = 0x3475_3423;
    const LEN: usize = 960;

    /// Układ jest stały i niezależny od tego, czy program jest 32-, czy 64-bitowy:
    /// podpis, akcja, a od bajtu 8 struktura NOTIFYICONDATAW z 32-bitowymi uchwytami.
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::LEN {
            return None;
        }
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        // Uchwyty okien i ikon są 32-bitowe ze znakiem.
        let handle_at = |at: usize| u32_at(at) as i32 as isize;
        if u32_at(0) != Self::SIGNATURE {
            return None;
        }
        let tip: Vec<u16> = bytes[32..288]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect();
        Some(Self {
            action: u32_at(4),
            hwnd: handle_at(12),
            uid: u32_at(16),
            flags: u32_at(20),
            callback: u32_at(24),
            icon: handle_at(28),
            tip: String::from_utf16_lossy(&tip),
            state: u32_at(288),
            state_mask: u32_at(292),
            version: u32_at(808),
            guid: u128::from_le_bytes(bytes[944..960].try_into().unwrap()),
        })
    }

    fn id(&self) -> String {
        if self.flags & NIF_GUID != 0 {
            format!("{:032x}", self.guid)
        } else {
            format!("{}:{}", self.hwnd, self.uid)
        }
    }

    /// Dźwięk, sieć i zasilanie z Eksploratora: pasek pokazuje je po swojemu.
    fn is_builtin(&self) -> bool {
        // {7820AE73…75-23E3-4229-82C1-E41CB67D5B9C}
        let first = self.guid as u32;
        self.flags & NIF_GUID != 0 && (0x7820_AE73..=0x7820_AE75).contains(&first)
    }
}

/// Zwraca `true`, jeśli komunikat dotyczył ikony, którą pokazujemy.
fn apply(notice: Notice) -> bool {
    let Some(app) = APP.get() else { return false };
    if notice.is_builtin() {
        return false;
    }
    let tray = app.state::<Tray>();
    let mut icons = tray.0.lock().unwrap();
    let id = notice.id();
    let has = |flag: u32| notice.flags & flag != 0;
    // Program może dodać ikonę z GUID, a potem zmieniać ją już tylko przez okno i numer.
    let same = |i: &TrayIcon| !has(NIF_GUID) && i.hwnd == notice.hwnd && i.uid == notice.uid;
    let index = icons.iter().position(|i| i.id == id || same(i));

    match (notice.action, index) {
        (NIM_DELETE, Some(i)) => {
            icons.remove(i);
        }
        (NIM_SETVERSION, Some(i)) => icons[i].version = notice.version,
        (NIM_ADD | NIM_MODIFY, _) => {
            let i = match index {
                Some(i) => i,
                // Zmiana nieznanej ikony: program nie zareagował na prośbę o ponowne dodanie.
                None if notice.action == NIM_ADD || has(NIF_ICON) => {
                    icons.push(TrayIcon {
                        id,
                        hwnd: notice.hwnd,
                        uid: notice.uid,
                        callback: 0,
                        version: 0,
                        hidden: false,
                        tip: String::new(),
                        image: None,
                    });
                    icons.len() - 1
                }
                None => return false,
            };
            let icon = &mut icons[i];
            if notice.hwnd != 0 {
                icon.hwnd = notice.hwnd;
                icon.uid = notice.uid;
            }
            if has(NIF_MESSAGE) {
                icon.callback = notice.callback;
            }
            if has(NIF_TIP) {
                icon.tip = notice.tip;
            }
            if has(NIF_STATE) && notice.state_mask & NIS_HIDDEN != 0 {
                icon.hidden = notice.state & NIS_HIDDEN != 0;
            }
            if has(NIF_ICON) {
                // Teraz albo nigdy: po powrocie z komunikatu program może usunąć ikonę.
                icon.image = shell::hicon_png(HICON(notice.icon as _)).map(|p| shell::data_uri(&p));
            }
        }
        _ => return false,
    }
    drop(icons);
    publish(app);
    true
}

/// Kiedy ostatnio kliknięto ikonę.
static CLICKED: Mutex<Option<Instant>> = Mutex::new(None);

/// Pierwsze kliknięcie często otwiera okno programu. Okienko z ikonami czeka wtedy z zamknięciem,
/// bo drugie kliknięcie z pary trafiłoby w to, co jest pod nim.
pub fn grace() -> Duration {
    let fresh = CLICKED.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(1));
    if fresh { Duration::from_millis(500) } else { Duration::ZERO }
}

/// Przekazuje kliknięcie właścicielowi ikony, w formacie zależnym od wersji, o którą prosił.
pub fn click(app: &AppHandle, id: &str, button: &str) {
    *CLICKED.lock().unwrap() = (button == "left").then(Instant::now);
    let tray = app.state::<Tray>();
    let icon = tray.0.lock().unwrap().iter().find(|i| i.id == id).cloned();
    let Some(icon) = icon.filter(|i| i.callback != 0) else { return };
    let hwnd = HWND(icon.hwnd as _);

    let mut events = match button {
        "right" => vec![WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP],
        "double" => vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        _ => vec![WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP],
    };
    if icon.version >= 3 {
        match button {
            "right" => events.push(WM_CONTEXTMENU),
            "double" => {}
            _ => events.push(NIN_SELECT),
        }
    }

    // Bez prawa do pierwszego planu menu programu nie zamknęłoby się po kliknięciu obok.
    win::claim_foreground();
    let mut at = POINT::default();
    unsafe {
        let _ = AllowSetForegroundWindow(win::pid(hwnd));
        let _ = GetCursorPos(&mut at);
        for event in events {
            let (w, l) = if icon.version >= 4 {
                let point = (at.x as u16 as usize) | (at.y as u16 as usize) << 16;
                (point, event as usize | (icon.uid as u16 as usize) << 16)
            } else {
                (icon.uid as usize, event as usize)
            };
            let _ = PostMessageW(Some(hwnd), icon.callback, WPARAM(w), LPARAM(l as isize));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(action: u32, flags: u32) -> Vec<u8> {
        let mut b = vec![0u8; 964];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, Notice::SIGNATURE);
        put(4, action);
        put(12, 0xFFFF_0010);
        put(16, 7);
        put(20, flags);
        put(24, 0x8001);
        put(808, 4);
        put(944, 0x7820_AE74);
        for (i, c) in "Żółw".encode_utf16().enumerate() {
            b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        b
    }

    #[test]
    fn reads_icon_message() {
        let n = Notice::parse(&message(NIM_ADD, NIF_TIP | NIF_MESSAGE)).unwrap();
        assert_eq!((n.action, n.uid, n.callback, n.version), (NIM_ADD, 7, 0x8001, 4));
        assert_eq!(n.tip, "Żółw");
        assert_eq!(n.hwnd, 0xFFFF_0010u32 as i32 as isize);
        assert_eq!(n.id(), format!("{}:7", n.hwnd));
        assert!(!n.is_builtin());
    }

    #[test]
    fn recognises_builtin_icons_by_guid() {
        assert!(Notice::parse(&message(NIM_ADD, NIF_GUID)).unwrap().is_builtin());
    }

    #[test]
    fn rejects_foreign_or_short_data() {
        assert_eq!(Notice::parse(&[]), None);
        assert_eq!(Notice::parse(&vec![0u8; 964]), None);
        assert_eq!(Notice::parse(&message(NIM_ADD, 0)[..900]), None);
    }
}
