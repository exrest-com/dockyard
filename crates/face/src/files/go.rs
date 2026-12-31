//! Gdzie jesteśmy, co wczytano, co zaznaczono i dokąd prowadzi „wstecz”. Odpowiedzi przychodzą w dowolnej kolejności i czasem po minutach,
//! więc każda ma swój numer, a to, co po niej robić, czeka w `waits`.

use super::{
    acts::After,
    data::*,
    words::*,
    What, Window,
};
use canvas::stage::Cx;
use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc};
use words::pick;

/// Tyle ostatnich folderów zostaje, żeby „wstecz” było od razu.
const FOLDERS: usize = 12;
/// Wolniejszy folder otwiera się pusty, z napisem „Wczytuję…”.
const SLOW: f64 = 220.0;
/// Tyle czeka szukanie, bo ktoś jeszcze pisze.
const TYPING: f64 = 180.0;
const PLUGGED: f64 = 300.0;

#[derive(Default)]
pub(super) struct Folder {
    key: String,
    listing: Option<Rc<Listing>>,
    trouble: Option<String>,
    /// Numer ostatniego pytania.
    turn: u32,
    order: RefCell<Option<(OrderKey, List)>>,
}

#[derive(Clone, PartialEq)]
enum OrderKey {
    Files(Option<Sort>, bool, bool),
    /// Dyski nazywają się tak jak w panelu bocznym.
    Drives(Rc<Places>),
    Found(Option<Sort>, bool, usize),
}

/// Pytania, na które trzeba poczekać, i to, co po nich.
pub(super) struct Wait {
    need: Vec<(String, u32)>,
    then: Then,
}

pub(super) enum Then {
    Go(u32),
    Refresh { before: List, path: String, after: After },
    Climb { path: String, since: u64 },
    Show,
}

/// Dokąd i po co idziemy.
#[derive(Clone, Default, Debug)]
pub(super) struct Goal {
    /// Ścieżki do zaznaczenia.
    pub select: Option<Vec<String>>,
    /// Początek kolumn.
    pub root: Option<String>,
    /// Miejsce na szlaku, do którego się wraca.
    pub to: Option<usize>,
}

pub(super) struct Going {
    turn: u32,
    path: String,
    goal: Goal,
    there: bool,
    since: f64,
}

#[derive(Default)]
pub(super) struct Step {
    path: String,
    root: String,
    choice: Choice,
    at: f32,
}

pub(super) struct Find {
    pub query: String,
    pub turn: u32,
    pub entries: Vec<Rc<Entry>>,
    pub done: bool,
    pub all: bool,
    /// Trafienia są jeszcze z poprzedniego szukania.
    pub fresh: bool,
    pub trouble: Option<String>,
    /// Enter w szukaniu: pierwszy wynik zaznaczy się, gdy przyjdzie.
    first: Option<First>,
    order: RefCell<Option<(OrderKey, List)>>,
}

impl Find {
    /// Trafienia się zmieniły, więc kolejność liczy się od nowa.
    pub fn reorder(&mut self) {
        self.order.take();
    }
}

struct First {
    hand: u64,
    /// Wyniki już były, więc zostaje to, co ktoś w nich wybrał.
    old: bool,
}

/// Pliki, które mają się zaznaczyć, gdy pojawią się na liście: bywają nowsze niż to, co o folderze pamiętamy.
pub(super) struct Awaited {
    hand: u64,
    paths: HashSet<String>,
}

/// Dokąd lista ma się przewinąć, gdy folder będzie znany.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Landing {
    At(f32),
    Chosen,
}

#[derive(Default)]
pub(super) struct Road {
    pub folders: Vec<Folder>,
    pub waits: Vec<Wait>,
    pub going: Option<Going>,
    turns: u32,
    /// Miejsce na szlaku, do którego właśnie idziemy.
    wanted: Option<usize>,
    trail: Vec<Step>,
    at: Option<usize>,
    pub awaited: Option<Awaited>,
    pub landing: Option<Landing>,
    /// Kolejność wybrana w Pobranych i w Ostatnich nie rusza innych folderów.
    own: HashMap<String, (Sort, bool)>,
    hunt: Option<(Sort, bool)>,
    watched: Vec<String>,
    /// Pytanie o panel boczny i dyski, które odpowiedziały przed nim.
    readings: u32,
    late: Vec<(String, Option<Drive>)>,
    typing: Option<(String, f64)>,
    plugged: Option<f64>,
}

fn low(path: &str) -> String {
    path.to_lowercase()
}

