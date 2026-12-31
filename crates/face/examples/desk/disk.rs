//! Dysk na niby dla okna „Pliki”: prawdziwe drzewo w pamięci. Kopiowanie, usuwanie i cofanie naprawdę je zmienia, więc próby patrzą na
//! skutek, a nie tylko na prośby. Wszystkie nazwy są zmyślone. Dołączają go przykład i testy, a każde z nich podaje `super::files`.
#![allow(dead_code)]

use super::files::{self, *};
use canvas::{
    geom::{Point, Rect},
    gfx::Picture,
    node::Role,
    stage::{Button, Cx, Drop, Effect, Key, Mods, Pointer, Stage},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

pub const HOME: &str = r"C:\Users\Someone";
/// Czwartek, 17 grudnia 2026, 12:00 w Warszawie.
pub const NOON: i64 = 1_797_505_200_000;
const DAY: i64 = 86_400_000;
pub const MB: u64 = 1 << 20;
pub const GB: u64 = 1 << 30;
const TB: f64 = (1u64 << 40) as f64;

pub fn at(names: &str) -> String {
    format!(r"{HOME}\{names}")
}

#[derive(Clone, Default)]
pub struct Thing {
    pub name: String,
    pub label: Option<String>,
    /// Krótka nazwa z dawnych czasów, taka jak `ZDJCIA~1`.
    pub short: Option<String>,
    pub inside: Option<Vec<Thing>>,
    pub size: u64,
    pub changed: i64,
    pub pic: usize,
    pub text: Option<String>,
    pub link: bool,
    pub hidden: bool,
    pub closed: bool,
    pub dimensions: Option<(u32, u32)>,
    pub duration: Option<f64>,
    pub kind: DriveKind,
    pub portable: bool,
    pub silent: bool,
    pub free: Option<u64>,
    pub total: Option<u64>,
}

struct Binned {
    id: String,
    was: String,
    thing: Thing,
}

enum Answer {
    Started(Start),
    Places(u32, Places),
    Listed(u32, String, Result<Listing, String>),
    Facts(String, Option<Info>),
    Text(u32, Option<Text>),
    Picture(String, Option<Picture>),
    Found(Found),
    Act(u32, Change),
    Changed(u32, Result<Done, String>),
    Erase(u32, Vec<String>),
    Emptied(u32),
    Copied(u32),
    Clipboard(u32, Option<Clip>),
    Ran(u32, Result<Option<String>, String>),
    Pinned(u32),
    IsPinned(String, bool),
}

type Paint = Box<dyn Fn(Image, &str, usize) -> Picture>;
/// Cofnięcie zmiany: zwraca ścieżki tego, co wróciło.
type Undo = Box<dyn FnOnce(&mut Disk) -> Vec<String>>;

pub struct Disk {
    root: Thing,
    bin: Vec<Binned>,
    undo: Vec<Undo>,
    count: i64,
    hunt: u32,
    pub start: Start,
    pub clip: Option<Clip>,
    pub pins: HashSet<String>,
    pub dragging: bool,
    /// Pliki, które ktoś przeciąga z innego programu.
    pub outside: Vec<String>,
    /// Ile milisekund spóźnia się odpowiedź o tym folderze.
    pub slowly: HashMap<String, f64>,
    pub acting: f64,
    /// Ile plików zdąży zrobić następna zmiana, zanim się przerwie.
    pub partly: Option<usize>,
    pub keeps: usize,
    /// Na pytanie Windows o opróżnienie pada „nie”.
    pub refused: bool,
    pub counting: f64,
    pub find_wait: f64,
    pub quiet: bool,
    /// Ile obrazków zamówiono, ile czeka i ile czekało najwięcej naraz.
    pub images: (usize, usize, usize),
    pub sent: Vec<Act>,
    answers: Vec<(f64, Answer)>,
    paint: Paint,
}

pub fn file(name: &str, size: u64, ago: f64) -> Thing {
    Thing { name: name.into(), size, changed: NOON - (ago * DAY as f64) as i64, ..Thing::default() }
}
fn folder(name: &str, inside: Vec<Thing>) -> Thing {
    Thing { inside: Some(inside), ..file(name, 0, 20.0) }
}
fn many(n: usize, name: impl Fn(usize) -> String) -> Vec<Thing> {
    (0..n).map(|i| Thing { pic: i % 6, ..file(&name(i + 1), 1000 + i as u64, 30.0 + i as f64 / 50.0) }).collect()
}
fn ending(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, end)| end.to_lowercase())
}
fn kind(name: &str) -> &'static str {
    match ending(name).as_str() {
        "jpg" => "Zdjęcie JPG",
        "png" => "Obraz PNG",
        "pdf" => "Dokument PDF",
        "xlsx" => "Arkusz",
        "docx" => "Dokument tekstowy",
        "zip" => "Archiwum ZIP",
        "mp4" => "Film MP4",
        "mp3" => "Nagranie MP3",
        "js" => "Plik JavaScript",
        "txt" => "Tekst",
        "lnk" => "Skrót",
        "exe" => "Program",
        _ => "Plik",
    }
}
fn parts(path: &str) -> Vec<&str> {
    path.trim_end_matches('\\').split('\\').collect()
}
fn up(path: &str) -> String {
    path.trim_end_matches('\\').rsplit_once('\\').map_or(path, |(up, _)| up).to_owned()
}
fn dir(path: &str) -> String {
    if path.ends_with(':') { format!("{path}\\") } else { path.to_owned() }
}
pub fn join(at: &str, name: &str) -> String {
    format!(r"{}\{name}", at.trim_end_matches('\\'))
}

