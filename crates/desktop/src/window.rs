//! Okna innych programów: lista, wybór, przełączanie i sprawdzanie, czy wolno nimi sterować.

use crate::{risk, view::fold};
use std::{
    ffi::c_void,
    mem::size_of,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, BOOL, PWSTR},
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, RECT, TRUE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST},
        },
        Security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
            },
            StationsAndDesktops::{
                CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_CONTROL_FLAGS,
                DESKTOP_READOBJECTS, UOI_NAME,
            },
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        UI::WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GetAncestor, GetClassNameW, GetDlgItem, GetForegroundWindow, GetGUIThreadInfo,
            GetLastActivePopup, GetParent, GetPropW, GetWindow, GetWindowLongPtrW, GetWindowRect,
            GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
            PostMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindowAsync, ES_MULTILINE, GA_ROOT,
            GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GWL_EXSTYLE, GWL_STYLE, GW_OWNER,
            SHOW_WINDOW_CMD, SMTO_ABORTIFHUNG, SW_RESTORE,
            WM_CLOSE, WM_GETTEXT, WM_NULL, WM_USER, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        },
    },
};

pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

pub fn id(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

pub fn pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub const OWN: &str = "this is Dockyard's own window, which cannot be read or controlled this way; use the `dockyard` tool";

/// Okno Dockyard: naszego procesu, jego WebView2 albo należące do takiego okna. Agent nie może ich
/// ruszać, bo sam zatwierdzałby sobie pytania o zgodę i zmieniał ich ustawienia.
pub fn is_own(hwnd: HWND) -> bool {
    let mine = |h: HWND| is_own_process(pid(h));
    mine(hwnd) || std::iter::successors(Some(root(hwnd)), |h| owner(*h).map(root)).take(20).any(mine)
}

/// Proces Dockyard albo rysujący wnętrze jej okien.
pub fn is_own_process(process: u32) -> bool {
    process == std::process::id() || is_own_webview(process)
}

/// WebView2 pokazuje menu i listy w oknach własnego procesu, uruchomionego przez nasz.
fn is_own_webview(process: u32) -> bool {
    let webview = exe_path(process).is_some_and(|path| path.to_lowercase().ends_with(r"\msedgewebview2.exe"));
    if !webview {
        return false;
    }
    let parents = parents();
    let mut at = process;
    for _ in 0..6 {
        let Some(parent) = parents.iter().find(|(child, _)| *child == at).map(|(_, parent)| *parent) else { break };
        if parent == std::process::id() {
            return true;
        }
        at = parent;
    }
    // Łańcuch rodziców bywa przerwany, ale wnętrze naszego okna zawsze rysuje ten sam proces.
    visible().into_iter().filter(|h| pid(*h) == std::process::id()).any(|h| children(h).into_iter().any(|c| pid(c) == process))
}

/// Wszystkie okna wewnątrz okna, na każdym poziomie.
pub fn children(hwnd: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        (*(param.0 as *mut Vec<HWND>)).push(hwnd);
        TRUE
    }
    let mut found: Vec<HWND> = Vec::new();
    let param = LPARAM(&mut found as *mut Vec<HWND> as isize);
    let _ = unsafe { EnumChildWindows(Some(hwnd), Some(collect), param) };
    found
}

/// Pary (proces, jego rodzic).
fn parents() -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            out.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

pub fn exists(hwnd: HWND) -> bool {
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

pub fn is_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

pub fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut text) } as usize;
    String::from_utf16_lossy(&text[..len])
}

pub fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    String::from_utf16_lossy(&name[..len])
}

/// Prostokąt widocznej części okna, bez niewidzialnej ramki do zmiany rozmiaru.
pub fn frame(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    let size = size_of::<RECT>() as u32;
    let slot = &mut rect as *mut RECT as *mut c_void;
    unsafe {
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, slot, size).is_err() {
            let _ = GetWindowRect(hwnd, &mut rect);
        }
    }
    rect
}

