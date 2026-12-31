//! Własny pasek zadań: po jednym oknie w miejscu każdego paska systemowego,
//! lista otwartych okien pogrupowana według aplikacji i stan dźwięku, sieci i baterii.

use crate::{
    autohide, bars, browsers,
    config::{Item, Store},
    edge::{self, Strip},
    glass, limits, look, music, native, notices, openbot, own,
    pill::{self, Pills},
    shell::{self, Com},
    style::Edge,
    win::{self, Cover, Screen},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{AppHandle, Manager};
use windows::{
    core::{w, BOOL, PWSTR},
    Networking::Connectivity::NetworkInformation,
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, TRUE, WPARAM},
        Media::Audio::{
            eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
            MMDeviceEnumerator,
        },
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::{
                DispatchMessageW, EnumWindows, GetAncestor, GetForegroundWindow, GetPropW, GetWindow,
                GetWindowTextW, IsWindowVisible, PeekMessageW, PostMessageW, MSG, PM_REMOVE, ShowWindowAsync,
                GA_ROOTOWNER, GW_OWNER, SW_MINIMIZE, WM_CLOSE, WS_EX_APPWINDOW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            },
        },
    },
};

const HEIGHT: f64 = 48.0; // gdy system nie rezerwuje miejsca na pasek
const TICK: Duration = Duration::from_millis(50);
const PING_EVERY: u32 = 20; // co sekundę
const GREET_EVERY: u32 = 3; // nowe okno pytamy częściej, bo na nie czeka cały pasek
const MISSED_LIMIT: u32 = 6; // po tylu sekundach ciszy wraca pasek systemowy
const GIVE_UP: u32 = 120;

#[derive(Clone, PartialEq, Serialize)]
pub struct Win {
    pub id: isize,
    pub title: String,
}

/// Jedna ikona na pasku: aplikacja i jej otwarte okna.
#[derive(Clone, PartialEq, Serialize)]
pub struct Group {
    pub target: String,
    pub name: String,
    pub windows: Vec<Win>,
    pub active: bool,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Status {
    volume: Option<u8>,
    muted: bool,
    network: &'static str,
    battery: Option<u8>,
    charging: bool,
}

#[derive(Default)]
pub struct Taskbar {
    pub groups: Mutex<Vec<Group>>,
    pub status: Mutex<Option<Status>>,
    /// Etykiety paneli, które odpowiedziały na ostatnie pytanie „żyjesz?”.
    pub alive: Mutex<HashSet<String>>,
    /// Etykiety paneli, które są teraz na ekranie.
    pub shown: Mutex<HashSet<String>>,
    /// Ostatnie aktywne okno innej aplikacji (HWND).
    last_active: Mutex<isize>,
    /// Nasz pasek jest na ekranie i stoi u góry.
    raised: AtomicBool,
    /// Ostatnia zmiana układu: jej numer i chwila, od której pasek może ruszyć na nowe miejsce.
    shift: Mutex<Shift>,
}

#[derive(Clone, Copy, Default)]
struct Shift {
    number: u32,
    from: Option<Instant>,
}

impl Taskbar {
    /// Zapowiada zmianę układu i zwraca jej numer. Pasek zostaje na miejscu do `depart`, a bez niego najwyżej kilka sekund.
    pub fn hold(&self) -> u32 {
        let mut shift = self.shift.lock().unwrap();
        *shift = Shift { number: shift.number + 1, from: Some(Instant::now() + Duration::from_secs(3)) };
        shift.number
    }

    /// Pasek rusza za `leave`, żeby zdążył zjechać z ekranu. Starsza zmiana nie popędza nowszej.
    pub fn depart(&self, number: u32, leave: Duration) {
        let mut shift = self.shift.lock().unwrap();
        if shift.number == number {
            shift.from = Some(Instant::now() + leave);
        }
    }

    /// Czy pasek czeka jeszcze na swoim miejscu, a jeśli już nie, to po której zmianie właśnie rusza.
    fn turn(&self, now: Instant) -> (bool, Option<u32>) {
        let mut shift = self.shift.lock().unwrap();
        if shift.from.is_some_and(|from| now < from) {
            return (true, None);
        }
        (false, shift.from.take().map(|_| shift.number))
    }