fn tree(drives: bool) -> Thing {
    let mut count = 0;
    let mut f = |name: &str, size: f64, ago: f64| {
        count += 1;
        let mut thing = file(name, size as u64, ago);
        thing.changed -= 60_000 * count;
        thing.pic = count as usize % 6;
        thing
    };
    let mb = MB as f64;
    let words = |thing: Thing, text: &str| Thing { text: Some(text.into()), ..thing };
    let pic = |thing: Thing, pic: usize| Thing { pic, ..thing };
    let big = |thing: Thing| Thing { dimensions: Some((4032, 3024)), ..thing };
    let long = |thing: Thing, seconds: f64| Thing { duration: Some(seconds), ..thing };
    let home = folder("Someone", vec![
        folder("Pulpit", vec![words(f("notatki.txt", 900.0, 3.0), "mleko\nchleb\n"), Thing { link: true, ..f("Edytor.lnk", 1200.0, 40.0) }]),
        folder("Dokumenty", vec![
            folder("Umowy", vec![f("najem.docx", 21000.0, 9.0)]), words(f("plan.txt", 640.0, 2.0), "// plan\n1. Pakowanie\n2. Droga\n"),
            words(f("skrypt.js", 420.0, 5.0), "// powitanie\nconst name = \"Ada\";\nfunction hello(n) {\n  return `Cześć ${n}`; // 42\n}\n"),
        ]),
        folder("Pobrane", vec![
            Thing { short: Some("ZDJCIA~1".into()), ..folder("Zdjęcia z gór", many(28, |i| format!("góry {i}.jpg"))) }, folder("Faktury", many(24, |i| format!("faktura {i}.pdf"))), folder("Projekt domu", many(9, |i| format!("rzut {i}.pdf"))),
            big(pic(f("poranek.jpg", 4.2 * mb, 0.0), 0)), f("umowa najmu.pdf", 318.0 * 1024.0, 0.0), pic(f("zachód słońca.jpg", 3.8 * mb, 0.0), 1), f("budżet 2027.xlsx", 46.0 * 1024.0, 0.0),
            pic(f("nocny szlak.jpg", 5.1 * mb, 2.0), 3), long(pic(f("dolina.mp4", 88.0 * mb, 2.0), 2), 42.0), f("czcionki.zip", 12.0 * mb, 2.0), f("lista zakupów.docx", 21.0 * 1024.0, 2.0),
            f("stary bilet.pdf", 90.0 * 1024.0, 12.0), f("raport 10.pdf", 70.0 * 1024.0, 50.0), f("raport 9.pdf", 70.0 * 1024.0, 51.0), f("raport 2.pdf", 70.0 * 1024.0, 80.0), Thing { hidden: true, ..f(".ukryty.txt", 12.0, 70.0) },
        ]),
        folder("Obrazy", vec![
            folder("Aparat", many(12, |i| format!("ujęcie {i}.jpg"))), folder("Ekran", vec![]), folder("Rodzina", many(4, |i| format!("album {i}.jpg"))),
            folder("Wakacje 2026", vec![
                folder("Film z drona", vec![long(f("lot.mp4", 300.0 * mb, 60.0), 312.0)]), pic(f("kolacja.jpg", 3.0 * mb, 60.0), 1), pic(f("las.jpg", 3.0 * mb, 60.0), 2), f("bilety.pdf", 90000.0, 60.0),
                pic(f("miasteczko.jpg", 3.0 * mb, 60.0), 5), pic(f("przełęcz.jpg", 3.0 * mb, 60.0), 0), big(pic(f("zatoka.jpg", 6.3 * mb, 123.0), 4)), pic(f("zmierzch.jpg", 3.0 * mb, 60.0), 3),
            ]),
            folder("Zapisane", vec![]), pic(f("tapeta.png", 2.0 * mb, 90.0), 5), pic(f("okładka.jpg", mb, 90.0), 3),
        ]),
        folder("Muzyka", vec![long(f("nocny kurs.mp3", 7.0 * mb, 30.0), 214.0)]), folder("Wideo", vec![]), folder("Archiwum", many(5000, |i| format!("skan {i}.jpg"))),
        Thing { closed: true, ..folder("Zastrzeżone", vec![]) }, folder("Puste", vec![]),
    ]);
    let drive = |name: &str, label: &str, free: u64, total: u64, inside: Vec<Thing>| Thing { label: Some(label.into()), free: Some(free), total: Some(total), ..folder(name, inside) };
    let mut all = vec![
        drive("C:", "Windows", 259 * GB, 930 * GB, vec![folder("Users", vec![home])]),
        drive("D:", "Gry", (1.1 * TB) as u64, (2.0 * TB) as u64, vec![folder("Zapisy", many(3, |i| format!("zapis {i}.zip"))), f("instalator.exe", 60.0 * mb, 9.0)]),
    ];
    // Prawie pełny na kablu, pendrive, pusty napęd płyt i jeden w sieci, który milczy.
    if drives {
        all.push(Thing { portable: true, ..drive("E:", "Kopia zapasowa", 38 * GB, 931 * GB, vec![folder("Kopie", vec![])]) });
        all.push(Thing { kind: DriveKind::Removable, ..drive("F:", "Pendrive", (21.4 * GB as f64) as u64, (57.6 * GB as f64) as u64, vec![f("prezentacja.pdf", 4.0 * mb, 9.0)]) });
        all.push(Thing { kind: DriveKind::Disc, ..folder("G:", vec![]) });
        all.push(Thing { kind: DriveKind::Network, silent: true, ..folder("Z:", vec![folder("Wspólne", vec![])]) });
    }
    folder("", all)
}

