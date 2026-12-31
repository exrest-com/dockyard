use super::*;

fn downloads(name: &str) -> String {
    at(&format!(r"Pobrane\{name}"))
}

impl Page {
    fn hint(&self) -> String {
        self.view().carry.hint().unwrap_or_default().to_owned()
    }
    fn grab(&mut self, name: &str) {
        let p = self.item(name).center();
        self.pull(p);
    }
    /// Puszcza to, co ciągnie, i mówi oknu, że Windows skończył.
    fn put_on(&mut self, r: Rect, mods: Mods) {
        self.drop(r.center(), mods);
        self.release();
    }
    /// Nazwy folderów w kolumnach.
    fn columns(&self) -> String {
        self.view().panes.list.iter().map(|pane| pane.path.rsplit('\\').next().unwrap_or_default().to_owned()).collect::<Vec<_>>().join(">")
    }
}

#[test]
fn dragging_the_chosen_files_moves_them() {
    let mut t = tiles(&at("Pobrane"));
    t.on("poranek.jpg");
    t.on_with("umowa najmu.pdf", CTRL);
    t.grab("poranek.jpg");
    assert!(matches!(t.disk.sent.last(), Some(Act::Drag(paths)) if paths.len() == 2), "ciągnięty jest cały wybór, przez Windows");
    let to = t.item("Faktury");
    assert_eq!((t.over(to.center(), CTRL), t.hint()), (Effect::Copy, "Kopiuj do „Faktury”".into()));
    assert_eq!((t.over(to.center(), NONE), t.hint()), (Effect::Move, "Przenieś do „Faktury”".into()));
    assert_eq!(t.view().target, Some(Target::Item(at("Pobrane"), downloads("Faktury"))));
    t.put_on(to, NONE);
    assert_eq!(t.changes(), [Change::Move { paths: vec![downloads("poranek.jpg"), downloads("umowa najmu.pdf")], to: downloads("Faktury") }]);
    assert!(t.disk.has(&downloads(r"Faktury\poranek.jpg")) && !t.disk.has(&downloads("poranek.jpg")) && t.view().target.is_none());
    t.key(0x5A, CTRL);
    assert!(t.disk.has(&downloads("poranek.jpg")));
    assert_eq!(t.picked(), ["poranek.jpg", "umowa najmu.pdf"]);
}

#[test]
fn some_drops_do_nothing() {
    let mut t = tiles(&at("Pobrane"));
    t.grab("Faktury");
    let own = t.item("Faktury");
    assert_eq!((t.over(own.center(), NONE), t.hint()), (Effect::None, String::new()), "folder nie wejdzie sam w siebie");
    t.put_on(own, NONE);
    t.grab("Faktury");
    let near = t.item("czcionki.zip");
    t.put_on(near, NONE);
    assert!(t.changes().is_empty(), "ten sam folder");
}

#[test]
fn files_go_onto_places_drives_the_bin_and_crumbs() {
    let mut t = tiles(&at("Pobrane"));
    t.grab("budżet 2027.xlsx");
    let to = t.spot("Dokumenty");
    t.put_on(to, NONE);
    assert!(t.disk.has(&at(r"Dokumenty\budżet 2027.xlsx")) && !t.disk.has(&downloads("budżet 2027.xlsx")));
    // Inny dysk kopiuje, chyba że trzyma się Shift.
    let to = t.spot("Gry");
    t.grab("dolina.mp4");
    t.over(to.center(), NONE);
    assert!(t.hint().starts_with("Kopiuj do"), "{}", t.hint());
    t.put_on(to, NONE);
    assert!(t.disk.has(r"D:\dolina.mp4") && t.disk.has(&downloads("dolina.mp4")));
    t.grab("dolina.mp4");
    t.put_on(to, SHIFT);
    assert!(!t.disk.has(&downloads("dolina.mp4")));
    let to = t.spot("Kosz");
    t.grab("czcionki.zip");
    t.over(to.center(), NONE);
    assert_eq!(t.hint(), "Do kosza");
    t.put_on(to, NONE);
    assert_eq!(t.disk.bin(), ["czcionki.zip"]);
    t.go(&downloads("Faktury"));
    t.grab("faktura 1.pdf");
    let crumb = t.view().crumb_spots.iter().find(|each| each.1 == at("Pobrane")).and_then(|each| t.stage.cx.place(each.0)).expect("okruszek");
    t.put_on(crumb, NONE);
    assert!(t.disk.has(&downloads("faktura 1.pdf")));
}

