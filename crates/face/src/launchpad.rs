//! Launchpad: siatka programów na cały ekran, ze stronami, folderami i szukaniem. Rachunki na
//! kolejności są w `order`, siatka w `grid` i `mesh`, a foldery i przeciąganie w `folder` i `drag`.
//! Napisy leżą wprost na przyciemnionej tapecie, więc w obu motywach są białe.

pub mod art;
mod drag;
mod folder;
pub mod grid;
pub mod mesh;
pub mod order;
#[cfg(test)]
mod tests;

pub use grid::Grid;
pub use order::Slot;

use crate::{
    find::{self, keys, lens, App},
    popup::{Frame, Popup},
    theme, Tell,
};
use canvas::{
    color::{rgb, white, Color},
    curve::{over, Curve, Move, EASE, PLAIN, SPRING},
    field::{Field, Input, Style, Told},
    geom::{pt, rect, Edges, Mat, Point, Size},
    gfx::Picture,
    node::{blank, icon, part, row, stack, text, Drag as Pull, Id, Node, Pack, Ring, Role},
    stage::{Cx, Key as Stroke, View},
    text::{Text, Type},
};
use grid::{arrange, Free, Shape};
use order::{bare, edit, keep, settle, tidy, Entry, Key};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use words::{pick, say};

/// Stan z programu (`launchpad_state`): układ, siatka i miejsce zajęte przez pasek i dok.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub slots: Vec<Slot>,
    pub grid: Grid,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Układ i siatka (`launchpad_state`); odpowiedź przychodzi do `state`.
    State,
    /// Lista programów (`list_apps`); odpowiedź przychodzi do `apps`.
    Apps,
    /// Zapisz układ (`launchpad_save`); odpowiedź przychodzi do `saved`.
    Save(Vec<Slot>),
    /// Zapisz siatkę (`launchpad_grid`); odpowiedź przychodzi do `grid_saved`. Następna prośba czeka na nią.
    Grid(Grid),
    /// Ikona o boku 128 punktów (`big_icon`); odpowiedź przychodzi do `icon`.
    Icon(String),
    /// Otwórz i schowaj okienko (`open_from_popup`); odmowa przychodzi do `refused`.
    Open(String),
    /// Menu pod prawym przyciskiem (`entry_menu`).
    Menu { name: String, target: String },
    /// Schowaj okienko (`close_popup`).
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Search(Input),
    Title(Input),
    /// Klawiatura wraca do pola szukania.
    Focus,
    Name,
    /// Lewy przycisk w tle albo na ikonie; drugie pole mówi, którą jej część trzyma.
    Hand(Option<(Key, usize)>, bool, Pull),
    /// Kliknięcie z czytnika ekranu.
    Press(Key),
    Menu(Key),
    /// Prawy przycisk w pustym miejscu.
    Here,
    Nothing,
    Wheel(f32),
    Roll(f32),
    Bar(Pull),
    Dot(usize),
    Adjust,
    Mesh(mesh::Msg),
}

const MUTED: Color = white(0.74);
const EDGE: Color = white(0.2);
const RAISED: Color = white(0.1);
/// Folder i zaznaczenie.
const PLATE: Color = white(0.2);
const VEIL: Color = Color { r: 12.0 / 255.0, g: 11.0 / 255.0, b: 20.0 / 255.0, a: 0.48 };
/// Bez tapety.
const BARE: Color = rgb(0x23242b);

/// Jasny nalot na ciemniejszym, jako jeden kolor.
fn laid(top: Color, below: Color) -> Color {
    let a = top.a + below.a * (1.0 - top.a);
    let one = |t: f32, b: f32| (t * top.a + b * below.a * (1.0 - top.a)) / a;
    Color { r: one(top.r, below.r), g: one(top.g, below.g), b: one(top.b, below.b), a }
}

/// Drugie kliknięcie dwukliku nie może otworzyć tego, co się właśnie pokazało.
const TWICE: f64 = 400.0;
/// Tak długo widać kłopot.
const WORRY: f64 = 4000.0;
/// Pusta lista programów to za mało, żeby uznać, że ich nie ma: pytamy jeszcze raz.
const AGAIN: f64 = 5000.0;
/// Lista odświeża się najwyżej tak rzadko.
const FRESH: f64 = 60_000.0;
const COME: Move = over(190.0, Curve::Bezier(0.2, 0.8, 0.2, 1.0));
const GO: f32 = 90.0;
const JUMP: Move = over(0.0, Curve::Linear);

const SEARCH: &str = "szukaj w launchpadzie";
const TITLE: &str = "nazwa folderu";
const ADJUST: &str = "dostrój";
const GROUND: &str = "tło";
const PANEL: &str = "panel folderu";
const ADJUSTS: &str = r##"<svg viewBox="0 0 20 20"><path d="M3.5 6.5h13M3.5 13.5h13"/><circle class="high" cx="12.7" cy="6.5" r="2.3" fill="#4a4856"/><circle class="low" cx="7.3" cy="13.5" r="2.3" fill="#4a4856"/></svg>"##;

/// Panel z kontrolkami siatki.
struct Tuner {
    at: Point,
    /// Skąd wyrasta, w ułamkach panelu.
    pivot: (f32, f32),
    since: f64,
    /// Od kiedy znika.
    gone: Option<f64>,
}
const TUNER: Size = Size { w: 432.0, h: 170.0 };

pub struct Launchpad {
    tell: Tell<Act>,
    /// Rama pilnuje tylko tego, czy okienko jest otwarte: to okno na cały ekran, a nie karta.
    frame: Frame,
    since: Option<f64>,
    /// Od kiedy się chowa i ile było wtedy widać.
    leaving: Option<(f64, f32)>,
    shown: f32,

