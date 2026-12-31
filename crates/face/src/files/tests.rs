//! Okno na zmyślonym dysku. Każde kliknięcie sprawdza też skutek na dysku.

mod bin;
mod clicks;
#[path = "../../examples/desk/disk.rs"]
mod disk;
mod found;
mod late;
mod many;
mod moves;
mod side;

use super::{data::*, drag::Target, Mode, Window};
use crate::{files, keys, look::Look, theme};
use canvas::{
    geom::{Point, Rect, Size},
    gfx::{Gfx, Picture},
    node::{Id, Role},
    stage::{Button, Cx, Effect, Mods, Order, Pointer, Stage},
};
use disk::*;
use std::rc::Rc;

fn wear(mac: bool) {
    let text = if mac { include_str!("../../../../styles/macos.json") } else { include_str!("../../../../styles/dockyard.json") };
    theme::set(Look { style: serde_json::from_str(text).expect("styl"), docked: mac, explorer: if mac { "columns" } else { "tiles" }.into(), ..Look::default() }, false);
}

struct Setup {
    mac: bool,
    w: f32,
    h: f32,
    drives: bool,
    start: Start,
}
impl Default for Setup {
    fn default() -> Self {
        Setup { mac: false, w: 1200.0, h: 726.0, drives: false, start: Start::default() }
    }
}

fn open(setup: Setup) -> Page {
    open_with(setup, |_| {})
}
fn open_with(setup: Setup, first: impl FnOnce(&mut Disk)) -> Page {
    wear(setup.mac);
    let mut disk = Disk::new(setup.start, setup.drives, Box::new(|_, _, pic| Picture::new(32, 22, vec![pic as u8; 32 * 22 * 4])));
    first(&mut disk);
    Page::new(disk, |window| Stage::new(window, Cx::new(Rc::new(Gfx::new().expect("karta")), Size { w: setup.w, h: setup.h }, 1.0)))
}
fn started(place: &str, select: Option<&str>) -> Start {
    Start { place: Some(place.into()), select: select.map(|name| join(place, name)), ..Start::default() }
}
fn tiles(place: &str) -> Page {
    open(Setup { start: started(place, None), ..Setup::default() })
}
fn columns(place: &str) -> Page {
    open(Setup { mac: true, start: started(place, None), ..Setup::default() })
}

impl Page {
    fn view(&self) -> &Window {
        &self.stage.view
    }
    fn room(&self) -> super::Room {
        self.view().room(&self.stage.cx)
    }
    fn place(&self) -> String {
        self.view().title()
    }
    fn picked(&self) -> Vec<String> {
        self.view().chosen().iter().map(|entry| entry.name.clone()).collect()
    }
    /// Klika w plik z listy.
    fn on(&mut self, name: &str) {
        self.on_with(name, NONE);
    }
    fn on_with(&mut self, name: &str, mods: Mods) {
        let p = self.item(name).center();
        self.press(p, Button::Left, mods, 1);
    }
    fn twice(&mut self, name: &str) {
        let p = self.item(name).center();
        self.press(p, Button::Left, NONE, 2);
    }
    fn context(&mut self, name: &str) {
        let p = self.item(name).center();
        self.press(p, Button::Right, NONE, 1);
    }
    fn tap(&mut self, name: &str) {
        let p = self.role(name).center();
        self.click(p);
    }
    /// Miejsce z panelu bocznego.
    fn spot(&self, name: &str) -> Rect {
        let side = self.room().side;
        self.stage.roles().find(|(_, role, own, _, r)| matches!(role, Role::Item(_)) && *own == name && r.right() <= side.right() + 1.0).map(|each| each.4).unwrap_or_else(|| panic!("nie ma miejsca: {name}"))
    }
    fn visit(&mut self, name: &str) {
        let p = self.spot(name).center();
        self.click(p);
    }
    fn says(&self, words: &str) -> bool {
        self.stage.place_of(words).is_some()
    }
    fn said(&self) -> Vec<String> {
        self.stage.said().map(str::to_owned).collect()
    }
    fn crumbs(&self) -> Vec<String> {
        self.view().crumb_spots.iter().filter_map(|each| self.stage.roles().find(|role| role.0 == Some(each.0)).map(|role| role.2.to_owned())).collect()
    }
    fn menu(&self) -> Vec<String> {
        self.view().menu.as_ref().map(|menu| menu.words()).unwrap_or_default()
    }
    fn choose(&mut self, words: &str) {
        let p = self.stage.roles().filter(|each| each.2 == words).map(|each| each.4).last().unwrap_or_else(|| panic!("nie ma w menu: {words}")).center();
        self.click(p);
    }
    fn toast(&self) -> Option<String> {
        self.view().toast.as_ref().map(|toast| toast.text.clone())
    }
    fn undo(&mut self) {
        self.tap("Cofnij");
    }
    fn focused(&self, id: impl Into<Id>) -> bool {
        self.stage.cx.focused(id)
    }
    fn changes(&self) -> Vec<Change> {
        self.disk.sent.iter().filter_map(|act| if let Act::Change { change, .. } = act { Some(change.clone()) } else { None }).collect()
    }
    fn sent(&self, what: impl Fn(&Act) -> bool) -> usize {
        self.disk.sent.iter().filter(|act| what(act)).count()
    }
    fn options(&self) -> Options {
        self.disk.sent.iter().rev().find_map(|act| if let Act::Options(options) = act { Some(options.clone()) } else { None }).expect("zapisane ustawienia")
    }
    fn wear(&mut self, mac: bool) {
        wear(mac);
        self.tell(|_, cx| cx.redraw());
        self.nap(200.0);
    }
    /// Ktoś inny zmienił folder.
    fn changed(&mut self, path: &str) {
        let path = path.to_owned();
        self.tell(|window, cx| window.disk_changed(vec![path], cx));
    }
}

