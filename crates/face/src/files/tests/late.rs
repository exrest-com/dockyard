use super::*;

const NEW: Mods = Mods { ctrl: true, shift: true, alt: false };

impl Page {
    fn paste(&mut self) {
        self.key(0x56, CTRL);
    }
    fn deletions(&self) -> usize {
        self.changes().iter().filter(|change| matches!(change, Change::Delete { .. })).count()
    }
    fn naming(&self) -> Option<String> {
        self.view().naming.as_ref().map(|_| self.view().field.text().to_owned())
    }
    /// Zaznacza plik i pisze nową nazwę, jeszcze bez Entera.
    fn rename(&mut self, name: &str, to: &str) {
        self.on(name);
        self.key(keys::F2, NONE);
        self.write(to);
    }
    fn home(&mut self) -> Vec<String> {
        self.disk.names(&at("Pobrane"))
    }
}

/// Zmiany trwają, a człowiek klika dalej.
fn slow() -> Page {
    let mut t = tiles(&at("Pobrane"));
    t.disk.acting = 900.0;
    t
}

#[test]
fn a_paste_does_not_take_away_a_newer_choice() {
    let mut t = slow();
    t.on("czcionki.zip");
    t.key(0x43, CTRL);
    t.paste();
    t.nap(1000.0);
    assert_eq!(t.picked(), ["czcionki (2).zip"], "nikt nic nie ruszył, więc kopia jest zaznaczona");
    t.paste();
    t.on("poranek.jpg");
    t.nap(1000.0);
    assert!(t.picked() == ["poranek.jpg"] && t.home().contains(&"czcionki (3).zip".into()));
    t.paste();
    t.key(keys::ESCAPE, NONE);
    t.nap(1000.0);
    assert!(t.picked().is_empty(), "pusty wybór też jest wyborem");
    t.paste();
    t.go(&at("Wideo"));
    t.go(&at("Pobrane"));
    t.on("umowa najmu.pdf");
    t.nap(1000.0);
    assert_eq!(t.picked(), ["umowa najmu.pdf"]);
}

#[test]
fn a_deletion_does_not_move_a_newer_choice() {
    let mut t = slow();
    t.on("umowa najmu.pdf");
    t.key(keys::DELETE, NONE);
    t.on("budżet 2027.xlsx");
    t.nap(1000.0);
    assert!(t.picked() == ["budżet 2027.xlsx"] && !t.home().contains(&"umowa najmu.pdf".into()));
    t.on("zachód słońca.jpg");
    t.key(keys::DELETE, NONE);
    t.key(keys::ESCAPE, NONE);
    t.nap(1000.0);
    assert!(t.picked().is_empty());
}

#[test]
fn a_name_ended_elsewhere_leaves_the_choice() {
    let mut t = slow();
    t.rename("lista zakupów.docx", "zakupy");
    t.on("budżet 2027.xlsx");
    t.nap(1000.0);
    assert!(t.home().contains(&"zakupy.docx".into()) && t.picked() == ["budżet 2027.xlsx"], "{:?}", t.picked());
    t.rename("zakupy.docx", "spis");
    let search = t.role("Szukaj w tym folderze").center();
    t.click(search);
    t.nap(1000.0);
    assert!(t.home().contains(&"spis.docx".into()) && t.picked().is_empty() && t.focused(files::SEARCH), "{:?}", t.picked());
    // Zajęta nazwa zakończona kliknięciem obok: zdanie, a wybór zostaje.
    t.on("spis.docx");
    t.key(keys::F2, NONE);
    t.key(0x41, CTRL);
    t.write("poranek.jpg");
    t.on("dolina.mp4");
    t.nap(1000.0);
    assert!(t.picked() == ["dolina.mp4"] && t.naming().is_none() && t.toast().unwrap().starts_with("Plik o tej nazwie"), "{:?} {:?}", t.picked(), t.naming());
    t.rename("spis.docx", "lista");
    t.key(keys::ENTER, NONE);
    t.on("dolina.mp4");
    t.nap(1000.0);
    assert_eq!(t.picked(), ["dolina.mp4"], "Enter, a potem klik: wygrywa klik");
}