    field: Field,
    title: Field,
    /// Trwa pisanie nazwy folderu.
    naming: bool,

    apps: Vec<App>,
    names: HashMap<String, String>,
    arts: art::Arts,
    /// Kolejność na stronie.
    slots: Vec<Entry>,
    /// Kolejność, którą zna program: także z programami, których teraz nie ma.
    full: Vec<Slot>,
    /// Kolejność w trakcie przeciągania.
    draft: Option<Vec<Entry>>,
    /// Wyniki szukania zamiast kolejności.
    found: Option<Vec<Entry>>,
    folder: Option<Key>,
    page: usize,
    current: Option<Key>,
    /// Pozycja, która ma zostać na ekranie, choćby siatka zmieniała się wiele razy z rzędu.
    anchor: Option<Key>,

    size: Size,
    free: Free,
    shape: Shape,
    inner: folder::Inner,
    /// Kiedy folder się otworzył i ten, który się właśnie zamyka.
    grown: f64,
    shrinks: Option<folder::Shrinks>,
    scroll: folder::Scroll,
    mesh: mesh::Mesh,
    tuner: Option<Tuner>,

    hold: Option<drag::Hold>,
    carry: Option<drag::Carry>,
    flight: Option<drag::Flight>,
    spin: drag::Spin,
    /// Dokąd nie wolno niczego otworzyć.
    ready: f64,
    /// Kiedy puszczono przycisk: kliknięcie z tej samej chwili już obsłużono.
    acted: f64,

    // Jak ma się poruszyć najbliższa klatka: ikony przesuwają się albo przeskakują, a strona przeskakuje.
    slide: bool,
    jump: bool,

    /// Ile razy zmieniono układ, a obok ile ich było, gdy pytano o stan.
    changes: u32,
    mark: u32,
    asked: Option<f64>,
    listed: Option<Vec<App>>,
    told: Option<Vec<Slot>>,
    known: Option<(Vec<App>, Vec<Slot>)>,
    /// Świeża lista, która przyszła w trakcie przeciągania albo przy otwartym folderze.
    late: Option<(Vec<App>, Vec<Slot>)>,
    retry: Option<f64>,
    worry: Option<(String, f64)>,
}

fn id_of(key: &Key) -> Id {
    match key {
        Key::App(target) => ("program", target).into(),
        Key::Folder(id) => ("folder", *id as usize).into(),
    }
}
fn part_id(key: &Key, part: usize) -> Id {
    id_of(key).of(part)
}
fn dot(index: usize) -> Id {
    ("kropka", index).into()
}

impl Launchpad {
    pub fn new(tell: Tell<Act>) -> Self {
        Launchpad {
            tell, frame: Frame::default(), since: None, leaving: None, shown: 1.0, field: Field::new().named(SEARCH).most(300), title: Field::new().named(TITLE).most(60), naming: false, apps: Vec::new(), names: HashMap::new(), arts: Default::default(),
            slots: Vec::new(), full: Vec::new(), draft: None, found: None, folder: None, page: 0, current: None, anchor: None, size: Size::default(), free: Free::default(), shape: Shape::default(), inner: Default::default(), grown: 0.0,
            shrinks: None, scroll: Default::default(), mesh: Default::default(), tuner: None, hold: None, carry: None, flight: None, spin: Default::default(), ready: 0.0, acted: f64::NEG_INFINITY, slide: false, jump: false, changes: 0,
            mark: 0, asked: None, listed: None, told: None, known: None, late: None, retry: None, worry: None,
        }
    }

    /* ---- odpowiedzi programu ---- */

    /// `launchpad_state`.
    pub fn state(&mut self, state: Result<State, String>, cx: &mut Cx) {
        cx.redraw();
        let Ok(state) = state else { return self.lost(cx) };
        self.fit(cx);
        if self.mesh.state(state.grid) {
            self.regrid(cx);
        }
        let free = Free { top: state.top, bottom: state.bottom, left: state.left, right: state.right };
        if free != self.free {
            self.free = free;
            self.resize(cx);
        }
        self.told = Some(state.slots);
        self.arrived(cx);
    }
    /// `list_apps`.
    pub fn apps(&mut self, apps: Result<Vec<App>, String>, cx: &mut Cx) {
        cx.redraw();
        let Ok(mut apps) = apps else {
            self.asked = None;
            return self.lost(cx);
        };
        self.fit(cx);
        apps.sort_by_cached_key(|app| find::order(&app.name));
        self.listed = Some(apps);
        self.arrived(cx);
    }
    /// Ile programów już zna.
    pub fn programs(&self) -> usize {
        self.apps.len()
    }
    /// Zdarzenie `launchpad-grid`: siatkę zmieniono gdzie indziej.
    pub fn grid(&mut self, grid: Grid, cx: &mut Cx) {
        self.fit(cx);
        if self.mesh.told(grid) {
            self.regrid(cx);
        }
        cx.redraw();
    }
    /// Odpowiedź na `Act::Grid` (`launchpad_grid`): siatka, jaką zapisano, albo powód odmowy.
    pub fn grid_saved(&mut self, saved: Result<Grid, String>, cx: &mut Cx) {
        if self.mesh.answered(saved.as_ref().ok().copied(), cx.now) {
            self.regrid(cx);
        }
        if let Err(reason) = saved {
            self.worry(say!("Nie udało się zapisać siatki: {reason}", "The grid could not be saved: {reason}"), cx);
        }
        cx.redraw();
    }
    /// Odpowiedź na `Act::Save` (`launchpad_save`).
    pub fn saved(&mut self, saved: Result<(), String>, cx: &mut Cx) {
        if saved.is_err() {
            self.worry(pick("Nie udało się zapisać układu.", "The layout could not be saved.").into(), cx);
        }
    }
    /// Odpowiedź na `Act::Icon` (`big_icon`).
    pub fn icon(&mut self, target: String, picture: Option<Picture>, cx: &mut Cx) {
        self.arts.put(target, picture, cx.now);
        cx.redraw();
    }
    /// Programu z `Act::Open` nie udało się otworzyć.
    pub fn refused(&mut self, target: &str, reason: &str, cx: &mut Cx) {
        let name = self.name(target);
        self.worry(say!("Nie udało się otworzyć „{name}”: {reason}", "“{name}” could not be opened: {reason}"), cx);
    }

