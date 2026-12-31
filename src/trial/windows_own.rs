//! Pliki i Centrum w prawdziwych oknach poza ekranem. Pliki pracują na folderze, który próba sama robi i sama usuwa.
//! `cargo test -p dockyard -- --ignored --exact trial::windows_own::files_work_in_a_real_window --nocapture`

use super::{agent::*, *};
use crate::{center_window, files, own::Own};

fn far() -> win::Screen {
    let area = RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 };
    win::Screen { monitor: area, work: area, scale: 1.0 }
}

fn names(app: &AppHandle, own: &'static Own) -> Vec<String> {
    faces::ask(app, |host| host.roles(own.label).into_iter().map(|(_, _, name, ..)| name).collect()).unwrap_or_default()
}

/// Czeka, aż czytnik ekranu zobaczy taką rzecz, i mówi, ile to trwało.
fn until(app: &AppHandle, own: &'static Own, name: &str) -> f64 {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(5) && !names(app, own).iter().any(|seen| seen.contains(name)) {
        wait(5);
    }
    let seen = names(app, own);
    assert_or_leave(app, seen.iter().any(|seen| seen.contains(name)), &format!("widać „{name}” po {:.0} ms", since.elapsed().as_secs_f64() * 1000.0));
    since.elapsed().as_secs_f64() * 1000.0
}

fn rest(app: &AppHandle, what: &str) {
    wait(1500);
    let (from, before, since) = (spent(), faces::ask(app, |host| host.spent).unwrap(), Instant::now());
    wait(3000);
    println!("{what}: {:.1}% rdzenia, pamięć {:.0} MB, {}", (spent() - from) / since.elapsed().as_secs_f64() / 10.0, weight(), frames(app, before, since));
}

#[test]
#[ignore]
fn files_work_in_a_real_window() {
    alone("files", |app, style, _| {
        let room = std::env::temp_dir().join(format!("dockyard-pliki-{}", std::process::id()));
        fs::create_dir_all(room.join("Zdjęcia")).unwrap();
        let dots: Vec<u8> = (0..300 * 200).flat_map(|i| [(i % 300 * 255 / 300) as u8, (i / 300) as u8, 200, 255]).collect();
        for name in ["morze.png", "góry.png", "Zdjęcia/las.png"] {
            fs::write(room.join(name), Picture::new(300, 200, dots.clone()).png()).unwrap();
        }
        fs::write(room.join("lista zakupów.txt"), "chleb\nmleko\n").unwrap();
        app.manage(files::Files::quiet());
        files::start(app);
        let own = &files::WINDOW;
        let since = Instant::now();
        let hwnd = files::trial(app, far(), room.to_string_lossy().into_owned()).unwrap();
        faces::ask(app, |host| host.show(files::WINDOW.label, true));
        println!("{style} okno na ekranie po {:.0} ms", since.elapsed().as_secs_f64() * 1000.0);
        until(app, own, "lista zakupów");
        wait(1200); // miniatury
        let seen = photo(app, own.label, &format!("files-{style}"));
        assert_or_leave(app, seen > 100_000, &format!("okno Pliki, punktów {seen}"));
        assert_or_leave(app, taskbar::title(hwnd).contains("dockyard-pliki"), &format!("na pasku nazywa się „{}”", taskbar::title(hwnd)));

        // Ktoś z zewnątrz dokłada plik, a okno samo to widzi.
        fs::write(room.join("nowy.txt"), "x").unwrap();
        until(app, own, "nowy");
        // Folder robi się przez to samo polecenie, którego używa okno.
        let made = tauri::async_runtime::block_on(files::change(app, hwnd.0 as isize, ::files::Act::Folder { at: room.to_string_lossy().into_owned(), name: Some("Faktury".into()) }));
        assert_or_leave(app, made.is_ok() && room.join("Faktury").is_dir(), "nowy folder leży na dysku");
        until(app, own, "Faktury");
        // Duży, prawdziwy folder. Tylko go czytamy.
        let since = Instant::now();
        files::open(app, Some("C:\\Windows\\System32".into()), None).unwrap();
        while since.elapsed() < Duration::from_secs(8) && !taskbar::title(hwnd).contains("System32") {
            wait(5);
        }
        println!("{style} System32 po {:.0} ms", since.elapsed().as_secs_f64() * 1000.0);
        wait(1500);
        photo(app, own.label, &format!("files-many-{style}"));
        rest(app, &format!("{style} Pliki otwarte i nieruszane"));
        files::close(app);
        wait(300);
        assert_or_leave(app, faces::hwnd(app, own.label).is_none() && !own.exists(), "zamknięte okno znika naprawdę");
        let _ = fs::remove_dir_all(&room);
    });
}

