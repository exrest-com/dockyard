//! Pasek i dok w prawdziwych oknach poza ekranem, z danymi na niby. Sprawdza, czy widać je w Windows, czy odpowiadają i ile kosztują.
//! `cargo test -p dockyard -- --ignored --exact trial::bars_work_in_real_windows --nocapture`, około pół minuty.
//! Ma własny folder na ustawienia, więc nie zagląda do ustawień człowieka. Nie słucha klawiatury i nie rusza paska.

use crate::{*, bars, faces, openbot::OpenBot, pill::Pills, popups, trash, FADE};
use canvas::{geom::pt, gfx::Picture, stage::Pointer};
use serde_json::json;
use std::{path::Path, time::Instant};
use windows::Win32::{
    Foundation::FILETIME,
    Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC},
    System::Threading::{GetCurrentProcess, GetProcessTimes},
    UI::WindowsAndMessaging::{GetWindowLongPtrW, GetWindowRect, IsWindowVisible, GWL_EXSTYLE, WS_EX_TRANSPARENT},
};

mod agent;
mod windows_own;

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> windows::core::BOOL;
}

/// `PROCESS_MEMORY_COUNTERS_EX`: rozmiar, liczba błędów strony i dziewięć liczb, z których ostatnia to pamięć tylko nasza.
#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    sizes: [usize; 9],
}

#[link(name = "kernel32")]
extern "system" {
    fn K32GetProcessMemoryInfo(process: windows::Win32::Foundation::HANDLE, counters: *mut Counters, size: u32) -> windows::core::BOOL;
}

/// Obraz okna wzięty od Windows, a nie od nas: to, co naprawdę trafiłoby na ekran.
fn seen(hwnd: HWND) -> Picture {
    unsafe {
        let mut area = RECT::default();
        GetWindowRect(hwnd, &mut area).unwrap();
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let before = SelectObject(dc, bitmap.into());
        assert!(PrintWindow(hwnd, dc, 2).as_bool(), "Windows nie oddał obrazu okna"); // 2 to całe okno, także to, co składa karta graficzna
        let data = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        SelectObject(dc, before);
        let _ = (DeleteObject(bitmap.into()), DeleteDC(dc));
        Picture::new(w as u32, h as u32, data)
    }
}

/// Ile punktów coś pokazuje.
fn painted(picture: &Picture) -> usize {
    picture.data.chunks_exact(4).filter(|dot| dot[..3] != [0, 0, 0]).count()
}

/// Czas procesora całego procesu, w milisekundach.
fn spent() -> f64 {
    let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user) }.unwrap();
    [kernel, user].map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0).iter().sum()
}

/// Ile klatek na sekundę i ile milisekund pracy nad każdą od tamtej chwili.
fn frames(app: &AppHandle, before: canvas::host::Spent, since: Instant) -> String {
    let now = faces::ask(app, |host| host.spent).unwrap_or(before);
    let (frames, paints, ms, pixels) = (now.frames - before.frames, now.paints - before.paints, now.ms - before.ms, now.pixels - before.pixels);
    format!("klatek {:.0}/s, malowań {:.0}/s, {:.2} ms na klatkę, {:.2} Mpx/s", frames as f64 / since.elapsed().as_secs_f64(), paints as f64 / since.elapsed().as_secs_f64(), ms / frames.max(1) as f64, pixels as f64 / 1e6 / since.elapsed().as_secs_f64())
}

/// Pamięć tylko naszego procesu, w MB.
fn weight() -> f64 {
    let mut now = Counters::default();
    assert!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut now, size_of::<Counters>() as u32) }.as_bool());
    now.sizes[8] as f64 / f64::from(1 << 20)
}