/// Program rysuje w innej skali niż monitor, na którym leży, a Windows go rozciąga.
pub fn scale_differs(hwnd: HWND, dpi: u32) -> bool {
    let (mut x, mut y) = (96, 96);
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    dpi != x
}

/// Pełna ścieżka programu, do którego należy okno.
pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let text = PWSTR(buffer.as_mut_ptr());
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, text, &mut len);
        let _ = CloseHandle(process);
        read.ok().map(|_| String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

pub fn program(hwnd: HWND) -> String {
    let path = exe_path(pid(hwnd)).unwrap_or_default();
    path.rsplit('\\').next().unwrap_or_default().to_owned()
}

/// Jedna linia opisu okna: ta sama w `windows` i na początku widoku.
pub fn describe(hwnd: HWND) -> String {
    let mut line = format!("{} \"{}\" {}", id(hwnd), title(hwnd), program(hwnd));
    if foreground() == Some(hwnd) {
        line += " [active]";
    }
    if is_minimized(hwnd) {
        line += " [minimized]";
    } else if unsafe { IsZoomed(hwnd).as_bool() } {
        line += " [maximized]";
    }
    line
}

pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

/// Widoczne okna najwyższego poziomu, od wierzchu.
pub fn visible() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() && !is_cloaked(hwnd) {
            (*(param.0 as *mut Vec<HWND>)).push(hwnd);
        }
        TRUE
    }
    let mut found: Vec<HWND> = Vec::new();
    let param = LPARAM(&mut found as *mut Vec<HWND> as isize);
    let _ = unsafe { EnumWindows(Some(collect), param) };
    found
}

/// Okna z innych pulpitów wirtualnych i uśpione aplikacje są „widoczne”, ale zakryte przez DWM.
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let slot = &mut cloaked as *mut u32 as *mut c_void;
    let _ = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, slot, 4) };
    cloaked != 0
}

/// Okna aplikacji z paska zadań, od wierzchu, bez okien Dockyard.
pub fn list() -> Vec<HWND> {
    visible().into_iter().filter(|h| is_app_window(*h)).collect()
}

fn is_app_window(hwnd: HWND) -> bool {
    let class = class_name(hwnd);
    let shell = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
    if shell || title(hwnd).is_empty() || empty(&frame(hwnd)) {
        return false;
    }
    if is_own(hwnd) {
        return false;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let skipped = style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0;
        (style & WS_EX_APPWINDOW.0 != 0 || (owner(hwnd).is_none() && !skipped))
            && GetPropW(hwnd, w!("ITaskList_Deleted")).is_invalid()
    }
}

pub fn empty(r: &RECT) -> bool {
    r.right <= r.left || r.bottom <= r.top
}

pub fn owner(hwnd: HWND) -> Option<HWND> {
    unsafe { GetWindow(hwnd, GW_OWNER).ok().filter(|o| !o.is_invalid()) }
}

/// Okno na końcu łańcucha właścicieli; dla menu i dialogu to okno, do którego należą.
pub fn main_owner(mut hwnd: HWND) -> HWND {
    while let Some(next) = owner(hwnd) {
        hwnd = next;
    }
    hwnd
}

/// Windows uznaje okno za zawieszone dopiero po 5 s, więc sprawdzamy też, czy odpowie teraz.
pub fn is_hung(hwnd: HWND) -> bool {
    unsafe {
        IsHungAppWindow(hwnd).as_bool()
            || SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1_000, None).0 == 0
    }
}

pub fn is_browser(hwnd: HWND) -> bool {
    crate::browsers::is_browser(&program(hwnd))
}

pub fn owned_by(mut hwnd: HWND, target: HWND) -> bool {
    while let Some(next) = owner(hwnd) {
        if next == target {
            return true;
        }
        hwnd = next;
    }
    false
}