    /// Czy ogłoszona zmiana układu jeszcze czeka, aż pasek i dok zjadą z ekranu.
    pub fn waits(&self) -> bool {
        self.shift.lock().unwrap().from.is_some()
    }

    pub fn raised(&self) -> bool {
        self.raised.load(Relaxed)
    }

    pub fn group(&self, target: &str) -> Option<Group> {
        self.groups.lock().unwrap().iter().find(|g| g.target == target).cloned()
    }

    pub fn last_active(&self) -> HWND {
        HWND(*self.last_active.lock().unwrap() as _)
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || run(app));
}

/// Okno paska na jednym monitorze wraz z informacją, czy odpowiada.
struct Panel {
    hwnd: HWND,
    label: String,
    ready: bool,
    /// Ile kolejnych pytań „żyjesz?” zostało bez odpowiedzi.
    missed: u32,
    /// Czy pasek jest na ekranie. Schowany niczym nie rusza.
    shown: bool,
    /// Miejsce u góry ekranu; na dole wystarcza to po pasku systemowym.
    strip: Strip,
}

impl Panel {
    fn show(&mut self, app: &AppHandle, on: bool) {
        {
            let bar = app.state::<Taskbar>();
            let mut shown = bar.shown.lock().unwrap();
            if !on {
                shown.remove(&self.label);
            } else if !shown.contains(&self.label) {
                shown.insert(self.label.clone());
            }
        }
        if std::mem::replace(&mut self.shown, on) != on {
            bars::show_panel(app, &self.label, on);
            limits::look(app);
            openbot::look(app);
            notices::look(app);
        }
    }

    fn healthy(&self) -> bool {
        self.ready && self.missed < MISSED_LIMIT
    }