impl Disk {
    pub fn new(start: Start, drives: bool, paint: Paint) -> Self {
        Disk {
            root: tree(drives), bin: Vec::new(), undo: Vec::new(), count: 0, hunt: 0, start, clip: None, pins: HashSet::new(), dragging: false, outside: vec![r"D:\instalator.exe".into()], slowly: HashMap::new(), acting: 0.0, partly: None, keeps: 0, refused: false, counting: 0.0,
            find_wait: 25.0, quiet: false, images: (0, 0, 0), sent: Vec::new(), answers: Vec::new(), paint,
        }
    }

    /* ---- drzewo ---- */

    pub fn find(&mut self, path: &str) -> Option<&mut Thing> {
        parts(path).into_iter().try_fold(&mut self.root, |at, name| {
            let same = |own: &str| own.to_lowercase() == name.to_lowercase();
            at.inside.as_mut()?.iter_mut().find(|thing| same(&thing.name) || thing.short.as_deref().is_some_and(same))
        })
    }
    pub fn names(&mut self, path: &str) -> Vec<String> {
        self.find(path).and_then(|thing| thing.inside.as_ref()).map(|all| all.iter().map(|thing| thing.name.clone()).collect()).unwrap_or_default()
    }
    pub fn has(&mut self, path: &str) -> bool {
        self.find(path).is_some()
    }
    pub fn take(&mut self, path: &str) -> Option<Thing> {
        let name = parts(path).last()?.to_lowercase();
        let all = self.find(&up(path))?.inside.as_mut()?;
        let at = all.iter().position(|thing| thing.name.to_lowercase() == name)?;
        Some(all.remove(at))
    }
    /// Zajęta nazwa dostaje numer, tak jak w Windows.
    pub fn add(&mut self, mut thing: Thing, to: &str) -> String {
        let all = self.find(to).and_then(|thing| thing.inside.as_mut()).expect("folder, do którego coś trafia");
        let taken = |name: &str| all.iter().any(|each| each.name.to_lowercase() == name.to_lowercase());
        let (stem, end) = thing.name.rfind('.').filter(|at| *at > 0).map_or((thing.name.clone(), String::new()), |at| (thing.name[..at].to_owned(), thing.name[at..].to_owned()));
        let name = std::iter::once(thing.name.clone()).chain((2..).map(|i| format!("{stem} ({i}){end}"))).find(|name| !taken(name)).unwrap_or_default();
        thing.name.clone_from(&name);
        all.push(thing);
        join(to, &name)
    }
    pub fn bin(&self) -> Vec<&str> {
        self.bin.iter().map(|each| each.thing.name.as_str()).collect()
    }
    pub fn plug(&mut self, name: &str, drive: Thing) {
        self.root.inside.get_or_insert_default().push(Thing { name: name.into(), inside: Some(Vec::new()), ..drive });
    }
    pub fn unplug(&mut self, name: &str) -> Option<Thing> {
        let all = self.root.inside.as_mut()?;
        let at = all.iter().position(|thing| thing.name == name)?;
        Some(all.remove(at))
    }
    /// Dysk tak, jak opisuje go teraz program.
    pub fn told(&mut self, name: &str) -> Drive {
        Self::drive(self.find(name).expect("dysk"))
    }
    /// Wprost do Kosza, z pominięciem okna.
    pub fn throw(&mut self, paths: &[String]) {
        for path in paths {
            let thing = self.take(path).expect("plik do kosza");
            self.count += 1;
            self.bin.push(Binned { id: format!("R{}", self.count), was: path.clone(), thing });
        }
    }