/// Menu, listy rozwijane i okna dialogowe należące do okna. To osobne okna najwyższego poziomu.
pub fn popups(target: HWND) -> Vec<HWND> {
    let process = pid(target);
    let belongs = |h: HWND| {
        let class = class_name(h);
        let noise = class.starts_with("tooltips_") || matches!(class.as_str(), "SysShadow" | "IME" | "MSCTFIME UI");
        let menu = matches!(class.as_str(), "#32768" | "ComboLBox");
        h != target && !noise && pid(h) == process && (menu || owned_by(h, target)) && !empty(&frame(h))
    };
    visible().into_iter().filter(|h| belongs(*h)).collect()
}

pub fn root(hwnd: HWND) -> HWND {
    let top = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if top.is_invalid() { hwnd } else { top }
}

pub fn foreground() -> Option<HWND> {
    Some(unsafe { GetForegroundWindow() }).filter(|h| !h.is_invalid()).map(root)
}

/// Okno, nad którym pracuje użytkownik. Gdy pisze akurat do agenta, na wierzchu jest nasze okno,
/// a chodzi mu o to pod spodem.
pub fn current() -> Option<HWND> {
    foreground()
        .filter(|h| !is_own(*h))
        .or_else(|| list().into_iter().find(|h| !is_minimized(*h)))
}

/// Okno o podanym id albo takie, którego tytuł lub program zawiera podany tekst.
pub fn find(wanted: &str) -> Result<HWND, String> {
    let wanted = wanted.trim();
    if let Ok(number) = wanted.parse::<isize>() {
        if exists(hwnd(number)) {
            return if is_own(hwnd(number)) { Err(OWN.into()) } else { Ok(hwnd(number)) };
        }
    }
    let windows = list();
    let needle = fold(wanted);
    let by_title = windows.iter().find(|h| fold(&title(**h)).contains(&needle));
    let found = by_title.or_else(|| windows.iter().find(|h| fold(&program(**h)).contains(&needle)));
    found.copied().ok_or_else(|| {
        if visible().into_iter().any(|h| is_own(h) && fold(&title(h)).contains(&needle)) {
            return OWN.into();
        }
        format!("No window matches \"{wanted}\". Open windows:\n{}", listing())
    })
}

pub fn listing() -> String {
    let lines: Vec<String> = list().into_iter().map(describe).collect();
    if lines.is_empty() { "(no open windows)".into() } else { lines.join("\n") }
}

/// Wysuwa okno na wierzch; `false`, gdy Windows na to nie pozwolił.
pub fn activate(target: HWND) -> bool {
    if cfg!(test) {
        return false; // testy nie zabierają fokusu
    }
    unsafe {
        if is_minimized(target) {
            let _ = ShowWindowAsync(target, SW_RESTORE);
        }
        // Gdy okno ma otwarty dialog modalny, fokus może dostać tylko on.
        let popup = GetLastActivePopup(target);
        let front = if IsWindowVisible(popup).as_bool() { popup } else { target };
        crate::input::claim_foreground();
        let _ = SetForegroundWindow(front);
        within(Duration::from_millis(500), || in_front(target))
    }
}

/// Czy klawisze trafią do tego okna albo do jego menu i dialogów.
pub fn in_front(target: HWND) -> bool {
    foreground().is_some_and(|front| front == target || owned_by(front, target))
}

pub fn show(target: HWND, how: SHOW_WINDOW_CMD) {
    let _ = unsafe { ShowWindowAsync(target, how) };
}

