//! Wspólne operacje na oknach i monitorach.

use serde::{Deserialize, Serialize};
use std::{mem::size_of, thread, time::Duration};
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, TRUE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{
                ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
                MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, RGN_OR, SetWindowRgn,
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
                KEYEVENTF_KEYUP, VIRTUAL_KEY,
            },
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
                SetForegroundWindow, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, ShowWindowAsync,
                GA_ROOTOWNER, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_ASYNCWINDOWPOS,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WM_NCACTIVATE, SW_HIDE, WindowFromPoint, SW_RESTORE,
                SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
            },
        },
    },
};

pub struct Screen {
    pub monitor: RECT,
    pub work: RECT,
    pub scale: f64,
}

pub fn primary_screen() -> Option<Screen> {
    screen(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) })
}

pub fn screen_of(hwnd: HWND) -> Option<Screen> {
    screen(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}

pub fn screen_at(point: POINT) -> Option<Screen> {
    screen(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
}

/// Prostokąty wszystkich monitorów, także tych bez paska systemowego.
pub fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, area: *mut RECT, found: LPARAM) -> BOOL {
        (*(found.0 as *mut Vec<RECT>)).push(*area);
        TRUE
    }
    let mut found: Vec<RECT> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut found as *mut _ as isize)) };
    found
}

/// Lewy górny róg wnętrza okna na ekranie. Zewnętrzna krawędź to nie to samo: Windows dolicza do niej niewidoczną ramkę.
pub fn corner(hwnd: HWND) -> Option<POINT> {
    let mut corner = POINT::default();
    unsafe { !IsIconic(hwnd).as_bool() && ClientToScreen(hwnd, &mut corner).as_bool() }.then_some(corner)
}

fn screen(handle: HMONITOR) -> Option<Screen> {
    unsafe {
        let mut info =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(handle, &mut info).as_bool() {
            return None;
        }
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        Some(Screen { monitor: info.rcMonitor, work: info.rcWork, scale: x as f64 / 96.0 })
    }
}

pub fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn overlaps(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn encloses(outer: &RECT, inner: &RECT) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

pub fn ex_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

/// Najbliższe miejsce między `top` a `bottom` dla okna, które chce mieć wysokość `height`.
pub fn clear_of(now: &RECT, height: i32, top: i32, bottom: i32) -> RECT {
    let height = height.min(bottom - top);
    let top = now.top.min(bottom - height).max(top);
    RECT { top, bottom: top + height, ..*now }
}

pub fn rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok().map(|_| rect)
}

pub fn height(hwnd: HWND) -> i32 {
    rect(hwnd).map_or(0, |rect| rect.bottom - rect.top)
}

pub fn pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    String::from_utf16_lossy(&name[..len])
}

/// Pulpit i systemowe paski zadań.
pub fn is_shell_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Okna z innych pulpitów wirtualnych i uśpione aplikacje są „widoczne”, ale zakryte przez DWM.
pub fn is_cloaked(hwnd: HWND) -> bool {
    cloak(hwnd) != 0
}

/// Kto zakrył okno (bity `DWM_CLOAKED_*`); zero, gdy nikt.
pub fn cloak(hwnd: HWND) -> u32 {
    let mut cloaked = 0u32;
    let _ =
        unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4) };
    cloaked
}

/// Robi z okna nakładkę: nie zabiera fokusu i nie pokazuje się w Alt+Tab.
/// Style zmieniamy tylko tędy, bo `tao` trzyma własną kopię i by je nadpisywało.
pub fn make_overlay(hwnd: HWND, click_through: bool) {
    let mut style = ex_style(hwnd) | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0;
    if click_through {
        style |= (WS_EX_LAYERED | WS_EX_TRANSPARENT).0;
    }
    style &= !WS_EX_APPWINDOW.0;
    unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize) };
}

/// Okno bez ramki, które się przycina (`clip`), Windows uznaje za takie w starym stylu i przy każdej aktywacji
/// maluje na nim pasek tytułu z przyciskami, a widać go pod naszym przezroczystym tłem.
pub fn make_bare(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0 as isize;
    window.run_on_main_thread(move || bare(HWND(hwnd as _))) // wolno tylko z wątku okna
}

fn bare(hwnd: HWND) {
    let _ = unsafe { SetWindowSubclass(hwnd, Some(keep_bare), 1, 0) };
}