    fn entry(thing: &Thing, path: &str, place: Option<String>) -> Entry {
        let folder = thing.inside.is_some();
        let own = if thing.link { thing.name.trim_end_matches(".lnk").to_owned() } else { thing.name.clone() };
        let name = thing.label.clone().unwrap_or(if path.len() == 2 { format!("Dysk {path}") } else { own });
        Entry { name, path: dir(path), folder, size: (!folder).then_some(thing.size), changed: Some(thing.changed), kind: if folder { "Folder plików" } else { kind(&thing.name) }.into(), hidden: thing.hidden, link: thing.link, place, ..Entry::default() }
    }
    fn drive(thing: &Thing) -> Drive {
        Drive { name: thing.label.clone().unwrap_or(format!("Dysk {}", thing.name)), path: format!("{}\\", thing.name), kind: thing.kind, portable: thing.portable, free: thing.free, total: thing.total, asked: thing.silent }
    }
    fn drives(&self) -> &[Thing] {
        self.root.inside.as_deref().unwrap_or_default()
    }
    pub fn places(&self) -> Places {
        let all = [("recent", "Ostatnie"), ("desktop", "Pulpit"), ("documents", "Dokumenty"), ("downloads", "Pobrane"), ("pictures", "Obrazy"), ("music", "Muzyka"), ("videos", "Wideo")];
        let favorites = all.into_iter().map(|(id, name)| Place { id: id.into(), name: name.into(), path: if id == "recent" { "recent:".into() } else { at(name) } }).collect();
        Places { favorites, drives: self.drives().iter().map(Self::drive).collect(), binned: (!self.quiet).then_some(self.bin.len() as u64) }
    }
    fn list(&mut self, path: &str) -> Result<Listing, String> {
        let special = |name: &str, up: Option<&str>, entries: Vec<Entry>| Listing { path: path.into(), name: name.into(), crumbs: vec![Crumb { name: name.into(), path: path.into() }], up: up.map(str::to_owned), entries: entries.into_iter().map(Rc::new).collect(), ..Listing::default() };
        match path {
            "bin:" => return Ok(special("Kosz", Some("computer:"), self.bin.iter().map(|each| Self::entry(&each.thing, &format!(r"C:\$Recycle.Bin\{}.{}", each.id, ending(&each.thing.name)), Some(up(&each.was)))).collect())),
            "computer:" => return Ok(special("Ten komputer", None, self.drives().iter().map(|thing| Self::entry(thing, &thing.name, None)).collect())),
            "recent:" => {
                let from = at("Pobrane");
                let all = self.find(&from).and_then(|thing| thing.inside.clone()).unwrap_or_default();
                let new = all.iter().filter(|thing| thing.inside.is_none() && thing.changed > NOON - 3 * DAY).map(|thing| Self::entry(thing, &join(&from, &thing.name), Some(from.clone()))).collect();
                return Ok(special("Ostatnie", Some("computer:"), new));
            }
            _ => {}
        }
        let gone = || "Tego folderu już nie ma.".to_owned();
        let Thing { inside: Some(inside), closed, .. } = self.find(path).ok_or_else(gone)?.clone() else { return Err(gone()) };
        if closed {
            return Err("Nie masz dostępu do tego folderu.".into());
        }
        // Długie nazwy, także gdy ktoś pyta krótkimi.
        let mut crumbs: Vec<Crumb> = Vec::new();
        for name in parts(path) {
            let way = crumbs.last().map_or(name.to_owned(), |last| join(&last.path, name));
            let thing = self.find(&way).ok_or_else(gone)?.clone();
            let own = crumbs.last().map_or(thing.name.clone(), |last| join(&last.path, &thing.name));
            crumbs.push(Crumb { name: thing.label.unwrap_or(thing.name), path: dir(&own) });
        }
        let last = crumbs[crumbs.len() - 1].clone();
        let entries = inside.iter().map(|thing| Rc::new(Self::entry(thing, &join(&last.path, &thing.name), None))).collect();
        let above = if crumbs.len() > 1 { crumbs[crumbs.len() - 2].path.clone() } else { "computer:".into() };
        let (free, total) = self.find(parts(path)[0]).map(|drive| (drive.free, drive.total)).unwrap_or_default();
        Ok(Listing { path: last.path, name: last.name, crumbs, up: Some(above), entries, free, total, writable: true })
    }
    fn thing(&mut self, path: &str) -> Option<Thing> {
        self.bin.iter().find(|each| path.contains(&format!("\\{}.", each.id))).map(|each| each.thing.clone()).or_else(|| self.find(path).cloned())
    }
    fn info(&mut self, path: &str) -> Option<Info> {
        let thing = self.thing(path)?;
        let entry = Self::entry(&thing, path, None);
        Some(Info {
            name: entry.name, path: path.into(), kind: entry.kind, size: entry.size, created: Some(thing.changed - if thing.pic == 4 && thing.name.ends_with(".jpg") { 2 * DAY } else { 0 }), changed: entry.changed, dimensions: thing.dimensions, duration: thing.duration,
            items: thing.inside.as_ref().map(|all| all.len() as u32), target: thing.link.then(|| r"C:\Programy\Edytor\edytor.exe".into()),
        })
    }