#[test]
fn a_folder_opens_under_waiting_files() {
    let mut t = tiles(&at("Pobrane"));
    t.grab("poranek.jpg");
    let p = t.item("Projekt domu").center();
    t.over(p, NONE);
    t.nap(500.0);
    assert_eq!(t.place(), "Pobrane");
    t.nap(400.0);
    assert_eq!(t.place(), "Projekt domu");
    let main = t.room().main;
    t.drop(Point { x: main.right() - 20.0, y: main.bottom() - 60.0 }, NONE);
    t.release();
    assert!(t.disk.has(&downloads(r"Projekt domu\poranek.jpg")));
    assert_eq!(t.picked(), ["poranek.jpg"]);
}

#[test]
fn the_list_rolls_at_its_edge_only_while_dragging() {
    let mut t = tiles(&downloads("Zdjęcia z gór"));
    t.grab("góry 1.jpg");
    let main = t.room().main;
    t.over(Point { x: main.center().x, y: main.bottom() - 6.0 }, NONE);
    t.nap(400.0);
    let rolled = t.view().panes.list[0].to;
    assert!(rolled > 60.0, "{rolled}");
    t.release();
    let left = t.view().panes.list[0].to;
    t.nap(500.0);
    assert_eq!(t.view().panes.list[0].to, left);
    assert_eq!(t.stage.due(), None);
}

#[test]
fn files_come_from_other_programs() {
    let mut t = tiles(&at("Wideo"));
    let p = t.room().main.center();
    assert_eq!(t.over(p, NONE), Effect::Copy, "tamten program nie może usunąć swoich plików");
    assert_eq!((t.hint(), t.view().target.clone()), ("Upuść w „Wideo”".into(), Some(Target::Pane(at("Wideo")))));
    t.drop(p, NONE);
    assert_eq!(t.changes(), [Change::Copy { paths: vec![r"D:\instalator.exe".into()], to: at("Wideo") }]);
    assert!(t.disk.has(r"D:\instalator.exe") && t.picked() == ["instalator.exe"]);
    t.disk.outside = vec![at(r"Pulpit\notatki.txt")];
    t.drop(p, NONE);
    assert!(matches!(t.changes().last(), Some(Change::Move { .. })), "ten sam dysk przenosi");
    assert!(t.disk.has(&at(r"Wideo\notatki.txt")) && !t.disk.has(&at(r"Pulpit\notatki.txt")));
    t.go("recent:");
    assert_eq!((t.over(p, NONE), t.hint()), (Effect::None, String::new()));
    let before = t.changes().len();
    t.drop(p, NONE);
    assert_eq!(t.changes().len(), before);
}