unsafe extern "system" fn keep_bare(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // Tak Windows sam sobie każe odmalować pasek tytułu i ramkę, np. po zmianie tytułu. Nie ma tego w dokumentacji.
    const DRAW_CAPTION: u32 = 0xAE;
    const DRAW_FRAME: u32 = 0xAF;
    match message {
        WM_NCACTIVATE => DefSubclassProc(hwnd, message, wparam, LPARAM(-1)), // -1: aktywuj, ale niczego nie maluj
        DRAW_CAPTION | DRAW_FRAME => LRESULT(0),
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

/// Przepuszczanie kliknięć wymaga obu flag naraz. Samo `LAYERED` też by je przepuszczało,
/// więc trzeba zdejmować je razem.
pub fn set_click_through(hwnd: HWND, on: bool) {
    let style = ex_style(hwnd);
    let bits = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0;
    let next = if on { style | bits } else { style & !bits };
    if next != style {
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize) };
    }
}

/// Okno, w którym człowiek teraz pracuje; dla okna dialogowego to, do którego ono należy.
pub fn front() -> HWND {
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) }
}

pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}

pub fn set_visible(hwnd: HWND, on: bool) {
    unsafe {
        if is_visible(hwnd) != on {
            let _ = ShowWindowAsync(hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

/// Pokazuje okno nad wszystkimi innymi „zawsze na wierzchu”, bez zabierania fokusu.
pub fn raise(hwnd: HWND) {
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
}

/// Czy nad tym oknem leży nasze własne, które zajmuje cały monitor. Menu i okienka są mniejsze, więc się nie liczą.
pub fn is_under_own(hwnd: HWND, monitor: &RECT) -> bool {
    let above = |hwnd: &HWND| unsafe { GetWindow(*hwnd, GW_HWNDPREV) }.ok().filter(|hwnd| !hwnd.is_invalid());
    let covers = |hwnd: HWND| {
        pid(hwnd) == std::process::id() && unsafe { IsWindowVisible(hwnd) }.as_bool() && rect(hwnd).is_some_and(|rect| encloses(&rect, monitor))
    };
    // Kolejność okien może się zmienić w trakcie, więc liczba kroków ma granicę.
    std::iter::successors(above(&hwnd), above).take(500).any(covers)
}

/// Kwadratowe okno ze środkiem w tym punkcie, nad wszystkimi innymi i bez zabierania fokusu.
pub fn show_at(hwnd: HWND, (x, y): (i32, i32), side: i32) {
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), x - side / 2, y - side / 2, side, side, flags) };
}

/// Czy pod tym punktem jest okno naszego programu.
pub fn is_ours_at(point: POINT) -> bool {
    pid(unsafe { WindowFromPoint(point) }) == std::process::id()
}

/// Okno działające tylko w podanych prostokątach (współrzędne ekranu); reszta jest dziurą.
pub fn place_parts(hwnd: HWND, parts: &[RECT]) {
    let bounds = parts.iter().fold(parts[0], |a, b| RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    });
    place(hwnd, &bounds);
    unsafe {
        let shape = CreateRectRgn(0, 0, 0, 0);
        for r in parts {
            let (x, y) = (bounds.left, bounds.top);
            let part = CreateRectRgn(r.left - x, r.top - y, r.right - x, r.bottom - y);
            CombineRgn(Some(shape), Some(shape), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        SetWindowRgn(hwnd, Some(shape), false); // region przechodzi na własność systemu
    }
}

/// Poza tym prostokątem (współrzędne okna) okna nie ma: nic nie rysuje i nie łapie myszy.
pub fn clip(hwnd: HWND, r: &RECT) {
    unsafe {
        let shape = CreateRectRgn(r.left, r.top, r.right, r.bottom);
        SetWindowRgn(hwnd, Some(shape), true); // region przechodzi na własność systemu
    }
}

pub fn place(hwnd: HWND, want: &RECT) {
    unsafe {
        let mut have = RECT::default();
        if GetWindowRect(hwnd, &mut have).is_ok() && have != *want {
            let (w, h) = (want.right - want.left, want.bottom - want.top);
            let top = Some(HWND_TOPMOST);
            let _ = SetWindowPos(hwnd, top, want.left, want.top, w, h, SWP_NOACTIVATE);
        }
    }
}

/// Schowanemu oknu zostawia jeden piksel, żeby jego strona nie trzymała w pamięci całego obrazu.
pub fn shrink(hwnd: HWND) {
    let mut have = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut have) }.is_ok() {
        place(hwnd, &RECT { right: have.left + 1, bottom: have.top + 1, ..have });
    }
}

