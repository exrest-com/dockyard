//! Asystent, podglądy okien i duże okno GitHuba w prawdziwych oknach poza ekranem, z rozmową i oknami na niby.
//! `cargo test -p dockyard -- --ignored --exact trial::agent::assistant_works_in_real_windows --nocapture`, po kilkanaście sekund.

use super::*;
use crate::{agent::panes, github_window, preview};
use canvas::{
    color::rgb,
    host::Spec,
    node::{blank, Node},
    stage::{Cx, Stage, View},
};
use face::assistant::island;
use popups::Order;
use std::sync::mpsc::Receiver;

/// Program bez paska i bez sieci: tylko okna, które rysujemy sami.
pub fn alone(name: &str, work: impl FnOnce(&AppHandle, &str, Receiver<Order>) + Send + 'static) {
    let style = std::env::var("TRIAL_STYLE").unwrap_or_else(|_| "macos".into());
    let room = std::env::temp_dir().join(format!("dockyard-{name}-{}", std::process::id()));
    fs::create_dir_all(&room).unwrap();
    fs::create_dir_all(shots()).unwrap();
    fs::write(room.join("config.json"), json!({ "look": { "base": style }, "replace_taskbar": true }).to_string()).unwrap();
    let home = room.clone();
    let app = tauri::Builder::default()
        .any_thread()
        .setup(move |app| {
            app.manage(Store::open(home));
            app.manage(Dock::default());
            app.manage(Taskbar::default());
            app.manage(Pills::default());
            app.manage(PopupTurn::default());
            app.manage(Icons::default());
            app.manage(github_window::Desk::default()); // prośby do GitHuba nigdzie nie trafiają
            app.manage(OpenBot::new(std::sync::mpsc::channel().0, None));
            let app = app.handle().clone();
            faces::start(&app).unwrap();
            let asked = popups::listen(&app);
            std::thread::spawn(move || {
                let _leave = Leave(app.clone());
                std::thread::sleep(Duration::from_millis(1500)); // tapeta
                work(&app, &style, asked);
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

fn shots() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(".preview/native")
}

pub fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn is_shown(app: &AppHandle, label: &str) -> bool {
    faces::hwnd(app, label).is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) }.as_bool())
}

/// Zapisuje obraz okna i mówi, ile na nim widać.
pub fn photo(app: &AppHandle, label: &str, name: &str) -> usize {
    let Some(hwnd) = faces::hwnd(app, label) else { return 0 };
    let picture = seen(hwnd);
    fs::write(shots().join(format!("{name}.png")), picture.png()).unwrap();
    painted(&picture)
}

/// Spełnia prośby wyspy, tak jak robi to program, i zapamiętuje wszystkie.
fn serve(app: &AppHandle, asked: &Receiver<Order>, heard: &mut Vec<String>) {
    for order in asked.try_iter() {
        match order {
            Order::Island(act) => {
                heard.push(format!("{act:?}"));
                if matches!(act, island::Act::Shown(_) | island::Act::Aura(_)) {
                    panes::take_island(app, act);
                }
            }
            Order::Assistant(act) => heard.push(format!("{act:?}")),
            _ => {}
        }
    }
}

#[test]
#[ignore]
fn assistant_works_in_real_windows() {
    alone("assistant", |app, style, asked| {
        let mut heard = Vec::new();
        let mut serve = |ms: u64| {
            for _ in 0..ms / 50 {
                wait(50);
                serve(app, &asked, &mut heard);
            }
            heard.clone()
        };
        let bare = weight();
        // Pierwsze polecenie, zanim powstało jakiekolwiek okno.
        let since = Instant::now();
        panes::hear(app, &json!({ "kind": "user", "text": "Otwórz notatnik i napisz listę zakupów" }));
        let _ = faces::ask(app, |_| ());
        let made = since.elapsed();
        panes::hear(app, &json!({ "kind": "step", "text": "Otwieram Notatnik" }));
        serve(900);
        assert_or_leave(app, is_shown(app, "island"), &format!("wyspa powstała po {:.1} ms i jest na ekranie", made.as_secs_f64() * 1000.0));
        let dots = photo(app, "island", &format!("island-{style}"));
        assert_or_leave(app, dots > 1000, &format!("wyspa pokazuje punktów {dots}"));
        let dots = photo(app, "aura", &format!("aura-{style}"));
        assert_or_leave(app, is_shown(app, "aura") && dots > 2000, &format!("poświata świeci, punktów {dots}"));
        // Rozmowa otwiera się, więc wyspa schodzi z ekranu.
        let since = Instant::now();
        let made = faces::open(app, Spec { quiet: false, ..Spec::overlay("assistant", "Asystent", win::AWAY) }, || face::assistant::Assistant::new(std::rc::Rc::new(|_| {}))).unwrap();
        let said = |who: &str, text: &str| json!({ "who": who, "text": text });
        let talk = json!({ "messages": [said("user", "Otwórz notatnik"), said("step", "Otwieram Notatnik"), said("assistant", "Notatnik jest otwarty.")], "busy": false, "shown": true, "ready": true });
        faces::post(app, move |host| {
            host.with("assistant", |stage: &mut Stage<face::assistant::Assistant>| stage.view.load(serde_json::from_value(talk).unwrap(), &mut stage.cx));
        });
        let far = win::Screen { monitor: win::AWAY, work: RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 }, scale: 1.0 };
        panes::settle(app, made, &far);
        panes::appear(app);
        let opened = since.elapsed();
        panes::hear(app, &json!({ "kind": "window", "shown": true }));
        serve(700);
        let dots = photo(app, "assistant", &format!("assistant-{style}"));
        assert_or_leave(app, is_shown(app, "assistant") && dots > 50_000, &format!("rozmowa otwarta po {:.1} ms, punktów {dots}", opened.as_secs_f64() * 1000.0));
        assert_or_leave(app, !is_shown(app, "island") && !panes::is_seen(), "wyspa ustąpiła rozmowie");
        panes::hear(app, &json!({ "kind": "ask", "id": 7, "question": "Czy wysłać wiadomość do Ady?" }));
        serve(600);
        photo(app, "assistant", &format!("assistant-ask-{style}"));
        let names = faces::ask(app, |host| host.roles("assistant").into_iter().map(|item| item.2).collect::<Vec<_>>()).unwrap();
        assert_or_leave(app, names.iter().any(|name| name.contains("Ady")), "pytanie o zgodę widzi też czytnik ekranu");
        panes::vanish(app);
        wait(110);
        panes::put_away(app);
        panes::hear(app, &json!({ "kind": "window", "shown": false }));
        panes::hear(app, &json!({ "kind": "done", "ms": 4200.0 }));
        serve(500);
        assert_or_leave(app, !is_shown(app, "assistant"), "rozmowa schowana");
        // Kółko pojawia się od razu i samo znika.
        panes::touch(app, [-19500, -19500, -19400, -19460]);
        let _ = faces::ask(app, |_| ());
        wait(120);
        let dots = photo(app, "touch", &format!("touch-{style}"));
        assert_or_leave(app, is_shown(app, "touch") && dots > 100, &format!("krąg w miejscu kliknięcia, punktów {dots}"));
        serve(900);
        assert_or_leave(app, !is_shown(app, "touch"), "krąg zniknął sam");
        // Wynik gaśnie po chwili, a razem z nim wyspa i poświata.
        let heard = serve(9000);
        assert_or_leave(app, !is_shown(app, "island") && !is_shown(app, "aura"), "po skończonej pracy nic nie zostało na ekranie");
        assert_or_leave(app, heard.iter().any(|act| act == "Shown(false)"), &format!("prośby: {heard:?}"));
        // Rozmowa głosem: poświata jest cały czas w ruchu.
        panes::hear(app, &json!({ "kind": "voice", "phase": "listening", "phrase": "", "problem": null, "mic": true, "engine": "openai" }));
        serve(1000);
        let (from, since) = (spent(), Instant::now());
        for n in 0..90u32 {
            panes::hear(app, &json!({ "kind": "level", "level": f64::from(n % 10) / 10.0 }));
            wait(33);
        }
        println!("{style} słuchanie z poświatą: {:.1}% rdzenia", (spent() - from) / since.elapsed().as_secs_f64() / 10.0);
        let dots = photo(app, "aura", &format!("aura-voice-{style}"));
        assert_or_leave(app, is_shown(app, "island") && dots > 2000, &format!("głos: wyspa i poświata, punktów {dots}"));
        photo(app, "island", &format!("island-voice-{style}"));
        panes::hear(app, &json!({ "kind": "voice", "phase": "off", "phrase": "", "problem": null, "mic": false, "engine": "openai" }));
        serve(2500);
        assert_or_leave(app, !is_shown(app, "island") && !is_shown(app, "aura"), "po rozmowie nic nie zostało na ekranie");
        println!("{style} pamięć: {bare:.0} MB przed oknami, {:.0} MB po wszystkim", weight());
    });
}