fn names(all: &[&str]) -> Vec<String> {
    all.iter().map(|name| name.to_string()).collect()
}

#[test]
fn opens_the_given_folder_with_the_given_file_chosen() {
    let mut t = open(Setup { start: started(&at("Pobrane"), Some("poranek.jpg")), ..Setup::default() });
    assert_eq!((t.place(), t.picked()), ("Pobrane".into(), names(&["poranek.jpg"])));
    // Najnowsze najpierw, w grupach po dniach.
    let heads: Vec<String> = t.said().into_iter().filter(|words| ["Foldery", "Dzisiaj", "W tym tygodniu", "W tym miesiącu"].contains(&words.as_str())).collect();
    assert_eq!(heads, ["Foldery", "Dzisiaj", "W tym tygodniu", "W tym miesiącu"]);
    assert!(t.says("24 pozycje"), "foldery wiedzą, ile w nich jest");
    assert!(t.try_item(".ukryty.txt").is_none());
    assert!(t.says("4032 × 3024"));
    assert_eq!(t.view().caption(), "Pobrane – Pliki");
    // Za nagłówek się przesuwa, za jego przyciski i pola nie.
    let grips = [(126.0, 32.0), (14.0, 14.0)].map(|(x, y)| t.stage.gripped(Point { x, y }));
    assert_eq!(grips, [true, true]);
    for name in ["Wyżej", "Zamknij", "Szukaj w tym folderze", "Widok i sortowanie"] {
        assert!(!t.stage.gripped(t.role(name).center()), "{name}");
    }
    // Ikony ruszają się pod wskaźnikiem, a potem okno odpoczywa.
    t.hover(Point { x: 600.0, y: 720.0 });
    t.nap(1000.0);
    assert_eq!(t.stage.due(), None);
    for p in [t.role("Wyżej").center(), t.role("Widok i sortowanie").center(), t.spot("Kosz").center(), t.item("Faktury").center()] {
        t.hover(p);
        assert!(t.stage.due().is_some());
    }
}

#[test]
fn walks_between_folders() {
    let mut t = tiles(&at("Pobrane"));
    t.twice("Faktury");
    assert_eq!((t.place(), t.crumbs()), ("Faktury".into(), names(&["Ten komputer", "Pobrane", "Faktury"])));
    let first: Vec<String> = t.items().into_iter().map(|each| each.0).filter(|name| name.starts_with("faktura")).take(3).collect();
    assert_eq!(first, ["faktura 1.pdf", "faktura 2.pdf", "faktura 3.pdf"]);
    t.key(keys::UP, ALT);
    assert_eq!((t.place(), t.picked()), ("Pobrane".into(), names(&["Faktury"])), "zaznaczony jest folder, z którego się wyszło");
    t.tap("Wstecz");
    assert_eq!(t.place(), "Faktury");
    t.key(keys::BROWSER_BACK, NONE);
    assert_eq!(t.place(), "Pobrane");
    t.key(keys::BROWSER_FORWARD, NONE);
    assert_eq!(t.place(), "Faktury");
    t.key(keys::BACK, NONE);
    assert_eq!(t.place(), "Pobrane");
    t.key(keys::RIGHT, ALT);
    assert_eq!(t.place(), "Faktury");
    let crumb = t.stage.roles().find(|each| each.2 == "Pobrane" && each.4.y < 60.0).unwrap().4.center();
    t.click(crumb);
    assert_eq!(t.place(), "Pobrane");
}