    fn lost(&mut self, cx: &mut Cx) {
        self.worry(pick("Nie udało się wczytać programów.", "The programs could not be loaded.").into(), cx);
    }
    fn worry(&mut self, words: String, cx: &mut Cx) {
        self.worry = Some((words, cx.now + WORRY));
        cx.redraw();
    }

    /// Prosi o układ i o listę programów.
    fn refresh(&mut self, cx: &mut Cx) {
        (self.mark, self.told, self.retry) = (self.changes, None, None);
        self.mesh.ask();
        (self.tell)(Act::State);
        if self.asked.is_none_or(|asked| cx.now - asked > FRESH) {
            self.asked = Some(cx.now);
            self.listed = None;
            (self.tell)(Act::Apps);
        }
    }
    /// Układ przyjmuje się dopiero razem z listą.
    fn arrived(&mut self, cx: &mut Cx) {
        let Some(list) = self.listed.clone() else { return };
        if list.is_empty() {
            self.asked = None;
            if self.told.is_some() {
                self.retry = Some(cx.now + AGAIN);
            }
            return;
        }
        let saved = match self.told.take() {
            Some(slots) if self.mark == self.changes => slots,
            None if self.known.is_none() => return,
            _ => self.full.clone(),
        };
        self.late = Some((list, saved));
        if self.carry.is_none() && self.folder.is_none() {
            self.adopt(cx);
        }
    }
    fn adopt(&mut self, cx: &mut Cx) {
        let Some(told) = self.late.take() else { return };
        // Przerysowanie tego samego zgubiłoby zaznaczenie.
        if self.known.as_ref() == Some(&told) {
            return;
        }
        self.known = Some(told.clone());
        (self.apps, self.full) = told;
        self.names = self.apps.iter().map(|app| (app.target.clone(), app.name.clone())).collect();
        let next = settle(&self.full, self.apps.iter().map(|app| app.target.as_str()));
        if bare(&next) != bare(&self.slots) {
            self.slots = next;
        }
        if self.found.is_some() { self.seek(cx) } else { self.paint(false) }
    }

    fn commit(&mut self, next: &[Entry], cx: &mut Cx) {
        let before = bare(&self.slots);
        self.slots = tidy(next);
        self.paint(true);
        let seen = bare(&self.slots);
        if seen == before {
            return;
        }
        self.changes += 1;
        self.full = keep(&self.full, seen);
        if let Some(late) = &mut self.late {
            late.1 = self.full.clone();
        }
        (self.tell)(Act::Save(self.full.clone()));
        cx.redraw();
    }

    /* ---- co widać ---- */

    fn now(&self) -> &[Entry] {
        self.draft.as_deref().unwrap_or(&self.slots)
    }
    fn listed(&self) -> &[Entry] {
        self.found.as_deref().unwrap_or_else(|| self.now())
    }
    fn unfolded(&self) -> Option<&Entry> {
        let key = self.folder.as_ref()?;
        self.now().iter().find(|one| one.is(key))
    }
    fn contents(&self) -> Vec<Entry> {
        self.unfolded().and_then(Entry::items).unwrap_or_default().iter().cloned().map(Entry::App).collect()
    }
    fn pages(&self) -> usize {
        self.listed().len().div_ceil(self.shape.per.max(1)).max(1)
    }
    fn name(&self, target: &str) -> String {
        self.names.get(target).cloned().unwrap_or_default()
    }
    fn index(&self, key: &Key) -> Option<usize> {
        self.listed().iter().position(|one| one.is(key))
    }

    /* ---- wymiary ---- */

    /// Okno mogło zmienić rozmiar. Schowane ma jeden piksel (src/spare.rs), a ikony mają zostać na miejscach.
    fn fit(&mut self, cx: &mut Cx) {
        if self.size != cx.size && cx.size.w >= 2.0 {
            self.size = cx.size;
            self.resize(cx);
        }
    }
    fn measure(&mut self) {
        self.shape = arrange(self.size, self.free, self.mesh.grid);
    }
    fn resize(&mut self, cx: &mut Cx) {
        self.drop(false, cx);
        self.shut(true, cx);
        self.measure();
        self.paint(false);
        self.jump = true;
    }
    /// Nowa siatka. Kolejność jest jedną listą, więc zmienia się tylko podział na strony.
    fn regrid(&mut self, cx: &mut Cx) {
        if self.size.w < 2.0 {
            return;
        }
        self.drop(false, cx);
        if self.anchor.is_none() {
            let first = self.listed().get(self.page * self.shape.per).map(Entry::key);
            self.anchor = self.current.clone().filter(|_| self.folder.is_none()).or(first);
        }
        self.measure();
        self.measure_inner();
        self.page = self.anchor.as_ref().and_then(|key| self.index(key)).unwrap_or(0) / self.shape.per.max(1);
        self.paint(true);
        cx.redraw();
    }
    /// Najbliższa klatka: `slide`, gdy ikony mają się przesunąć, a nie przeskoczyć.
    fn paint(&mut self, slide: bool) {
        self.slide = slide;
        self.page = self.page.min(self.pages() - 1);
    }