    /* ---- zmiany ---- */

    fn restore(&mut self, ids: &[String]) -> Vec<String> {
        ids.iter().filter_map(|id| {
            let at = self.bin.iter().position(|each| each.id == *id)?;
            let Binned { was, thing, .. } = self.bin.remove(at);
            Some(self.add(thing, &up(&was)))
        }).collect()
    }
    fn ids(&self, paths: &[String]) -> Vec<String> {
        paths.iter().filter_map(|path| self.bin.iter().find(|each| path.contains(&format!("\\{}.", each.id))).map(|each| each.id.clone())).collect()
    }
    fn change(&mut self, change: Change) -> Result<Done, String> {
        let some = self.partly.take();
        let touched = match &change {
            Change::Copy { paths, .. } | Change::Move { paths, .. } | Change::Delete { paths } => paths.as_slice(),
            Change::Rename { path, .. } => std::slice::from_ref(path),
            _ => &[],
        };
        if let Some(dotted) = touched.iter().find(|path| path.ends_with(['.', ' '])) {
            return Err(format!("Nazwa „{}” kończy się kropką albo spacją. Windows gubi taką końcówkę i mógłby ruszyć inny plik, więc nic nie zostało zmienione.", parts(dotted).last().unwrap_or(&"")));
        }
        let cut = |paths: Vec<String>| match some {
            Some(some) => paths.into_iter().take(some).collect::<Vec<_>>(),
            None => paths,
        };
        let done = |made: Vec<String>, undo: String| Ok(Done { made, undo: Some(undo), stopped: some.is_some() });
        match change {
            Change::Copy { paths, to } => {
                let mut made = Vec::new();
                for path in cut(paths) {
                    let thing = self.find(&path).ok_or("Tego pliku już nie ma.")?.clone();
                    if let Some(free) = self.find(parts(&to)[0]).and_then(|drive| drive.free.as_mut()) {
                        *free -= thing.size;
                    }
                    made.push(self.add(thing, &to));
                }
                let copies = made.clone();
                self.undo.push(Box::new(move |disk| {
                    copies.iter().for_each(|path| drop(disk.take(path)));
                    Vec::new()
                }));
                let many = made.len();
                done(made, format!("Skopiowano: {many}"))
            }
            Change::Move { paths, to } => {
                let paths = cut(paths);
                let mut made = Vec::new();
                for path in &paths {
                    let thing = self.take(path).ok_or("Tego pliku już nie ma.")?;
                    made.push(self.add(thing, &to));
                }
                let moved = made.clone();
                self.undo.push(Box::new(move |disk| moved.iter().zip(&paths).filter_map(|(now, was)| disk.take(now).map(|thing| disk.add(thing, &up(was)))).collect()));
                let many = made.len();
                done(made, format!("Przeniesiono: {many}"))
            }
            Change::Delete { paths } => {
                let paths = cut(paths);
                let from = self.bin.len();
                self.throw(&paths);
                let ids: Vec<String> = self.bin[from..].iter().map(|each| each.id.clone()).collect();
                let many = ids.len();
                self.undo.push(Box::new(move |disk| disk.restore(&ids)));
                done(Vec::new(), format!("Przeniesiono do Kosza: {many}"))
            }
            Change::Rename { path, name } => {
                if name.ends_with(['.', ' ']) {
                    return Err("Nazwa kończy się kropką albo spacją.".into());
                }
                let to = join(&up(&path), &name);
                if to.to_lowercase() != path.to_lowercase() && self.has(&to) {
                    return Err("Plik o tej nazwie już tu jest.".into());
                }
                let thing = self.find(&path).ok_or("Tego pliku już nie ma.")?;
                thing.name = name;
                let now = to.clone();
                self.undo.push(Box::new(move |disk| {
                    let old = parts(&path).last().unwrap_or(&"").to_string();
                    disk.find(&now).into_iter().for_each(|thing| thing.name.clone_from(&old));
                    vec![path]
                }));
                done(vec![to], "Zmieniono nazwę".into())
            }
            Change::Folder { at, name } => {
                let path = self.add(Thing { changed: NOON, ..folder(name.as_deref().unwrap_or("Nowy folder"), vec![]) }, &at);
                let made = path.clone();
                self.undo.push(Box::new(move |disk| {
                    disk.take(&made);
                    Vec::new()
                }));
                done(vec![path], "Utworzono folder".into())
            }
            Change::Restore { paths } => {
                let ids = self.ids(&cut(paths));
                let made = self.restore(&ids);
                done(made, "Przywrócono".into())
            }
            Change::Undo => {
                let back = self.undo.pop().ok_or("Nie ma czego cofnąć.")?;
                let made = back(self);
                Ok(if some.is_some() { Done { stopped: true, ..Done::default() } } else { Done { made, ..Done::default() } })
            }
        }
    }