/// Prosi okno o zamknięcie, tak jak krzyżyk: program może jeszcze zapytać o zapis.
pub fn close(target: HWND) {
    let _ = unsafe { PostMessageW(Some(target), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Czeka krótko na warunek, odpytując co 10 ms.
pub fn within(limit: Duration, mut ready: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if ready() {
            return true;
        }
        if start.elapsed() > limit {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Przepuszcza kolejkę komunikatów okna: gdy odpowie, wcześniejsze kliknięcia ma już za sobą.
pub fn flush(target: HWND) {
    unsafe { SendMessageTimeoutW(target, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 250, None) };
}

/// Tani odcisk stanu: okno na wierzchu, fokus oraz okna i dialogi programu.
pub fn pulse(target: HWND) -> (isize, isize, Vec<(isize, [i32; 4])>) {
    let popups = popups(target).into_iter().map(|h| {
        let r = frame(h);
        (id(h), [r.left, r.top, r.right, r.bottom])
    });
    (foreground().map_or(0, id), id(focus_window()), popups.collect())
}

fn gui() -> GUITHREADINFO {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetGUIThreadInfo(0, &mut info) };
    info
}

/// Kontrolka Win32 z fokusem w oknie pierwszoplanowym.
pub fn focus_window() -> HWND {
    gui().hwndFocus
}

/// Otwarte jest klasyczne menu i to ono dostaje klawisze, choć fokus zostaje w oknie.
pub fn in_menu() -> bool {
    gui().flags.0 & (GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE).0 != 0
}

/// Klawisze trafiłyby teraz do okna Dockyard.
pub fn focus_is_own() -> bool {
    [foreground().unwrap_or_default(), focus_window()].into_iter().any(|h| !h.is_invalid() && is_own(h))
}

/// Okno „Uruchamianie” (Win+R). Pole polecenia ma w nim stały numer, niezależny od języka.
pub fn is_run_dialog(hwnd: HWND) -> bool {
    const COMMAND: i32 = 12_298;
    class_name(hwnd) == "#32770"
        && program(hwnd).eq_ignore_ascii_case("explorer.exe")
        && unsafe { GetDlgItem(Some(hwnd), COMMAND) }.is_ok()
}

/// Polecenie wpisane w oknie „Uruchamianie”.
pub fn run_command(hwnd: HWND) -> Option<String> {
    control(hwnd, 12_298).and_then(control_text)
}

fn control(hwnd: HWND, id: i32) -> Option<HWND> {
    unsafe { GetDlgItem(Some(hwnd), id) }.ok()
}

/// Tekst kontrolki cudzego programu, którego `GetWindowText` nie zwraca.
fn control_text(control: HWND) -> Option<String> {
    let mut text = [0u16; 2048];
    let (size, slot) = (WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize));
    let mut len = 0usize;
    let sent = unsafe { SendMessageTimeoutW(control, WM_GETTEXT, size, slot, SMTO_ABORTIFHUNG, 300, Some(&mut len)) };
    (sent.0 != 0).then(|| String::from_utf16_lossy(&text[..len.min(text.len())]))
}

/// Okno z pytaniem albo ustawieniami, a nie główne okno programu.
pub fn is_dialog(hwnd: HWND) -> bool {
    class_name(hwnd) == "#32770" || owner(hwnd).is_some()
}

/// Przycisk, który Enter naciska w klasycznym oknie dialogowym z każdego innego miejsca.
pub fn default_button(dialog: HWND) -> Option<HWND> {
    const GET_DEFAULT: u32 = WM_USER;
    const HAS_DEFAULT: usize = 0x534b;
    if class_name(dialog) != "#32770" {
        return None;
    }
    let mut answer = 0usize;
    let slot = Some(&mut answer as *mut usize);
    unsafe { SendMessageTimeoutW(dialog, GET_DEFAULT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 300, slot) };
    (answer >> 16 == HAS_DEFAULT).then(|| control(dialog, (answer & 0xffff) as i32)).flatten()
}

/// Systemowe okno wyboru pliku.
pub fn is_file_dialog(hwnd: HWND) -> bool {
    class_name(hwnd) == "#32770" && children(hwnd).into_iter().any(|c| class_name(c) == "SHELLDLL_DefView")
}

/// Nazwa wpisana w oknie wyboru pliku; pole ma stały numer, zależny tylko od rodzaju okna.
pub fn chosen_file(dialog: HWND) -> Option<String> {
    [1_148, 1_152].into_iter().find_map(|id| control(dialog, id).and_then(control_text)).filter(|t| !t.trim().is_empty())
}

/// Okno służy do zapisania pliku, a nie do jego wybrania.
pub fn saves_file(dialog: HWND) -> bool {
    let button = control(dialog, 1).and_then(control_text).map(|t| fold(&t).replace('&', "")).unwrap_or_default();
    button.starts_with("zapisz") || button.starts_with("save") // nazwy przycisków szukane w programie, bez tłumaczenia
}

/// Klasyczne pole na wiele wierszy.
pub fn has_many_lines(field: HWND) -> bool {
    !field.is_invalid()
        && class_name(field) == "Edit"
        && unsafe { GetWindowLongPtrW(field, GWL_STYLE) } as i32 & ES_MULTILINE != 0
}

/// Trwa zmiana nazwy pliku albo folderu na liście: Enter tylko ją zatwierdza.
pub fn renames(field: HWND) -> bool {
    let above = |class: &str| parents_of(field).any(|h| class_name(h) == class);
    class_name(field) == "Edit" && (above("SHELLDLL_DefView") || above("SysTreeView32"))
}

/// Okna, w których leży kontrolka, od najbliższego.
fn parents_of(field: HWND) -> impl Iterator<Item = HWND> {
    let parent = |h: HWND| unsafe { GetParent(h) }.ok().filter(|p| !p.is_invalid());
    std::iter::successors(parent(field), move |h| parent(*h)).take(20)
}

/// Fokus jest na liście plików (Eksplorator, pulpit, okno wyboru pliku), a nie np. na zmianie nazwy.
pub fn focus_on_files() -> bool {
    in_file_list(focus_window())
}

pub fn in_file_list(mut at: HWND) -> bool {
    if at.is_invalid() || class_name(at) == "Edit" {
        return false;
    }
    while !at.is_invalid() {
        if class_name(at) == "SHELLDLL_DefView" {
            return true;
        }
        at = unsafe { GetParent(at) }.unwrap_or_default();
    }
    false
}

/// Drzewo folderów w Eksploratorze albo oknie wyboru pliku: Delete usuwa w nim cały folder.
pub fn in_folder_tree(at: HWND) -> bool {
    let top = root(at);
    class_name(at) == "SysTreeView32" && (program(top).eq_ignore_ascii_case("explorer.exe") || is_file_dialog(top))
}

/// Pulpit albo pasek zadań: Alt+F4 otwiera na nich zamykanie systemu.
pub fn is_desktop(hwnd: HWND) -> bool {
    matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Okno ze wstążką Office.
pub fn has_ribbon(hwnd: HWND) -> bool {
    let ribbon = |h: HWND| matches!(class_name(h).as_str(), "NetUIHWND" | "UIRibbonCommandBarDock" | "UIRibbonDockTop");
    risk::has_ribbon(&program(hwnd)) || children(hwnd).into_iter().any(ribbon)
}

/// Kiedy ruszył proces okna, w jednostkach 100 ns od 1601 roku.
pub fn started(pid: u32) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let [created, exited, kernel, user] = &mut times;
        let read = GetProcessTimes(process, created, exited, kernel, user);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some((times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64)
}

/// Poziom, od którego proces ma prawa administratora.
const HIGH: u32 = 0x3000;

/// Powód, dla którego Windows nie dopuści nas do okna, albo `None`, gdy droga wolna.
pub fn blocked(target: Option<HWND>) -> Option<String> {
    if on_secure_desktop() {
        return Some("a UAC prompt or the lock screen is showing. Only the user can answer it; ask them to.".into());
    }
    let target = target?;
    if is_own(target) {
        return Some(OWN.into());
    }
    let higher = integrity(pid(target)).is_none_or(|level| level > own_integrity());
    higher.then(|| {
        format!(
            "\"{}\" ({}) runs as administrator, so Windows blocks reading and controlling it. Ask the user to do this part.",
            title(target),
            program(target)
        )
    })
}

/// Program z oknem działa jako administrator albo nie da się tego sprawdzić.
pub fn is_elevated(hwnd: HWND) -> bool {
    integrity(pid(hwnd)).is_none_or(|level| level >= HIGH)
}

/// Dockyard działa jako administrator, więc wszystko, co uruchomi, też dostanie takie prawa.
pub fn are_we_elevated() -> bool {
    own_integrity() >= HIGH
}

fn on_secure_desktop() -> bool {
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else {
            return true;
        };
        let mut name = [0u16; 64];
        let slot = Some(name.as_mut_ptr() as *mut c_void);
        let read = GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, slot, 128, None);
        let _ = CloseDesktop(desktop);
        let len = name.iter().position(|c| *c == 0).unwrap_or(0);
        read.is_ok() && String::from_utf16_lossy(&name[..len]) != "Default"
    }
}

fn own_integrity() -> u32 {
    unsafe { token_integrity(GetCurrentProcess()) }.unwrap_or(0)
}

/// Poziom uprawnień procesu; `None`, gdy Windows nie pozwala go nawet sprawdzić.
fn integrity(pid: u32) -> Option<u32> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let level = token_integrity(process);
        let _ = CloseHandle(process);
        level
    }
}