    /// Odpowiedź na „żyjesz?” albo jej brak. `held` znaczy, że na odpowiedź jest jeszcze za wcześnie.
    fn hear(&mut self, answered: bool, held: bool) {
        if answered {
            (self.ready, self.missed) = (true, 0);
        } else if !held {
            self.missed += 1;
        }
    }
}

/// Na których monitorach stoi nasz pasek. Każdy liczy się osobno: nowy monitor albo milczące okno nie zabiera pasków z pozostałych.
fn stands(ready: impl IntoIterator<Item = bool>, natives: usize, allowed: bool) -> Vec<bool> {
    let mut ready = ready.into_iter();
    (0..natives).map(|_| ready.next().unwrap_or(false) && allowed).collect()
}

fn run(app: AppHandle) {
    let _com = Com::new();
    let bar = app.state::<Taskbar>();
    let store = app.state::<Store>();
    let pills = app.state::<Pills>();
    let mut panels: Vec<Panel> = Vec::new();
    let mut covers: Vec<Cover> = Vec::new();
    let mut tracker = Tracker::default();
    let mut guarded = false;
    let mut wallpaper = glass::signature();
    // Wysokość paska u góry albo nic, gdy stoi na dole, czy pod nim stoi coś jeszcze i czy jest wyspą.
    let mut stood = (None, true, false);
    let (mut idle, mut tidy) = (None, true); // co ostatnio postanowiliśmy o pasie na dole i czy się udało

    for tick in 0u32.. {
        thread::sleep(TICK);
        drain_messages();
        let natives = native::bars();
        while panels.len() < natives.len() {
            match create_panel(&app, panels.len()) {
                Some(panel) => panels.push(panel),
                None => break,
            }
        }

        let round = tick % PING_EVERY == 0;
        for panel in &mut panels {
            if !(round || (!panel.ready && tick % GREET_EVERY == 0)) {
                continue;
            }
            let answered = bar.alive.lock().unwrap().remove(&panel.label);
            panel.hear(answered, !round);
            bars::ping(&app, &panel.label);
        }
        if round {
            // Wątek okien padł na dobre. Oddajemy pasek systemowy i kończymy, żeby dało się program normalnie uruchomić od nowa.
            // Paski odłączonych monitorów się nie liczą, a kopiowanie plików i instalowanie mają się najpierw skończyć.
            let silent = panels.iter().take(natives.len()).any(|p| p.ready && p.missed > GIVE_UP);
            if silent && crate::files::finished().and_then(|_| crate::install::idle(&app)).is_ok() {
                native::release(); // na stałe, więc dopiero teraz; pasek Windows wrócił już sam, gdy nasz zamilkł
                app.exit(1);
                return;
            }
            // Bez strażnika nie chowamy paska systemowego: awaria zostawiłaby pulpit bez niczego.
            guarded = native::guard_alive();
            if !guarded && tick % (PING_EVERY * 3) == 0 {
                let _ = native::spawn_guard();
            }
        }

        let (wanted, layout) = store.peek(|config| {
            let bar = &config.look.style().bar;
            (config.replace_taskbar, ((bar.edge == Edge::Top).then_some(bar.height), look::stands_below(config), bar.island))
        });
        let (waits, moved) = bar.turn(Instant::now());
        if !waits {
            stood = layout;
        }
        let (top, below, island) = stood;
        let stands = stands(panels.iter().map(Panel::healthy), natives.len(), wanted && guarded);
        let custom = stands.contains(&true);

        // Gdy Eksplorator nie działa, nie ma pasków systemowych, a nasz zostaje tam, gdzie był.
        if !natives.is_empty() {
            bar.raised.store(custom && top.is_some(), Relaxed);
            covers.resize(panels.len(), Cover::Free);
            for (i, panel) in panels.iter_mut().enumerate() {
                let screen = natives.get(i).and_then(|n| win::screen_of(*n));
                let Some(screen) = screen.filter(|_| stands.get(i) == Some(&true)) else {
                    panel.strip.free();
                    panel.show(&app, false);
                    continue;
                };
                let area = match top {
                    Some(_) if island => {
                        panel.strip.free(); // wyspa leży na oknach i nie zabiera im miejsca
                        pill::window(&screen)
                    }
                    Some(height) => {
                        if tick % (PING_EVERY * 2) == 0 {
                            panel.strip.verify(&screen.work);
                        }
                        let bottom = screen.monitor.top + (height * screen.scale).round() as i32;
                        panel.strip.hold(panel.hwnd, natives[0], RECT { bottom, ..screen.monitor })
                    }
                    None => {
                        panel.strip.free();
                        strip(&screen, win::height(natives[i]))
                    }
                };
                win::place(panel.hwnd, &area);
                let reshaped = if island { pills.stand(&panel.label, panel.hwnd, area, screen.scale) } else { pills.leave(&panel.label) };
                if reshaped {
                    pill::trim_soon(&app, &panel.label);
                }
                if tick % 6 == 0 {
                    let spot = if island { pills.rest(&panel.label, &area, screen.scale) } else { area };
                    covers[i] = win::cover(&spot, &screen.monitor);
                    let covered = island && covers[i] == Cover::Window;
                    if pills.cover(&panel.label, covered) {
                        bars::cover(&app, &panel.label, covered);
                    }
                }
                // Start wychodzi na wierzch po kliknięciu, a pigułka ma leżeć na jego dole.
                if island && pills.sunk(&panel.label) && pills.now(&panel.label).is_some_and(|spot| win::is_under_own(panel.hwnd, &spot)) {
                    win::raise(panel.hwnd);
                }
                panel.show(&app, covers[i] != Cover::Fullscreen);
            }
            native::set_hidden(&natives, &stands);
            // Gdy na dole nie stoi nic naszego, ukryty pasek Windows nie musi trzymać tam miejsca.
            let free = !stands.contains(&false) && top.is_some() && !below;
            if idle != Some(free) || ((free || !tidy) && tick % (PING_EVERY * 2) == 0) {
                (idle, tidy) = (Some(free), autohide::tend(&natives, free));
            }
        }
        if let Some(number) = moved {
            let _ = app.emit("landed", number);
        }

        if tick % 40 == 0 {
            let now = glass::signature();
            if now != wallpaper {
                wallpaper = now;
                let _ = app.emit("wallpaper", ());
            }
        }
        if tick % 4 == 0 {
            let groups = tracker.snapshot(&bar);
            let mut shared = bar.groups.lock().unwrap();
            if *shared != groups {
                *shared = groups.clone();
                let _ = app.emit("groups", groups);
            }
        }
        if tick % 20 == 0 {
            let status = Some(read_status());
            let mut shared = bar.status.lock().unwrap();
            if *shared != status {
                *shared = status.clone();
                let _ = app.emit("status", status);
            }
        }
    }
}

/// Wątek z COM w trybie STA musi odbierać komunikaty, inaczej wstrzymuje cudze rozgłoszenia.
fn drain_messages() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

fn create_panel(app: &AppHandle, index: usize) -> Option<Panel> {
    let label = format!("panel-{index}");
    let hwnd = bars::open_panel(app, &label)?;
    Some(Panel { hwnd, label, ready: false, missed: 0, shown: false, strip: Strip::new(edge::Side::Top) })
}

/// Pas ekranu zarezerwowany na pasek systemowy o wysokości `system`. Na dole może stać coś jeszcze, choćby nasz dok,
/// który zaraz po zmianie stylu dopiero oddaje swoje miejsce.
fn strip(screen: &Screen, system: i32) -> RECT {
    let reserved = (screen.monitor.bottom - screen.work.bottom).min(system);
    let height = if reserved > 0 { reserved } else { (HEIGHT * screen.scale).round() as i32 };
    RECT { top: screen.monitor.bottom - height, ..screen.monitor }
}

#[derive(Default)]
struct Tracker {
    /// Aplikacja ustalona dla okna; HWND bywa używany ponownie, więc pamiętamy też PID.
    apps: HashMap<isize, (u32, Item)>,
    order: Vec<String>,
}

impl Tracker {
    fn snapshot(&mut self, bar: &Taskbar) -> Vec<Group> {
        let mut handles: Vec<HWND> = Vec::new();
        unsafe {
            let param = LPARAM(&mut handles as *mut Vec<HWND> as isize);
            let _ = EnumWindows(Some(collect), param);
        }
        handles.sort_by_key(|h| h.0 as isize); // stała kolejność okien w grupie

        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
        // Własne menu na chwilę zabiera fokus; dla użytkownika aktywne jest wciąż tamto okno.
        if win::pid(front) != std::process::id() || crate::is_app_window(front) {
            *bar.last_active.lock().unwrap() = front.0 as isize;
        }
        let active = bar.last_active();

        let mut groups: HashMap<String, Group> = HashMap::new();
        for hwnd in &handles {
            let id = hwnd.0 as isize;
            let pid = win::pid(*hwnd);
            let known = self.apps.get(&id).filter(|(p, _)| *p == pid).map(|(_, app)| app.clone());
            let app = match known {
                Some(app) => app,
                None => {
                    let Some(app) = identify(*hwnd, pid) else { continue };
                    self.apps.insert(id, (pid, app.clone()));
                    app
                }
            };
            let group = groups.entry(app.target.clone()).or_insert_with(|| Group {
                name: own::named(&app.target).map_or(app.name, |own| own.name().into()), // zapamiętana bywa w poprzednim języku
                target: app.target,
                windows: Vec::new(),
                active: false,
            });
            group.active |= *hwnd == active;
            group.windows.push(Win { id, title: title(*hwnd) });
        }
        self.apps.retain(|id, _| handles.iter().any(|h| h.0 as isize == *id));

        self.order.retain(|target| groups.contains_key(target));
        for hwnd in &handles {
            if let Some((_, app)) = self.apps.get(&(hwnd.0 as isize)) {
                if !self.order.contains(&app.target) {
                    self.order.push(app.target.clone());
                }
            }
        }
        self.order.iter().filter_map(|target| groups.remove(target)).collect()
    }
}

unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    if is_task_window(hwnd) {
        (*(param.0 as *mut Vec<HWND>)).push(hwnd);
    }
    TRUE
}

