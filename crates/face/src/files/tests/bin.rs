use super::*;

const BOTH: [bool; 2] = [false, true];
const NAMES: [&str; 5] = ["poranek.jpg", "umowa najmu.pdf", "nocny szlak.jpg", "stary bilet.pdf", "raport 9.pdf"];

impl Page {
    /// Pasek nad Koszem: zdanie i przyciski.
    fn bar(&self) -> Option<String> {
        let bar = self.room().binned?;
        let mut words: Vec<&str> = Vec::new();
        // To samo zdanie bywa też w stopce.
        for each in self.stage.said().filter(|words| self.stage.place_of(words).is_some_and(|r| bar.contains(r.center()))) {
            if !words.contains(&each) {
                words.push(each);
            }
        }
        Some(words.join("|"))
    }
    fn in_bar(&self, name: &str) -> Point {
        let bar = self.room().binned.expect("pasek Kosza");
        self.stage.roles().find(|each| each.2 == name && bar.contains(each.4.center())).unwrap_or_else(|| panic!("nie ma na pasku: {name}")).4.center()
    }
    fn bar_press(&mut self, name: &str) {
        let p = self.in_bar(name);
        self.click(p);
    }
    fn erased(&self) -> usize {
        self.sent(|act| matches!(act, Act::Erase { .. }))
    }
    fn asked(&self) -> bool {
        self.view().is_asking()
    }
    fn sure(&self) -> Point {
        self.stage.roles().filter(|each| each.2 == "Usuń na zawsze").last().expect("przycisk").4.center()
    }
    /// „Tak” działa dopiero po chwili.
    fn agree(&mut self) {
        self.nap(700.0);
        let p = self.sure();
        self.click(p);
    }
    fn fill(&mut self, names: &[&str]) {
        let paths: Vec<String> = names.iter().map(|name| at(&format!(r"Pobrane\{name}"))).collect();
        self.disk.throw(&paths);
        self.go("bin:");
    }
}

fn full(mac: bool) -> Page {
    let mut t = open(Setup { mac, start: started(&at("Pobrane"), None), ..Setup::default() });
    t.fill(&NAMES);
    t
}

#[test]
fn the_bar_over_the_bin() {
    for mac in BOTH {
        let mut t = open(Setup { mac, start: started(&at("Pobrane"), None), ..Setup::default() });
        assert_eq!(t.bar(), None);
        t.go("bin:");
        assert_eq!(t.bar(), None, "pusty Kosz");
        t.go(&at("Pobrane"));
        t.fill(&NAMES);
        assert_eq!(t.bar(), Some("5 pozycji|Opróżnij Kosz".into()));
        t.on("stary bilet.pdf");
        assert_eq!(t.bar(), Some("Zaznaczono 1 z 5|Przywróć|Usuń na zawsze|Opróżnij Kosz".into()));
    }
}

#[test]
fn deleting_for_good_asks_first() {
    for mac in BOTH {
        let mut t = full(mac);
        t.on("stary bilet.pdf");
        t.key(keys::DELETE, NONE);
        t.nap(250.0);
        assert!(t.asked() && t.erased() == 0 && t.focused("sure-no") && t.says("Usunąć na zawsze: „stary bilet.pdf”?"), "klawiatura stoi na Anuluj");
        t.key(keys::ESCAPE, NONE);
        assert!(!t.asked() && t.erased() == 0 && t.picked() == ["stary bilet.pdf"]);
        t.hold(keys::DELETE, NONE);
        assert!(t.asked());
        t.key(keys::ENTER, NONE);
        assert!(!t.asked() && t.erased() == 0, "sam Enter znaczy nie");
        // Lista pod pytaniem nie słucha, a klik obok znaczy „nie”.
        t.key(keys::DELETE, NONE);
        t.key(0x41, CTRL);
        t.key(keys::DELETE, NONE);
        t.nap(700.0);
        t.click(Point { x: 12.0, y: 400.0 });
        assert!(!t.asked() && t.erased() == 0 && t.picked().len() == 1);
        t.context("stary bilet.pdf");
        t.choose("Usuń na zawsze…");
        assert!(t.asked());
        t.go(&at("Pobrane"));
        assert!(!t.asked() && t.erased() == 0, "pójście gdzie indziej zabiera pytanie");
    }
}

