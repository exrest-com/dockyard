use super::*;

fn scan(name: &str) -> String {
    at(&format!(r"Archiwum\{name}"))
}

impl Page {
    fn reads(&self) -> usize {
        self.sent(|act| matches!(act, Act::List { .. }))
    }
    /// Zaczyna szukać od nowa i czeka na wszystkie wyniki.
    fn seek(&mut self, words: &str) {
        self.key(0x46, CTRL);
        self.write(words);
        self.nap(400.0);
    }
    fn hits(&self) -> Vec<String> {
        self.view().entries().iter().map(|entry| entry.name.clone()).collect()
    }
    fn is_seen(&self, name: &str) -> bool {
        let main = self.room().main;
        self.try_item(name).is_some_and(|r| r.y >= main.y - 1.0 && r.bottom() <= main.bottom() + 1.0)
    }
    fn show(&mut self, path: &str) {
        let (folder, file) = (path.rsplit_once('\\').unwrap().0.to_owned(), path.to_owned());
        self.tell(|window, cx| window.go_to(&folder, Some(file), cx));
        self.nap(200.0);
    }
}

#[test]
fn keys_that_work_everywhere() {
    let mut t = tiles(&at("Dokumenty"));
    let refresh = |t: &mut Page| {
        let was = t.reads();
        for (code, mods) in [(keys::F5, NONE), (keys::F5, CTRL), (0x52, CTRL), (0x52, Mods { shift: true, ..CTRL })] {
            t.key(code, mods);
        }
        t.reads() - was
    };
    assert_eq!(refresh(&mut t), 4);
    t.key(0x46, CTRL);
    assert!(refresh(&mut t) == 4 && t.focused(files::SEARCH), "także w polu szukania");
    t.write("plan");
    t.key(keys::ESCAPE, NONE);
    t.nap(100.0);
    t.key(0x4C, CTRL);
    let was = t.view().address.text().to_owned();
    assert!(refresh(&mut t) == 4 && t.focused(files::ADDRESS) && t.view().address.text() == was, "w polu adresu tekst zostaje");
    t.key(keys::ESCAPE, NONE);
    t.on("plan.txt");
    t.key(keys::F2, NONE);
    assert!(refresh(&mut t) == 4 && t.focused(files::NAMING) && t.view().field.text() == "plan.txt");
    t.key(keys::ESCAPE, NONE);
    t.key(keys::SPACE, NONE);
    t.nap(150.0);
    assert!(refresh(&mut t) == 4 && t.view().is_peeking());
    t.key(keys::F3, NONE);
    assert!(!t.view().is_peeking() && t.focused(files::SEARCH), "szukanie zamyka podgląd");
}

#[test]
fn this_computer_is_searched_inside() {
    let mut t = tiles(&at("Dokumenty"));
    t.go("computer:");
    t.seek("zapis");
    assert!(["Zapisy", "zapis 1.zip"].iter().all(|name| t.hits().contains(&name.to_string())), "{:?}", t.hits());
    assert!(t.disk.sent.iter().rev().any(|act| matches!(act, Act::Find { path, .. } if path == "computer:")));
    t.on("zapis 1.zip");
    t.key(keys::F2, NONE);
    assert_eq!(t.view().field.text(), "zapis 1.zip", "wyniki to zwykłe pliki");
    t.key(keys::ESCAPE, NONE);
    t.key(keys::DELETE, NONE);
    assert!(!t.disk.has(r"D:\Zapisy\zapis 1.zip"));
}

#[test]
fn enter_in_the_search_takes_the_first_result() {
    let mut t = tiles(&at("Dokumenty"));
    t.seek("n");
    t.disk.find_wait = 200.0;
    t.key(0x41, CTRL);
    t.write("skrypt");
    t.key(keys::ENTER, NONE);
    assert!(t.picked().is_empty(), "nie ze starej listy");
    t.nap(450.0);
    assert!(t.picked() == ["skrypt.js"] && t.focused(files::LIST), "{:?}", t.picked());
    t.key(0x46, CTRL);
    t.write("plan");
    t.key(keys::ENTER, NONE);
    t.write(".txt");
    t.nap(600.0);
    assert!(t.picked().is_empty() && t.focused(files::SEARCH), "dalsze pisanie to odwołuje");
    t.key(0x41, CTRL);
    t.write("nic takiego");
    t.key(keys::ENTER, NONE);
    t.nap(500.0);
    assert!(t.focused(files::SEARCH), "bez wyników nie ma na co przejść");
    t.key(keys::ESCAPE, NONE);
    // W Ostatnich okno szuka samo.
    t.go("recent:");
    t.on("zachód słońca.jpg");
    t.key(0x46, CTRL);
    t.write("o");
    t.key(keys::ENTER, NONE);
    t.nap(100.0);
    let top = t.view().panes.list[0].entries[0].name.clone();
    assert!(top != "zachód słońca.jpg" && t.picked() == [top.clone()], "{top} {:?}", t.picked());
}

