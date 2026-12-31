//! Wspólne operacje na oknach i monitorach.

use serde::{Deserialize, Serialize};
use std::{mem::size_of, sync::Mutex, thread, time::Duration};
use windows::{
    core::{BOOL, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, TRUE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{
                CombineRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
                MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, RGN_OR, SetWindowRgn,
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
                KEYEVENTF_KEYUP, VIRTUAL_KEY,
            },
            WindowsAndMessaging::{
                CreateIconFromResourceEx, EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
                SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindowAsync,
                GA_ROOTOWNER, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_ASYNCWINDOWPOS,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WindowFromPoint, SW_RESTORE,
                SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, WM_SETICON, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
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

/// Okno działa znowu na całej swojej powierzchni.
pub fn unclip(hwnd: HWND) {
    unsafe { SetWindowRgn(hwnd, None, true) };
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

/// Tu powstaje okno, które dopiero dostanie swoje miejsce. Leży poza wszystkimi monitorami.
pub const AWAY: RECT = RECT { left: -20000, top: -20000, right: -19000, bottom: -19400 };

pub fn set_title(hwnd: HWND, title: &str) {
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(title)) };
}

/// Ikona okna w Alt+Tab i na pasku Windows. Zostaje do końca programu, bo okno może po nią sięgnąć w każdej chwili, więc każda powstaje raz.
pub fn set_icon(hwnd: HWND, png: &'static [u8]) {
    static MADE: Mutex<Vec<(usize, i32, isize)>> = Mutex::new(Vec::new());
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        let (side, mut made) = (unsafe { GetSystemMetrics(metric) }, MADE.lock().unwrap());
        let known = made.iter().find(|(from, size, _)| (*from, *size) == (png.as_ptr() as usize, side)).map(|(.., icon)| *icon);
        let icon = known.or_else(|| {
            let icon = unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, side, side, LR_DEFAULTCOLOR) }.ok()?.0 as isize;
            made.push((png.as_ptr() as usize, side, icon));
            Some(icon)
        });
        drop(made);
        if let Some(icon) = icon {
            unsafe { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon))) };
        }
    }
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
/// Program robi to także bez kliknięcia w nasze okno, na przykład po klawiszu, więc puste zdarzenie myszy przenosi to prawo na nas.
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
    
    use windows::{
        core::w,
        Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, ShowWindow, WS_POPUP},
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
}