    /* ---- strony i zaznaczenie ---- */

    fn go_to(&mut self, page: usize, jump: bool) {
        self.page = page.min(self.pages() - 1);
        self.jump |= jump;
    }
    /// Przejście na inną stronę przez człowieka: zaznaczenie nie może zostać tam, gdzie go nie widać.
    fn turn(&mut self, by: isize, cx: &mut Cx) {
        let before = self.page;
        self.anchor = None;
        self.go_to(self.page.saturating_add_signed(by), false);
        cx.redraw();
        if self.page == before {
            return;
        }
        let first = self.found.as_ref().and_then(|found| found.get(self.page * self.shape.per)).map(Entry::key);
        self.select(first);
        if self.carry.is_some() {
            self.aim(cx);
        }
    }
    fn select(&mut self, key: Option<Key>) {
        self.anchor = None;
        self.current = key;
        self.reveal();
    }
    /// Strzałki: w bok także na sąsiednią stronę, w dół i w górę po tej samej.
    fn step(&mut self, dx: isize, dy: isize) {
        let inside = self.folder.is_some();
        let list = if inside { self.contents() } else { self.listed().to_vec() };
        let (cols, rows, per) = if inside { (self.inner.cols, usize::MAX, usize::MAX) } else { (self.shape.cols, self.shape.rows, self.shape.per) };
        let Some(from) = self.current.as_ref().and_then(|key| list.iter().position(|one| one.is(key))) else {
            return self.select(list.get(if inside { 0 } else { self.page * per }).map(Entry::key));
        };
        let (last, at) = (list.len() as isize - 1, from % per);
        let mut first = (from - at) as isize; // początek strony
        let mut col = (at % cols) as isize + dx;
        let row = (at / cols) as isize + dy;
        let turned = col < 0 || col == cols as isize;
        if turned {
            // W folderze jest jedna strona, więc zaznaczenie przechodzi do sąsiedniego rzędu.
            first += dx * if inside { cols } else { per } as isize;
            col = if dx > 0 { 0 } else { cols as isize - 1 };
        }
        let line = first + row * cols as isize;
        if row < 0 || (!inside && row == rows as isize) || line < 0 || line > last && (inside || !turned || first > last) {
            return;
        }
        let to = (line + col).min(last) as usize;
        if !inside {
            self.go_to(to / per, false);
        }
        self.select(Some(list[to].key()));
    }

    fn run(&mut self, key: &Key, cx: &mut Cx) {
        self.ready = cx.now + TWICE;
        match key {
            Key::App(target) => (self.tell)(Act::Open(target.clone())),
            Key::Folder(_) => self.unfold(key.clone(), cx),
        }
    }

    /* ---- szukanie i klawisze ---- */

    fn seek(&mut self, cx: &mut Cx) {
        self.drop(false, cx);
        self.shut(true, cx);
        self.tune(None, cx);
        let query = self.field.text().trim();
        self.found = (!query.is_empty()).then(|| find::best(&self.apps, query, usize::MAX, |app| (&app.name, "")).into_iter().map(|app| Entry::App(app.target.clone())).collect());
        self.paint(false);
        self.go_to(0, true);
        let first = self.found.as_ref().and_then(|found| found.first()).map(Entry::key);
        self.select(first);
        cx.redraw();
    }
    fn search(&mut self, input: Input, cx: &mut Cx) {
        // Kliknięcie obok panelu tylko go zamyka, a w polu od razu też pisze.
        if matches!(input, Input::Drag(Pull::Down { .. })) {
            self.tune(None, cx);
        }
        if self.field.take(input, cx) == Told::Changed {
            self.seek(cx);
        }
    }
    fn escape(&mut self, cx: &mut Cx) {
        if self.hold.as_ref().is_some_and(|hold| hold.moved) {
            self.drop(false, cx);
        } else if cx.focused(TITLE) {
            self.name_again();
            self.field.focus(cx);
        } else if self.tuning() {
            self.tune(None, cx);
        } else if let Some(key) = self.folder.clone() {
            self.shut(false, cx);
            self.select(Some(key));
        } else if self.field.is_empty() {
            (self.tell)(Act::Close);
        } else {
            self.field.set("");
            self.seek(cx);
        }
    }

    /// Po czym chodzi Tab. Ikony mają strzałki.
    fn stops(&self) -> Vec<Id> {
        let mut all = vec![SEARCH.into(), ADJUST.into()];
        if self.tuning() {
            all.extend(self.mesh.stops());
        }
        if self.folder.is_some() {
            all.push(TITLE.into());
        } else if self.pages() > 1 {
            all.extend((0..self.pages()).map(dot));
        }
        all
    }
    fn tab(&mut self, back: bool, cx: &mut Cx) {
        let stops = self.stops();
        let here = cx.focus_id().and_then(|id| stops.iter().position(|stop| *stop == id));
        let next = match here {
            // Otwarty panel z kontrolkami: Tab prowadzi do suwaka.
            None if self.tuning() => 2,
            None => 0,
            Some(at) => (at + if back { stops.len() - 1 } else { 1 }) % stops.len(),
        };
        if stops[next] == Id::from(TITLE) {
            self.title.choose_all();
        }
        cx.focus(stops[next]);
    }

    /* ---- wielkość ikon i siatka ---- */