impl Window {
    fn known(&self, path: &str) -> Option<&Folder> {
        let key = low(path);
        self.road.folders.iter().find(|folder| folder.key == key)
    }
    pub(super) fn listing(&self, path: &str) -> Option<&Rc<Listing>> {
        self.known(path)?.listing.as_ref()
    }
    pub(super) fn here(&self) -> Option<&Rc<Listing>> {
        self.listing(&self.path)
    }
    pub(super) fn trouble(&self, path: &str) -> Option<&str> {
        self.known(path)?.trouble.as_deref()
    }
    pub(super) fn is_known(&self, path: &str) -> bool {
        self.known(path).is_some_and(|folder| folder.listing.is_some() || folder.trouble.is_some())
    }

    /// Kolejny numer pytania; jeden licznik dla wszystkich, więc odpowiedzi nie da się pomylić.
    pub(super) fn number(&mut self) -> u32 {
        self.asked += 1;
        self.asked
    }

    /// Czyta folder. Liczy się tylko ostatnie pytanie, więc spóźniona odpowiedź niczego nie nadpisze.
    fn load(&mut self, path: &str) -> (String, u32) {
        let (key, turn) = (low(path), self.number());
        let folders = &mut self.road.folders;
        let mut folder = folders.iter().position(|folder| folder.key == key).map(|at| folders.remove(at)).unwrap_or(Folder { key: key.clone(), ..Folder::default() });
        folder.turn = turn;
        folders.push(folder);
        self.act(Act::List { turn, path: path.into() });
        (key, turn)
    }

    fn wait(&mut self, need: Vec<(String, u32)>, then: Then, cx: &mut Cx) {
        if need.is_empty() { self.then(then, cx) } else { self.road.waits.push(Wait { need, then }) }
    }
    /// Czyta folder, o który nikt nie prosił: na przykład środkową kolumnę.
    pub(super) fn show(&mut self, path: &str, cx: &mut Cx) {
        let need = self.load(path);
        self.wait(vec![need], Then::Show, cx);
    }

    /// Odpowiedź na `Act::List`.
    pub fn listed(&mut self, turn: u32, path: &str, answer: Result<Listing, String>, cx: &mut Cx) {
        let key = low(path);
        match self.road.folders.iter_mut().find(|folder| folder.key == key) {
            Some(folder) if folder.turn != turn => return,
            Some(folder) => match answer {
                Ok(mut fresh) => {
                    ready(&mut fresh.entries);
                    folder.trouble = None;
                    let room = (fresh.path.clone(), fresh.free, fresh.total);
                    // Ten sam wynik zostawia stary, żeby nie układać wszystkiego od nowa.
                    if folder.listing.as_deref() != Some(&fresh) {
                        folder.listing = Some(Rc::new(fresh));
                        folder.order.take();
                    }
                    self.weigh(room, cx);
                }
                Err(reason) => folder.trouble = Some(super::said(reason)),
            },
            None => {} // folder zdążył wypaść z pamięci
        }
        let waits = &mut self.road.waits;
        waits.iter_mut().for_each(|wait| wait.need.retain(|(at, asked)| *at != key || *asked > turn));
        let (ready, rest) = std::mem::take(waits).into_iter().partition(|wait| wait.need.is_empty());
        self.road.waits = rest;
        for Wait { then, .. } in Vec::from_iter::<Vec<Wait>>(ready) {
            self.then(then, cx);
        }
    }

    fn then(&mut self, then: Then, cx: &mut Cx) {
        match then {
            Then::Go(turn) if turn == self.road.turns => self.reach(cx),
            Then::Go(_) => {}
            Then::Show => self.tell(What::List, cx),
            Then::Refresh { before, path, after } => {
                if path == self.path {
                    self.prune(&before);
                    self.meet();
                }
                self.tell(What::List, cx);
                self.after(after, cx);
            }
            Then::Climb { path, since } => {
                if self.trouble(&path).is_some() {
                    self.climb_from(self.upper(&path), since, cx);
                } else if since == self.hand {
                    self.go(&path, Goal::default(), cx);
                }
            }
        }
    }

    /* ---- kolejność ---- */

    fn is_own(&self, path: &str) -> bool {
        path == RECENT || self.places.favorites.iter().any(|place| place.id == "downloads" && same(&place.path, path))
    }
    /// Pobrane i Ostatnie zaczynają od najnowszych. Wyniki szukania stoją tak, jak przyszły, dopóki ktoś nie wybierze inaczej.
    pub(super) fn order_of(&self, path: &str) -> (Option<Sort>, bool) {
        let (sort, down) = if self.find.is_some() {
            let Some(own) = self.road.hunt else { return (None, false) };
            own
        } else if self.is_own(path) {
            self.road.own.get(&low(path)).copied().unwrap_or((Sort::Changed, true))
        } else {
            (self.options.sort, self.options.down)
        };
        (Some(sort), down)
    }
    pub(super) fn set_order(&mut self, sort: Sort, down: Option<bool>, cx: &mut Cx) {
        let old = self.order_of(&self.path);
        let down = down.unwrap_or(if old.0 == Some(sort) { !old.1 } else { matches!(sort, Sort::Changed | Sort::Size) });
        if self.find.is_some() {
            self.road.hunt = Some((sort, down));
        } else if self.is_own(&self.path) {
            self.road.own.insert(low(&self.path), (sort, down));
        } else {
            return self.set_options(|options| (options.sort, options.down) = (sort, down), cx);
        }
        self.tell(What::Options, cx);
    }
    pub(super) fn set_options(&mut self, change: impl FnOnce(&mut Options), cx: &mut Cx) {
        change(&mut self.options);
        self.act(Act::Options(self.options.clone()));
        self.tell(What::Options, cx);
    }