#[test]
fn the_address_can_be_typed() {
    let mut t = tiles(&at("Pobrane"));
    t.key(0x4C, CTRL);
    assert!(t.focused(files::ADDRESS));
    assert_eq!(t.view().address.text(), at("Pobrane"));
    t.write(r#""D:\Zapisy""#);
    t.key(keys::ENTER, NONE);
    assert_eq!(t.place(), "Zapisy");
    let empty = Point { x: 680.0, y: 32.0 };
    t.click(empty);
    assert!(t.focused(files::ADDRESS));
    t.key(keys::ESCAPE, NONE);
    assert!(!t.focused(files::ADDRESS) && t.place() == "Zapisy" && t.crumbs().len() == 3);
    // Pociągnięcie za to samo miejsce przesuwa okno.
    t.down(empty);
    assert!(!t.stage.cx.lift);
    t.stage.pointer(Pointer::Move(Point { x: 710.0, y: 32.0 }), t.now);
    assert!(t.stage.cx.lift);
    t.stage.pointer(Pointer::Lost, t.now);
    t.nap(100.0);
    assert!(!t.focused(files::ADDRESS));
}

#[test]
fn special_places_and_folders_that_do_not_open() {
    let mut t = tiles(&at("Pobrane"));
    t.visit("Ostatnie");
    assert_eq!((t.place(), t.view().entries().len()), ("Ostatnie".into(), 8));
    t.go("computer:");
    assert!(["Windows", "Gry", "259 GB wolne z 930 GB", "1,1 TB wolne z 2 TB"].iter().all(|words| t.says(words)));
    assert_eq!(t.items().into_iter().map(|each| each.0).filter(|name| ["Windows", "Gry"].contains(&name.as_str())).count(), 2);
    t.go("bin:");
    assert!(t.says("Kosz jest pusty."));
    t.go(&at("Zastrzeżone"));
    assert!(t.says("Nie masz dostępu do tego folderu."));
    assert_eq!(t.crumbs(), ["Ten komputer", "Windows", "Users", "Someone", "Zastrzeżone"]);
    t.tap("Wróć wyżej");
    assert_eq!(t.place(), "Someone");
    t.go(&at("Puste"));
    assert!(t.says("Ten folder jest pusty."));
    t.disk.take(&at("Puste"));
    t.changed(&at("Puste"));
    assert!(t.says("Tego folderu już nie ma."), "{:?}", t.said());
    t.tap("Wróć wyżej");
    assert_eq!(t.place(), "Someone");
}

#[test]
fn slow_folders() {
    let mut t = tiles(&at("Pobrane"));
    t.disk.slowly.extend([(at("Dokumenty"), 500.0), (at("Muzyka"), 90.0), (at(r"Obrazy\Rodzina"), 600.0)]);
    for name in ["Dokumenty", "Muzyka", "Obrazy"] {
        let p = t.spot(name).center();
        t.down(p);
        t.up(p);
    }
    t.nap(800.0);
    assert!(t.place() == "Obrazy" && t.try_item("Aparat").is_some(), "spóźnione odpowiedzi nie zastępują ostatniego folderu");
    t.tell(|window, cx| window.go_to(&at(r"Obrazy\Rodzina"), None, cx));
    t.nap(150.0);
    assert!(t.place() == "Rodzina" && t.says("Wczytuję…"), "{:?}", t.said());
    t.nap(400.0);
    assert!(t.try_item("album 1.jpg").is_some());
}

#[test]
fn search() {
    let mut t = tiles(&at("Pobrane"));
    t.key(0x46, CTRL);
    t.write("gór");
    t.nap(450.0);
    assert!(t.says("Wyniki dla „gór”: 29"), "{:?}", t.said());
    assert!(t.items().len() > 10);
    t.disk.find_wait = 200.0;
    t.write("y 2");
    t.nap(260.0);
    t.write("8");
    t.nap(260.0);
    t.tell(|window, cx| window.found(Found { turn: 1, entries: vec![Rc::new(Entry { name: "stary".into(), path: "x".into(), ..Entry::default() })], done: true, all: true }, cx));
    t.nap(500.0);
    assert_eq!(t.view().entries().iter().map(|entry| entry.name.clone()).collect::<Vec<_>>(), ["góry 28.jpg"], "odpowiedzi na stare pytania przepadają");
    t.key(keys::ESCAPE, NONE);
    assert!(t.view().find.is_none() && t.view().search.is_empty() && t.try_item("poranek.jpg").is_some());
    t.disk.find_wait = 5.0;
    t.key(0x46, CTRL);
    t.write("nic takiego");
    t.nap(400.0);
    assert!(t.says("Nic takiego tu nie ma."));
}

#[test]
fn a_change_of_look_keeps_the_folder_and_the_choice() {
    let mut t = tiles(&at("Pobrane"));
    t.on("umowa najmu.pdf");
    for mac in [true, false] {
        t.wear(mac);
        assert_eq!((t.view().mac, t.place(), t.picked()), (mac, "Pobrane".into(), names(&["umowa najmu.pdf"])));
    }
}