/// Gdzie stoi zwykłe okno i czy zajmuje cały ekran.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

/// Miejsce okna po przywróceniu, także gdy jest teraz zmaksymalizowane albo zminimalizowane.
pub fn frame(hwnd: HWND) -> Option<Frame> {
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd, &mut place) }.ok()?;
    let shown = place.showCmd as i32;
    let returns = shown == SW_SHOWMINIMIZED.0 && place.flags.contains(WPF_RESTORETOMAXIMIZED);
    let RECT { left, top, right, bottom } = place.rcNormalPosition;
    Some(Frame { left, top, right, bottom, maximized: shown == SW_SHOWMAXIMIZED.0 || returns })
}

/// Ustawia schowane okno. Gdy monitora już nie ma, Windows sam przesuwa je na widoczny.
pub fn set_frame(hwnd: HWND, frame: &Frame) {
    let place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: SW_HIDE.0 as u32,
        rcNormalPosition: RECT { left: frame.left, top: frame.top, right: frame.right, bottom: frame.bottom },
        ..Default::default()
    };
    // Przy przejściu na monitor o innej skali Windows sam zmienia rozmiar, więc drugi raz ustawia go na nowo.
    for _ in 0..2 {
        let _ = unsafe { SetWindowPlacement(hwnd, &place) };
    }
}

/// Windows pozwala zmieniać okno pierwszoplanowe tylko procesowi, który ostatnio dostał wejście.
/// Kliknięcie trafia do procesu WebView2, więc puste zdarzenie myszy przenosi to prawo na nas.
pub fn claim_foreground() {
    if cfg!(test) {
        return; // próby nie zabierają człowiekowi klawiatury
    }
    let nudge = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0::default() };
    unsafe { SendInput(&[nudge], size_of::<INPUT>() as i32) };
}

/// Wyciąga okno na wierzch. Windows potrafi po cichu odmówić, dopóki nie przetworzy zdarzenia
/// z `claim_foreground`, więc sprawdzamy skutek i w razie potrzeby ponawiamy.
pub fn activate(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        for attempt in 0..12 {
            claim_foreground();
            let _ = SetForegroundWindow(hwnd);
            thread::sleep(Duration::from_millis(5 + attempt * 5));
            let front = GetForegroundWindow();
            // Okno dialogowe programu też oznacza sukces.
            if front == hwnd || GetAncestor(front, GA_ROOTOWNER) == hwnd || !IsWindow(Some(hwnd)).as_bool() {
                return;
            }
        }
    }
}

/// Jak `activate`, ale nie wyciąga okna, które jest zminimalizowane lub już nie istnieje.
pub fn activate_visible(hwnd: HWND) {
    if unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() } {
        activate(hwnd);
    }
}

/// Naciska i puszcza skrót klawiszowy, np. Win+A.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let event = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };
    let down = keys.iter().map(|k| event(*k, false));
    let up = keys.iter().rev().map(|k| event(*k, true));
    let events: Vec<INPUT> = down.chain(up).collect();
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

#[derive(Clone, Copy, PartialEq)]
pub enum Cover {
    Free,
    Window,
    Fullscreen,
}

struct Scan<'a> {
    area: &'a RECT,
    monitor: &'a RECT,
    result: Cover,
}

/// Sprawdza, co leży pod obszarem. Okna przychodzą od wierzchu, więc liczy się pierwsze trafione.
pub fn cover(area: &RECT, monitor: &RECT) -> Cover {
    let mut scan = Scan { area, monitor, result: Cover::Free };
    // EnumWindows zwraca błąd także wtedy, gdy sami przerwiemy wyliczanie.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut scan as *mut Scan as isize)) };
    scan.result
}

/// Czy to okno zajmuje cały monitor, jak gra albo film.
pub fn is_full(hwnd: HWND) -> bool {
    let (Some(rect), Some(screen)) = (app_window_rect(hwnd), screen_of(hwnd)) else { return false };
    encloses(&rect, &screen.monitor) && !is_maximized(hwnd)
}

/// Zmaksymalizowane okno z ramką to nie pełny ekran, nawet gdy sięga krawędzi monitora.
fn is_maximized(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 && IsZoomed(hwnd).as_bool() }
}

unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
    let scan = &mut *(param.0 as *mut Scan);
    let Some(rect) = app_window_rect(hwnd) else { return TRUE };
    // Okna „zawsze na wierzchu” to zwykle nakładki, nie powód do chowania się.
    let style = ex_style(hwnd);
    let topmost = style & WS_EX_TOPMOST.0 != 0;
    let overlay = topmost && style & WS_EX_LAYERED.0 != 0 && GetForegroundWindow() != hwnd;
    let fullscreen = encloses(&rect, scan.monitor) && !is_maximized(hwnd) && !overlay;
    if fullscreen || (!topmost && overlaps(&rect, scan.area)) {
        scan.result = if fullscreen { Cover::Fullscreen } else { Cover::Window };
        return BOOL(0);
    }
    TRUE
}

/// Prostokąt okna, o ile to widoczne okno aplikacji, a nie element powłoki albo nakładka.
fn app_window_rect(hwnd: HWND) -> Option<RECT> {
    let overlay = (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0;
    unsafe {
        if !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || ex_style(hwnd) & overlay != 0
            || (pid(hwnd) == std::process::id() && !crate::is_app_window(hwnd))
            || is_cloaked(hwnd)
            || is_shell_class(&class_name(hwnd))
        {
            return None;
        }
        let mut rect = RECT::default();
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut rect as *mut _ as _, size)
            .ok()
            .map(|_| rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use windows::{
        core::w,
        Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SendMessageW, ShowWindow, WINDOW_EX_STYLE, WM_NCPAINT, WNDCLASSW, WS_POPUP},
    };

    /// Okna stoją poza ekranem i nie biorą fokusu.
    #[test]
    fn finds_our_own_full_screen_window_above() {
        let make = |side| unsafe {
            CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, -9000, -9000, side, side, None, None, None, None).unwrap()
        };
        let show = |hwnd| unsafe { _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let monitor = RECT { left: -9000, top: -9000, right: -8900, bottom: -8900 };
        let (dock, small, full) = (make(50), make(50), make(100)); // nowe okno staje nad starszymi
        show(dock);
        show(small);
        assert!(!is_under_own(dock, &monitor)); // duże jest jeszcze schowane
        show(full);
        assert!(is_under_own(dock, &monitor));
        assert!(!is_under_own(full, &monitor));
        for hwnd in [dock, small, full] {
            unsafe { DestroyWindow(hwnd) }.unwrap();
        }
    }

    #[test]
    fn window_moves_only_as_far_as_it_must() {
        let at = |top, bottom| RECT { left: 700, top, right: 1800, bottom };
        let above_bar = at(762, 1392);
        assert_eq!(clear_of(&above_bar, 630, 32, 1354), at(724, 1354)); // pasek poszedł na górę, a na dole wyrósł dok
        assert_eq!(clear_of(&at(724, 1354), 630, 0, 1392), at(724, 1354)); // powrót: nic nie przeszkadza
        assert_eq!(clear_of(&at(0, 630), 630, 32, 1354), at(32, 662));
        assert_eq!(clear_of(&at(0, 630), 630, 32, 500), at(32, 500)); // niski ekran
    }

    thread_local!(static HEARD: RefCell<Vec<(u32, usize, isize)>> = const { RefCell::new(Vec::new()) });

    unsafe extern "system" fn listener(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        HEARD.with_borrow_mut(|heard| heard.push((message, wparam.0, lparam.0)));
        DefWindowProcW(hwnd, message, wparam, lparam)
    }

    /// To te wiadomości malują pasek tytułu. Zwykłe odmalowanie musi przejść: bez niego Windows
    /// maluje pasek także na oknie, którego nikt nie przyciął.
    #[test]
    fn windows_is_never_asked_to_draw_a_title_bar() {
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(listener), lpszClassName: w!("DockyardFrameTest"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class.lpszClassName, w!(""), WS_CAPTION, 0, 0, 300, 200, None, None, None, None).unwrap();
            bare(hwnd);
            HEARD.take();
            for (message, wparam) in [(WM_NCACTIVATE, 1), (0xAE, 8), (0xAF, 0), (WM_NCPAINT, 1), (WM_NCACTIVATE, 0)] {
                SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(0)));
            }
            let ours = |(message, ..): &(u32, usize, isize)| [WM_NCACTIVATE, 0xAE, 0xAF, WM_NCPAINT].contains(message);
            let heard: Vec<_> = HEARD.take().into_iter().filter(ours).collect();
            let _ = DestroyWindow(hwnd);
            assert_eq!(heard, [(WM_NCACTIVATE, 1, -1), (WM_NCPAINT, 1, 0), (WM_NCACTIVATE, 0, -1)]);
        }
    }
}