    /// Co widać w folderze, w kolejności na ekranie.
    pub(super) fn entries_of(&self, path: &str) -> List {
        let (sort, down) = self.order_of(path);
        if let Some(find) = self.find.as_ref().filter(|_| same(path, &self.path)) {
            return ordered(&find.order, OrderKey::Found(sort, down, find.entries.len()), || {
                let all = find.entries.iter().cloned();
                sort.map_or_else(|| { let (folders, files): (Vec<_>, Vec<_>) = all.clone().partition(|entry| entry.folder); [folders, files].concat() }, |sort| sorted(all.clone(), sort, down))
            });
        }
        let Some((folder, listing)) = self.known(path).filter(|folder| folder.trouble.is_none()).and_then(|folder| Some((folder, folder.listing.as_ref()?))) else { return self.nothing.clone() };
        if path == COMPUTER {
            return ordered(&folder.order, OrderKey::Drives(self.places.clone()), || {
                let mut drives: Vec<_> = listing.entries.iter().map(|entry| match self.drive_of(&entry.path).filter(|drive| drive.name != entry.name) {
                    Some(drive) => Rc::new(Entry { name: drive.name.clone(), ..(**entry).clone() }),
                    None => entry.clone(),
                }).collect();
                drives.sort_by(|a, b| a.path.cmp(&b.path));
                drives
            });
        }
        let hidden = self.options.hidden;
        ordered(&folder.order, OrderKey::Files(sort, down, hidden), || sorted(listing.entries.iter().filter(|entry| hidden || !entry.hidden).cloned(), sort.unwrap_or_default(), down))
    }
    pub(super) fn entries(&self) -> List {
        self.entries_of(&self.path)
    }
    /// Dysk, którego to jest korzeń.
    pub(super) fn drive_of(&self, path: &str) -> Option<&Drive> {
        self.places.drives.iter().find(|drive| same(&drive.path, path))
    }
    /// Czy widać same dyski, a nie wyniki szukania w całym komputerze.
    pub(super) fn is_drives(&self) -> bool {
        self.path == COMPUTER && self.find.is_none()
    }

    /* ---- widok ---- */

    /// Foldery w kolumnach: od miejsca z panelu bocznego do otwartego folderu, a za nim podgląd zaznaczonego.
    pub(super) fn chain(&self) -> Vec<String> {
        let crumbs = self.here().map_or(&[][..], |listing| &listing.crumbs);
        let from = crumbs.iter().position(|crumb| same(&crumb.path, &self.root));
        let mut list: Vec<String> = from.map_or_else(|| vec![self.path.clone()], |from| crumbs[from..].iter().map(|crumb| crumb.path.clone()).collect());
        if let [only] = &self.chosen()[..] {
            if only.folder && self.choice.set.len() == 1 && self.path != BIN {
                list.push(only.path.clone());
            }
        }
        list
    }
    pub(super) fn shown(&self) -> Vec<String> {
        if self.path.is_empty() { Vec::new() } else if self.mode() == super::Mode::Columns { self.chain() } else { vec![self.path.clone()] }
    }
    /// Program pilnuje tego, co widać; miejsc specjalnych nie ma na dysku.
    pub(super) fn watch(&mut self) {
        let shown = self.shown();
        let seen: HashSet<String> = shown.iter().map(|path| low(path)).collect();
        let mut extra = self.road.folders.len().saturating_sub(FOLDERS);
        self.road.folders.retain(|folder| {
            let drop = extra > 0 && !seen.contains(&folder.key);
            extra -= usize::from(drop);
            !drop
        });
        let paths: Vec<String> = shown.into_iter().filter(|path| !is_special(path)).collect();
        if paths != self.road.watched {
            self.road.watched = paths.clone();
            self.act(Act::Watch(paths));
        }
    }

    /* ---- zaznaczenie ---- */