fn feed(app: &AppHandle, playing: bool) {
    let giga = 1u64 << 30;
    let group = |name: &str, active: bool| json!({ "target": format!("C:\\Windows\\{name}.exe"), "name": name, "windows": [{ "title": "Okno" }], "active": active });
    let parts = json!({ "weather": true, "music": true, "meters": true, "notices": true, "assistant": true, "preview": true, "limits": false, "openbot": false });
    app.emit("parts", parts).unwrap();
    app.emit("groups", [group("explorer", false), group("notepad", true), group("regedit", false)]).unwrap();
    app.emit("status", json!({ "volume": 60, "muted": false, "network": "wifi", "battery": null, "charging": false })).unwrap();
    app.emit("items", [json!({ "name": "Eksplorator", "target": "C:\\Windows\\explorer.exe" }), json!({ "name": "Notatnik", "target": "C:\\Windows\\notepad.exe" })]).unwrap();
    app.emit("notices-sign", json!({ "fresh": 3, "total": 5, "number": true })).unwrap();
    app.emit("music", json!({ "starting": false, "track": { "id": "t", "title": "Nocny kurs przez całe miasto", "artist": "Zespół", "cover": null, "playing": playing, "position": 60000, "duration": 200000, "rate": u8::from(playing), "can": { "play": true, "pause": true, "next": true, "previous": true } } })).unwrap();
    let load = json!({ "cpu": 16.0, "memory": { "used": 18 * giga, "total": 32 * giga }, "disks": [{ "letter": "C", "used": 500 * giga, "total": 1000 * giga }], "cpu_heat": 61.0, "gpu": { "name": "Karta", "heat": 53.0 } });
    let sky = json!({ "place": { "name": "Przykładowo" }, "show_place": true, "options": { "unit": "celsius", "beside": "text" },
        "data": { "current": { "temperature_2m": 3.4, "apparent_temperature": 1.0, "weather_code": 2, "is_day": 1 }, "daily": { "temperature_2m_min": [-3.0], "temperature_2m_max": [5.4], "precipitation_probability_max": [20.0] } } });
    faces::post(app, move |host| {
        host.each::<face::panel::Panel>(|_, bar| {
            bar.view.meters.set(serde_json::from_value(load.clone()).unwrap());
            bar.view.weather(Ok(serde_json::from_value(sky.clone()).unwrap()));
        });
    });
}

/// Bez tego próba, która się wywróciła, czekałaby na swój koniec bez końca.
struct Leave(AppHandle);

impl Drop for Leave {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.exit(3);
        }
    }
}

/// Wbudowany styl z innym żywym tłem.
fn dressed(base: &str, life: &str) -> style::Choice {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("styles");
    let mut one: Value = serde_json::from_str(&fs::read_to_string(folder.join(format!("{base}.json"))).unwrap()).unwrap();
    one["life"] = life.into();
    style::Choice::new(base, style::parse(&one.to_string()).unwrap())
}