unsafe fn token_integrity(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut buffer = [0u64; 16]; // u64, bo struktura wymaga wyrównania do 8 bajtów
    let mut len = 0;
    let slot = Some(buffer.as_mut_ptr() as *mut c_void);
    let read = GetTokenInformation(token, TokenIntegrityLevel, slot, 128, &mut len);
    let _ = CloseHandle(token);
    read.ok()?;
    let sid = (*(buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
    let last = (*GetSidSubAuthorityCount(sid) as u32).checked_sub(1)?;
    Some(*GetSidSubAuthority(sid, last))
}

/// Okna, których dotyczy polecenie dla wszystkich naraz. Każde to id, tytuł i program. Wyjątek, który do niczego nie pasuje,
/// jest błędem: zamknęlibyśmy właśnie to okno, które miało zostać.
pub fn all_but(open: &[(isize, String, String)], except: &[String]) -> Result<Vec<isize>, String> {
    let spares = |wanted: &str, (id, title, program): &(isize, String, String)| {
        let needle = fold(wanted.trim());
        !needle.is_empty() && (needle == id.to_string() || fold(title).contains(&needle) || fold(program).contains(&needle))
    };
    if let Some(wanted) = except.iter().find(|wanted| !open.iter().any(|window| spares(wanted, window))) {
        return Err(format!("nothing was done, because no open window matches \"{wanted}\" from \"except\""));
    }
    Ok(open.iter().filter(|window| !except.iter().any(|wanted| spares(wanted, window))).map(|(id, ..)| *id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_windows_but_the_named_ones() {
        let open = [
            (11, "Umowa – Word", "WINWORD.EXE"),
            (12, "Żółta łódź - YouTube", "chrome.exe"),
            (13, "Poczta", "chrome.exe"),
            (14, "Kalkulator", "ApplicationFrameHost.exe"),
        ]
        .map(|(id, title, program)| (id, title.to_owned(), program.to_owned()));
        let but = |except: &[&str]| all_but(&open, &except.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>());
        assert_eq!(but(&[]), Ok(vec![11, 12, 13, 14]));
        assert_eq!(but(&["zolta lodz"]), Ok(vec![11, 13, 14]));
        assert_eq!(but(&["Chrome", "14"]), Ok(vec![11]));
        assert_eq!(but(&["word", "word"]), Ok(vec![12, 13, 14]));
        // Literówka nie może zamknąć tego, co miało zostać.
        assert!(but(&["chrome", "notatnik"]).unwrap_err().contains("notatnik"));
        assert!(but(&[""]).is_err() && but(&["1"]).is_err());
        assert_eq!(all_but(&[], &[]), Ok(vec![]));
    }

    #[test]
    fn own_process_has_medium_or_higher_integrity() {
        assert!(own_integrity() >= 0x1000);
        assert_eq!(integrity(std::process::id()), Some(own_integrity()));
    }
}