    fn put_choice(&mut self, set: HashSet<String>, cursor: Option<String>, anchor: Option<String>) {
        self.choices += 1;
        self.choice = Choice { set, cursor, anchor };
    }
    pub(super) fn chosen(&self) -> Rc<Vec<Rc<Entry>>> {
        let entries = self.entries();
        if let Some((of, choices, list)) = &*self.sum.borrow() {
            if Rc::ptr_eq(of, &entries) && *choices == self.choices {
                return list.clone();
            }
        }
        let list: List = Rc::new(if self.choice.set.is_empty() { Vec::new() } else { entries.iter().filter(|entry| self.choice.set.contains(&entry.path)).cloned().collect() });
        *self.sum.borrow_mut() = Some((entries, self.choices, list.clone()));
        list
    }
    /// Zaznacza ścieżki; klawiatura staje na ostatniej. `hand` rośnie przy każdym zaznaczeniu, przejściu i szukaniu: kto kończy pracę
    /// po czasie, porównuje go z numerem z początku i przy innym niczego nie zaznacza, bo następny klawisz trafiłby w nie ten plik.
    pub(super) fn choose(&mut self, paths: Vec<String>, cx: &mut Cx) {
        let last = paths.last().cloned();
        self.choose_at(paths, last.clone(), last, cx);
    }
    pub(super) fn choose_at(&mut self, paths: Vec<String>, cursor: Option<String>, anchor: Option<String>, cx: &mut Cx) {
        self.hand += 1;
        self.put_choice(paths.into_iter().collect(), cursor, anchor);
        self.tell(What::Choice, cx);
    }
    pub(super) fn move_cursor(&mut self, path: &str, cx: &mut Cx) {
        self.choice.cursor = Some(path.into());
        self.tell(What::Choice, cx);
    }
    /// Kliknięcie albo klawisz na pozycji `index` z listy `entries`.
    pub(super) fn pick(&mut self, entries: &List, index: usize, ctrl: bool, shift: bool, cx: &mut Cx) {
        let path = entries[index].path.clone();
        if shift {
            let from = entries.iter().position(|entry| Some(&entry.path) == self.choice.anchor.as_ref()).unwrap_or(0);
            let range = entries[from.min(index)..=from.max(index)].iter().map(|entry| entry.path.clone());
            let paths = if ctrl { self.choice.set.iter().cloned().chain(range).collect() } else { range.collect() };
            return self.choose_at(paths, Some(path), Some(entries[from].path.clone()), cx);
        }
        if !ctrl {
            return self.choose(vec![path], cx);
        }
        let mut set = self.choice.set.clone();
        if !set.remove(&path) {
            set.insert(path.clone());
        }
        self.choose_at(set.into_iter().collect(), Some(path.clone()), Some(path), cx);
    }

    /// Po odświeżeniu znika z zaznaczenia to, czego już nie ma.
    fn prune(&mut self, before: &[Rc<Entry>]) {
        let entries = self.entries();
        let here: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        if let Some(naming) = self.naming.as_ref().map(|naming| naming.entry.path.clone()).filter(|path| !here.contains(path.as_str())) {
            if !self.shown().iter().any(|path| self.entries_of(path).iter().any(|entry| entry.path == naming)) {
                self.naming = None;
            }
        }
        let left: HashSet<String> = self.choice.set.iter().filter(|path| here.contains(path.as_str())).cloned().collect();
        let mut cursor = self.choice.cursor.clone();
        let gone = |path: &Option<String>| path.as_ref().is_some_and(|path| !here.contains(path.as_str()));
        if left.len() == self.choice.set.len() && !gone(&cursor) {
            return;
        }
        if gone(&cursor) {
            // Klawiatura zostaje w tym miejscu listy.
            let at = before.iter().position(|entry| Some(&entry.path) == cursor.as_ref());
            cursor = at.and_then(|at| entries.get(at.min(entries.len().saturating_sub(1)))).map(|entry| entry.path.clone());
        }
        let anchor = self.choice.anchor.clone().filter(|path| here.contains(path.as_str())).or_else(|| cursor.clone());
        self.put_choice(left, cursor, anchor);
    }

    fn meet(&mut self) {
        let Some(awaited) = &self.road.awaited else { return };
        if awaited.hand != self.hand {
            self.road.awaited = None;
            return;
        }
        let paths: Vec<String> = self.entries().iter().filter(|entry| awaited.paths.contains(&low(&entry.path))).map(|entry| entry.path.clone()).collect();
        if let Some(last) = paths.last().cloned() {
            self.road.awaited = None;
            self.put_choice(paths.into_iter().collect(), Some(last.clone()), Some(last));
            self.road.landing = Some(Landing::Chosen);
        }
    }

    /* ---- chodzenie po folderach ---- */

