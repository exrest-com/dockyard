//! Centrum sterowania w obu wyglądach.

use super::*;
use canvas::{geom::{pt, Rect, Size}, gfx::Gfx, stage::{Button, Mods, Pointer, Stage}};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

/// Okienko na scenie i wszystko, o co poprosiło.
struct Rig {
    stage: Stage<Quick>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

fn sound() -> Value {
    json!({ "output": { "level": 62, "muted": false }, "input": { "level": 80, "muted": false },
        "outputs": [{ "id": "a", "name": "Głośniki", "adapter": "Realtek", "current": true }, { "id": "b", "name": "Słuchawki bezprzewodowe", "adapter": "USB Audio", "current": false }],
        "inputs": [{ "id": "m", "name": "Mikrofon", "adapter": "USB Audio", "current": true }],
        "apps": [{ "id": "x", "name": "Discord", "target": "x", "level": 70, "muted": false }, { "id": "y", "name": "Przeglądarka", "target": "y", "level": 100, "muted": false }, { "id": "z", "name": "Dźwięki systemowe", "target": "z", "level": 40, "muted": true }] })
}
fn near(name: &str, signal: u8, connected: bool, known: bool) -> Value {
    json!({ "name": name, "signal": signal, "secured": true, "connected": connected, "known": known })
}
fn home(list: Value) -> Value {
    json!({ "kind": "wifi", "name": "Dom", "access": "internet", "vpn": null, "wifi": { "on": true, "blocked": false, "networks": list } })
}
fn usual() -> Value {
    home(json!([near("Dom", 90, true, true), near("Biuro", 60, false, true), near("Sąsiad", 25, false, false)]))
}
/// Wi-Fi wyłączone i nic innego.
fn dark() -> Value {
    json!({ "kind": "none", "name": null, "wifi": { "on": false, "blocked": false, "networks": [] } })
}
fn full() -> Value {
    json!({ "sound": sound(), "network": usual(), "bluetooth": { "on": true, "devices": [{ "name": "Słuchawki", "connected": true }, { "name": "Myszka", "connected": false }] },
        "screens": [{ "id": "1", "name": "Monitor główny", "level": 70 }], "battery": null })
}
/// Ten sam obiekt z podmienionymi polami.
fn with(mut base: Value, more: Value) -> Value {
    more.as_object().unwrap().iter().for_each(|(key, value)| base[key] = value.clone());
    base
}
fn of(tile: &str, part: &str) -> Id {
    Id::from(tile).of(part)
}
fn level(level: u8) -> Act {
    Act::Change(Change::Level { input: false, level })
}

impl Rig {
    fn new(mac: bool, state: Value, high: f32) -> Rig {
        let look = crate::look::Look { explorer: if mac { "columns" } else { "tiles" }.into(), ..Default::default() };
        theme::set(look, false);
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let quick = Quick::new(Rc::new(move |act| heard.borrow_mut().push(act)));
        let mut rig = Rig { stage: Stage::new(quick, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 376.0, h: high }, 1.0)), acts, now: 0.0 };
        rig.stage.view.frame().open(None, &mut rig.stage.cx);
        rig.stage.view.opened(&mut rig.stage.cx);
        rig.stage.view.set(serde_json::from_value(state).unwrap(), 0.0);
        rig.wait(900.0);
        assert_eq!(rig.sent(), [Act::Ask]);
        rig
    }
    fn open(mac: bool) -> Rig {
        Rig::new(mac, full(), 780.0)
    }
    fn wait(&mut self, ms: f64) {
        self.stage.cx.redraw();
        let end = self.now + ms;
        while self.stage.due().is_some_and(|due| due <= end) {
            self.now = self.stage.due().unwrap().max(self.now + 1.0).min(end);
            self.stage.frame(self.now);
            if self.now >= end {
                break;
            }
        }
        self.now = end;
    }
    fn sent(&self) -> Vec<Act> {
        self.acts.borrow_mut().drain(..).collect()
    }
    fn press(&mut self, id: impl Into<Id>) {
        assert!(self.stage.press(id, self.now), "nie ma takiego przycisku");
        self.wait(400.0);
    }
    /// Jedyna prośba od ostatniego pytania, od razu z odpowiedzią programu.
    fn done(&mut self) -> Act {
        let mut sent = self.sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let act = sent.remove(0);
        self.answer(&act, Ok(()));
        act
    }
    fn answer(&mut self, act: &Act, answer: Result<(), &str>) {
        self.stage.view.answered(act, answer.map_err(str::to_owned), self.now);
        self.wait(1.0);
    }
    fn hears_sound(&mut self, state: Value) {
        self.stage.view.sound(serde_json::from_value(state).unwrap(), self.now);
        self.wait(700.0);
    }
    fn hears_network(&mut self, state: Value) {
        self.stage.view.network(serde_json::from_value(state).unwrap());
        self.wait(1.0);
    }
    fn says(&self, words: &str) -> bool {
        self.stage.said().any(|said| said == words)
    }
    fn role(&self, id: impl Into<Id>) -> Option<(Role, String, String)> {
        let id = Some(id.into());
        self.stage.roles().find(|role| role.0 == id).map(|(_, role, name, value, _)| (role, name.to_owned(), value.unwrap_or("").to_owned()))
    }
    fn is_on(&self, id: impl Into<Id>) -> bool {
        matches!(self.role(id), Some((Role::Switch(true), ..)))
    }
    fn there(&self, id: impl Into<Id>) -> bool {
        self.role(id).is_some()
    }
    fn is_front(&self) -> bool {
        self.stage.view.page == Page::Front && self.there("windows") && !self.there("back")
    }
    fn names(&self) -> Vec<String> {
        self.stage.roles().filter(|role| matches!(role.1, Role::Item(_))).map(|role| role.2.to_owned()).collect()
    }
    fn percents(&self) -> Vec<String> {
        self.stage.roles().filter(|role| role.1 == Role::Slider).map(|role| role.3.unwrap_or("").to_owned()).collect()
    }
    fn card(&self) -> Rect {
        self.stage.cx.place("card").unwrap()
    }
    fn middle(&self, id: impl Into<Id>) -> canvas::geom::Point {
        self.stage.cx.place(id).unwrap().center()
    }
    /// Nic nie wystaje z karty, a karta z okna.
    fn is_tidy(&self) -> bool {
        let card = self.card().grow(1.0);
        let inside = |r: Rect| r.x >= card.x && r.right() <= card.right() && r.y >= card.y && r.bottom() <= card.bottom();
        card.bottom() <= self.stage.cx.size.h && self.stage.roles().all(|role| inside(role.4))
    }
}

