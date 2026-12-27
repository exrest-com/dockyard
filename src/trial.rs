//! Próba stron Pliki i Launchpad w prawdziwych oknach, poza ekranem i bez uruchamiania programu. Steruje nią i ogląda
//! ją `tools/preview/real.mjs`, bo strona podgląda się tak samo jak w przeglądarce bez okna.
//! Ma własny folder na ustawienia, więc nie zagląda do ustawień człowieka. Nie słucha klawiatury i nie rusza paska.

use crate::{files, *};
use std::time::Instant;
use tauri::{generate_handler, webview::Color, WebviewUrl, WebviewWindowBuilder};

/// Asystenta tu nie ma, a okienka pytają o niego przy szukaniu.
#[tauri::command]
fn agent_state() -> Value {
    serde_json::json!({ "problem": "próba" })
}

/// To samo co „Pokaż w folderze” przy otwartym oknie, tylko bez wyciągania okna na wierzch.
#[tauri::command]
fn trial_go(app: AppHandle, path: String, select: String) {
    files::go(&app, Some(path), Some(select));
}

/// Przesuwa okno tak jak mysz, po pikselu co kilka milisekund, i mówi, kiedy gdzie stanęło (milisekundy od 1970 roku).
#[tauri::command]
async fn trial_slide(window: WebviewWindow, steps: i32) -> Vec<(f64, f64)> {
    let start = window.outer_position().unwrap();
    let step = |by: i32| {
        window.set_position(tauri::PhysicalPosition::new(start.x + by, start.y)).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0;
        std::thread::sleep(Duration::from_millis(6));
        (f64::from(by), now)
    };
    (1..=steps).map(step).collect()
}

#[tauri::command]
fn trial_end(app: AppHandle) {
    app.exit(0);
}

#[test]
#[ignore]
fn pages_work_in_real_windows() {
    let want = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("brakuje {name}; uruchom to przez tools/preview/real.mjs"));
    let (port, room, style) = (want("TRIAL_PORT"), PathBuf::from(want("TRIAL_ROOM")), want("TRIAL_STYLE"));
    fs::create_dir_all(&room).unwrap();
    fs::write(room.join("config.json"), serde_json::json!({ "look": { "base": style }, "replace_taskbar": true }).to_string()).unwrap();

    let browser = room.join("przegladarka");
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART]))) // strona pyta, czy jest włączony
        .invoke_handler(generate_handler![
            agent_state, trial_go, trial_slide, trial_end, own::own_spot, icon, big_icon, list_apps, backdrop, popup_corner, current_popup, find_files, recent_files,
            look::look, center::center_state, launchpad::launchpad_state, launchpad::launchpad_save,
            files::files_start, files::files_options, files::files_places, files::files_list, files::files_info, files::files_text,
            files::files_image, files::files_find, files::files_watch, files::files_act, files::files_clipboard, files::files_run,
            files::files_pinned, files::files_maximized
        ])
        .setup(move |app| {
            app.manage(Store::open(room.clone()));
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Pins::default());
            app.manage(Taskbar::default());
            app.manage(files::Files::quiet());
            *app.state::<Dock>().popup.lock().unwrap() = Some(Popup::Launchpad);
            for (label, page, size) in [("files", "files.html", (1180.0, 760.0)), ("launchpad", "launchpad.html", (1920.0, 1080.0))] {
                let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
                    .additional_browser_args(&format!("--remote-debugging-port={port} --disable-features=CalculateNativeWinOcclusion"))
                    .data_directory(browser.clone())
                    .disable_drag_drop_handler()
                    .browser_accelerator_keys(false)
                    .background_color(Color(28, 28, 30, 255))
                    .decorations(false)
                    .focused(false)
                    .skip_taskbar(true)
                    .inner_size(size.0, size.1)
                    .position(-20000.0, -20000.0)
                    .build()?;
                if label == "files" {
                    files::WINDOW.adopt(HWND(window.hwnd()?.0));
                    files::WINDOW.follow(&window);
                    files::catch_drops(&window);
                    files::hear_drives(&window);
                }
            }
            let app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(55)); // skrypt mógł paść po drodze
                app.exit(1);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    assert_eq!(app.run_return(|_, _| {}), 0);
}

