use super::*;

const BOTH: [bool; 2] = [false, true];
const TB: u64 = 1 << 40;

impl Page {
    /// Napisy w tym miejscu, po kolei.
    fn within(&self, r: Rect) -> Vec<String> {
        let mut all: Vec<(&str, Rect)> = self.stage.texts().filter(|(words, own)| r.contains(own.center()) && !words.is_empty()).collect();
        all.sort_by(|a, b| ((a.1.y / 6.0).round(), a.1.x).partial_cmp(&((b.1.y / 6.0).round(), b.1.x)).unwrap());
        all.into_iter().map(|each| each.0.to_owned()).collect()
    }
    fn spots(&self) -> Vec<(String, bool, Rect)> {
        let side = self.room().side;
        self.stage.roles().filter_map(|(_, role, name, _, r)| if let Role::Item(on) = role { (r.right() <= side.right() + 1.0).then(|| (name.to_owned(), on, r)) } else { None }).collect()
    }
    fn drives(&self) -> Vec<String> {
        self.view().places.drives.iter().filter_map(|drive| self.stage.cx.place(Id::from("place").of(&drive.path))).map(|r| self.within(r).join("|")).collect()
    }
    fn drive(&self, path: &str) -> Rect {
        self.stage.cx.place(Id::from("place").of(path)).unwrap_or_else(|| panic!("nie ma dysku {path}"))
    }
    /// Dysk odezwał się później.
    fn answer(&mut self, name: &str, change: impl FnOnce(&mut Thing)) {
        let thing = self.disk.find(name).expect("dysk");
        thing.silent = false;
        change(thing);
        let drive = self.disk.told(name);
        self.tell(|window, cx| window.heard(Heard { path: drive.path.clone(), drive: Some(drive) }, cx));
    }
    fn read_places(&mut self) {
        self.tell(|window, _| window.read_places());
    }
    fn questions(&self) -> usize {
        self.sent(|act| matches!(act, Act::Places { .. }))
    }
    fn count(&self) -> String {
        self.within(self.spot("Kosz"))[1..].concat().replace(|c: char| c.is_whitespace(), "")
    }
}

fn full(mac: bool, place: &str) -> Page {
    open(Setup { mac, h: 900.0, drives: true, start: started(place, None), ..Setup::default() })
}

#[test]
fn what_a_drive_says() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        assert_eq!(t.drives(), ["Windows|C:|259 GB wolne z 930 GB", "Gry|D:|1,1 TB wolne z 2 TB", "Kopia zapasowa|E:|38 GB wolne z 931 GB|Mało miejsca", "Pendrive|F:|21 GB wolne z 58 GB", "Dysk G:|bez płyty", "Dysk Z:|sprawdzam…"]);
        let used: Vec<_> = t.view().places.drives.iter().map(|drive| files::words::room_of(drive).used.map(|used| (used * 100.0).round() as i32)).collect();
        assert_eq!(used, [Some(72), Some(45), Some(96), Some(63), None, None]);
        let hint = files::words::room_of(&t.view().places.drives[0]).hint.replace(|c: char| c.is_whitespace(), " ");
        assert_eq!(hint, "Windows (C:) Dysk lokalny Wolne: 259 GB (278 099 132 416 B) Zajęte: 671 GB (720 480 763 904 B), 72% Razem: 930 GB (998 579 896 320 B)");
        let shapes: std::collections::HashSet<_> = t.view().places.drives.iter().map(|drive| files::art::shape_of(drive)).collect();
        assert_eq!(shapes.len(), 5, "każdy rodzaj ma swój rysunek");
        for (name, _, r) in t.spots() {
            t.hover(Point { x: 600.0, y: 400.0 });
            t.nap(800.0);
            t.hover(r.center());
            assert!(t.stage.due().is_some_and(|due| due <= t.now + 20.0), "{name} stoi pod wskaźnikiem");
        }
    }
}