    /// Program pilnuje tylko dysków w komputerze; o zmianach na pendrivie, w sieci i w miejscach specjalnych nie powie.
    fn is_watched(&self, path: &str) -> bool {
        self.places.drives.iter().any(|drive| drive.kind == DriveKind::Fixed && under(&drive.path, path))
    }
    fn step(&self) -> Option<usize> {
        self.road.wanted.or(self.road.at)
    }
    pub(super) fn can_back(&self) -> bool {
        self.step().is_some_and(|step| step > 0)
    }
    pub(super) fn can_next(&self) -> bool {
        self.step().map_or(0, |step| step + 1) < self.road.trail.len()
    }
    /// Najbliższe miejsce z panelu bocznego, w którym leży folder.
    fn nearest(&self, path: &str) -> String {
        if !self.root.is_empty() && under(&self.root, path) {
            return self.root.clone();
        }
        let places = self.places.favorites.iter().map(|place| &place.path).chain(self.places.drives.iter().map(|drive| &drive.path));
        places.filter(|place| under(place, path)).rev().max_by_key(|place| place.len()).cloned().unwrap_or_else(|| path.into())
    }

    /// Przechodzi do folderu, gdy tylko go znamy.
    pub(super) fn go(&mut self, path: &str, goal: Goal, cx: &mut Cx) {
        if path.is_empty() {
            return;
        }
        self.road.turns += 1;
        self.hand += 1;
        self.road.wanted = Some(goal.to.unwrap_or(self.road.at.map_or(0, |at| at + 1)));
        self.road.going = Some(Going { turn: self.road.turns, path: path.into(), goal, there: false, since: cx.now });
        if self.is_known(path) && self.trouble(path).is_none() {
            let seen = self.is_watched(path) && self.shown().iter().any(|each| same(each, path)); // jest aktualny
            let real = self.listing(path).map_or_else(|| path.into(), |listing| listing.path.clone());
            self.arrive(&real, cx);
            self.tell(What::Place, cx);
            if seen && self.road.awaited.is_none() {
                self.road.going = None;
                return;
            }
        }
        let need = self.load(path);
        self.wait(vec![need], Then::Go(self.road.turns), cx);
        cx.redraw();
    }

    fn arrive(&mut self, real: &str, cx: &mut Cx) {
        let Some(going) = self.road.going.as_mut().filter(|going| !going.there) else { return };
        going.there = true;
        let (path, goal) = (going.path.clone(), going.goal.clone());
        self.road.wanted = None;
        let at = self.where_at();
        if let Some(step) = self.road.at.and_then(|at| self.road.trail.get_mut(at)) {
            (step.choice, step.at) = (self.choice.clone(), at);
        }
        let trail = &mut self.road.trail;
        if let Some(to) = goal.to.filter(|to| *to < trail.len()) {
            self.road.at = Some(to);
        } else if self.road.at.is_none_or(|at| !same(&trail[at].path, real)) {
            trail.truncate(self.road.at.map_or(0, |at| at + 1));
            trail.push(Step { path: real.into(), ..Step::default() });
            if trail.len() > 100 {
                trail.remove(0);
            }
            self.road.at = Some(trail.len() - 1);
        }
        self.stop_find();
        let at = self.road.at.unwrap_or(0);
        let back = goal.to.map(|_| &self.road.trail[at]);
        let root = match (back, &goal.root) {
            (Some(back), _) => back.root.clone(),
            (None, Some(root)) if same(root, &path) => real.into(),
            (None, Some(root)) => root.clone(),
            (None, None) => self.nearest(real),
        };
        let (set, cursor) = match back {
            _ if goal.select.is_some() => Default::default(),
            Some(back) => (back.choice.set.clone(), back.choice.cursor.clone()),
            None => Default::default(),
        };
        self.road.landing = Some(Landing::At(back.map_or(0.0, |back| back.at)));
        self.put_choice(set, cursor.clone(), cursor);
        (self.path, self.root, self.naming) = (real.into(), root.clone(), None);
        self.road.trail[at].root = root;
        self.road.awaited = goal.select.map(|select| Awaited { hand: self.hand, paths: select.iter().map(|path| low(path)).collect() });
        self.meet();
        cx.redraw();
    }

    /// Folder, do którego szliśmy, jest wczytany.
    fn reach(&mut self, cx: &mut Cx) {
        let Some(Going { path, there, .. }) = &self.road.going else { return };
        let (path, there) = (path.clone(), *there);
        let real = self.listing(&path).filter(|_| self.trouble(&path).is_none()).map_or_else(|| path.clone(), |listing| listing.path.clone());
        if real != path {
            let (old, new) = (low(&path), low(&real));
            if old != new {
                self.road.folders.retain(|folder| folder.key != new);
                self.road.folders.iter_mut().filter(|folder| folder.key == old).for_each(|folder| folder.key = new.clone());
            }
            if let (true, Some(at)) = (there, self.road.at) {
                if same(&self.root, &path) {
                    self.root = real.clone();
                    self.road.trail[at].root = real.clone();
                }
                self.path = real.clone();
                self.road.trail[at].path = real.clone();
            }
        }
        self.arrive(&real, cx);
        self.road.going = None;
        self.prune(&[]);
        self.meet();
        self.tell(if there { What::List } else { What::Place }, cx);
    }

