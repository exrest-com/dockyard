//! Obrazki okienek pogody, kalendarza, zasobnika i powiadomień: `cargo run -p face --example cards -- <folder> [nazwa…]`.
//! Dane są zmyślone. `PREVIEW_LANG=en` daje angielskie napisy.

mod desk;

use canvas::{geom::Size, gfx::Picture, stage::{Key, Mods, Pointer, Stage}};
use desk::Desk;
use face::{album, calendar, keys, meters::Load, notices, popup::Popup, sky, theme, tray, weather};
use serde_json::{json, Value};
use std::rc::Rc;

/// Style i motywy, a obok nich końcówka nazwy obrazka.
const LOOKS: [(&str, bool, &str); 6] = [("dockyard", false, "dark"), ("dockyard", true, "light"), ("macos", false, "mac-dark"), ("macos", true, "mac-light"), ("island", false, "island-dark"), ("island", true, "island-light")];

fn wear(desk: &Desk, (style, light, _): (&str, bool, &str)) {
    desk.style(style);
    let mut look = theme::look().as_ref().clone();
    if style == "macos" {
        look.explorer = "columns".into();
    }
    theme::set(look, light);
}

/// Otwarte okienko o takiej karcie, już po wejściu.
fn open<V: Popup>(desk: &Desk, card: V, w: f32, h: f32) -> Stage<V> {
    let mut stage = desk.stage(card, Size { w: w + 16.0, h: h + 20.0 }, 1.0);
    stage.view.frame().open(None, &mut stage.cx);
    stage.view.opened(&mut stage.cx);
    stage
}

fn run<V: Popup>(stage: &mut Stage<V>, from: f64, to: f64) {
    let mut now = from;
    while now <= to {
        stage.frame(now);
        now += 20.0;
    }
}

/// Tyle razy Tab, aż obwódka stanie tam, gdzie trzeba.
fn tab<V: Popup>(stage: &mut Stage<V>, times: usize, back: bool, from: f64) {
    for i in 0..times {
        let now = from + 10.0 * i as f64;
        stage.key(Key::Down(keys::TAB, Mods { shift: back, ..Mods::default() }), now);
        stage.frame(now);
    }
    let now = from + 10.0 * times as f64;
    run(stage, now, now + 600.0);
}

/* ---- pogoda ---- */

fn forecast(options: Value) -> sky::Weather {
    let hours: Vec<_> = (0..12).map(|i| format!("2026-12-25T{}:00", 10 + i)).collect();
    let days: Vec<_> = (0..7).map(|i| format!("2026-12-{}", 25 + i)).collect();
    let codes: Vec<_> = (0..12).map(|i| [73, 71, 3, 2][i % 4]).collect();
    let warm: Vec<_> = (0..12).map(|i| -3.0 + i as f64 / 2.0).collect();
    serde_json::from_value(json!({ "place": { "name": "Przykładowo" }, "show_place": true, "options": options, "data": {
        "current": { "temperature_2m": -2.6, "apparent_temperature": 1, "wind_speed_10m": 9, "relative_humidity_2m": 80, "weather_code": 73, "is_day": 1 },
        "hourly": { "time": hours, "weather_code": codes, "is_day": vec![1; 12], "temperature_2m": warm },
        "daily": { "time": days, "weather_code": [73, 71, 3, 2, 1, 61, 95], "temperature_2m_min": [-5, -7, -3, 0, 1, 2, 4], "temperature_2m_max": [-1, -2, 1, 4, 6, 7, 9], "precipitation_probability_max": [90, 60, 10, 0, 5, 80, 95] } } })).expect("prognoza")
}

