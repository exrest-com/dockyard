use super::*;
use canvas::{field::Input, stage::Key};

fn ekran() -> String {
    at(r"Obrazy\Ekran")
}

#[test]
fn choosing() {
    let mut t = tiles(&at("Pobrane"));
    t.on("poranek.jpg");
    t.on_with("budżet 2027.xlsx", SHIFT);
    assert_eq!(t.picked().len(), 4, "Shift bierze zakres");
    t.on_with("umowa najmu.pdf", CTRL);
    assert!(t.picked().len() == 3 && !t.picked().contains(&"umowa najmu.pdf".into()));
    t.key(0x41, CTRL);
    assert!(t.picked().len() == 15 && t.says("15 pozycji"));
    t.key(keys::ESCAPE, NONE);
    assert!(t.picked().is_empty());
    t.on("poranek.jpg");
    t.key(keys::RIGHT, NONE);
    assert_eq!(t.picked(), ["umowa najmu.pdf"]);
    t.key(keys::DOWN, NONE);
    assert_eq!(t.picked(), ["dolina.mp4"], "strzałka w dół trzyma się kolumny");
    t.key(keys::HOME, NONE);
    assert_eq!(t.picked(), ["Faktury"]);
    t.key(keys::END, NONE);
    t.nap(400.0);
    assert_eq!(t.picked(), ["raport 2.pdf"]);
    assert!(t.item("raport 2.pdf").bottom() <= t.room().main.bottom() + 1.0, "ostatni jest cały na widoku");
    // Pisane litery szukają nazwy, a ta sama litera idzie do następnej.
    t.key(0x44, NONE);
    t.key(0x4F, NONE);
    assert_eq!(t.picked(), ["dolina.mp4"]);
    t.nap(850.0);
    t.key(0x52, NONE);
    let one = t.picked();
    t.nap(850.0);
    t.key(0x52, NONE);
    assert!(t.picked() != one && t.picked()[0].starts_with("raport"));
}

#[test]
fn a_frame_takes_what_it_touches() {
    let mut t = tiles(&at("Pobrane"));
    let (a, b) = (t.item("poranek.jpg"), t.item("zachód słońca.jpg").center());
    t.down(Point { x: a.x - 3.0, y: a.y - 6.0 });
    for i in 1..=5 {
        let k = i as f32 / 5.0;
        t.stage.pointer(Pointer::Move(Point { x: a.x + (b.x - a.x) * k, y: a.y + 60.0 * k }), t.now);
        t.nap(20.0);
    }
    assert_eq!(t.picked(), ["poranek.jpg", "umowa najmu.pdf", "zachód słońca.jpg"]);
    t.up(Point { x: b.x, y: a.y + 60.0 });
    assert_eq!(t.picked().len(), 3);
    assert!(t.view().pull.is_none());
}

#[test]
fn the_bin_and_undo() {
    let mut t = tiles(&at("Pobrane"));
    t.on("umowa najmu.pdf");
    t.key(keys::DELETE, NONE);
    assert!(!t.disk.has(&at(r"Pobrane\umowa najmu.pdf")));
    assert_eq!((t.disk.bin().len(), t.toast()), (1, Some("Przeniesiono do Kosza: 1".into())));
    assert_eq!(t.picked(), ["zachód słońca.jpg"], "klawiatura zostaje na miejscu");
    t.undo();
    assert!(t.disk.has(&at(r"Pobrane\umowa najmu.pdf")));
    assert_eq!(t.picked(), ["umowa najmu.pdf"]);
    t.key(keys::DELETE, SHIFT);
    assert_eq!(t.disk.bin().len(), 1);
    assert!(matches!(t.changes().last(), Some(Change::Delete { .. })), "Shift też tylko do Kosza");
    t.go("bin:");
    t.context("umowa najmu.pdf");
    assert_eq!(t.menu(), ["Przywróć", "Usuń na zawsze…", "Właściwości"]);
    t.choose("Przywróć");
    assert!(t.disk.bin().is_empty() && t.disk.has(&at(r"Pobrane\umowa najmu.pdf")));
}