    pub(super) fn back(&mut self, cx: &mut Cx) {
        if self.can_back() {
            self.to_step(self.step().unwrap_or(1) - 1, cx);
        }
    }
    pub(super) fn next(&mut self, cx: &mut Cx) {
        if self.can_next() {
            self.to_step(self.step().map_or(0, |step| step + 1), cx);
        }
    }
    fn to_step(&mut self, to: usize, cx: &mut Cx) {
        let path = self.road.trail[to].path.clone();
        self.go(&path, Goal { to: Some(to), ..Goal::default() }, cx);
    }
    pub(super) fn upper(&self, path: &str) -> Option<String> {
        (path != COMPUTER && !path.is_empty()).then(|| self.listing(path).and_then(|listing| listing.up.clone()).unwrap_or_else(|| above(path)))
    }
    pub(super) fn up(&mut self, cx: &mut Cx) {
        if let Some(up) = self.upper(&self.path) {
            self.go(&up, Goal { select: Some(vec![self.path.clone()]), ..Goal::default() }, cx);
        }
    }
    /// Wyżej, aż do folderu, który istnieje.
    pub(super) fn climb(&mut self, cx: &mut Cx) {
        self.climb_from(self.upper(&self.path), self.hand, cx);
    }
    fn climb_from(&mut self, path: Option<String>, since: u64, cx: &mut Cx) {
        match path.filter(|path| path != COMPUTER) {
            Some(path) => {
                let need = self.load(&path);
                self.wait(vec![need], Then::Climb { path, since }, cx);
            }
            None if since == self.hand => self.go(COMPUTER, Goal::default(), cx),
            None => {}
        }
    }

    /// Czyta jeszcze raz to, co widać, i nie rusza zaznaczenia ani przewinięcia.
    pub(super) fn refresh(&mut self, paths: Option<Vec<String>>, after: After, cx: &mut Cx) {
        let (before, path) = (self.entries(), self.path.clone());
        let need = paths.unwrap_or_else(|| self.shown()).iter().map(|path| self.load(path)).collect();
        self.wait(need, Then::Refresh { before, path, after }, cx);
    }

    /* ---- panel boczny ---- */

    pub(super) fn read_places(&mut self) {
        let turn = self.reading();
        self.act(Act::Places { turn });
    }
    fn reading(&mut self) -> u32 {
        self.road.late.clear();
        self.road.readings = self.number();
        self.road.readings
    }

    /// Początek: pytanie, od którego wszystko się zaczyna.
    pub(super) fn begin(&mut self) {
        self.reading();
        self.act(Act::Start);
    }

    /// Odpowiedź na `Act::Start`.
    pub fn started(&mut self, answer: Result<Start, String>, cx: &mut Cx) {
        let Start { place, select, options, places } = match answer {
            Ok(start) => start,
            Err(reason) => return self.failed(reason, cx),
        };
        self.options = options;
        self.places(self.road.readings, Some(places), cx);
        self.tell(What::Look, cx);
        let downloads = self.places.favorites.iter().find(|place| place.id == "downloads").map(|place| place.path.clone());
        let to = place.or(downloads).unwrap_or_else(|| COMPUTER.into());
        self.go(&to, Goal { select: select.map(|path| vec![path]), ..Goal::default() }, cx);
    }

    /// Odpowiedź na `Act::Places`. Liczy się ostatnie pytanie. Dysk, który milczy, jest na liście bez liczb i odezwie się przez `heard`.
    pub fn places(&mut self, turn: u32, answer: Option<Places>, cx: &mut Cx) {
        let Some(places) = answer.filter(|_| turn == self.road.readings) else { return };
        let late = &self.road.late;
        let drives: Vec<Drive> = places.drives.iter().filter_map(|drive| match late.iter().find(|(path, _)| *path == drive.path).filter(|_| drive.asked) {
            Some((_, answer)) => answer.clone(),
            None => Some(drive.clone()),
        }).collect();
        let drives = late.iter().fold(drives, |drives, (_, drive)| joined(&drives, drive.as_ref()).unwrap_or(drives));
        self.set_places(Places { drives, ..places }, cx);
    }
    fn set_places(&mut self, places: Places, cx: &mut Cx) {
        if places != *self.places {
            self.places = Rc::new(places);
            self.tell(What::Places, cx);
        }
    }
    fn swap(&mut self, path: &str, drive: Option<Drive>, cx: &mut Cx) {
        let drives = self.places.drives.iter().filter_map(|each| if each.path == path { drive.clone() } else { Some(each.clone()) }).collect();
        self.set_places(Places { drives, ..(*self.places).clone() }, cx);
    }