/// Te same reguły, według których Windows pokazuje przycisk na pasku zadań.
fn is_task_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || (win::pid(hwnd) == std::process::id() && !crate::is_app_window(hwnd)) {
            return false;
        }
        let style = win::ex_style(hwnd);
        let forced = style & WS_EX_APPWINDOW.0 != 0;
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let skipped = style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0;
        (forced || (!owned && !skipped))
            // Aplikacja sama usunęła okno z paska (ITaskbarList::DeleteTab).
            && GetPropW(hwnd, w!("ITaskList_Deleted")).is_invalid()
            && !win::is_cloaked(hwnd)
            && !win::is_shell_class(&win::class_name(hwnd))
            && !title(hwnd).is_empty()
    }
}

pub fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut text) } as usize;
    String::from_utf16_lossy(&text[..len])
}

fn identify(hwnd: HWND, pid: u32) -> Option<Item> {
    let own_id = window_app_id(hwnd);
    if music::is_player(hwnd) || own_id.as_deref().is_some_and(browsers::is_music) {
        return Some(music::item());
    }
    if let Some(own) = own::behind(hwnd) {
        return Some(own.item());
    }
    let (exe, package_id) = process_info(pid);
    [own_id, package_id]
        .into_iter()
        .flatten()
        .find_map(|id| shell::app_by_id(&id))
        .or_else(|| exe.map(|path| shell::app_by_exe(&path)))
}