#[test]
fn half_done_changes_among_the_results() {
    let mut t = tiles(&at("Pobrane"));
    t.seek("raport");
    let main = t.room().main;
    t.click(Point { x: main.right() - 20.0, y: main.bottom() - 20.0 });
    t.key(0x41, CTRL);
    t.disk.partly = Some(1);
    t.key(keys::DELETE, NONE);
    t.nap(300.0);
    assert_eq!(t.hits().len(), 2, "co zostało na miejscu, zostaje też w wynikach");
    assert!(t.toast().unwrap().contains("Część została na swoim miejscu"), "{:?}", t.toast());
    t.key(0x5A, CTRL);
    t.nap(200.0);
    t.seek("faktur");
    assert!(t.hits().len() > 5);
    t.on("Faktury");
    t.key(keys::DELETE, NONE);
    t.nap(100.0);
    assert!(t.hits().is_empty(), "z folderem znika to, co w nim: {:?}", t.hits());
    t.key(keys::ESCAPE, NONE);
    t.disk.partly = Some(1);
    t.key(0x5A, CTRL);
    t.nap(100.0);
    assert_eq!(t.toast(), Some("Cofnięto tylko część zmian.".into()));
    // Nazwa z kropką na końcu: całe zdanie mieści się w oknie.
    t.disk.add(file("dane.", 5, 0.0), &at("Pobrane"));
    t.changed(&at("Pobrane"));
    t.on("dane.");
    t.key(keys::DELETE, NONE);
    t.nap(500.0);
    let words = t.toast().unwrap();
    assert!(words.ends_with("więc nic nie zostało zmienione."), "{words}");
    let r = t.stage.place_of(&words).expect("zdanie na ekranie");
    assert!(r.x >= 0.0 && r.right() <= 1200.0 && r.bottom() <= 726.0, "{r:?}");
}

#[test]
fn a_file_newer_than_what_the_window_remembers() {
    let mut t = open(Setup { start: Start { options: Options { tiles: InTiles::List, ..Options::default() }, ..started(&at("Archiwum"), None) }, ..Setup::default() });
    let fresh = |t: &mut Page, name: &str| t.disk.add(file(name, 5, 30.0), &at("Archiwum"));
    let shown = |t: &Page, name: &str| assert!(t.picked() == [name] && t.is_seen(name), "{name}: {:?} {:?}", t.picked(), t.try_item(name));
    fresh(&mut t, "skan 9999.jpg");
    t.show(&scan("skan 9999.jpg"));
    shown(&t, "skan 9999.jpg"); // w otwartym folderze
    t.key(keys::HOME, NONE);
    t.go(&at("Wideo"));
    fresh(&mut t, "skan 9998.jpg");
    t.show(&scan("skan 9998.jpg"));
    shown(&t, "skan 9998.jpg"); // w zapamiętanym
    t.key(keys::HOME, NONE);
    t.show(&scan("skan 9997.jpg"));
    fresh(&mut t, "skan 9997.jpg");
    t.changed(&at("Archiwum"));
    t.nap(300.0);
    shown(&t, "skan 9997.jpg"); // plik, który przyszedł chwilę później
    t.show(&scan("skan 9996.jpg"));
    t.key(keys::HOME, NONE);
    fresh(&mut t, "skan 9996.jpg");
    t.changed(&at("Archiwum"));
    assert_eq!(t.picked(), ["skan 1.jpg"], "chyba że wybrano coś innego");
}

#[test]
fn what_is_read_again() {
    let mut t = tiles(&at("Wideo"));
    t.disk.find("D:").unwrap().kind = DriveKind::Removable;
    t.stage.focus(false, t.now);
    t.stage.focus(true, t.now);
    t.nap(200.0);
    t.go(r"D:\");
    t.disk.add(file("z kamery.jpg", 5, 0.0), "D:");
    t.go(r"D:\");
    assert!(t.try_item("z kamery.jpg").is_some(), "pendrive'a nikt nie pilnuje");
    t.go(&at("Wideo"));
    let was = t.reads();
    t.go(&at("Wideo"));
    assert_eq!(t.reads(), was, "a pilnowany folder jest aktualny");
}

#[test]
fn a_short_name_becomes_the_long_one() {
    let (short, long) = (at(r"Pobrane\ZDJCIA~1"), at(r"Pobrane\Zdjęcia z gór"));
    let mut t = tiles(&at("Wideo"));
    t.go(&short);
    assert_eq!((t.view().folder(), t.place()), (long.as_str(), "Zdjęcia z gór".into()));
    t.disk.slowly.insert(short.clone(), 400.0);
    t.go(&at("Wideo"));
    t.go(&short);
    t.nap(400.0);
    t.on("góry 1.jpg");
    t.key(0x43, CTRL);
    t.key(0x56, CTRL);
    t.nap(100.0);
    assert_eq!(t.picked(), ["góry 1 (2).jpg"]);
    assert!(matches!(t.disk.sent.iter().rev().find(|act| matches!(act, Act::Watch(_))), Some(Act::Watch(paths)) if *paths == [long.clone()]));
}