#[test]
fn copying_and_pasting() {
    let mut t = tiles(&at("Pobrane"));
    t.on("poranek.jpg");
    t.key(0x43, CTRL);
    t.go(&ekran());
    t.key(0x56, CTRL);
    assert_eq!((t.disk.names(&ekran()), t.picked()), (names(&["poranek.jpg"]), names(&["poranek.jpg"])));
    assert!(t.disk.has(&at(r"Pobrane\poranek.jpg")));
    t.key(0x56, CTRL);
    assert_eq!(t.picked(), ["poranek (2).jpg"]);
    t.key(0x58, CTRL);
    assert_eq!(t.view().cut.len(), 1, "wycięty blednie");
    t.go(&at("Wideo"));
    t.key(0x56, CTRL);
    assert_eq!((t.disk.names(&at("Wideo")), t.disk.names(&ekran())), (names(&["poranek (2).jpg"]), names(&["poranek.jpg"])));
    t.key(0x5A, CTRL);
    assert!(t.disk.names(&at("Wideo")).is_empty());
}

#[test]
fn names_are_written_in_place() {
    let mut t = tiles(&at("Pobrane"));
    let shot = t.disk.find(&at(r"Pobrane\poranek.jpg")).unwrap().clone();
    t.disk.add(shot, &ekran());
    t.go(&ekran());
    t.on("poranek.jpg");
    t.key(keys::F2, NONE);
    assert_eq!(t.view().field.chosen(), "poranek", "zaznaczona jest nazwa bez końcówki");
    t.write("świt");
    t.disk.add(file("obcy.jpg", 5, 0.0), &ekran());
    t.changed(&ekran());
    assert!(t.view().field.text() == "świt.jpg" && t.focused(files::NAMING) && t.try_item("obcy.jpg").is_some(), "zmiana na dysku nie przeszkadza");
    for mac in [true, false] {
        t.wear(mac);
        assert!(t.view().field.text() == "świt.jpg" && t.focused(files::NAMING), "zmiana wyglądu też nie");
    }
    t.key(keys::ENTER, NONE);
    assert!(t.disk.has(&format!(r"{}\świt.jpg", ekran())));
    assert_eq!(t.picked(), ["świt.jpg"]);
    // Zajęta nazwa: zdanie, a tekst zostaje do poprawienia.
    t.key(keys::F2, NONE);
    t.write("obcy");
    t.key(keys::ENTER, NONE);
    assert_eq!((t.toast(), t.view().field.text(), t.focused(files::NAMING)), (Some("Plik o tej nazwie już tu jest.".into()), "obcy.jpg", true));
    t.key(keys::ESCAPE, NONE);
    assert!(t.disk.has(&format!(r"{}\świt.jpg", ekran())) && t.view().naming.is_none());
    // Drugi, spóźniony klik w nazwę zaczyna pisanie, a dwuklik otwiera.
    let name = t.stage.place_of("świt.jpg").unwrap().center();
    t.nap(500.0);
    t.click(name);
    t.nap(700.0);
    assert_eq!((t.view().field.text(), t.focused(files::NAMING)), ("świt.jpg", true));
    t.key(keys::ESCAPE, NONE);
    t.nap(600.0);
    t.press(name, Button::Left, NONE, 2);
    t.nap(700.0);
    assert!(t.view().naming.is_none());
    assert_eq!(t.sent(|act| matches!(act, Act::Run { .. })), 1);
    t.key(0x4E, Mods { ctrl: true, shift: true, alt: false });
    assert_eq!(t.view().field.text(), "Nowy folder");
    t.write("Szkice");
    t.key(keys::ENTER, NONE);
    assert!(t.disk.has(&format!(r"{}\Szkice", ekran())));
    assert_eq!(t.picked(), ["Szkice"]);
}

#[test]
fn leaving_the_window_does_not_end_a_name() {
    let mut t = tiles(&at("Pobrane"));
    t.on("poranek.jpg");
    t.key(keys::F2, NONE);
    t.write("świ");
    t.stage.focus(false, t.now);
    t.nap(300.0);
    t.stage.focus(true, t.now);
    t.nap(300.0);
    assert!(t.changes().is_empty() && t.focused(files::NAMING));
    t.write("t");
    t.key(keys::ENTER, NONE);
    assert!(t.disk.has(&at(r"Pobrane\świt.jpg")));
}