#[test]
#[ignore]
fn bars_work_in_real_windows() {
    let style = std::env::var("TRIAL_STYLE").unwrap_or_else(|_| "macos".into());
    let room = std::env::temp_dir().join(format!("dockyard-native-{}", std::process::id()));
    let shots = Path::new(env!("CARGO_MANIFEST_DIR")).join(".preview/native");
    fs::create_dir_all(&room).unwrap();
    fs::create_dir_all(&shots).unwrap();
    fs::write(room.join("config.json"), json!({ "look": { "base": style }, "replace_taskbar": true }).to_string()).unwrap();
    let home = room.clone();
    let app = tauri::Builder::default()
        .any_thread()
        .setup(move |app| {
            app.manage(Store::open(home.clone()));
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Pins::default());
            app.manage(Taskbar::default());
            app.manage(Pills::default());
            app.manage(PopupTurn::default());
            app.manage(Icons::default());
            app.manage(files::Files::quiet());
            app.manage(trash::Trash::default());
            app.manage(load::Meter::default());
            app.manage(crate::preview::deaf());
            let app = app.handle().clone();
            let bare = weight();
            faces::start(&app).unwrap();
            bars::start(&app)();
            std::thread::spawn(move || {
                let _leave = Leave(app.clone());
                let (panel, dock) = (bars::make_panel(&app, "panel-0").unwrap(), bars::open_dock(&app, "bar").unwrap());
                let tall = app.state::<Store>().peek(|config| config.look.style().bar.height);
                win::place(panel, &RECT { left: -20000, top: -20000, right: -17440, bottom: -20000 + tall as i32 });
                feed(&app, false);
                std::thread::sleep(Duration::from_millis(1500));
                let size = app.state::<Dock>().size.lock().unwrap().get("bar").copied();
                assert_or_leave(&app, size.is_some(), &format!("dok podał swój rozmiar: {size:?}"));
                let (w, h) = size.unwrap_or((400.0, 108.0));
                win::place(dock, &RECT { left: -20000, top: -19000, right: -20000 + w as i32 + 40, bottom: -19000 + h as i32 + 60 });
                let shown = |hwnd: HWND| unsafe { IsWindowVisible(hwnd) }.as_bool();
                assert_or_leave(&app, !shown(panel) && !shown(dock), "nowe okna są ukryte");

                bars::show_panel(&app, "panel-0", true);
                bars::mode(&app, "bar", &json!("open"), true, true);
                std::thread::sleep(Duration::from_millis(1200));
                let click = |hwnd: HWND| unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 == 0;
                assert_or_leave(&app, shown(panel) && shown(dock) && click(dock), "pokazane, dok przyjmuje kliknięcia");
                for (name, hwnd) in [("pasek", panel), ("dok", dock)] {
                    let picture = seen(hwnd);
                    fs::write(shots.join(format!("real-{style}-{name}.png")), picture.png()).unwrap();
                    assert_or_leave(&app, painted(&picture) > 1000, &format!("{name} widać w Windows: {} punktów", painted(&picture)));
                }
                bars::mode(&app, "bar", &json!("open"), false, true);
                std::thread::sleep(Duration::from_millis(400));
                let picture = seen(dock);
                assert_or_leave(&app, !click(dock) && painted(&picture) > 1000, "przepuszcza kliknięcia i dalej go widać");

                bars::ping(&app, "panel-0");
                std::thread::sleep(Duration::from_millis(100));
                assert_or_leave(&app, app.state::<Taskbar>().alive.lock().unwrap().contains("panel-0"), "odpowiada");
                let icons = faces::ask(&app, |host| host.roles("panel-0").len()).unwrap_or_default();
                assert_or_leave(&app, icons >= 3, &format!("czytnik ekranu widzi {icons} rzeczy"));

                let cost = |what: &str, seconds: f64| {
                    let (from, since) = (spent(), Instant::now());
                    std::thread::sleep(Duration::from_secs_f64(seconds));
                    println!("{style} {what}: {:.1}% rdzenia", (spent() - from) / since.elapsed().as_secs_f64() / 10.0);
                };
                std::thread::sleep(Duration::from_secs(2));
                cost("w spoczynku", 4.0);
                feed(&app, true);
                std::thread::sleep(Duration::from_secs(1));
                cost("gra muzyka", 4.0);
                feed(&app, false);
                for life in ["wave", "aurora", "light", "weather"] {
                    app.state::<Store>().update(|config| config.look = dressed(&style, life)).unwrap();
                    look::repaint(&app);
                    std::thread::sleep(Duration::from_millis(1200));
                    cost(life, 3.0);
                    fs::write(shots.join(format!("real-{style}-{life}.png")), seen(panel).png()).unwrap();
                }
                // Kursor jeździ po ikonach.
                let (from, since) = (spent(), Instant::now());
                for i in 0..250 {
                    let at = pt(20.0 + (i * 9 % (w as i32)) as f32, h as f32 / 2.0);
                    faces::post(&app, move |host| host.poke("bar", Pointer::Move(at)));
                    std::thread::sleep(Duration::from_millis(8));
                }
                println!("{style} kursor nad dokiem: {:.1}% rdzenia", (spent() - from) / since.elapsed().as_secs_f64() / 10.0);
                faces::post(&app, |host| host.poke("bar", Pointer::Leave));
                std::thread::sleep(Duration::from_millis(500));
                app.state::<Store>().update(|config| config.look = style::Choice::new(&style, config.look.style().clone())).unwrap();
                bars::show_panel(&app, "panel-0", false);
                bars::mode(&app, "bar", &json!("hidden"), false, false);
                std::thread::sleep(Duration::from_millis(500));
                assert_or_leave(&app, !shown(panel) && !shown(dock), "schowane");
                cost("schowane", 3.0);
                println!("{style} pamięć: {:.0} MB przed oknami, {:.0} MB z nimi", bare, weight());
                app.exit(0);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    let code = app.run_return(|_, _| {});
    let _ = fs::remove_dir_all(&room);
    assert_eq!(code, 0);
}

/// Okienka w prawdziwych oknach poza ekranem: jak szybko się otwierają, czy widać je w Windows i czy schowane oddają pamięć.
/// To, o co proszą program, nigdzie nie trafia, więc nic się tu nie włączy ani nie skasuje. Około pół minuty.
#[test]
#[ignore]
fn popups_work_in_real_windows() {
    let style = std::env::var("TRIAL_STYLE").unwrap_or_else(|_| "macos".into());
    let room = std::env::temp_dir().join(format!("dockyard-popups-{}", std::process::id()));
    let shots = Path::new(env!("CARGO_MANIFEST_DIR")).join(".preview/native");
    fs::create_dir_all(&room).unwrap();
    fs::create_dir_all(&shots).unwrap();
    fs::write(room.join("config.json"), json!({ "look": { "base": style }, "replace_taskbar": true }).to_string()).unwrap();
    let home = room.clone();
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART])))
        .setup(move |app| {
            app.manage(Store::open(home.clone()));
            app.manage(Dock::default());
            app.manage(Taskbar::default());
            app.manage(Pills::default());
            app.manage(PopupTurn::default());
            app.manage(Icons::default());
            app.manage(OpenBot::new(std::sync::mpsc::channel().0, None));
            app.manage(github_window::Desk::default()); // prośby do GitHuba nigdzie nie trafiają
            let app = app.handle().clone();
            faces::start(&app).unwrap();
            bars::start(&app)();
            let asked = popups::listen(&app);
            std::thread::spawn(move || {
                let _leave = Leave(app.clone());
                std::thread::sleep(Duration::from_millis(1500)); // tapeta
                let bare = weight();
                let native: Vec<Popup> = Popup::ALL.to_vec();
                // Menu spod klawisza Windows czeka gotowe, zanim ktoś je otworzy.
                popups::prepare(&app);
                let (menu, since) = (popups::menu(&app).shape().0, Instant::now());
                while faces::hwnd(&app, menu).is_none() && since.elapsed() < Duration::from_secs(3) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                std::thread::sleep(Duration::from_millis(1200)); // programy z tego komputera
                let known = faces::ask(&app, move |host| {
                    let start = host.with::<face::start::Start, _>(menu, |stage| stage.view.programs());
                    start.or_else(|| host.with::<face::launchpad::Launchpad, _>(menu, |stage| stage.view.programs()))
                }).flatten().unwrap_or(0);
                let hidden = faces::hwnd(&app, menu).is_some_and(|hwnd| !unsafe { IsWindowVisible(hwnd) }.as_bool());
                assert_or_leave(&app, hidden && known > 5, &format!("{menu} czeka ukryte, zna programów: {known}"));
                let shown = |hwnd: HWND| unsafe { IsWindowVisible(hwnd) }.as_bool();
                let mut requests = 0;
                let rounds = std::env::var("TRIAL_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(2);
                let only = std::env::var("TRIAL_ONLY").unwrap_or_default();
                for turn in 1..=rounds {
                    for popup in native.iter().copied().filter(|popup| popup.shape().0.contains(&only)) {
                        let (label, _, _) = popup.shape();
                        let (w, h) = if popup == Popup::Launchpad { (1920.0, 1080.0) } else { popup.size(&app) };
                        let area = RECT { left: -20000, top: -20000, right: -20000 + w as i32 + 16, bottom: -20000 + h as i32 + 20 };
                        *app.state::<Dock>().popup.lock().unwrap() = Some(popup);
                        let since = Instant::now();
                        let hwnd = popups::open(&app, popup, area, None).unwrap();
                        let opened = since.elapsed();
                        sample(&app);
                        for order in asked.try_iter() {
                            requests += 1;
                            match order {
                                popups::Order::Start(face::start::Act::Find(face::find::Act::Apps)) => {
                                    faces::post(&app, |host| host.with::<face::start::Start, _>("start", |stage| stage.view.apps(programs(), &mut stage.cx)).unwrap_or_default());
                                }
                                popups::Order::Picker(face::picker::Act::Apps) => {
                                    faces::post(&app, |host| host.with::<face::picker::Picker, _>("picker", |stage| stage.view.apps(Ok(programs()), &mut stage.cx)).unwrap_or_default());
                                }
                                popups::Order::Launchpad(face::launchpad::Act::Apps) => {
                                    faces::post(&app, |host| host.with::<face::launchpad::Launchpad, _>("launchpad", |stage| {
                                        stage.view.apps(Ok(programs()), &mut stage.cx);
                                        stage.view.state(Ok(Default::default()), &mut stage.cx);
                                    }).unwrap_or_default());
                                }
                                popups::Order::Weather(face::weather::Act::Weather(turn)) => {
                                    faces::post(&app, move |host| host.with::<face::weather::Card, _>("weather", |stage| stage.view.set(turn, Ok(ahead()), &mut stage.cx)).unwrap_or_default());
                                }
                                popups::Order::Tray(face::tray::Act::Icons) => {
                                    let icons = ["Pierwszy", "Drugi"].map(|name| face::tray::Icon { id: name.into(), tip: name.into(), image: None }).to_vec();
                                    faces::post(&app, move |host| host.with::<face::tray::Card, _>("tray", |stage| stage.view.set(icons, &mut stage.cx)).unwrap_or_default());
                                }
                                _ => {}
                            }
                        }
                        std::thread::sleep(Duration::from_millis(700));
                        let picture = seen(hwnd);
                        fs::write(shots.join(format!("popup-{style}-{label}.png")), picture.png()).unwrap();
                        let named = faces::ask(&app, move |host| host.roles(label).len()).unwrap_or_default();
                        assert_or_leave(&app, shown(hwnd) && painted(&picture) > 5000 && named > 0, &format!("{turn}. {label}: otwarte po {:.1} ms, punktów {}, dla czytnika {named}", opened.as_secs_f64() * 1000.0, painted(&picture)));
                        *app.state::<Dock>().popup.lock().unwrap() = None;
                        popups::close(&app, popup);
                        std::thread::sleep(FADE);
                        popups::put_away(&app, popup);
                        let _ = faces::ask(&app, |_| ());
                        assert_or_leave(&app, !shown(hwnd), &format!("{turn}. {label}: schowane"));
                    }
                    std::thread::sleep(Duration::from_millis(300));
                    println!("{style} pamięć po {turn}. rundzie: {:.0} MB, przed okienkami {bare:.0} MB", weight());
                }
                assert_or_leave(&app, !only.is_empty() || requests + asked.try_iter().count() >= 2 * native.len(), "każde okienko poprosiło o swoje dane");
                // Zamykane w połowie otwierania, a zaraz otwarte ponownie, ma zostać na ekranie.
                let area = RECT { left: -20000, top: -20000, right: -19600, bottom: -19400 };
                for _ in 0..10 {
                    *app.state::<Dock>().popup.lock().unwrap() = Some(Popup::Weather);
                    popups::open(&app, Popup::Weather, area, None).unwrap();
                    *app.state::<Dock>().popup.lock().unwrap() = None;
                    popups::close(&app, Popup::Weather);
                    let app = app.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(20));
                        popups::put_away(&app, Popup::Weather);
                    });
                    std::thread::sleep(Duration::from_millis(5));
                }
                *app.state::<Dock>().popup.lock().unwrap() = Some(Popup::Weather);
                let hwnd = popups::open(&app, Popup::Weather, area, None).unwrap();
                std::thread::sleep(Duration::from_millis(500));
                assert_or_leave(&app, shown(hwnd) && painted(&seen(hwnd)) > 5000, "szybkie zamykanie i otwieranie zostawia je na ekranie");
                let (from, before, since) = (spent(), faces::ask(&app, |host| host.spent).unwrap(), Instant::now());
                std::thread::sleep(Duration::from_secs(3));
                println!("{style} otwarte i nieruszane: {:.1}% rdzenia, {}", (spent() - from) / since.elapsed().as_secs_f64() / 10.0, frames(&app, before, since));
                app.exit(0);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    let code = app.run_return(|_, _| {});
    let _ = fs::remove_dir_all(&room);
    assert_eq!(code, 0);
}

/// Programy na niby.
fn programs() -> Vec<face::find::App> {
    (1..=45).map(|n| face::find::App { name: format!("Program {n}"), target: format!("C:\\na niby\\{n}.exe"), used: n }).collect()
}

/// Tydzień pogody na niby.
fn ahead() -> face::sky::Weather {
    let days = |of: fn(usize) -> Value| (0..7).map(of).collect::<Vec<_>>();
    serde_json::from_value(json!({ "place": { "name": "Przykładowo" }, "show_place": true, "options": { "unit": "celsius", "beside": "text" }, "data": {
        "current": { "time": "2026-12-27T14:15", "temperature_2m": 3.4, "apparent_temperature": 1.0, "relative_humidity_2m": 71, "weather_code": 61, "wind_speed_10m": 12.0, "is_day": 1 },
        "hourly": { "time": (0..12).map(|h| format!("2026-12-27T{:02}:00", 12 + h)).collect::<Vec<_>>(), "temperature_2m": vec![3.0; 12], "weather_code": vec![61; 12], "precipitation_probability": vec![40; 12], "is_day": vec![1; 12] },
        "daily": { "time": days(|d| format!("2026-12-{}", 27 + d).into()), "weather_code": days(|_| 61.into()), "temperature_2m_min": days(|_| (-1.0).into()), "temperature_2m_max": days(|_| 5.0.into()), "precipitation_probability_max": days(|_| 40.into()), "sunrise": days(|d| format!("2026-12-{}T07:43", 27 + d).into()), "sunset": days(|d| format!("2026-12-{}T15:31", 27 + d).into()) } } })).unwrap()
}

/// Dane na niby dla otwartego okienka, tymi samymi zdarzeniami, którymi przychodzą prawdziwe.
fn sample(app: &AppHandle) {
    let volume = json!({ "level": 40, "muted": false });
    let device = |name: &str, current: bool| json!({ "id": name, "name": name, "adapter": "Karta", "current": current });
    app.emit("sound", json!({ "output": volume, "input": volume, "outputs": [device("Głośniki", true), device("Słuchawki", false)], "inputs": [], "apps": [] })).unwrap();
    app.emit("network", json!({ "kind": "wired", "name": "Sieć", "access": "internet", "vpn": null, "wifi": null })).unwrap();
    app.emit("bluetooth", json!({ "on": true, "devices": [{ "name": "Słuchawki", "connected": true }] })).unwrap();
    app.emit("screens", json!([{ "id": "e", "name": "Ekran", "level": 70 }])).unwrap();
    app.emit("music", json!({ "player": true, "starting": false, "track": { "id": "t", "title": "Nocny kurs", "artist": "Zespół", "cover": null, "playing": true, "position": 60000, "duration": 200000, "rate": 1, "can": { "play": true, "pause": true, "next": true, "previous": true, "seek": true } } })).unwrap();
    app.emit("music-volume", json!({ "player": "t", "level": 40, "muted": false })).unwrap();
    app.emit("notices", json!({ "access": "allowed", "trouble": false, "total": 1, "groups": [{ "id": "a", "name": "Program", "target": null, "notes": [{ "id": 1, "when": 1_798_000_000_000i64, "title": "Tytuł na niby", "text": "Treść na niby", "fresh": true }] }] })).unwrap();
    app.emit("calendars", json!({ "calendars": [] })).unwrap();
    github_window::put(app, "github", |view, cx| view.set(serde_json::from_value(agent::repositories()).unwrap(), cx));
    app.emit("openbot", json!({ "installed": true, "version": "0.96.7", "running": true, "scripts": true, "server": false, "trouble": null, "agents": [{ "id": "a", "name": "Ada", "status": "working", "since": 1, "routines": [], "unsure": false }] })).unwrap();
    app.emit("limits", json!({ "sources": [{ "id": "claude", "kind": "claude", "on": true, "chosen": false, "who": null, "usage": null, "trouble": "missing", "seen": null, "busy": false }], "options": {}, "about": null })).unwrap();
}

fn assert_or_leave(app: &AppHandle, fine: bool, what: &str) {
    println!("{} {what}", if fine { "tak:" } else { "BŁĄD:" });
    if !fine {
        app.exit(2);
    }
}
