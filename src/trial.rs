//! Próba stron Pliki i Launchpad w prawdziwych oknach, poza ekranem i bez uruchamiania programu. Steruje nią i ogląda
//! ją `tools/preview/real.mjs`, bo strona podgląda się tak samo jak w przeglądarce bez okna.
//! Ma własny folder na ustawienia, więc nie zagląda do ustawień człowieka. Nie słucha klawiatury i nie rusza paska.

use crate::{files, *};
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
            agent_state, trial_go, trial_end, icon, big_icon, list_apps, backdrop, popup_corner, current_popup, find_files, recent_files,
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
                    files::catch_drops(&window);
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