fn weather(desk: &Desk) {
    let card = || weather::Card::new(Rc::new(|_| ()));
    for (style, light, edge) in [("dockyard", false, "bottom"), ("macos", true, "top")] {
        for (name, off) in [("everything", json!({})), ("no-details", json!({ "details": false })), ("no-hours", json!({ "hours": false })), ("no-days", json!({ "days": false })),
            ("only-days", json!({ "details": false, "hours": false })), ("only-hours", json!({ "details": false, "days": false })), ("only-now", json!({ "details": false, "hours": false, "days": false }))] {
            wear(desk, (style, light && name != "everything", ""));
            let mut stage = open(desk, card(), 360.0, 464.0);
            stage.view.set(1, Ok(forecast(off)), &mut stage.cx);
            run(&mut stage, 0.0, 900.0);
            desk.save(&format!("w-{edge}-{name}"), &stage);
        }
    }
    for (code, day, name) in [(0, 1, "clear"), (0, 0, "night"), (2, 1, "partly"), (3, 1, "cloudy"), (45, 1, "fog"), (65, 1, "rain"), (95, 1, "storm")] {
        wear(desk, LOOKS[0]);
        let mut report = forecast(json!({}));
        let current = &mut report.data.as_mut().expect("prognoza").current;
        (current.weather_code, current.is_day) = (code, day);
        let mut stage = open(desk, card(), 360.0, 464.0);
        stage.view.set(1, Ok(report), &mut stage.cx);
        run(&mut stage, 0.0, 3000.0);
        desk.save(&format!("w-sky-{name}"), &stage);
    }
    for look in &LOOKS[4..] {
        wear(desk, *look);
        let mut stage = open(desk, card(), 360.0, 464.0);
        stage.view.set(1, Ok(ahead()), &mut stage.cx);
        run(&mut stage, 0.0, 900.0);
        desk.save(&format!("i-weather-{}", if look.1 { "light" } else { "dark" }), &stage);
    }
    for look in [LOOKS[0], LOOKS[3]] {
        wear(desk, look);
        let mut stage = open(desk, card(), 360.0, 464.0);
        run(&mut stage, 0.0, 300.0);
        desk.save(&format!("w-loading-{}", look.2), &stage);
        stage.view.set(1, Ok(forecast(json!({}))), &mut stage.cx);
        stage.frame(320.0);
        stage.press("place", 340.0);
        run(&mut stage, 340.0, 700.0);
        desk.save(&format!("w-finder-{}", look.2), &stage);
        stage.key(Key::Typed("Krak".into()), 720.0);
        run(&mut stage, 720.0, 1000.0);
        let places = ["Kraków", "Krakowiany", "Krakovec"].map(|name| sky::Place { name: name.into(), region: "Małopolskie, Polska".into(), ..Default::default() });
        stage.view.found("Krak", Ok(places.to_vec()), &mut stage.cx);
        stage.frame(1020.0);
        desk.save(&format!("w-found-{}", look.2), &stage);
        tab(&mut stage, 3, false, 1030.0);
        desk.save(&format!("w-found-focus-{}", look.2), &stage);
        tab(&mut stage, 3, true, 1700.0);
        stage.key(Key::Down(keys::BACK, Mods { ctrl: true, ..Mods::default() }), 2400.0);
        stage.press("here", 2400.0);
        stage.view.located(2, Err("Windows nie podaje położenia.".into()), &mut stage.cx);
        stage.frame(2420.0);
        desk.save(&format!("w-blocked-{}", look.2), &stage);
    }
}

/* ---- kalendarz ---- */

/// Niedziela 27 grudnia 2026, 10:20 w Warszawie, a dla wyspy środa 30 grudnia, 16:14.
const SUNDAY: i64 = 1_798_329_600 + 9 * 3600 + 20 * 60;
const WEDNESDAY: i64 = SUNDAY + 3 * 86_400 + 5 * 3600 + 54 * 60;
const MEET: &str = "https://meet.google.com/abc-defg-hij";

fn calendars(now: i64, list: &[(&str, &str)]) -> Vec<calendar::Calendar> {
    list.iter().enumerate().map(|(i, (name, color))| serde_json::from_value(json!({ "id": i + 1, "name": name, "color": color, "on": true, "seen": now - 300 })).expect("kalendarz")).collect()
}