    fn tuning(&self) -> bool {
        self.tuner.as_ref().is_some_and(|tuner| tuner.gone.is_none())
    }
    /// Panel z kontrolkami: pod przyciskiem (`Some(None)`) albo tam, gdzie kliknięto. Siatka pod nim zmienia się od razu.
    fn tune(&mut self, on: Option<Option<Point>>, cx: &mut Cx) {
        let Some(at) = on else {
            if let Some(tuner) = self.tuner.as_mut().filter(|tuner| tuner.gone.is_none()) {
                tuner.gone = Some(cx.now);
                if self.mesh.stops().iter().any(|stop| cx.focused(*stop)) || cx.focus_id().is_none() {
                    self.field.focus(cx);
                }
                cx.redraw();
            }
            return;
        };
        self.drop(false, cx);
        self.shut(false, cx);
        let (free, middle) = (self.free, self.middle());
        let to = at.unwrap_or(pt(middle + 168.0 - TUNER.w / 2.0, free.top + 86.0));
        let fits = |v: f32, low: f32, high: f32| v.min(high).max(low);
        let place = pt(fits(to.x, free.left + 12.0, self.size.w - free.right - TUNER.w - 12.0), fits(to.y, free.top + 12.0, self.size.h - free.bottom - TUNER.h - 12.0));
        let pivot = at.map_or((0.5, 0.0), |at| ((at.x - place.x) / TUNER.w, (at.y - place.y) / TUNER.h));
        self.tuner = Some(Tuner { at: place, pivot, since: cx.now, gone: None });
        cx.blur(); // po kliknięciu suwak nie musi się wyróżniać, a Tab i tak do niego prowadzi
    }
    /// Środek tego, co zostawia dok z boku.
    fn middle(&self) -> f32 {
        (self.size.w + self.free.left - self.free.right) / 2.0
    }

    /* ---- rysowanie ---- */

    /// Ile widać i jak bardzo całość jest powiększona, gdy wchodzi i schodzi.
    fn stands(&mut self, cx: &mut Cx) -> (f32, f32) {
        if self.frame.is_open() {
            self.leaving = None;
        } else if self.since.take().is_some() {
            self.leaving = Some((cx.now, self.shown));
        }
        let grows = |far: f32| if cx.still { 0.0 } else { far };
        let (shown, size, busy) = match (self.since, self.leaving) {
            (Some(since), _) => {
                let t = (cx.now - since) as f32;
                let near = COME.curve.at((t / COME.ms).min(1.0));
                (near, 1.0 + grows(0.09) * (1.0 - near), t < COME.ms)
            }
            (None, Some((since, from))) => {
                let left = ((cx.now - since) as f32 / GO).min(1.0);
                (from * (1.0 - left), 1.0 + grows(0.05) * left, left < 1.0)
            }
            (None, None) => (1.0, 1.0, false),
        };
        if busy {
            cx.soon();
        }
        self.shown = shown;
        (shown, size)
    }

    fn tick(&mut self, cx: &mut Cx) {
        if let Some(grid) = self.mesh.tick(cx) {
            (self.tell)(Act::Grid(grid));
        }
        if let Some(at) = self.retry.filter(|_| self.frame.is_open()) {
            let left = at - cx.now;
            if left <= 0.0 { self.refresh(cx) } else { cx.later(left) }
        }
        if let Some((_, until)) = &self.worry {
            let left = until - cx.now;
            if left <= 0.0 { self.worry = None } else { cx.later(left) }
        }
        self.tick_carry(cx);
        // Klawiatura zostaje w polu szukania, cokolwiek się kliknie.
        if self.frame.is_open() && !(self.tuning() && cx.focus_id().is_none()) && !cx.focus_id().is_some_and(|id| self.stops().contains(&id)) {
            self.field.focus(cx);
        }
    }

    fn picture(&mut self, cx: &mut Cx, target: &str, side: f32, shaded: bool, near: bool) -> Node<Msg> {
        let (tell, name) = (self.tell.clone(), self.name(target));
        self.arts.node(cx, target, &name, side, shaded, near.then_some(&|target| tell(Act::Icon(target))))
    }
    /// Sam obrazek: ikona programu albo pierwsze ikony folderu na płytce.
    fn image(&mut self, cx: &mut Cx, entry: &Entry, near: bool) -> Node<Msg> {
        let side = self.shape.icon;
        let Some(items) = entry.items() else {
            let Entry::App(target) = entry else { unreachable!() };
            return self.picture(cx, target, side, true, near);
        };
        let (mini, step) = (side * 0.24, side * 0.3);
        let kids: Vec<_> = items.iter().take(9).enumerate().map(|(i, target)| self.picture(cx, target, mini, false, near).at(side * 0.08 + (i % 3) as f32 * step, side * 0.08 + (i / 3) as f32 * step)).collect();
        blank().size(side, side).round(side * 0.24).fill(PLATE).kids(kids)
    }