#[test]
fn walking_in_columns() {
    let mut t = columns(&at("Obrazy"));
    t.on("Wakacje 2026");
    assert_eq!(t.columns(), "Obrazy>Wakacje 2026");
    t.on("zatoka.jpg");
    assert_eq!((t.place(), t.picked()), ("Wakacje 2026".into(), names(&["zatoka.jpg"])));
    let see = t.view().panes.see.expect("podgląd");
    assert!(t.stage.roles().any(|each| each.1 == Role::Heading && each.2 == "zatoka.jpg" && see.contains(each.4.center())), "wybrany plik widać po prawej");
    assert_eq!(t.crumbs(), ["Windows", "Users", "Someone", "Obrazy", "Wakacje 2026"], "na dole jest cała ścieżka");
    t.key(keys::LEFT, NONE);
    assert_eq!((t.picked(), t.columns()), (names(&["Wakacje 2026"]), "Obrazy>Wakacje 2026".into()));
    t.key(keys::RIGHT, NONE);
    assert_eq!((t.picked(), t.place()), (names(&["Film z drona"]), "Wakacje 2026".into()));
    t.nap(80.0);
    assert_eq!(t.columns(), "Obrazy>Wakacje 2026>Film z drona");
    t.key(keys::UP, ALT);
    assert_eq!(t.place(), "Obrazy");
    let next = at(r"Obrazy\Wakacje 2026");
    t.disk.add(file("nowy.jpg", 5, 0.0), &next);
    t.changed(&next);
    assert!(t.try_item("nowy.jpg").is_some(), "sąsiednia kolumna też idzie za dyskiem");
    let watched = t.disk.sent.iter().rev().find_map(|act| if let Act::Watch(paths) = act { Some(paths.clone()) } else { None });
    assert_eq!(watched, Some(vec![at("Obrazy"), next.clone()]));
    t.on("tapeta.png");
    t.grab("tapeta.png");
    let to = t.item("Zapisane");
    t.put_on(to, NONE);
    assert!(t.disk.has(&at(r"Obrazy\Zapisane\tapeta.png")));
    t.go(&join(&next, "Film z drona"));
    assert!(t.columns().ends_with("Wakacje 2026>Film z drona"), "{}", t.columns());
    t.key(0x46, CTRL);
    t.write("lot");
    t.nap(350.0);
    assert_eq!((t.view().mode(), t.items().len()), (Mode::List, 1), "wyniki są listą");
    t.key(keys::ESCAPE, NONE);
    assert!(t.view().mode() == Mode::Columns && t.columns().ends_with("Film z drona"));
}

#[test]
fn the_views_of_macos_keep_the_choice() {
    let mut t = columns(&at(r"Obrazy\Wakacje 2026"));
    t.on("zatoka.jpg");
    for (name, kind, mode) in [("Ikony", InColumns::Icons, Mode::Icons), ("Lista", InColumns::List, Mode::List), ("Galeria", InColumns::Gallery, Mode::Gallery)] {
        t.tap(name);
        t.nap(350.0);
        assert_eq!((t.picked(), t.options().columns, t.view().mode()), (names(&["zatoka.jpg"]), kind, mode));
    }
    t.key(keys::LEFT, NONE);
    t.nap(200.0);
    assert_eq!(t.picked(), ["przełęcz.jpg"]);
    let main = t.room().main;
    assert!(t.stage.roles().any(|each| each.1 == Role::Heading && each.2 == "przełęcz.jpg" && main.contains(each.4.center())));
    let orders: Vec<Order> = ["Zamknij", "Minimalizuj", "Powiększ na cały ekran"].into_iter().flat_map(|name| {
        let r = t.role(name);
        assert!(r.right() < 100.0, "{name}");
        t.click(r.center());
        std::mem::take(&mut t.stage.cx.orders).into_iter().filter(|order| !matches!(order, Order::Tip(_)))
    }).collect();
    assert_eq!(orders, [Order::Close, Order::Minimize, Order::Maximize]);
}

#[test]
fn nothing_sticks_out_of_the_smallest_window() {
    for (mac, place, file) in [(false, at("Pobrane"), "poranek.jpg"), (true, at(r"Obrazy\Wakacje 2026"), "zatoka.jpg")] {
        let t = open(Setup { mac, w: 760.0, h: 480.0, start: started(&place, Some(file)), ..Setup::default() });
        let main = t.room().main;
        let out: Vec<_> = t.stage.roles().filter(|(id, _, _, _, r)| id.is_some() && !main.contains(r.center()) && (r.x < -1.0 || r.right() > 761.0)).map(|each| (each.2.to_owned(), each.4)).collect();
        assert!(out.is_empty() && main.right() <= 761.0 && main.h > 200.0, "{mac} {out:?}");
        assert_eq!(t.picked(), [file]);
    }
}