#[test]
fn naming_belongs_to_the_right_file() {
    let mut t = slow();
    t.context("dolina.mp4");
    t.tell(|window, cx| window.choose(vec![at(r"Pobrane\poranek.jpg")], cx));
    t.choose("Zmień nazwę");
    assert_eq!((t.naming(), t.picked()), (Some("dolina.mp4".into()), names(&["dolina.mp4"])), "nazwa z menu jest pliku z menu");
    t.key(keys::ESCAPE, NONE);
    t.key(0x4E, NEW);
    t.on("poranek.jpg");
    t.nap(1000.0);
    assert_eq!((t.naming(), t.picked()), (None, names(&["poranek.jpg"])), "nowy folder nie zmienia nazwy innego pliku");
    t.key(0x4E, NEW);
    t.nap(1000.0);
    assert_eq!(t.naming(), Some("Nowy folder (2)".into()));
}

#[test]
fn held_keys_do_their_work_once() {
    let mut t = tiles(&at("Pobrane"));
    t.on("poranek.jpg");
    t.hold(keys::DELETE, NONE);
    assert_eq!(t.disk.bin().len(), 1);
    t.key(keys::DELETE, NONE);
    assert_eq!(t.disk.bin().len(), 2);
    t.hold(0x5A, CTRL);
    assert_eq!(t.disk.bin().len(), 1);
    t.on("umowa najmu.pdf");
    t.key(0x43, CTRL);
    t.go(&at(r"Obrazy\Ekran"));
    t.hold(0x56, CTRL);
    assert_eq!(t.disk.names(&at(r"Obrazy\Ekran")).len(), 1);

    t.go(&at(r"Obrazy\Wakacje 2026"));
    let runs = |t: &Page| t.sent(|act| matches!(act, Act::Run { .. }));
    t.on("bilety.pdf");
    t.hold(keys::ENTER, NONE);
    assert_eq!(runs(&t), 1);
    t.key(keys::F2, NONE);
    t.hold(keys::ENTER, NONE);
    assert!(runs(&t) == 1 && t.naming().is_none(), "Enter przytrzymany po nazwie nie otwiera pliku");
    t.key(keys::HOME, NONE);
    let first = t.picked();
    t.hold(keys::RIGHT, NONE);
    assert_eq!((first, t.picked()), (names(&["Film z drona"]), names(&["zatoka.jpg"])), "strzałki idą dalej");
    t.hold(keys::SPACE, NONE);
    assert!(t.view().is_peeking());
    t.key(keys::ESCAPE, NONE);

    t.disk.acting = 700.0;
    let before = t.deletions();
    t.on("kolacja.jpg");
    t.key(keys::DELETE, NONE);
    t.on("las.jpg");
    t.key(keys::DELETE, NONE);
    assert_eq!(t.deletions(), before + 1, "drugie usuwanie czeka na pierwsze");
    t.nap(800.0);
    t.key(keys::DELETE, NONE);
    assert_eq!(t.deletions(), before + 2);
    assert_eq!(t.changes().last(), Some(&Change::Delete { paths: vec![at(r"Obrazy\Wakacje 2026\las.jpg")] }));
}

#[test]
fn a_late_naming_is_called_off() {
    let mut t = tiles(&at(r"Obrazy\Wakacje 2026"));
    let twice = |t: &mut Page| {
        t.on("miasteczko.jpg");
        let p = t.stage.place_of("miasteczko.jpg").unwrap().center();
        t.down(p);
        t.up(p);
        assert!(t.view().rename_at.is_some());
    };
    twice(&mut t);
    t.key(keys::RIGHT, NONE);
    t.nap(700.0);
    assert_eq!(t.naming(), None, "klawisz");
    twice(&mut t);
    t.tell(|window, cx| window.choose(vec![at(r"Obrazy\Wakacje 2026\zatoka.jpg")], cx));
    t.nap(700.0);
    assert_eq!(t.naming(), None, "inny wybór");
    twice(&mut t);
    t.tell(|window, cx| window.go_to(&at("Dokumenty"), Some(at(r"Dokumenty\plan.txt")), cx));
    t.nap(700.0);
    assert_eq!((t.naming(), t.picked()), (None, names(&["plan.txt"])), "inny folder");
}