    /// Pozycja o środku ikony w `spot`. Klikalne są ikona i nazwa, a nie całe pole: kliknięcie obok zamyka.
    fn slot(&mut self, cx: &mut Cx, entry: &Entry, spot: Point, width: f32, inside: bool, near: bool) -> Node<Msg> {
        let (key, side) = (entry.key(), self.shape.icon);
        let (own, look) = (id_of(&key), Type { size: self.shape.font(), line: self.shape.font() * 1.3, ..Type::default() });
        let name = match entry {
            Entry::App(target) => self.name(target),
            Entry::Folder { name, .. } => name.clone(),
        };
        let lifted = self.carry.as_ref().is_some_and(|carry| carry.key == key) || self.flight.as_ref().is_some_and(|flight| flight.hides(&key));
        let onto = self.carry.as_ref().is_some_and(|carry| carry.onto.as_ref() == Some(&key));
        let (glyph, words) = (part_id(&key, 0), part_id(&key, 1));
        let (over_it, down) = (cx.hovered(glyph) || cx.hovered(words), cx.pressed(glyph) || cx.pressed(words));
        let pose = if onto { [0.0, 1.0, 0.0, 0.0] } else if down { [0.0, 0.95, 0.0, 0.0] } else if over_it { [-5.0, 1.1, 0.0, 0.0] } else { [0.0, 1.0, 0.0, 0.0] };
        let [dy, size, ..] = cx.pose(own.of("ruch"), pose, over(if down { 100.0 } else { 280.0 }, EASE));
        let plate = cx.on(own.of("cel"), onto, over(200.0, EASE));

        let image = self.image(cx, entry, near).at(0.0, 0.0);
        // Dopóki ikona się rusza, ma własną warstwę: strony nie trzeba wtedy malować od nowa.
        let image = if (dy, size) == (0.0, 1.0) { image } else { image.mat(Mat::scale(size, size).then(&Mat::shift(0.0, dy))).layer().sharp(1.1).id(own.of("obraz")).off() };
        let grip = |part: usize| {
            let key = key.clone();
            move |pull| Msg::Hand(Some((key.clone(), part)), inside, pull)
        };
        let menu = if entry.items().is_some() { Msg::Nothing } else { Msg::Menu(key.clone()) };
        let spoken = match entry.items().map(<[String]>::len) {
            Some(count) => say!("Folder {name}, programy: {count}", "Folder {name}, programs: {count}"),
            None => name.clone(),
        };
        let current = self.current.as_ref() == Some(&key);
        let far = side * 0.11 * plate;
        let glyph = blank().size(side, side).at((width - side) / 2.0, 0.0).id(glyph).drag(grip(0)).context(menu.clone()).click(Msg::Press(key.clone())).role(Role::Item(current), spoken).ring(Ring::Off)
            .kids((plate > 0.0).then(|| blank().size(side + 2.0 * far, side + 2.0 * far).at(-far, -far).round((side + 2.0 * far) * 0.24).fill(PLATE).opacity(plate)))
            .kid(image);
        let whole = cx.width(&Text { words: name.clone(), look, ..Text::default() }).ceil();
        let wide = whole.min(width - 8.0);
        let high = look.height();
        let label = blank().size(wide + 8.0, high).at((width - wide - 8.0) / 2.0, side + 9.0).id(words).drag(grip(1)).context(menu).click(Msg::Press(key.clone())).when(whole > wide, |node| node.tip(name.clone()))
            .kid(art::label(cx, &name, look, wide).at(4.0, 0.0));
        let shade = current.then(|| blank().size(width, side * 1.1 + 16.0 + high).at(0.0, -side * 0.1).round(theme::now().radius * 1.3).fill(PLATE));
        blank().size(width, side + 9.0 + high).at(spot.x - width / 2.0, spot.y - side / 2.0).opacity(if lifted { 0.0 } else { 1.0 }).kids(shade).kids([glyph, label])
    }

    fn grid_node(&mut self, cx: &mut Cx) -> Node<Msg> {
        let (size, shape) = (self.size, self.shape);
        let sways = self.sway();
        let how = if std::mem::take(&mut self.jump) || sways.is_some() { JUMP } else { over(500.0, EASE) };
        let to = -(self.page as f32 * size.w) + sways.unwrap_or(0.0);
        let left = cx.ease("strona", to, how);
        let slide = if self.slide { over(320.0, EASE) } else { JUMP };
        // Tylko to, co widać, i strony obok: setki innych programów nic nie kosztują. Strona, której jeszcze nie widać, czeka do końca
        // ruchu, bo pierwsze ułożenie jej nazw zabrałoby mu klatkę.
        let near = if left == to { self.page.saturating_sub(1)..=self.page + 1 } else { self.page..=self.page };
        let seen = (-left / size.w.max(1.0)).floor().max(0.0) as usize..=(-left / size.w.max(1.0)).ceil().max(0.0) as usize;
        let mut kids = Vec::new();
        for page in *near.start().min(seen.start())..=(*near.end().max(seen.end())).min(self.pages() - 1) {
            let first = page * shape.per;
            let entries: Vec<Entry> = self.listed().iter().skip(first).take(shape.per).cloned().collect();
            let mut slots = Vec::with_capacity(entries.len());
            for (i, entry) in entries.iter().enumerate() {
                let to = shape.center(i);
                let [x, y, ..] = cx.pose(id_of(&entry.key()).of("miejsce"), [to.x + page as f32 * size.w, to.y, 0.0, 0.0], slide);
                slots.push(self.slot(cx, entry, pt(x - page as f32 * size.w, y), shape.slot, false, near.contains(&page)));
            }
            let id = Id::from(("strona", page));
            kids.push(blank().size(size.w, size.h).at(0.0, 0.0).mat(Mat::shift(page as f32 * size.w + left, 0.0)).layer().id(id).kids(slots));
        }
        let shown = cx.ease("siatka", if self.folder.is_some() { 0.15 } else { 1.0 }, over(200.0, PLAIN));
        blank().size(size.w, size.h).at(0.0, 0.0).kids(kids).opacity(shown).layer().id("siatka")
    }

    fn dots(&mut self, cx: &mut Cx) -> Option<Node<Msg>> {
        let count = self.pages();
        let shown = cx.on("kropki", self.folder.is_none(), over(200.0, PLAIN));
        if count < 2 || shown <= 0.0 {
            return None;
        }
        let small = theme::now().small;
        let page = self.page;
        let dots: Vec<_> = (0..count).map(|index| {
            let id = dot(index);
            let (over_it, keys) = (cx.hovered(id), cx.ringed(id));
            let color = if index == page { white(1.0) } else if over_it { white(0.7) } else { white(0.38) };
            let color = cx.tint(id.of("kolor"), color, over(200.0, PLAIN));
            let n = index + 1;
            stack([blank().size(8.0, 8.0).round(4.0).fill(color)]).size(20.0, 28.0).round(small).when(keys, |node| node.fill(PLATE)).id(id).ring(Ring::Off).context(Msg::Nothing).click(Msg::Dot(index))
                .role(Role::Tab(index == page), say!("Strona {n} z {count}", "Page {n} of {count}"))
        }).collect();
        let wide = 20.0 * count as f32;
        Some(row(dots).size(wide, 28.0).at(self.middle() - wide / 2.0, self.size.h - self.free.bottom - 48.0).opacity(shown).when(self.folder.is_some(), Node::off))
    }