/// AppUserModelID ustawiony na oknie: aplikacje ze Sklepu i strony zainstalowane z przeglądarki.
pub fn window_app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        Some(value).filter(|v| !v.is_empty())
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    process_info(pid).0
}

/// Ścieżka exe oraz AppUserModelID, jeśli proces pochodzi z pakietu.
fn process_info(pid: u32) -> (Option<String>, Option<String>) {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, None);
        };
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let text = PWSTR(buffer.as_mut_ptr());
        let exe = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, text, &mut len)
            .ok()
            .map(|_| String::from_utf16_lossy(&buffer[..len as usize]));

        let mut len = buffer.len() as u32;
        let text = PWSTR(buffer.as_mut_ptr());
        let package = GetApplicationUserModelId(process, &mut len, Some(text))
            .is_ok()
            .then(|| String::from_utf16_lossy(&buffer[..len.saturating_sub(1) as usize]));
        let _ = CloseHandle(process);
        (exe, package)
    }
}

/// Okna, które mają przycisk na pasku, od wierzchu.
pub fn task_windows() -> Vec<HWND> {
    let mut handles: Vec<HWND> = Vec::new();
    let param = LPARAM(&mut handles as *mut Vec<HWND> as isize);
    let _ = unsafe { EnumWindows(Some(collect), param) };
    handles
}

/// Adresy otwartych teraz programów, do sprawdzania na żywo.
#[cfg(test)]
pub fn open_programs() -> std::collections::BTreeSet<String> {
    task_windows().into_iter().filter_map(|hwnd| identify(hwnd, win::pid(hwnd))).map(|app| app.target).collect()
}

/// Okno grupy leżące najwyżej na ekranie, czyli ostatnio używane.
pub fn front_most(group: &Group) -> HWND {
    let ids: Vec<isize> = group.windows.iter().map(|w| w.id).collect();
    task_windows().into_iter().find(|h| ids.contains(&(h.0 as isize))).unwrap_or(HWND(ids[0] as _))
}

pub fn minimize(hwnd: HWND) {
    let _ = unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) };
}

/// Prosi okno o zamknięcie, tak jak krzyżyk: program może jeszcze zapytać o zapis.
pub fn close(hwnd: HWND) {
    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

fn read_status() -> Status {
    let (volume, muted) = match read_volume() {
        Ok((level, muted)) => (Some((level * 100.0).round() as u8), muted),
        Err(_) => (None, false),
    };
    let mut power = SYSTEM_POWER_STATUS::default();
    let known = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    // Bit 128 oznacza brak baterii, a 255 — stan nieznany.
    let present = known && power.BatteryFlag & 128 == 0 && power.BatteryLifePercent <= 100;
    Status {
        volume,
        muted,
        network: read_network(),
        battery: present.then_some(power.BatteryLifePercent),
        charging: power.ACLineStatus == 1,
    }
}

fn read_volume() -> windows::core::Result<(f32, bool)> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None::<*const _>)?;
        Ok((volume.GetMasterVolumeLevelScalar()?, volume.GetMute()?.as_bool()))
    }
}