fn event(calendar: u8, title: Option<&str>, start: &str, end: &str, place: Option<&str>, meeting: bool) -> calendar::Event {
    serde_json::from_value(json!({ "calendar": calendar, "title": title, "place": place, "meeting": meeting.then_some(MEET), "start": start, "end": end, "whole": start.ends_with("T00:00:00") })).expect("wydarzenie")
}

fn some() -> Vec<calendar::Event> {
    vec![
        event(1, Some("Przegląd tygodnia"), "2026-12-27T08:00:00", "2026-12-27T09:00:00", None, false),
        event(1, Some("Rozmowa z zespołem o planach na pierwszy kwartał"), "2026-12-27T10:00:00", "2026-12-27T11:00:00", Some("Sala konferencyjna na trzecim piętrze"), true),
        event(2, Some("Obiad u babci"), "2026-12-27T14:00:00", "2026-12-27T16:30:00", Some("Lipowa 8"), false),
        event(3, Some("Drugi dzień świąt"), "2026-12-26T00:00:00", "2026-12-27T00:00:00", None, false),
        event(2, Some("Narty"), "2026-12-28T00:00:00", "2026-12-31T00:00:00", Some("Szczyrk"), false),
        event(1, Some("Nocne wdrożenie"), "2026-12-28T22:00:00", "2026-12-29T02:00:00", None, false),
        event(1, Some("Telefon"), "2026-12-29T09:15:00", "2026-12-29T09:15:00", None, true),
        event(3, Some("Nowy Rok"), "2027-01-01T00:00:00", "2027-01-02T00:00:00", None, false),
        event(1, Some("<img src=x onerror=alert(1)>"), "2026-12-10T12:00:00", "2026-12-10T13:00:00", None, false),
        event(2, None, "2026-12-10T12:00:00", "2026-12-10T13:00:00", None, false),
        event(3, Some("Dzień"), "2026-12-10T00:00:00", "2026-12-11T00:00:00", None, false),
    ]
}

/// Okienko pod zegarem i to, o co prosi: odpowiedzi daje `answer`.
fn month(desk: &Desk, clock: fn() -> (i64, i64), size: (f32, f32), all: Vec<calendar::Calendar>, list: &[calendar::Event]) -> Stage<calendar::Card> {
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tell = asked.clone();
    let mut stage = open(desk, calendar::Card::new(Rc::new(move |act| tell.borrow_mut().push(act)), clock), size.0, size.1);
    stage.view.set(all, &mut stage.cx);
    for act in asked.take() {
        if let calendar::Act::Events { turn, part, .. } = act {
            stage.view.events(turn, part, list.to_vec(), &mut stage.cx);
        }
    }
    stage
}