    fn note(&self, cx: &Cx) -> Option<Node<Msg>> {
        let wide = self.size.w - self.free.left - self.free.right;
        let line = |words: &str, size: f32, color: Color, top: f32| {
            let look = Type { size, ..Type::default() };
            let w = cx.width(&Text { words: words.into(), look, ..Text::default() }).ceil().min(wide);
            row([blank().size(w, look.height()).kids([art::shadow(cx, words, look, w).at(0.0, 0.0), text(words).typed(look).ink(color).at(0.0, 0.0).w(w)])]).pack(Pack::Center).size(wide, look.height()).at(self.free.left, top)
        };
        if let Some((words, _)) = &self.worry {
            return Some(line(words, 14.0, white(1.0), self.size.h - self.free.bottom - 54.0 - 18.9));
        }
        let words = if self.apps.is_empty() { pick("Wczytuję programy…", "Loading programs…") } else if self.found.as_ref().is_some_and(Vec::is_empty) { pick("Nic nie znaleziono", "Nothing found") } else { return None };
        Some(line(words, 17.0, MUTED, self.size.h * 0.45))
    }

    fn field_node(&mut self, cx: &mut Cx) -> Node<Msg> {
        let lit = cx.hovered("pole szukania") || cx.focused(SEARCH);
        let lit = cx.on("pole świeci", lit, over(200.0, PLAIN));
        let hint = pick("Szukaj", "Search");
        let look = Type { size: 14.0, ..Type::default() };
        let style = Style { look, hint: hint.into(), faint: MUTED, ..Style::default() };
        let input = self.field.node(cx, &style, Msg::Search).flex().ring(Ring::Off).role(Role::Input, pick("Szukaj programów", "Search programs"));
        row([icon(lens(), 17.0).stroke(1.6).ink(MUTED), input]).gap(9.0).pad(Edges::css(0.0, 13.0, 0.0, 13.0)).size(280.0, 36.0).at(self.middle() - 140.0, self.free.top + 40.0).round(theme::now().radius).fill(white(0.14 + 0.05 * lit))
            .id("pole szukania").context(Msg::Nothing).click(Msg::Focus)
    }

    fn adjust(&mut self, cx: &mut Cx) -> Node<Msg> {
        let (open, over_it, keys) = (self.tuning(), cx.hovered(ADJUST), cx.ringed(ADJUST));
        let lit = cx.on("dostrój świeci", open || over_it || keys, over(200.0, PLAIN));
        let apart = 5.4 * cx.on("dostrój ruch", open || over_it, SPRING);
        let name = pick("Wielkość ikon i siatka", "Icon size and grid");
        let sign = icon(ADJUSTS, 19.0).stroke(1.6).ink(if open || over_it || keys { white(1.0) } else { MUTED }).part(part("high").mat(Mat::shift(-apart, 0.0))).part(part("low").mat(Mat::shift(apart, 0.0)));
        stack([sign]).size(36.0, 36.0).at(self.middle() + 150.0, self.free.top + 40.0).round(18.0).fill(white(0.16 * lit)).id(ADJUST).tip(name).role(Role::Button, name).context(Msg::Nothing).click(Msg::Adjust)
    }

    fn tuner(&mut self, cx: &mut Cx) -> Option<Node<Msg>> {
        let tuner = self.tuner.as_ref()?;
        let how = |ms: f32, since: f64| if cx.still { 1.0 } else { EASE.at(((cx.now - since) as f32 / ms).min(1.0)) };
        let near = how(240.0, tuner.since);
        let away = tuner.gone.map_or(0.0, |gone| how(130.0, gone));
        if away >= 1.0 {
            self.tuner = None;
            return None;
        }
        let (at, pivot, size, gone) = (tuner.at, tuner.pivot, (0.92 + 0.08 * near) * (1.0 - 0.04 * away), tuner.gone.is_some());
        if near < 1.0 || gone {
            cx.soon();
        }
        let tint = laid(white(0.09), VEIL.alpha(0.66));
        let inside = self.mesh.node(cx, TUNER.w - 36.0, &self.shape).map(Msg::Mesh).at(18.0, 10.0);
        Some(blank().size(TUNER.w, TUNER.h).at(at.x, at.y).round(theme::now().large).glass(tint, laid(tint, BARE)).shadow(0.0, 24.0, 30.0, canvas::color::black(0.38)).opacity((near * (1.0 - away)).max(0.01)).mat(Mat::scale(size, size)).pivot(pivot.0, pivot.1)
            .layer().id("dostrajanie").drag(|_| Msg::Nothing).context(Msg::Nothing).wheel(|_| Msg::Nothing).when(gone, Node::off).kid(inside))
    }
}