#[test]
#[ignore]
fn center_works_in_a_real_window() {
    alone("center", |app, style, _| {
        app.manage(Pins::default());
        app.manage(trash::Trash::default());
        app.manage(load::Meter::default());
        bars::start(app)();
        update::start(app);
        let own = &center_window::WINDOW;
        for (section, at, name, sign) in [
            (0, None, "look", "Styl"),
            (1, None, "overlays", "Launchpad"),
            (2, None, "widgets", "Pogoda"),
            (2, Some("limits"), "widgets-limits", "Konta na pasku"),
            (2, Some("openbot"), "widgets-openbot", "Ada"),
            (3, Some("calendar"), "connections", "Praca na niby"),
            (4, None, "fans", "Obudowa 1"),
            (5, None, "assistant", "ada@example.org"),
            (6, None, "program", "Język"),
        ] {
            if std::env::var("TRIAL_ONLY").is_ok_and(|only| only != name) {
                continue;
            }
            let since = Instant::now();
            let hwnd = center_window::trial(app, far(), section, at).unwrap();
            faces::ask(app, |host| host.show(center_window::WINDOW.label, true));
            println!("{style} {name}: na ekranie po {:.0} ms", since.elapsed().as_secs_f64() * 1000.0);
            made_up(app);
            // Okno, na które ktoś patrzy: część ruchu jest tylko wtedy. Klawiatura zostaje tam, gdzie była, bo to sama wiadomość.
            unsafe { windows::Win32::UI::WindowsAndMessaging::SendMessageW(hwnd, windows::Win32::UI::WindowsAndMessaging::WM_SETFOCUS, None, None) };
            until(app, own, sign);
            wait(1500);
            let seen = photo(app, own.label, &format!("center-{style}-{name}"));
            assert_or_leave(app, unsafe { IsWindowVisible(hwnd) }.as_bool() && seen > 100_000, &format!("Centrum, {name}: punktów {seen}"));
            rest(app, &format!("{style} {name} otwarte i nieruszane"));
            center_window::WINDOW.close(app);
            wait(300);
            assert_or_leave(app, faces::hwnd(app, own.label).is_none(), "zamknięte okno znika naprawdę");
        }
    });
}

/// Konta, agenci i kalendarze na niby, tą samą drogą co prawdziwe: zdarzeniami.
fn made_up(app: &AppHandle) {
    let source = |id: &str, kind: &str, used: u8| json!({ "id": id, "kind": kind, "on": true, "chosen": false, "who": "ada@example.org", "usage": { "session": { "used": used, "resets": null }, "week": { "used": 20, "resets": null } }, "trouble": null, "seen": 1, "busy": false });
    let agent = |id: &str, name: &str, status: &str| json!({ "id": id, "name": name, "status": status, "since": 1, "routines": [], "unsure": false });
    let calendar = |id: u8, name: &str, color: &str| json!({ "id": id, "name": name, "color": color, "on": true, "host": "example.org", "seen": 1, "busy": false, "trouble": null });
    for (event, news) in [
        ("parts", json!({ "assistant": true })),
        ("limits", json!({ "sources": [source("claude", "claude", 34), source("codex", "codex", 71)], "options": {}, "about": null })),
        ("openbot", json!({ "installed": true, "version": "0.96.7", "running": true, "scripts": true, "server": false, "trouble": null, "agents": [agent("a", "Ada", "working"), agent("b", "Bruno", "ready")] })),
        ("openbot-chats", json!({ "allowed": true, "lasts": {} })),
        ("calendars", json!({ "calendars": [calendar(1, "Praca na niby", "teal"), calendar(2, "Dom na niby", "coral")], "most": 10, "google": { "ready": false } })),
        ("music", json!({ "track": null, "player": false, "starting": false, "others": true, "place": "own", "places": [{ "id": "own", "name": "Dockyard" }, { "id": "aeri", "name": "Aeri" }] })),
        ("install", json!([])),
        ("gauges", json!({ "cpu": true, "memory": true, "disk": false, "cpu_heat": false, "gpu_heat": true })),
    ] {
        if !std::env::var("TRIAL_SKIP").is_ok_and(|skip| skip.split(',').any(|one| one == event)) {
            app.emit(event, news).unwrap();
        }
    }
}