fn both(test: impl Fn(bool)) {
    [false, true].into_iter().for_each(test);
}
fn to(mac: bool) -> &'static str {
    if mac { "round" } else { "to" }
}

#[test]
fn tiles_say_what_is_on() {
    both(|mac| {
        let rig = Rig::open(mac);
        assert!(rig.is_tidy());
        assert_eq!(rig.role(of("wifi", "open")).unwrap().2, "Dom");
        assert_eq!(rig.role(of("bluetooth", "open")).unwrap().2, "Słuchawki");
        assert_eq!(rig.role(of("talk", "open")).unwrap().2, "USB Audio");
        assert!(rig.is_on(of("wifi", "knob")) && rig.is_on(of("bluetooth", "knob")) && rig.is_on(of("talk", "knob")));
        assert!(!rig.there(of("network", "open")), "o tej samej sieci mówi już kafelek Wi-Fi");
        assert_eq!(rig.percents().len(), 2);
    });
}

#[test]
fn a_switch_turns_at_once_and_only_once() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.press(of("wifi", "knob"));
        rig.press(of("wifi", "knob"));
        assert!(!rig.is_on(of("wifi", "knob")));
        assert_eq!(rig.done(), Act::Change(Change::Wifi { on: false }));
        assert!(!rig.is_on(of("wifi", "knob")), "życzenie zostaje, dopóki nie przyjdzie prawdziwy stan");
        rig.hears_network(usual());
        assert!(rig.is_on(of("wifi", "knob")), "prawdziwy stan wygrywa");
        rig.press(of("talk", "knob"));
        assert_eq!(rig.done(), Act::Change(Change::Mute { input: true, muted: true }));
        rig.press(of("bluetooth", "knob"));
        let act = rig.sent().remove(0);
        rig.answer(&act, Err("Nie udało się"));
        assert!(rig.is_on(of("bluetooth", "knob")) && rig.says("Nie udało się"));
        rig.press(of("bluetooth", "knob"));
        rig.done();
        assert!(!rig.says("Nie udało się"), "powodzenie tego samego zdejmuje błąd");
    });
}