#[test]
fn a_key_for_a_name_never_touches_the_file() {
    let all = [Key::Down(keys::DELETE, NONE), Key::Down(keys::BACK, NONE), Key::Down(keys::ENTER, NONE), Key::Down(0x58, CTRL), Key::Typed("f".into())];
    for key in all {
        let mut t = tiles(&at("Pobrane"));
        t.on("poranek.jpg");
        // Pola nie ma jeszcze na ekranie.
        t.stage.view.start_naming(None, None, &mut t.stage.cx);
        t.stage.key(key.clone(), t.now);
        t.nap(300.0);
        assert!(t.focused(files::NAMING) && t.place() == "Pobrane" && t.picked() == ["poranek.jpg"] && t.changes().is_empty(), "{key:?}");
        // A teraz już go nie ma: klawisz kończy pisanie.
        t.write("świt");
        t.stage.cx.blur();
        t.stage.key(key.clone(), t.now);
        t.nap(300.0);
        assert!(t.view().naming.is_none() && t.place() == "Pobrane" && t.disk.has(&at(r"Pobrane\świt.jpg")), "{key:?}");
        assert!(t.changes().iter().all(|change| matches!(change, Change::Rename { .. })) && t.sent(|act| matches!(act, Act::Run { .. } | Act::Copy { .. })) == 0, "{key:?}");
        // Escape nie zapisuje, także gdy zaraz po nim pole mówi o stracie klawiatury.
        t.on("świt.jpg");
        t.key(keys::F2, NONE);
        t.write("zmrok");
        t.stage.key(Key::Down(keys::ESCAPE, NONE), t.now);
        t.tell(|window, cx| window.name_input(Input::Blur, cx));
        assert!(t.view().naming.is_none() && t.disk.has(&at(r"Pobrane\świt.jpg")));
    }
}

#[test]
fn a_name_that_scrolled_away_is_saved() {
    let mut t = open(Setup { h: 480.0, start: started(&at("Pobrane"), None), ..Setup::default() });
    let first = t.view().entries()[0].name.clone();
    t.on(&first);
    t.key(keys::F2, NONE);
    t.write("Rachunki");
    let main = t.room().main.center();
    t.wheel(main, -40.0, NONE);
    t.nap(600.0);
    t.tell(|window, cx| window.name_input(Input::Blur, cx));
    assert!(t.view().naming.is_none() && t.disk.has(&at(r"Pobrane\Rachunki")) && !t.disk.has(&at(&format!(r"Pobrane\{first}"))), "{first}");
}

#[test]
fn menus() {
    let mut t = tiles(&at("Pobrane"));
    let has = |menu: &[String], all: &[&str]| all.iter().all(|words| menu.iter().any(|each| each == words));
    t.context("Faktury");
    let first = t.menu();
    assert!(has(&first, &["Otwórz", "Wytnij", "Kopiuj", "Wklej", "Kopiuj ścieżkę", "Zmień nazwę", "Dodaj do półki", "Do kosza", "Pokaż w Eksploratorze Windows", "Właściwości"]) && !has(&first, &["Udostępnij…"]), "{first:?}");
    t.choose("Dodaj do półki");
    assert_eq!(t.toast(), Some("Dodano do półki: „Faktury”.".into()));
    t.context("Faktury");
    assert!(has(&t.menu(), &["Zdejmij z półki"]));
    t.key(keys::ESCAPE, NONE);
    assert!(t.view().menu.is_none() && t.picked() == ["Faktury"], "Escape zamyka samo menu");
    t.context("poranek.jpg");
    assert!(has(&t.menu(), &["Otwórz za pomocą…", "Udostępnij…"]));
    for key in [keys::DOWN, keys::DOWN, keys::ENTER] {
        t.key(key, NONE);
    }
    assert!(t.view().menu.is_none());
    assert_eq!(t.sent(|act| matches!(act, Act::With(_))), 1);
    let main = t.room().main;
    t.press(Point { x: main.right() - 16.0, y: main.bottom() - 8.0 }, Button::Right, NONE, 1);
    assert!(has(&t.menu(), &["Nowy folder", "Wklej", "Widok i sortowanie", "Odśwież"]), "{:?}", t.menu());
    t.key(0x57, NONE); // „W…”: Wklej jest wyłączone, więc „Widok i sortowanie”
    t.key(keys::RIGHT, NONE);
    assert_eq!(t.view().menu.as_ref().unwrap().depth(), 2);
    let boxes: Vec<Rect> = t.stage.roles().filter(|each| each.2 == "Menu").map(|each| each.4).collect();
    assert!(boxes.len() == 2 && boxes.iter().all(|r| r.x >= 0.0 && r.y >= 0.0 && r.right() <= 1200.0 && r.bottom() <= 726.0), "{boxes:?}");
    t.choose("Lista");
    assert_eq!((t.view().mode(), t.options().tiles), (Mode::List, InTiles::List));
}