fn calendar(desk: &Desk) {
    let clock = || (SUNDAY * 1000, 60);
    let three = [("Praca", "accent"), ("Dom", "amber"), ("Święta w Polsce", "violet")];
    for look in &LOOKS[..4] {
        wear(desk, *look);
        let mut stage = month(desk, clock, (340.0, 760.0), calendars(SUNDAY, &three), &some());
        run(&mut stage, 0.0, 900.0);
        desk.save(&format!("calendar-{}", look.2), &stage);
        tab(&mut stage, 3, false, 900.0);
        stage.key(Key::Down(keys::LEFT, Mods::default()), 1550.0);
        run(&mut stage, 1550.0, 1800.0);
        desk.save(&format!("calendar-focus-{}", look.2), &stage);
        stage.cx.blur();
        stage.press(canvas::node::Id::from("day").of(face::time::days(2026, 12, 10) as usize), 1820.0);
        run(&mut stage, 1820.0, 2100.0);
        desk.save(&format!("calendar-day-{}", look.2), &stage);
    }
    wear(desk, LOOKS[0]);
    let mut stage = month(desk, clock, (340.0, 760.0), Vec::new(), &[]);
    run(&mut stage, 0.0, 900.0);
    desk.save("calendar-none", &stage);
    let mut lost = calendars(SUNDAY, &three[..2]);
    lost[0].trouble = Some("Nie udało się połączyć. Dockyard spróbuje ponownie".into());
    lost[1].on = false;
    let mut stage = month(desk, clock, (340.0, 760.0), lost, &some());
    run(&mut stage, 0.0, 900.0);
    desk.save("calendar-trouble", &stage);
    let mut stage = month(desk, clock, (340.0, 760.0), calendars(SUNDAY, &[("Praca", "teal")]), &[]);
    run(&mut stage, 0.0, 900.0);
    desk.save("calendar-empty", &stage);
    let many: Vec<_> = (0..30).map(|i| {
        let hour = 11 + i % 12;
        let title = format!("Spotkanie numer {} z bardzo długim tytułem, który zajmuje więcej niż dwa wiersze i musi się gdzieś skończyć", i + 1);
        event(1, Some(&title), &format!("2026-12-27T{hour}:00:00"), &format!("2026-12-27T{hour}:30:00"), None, false)
    }).collect();
    let mut stage = month(desk, clock, (340.0, 540.0), calendars(SUNDAY, &three), &many);
    run(&mut stage, 0.0, 900.0);
    desk.save("calendar-many", &stage);

    let plan = [
        event(1, Some("Przegląd tygodnia"), "2026-12-31T09:00:00", "2026-12-31T10:00:00", Some("Sala na trzecim piętrze"), true),
        event(2, Some("Obiad u babci"), "2026-12-31T14:00:00", "2026-12-31T16:30:00", Some("Lipowa 8"), false),
        event(1, Some("Telefon do biura"), "2027-01-01T11:15:00", "2027-01-01T11:45:00", None, false),
        event(2, Some("Narty"), "2027-01-02T08:00:00", "2027-01-02T18:00:00", Some("Szczyrk"), false),
    ];
    for look in &LOOKS[4..] {
        wear(desk, *look);
        for (name, weather, on) in [("i-calendar", true, false), ("i-calendar-with-a-plan", true, true), ("i-calendar-alone", false, false), ("i-calendar-plan-alone", false, true)] {
            let all = if on { calendars(WEDNESDAY, &three[..2]) } else { Vec::new() };
            let mut stage = month(desk, || (WEDNESDAY * 1000, 60), (690.0, 560.0), all, &plan);
            stage.view.weather(1, weather.then(ahead), &mut stage.cx);
            run(&mut stage, 0.0, 900.0);
            desk.save(&format!("{name}-{}", if look.1 { "light" } else { "dark" }), &stage);
        }
    }
}

/// Prognoza z prób wyspy.
fn ahead() -> sky::Weather {
    let hours: Vec<_> = (0..12).map(|i| format!("2026-12-{}T{:02}:00", 28 + (14 + i) / 24, (14 + i) % 24)).collect();
    let days = ["2026-12-28", "2026-12-29", "2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02", "2027-01-03"];
    serde_json::from_value(json!({ "place": { "name": "Przykładowo" }, "show_place": true, "options": {}, "data": {
        "current": { "temperature_2m": -3, "apparent_temperature": -8, "wind_speed_10m": 14, "relative_humidity_2m": 81, "weather_code": 73, "is_day": 1 },
        "hourly": { "time": hours, "weather_code": (0..12).map(|i| if i % 4 > 0 { 73 } else { 3 }).collect::<Vec<_>>(), "is_day": (0..12).map(|i| u8::from(i < 3)).collect::<Vec<_>>(), "temperature_2m": [-3, -3, -4, -5, -6, -6, -7, -8, -8, -7, -7, -6] },
        "daily": { "time": days, "weather_code": [73, 3, 2, 0, 61, 71, 3], "temperature_2m_min": [-8, -6, -5, -7, -2, 0, -1], "temperature_2m_max": [-3, -1, 1, 0, 3, 4, 2], "precipitation_probability_max": [70, 20, 5, 0, 80, 40, 10] } } })).expect("prognoza")
}

/* ---- ukryte ikony ---- */