#[test]
fn news_that_came_during_an_order_wins_afterwards() {
    let mut rig = Rig::open(false);
    rig.press(of("wifi", "open"));
    rig.press("toggle");
    rig.press("toggle");
    rig.hears_network(dark());
    assert!(!rig.is_on("toggle"));
    assert_eq!(rig.done(), Act::Change(Change::Wifi { on: false }));
    assert!(!rig.is_on("toggle"));
    rig.press("toggle");
    rig.hears_network(dark());
    assert!(rig.is_on("toggle"), "w trakcie widać życzenie");
    assert_eq!(rig.done(), Act::Change(Change::Wifi { on: true }));
    assert!(!rig.is_on("toggle"));
    rig.press("back");
    assert!(!rig.is_on(of("wifi", "knob")));
}

#[test]
fn sliders_send_their_level() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        let r = rig.stage.cx.place("volume").unwrap();
        let spot = pt(r.x + r.w * 0.3, r.y + r.h / 2.0);
        rig.stage.pointer(Pointer::Down(Button::Left, spot), rig.now);
        rig.stage.pointer(Pointer::Up(Button::Left, spot), rig.now);
        rig.wait(20.0);
        let Act::Change(Change::Level { input: false, level: sent }) = rig.done() else { panic!() };
        assert!((20..40).contains(&sent), "{sent}");
        assert_eq!(rig.role("volume").unwrap().2, format!("{sent}%"));

        let lamp = Id::from(("screen", "1"));
        rig.stage.pointer(Pointer::Wheel(1.0, rig.middle(lamp)), rig.now);
        rig.wait(20.0);
        assert_eq!(rig.done(), Act::Change(Change::Brightness { id: "1".into(), level: 72 }));
    });
}

#[test]
fn keys_move_the_volume_right_after_opening() {
    let mut rig = Rig::open(false);
    assert_eq!(rig.stage.cx.focus_id(), Some("volume".into()));
    rig.stage.key(Key::Down(keys::RIGHT, Mods::default()), rig.now);
    let Act::Change(Change::Level { input: false, level: up }) = rig.done() else { panic!() };
    assert!(up > 62);
    rig.stage.key(Key::Down(keys::ESCAPE, Mods::default()), rig.now);
    assert_eq!(rig.sent(), [Act::Close]);
}

#[test]
fn a_refused_level_goes_back_to_the_real_one() {
    let mut rig = Rig::open(false);
    rig.stage.key(Key::Down(keys::HOME, Mods::default()), rig.now);
    assert_eq!(rig.sent(), [level(0)]);
    rig.answer(&level(0), Err("Nie da się"));
    rig.wait(700.0);
    assert_eq!(rig.role("volume").unwrap().2, "62%");
    assert!(rig.says("Nie da się"));
}

#[test]
fn muted_sound_and_microphone_show_it() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.hears_sound(with(sound(), json!({ "output": { "level": 62, "muted": true }, "input": { "level": 80, "muted": true } })));
        let (role, name, _) = rig.role(of("volume", "lead")).unwrap();
        assert_eq!((role, &*name), (Role::Switch(true), "Wycisz dźwięk"), "nazwa dla czytnika nie zmienia się ze stanem");
        assert_eq!(rig.role(of("talk", "open")).unwrap().2, "Wyciszony");
        assert!(!rig.is_on(of("talk", "knob")));
        rig.press(of("volume", "lead"));
        assert_eq!(rig.done(), Act::Change(Change::Mute { input: false, muted: false }));
    });
}

#[test]
fn every_tile_opens_its_page_and_comes_back() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        let front = rig.card().h;
        for (id, page) in [(of("wifi", "open"), Page::Wifi), (of("bluetooth", "open"), Page::Bluetooth), (of("talk", "open"), Page::Talk), ("mixer".into(), Page::Mixer), (to(mac).into(), Page::Sound)] {
            rig.press(id);
            assert_eq!((rig.stage.view.page, rig.stage.cx.focus_id()), (page, Some("back".into())));
            assert!(rig.is_tidy(), "{page:?}");
            assert!(rig.card().h != front && !rig.there("windows"));
            rig.press("link");
            assert!(matches!(&rig.sent()[..], [Act::Settings(target)] if target.starts_with("ms-settings:")));
            rig.press("back");
            assert!(rig.is_front() && rig.stage.cx.focus_id() == Some(id));
            assert_eq!(rig.card().h, front);
        }
        rig.wait(1000.0);
        assert_eq!(rig.stage.due(), None, "bez ruchu nie ma klatek");
    });
}