    /* ---- prośby okna ---- */

    fn later(&mut self, when: f64, answer: Answer) {
        self.answers.push((when, answer));
    }
    fn hear(&mut self, act: Act, now: f64) {
        self.sent.push(act.clone());
        match act {
            Act::Start => {
                let start = Start { places: self.places(), ..self.start.clone() };
                self.later(now, Answer::Started(start));
            }
            Act::Places { turn } => {
                let places = self.places();
                self.later(now + self.counting, Answer::Places(turn, places));
            }
            Act::List { turn, path } => {
                let list = self.list(&path);
                let wait = self.slowly.get(&path).copied().unwrap_or(0.0);
                self.later(now + wait, Answer::Listed(turn, path, list));
            }
            Act::Info { key, path } => {
                let info = self.info(&path);
                self.later(now, Answer::Facts(key, info));
            }
            Act::Text { turn, path } => {
                let text = self.find(&path).and_then(|thing| thing.text.clone()).map(|text| Text { text, cut: false });
                self.later(now, Answer::Text(turn, text));
            }
            Act::Image { key, path, kind, .. } => {
                (self.images.0, self.images.1) = (self.images.0 + 1, self.images.1 + 1);
                self.images.2 = self.images.2.max(self.images.1);
                let thing = self.thing(&path);
                let picture = thing.and_then(|thing| {
                    let end = ending(&thing.name);
                    (kind == Image::Icon || ["jpg", "png", "mp4"].contains(&end.as_str())).then(|| (self.paint)(kind, &end, thing.pic))
                });
                self.later(now + 12.0, Answer::Picture(key, picture));
            }
            Act::Find { turn, path, query, hidden } => {
                self.hunt = turn;
                if !query.is_empty() {
                    self.seek(turn, &path, &query, hidden, now);
                }
            }
            Act::Change { turn, change } => self.later(now + self.acting, Answer::Act(turn, change)),
            Act::Erase { turn, paths } => self.later(now + self.acting, Answer::Erase(turn, paths)),
            Act::Empty { turn } => self.later(now, Answer::Emptied(turn)),
            Act::Copy { turn, paths, cut } => {
                self.clip = Some(Clip { paths, cut });
                self.later(now, Answer::Copied(turn));
            }
            Act::Clipboard { turn } => self.later(now, Answer::Clipboard(turn, self.clip.clone())),
            Act::Drag(_) => self.dragging = true,
            Act::Run { turn, path } => {
                let to = self.find(&path).is_some_and(|thing| thing.inside.is_some()).then(|| path.clone());
                self.later(now, Answer::Ran(turn, Ok(to)));
            }
            Act::Pin { turn, path, .. } => {
                if !self.pins.remove(&path) {
                    self.pins.insert(path);
                }
                self.later(now, Answer::Pinned(turn));
            }
            Act::Pinned { path } => {
                let yes = self.pins.contains(&path);
                self.later(now, Answer::IsPinned(path, yes));
            }
            Act::Options(_) | Act::Watch(_) | Act::With(_) | Act::Share(_) | Act::Properties(_) | Act::Reveal(_) => {}
        }
    }
    fn seek(&mut self, turn: u32, path: &str, query: &str, hidden: bool, now: f64) {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
        let from: Vec<(Thing, String)> = if path == "computer:" { self.drives().iter().map(|thing| (thing.clone(), dir(&thing.name))).collect() } else { self.find(path).map(|thing| (thing.clone(), path.to_owned())).into_iter().collect() };
        let mut queue = std::collections::VecDeque::from(from);
        let mut hits = Vec::new();
        while let Some((thing, place)) = queue.pop_front() {
            for each in thing.inside.iter().flatten() {
                let own = join(&place, &each.name);
                if words.iter().all(|word| each.name.to_lowercase().contains(word)) && (hidden || !each.hidden) {
                    hits.push(Rc::new(Self::entry(each, &own, Some(dir(&place)))));
                }
                if each.inside.is_some() && !each.closed {
                    queue.push_back((each.clone(), own));
                }
            }
        }
        let all = hits.len() <= 1000;
        hits.truncate(1000);
        let mut parts: Vec<Vec<Rc<Entry>>> = hits.chunks(40).map(<[_]>::to_vec).collect();
        if parts.is_empty() {
            parts.push(Vec::new());
        }
        let last = parts.len();
        for (i, entries) in parts.into_iter().enumerate() {
            self.later(now + self.find_wait * (i + 1) as f64, Answer::Found(Found { turn, entries, done: i + 1 == last, all }));
        }
    }
    fn answer(&mut self, answer: Answer, now: f64, view: &mut files::Window, cx: &mut Cx) {
        match answer {
            Answer::Started(start) => view.started(Ok(start), cx),
            Answer::Places(turn, places) => view.places(turn, Some(places), cx),
            Answer::Listed(turn, path, list) => view.listed(turn, &path, list, cx),
            Answer::Facts(key, info) => view.facts(&key, info, cx),
            Answer::Text(turn, text) => view.text(turn, text, cx),
            Answer::Picture(key, picture) => {
                self.images.1 -= 1;
                view.picture(&key, picture, cx);
            }
            // Nowe szukanie kończy poprzednie.
            Answer::Found(found) if found.turn == self.hunt => view.found(found, cx),
            Answer::Found(_) => {}
            Answer::Act(turn, change) => {
                let done = self.change(change);
                self.later(now, Answer::Changed(turn, done));
            }
            Answer::Changed(turn, done) => view.changed(turn, done, cx),
            Answer::Erase(turn, paths) => {
                let ids = self.ids(&paths);
                if ids.is_empty() {
                    return view.erased(turn, Err("Tego już nie ma w Koszu.".into()), cx);
                }
                let gone = &ids[..ids.len() - self.keeps.min(ids.len())];
                self.bin.retain(|each| !gone.contains(&each.id));
                view.erased(turn, Ok(Erased { gone: gone.len(), stopped: gone.len() < ids.len() }), cx);
            }
            Answer::Emptied(turn) => {
                if !self.refused {
                    let size: u64 = self.bin.drain(..).map(|each| each.thing.size).sum();
                    self.find("C:").and_then(|drive| drive.free.as_mut()).into_iter().for_each(|free| *free += size);
                }
                view.emptied(turn, Ok(()), cx);
            }
            Answer::Copied(turn) => view.copied(turn, Ok(()), cx),
            Answer::Clipboard(turn, clip) => view.clipboard(turn, clip, cx),
            Answer::Ran(turn, to) => view.ran(turn, to, cx),
            Answer::Pinned(turn) => view.pinned(turn, Ok(()), cx),
            Answer::IsPinned(path, yes) => view.is_pinned(&path, yes, cx),
        }
    }
}