/// Ile pamięci zajmują strony. `TRIAL_PAGES` wymienia okna, które mają powstać, tak jak robi to program: okienka zasypiają
/// ukryte, a pasek i dok są pokazane, tylko poza ekranem. Mierzy `tools/preview/weigh.mjs`.
/// Wyspa na niby: prawdziwa stanęłaby u góry ekranu człowieka.
static SHAPES: Mutex<Vec<(f64, f64)>> = Mutex::new(Vec::new());

#[tauri::command]
fn island_shape(width: f64, height: f64) {
    SHAPES.lock().unwrap().push((width, height));
}

#[tauri::command]
fn aura(mood: Option<String>) {
    println!("poświata: {mood:?}");
}

/// Prawdziwe okienka, nigdy nie pokazane: powstają na zapowiedź, znikają nieużywane i wracają, a menu zostaje.
#[test]
#[ignore]
fn unused_popups_leave_and_come_back() {
    let room = std::env::temp_dir().join(format!("dockyard-real-{}", std::process::id()));
    fs::create_dir_all(&room).unwrap();
    fs::write(room.join("config.json"), r#"{ "look": { "base": "macos" }, "replace_taskbar": true }"#).unwrap();
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", room.join("przegladarka"));
    static LOADED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let home = room.clone();
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART])))
        .invoke_handler(generate_handler![
            agent_state, icon, big_icon, list_apps, backdrop, popup_corner, current_popup, recent_files, look::look, center::center_state,
            launchpad::launchpad_state, launchpad::launchpad_grid_kept, spare::leave_note, spare::left_note, island::island_ready, island::aura_ready, island::touch_ready, live::live_call,
            island_shape, aura
        ])
        .on_page_load(|page, load| {
            if load.event() == PageLoadEvent::Finished {
                LOADED.lock().unwrap().push(page.label().to_owned());
            }
        })
        .setup(move |app| {
            app.manage(Store::open(home.clone()));
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Pins::default());
            app.manage(Taskbar::default());
            app.manage(PopupTurn::default());
            app.manage(spare::Spare::default());
            app.manage(files::Files::quiet());
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let wait = |what: &str, done: &dyn Fn() -> bool| {
                    let since = Instant::now();
                    while !done() {
                        if since.elapsed() > Duration::from_secs(15) {
                            eprintln!("nie doczekało się: {what}");
                            app.exit(2);
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    println!("{what}: {} ms", since.elapsed().as_millis());
                };
                let here = |label: &str| app.get_webview_window(label).is_some();
                // Zdarzenia sprzed wczytania wyspy nie giną, a bez pracy nie ma ani jej, ani poświaty.
                let shown = || SHAPES.lock().unwrap().iter().any(|(width, _)| *width > 0.0);
                for turn in 1..=2 {
                    island::hear(&app, &serde_json::json!({ "kind": "voice", "phase": "off" }));
                    std::thread::sleep(Duration::from_millis(300));
                    assert_or_leave(&app, !here("island") && !here("aura"), "bez pracy nie ma wyspy");
                    SHAPES.lock().unwrap().clear();
                    for event in [serde_json::json!({ "kind": "user", "text": "Otwórz notatnik" }), serde_json::json!({ "kind": "step", "text": "Klikam Notatnik" })] {
                        island::hear(&app, &event);
                    }
                    wait(&format!("{turn}. wyspa widoczna"), &shown);
                    wait("poświata i krąg razem z nią", &|| here("aura") && here("touch"));
                    wait(&format!("{turn}. wyspa zniknęła"), &|| !here("island") && !here("aura") && !here("touch"));
                }
                let ready = |label: &str| LOADED.lock().unwrap().iter().any(|one| one == label);
                spare::settle(&app);
                wait("menu", &|| ready("launchpad"));
                for turn in 1..=2 {
                    for label in ["weather", "calendar", "quick", "tray"] {
                        LOADED.lock().unwrap().clear();
                        let since = Instant::now();
                        spare::warm(&app, label).unwrap();
                        println!("{turn}. {label}: okno po {} ms", since.elapsed().as_millis());
                        wait(&format!("{turn}. {label} gotowe"), &|| here(label) && ready(label));
                    }
                    // Otwarte nie może zniknąć, choćby stało długo.
                    *app.state::<Dock>().popup.lock().unwrap() = Some(Popup::Tray);
                    wait(&format!("{turn}. nieużywane zniknęły"), &|| !here("weather") && !here("calendar") && !here("quick"));
                    std::thread::sleep(Duration::from_secs(4));
                    assert_or_leave(&app, here("tray") && here("launchpad"), "otwarte okienko i menu zostają");
                    *app.state::<Dock>().popup.lock().unwrap() = None;
                    spare::put_away(&app, Popup::Tray);
                    wait(&format!("{turn}. zamknięte zniknęło"), &|| !here("tray"));
                    let size = app.get_webview_window("launchpad").unwrap().outer_size().unwrap();
                    assert_or_leave(&app, size.width <= 1 && size.height <= 1, "uśpiony Launchpad jest mały");
                }
                app.exit(0);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    let code = app.run_return(|_, event| outlive(&event));
    // Przeglądarka jeszcze chwilę trzyma swój folder.
    let _ = (0..40).find(|_| fs::remove_dir_all(&room).is_ok() || (std::thread::sleep(Duration::from_millis(100)), false).1);
    assert_eq!(code, 0);
}

fn assert_or_leave(app: &AppHandle, fine: bool, what: &str) {
    println!("{} {what}", if fine { "tak:" } else { "BŁĄD:" });
    if !fine {
        app.exit(2);
    }
}

#[test]
#[ignore]
fn pages_wait_to_be_weighed() {
    let want = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("brakuje {name}; uruchom to przez tools/preview/weigh.mjs"));
    let (room, pages) = (PathBuf::from(want("TRIAL_ROOM")), want("TRIAL_PAGES"));
    fs::create_dir_all(&room).unwrap();
    fs::write(room.join("config.json"), serde_json::json!({ "look": { "base": want("TRIAL_STYLE") }, "replace_taskbar": true }).to_string()).unwrap();
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART])))
        .invoke_handler(generate_handler![
            agent_state, trial_end, items, groups, icon, big_icon, list_apps, backdrop, popup_corner, current_popup, recent_files, set_layout, dock_ready, trash::trash_state,
            user::user, look::look, look::styles_state, center::center_state, launchpad::launchpad_state, launchpad::launchpad_grid_kept,
            files::files_start, files::files_options, files::files_places, files::files_list, files::files_watch, spare::leave_note, spare::left_note
        ])
        .setup(move |app| {
            app.manage(Store::open(room.clone()));
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Pins::default());
            app.manage(Taskbar::default());
            app.manage(PopupTurn::default());
            app.manage(spare::Spare::default());
            app.manage(files::Files::quiet());
            app.manage(trash::Trash::default());
            let app = app.handle().clone();
            std::thread::spawn(move || {
                for name in pages.split(',').filter(|name| !name.is_empty()) {
                    println!("start {name} {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
                    if let Some(popup) = Popup::ALL.into_iter().find(|popup| popup.shape().0 == name) {
                        popup.window(&app).unwrap();
                        continue;
                    }
                    let (page, size) = match name {
                        "bar" | "bar-1" => ("bar.html", (960.0, 188.0)),
                        "panel-0" | "panel-1" => ("panel.html", (2560.0, 32.0)),
                        "center-window" => ("center.html", (1180.0, 800.0)),
                        _ => {
                            overlay(&app, name, name, (1.0, 1.0), true).unwrap();
                            continue;
                        }
                    };
                    let window = page::window(&app, name, page).inner_size(size.0, size.1).position(-20000.0, -20000.0);
                    window.decorations(false).transparent(true).shadow(false).focused(false).skip_taskbar(true).build().unwrap();
                }
                std::thread::sleep(Duration::from_secs(4));
                for popup in Popup::ALL {
                    if spare::kept(&app) == Some(popup) {
                        spare::put_away(&app, popup);
                    } else if let Some(window) = app.get_webview_window(popup.shape().0) {
                        page::sleep(&window, true); // uśpione, ale nie zamknięte, bo chcemy znać ich wagę
                    }
                }
                std::thread::sleep(Duration::from_secs(40)); // skrypt mógł paść po drodze
                app.exit(1);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    assert_eq!(app.run_return(|_, _| {}), 0);
}