impl View for Launchpad {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        self.fit(cx);
        self.tick(cx);
        let (shown, size) = self.stands(cx);
        let mut kids = vec![self.grid_node(cx)];
        self.slide = false;
        kids.extend(self.dots(cx));
        kids.extend(self.note(cx));
        // Pod otwartym folderem siatka jest tylko tłem.
        kids.extend(self.folder.is_some().then(|| blank().size(self.size.w, self.size.h).at(0.0, 0.0).id("przykrywka").layer()));
        kids.extend(self.folder_node(cx));
        kids.extend([self.field_node(cx).layer(), self.adjust(cx).layer()]);
        kids.extend(self.tuner(cx));
        kids.extend(self.ghost(cx));
        blank().size(self.size.w, self.size.h).glass(VEIL, laid(VEIL, BARE)).ink(white(1.0)).id(GROUND).drag(|pull| Msg::Hand(None, false, pull)).context(Msg::Here).wheel(Msg::Wheel).ring(Ring::Off)
            .opacity(shown.max(0.01)).mat(Mat::scale(size, size)).layer().kids(kids)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Search(input) => self.search(input, cx),
            Msg::Title(input) => self.titled(input, cx),
            Msg::Focus => {
                self.tune(None, cx);
                self.field.focus(cx);
            }
            Msg::Name => self.title.focus(cx),
            Msg::Hand(slot, inside, pull) => self.hand(slot, inside, pull, cx),
            Msg::Press(key) => {
                if self.acted != cx.now {
                    self.run(&key, cx);
                }
            }
            Msg::Menu(key) => {
                self.tune(None, cx);
                if let (Key::App(target), None) = (key, &self.carry) {
                    (self.tell)(Act::Menu { name: self.name(&target), target });
                }
            }
            Msg::Here => {
                if self.carry.is_none() && self.folder.is_none() {
                    self.tune(Some(cx.pointer), cx);
                }
            }
            Msg::Nothing => {}
            Msg::Wheel(notches) => self.spun(-notches * 100.0, cx),
            Msg::Roll(notches) => self.scroll.to -= notches * 100.0,
            Msg::Bar(pull) => self.bar(pull),
            Msg::Dot(index) => {
                self.turn(index as isize - self.page as isize, cx);
                if !cx.ringed(dot(index)) {
                    self.field.focus(cx);
                }
            }
            Msg::Adjust => {
                let keys = cx.ringed(ADJUST);
                self.tune((!self.tuning()).then_some(None), cx);
                match (self.tuning(), keys) {
                    (true, true) => self.mesh.focus(cx),
                    (false, false) => self.field.focus(cx),
                    _ => {}
                }
            }
            Msg::Mesh(message) => {
                if self.mesh.update(message, cx) {
                    self.regrid(cx);
                }
            }
        }
    }

    fn key(&mut self, key: Stroke, cx: &mut Cx) -> bool {
        let busy = self.hold.as_ref().is_some_and(|hold| hold.moved);
        let Stroke::Down(code, mods) = key else {
            // Litera wraca do pola szukania, choćby klawiaturę miał akurat guzik.
            if let Stroke::Typed(words) = &key {
                if !busy && !cx.focused(SEARCH) && !cx.focused(TITLE) && !words.trim().is_empty() {
                    self.tune(None, cx);
                    self.field.focus(cx);
                    self.field.put(words, cx);
                    self.seek(cx);
                    return true;
                }
            }
            return busy;
        };
        if code == keys::ESCAPE {
            self.escape(cx);
            return true;
        }
        if busy {
            return true;
        }
        if code == keys::TAB && !mods.ctrl && !mods.alt {
            self.tab(mods.shift, cx);
            return true;
        }
        if cx.focused(TITLE) {
            if code == keys::ENTER {
                self.rename(cx);
                self.field.focus(cx);
            }
            return code == keys::ENTER;
        }
        if mods.ctrl || mods.alt {
            return false;
        }
        // Klawisze kontrolek.
        if self.tuning() && !cx.focused(SEARCH) || cx.focused(ADJUST) {
            let Some(other) = self.mesh.key(code, &self.shape, cx) else { return false };
            if other {
                self.regrid(cx);
            }
            return true;
        }
        match code {
            keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN if !mods.shift => {
                let (dx, dy) = [(-1, 0), (0, -1), (1, 0), (0, 1)][(code - keys::LEFT) as usize];
                self.step(dx, dy);
            }
            keys::PAGE_UP | keys::PAGE_DOWN => {
                if self.folder.is_none() {
                    self.turn(if code == keys::PAGE_UP { -1 } else { 1 }, cx);
                }
            }
            keys::ENTER if cx.focused(SEARCH) || cx.focus_id().is_none() => {
                if let Some(key) = self.current.clone().filter(|_| !cx.again) {
                    self.run(&key, cx);
                    if self.folder.is_some() {
                        let first = self.contents().first().map(Entry::key);
                        self.select(first);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn across(&mut self, notches: f32, cx: &mut Cx) -> bool {
        let over_tuner = cx.hovered("dostrajanie");
        if !over_tuner {
            self.spun(notches * 100.0, cx);
        }
        false
    }

    fn focus(&mut self, has: bool, cx: &mut Cx) {
        if !has {
            self.drop(false, cx);
        }
    }
}

impl Popup for Launchpad {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn opened(&mut self, cx: &mut Cx) {
        (self.since, self.ready, self.tuner, self.worry) = (Some(cx.now), 0.0, None, None);
        self.fit(cx);
        self.field.set("");
        self.seek(cx);
        self.field.focus(cx);
        self.refresh(cx);
    }

    fn closed(&mut self, cx: &mut Cx) {
        self.rename(cx); // schowane okno może się już nie narysować, a dopiero z klatką pole dowiaduje się, że straciło klawiaturę
        self.drop(false, cx);
        self.tune(None, cx);
        if let Some(grid) = self.mesh.push() {
            (self.tell)(Act::Grid(grid));
        }
        self.retry = None;
        let near: HashSet<&str> = self.slots.iter().take(self.shape.per * 2).flat_map(|one| match one {
            Entry::App(target) => std::slice::from_ref(target),
            Entry::Folder { items, .. } => &items[..items.len().min(9)],
        }).map(String::as_str).collect();
        self.arts.keep(&near);
    }
}