fn tray(desk: &Desk) {
    // Niebieskie kółko.
    let dot = {
        let inside = |x: usize, y: usize| if (x as f32 - 39.5).hypot(y as f32 - 39.5) < 32.0 { [0x66, 0xcc, 0xff, 0xff] } else { [0; 4] };
        Picture::from_rgba(80, 80, (0..80 * 80).flat_map(|i| inside(i % 80, i / 80)).collect())
    };
    let icons = |count: usize| (0..count).map(|i| tray::Icon { id: format!("i{i}"), tip: format!("Program {i}"), image: Some(dot.clone()) }).collect::<Vec<_>>();
    const GB: u64 = 1 << 30;
    let load = |heat: bool| -> Load {
        serde_json::from_value(json!({ "cpu": 16, "cpu_heat": heat.then_some(48), "memory": { "used": 18 * GB, "total": 32 * GB }, "disks": [{ "letter": "C", "used": 90 * GB, "total": 100 * GB }], "gpu": heat.then(|| json!({ "name": "NVIDIA GeForce RTX 5070", "heat": 89 })) })).expect("obciążenie")
    };
    for (name, count, meters, heat, look) in [("popups-tray-bottom", 6, true, true, 0), ("popups-tray-top", 6, true, true, 2), ("tray-load-dark", 11, false, true, 0), ("tray-load-light", 11, false, true, 1), ("tray-load-only", 0, false, false, 0), ("tray-empty", 0, true, true, 0), ("tray-load-mac-light", 11, false, true, 3), ("tray-many", 90, false, true, 0), ("tray-load-island-dark", 11, false, true, 4)] {
        wear(desk, LOOKS[look]);
        let mut stage = open(desk, tray::Card::new(Rc::new(|_| ())), 384.0, 440.0);
        stage.view.set(icons(count), &mut stage.cx);
        stage.view.parts(meters, &mut stage.cx);
        stage.view.load(1, Some(load(heat)), &mut stage.cx);
        run(&mut stage, 0.0, 1400.0);
        desk.save(name, &stage);
        if name == "tray-many" || name == "tray-load-light" {
            tab(&mut stage, 1, false, 1400.0);
            desk.save(&format!("{name}-focus"), &stage);
            tab(&mut stage, 6, true, 2100.0);
            desk.save(&format!("{name}-focus-last"), &stage);
        }
    }
}

/* ---- powiadomienia ---- */

/// Środa 23 grudnia 2026, 18:30 w Warszawie.
const EVENING: i64 = 1798047000;
const LONG: &str = "Cześć! Wysyłam plan na piątek: zaczynamy o dziewiątej, potem przegląd zgłoszeń, a po obiedzie próba nowej wersji na dwóch komputerach.\nDaj znać, czy pora pasuje, bo sala jest wolna tylko do piętnastej i trzeba ją zająć jeszcze dziś. Jeśli wolisz wtorek, też się da, ale wtedy bez projektora.";

fn group(name: &str, target: bool, notes: &[(i64, &str, &str, bool)]) -> notices::Group {
    let notes = notes.iter().enumerate().map(|(i, (minutes, title, text, fresh))| notices::Note { id: (name.len() * 100 + i) as u32, when: (EVENING - minutes * 60) * 1000, title: (*title).into(), text: (*text).into(), fresh: *fresh }).collect();
    notices::Group { id: name.into(), name: name.into(), target: target.then(|| "blue".into()), notes }
}