/* ---- okno z tym dyskiem ---- */

pub struct Page {
    pub stage: Stage<files::Window>,
    pub disk: Disk,
    pub now: f64,
    asked: Rc<RefCell<Vec<Act>>>,
    pub frames: usize,
    pub mods: Mods,
}

pub const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
pub const SHIFT: Mods = Mods { ctrl: false, shift: true, alt: false };
pub const ALT: Mods = Mods { ctrl: false, shift: false, alt: true };
pub const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

impl Page {
    pub fn new(disk: Disk, stage: impl FnOnce(files::Window) -> Stage<files::Window>) -> Self {
        let asked: Rc<RefCell<Vec<Act>>> = Rc::default();
        let tell = asked.clone();
        let window = files::Window::new(Rc::new(move |act| tell.borrow_mut().push(act))).clock(|| NOON, |_| 60);
        let mut page = Page { stage: stage(window), disk, now: 1000.0, asked, frames: 0, mods: NONE };
        page.stage.focus(true, page.now);
        page.nap(700.0);
        page
    }
    /// Prośby idą do dysku, a gotowe odpowiedzi do okna.
    fn post(&mut self) {
        loop {
            let asked: Vec<Act> = self.asked.borrow_mut().drain(..).collect();
            asked.into_iter().for_each(|act| self.disk.hear(act, self.now));
            let Some(at) = self.disk.answers.iter().position(|(when, _)| *when <= self.now) else { return };
            let (_, answer) = self.disk.answers.remove(at);
            self.stage.cx.now = self.now; // jak `host.with`
            self.disk.answer(answer, self.now, &mut self.stage.view, &mut self.stage.cx);
        }
    }
    /// Mija tyle milisekund; klatka jest tylko wtedy, gdy okno jej chce.
    pub fn nap(&mut self, ms: f64) {
        let end = self.now + ms;
        loop {
            self.post();
            if self.stage.due().is_some_and(|due| due <= self.now) {
                self.stage.frame(self.now);
                self.frames += 1;
                self.post();
            }
            if self.now >= end {
                return;
            }
            self.now = (self.now + 10.0).min(end);
        }
    }
    /// Coś, co mówi program.
    pub fn tell(&mut self, what: impl FnOnce(&mut files::Window, &mut Cx)) {
        self.stage.cx.now = self.now;
        what(&mut self.stage.view, &mut self.stage.cx);
        self.nap(200.0);
    }
    pub fn go(&mut self, path: &str) {
        self.tell(|window, cx| window.go_to(path, None, cx));
        self.nap(200.0);
    }