#[test]
fn the_card_changes_its_height_smoothly() {
    let mut rig = Rig::open(true);
    let before = rig.card().h;
    assert!(rig.stage.press(of("wifi", "open"), rig.now));
    rig.wait(60.0);
    let during = rig.card().h;
    rig.wait(400.0);
    let after = rig.card().h;
    assert!(before > during && during > after, "{before} {during} {after}");
}

#[test]
fn an_open_list_of_networks_keeps_its_order() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.press(of("wifi", "open"));
        rig.hears_network(home(json!([near("Nowa", 99, false, false), near("Biuro", 95, false, true), near("Dom", 90, true, true)])));
        assert_eq!(rig.names(), ["Dom", "Biuro", "Sąsiad", "Nowa"]);
        assert!(rig.says("Poza zasięgiem"));
        rig.press(("net", "Dom"));
        assert_eq!(rig.sent(), [], "z tą siecią komputer już jest połączony");
        rig.press(("net", "Biuro"));
        assert!(rig.says("Łączę…"));
        rig.stage.press(("net", "Nowa"), rig.now);
        assert_eq!(rig.done(), Act::Change(Change::Join { name: "Biuro".into() }));
        rig.wait(20.0);
        rig.press(("net", "Nowa"));
        assert_eq!(rig.sent(), [Act::Settings("ms-settings:network-wifi")]);
        // Następne otwarcie układa listę od nowa.
        rig.press("back");
        rig.press(of("wifi", "open"));
        assert_eq!(rig.names(), ["Nowa", "Biuro", "Dom"]);
    });
}

#[test]
fn wifi_says_why_there_is_no_list() {
    let mut rig = Rig::open(false);
    rig.press(of("wifi", "open"));
    rig.hears_network(dark());
    assert!(rig.says("Wi-Fi jest wyłączone.") && rig.names().is_empty());
    rig.hears_network(json!({ "kind": "none", "wifi": { "on": true, "blocked": true, "networks": [] } }));
    rig.press("allow");
    assert_eq!(rig.sent(), [Act::Settings("ms-settings:privacy-location")]);
    rig.hears_network(home(json!([])));
    assert!(rig.says("Szukam sieci…"));
}

#[test]
fn trouble_with_the_network_is_told_in_full_on_its_page() {
    let mut rig = Rig::new(false, with(full(), json!({ "network": with(usual(), json!({ "access": "none", "vpn": "Praca" })) })), 780.0);
    rig.press(of("wifi", "open"));
    assert!(rig.says("Dom, Brak internetu, VPN: Praca"));
}

#[test]
fn a_long_list_scrolls_in_a_low_window() {
    both(|mac| {
        let list: Vec<Value> = (0..24).map(|i| near(&format!("Sieć {i}"), 50, false, true)).collect();
        let mut rig = Rig::new(mac, with(full(), json!({ "network": home(json!(list)) })), 420.0);
        rig.press(of("wifi", "open"));
        assert!(rig.card().bottom() <= 420.0 && rig.there("link"));
        assert!(rig.stage.cx.place("link").unwrap().bottom() <= rig.card().bottom());
        let last = |rig: &Rig| rig.stage.cx.place(("net", "Sieć 23")).unwrap().bottom();
        assert!(last(&rig) > 420.0);
        rig.stage.pointer(Pointer::Wheel(-40.0, pt(180.0, 200.0)), rig.now);
        rig.wait(900.0);
        assert!(last(&rig) <= rig.stage.cx.place("link").unwrap().y);
    });
}

#[test]
fn another_device_and_a_program_on_its_own() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.press(to(mac));
        rig.press(("device", "a"));
        assert_eq!(rig.sent(), [], "to urządzenie już gra");
        rig.press(("device", "b"));
        assert_eq!(rig.done(), Act::Change(Change::Device { id: "b".into() }));
        rig.press("back");
        rig.press("mixer");
        assert_eq!(rig.percents().iter().map(|value| value.split('%').next().unwrap()).collect::<Vec<_>>(), ["70", "100", "40"]);
        rig.press(Id::from(("app", "x")).of("glyph"));
        assert_eq!(rig.done(), Act::Change(Change::AppMute { id: "x".into(), muted: true }));
        rig.hears_sound(with(sound(), json!({ "apps": [] })));
        assert!(rig.says("Żaden program nie używa teraz dźwięku."), "strona mikser zostaje i sama to mówi");
    });
}