fn notices(desk: &Desk) {
    let blue = Picture::from_rgba(72, 72, (0..72 * 72).flat_map(|i| {
        let (x, y) = ((i % 72) as f32 - 35.5, (i / 72) as f32 - 35.5);
        let corner = ((x.abs() - 18.0).max(0.0)).hypot((y.abs() - 18.0).max(0.0));
        if x.hypot(y) < 15.75 { [0xe4, 0xee, 0xfb, 0xff] } else if corner < 18.0 { [0x4a, 0x8f, 0xe0, 0xff] } else { [0; 4] }
    }).collect());
    album::put(album::Key::Icon("blue".into()), Some(blue));
    let lists = vec![
        group("Rozmowy", true, &[(0, "Ania", "Jesteś? Mam pytanie o jutro.", true), (12, "Ania", LONG, true), (95, "Zespół", "Bartek: gotowe, można sprawdzać", false), (1450, "Bartek", "Dzięki!", false), (4880, "Celina", "Zdjęcia z wyjazdu", false)]),
        group("Poczta", true, &[(31, "Przegląd tygodnia", LONG, true)]),
        group("Kalendarz", true, &[(2070, "Spotkanie za 15 minut", "Sala na parterze, 8:15", false), (29_430, "Urodziny Darka", "", false)]),
        group("Kopia zapasowa systemu i wszystkich dysków na tym komputerze", false, &[(558_990, "", "", false)]),
    ];
    let count = |groups: &[notices::Group]| groups.iter().map(|group| group.notes.len()).sum();
    let news = |groups: &[notices::Group]| notices::News { access: notices::Access::Allowed, trouble: false, total: count(groups), groups: groups.to_vec() };
    let card = |look: usize, news: notices::News| {
        wear(desk, LOOKS[look]);
        let mut stage = open(desk, notices::Card::new(Rc::new(|_| ()), || (EVENING * 1000, 60)), 384.0, 620.0);
        stage.view.set(news, &mut stage.cx);
        run(&mut stage, 0.0, 900.0);
        stage
    };
    let press = |stage: &mut Stage<notices::Card>, name: &str, now: f64| {
        let id = stage.roles().find(|(_, _, said, ..)| *said == name).and_then(|found| found.0).expect("jest taki guzik");
        stage.press(id, now);
        run(stage, now, now + 700.0);
    };
    for (i, look) in LOOKS.iter().enumerate() {
        let mut stage = card(i, news(&lists));
        desk.save(&format!("notices-{}", look.2), &stage);
        press(&mut stage, words::pick("Pokaż całość", "Show all of it"), 1000.0);
        press(&mut stage, words::pick("jeszcze 4", "4 more"), 2000.0);
        let second = stage.roles().filter(|(_, _, said, ..)| *said == "Ania").nth(1).expect("drugi wpis").4;
        stage.pointer(Pointer::Move(second.center()), 3000.0);
        run(&mut stage, 3000.0, 3300.0);
        desk.save(&format!("notices-wide-{}", look.2), &stage);
    }
    let mut stage = card(2, news(&lists));
    stage.key(Key::Down(keys::DOWN, Mods::default()), 1000.0);
    run(&mut stage, 1000.0, 1300.0);
    desk.save("notices-focus", &stage);
    tab(&mut stage, 1, false, 1400.0);
    desk.save("notices-focus-cross", &stage);
    tab(&mut stage, 1, false, 2100.0);
    desk.save("notices-focus-more", &stage);
    desk.save("notices-stale", &card(1, notices::News { trouble: true, total: 239, ..news(&lists) }));
    let (x, y) = ("x".repeat(140), "y".repeat(800));
    let evil = [group("<img src=x onerror=alert(1)>", true, &[(3, "<b>gruby</b>", "<script>window.stolen = 1</script>\n<img src=x onerror='window.stolen = 1'>", false), (4, &x, &y, false)])];
    let mut stage = card(1, news(&evil));
    press(&mut stage, words::pick("jeszcze 1", "1 more"), 1000.0);
    desk.save("notices-text", &stage);
    use notices::Access::*;
    for (name, look, access, trouble) in [("denied", 0, Denied, false), ("denied-light", 3, Denied, false), ("unasked", 1, Unasked, false), ("silent", 0, Allowed, true), ("checking", 0, Unknown, false), ("none", 3, Allowed, false)] {
        desk.save(&format!("notices-{name}"), &card(look, notices::News { access, trouble, ..Default::default() }));
    }
}

fn main() {
    let desk = Desk::open();
    weather(&desk);
    calendar(&desk);
    tray(&desk);
    notices(&desk);
}