    fn with(&mut self, mods: Mods) {
        self.stage.cx.mods = mods;
    }
    pub fn hover(&mut self, p: Point) {
        self.stage.pointer(Pointer::Move(p), self.now);
        self.nap(10.0);
    }
    pub fn down(&mut self, p: Point) {
        self.hover(p);
        self.stage.pointer(Pointer::Down(Button::Left, p), self.now);
        self.nap(10.0);
    }
    pub fn up(&mut self, p: Point) {
        self.stage.pointer(Pointer::Up(Button::Left, p), self.now);
        self.nap(60.0);
    }
    pub fn click(&mut self, p: Point) {
        self.press(p, Button::Left, NONE, 1);
    }
    pub fn press(&mut self, p: Point, button: Button, mods: Mods, count: usize) {
        self.with(mods);
        self.hover(p);
        for _ in 0..count {
            self.stage.pointer(Pointer::Down(button, p), self.now);
            self.nap(10.0);
            self.stage.pointer(Pointer::Up(button, p), self.now);
            self.nap(10.0);
        }
        self.with(NONE);
        // Dwa osobne kliknięcia nie mają być dwuklikiem.
        self.nap(if count > 1 { 200.0 } else { 520.0 });
    }
    pub fn wheel(&mut self, p: Point, by: f32, mods: Mods) {
        self.with(mods);
        self.stage.pointer(Pointer::Wheel(by, p), self.now);
        self.with(NONE);
        self.nap(250.0);
    }
    fn strike(&mut self, code: u16, mods: Mods, again: bool) {
        self.with(mods);
        self.stage.cx.again = again;
        self.stage.key(Key::Down(code, mods), self.now);
        let letter = match code {
            0x41..=0x5A => Some(((code as u8) + 32) as char),
            0x20 | 0x30..=0x39 => Some(code as u8 as char),
            _ => None,
        };
        // Windows dosyła znak także wtedy, gdy klawisz już coś zrobił.
        if let Some(letter) = letter.filter(|_| !mods.ctrl && !mods.alt) {
            self.stage.key(Key::Typed(letter.to_string()), self.now);
        }
        self.stage.cx.again = false;
        self.with(NONE);
    }
    pub fn key(&mut self, code: u16, mods: Mods) {
        self.strike(code, mods, false);
        self.nap(120.0);
    }
    /// Trzymany klawisz: pierwsze wciśnięcie i powtórki, które wysyła Windows.
    pub fn hold(&mut self, code: u16, mods: Mods) {
        for i in 0..6 {
            self.strike(code, mods, i > 0);
            self.nap(30.0);
        }
        self.nap(50.0);
    }
    pub fn write(&mut self, words: &str) {
        for letter in words.chars() {
            self.stage.key(Key::Typed(letter.to_string()), self.now);
        }
        self.nap(20.0);
    }
    /// Ciągnie, aż okno poprosi o przeciąganie w Windows. Dalej wskaźnika nie widzi, bo prowadzi go system.
    pub fn pull(&mut self, p: Point) {
        self.down(p);
        for i in 1..=6 {
            self.stage.pointer(Pointer::Move(Point { x: p.x + 5.0 * i as f32, y: p.y + 2.0 * i as f32 }), self.now);
            self.nap(10.0);
        }
        self.stage.pointer(Pointer::Lost, self.now);
        self.nap(20.0);
    }
    fn files(&self) -> Rc<Vec<String>> {
        let own = self.disk.sent.iter().rev().find_map(|act| if let Act::Drag(paths) = act { Some(paths.clone()) } else { None });
        Rc::new(if self.disk.dragging { own.unwrap_or_default() } else { self.disk.outside.clone() })
    }
    pub fn over(&mut self, at: Point, mods: Mods) -> Effect {
        let files = self.files();
        self.carry(&Drop::Over { at, files, mods })
    }
    pub fn carry(&mut self, drop: &Drop) -> Effect {
        let effect = self.stage.carry(drop, self.now);
        self.nap(40.0);
        effect
    }
    pub fn drop(&mut self, at: Point, mods: Mods) -> Effect {
        self.over(at, mods);
        let files = self.files();
        let effect = self.carry(&Drop::Done { at, files, mods });
        self.nap(140.0);
        effect
    }
    /// Windows skończył przeciąganie.
    pub fn release(&mut self) {
        self.disk.dragging = false;
        self.stage.carry(&Drop::Leave, self.now);
        self.tell(|window, cx| window.dragged(None, cx));
    }
    /// Element o tej nazwie: przycisk, miejsce z panelu bocznego.
    pub fn role(&self, name: &str) -> Rect {
        self.stage.roles().find(|each| each.2 == name).map(|each| each.4).unwrap_or_else(|| panic!("nie ma: {name}"))
    }
    /// Pozycje na listach, z pominięciem panelu bocznego: nazwa, czy zaznaczona, miejsce.
    pub fn items(&self) -> Vec<(String, bool, Rect)> {
        self.stage.roles().filter_map(|(id, role, name, _, r)| if let (Some(_), Role::Item(on)) = (id, role) { (r.x >= 190.0 && r.h <= 200.0 && name != "Menu").then(|| (name.to_owned(), on, r)) } else { None }).collect()
    }
    pub fn try_item(&self, name: &str) -> Option<Rect> {
        self.items().into_iter().find(|each| each.0 == name).map(|each| each.2)
    }
    pub fn item(&self, name: &str) -> Rect {
        self.try_item(name).unwrap_or_else(|| panic!("nie ma na liście: {name}"))
    }
}