/// Jednolite okno, żeby miniatura miała kolor, którego nie ma nigdzie indziej.
struct Flat(u32);

impl View for Flat {
    type Msg = ();
    fn view(&mut self, _: &mut Cx) -> Node<()> {
        blank().full().fill(rgb(self.0))
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

#[test]
#[ignore]
fn previews_work_in_real_windows() {
    alone("previews", |app, style, _| {
        let mut windows = Vec::new();
        for (n, color) in [(0, 0xff0000), (1, 0x00ff00)] {
            let area = RECT { left: -20000 + n * 900, top: -18000, right: -19200 + n * 900, bottom: -17500 };
            let label = format!("flat-{n}");
            let hwnd = faces::open(app, Spec::overlay(&label, "Okno na niby", area), move || Flat(color)).unwrap();
            faces::ask(app, move |host| host.show(&label, true));
            windows.push(hwnd);
        }
        wait(300);
        let shot = preview::trial(app, &windows, |hwnd| seen(hwnd));
        let Some((picture, spots)) = shot else { return assert_or_leave(app, false, "podgląd się nie ułożył") };
        fs::write(shots().join(format!("preview-{style}.png")), picture.png()).unwrap();
        assert_or_leave(app, painted(&picture) > 5000, &format!("panel podglądu, punktów {}", painted(&picture)));
        for (n, spot) in spots.iter().enumerate() {
            let at = (((spot.top + spot.bottom) / 2) as u32 * picture.w + ((spot.left + spot.right) / 2) as u32) as usize * 4;
            println!("miniatura {n}: {spot:?}, środek BGRA {:?}", &picture.data[at..at + 4]);
        }
    });
}

#[test]
#[ignore]
fn github_works_in_a_real_window() {
    alone("github", |app, style, _| {
        let far = win::Screen { monitor: RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 }, work: RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 }, scale: 1.0 };
        let since = Instant::now();
        let hwnd = github_window::trial(app, far).unwrap();
        let label = github_window::WINDOW.label;
        github_window::put(app, label, |view, cx| view.set(serde_json::from_value(repositories()).unwrap(), cx));
        faces::ask(app, move |host| host.show(label, true));
        println!("{style} duże okno gotowe po {:.0} ms", since.elapsed().as_secs_f64() * 1000.0);
        wait(900);
        let dots = photo(app, label, &format!("github-window-{style}"));
        assert_or_leave(app, unsafe { IsWindowVisible(hwnd) }.as_bool() && dots > 100_000, &format!("okno GitHuba, punktów {dots}"));
        let (from, since) = (spent(), Instant::now());
        wait(3000);
        println!("{style} otwarte i nieruszane: {:.1}% rdzenia, pamięć {:.0} MB", (spent() - from) / since.elapsed().as_secs_f64() / 10.0, weight());
        github_window::WINDOW.close(app);
        wait(300);
        assert_or_leave(app, faces::hwnd(app, label).is_none() && !github_window::WINDOW.exists(), "zamknięte okno znika naprawdę");
    });
}

/// Trzy repozytoria na niby.
pub fn repositories() -> Value {
    let when = "2026-12-25T09:05:07.000Z";
    let who = json!({ "login": "ktos", "name": "Ktoś", "avatar": "" });
    let repos: Vec<Value> = ["panel", "sklep", "strona"].iter().map(|name| json!({ "name": format!("firma/{name}"), "owner": "firma", "about": "Przykład", "url": "", "private": true, "archived": false, "pushed": when, "open": 1, "ci": "good" })).collect();
    let changes: Vec<Value> = (0..12).map(|n| json!({ "id": format!("x:{n}"), "kind": "opened", "repo": "firma/panel", "title": format!("Zmiana numer {n}"), "number": 40 + n, "count": 1, "into": null, "who": "ktos", "when": when, "url": "" })).collect();
    json!({ "now": { "me": who, "owners": [who, { "login": "firma", "name": "Firma", "avatar": "" }], "repos": repos, "changes": changes }, "trouble": null, "unread": ["x:0"], "added": [] })
}