fn read_network() -> &'static str {
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(profile) if profile.IsWlanConnectionProfile().unwrap_or(false) => "wifi",
        Ok(_) => "wired",
        Err(_) => "none",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_and_the_dock_understand_what_is_open() {
        let group = Group { target: "a.exe".into(), name: "A".into(), windows: vec![Win { id: 5, title: "Okno".into() }], active: true };
        let status = Status { volume: Some(40), muted: true, network: "wifi", battery: Some(80), charging: true };
        let (bar, dock) = (bars::to::<face::panel::Group>(&group).unwrap(), bars::to::<face::dock::Group>(&group).unwrap());
        assert!(bar.windows[0].title == "Okno" && bar.active && dock.target == "a.exe" && dock.active);
        let heard = bars::to::<face::panel::Status>(&Some(status)).unwrap();
        assert_eq!((heard.volume, heard.muted, heard.network.as_str(), heard.battery, heard.charging), (Some(40), true, "wifi", Some(80), true));
    }

    /// Nowy monitor albo milczące okno nie zdejmuje paska z pozostałych.
    #[test]
    fn every_monitor_counts_on_its_own() {
        assert_eq!(stands([true, false], 2, true), [true, false]);
        assert_eq!(stands([true], 2, true), [true, false]); // okno drugiego paska jeszcze nie powstało
        assert_eq!(stands([true, true, true], 2, true), [true, true]); // trzeci monitor odłączono
        assert_eq!(stands([true, true], 2, false), [false, false]);
        assert!(stands([true], 0, true).is_empty());
    }

    /// Między pytaniami nie ma jeszcze na co odpowiadać.
    #[test]
    fn silence_counts_only_when_the_bar_could_answer() {
        let mut panel = Panel { hwnd: HWND::default(), label: "panel-0".into(), ready: false, missed: 0, shown: false, strip: Strip::new(edge::Side::Top) };
        assert!(!panel.healthy());
        panel.hear(true, false);
        (0..500).for_each(|_| panel.hear(false, true));
        assert!(panel.healthy() && panel.missed == 0);
        (0..MISSED_LIMIT).for_each(|_| panel.hear(false, false));
        assert!(!panel.healthy());
        panel.hear(true, true);
        assert!(panel.healthy());
    }

    #[test]
    fn bar_waits_until_its_page_has_left() {
        let (bar, start) = (Taskbar::default(), Instant::now());
        assert_eq!(bar.turn(start), (false, None));
        assert_eq!((bar.hold(), bar.turn(start)), (1, (true, None)));
        // Druga zmiana w trakcie pierwszej: liczy się tylko ona.
        assert_eq!(bar.hold(), 2);
        bar.depart(1, Duration::ZERO);
        assert_eq!(bar.turn(Instant::now()), (true, None));
        let leave = Duration::from_secs(60);
        bar.depart(2, leave);
        assert_eq!(bar.turn(Instant::now() + leave / 2), (true, None)); // zapis trwał, więc czas liczy się od nowa
        let later = Instant::now() + leave;
        assert_eq!((bar.turn(later), bar.turn(later)), ((false, Some(2)), (false, None)));
    }

    #[test]
    fn bar_is_as_tall_as_the_system_one() {
        let monitor = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let tall = |bottom, system| {
            let bar = strip(&Screen { monitor, work: RECT { bottom, ..monitor }, scale: 1.0 }, system);
            assert_eq!(bar.bottom, 1440);
            bar.bottom - bar.top
        };
        assert_eq!(tall(1392, 48), 48);
        assert_eq!(tall(1364, 48), 48); // dok jeszcze trzyma swój pas
        assert_eq!(tall(1440, 48), HEIGHT as i32); // pasek systemowy, który sam się chowa
        assert_eq!(tall(1392, 0), HEIGHT as i32); // Eksplorator właśnie zniknął
    }
}