    /// Zdarzenie `files-drive`: spóźniona odpowiedź dysku.
    pub fn heard(&mut self, Heard { path, drive }: Heard, cx: &mut Cx) {
        self.road.late.retain(|(at, _)| *at != path);
        self.road.late.push((path.clone(), drive.clone()));
        let (gone, mut more) = (drive.is_none(), false);
        if self.places.drives.iter().any(|each| each.path == path) {
            self.swap(&path, drive, cx);
        } else if let Some(drives) = joined(&self.places.drives, drive.as_ref()) {
            more = true;
            self.set_places(Places { drives, ..(*self.places).clone() }, cx);
        }
        // Włożona karta przybywa, a pusty czytnik znika też z listy dysków.
        if (more || gone) && self.is_drives() {
            self.refresh(None, After::Nothing, cx);
        }
    }
    /// Zdarzenie `files-bin`: ile rzeczy jest w Koszu.
    pub fn binned(&mut self, count: Option<u64>, cx: &mut Cx) {
        self.set_places(Places { binned: count, ..(*self.places).clone() }, cx);
    }
    /// Folder przy okazji mówi, ile zostało miejsca na jego dysku. Inny rozmiar całości ma dysk podpięty jako folder.
    fn weigh(&mut self, (path, free, total): (String, Option<u64>, Option<u64>), cx: &mut Cx) {
        let drive = self.places.drives.iter().find(|each| under(&each.path, &path));
        if let Some(drive) = drive.filter(|drive| total.is_some() && drive.total == total && drive.free != free).cloned() {
            self.swap(&drive.path.clone(), Some(Drive { free, ..drive }), cx);
        }
    }
    /// Zdarzenie `files-drives`. Podłączony dysk zgłasza się kilka razy, po razie na każdą część, więc patrzymy raz, chwilę po ostatnim.
    pub fn drives_changed(&mut self, cx: &mut Cx) {
        self.road.plugged = Some(cx.now + PLUGGED);
        cx.redraw();
    }
    /// Zdarzenie `files-changed`: w tych folderach coś się zmieniło.
    pub fn disk_changed(&mut self, paths: Vec<String>, cx: &mut Cx) {
        let seen: Vec<String> = paths.into_iter().filter(|path| self.listing(path).is_some()).collect();
        if !seen.is_empty() {
            self.refresh(Some(seen), After::Nothing, cx);
        }
    }

    /* ---- szukanie ---- */