#[test]
fn headers_sort() {
    let mut t = open(Setup { start: Start { options: Options { tiles: InTiles::List, ..Options::default() }, ..started(&at("Dokumenty"), None) }, ..Setup::default() });
    let order = |t: &Page| t.view().entries().iter().map(|entry| entry.name.clone()).collect::<Vec<_>>();
    t.choose("Rozmiar");
    let first = order(&t);
    t.choose("Rozmiar, malejąco");
    assert_eq!(first, ["Umowy", "plan.txt", "skrypt.js"]);
    assert_eq!(order(&t), ["Umowy", "skrypt.js", "plan.txt"], "drugi klik odwraca, a foldery zostają na początku");
}

#[test]
fn changes_among_the_results_of_a_search() {
    let mut t = tiles(&at("Dokumenty"));
    let list = |t: &Page| {
        let mut all: Vec<String> = t.view().entries().iter().map(|entry| entry.name.clone()).collect();
        all.sort();
        all
    };
    t.key(0x46, CTRL);
    t.write("t");
    t.nap(350.0);
    let hits = list(&t);
    assert!(hits.contains(&"plan.txt".into()));
    t.on("plan.txt");
    t.key(keys::DELETE, NONE);
    t.nap(100.0);
    assert!(!list(&t).contains(&"plan.txt".into()), "usunięty wynik znika");
    t.undo();
    t.nap(150.0);
    assert_eq!(list(&t), hits, "i wraca po cofnięciu");
    t.on("plan.txt");
    t.key(keys::F2, NONE);
    t.write("trasa");
    t.key(keys::ENTER, NONE);
    t.nap(100.0);
    assert!(list(&t).contains(&"trasa.txt".into()));
    assert_eq!(t.picked(), ["trasa.txt"]);
}

#[test]
fn the_large_preview() {
    let mut t = open(Setup { start: Start { options: Options { tiles: InTiles::List, ..Options::default() }, ..started(&at("Dokumenty"), None) }, ..Setup::default() });
    t.on("skrypt.js");
    t.key(keys::SPACE, NONE);
    t.nap(200.0);
    assert!(t.view().is_peeking() && t.says("5"), "wiersze są ponumerowane: {:?}", t.said());
    t.key(keys::UP, NONE);
    t.nap(120.0);
    assert_eq!(t.picked(), ["plan.txt"], "strzałki idą dalej");
    t.key(keys::ESCAPE, NONE);
    assert!(!t.view().is_peeking() && t.focused(files::LIST), "klawiatura wraca na listę");
    t.go(&at(r"Obrazy\Wakacje 2026"));
    t.on("zatoka.jpg");
    t.key(keys::SPACE, NONE);
    t.nap(200.0);
    assert!(t.sent(|act| matches!(act, Act::Image { size: 1600, .. })) > 0);
    t.key(keys::SPACE, NONE);
    assert!(!t.view().is_peeking());
    t.on("bilety.pdf");
    t.key(keys::SPACE, NONE);
    t.nap(250.0);
    assert!(t.view().is_peeking() && t.says("Dokument PDF, 88 KB"));
    t.key(keys::ESCAPE, NONE);
    t.disk.add(file("nowe.jpg", 5, 0.0), &at(r"Obrazy\Wakacje 2026"));
    t.stage.focus(false, t.now);
    t.nap(50.0);
    t.stage.focus(true, t.now);
    t.nap(200.0);
    assert!(t.try_item("nowe.jpg").is_some(), "powrót do okna odświeża folder");
    assert_eq!(t.picked(), ["bilety.pdf"]);
}