#[test]
fn moving_a_slider_does_not_wipe_trouble_with_something_else() {
    let mut rig = Rig::open(false);
    rig.press(of("wifi", "open"));
    rig.press(("net", "Biuro"));
    let join = rig.sent().remove(0);
    rig.press("back");
    rig.answer(&join, Err("Nie udało się połączyć"));
    assert!(rig.says("Nie udało się połączyć"));
    rig.stage.cx.focus("volume");
    rig.stage.key(Key::Down(keys::RIGHT, Mods::default()), rig.now);
    rig.done();
    assert!(rig.says("Nie udało się połączyć"));
}

#[test]
fn without_working_speakers_others_can_still_be_chosen() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.hears_sound(with(sound(), json!({ "output": null })));
        assert!(!rig.there("volume"));
        rig.press("to");
        assert_eq!(rig.names().len(), 2);
        assert!(!rig.there("volume-too"));
    });
}

#[test]
fn the_page_of_an_unplugged_device_closes() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.press(of("talk", "open"));
        rig.hears_sound(with(sound(), json!({ "input": null, "inputs": [] })));
        assert!(rig.is_front() && !rig.there(of("talk", "open")));
        rig.press(of("bluetooth", "open"));
        rig.stage.view.bluetooth(None);
        rig.wait(400.0);
        assert!(rig.is_front() && !rig.there(of("bluetooth", "open")));
    });
}

#[test]
fn no_hole_is_left_in_the_tiles() {
    let mut rig = Rig::open(false);
    let wide = rig.stage.cx.place("windows").unwrap().w;
    assert!(wide > 300.0, "piąty kafelek zajmuje cały wiersz: {wide}");
    rig.press("to");
    rig.hears_sound(sound());
    rig.press("back");
    assert_eq!(rig.stage.cx.place("windows").unwrap().w, wide);
    rig.hears_sound(with(sound(), json!({ "apps": [] })));
    assert!(rig.stage.cx.place("windows").unwrap().w < 180.0);
}

#[test]
fn rarer_computers_fit_too() {
    both(|mac| {
        let wired = json!({ "kind": "wired", "name": "Sieć 2", "access": "internet", "vpn": null, "wifi": { "on": false, "blocked": false, "networks": [] } });
        let two = json!([{ "id": "1", "name": "Monitor główny", "level": 70 }, { "id": "2", "name": "Drugi monitor", "level": 35 }]);
        let rig = Rig::new(mac, with(full(), json!({ "network": wired, "screens": two })), 780.0);
        assert!(rig.is_tidy() && rig.says("Drugi monitor"));
        assert_eq!(rig.role(of("network", "open")).unwrap().2, "Przez kabel");
        assert_eq!(rig.role(of("wifi", "open")).unwrap().2, "Wyłączone");

        let bare = json!({ "sound": with(sound(), json!({ "input": null, "inputs": [], "apps": [] })), "network": with(wired, json!({ "wifi": null })), "bluetooth": null, "screens": [], "battery": { "level": 64, "charging": false, "minutes": 150 } });
        let mut rig = Rig::new(mac, bare, 780.0);
        assert!(rig.is_tidy() && rig.says("Bateria 64% · 2 godz. 30 min"));
        rig.stage.view.battery(Some(65), true);
        rig.wait(1.0);
        assert!(rig.says("Bateria 65% · ładuje się"));

        let rig = Rig::new(mac, json!({}), 780.0);
        assert!(rig.is_tidy() && rig.says("Odczytuję ustawienia…") && rig.there("windows"));
    });
}

#[test]
fn more_leads_to_windows_and_it_always_opens_on_the_tiles() {
    both(|mac| {
        let mut rig = Rig::open(mac);
        rig.press("windows");
        assert_eq!(rig.sent(), [Act::Windows]);
        rig.press(of("wifi", "open"));
        rig.stage.view.closed(&mut rig.stage.cx);
        rig.stage.view.opened(&mut rig.stage.cx);
        rig.wait(1.0);
        assert!(rig.is_front());
        assert_eq!(rig.sent(), [Act::Ask]);
    });
}

#[test]
fn orders_are_named_like_the_program_expects() {
    let words = |change: Change| serde_json::to_value(change).unwrap();
    assert_eq!(words(Change::AppLevel { id: "x".into(), level: 5 }), json!({ "what": "appLevel", "id": "x", "level": 5 }));
    assert_eq!(words(Change::Mute { input: true, muted: false }), json!({ "what": "mute", "input": true, "muted": false }));
    assert_eq!(words(Change::Brightness { id: "1".into(), level: 72 }), json!({ "what": "brightness", "id": "1", "level": 72 }));
}