    fn stop_find(&mut self) {
        self.road.typing = None;
        if self.find.take().is_some() {
            self.road.hunt = None;
            let turn = self.number();
            self.act(Act::Find { turn, path: self.path.clone(), query: String::new(), hidden: false });
        }
    }
    /// Szuka tego, co wpisano, chwilę po ostatniej literze. `now` szuka od razu, także tego samego.
    pub(super) fn seek(&mut self, text: &str, now: bool, cx: &mut Cx) {
        self.road.typing = None;
        if let Some(find) = &mut self.find {
            find.first = None; // ktoś pisze dalej
        }
        let query = text.trim();
        if query == self.find.as_ref().map_or("", |find| &find.query) && !now {
            return;
        }
        if !query.is_empty() {
            self.road.typing = Some((query.into(), cx.now + if now { 0.0 } else { TYPING }));
            return cx.redraw();
        }
        self.hand += 1;
        self.stop_find();
        self.prune(&[]);
        self.tell(What::Place, cx);
    }
    pub(super) fn seek_again(&mut self, cx: &mut Cx) {
        if let Some(query) = self.find.as_ref().map(|find| find.query.clone()) {
            self.seek(&query, true, cx);
        }
    }
    /// Enter w szukaniu: szuka od razu, a pierwszy wynik zaznacza dopiero, gdy przyjdą wyniki właśnie tego szukania.
    pub(super) fn seek_first(&mut self, text: &str, cx: &mut Cx) {
        let query = text.trim();
        self.road.typing = None;
        let now = self.find.as_ref().map(|find| (find.query == query, find.fresh));
        if !query.is_empty() && !now.is_some_and(|now| now.0) {
            self.hunt(query, cx);
        }
        let hand = self.hand;
        if let Some(find) = &mut self.find {
            find.first = Some(First { hand, old: now == Some((true, false)) });
        }
        self.land(cx);
    }
    fn land(&mut self, cx: &mut Cx) {
        let Some(find) = self.find.as_ref().filter(|find| find.first.is_some() && !find.fresh) else { return };
        let (done, entries) = (find.done, self.entries());
        if entries.is_empty() && !done {
            return;
        }
        let first = self.find.as_mut().and_then(|find| find.first.take());
        let (Some(entry), Some(first)) = (entries.first(), first) else { return };
        if first.hand != self.hand {
            return;
        }
        if !first.old || self.chosen().is_empty() {
            self.choose(vec![entry.path.clone()], cx);
        }
        self.enter_list(cx);
    }
    fn hunt(&mut self, query: &str, cx: &mut Cx) {
        let turn = self.number();
        self.hand += 1;
        // Dopóki nie ma nowych trafień, zostają poprzednie, żeby lista nie mrugała przy każdej literze.
        let entries = self.find.take().map(|find| find.entries).unwrap_or_default();
        self.find = Some(Find { query: query.into(), turn, entries, done: false, all: true, fresh: true, trouble: None, first: None, order: RefCell::default() });
        if self.path == RECENT || self.path == BIN {
            let wanted = plain(query);
            let entries = self.here().map_or(&[][..], |listing| &listing.entries).iter().filter(|entry| { let name = plain(&entry.name); wanted.split_whitespace().all(|word| name.contains(word)) }).cloned().collect();
            self.found(Found { turn, entries, done: true, all: true }, cx);
        } else {
            self.act(Act::Find { turn, path: self.path.clone(), query: query.into(), hidden: self.options.hidden });
        }
        self.tell(What::Place, cx);
    }
    /// Zdarzenie `files-found`.
    pub fn found(&mut self, Found { turn, mut entries, done, all }: Found, cx: &mut Cx) {
        let Some(find) = self.find.as_mut().filter(|find| find.turn == turn) else { return };
        if std::mem::take(&mut find.fresh) {
            find.entries.clear();
        }
        ready(&mut entries);
        find.entries.extend(entries);
        (find.done, find.all) = (done, all);
        find.order.take();
        self.prune(&[]);
        self.tell(What::List, cx);
        self.land(cx);
    }
    /// `Act::Find` się nie udał.
    pub fn find_failed(&mut self, turn: u32, reason: String, cx: &mut Cx) {
        let Some(find) = self.find.as_mut().filter(|find| find.turn == turn) else { return };
        (find.trouble, find.done) = (Some(super::said(reason)), true);
        find.entries.clear();
        find.order.take();
        self.tell(What::List, cx);
    }

    /* ---- to, co ma się stać za chwilę ---- */

    pub(super) fn tick(&mut self, cx: &mut Cx) {
        let now = cx.now;
        if self.road.going.as_ref().is_some_and(|going| !going.there && going.turn == self.road.turns) {
            let (path, since) = self.road.going.as_ref().map(|going| (going.path.clone(), going.since)).unwrap_or_default();
            if now - since >= SLOW {
                self.arrive(&path, cx);
                self.tell(What::Place, cx);
            } else {
                cx.later(SLOW - (now - since));
            }
        }
        if let Some((query, at)) = self.road.typing.take() {
            if now >= at {
                self.hunt(&query, cx);
            } else {
                cx.later(at - now);
                self.road.typing = Some((query, at));
            }
        }
        if let Some(at) = self.road.plugged {
            if now >= at {
                self.road.plugged = None;
                self.read_places();
                if !self.path.is_empty() {
                    self.refresh(None, After::Nothing, cx);
                }
            } else {
                cx.later(at - now);
            }
        }
    }
    /// Zdanie na pustym miejscu listy.
    pub(super) fn empty_words(path: &str) -> &'static str {
        match path {
            BIN => pick("Kosz jest pusty.", "The Recycle Bin is empty."),
            RECENT => pick("Nie ma tu jeszcze żadnych plików.", "There are no files here yet."),
            COMPUTER => pick("Nie widać żadnych dysków.", "No drives are visible."),
            _ => pick("Ten folder jest pusty.", "This folder is empty."),
        }
    }
}

/// Czytnik, który przed chwilą był pusty, nie ma go na liście, dopóki karta się nie odezwie. `None`, gdy nic nie przybyło.
fn joined(drives: &[Drive], drive: Option<&Drive>) -> Option<Vec<Drive>> {
    let drive = drive.filter(|drive| drive.total.is_some() && !drives.iter().any(|each| each.path == drive.path))?;
    let mut all = [drives, std::slice::from_ref(drive)].concat();
    all.sort_by(|a, b| a.path.cmp(&b.path));
    Some(all)
}

fn ordered(kept: &RefCell<Option<(OrderKey, List)>>, key: OrderKey, make: impl FnOnce() -> Vec<Rc<Entry>>) -> List {
    if let Some((_, list)) = kept.borrow().as_ref().filter(|(at, _)| *at == key) {
        return list.clone();
    }
    let list: List = Rc::new(make());
    *kept.borrow_mut() = Some((key, list.clone()));
    list
}