#[test]
fn late_answers_of_drives() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        let last = |t: &Page| t.drives().last().cloned().unwrap();
        let place = t.drive(r"Z:\");
        t.answer("Z:", |drive| (drive.free, drive.total) = (Some(3 * TB), Some(8 * TB)));
        assert_eq!((last(&t), t.drive(r"Z:\").y), ("Dysk Z:|3 TB wolne z 8 TB".into(), place.y));
        t.answer("Z:", |drive| drive.label = Some("Wspólny".into()));
        assert_eq!(last(&t), "Wspólny|Z:|3 TB wolne z 8 TB");
        t.answer("Z:", |drive| (drive.label, drive.free, drive.total) = (None, None, None));
        assert_eq!(last(&t), "Dysk Z:|nie odpowiada");
        // Odpowiedź szybsza od listy nie przepada, a stara lista nie zastępuje nowej.
        t.disk.find("Z:").unwrap().silent = true;
        t.disk.counting = 60.0;
        t.stage.view.read_places();
        t.nap(10.0);
        t.answer("Z:", |drive| (drive.free, drive.total) = (Some(TB), Some(2 * TB)));
        assert_eq!(t.view().places.drives.last().unwrap().free, Some(TB));
        t.disk.counting = 80.0;
        let gone = t.disk.unplug("Z:").unwrap();
        t.stage.view.read_places();
        t.nap(10.0);
        t.disk.plug("Z:", gone);
        t.disk.counting = 0.0;
        t.read_places();
        assert_eq!(t.view().places.drives.len(), 6);
    }
}

#[test]
fn free_space_follows_without_asking_all_the_time() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        let before = t.questions();
        t.nap(2500.0);
        assert_eq!(t.questions(), before);
        assert_eq!(t.stage.due(), None);
        // Liczby, które zmienią się w środku kliknięcia, nie zabierają go.
        let p = t.drive(r"D:\").center();
        t.down(p);
        *t.disk.find("C:").unwrap().free.as_mut().unwrap() -= 5 * GB;
        t.read_places();
        t.up(p);
        t.nap(200.0);
        assert_eq!((t.place(), t.drives()[0].as_str()), ("Gry".into(), "Windows|C:|254 GB wolne z 930 GB"));
        assert_eq!(t.spots().into_iter().filter(|each| each.1).map(|each| each.0).collect::<Vec<_>>(), ["Gry"]);
        t.go(&at("Pobrane"));
        t.disk.find("E:").unwrap().free = Some((1.004 * GB as f64) as u64);
        let p = t.item("dolina.mp4").center();
        t.pull(p);
        let to = t.drive(r"E:\").center();
        assert_eq!(t.over(to, NONE), Effect::Copy);
        assert_eq!(t.view().carry.hint(), Some("Kopiuj do „E:”"));
        assert_eq!(t.view().target, Some(Target::Spot(Id::from("place").of(r"E:\"))));
        t.drop(to, NONE);
        t.release();
        assert_eq!((t.disk.names("E:").last().map(String::as_str), t.drives()[2].as_str()), (Some("dolina.mp4"), "Kopia zapasowa|E:|940 MB wolne z 931 GB|Mało miejsca"));
        t.disk.find("C:").unwrap().free = Some(200 * GB);
        t.changed(&at("Pobrane"));
        assert_eq!(t.drives()[0], "Windows|C:|200 GB wolne z 930 GB", "folder mówi przy okazji o swoim dysku");
    }
}

#[test]
fn drives_come_and_go() {
    let camera = || Thing { label: Some("Aparat".into()), kind: DriveKind::Removable, free: Some(GB), total: Some(64 * GB), ..Thing::default() };
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        let once = t.questions();
        t.disk.plug("H:", camera());
        t.tell(|window, cx| window.drives_changed(cx));
        t.tell(|window, cx| window.drives_changed(cx));
        t.nap(400.0);
        assert_eq!((t.drives().last().unwrap().as_str(), t.questions() - once), ("Aparat|H:|1 GB wolne z 64 GB|Mało miejsca", 1), "kilka zgłoszeń, jedno pytanie");
        t.disk.unplug("H:");
        t.tell(|window, cx| window.drives_changed(cx));
        t.nap(400.0);
        assert_eq!(t.drives().len(), 6);
        t.tell(|window, cx| window.heard(Heard { path: r"F:\".into(), drive: None }, cx));
        assert_eq!(t.drives().len(), 5, "pusty czytnik znika");
        t.answer("F:", |_| {});
        assert!(t.drives().len() == 6 && t.drives()[3].contains("|F:|"), "a karta wraca na swoje miejsce");
        t.read_places();
        // Dysk podłączony, gdy widać wszystkie dyski, trafia na obie listy, chociaż jedna odpowiedź jest późniejsza.
        t.go("computer:");
        t.tell(|window, cx| window.set_options(|options| options.columns = InColumns::Icons, cx));
        t.disk.counting = 250.0;
        t.disk.plug("H:", camera());
        t.tell(|window, cx| window.drives_changed(cx));
        t.nap(900.0);
        assert_eq!(t.drives().last().unwrap(), "Aparat|H:|1 GB wolne z 64 GB|Mało miejsca");
        let words = t.within(t.item("Aparat"));
        assert!(words.iter().any(|words| words.contains("1 GB wolne z 64 GB")), "{words:?}");
    }
}

#[test]
fn the_number_by_the_bin() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        assert_eq!(t.count(), "");
        t.on("poranek.jpg");
        t.key(keys::DELETE, NONE);
        t.nap(100.0);
        assert_eq!(t.count(), "1");
        t.tell(|window, cx| window.binned(Some(1240), cx));
        assert_eq!(t.count(), "1240");
        t.tell(|window, cx| window.binned(None, cx));
        assert_eq!(t.count(), "", "gdy nikt nie wie, nie ma liczby");
        t.go("bin:");
        assert_eq!(t.count(), "1", "otwarty Kosz sam wie, ile w nim jest");
        let free = t.view().places.drives[0].free;
        t.tap("Opróżnij Kosz");
        t.nap(150.0);
        assert!(t.count().is_empty() && t.view().places.drives[0].free > free, "po opróżnieniu na dysku jest więcej miejsca");
    }
}

#[test]
fn groups_fold() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        let first = if mac { "Ulubione" } else { "Miejsca" };
        let folded = |t: &Page| t.stage.roles().filter(|each| each.3 == Some("zwinięte")).map(|each| each.2.to_owned()).collect::<Vec<_>>();
        let all: Vec<_> = t.stage.roles().filter(|each| each.3 == Some("rozwinięte")).map(|each| each.2.to_owned()).collect();
        assert_eq!(all, if mac { vec!["Ulubione", "Dyski", "Inne"] } else { vec!["Miejsca", "Dyski"] });
        t.tap(first);
        assert_eq!((folded(&t), t.options().folded), (names(&[first]), vec![Group::Places]));
        assert_eq!(t.spots().len(), if mac { 8 } else { 7 });
        t.go(r"D:\");
        t.tell(|_, cx| cx.focus(Id::from("group").of(Group::Places as usize)));
        t.key(keys::ENTER, NONE);
        assert!(folded(&t).is_empty(), "klawiatura też rozwija");
        t.go(r"C:\Users");
        assert_eq!(t.spots().into_iter().filter(|each| each.1).map(|each| each.0).collect::<Vec<_>>(), ["Windows"]);
    }
    let t = open(Setup { drives: true, start: Start { options: Options { folded: vec![Group::Drives], ..Options::default() }, ..started(&at("Pobrane"), None) }, ..Setup::default() });
    assert!(t.drives().is_empty(), "co było zwinięte, zostaje zwinięte");
}

#[test]
fn the_drives_of_this_computer() {
    for mac in BOTH {
        let mut t = full(mac, &at("Pobrane"));
        t.tell(|window, cx| window.set_options(|options| options.columns = InColumns::Icons, cx));
        t.go("computer:");
        let said: Vec<String> = ["Gry", "Kopia zapasowa", "Pendrive", "Dysk G:"].into_iter().map(|name| t.within(t.item(name)).join("|")).collect();
        let low = format!("Kopia zapasowa|E:|Mało miejsca{}38 GB wolne z 931 GB", if mac { "\n" } else { ", " });
        assert_eq!(said, ["Gry|D:|1,1 TB wolne z 2 TB", low.as_str(), "Pendrive|F:|21 GB wolne z 58 GB", "Dysk G:|bez płyty"]);
        t.on("Gry");
        t.disk.find("D:").unwrap().free = Some(TB);
        t.read_places();
        assert!(t.within(t.item("Gry")).contains(&"1 TB wolne z 2 TB".into()) && t.picked() == ["Gry"]);
        t.twice("Gry");
        assert_eq!(t.place(), "Gry");
    }
}

#[test]
fn the_narrow_panel() {
    for mac in BOTH {
        let mut t = open(Setup { mac, w: 760.0, h: 480.0, drives: true, start: started(&at("Pobrane"), None), ..Setup::default() });
        let side = t.room().side;
        let out: Vec<_> = t.stage.texts().filter(|(_, r)| side.contains(r.center()) && r.right() > side.right() - 6.0).map(|each| each.0.to_owned()).collect();
        assert!(out.is_empty(), "{out:?}");
        t.wheel(side.center(), -30.0, NONE);
        t.nap(300.0);
        assert!(t.spot("Kosz").bottom() <= side.bottom() + 1.0, "do Kosza da się dojechać");
    }
}

#[test]
fn files_fall_only_on_places_that_are_seen() {
    for mac in BOTH {
        let mut t = open(Setup { mac, w: 760.0, h: 480.0, drives: true, start: started(&at("Pobrane"), None), ..Setup::default() });
        let side = t.room().side;
        let bin = t.spot("Kosz").center();
        assert!(!side.contains(bin), "Kosz jest poza oknem listy");
        let p = t.view().entries().iter().find_map(|entry| t.try_item(&entry.name).filter(|r| t.room().main.contains(r.center()))).unwrap().center();
        t.pull(p);
        assert_eq!((t.over(bin, NONE), t.view().target.clone()), (Effect::None, None));
        t.release();
        // Po przewinięciu Kosz przyjmuje, a to, co wyjechało górą, już nie.
        t.wheel(side.center(), -30.0, NONE);
        t.nap(300.0);
        let first = t.spots()[0].2.center();
        assert!(!side.contains(first));
        t.pull(p);
        assert_eq!(t.over(first, NONE), Effect::None);
        let bin = t.spot("Kosz").center();
        assert_eq!((t.over(bin, NONE), t.view().carry.hint()), (Effect::Move, Some("Do kosza")));
        t.release();
    }
}