#[test]
fn a_hasty_yes_does_not_count() {
    for mac in BOTH {
        let mut t = full(mac);
        t.on("stary bilet.pdf");
        t.key(keys::DELETE, NONE);
        let yes = t.sure();
        t.press(yes, Button::Left, NONE, 2);
        assert!(t.asked() && t.erased() == 0, "za wcześnie");
        t.key(keys::ESCAPE, NONE);
        // Druga połowa dwukliku: pierwszy klik był tuż przed końcem czekania.
        t.key(keys::DELETE, NONE);
        t.nap(480.0);
        t.hover(yes);
        for _ in 0..2 {
            t.stage.pointer(Pointer::Down(Button::Left, yes), t.now);
            t.nap(20.0);
            t.stage.pointer(Pointer::Up(Button::Left, yes), t.now);
            t.nap(130.0);
        }
        assert!(t.asked() && t.erased() == 0);
    }
}

#[test]
fn only_the_chosen_things_are_gone() {
    for mac in BOTH {
        let mut t = full(mac);
        t.on("stary bilet.pdf");
        t.bar_press("Usuń na zawsze");
        t.agree();
        assert_eq!(t.disk.bin(), ["poranek.jpg", "umowa najmu.pdf", "nocny szlak.jpg", "raport 9.pdf"]);
        assert_eq!((t.toast(), t.bar()), (Some("Usunięto na zawsze: 1".into()), Some("4 pozycje|Opróżnij Kosz".into())));
        t.key(0x46, CTRL);
        t.write("raport");
        t.nap(350.0);
        t.on("raport 9.pdf");
        t.bar_press("Usuń na zawsze");
        t.agree();
        assert!(t.disk.bin().len() == 3 && t.try_item("raport 9.pdf").is_none(), "także wśród wyników");
        t.go(&at("Pobrane"));
        t.go("bin:");
        t.on("poranek.jpg");
        t.key(0x41, CTRL);
        t.disk.keeps = 1;
        t.bar_press("Usuń na zawsze");
        assert!(t.says("Usunąć na zawsze: 3 pozycje?"));
        t.agree();
        assert_eq!((t.disk.bin().len(), t.toast()), (1, Some("Usunięto na zawsze: 2. Reszta została w Koszu.".into())));
    }
}

#[test]
fn restoring_happens_once() {
    for mac in BOTH {
        let mut t = open(Setup { mac, start: started(&at("Pobrane"), None), ..Setup::default() });
        t.fill(&["raport 10.pdf"]);
        t.key(0x46, CTRL);
        t.write("raport");
        t.nap(350.0);
        t.on("raport 10.pdf");
        t.disk.slowly.insert("bin:".into(), 100.0);
        let p = t.in_bar("Przywróć");
        t.press(p, Button::Left, NONE, 2);
        t.nap(300.0);
        assert!(t.try_item("raport 10.pdf").is_none() && t.changes().len() == 1 && t.disk.has(&at(r"Pobrane\raport 10.pdf")));
        assert!(t.toast().is_some() && t.says("Cofnij"));
    }
}

#[test]
fn emptying() {
    for mac in BOTH {
        let mut t = full(mac);
        t.disk.refused = true;
        t.bar_press("Opróżnij Kosz");
        assert!(t.disk.bin().len() == 5 && t.bar().is_some(), "„nie” w pytaniu Windows niczego nie zmienia");
        t.disk.refused = false;
        t.bar_press("Opróżnij Kosz");
        assert!(t.disk.bin().is_empty() && t.bar().is_none() && t.says("Kosz jest pusty."));
        t.go(&at("Pobrane"));
        t.fill(&["dolina.mp4"]);
        let list = t.view().panes.list[0].area;
        t.press(Point { x: list.right() - 8.0, y: list.bottom() - 8.0 }, Button::Right, NONE, 1);
        t.choose("Opróżnij Kosz…");
        assert!(t.disk.bin().is_empty(), "menu pustego miejsca");
    }
}

#[test]
fn the_bar_fits_in_a_narrow_window() {
    for mac in BOTH {
        let mut t = open(Setup { mac, w: 640.0, h: 480.0, start: started(&at("Pobrane"), None), ..Setup::default() });
        t.fill(&["poranek.jpg"]);
        t.on("poranek.jpg");
        let bar = t.room().binned.expect("pasek");
        for name in ["Przywróć", "Usuń na zawsze", "Opróżnij Kosz"] {
            let r = t.stage.roles().find(|each| each.2 == name).expect(name).4;
            assert!(r.x >= bar.x && r.right() <= bar.right() + 1.0, "{name} {r:?} {bar:?}");
        }
    }
}
