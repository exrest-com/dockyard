//! Listy: układ, przewijanie, mysz i strzałki. Układ zna miejsce każdej pozycji, a rysuje się tylko to, co widać.

use super::{
    data::*,
    go::{Goal, Landing},
    words::*,
    Mode, Room, Window, LIST,
};
pub use crate::reel::Roll;
use canvas::{
    curve::{over, Curve, Move, OUT},
    geom::{rect, Point, Rect},
    node::{Drag, Id},
    stage::{Cx, Mods},
};
use std::rc::Rc;
use words::pick;

/// Ząbek kółka to tyle co w przeglądarce.
const STEP: f32 = 100.0;
const SLIDE: Move = over(180.0, OUT);
const AT_ONCE: Move = over(0.0, Curve::Linear);
/// Pasek przewijania zabiera liście tyle miejsca.
pub(super) const BAR: f32 = 10.0;
const HEAD: f32 = 30.0;
/// Nagłówki kolumn listy.
pub(super) const HEADS: f32 = 32.0;
/// Pasek galerii.
pub(super) const STRIP: f32 = 86.0;

/* ---- układy ---- */

#[derive(Clone, Default, Debug)]
pub(super) struct Row {
    pub at: f32,
    pub size: f32,
    pub from: usize,
    pub to: usize,
    pub title: Option<String>,
}

/// Miejsce każdej pozycji. `rects` ma też numer rzędu.
#[derive(Default)]
pub(super) struct Plan {
    /// Układa się w bok, a nie w dół.
    pub wide: bool,
    /// Jedna pozycja w rzędzie, więc strzałki w bok nic nie robią.
    single: bool,
    pub length: f32,
    pub rows: Vec<Row>,
    pub rects: Vec<(Rect, u32)>,
}

struct Lay {
    columns: usize,
    height: f32,
    gap: f32,
    left: f32,
    width: f32,
}

impl Plan {
    /// Rzędy po tyle samo pozycji.
    fn lay(&mut self, from: usize, to: usize, Lay { columns, height, gap, left, width }: Lay) {
        let wide = (width - gap * (columns - 1) as f32) / columns as f32;
        for first in (from..to).step_by(columns) {
            let end = to.min(first + columns);
            self.rects.extend((0..end - first).map(|k| (rect(left + k as f32 * (wide + gap), self.length, wide, height), self.rows.len() as u32)));
            self.rows.push(Row { at: self.length, size: height, from: first, to: end, title: None });
            self.length += height + gap;
        }
    }
    /// Pierwszy rząd, który kończy się za `at`.
    fn first_after(&self, at: f32) -> usize {
        self.rows.partition_point(|row| row.at + row.size <= at)
    }
    /// Pozycja w tym miejscu listy.
    pub fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        let row = self.rows.get(self.first_after(if self.wide { x } else { y })).filter(|row| row.title.is_none())?;
        (row.from..row.to).find(|at| self.rects[*at].0.contains(Point { x, y }))
    }
    /// Pozycje dotknięte prostokątem.
    fn inside(&self, r: Rect) -> impl Iterator<Item = usize> + '_ {
        self.rects.iter().enumerate().filter(move |(_, (it, _))| it.x < r.right() && it.right() > r.x && it.y < r.bottom() && it.bottom() > r.y).map(|(at, _)| at)
    }
}

fn fit(width: f32, least: f32, gap: f32) -> usize {
    ((width + gap) / (least + gap)).floor().max(1.0) as usize
}

/// Od czego zależy układ; gdy się nie zmieniło, zostaje poprzedni.
#[derive(Clone, PartialEq)]
struct Key {
    entries: *const Vec<Rc<Entry>>,
    kind: Mode,
    size: (f32, f32),
    mac: bool,
    drives: bool,
    /// Pliki stoją w grupach po dniach, a dziś jest ten dzień.
    days: Option<i64>,
    english: bool,
}

fn plan(entries: &[Rc<Entry>], key: &Key, width: f32, clock: &Clock) -> Plan {
    let all = entries.len();
    let mut plan = Plan { rects: Vec::with_capacity(all), ..Plan::default() };
    match key.kind {
        Mode::Grid => {
            let files = entries.iter().position(|entry| !entry.folder).unwrap_or(all);
            let mut parts: Vec<(String, usize, usize)> = Vec::new();
            if files > 0 {
                parts.push((if key.drives { pick("Dyski", "Drives") } else { pick("Foldery", "Folders") }.into(), 0, files));
            }
            if key.days.is_some() {
                for (at, entry) in entries.iter().enumerate().skip(files) {
                    let title = clock.group(entry.changed);
                    match parts.last_mut().filter(|last| last.1 >= files && last.0 == title) {
                        Some(last) => last.2 = at + 1,
                        None => parts.push((title, at, at + 1)),
                    }
                }
            } else if files < all {
                parts.push((if files > 0 { pick("Pliki", "Files").into() } else { String::new() }, files, all));
            }
            for (title, from, to) in parts {
                if title.is_empty() {
                    plan.length += 8.0;
                } else {
                    let size = if plan.length > 0.0 { HEAD + 10.0 } else { HEAD };
                    plan.rows.push(Row { at: plan.length + size - HEAD, size: HEAD, title: Some(title), ..Row::default() });
                    plan.length += size;
                }
                let (least, height) = if to > files { (150.0, 164.0) } else if key.drives { (250.0, 82.0) } else { (196.0, 60.0) };
                plan.lay(from, to, Lay { columns: fit(width - 8.0, least, 8.0), height, gap: 8.0, left: 4.0, width: width - 8.0 });
            }
            plan.length += 8.0;
        }
        Mode::Icons => {
            plan.length = 14.0;
            let (least, height) = if key.drives { (150.0, 170.0) } else { (116.0, 132.0) };
            plan.lay(0, all, Lay { columns: fit(width - 28.0, least, 6.0), height, gap: 6.0, left: 14.0, width: width - 28.0 });
            plan.length += 14.0;
        }
        Mode::List => {
            (plan.length, plan.single) = (4.0, true);
            plan.lay(0, all, Lay { columns: 1, height: if key.mac { 29.0 } else { 37.0 }, gap: 1.0, left: 6.0, width: width - 12.0 });
            plan.length += 10.0;
        }
        Mode::Columns => {
            (plan.length, plan.single) = (8.0, true);
            plan.lay(0, all, Lay { columns: 1, height: 29.0, gap: 1.0, left: 8.0, width: width - 16.0 });
            plan.length += 8.0;
        }
        Mode::Gallery => {
            (plan.length, plan.wide) = (12.0, true);
            for at in 0..all {
                plan.rects.push((rect(plan.length, 10.0, 78.0, 66.0), at as u32));
                plan.rows.push(Row { at: plan.length, size: 78.0, from: at, to: at + 1, title: None });
                plan.length += 84.0;
            }
            plan.length += 6.0;
        }
    }
    plan
}

/* ---- jedna lista ---- */

pub(super) struct Pane {
    pub path: Rc<str>,
    /// Co jest otwarte w kolumnie obok.
    pub next: Option<String>,
    pub entries: List,
    pub plan: Plan,
    key: Option<Key>,
    /// Cała, razem z nagłówkami kolumn.
    pub whole: Rect,
    /// Samo miejsce na pozycje.
    pub area: Rect,
    /// Dokąd się przewija i gdzie stoi w tej klatce.
    pub to: f32,
    pub at: f32,
    quick: bool,
    grip: Option<f32>,
}

impl Pane {
    fn new(path: &str) -> Self {
        Pane { path: path.into(), next: None, entries: List::default(), plan: Plan::default(), key: None, whole: Rect::default(), area: Rect::default(), to: 0.0, at: 0.0, quick: true, grip: None }
    }
    pub fn id(&self) -> Id {
        Id::from("roll").of(&*self.path)
    }
    /// Ile widać wzdłuż przewijania.
    pub fn view(&self) -> f32 {
        if self.plan.wide { self.area.w } else { self.area.h }
    }
    pub fn far(&self) -> f32 {
        (self.plan.length - self.view()).max(0.0)
    }
    /// Miejsce okna we współrzędnych listy.
    pub fn spot(&self, p: Point) -> Point {
        let at = self.at;
        Point { x: p.x - self.area.x + if self.plan.wide { at } else { 0.0 }, y: p.y - self.area.y + if self.plan.wide { 0.0 } else { at } }
    }
    fn jump(&mut self, to: f32) {
        (self.to, self.quick) = (to.clamp(0.0, self.far()), true);
        self.at = self.to;
    }
    /// Nowy układ; pierwsza widoczna pozycja zostaje na swoim miejscu.
    fn fill(&mut self, entries: List, key: Key, clock: &Clock) {
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let row = (self.to > 0.0).then(|| self.plan.rows.get(self.plan.first_after(self.to))).flatten().filter(|row| row.title.is_none());
        let old = row.map(|row| (self.entries[row.from].path.clone(), row.at - self.to));
        let (width, height) = key.size;
        self.plan = plan(&entries, &key, width, clock);
        if self.plan.length > height && !self.plan.wide {
            self.plan = plan(&entries, &key, width - BAR, clock);
        }
        let same = Rc::ptr_eq(&self.entries, &entries);
        (self.entries, self.key) = (entries, Some(key));
        if let Some((at, off)) = old.and_then(|(path, off)| Some((self.entries.iter().position(|entry| entry.path == path)?, off))) {
            let to = self.plan.rows[self.plan.rects[at].1 as usize].at - off;
            if (to - self.to).abs() > 0.5 {
                self.jump(to);
            }
        }
        if !same || self.to > self.far() {
            self.to = self.to.clamp(0.0, self.far());
        }
    }
    fn reveal(&mut self, index: usize) {
        let Some((_, row)) = self.plan.rects.get(index) else { return };
        let row = *row as usize;
        let above = row.checked_sub(1).map(|above| &self.plan.rows[above]).filter(|above| above.title.is_some()).map_or(6.0, |above| above.size);
        let (start, end) = (self.plan.rows[row].at - above, self.plan.rows[row].at + self.plan.rows[row].size + 6.0);
        if start < self.to {
            self.jump(start);
        } else if end > self.to + self.view() {
            self.jump(end - self.view());
        }
    }
    /// Rzędy, które widać, a z `spare` także te tuż obok.
    pub fn rows(&self, spare: f32) -> impl Iterator<Item = &Row> {
        let end = self.at + self.view() + spare;
        self.plan.rows[self.plan.first_after(self.at - spare).min(self.plan.rows.len())..].iter().take_while(move |row| row.at < end)
    }

    /// Dokąd prowadzi strzałka z pozycji `index`; `None`, gdy w tę stronę nic nie ma.
    fn step(&self, index: Option<usize>, way: Way) -> Option<usize> {
        let last = self.entries.len().checked_sub(1)?;
        match way {
            Way::Home => return Some(0),
            Way::End => return Some(last),
            _ => {}
        }
        let Some(index) = index else { return Some(0) };
        let Plan { rows, rects, wide, single, .. } = &self.plan;
        let (here, row) = (rects[index].0, rects[index].1 as usize);
        if let Way::Left | Way::Right = way {
            return (*wide || !single).then(|| if way == Way::Left { index.saturating_sub(1) } else { last.min(index + 1) });
        }
        if *wide {
            return None;
        }
        let back = matches!(way, Way::Up | Way::PageUp);
        let far = if matches!(way, Way::PageUp | Way::PageDown) { self.view() * 0.9 } else { 0.0 };
        let mut to = row;
        let mut at = row;
        while let Some(next) = if back { at.checked_sub(1) } else { (at + 1 < rows.len()).then_some(at + 1) } {
            at = next;
            if rows[at].title.is_some() {
                continue;
            }
            if far > 0.0 && to != row && (rows[at].at - rows[row].at).abs() > far {
                break;
            }
            to = at;
            if far == 0.0 {
                break;
            }
        }
        if to == row {
            return Some(index);
        }
        let off = |at: usize| (rects[at].0.center().x - here.center().x).abs();
        (rows[to].from..rows[to].to).min_by(|a, b| off(*a).total_cmp(&off(*b)))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/* ---- wszystkie razem ---- */

#[derive(Default)]
pub(super) struct Panes {
    pub list: Vec<Pane>,
    shape: String,
    /// Który to już układ; nowy pojawia się łagodnie.
    pub turn: usize,
    /// Przewinięcie kolumn w bok.
    pub to: f32,
    pub at: f32,
    quick: bool,
    grip: Option<f32>,
    /// Miejsce na podgląd za kolumnami albo nad galerią.
    pub see: Option<Rect>,
    pub wide: f32,
}

/// Co robi wciśnięty wskaźnik.
pub(super) enum Pull {
    /// `late`: klik w zaznaczoną pozycję zmienia wybór dopiero po puszczeniu, bo może to być początek przeciągania.
    Item { path: String, late: Option<Late> },
    Lasso { view: Rc<str>, kept: Vec<String>, from: Point, last: Point, shown: bool, chosen: Vec<String>, since: f64 },
}

#[derive(Clone, Copy)]
pub(super) struct Late {
    ctrl: bool,
    alone: bool,
}

/// O ile przewinąć listę w jednej sześćdziesiątej sekundy, gdy wskaźnik jest przy jej krawędzi.
pub(super) fn edge(at: f32, low: f32, high: f32) -> f32 {
    if at < low + 34.0 { ((at - low - 34.0) / 3.0).max(-18.0) } else if at > high - 34.0 { ((at - high + 34.0) / 3.0).min(18.0) } else { 0.0 }
}

impl Window {
    pub(super) fn active(&self) -> Option<&Pane> {
        self.panes.list.iter().find(|pane| same(&pane.path, &self.path))
    }
    pub(super) fn active_mut(&mut self) -> Option<&mut Pane> {
        let path = self.path.clone();
        self.panes.list.iter_mut().find(|pane| same(&pane.path, &path))
    }
    pub(super) fn where_at(&self) -> f32 {
        self.active().map_or(0.0, |pane| pane.to)
    }

    /// Uzgadnia listy ze stanem; to, co się nie zmieniło, zostaje na miejscu.
    pub(super) fn arrange(&mut self, room: &Room, cx: &mut Cx) {
        if self.path.is_empty() {
            return;
        }
        let fresh = std::mem::take(&mut self.fresh);
        let (kind, paths, main) = (self.mode(), self.shown(), room.main);
        let shape = format!("{} {kind:?} {} {}", self.mac, self.find.is_some(), if kind == Mode::Columns { &self.root } else { &paths[0] }.to_lowercase());
        if shape != self.panes.shape {
            self.panes = Panes { shape, turn: self.panes.turn + 1, quick: true, ..Panes::default() };
        }
        let mut list = std::mem::take(&mut self.panes.list);
        let mut added = false;
        // Kolumny, których już nie ma, znikają; reszta zostaje razem z przewinięciem.
        let mut now: Vec<Pane> = Vec::with_capacity(paths.len());
        for path in &paths {
            let old = list.iter().position(|pane| same(&pane.path, path)).map(|at| list.swap_remove(at));
            added |= old.is_none();
            if old.is_none() && !self.is_known(path) && !same(path, &self.path) {
                self.show(path, cx);
            }
            now.push(Pane { path: path.as_str().into(), ..old.unwrap_or_else(|| Pane::new(path)) });
        }
        // Miejsca na ekranie.
        self.panes.see = None;
        self.panes.wide = main.w;
        match kind {
            Mode::Columns => {
                let small = cx.size.w < 900.0;
                let (each, see): (f32, f32) = if small { (180.0, 220.0) } else { (226.0, 260.0) };
                let columns = each * now.len() as f32;
                let see = see.max(main.w - columns);
                self.panes.wide = columns + see;
                let deep = main.h - if self.panes.wide > main.w + 0.5 { BAR } else { 0.0 };
                self.panes.to = self.panes.to.clamp(0.0, self.panes.wide - main.w);
                if added || fresh {
                    self.panes.to = self.panes.wide - main.w;
                }
                let how = if std::mem::take(&mut self.panes.quick) || self.panes.grip.is_some() { AT_ONCE } else { over(300.0, OUT) };
                self.panes.at = cx.ease(("across", self.panes.turn), self.panes.to, how).round();
                let left = main.x - self.panes.at;
                for (at, pane) in now.iter_mut().enumerate() {
                    pane.whole = rect(left + each * at as f32, main.y, each, deep);
                    pane.area = rect(pane.whole.x, main.y, each - 1.0, deep);
                }
                self.panes.see = Some(rect(left + columns, main.y, see, deep));
            }
            Mode::Gallery => {
                let strip = rect(main.x, main.bottom() - STRIP, main.w, STRIP);
                (now[0].whole, now[0].area) = (strip, rect(strip.x, strip.y + 1.0, strip.w, STRIP - 1.0));
                self.panes.see = Some(rect(main.x, main.y, main.w, (main.h - STRIP).max(0.0)));
            }
            _ => {
                let heads = if kind == Mode::List { HEADS } else { 0.0 };
                (now[0].whole, now[0].area) = (main, rect(main.x, main.y + heads, main.w, (main.h - heads).max(0.0)));
            }
        }
        let landing = if self.is_known(&self.path) { self.road.landing.take() } else { None };
        let days = (self.order_of(&self.path).0 == Some(Sort::Changed)).then(|| self.clock.today().days());
        for (at, pane) in now.iter_mut().enumerate() {
            pane.next = paths.get(at + 1).cloned();
            let entries = self.entries_of(&pane.path);
            let key = Key { entries: Rc::as_ptr(&entries), kind, size: (pane.area.w, pane.view_of(kind)), mac: self.mac, drives: self.is_drives(), days: days.filter(|_| kind == Mode::Grid), english: words::english() };
            pane.fill(entries, key, &self.clock);
            if let (Some(Landing::At(to)), true) = (landing, same(&pane.path, &self.path)) {
                pane.jump(to);
            }
        }
        self.panes.list = now;
        self.reveal |= landing.map_or(fresh, |landing| landing == Landing::Chosen);
        if std::mem::take(&mut self.reveal) {
            let cursor = self.choice.cursor.clone();
            if let Some(pane) = self.active_mut() {
                let at = pane.entries.iter().position(|entry| Some(&entry.path) == cursor.as_ref());
                at.into_iter().for_each(|at| pane.reveal(at));
            }
        }
        for pane in &mut self.panes.list {
            let how = if std::mem::take(&mut pane.quick) || pane.grip.is_some() { AT_ONCE } else { SLIDE };
            pane.at = cx.ease(pane.id().of("at"), pane.to, how).round();
        }
        if fresh && cx.focus_id().is_none() {
            cx.focus(LIST);
        }
        self.watch();
    }

    /* ---- przewijanie ---- */

    pub(super) fn roll(&mut self, view: &str, roll: Roll, cx: &mut Cx) {
        self.scrolled(cx);
        let columns = self.mode() == Mode::Columns;
        if let (Roll::Turn(by), true, true) = (&roll, columns, cx.mods.shift) {
            self.panes.to -= by * STEP;
            return cx.redraw();
        }
        let Some(pane) = self.panes.list.iter_mut().find(|pane| &*pane.path == view) else { return };
        match roll {
            Roll::Turn(by) => pane.to -= by * STEP,
            Roll::Bar(Drag::Down { .. }) => pane.grip = Some(pane.to),
            Roll::Bar(Drag::Move { dx, dy, .. }) => {
                if let Some(from) = pane.grip {
                    let room = pane.view() - thumb(pane.view(), pane.plan.length);
                    pane.to = from + if pane.plan.wide { dx } else { dy } * pane.far() / room.max(1.0);
                }
            }
            Roll::Bar(_) => pane.grip = None,
        }
        pane.to = pane.to.clamp(0.0, pane.far());
        cx.redraw();
    }
    /// Pasek pod kolumnami.
    pub(super) fn across(&mut self, drag: Drag, seen: f32) {
        let panes = &mut self.panes;
        match drag {
            Drag::Down { .. } => panes.grip = Some(panes.to),
            Drag::Move { dx, .. } => {
                if let Some(from) = panes.grip {
                    let far = panes.wide - seen;
                    panes.to = (from + dx * far / (seen - thumb(seen, panes.wide)).max(1.0)).clamp(0.0, far.max(0.0));
                }
            }
            _ => panes.grip = None,
        }
    }
    pub(super) fn push_list(&mut self, view: &str, by: f32) {
        if let Some(pane) = self.panes.list.iter_mut().find(|pane| &*pane.path == view) {
            pane.jump(pane.to + by);
        }
    }

    /* ---- mysz ---- */

    /// Klik w kolumnie obok przenosi tam klawiaturę i wybór.
    fn enter(&mut self, view: &str, select: Option<Vec<String>>, cx: &mut Cx) {
        cx.focus_unseen(LIST);
        if view == self.path {
            if let Some(select) = select {
                self.choose(select, cx);
            }
            return;
        }
        self.go(view, Goal { select: Some(select.unwrap_or_default()), root: Some(self.root.clone()), to: None }, cx);
    }
    pub(super) fn enter_list(&mut self, cx: &mut Cx) {
        if cx.focused(self.search.id()) {
            cx.focus(LIST);
            self.reveal = true;
        }
    }

    pub(super) fn item_drag(&mut self, view: &str, entry: &Rc<Entry>, drag: Drag, cx: &mut Cx) {
        match drag {
            Drag::Down { .. } => {
                self.rename_at = None;
                let Mods { ctrl, shift, .. } = cx.mods;
                let mine = view == self.path;
                let chosen = mine && self.choice.set.contains(&entry.path);
                let mut late = None;
                if !mine {
                    self.enter(view, Some(vec![entry.path.clone()]), cx);
                } else if chosen && !shift {
                    late = Some(Late { ctrl, alone: self.choice.set.len() == 1 });
                } else {
                    let entries = self.entries();
                    if let Some(at) = entries.iter().position(|each| each.path == entry.path) {
                        self.pick(&entries, at, ctrl, shift, cx);
                    }
                }
                cx.focus_unseen(LIST);
                self.pull = Some(Pull::Item { path: entry.path.clone(), late });
            }
            Drag::Move { dx, dy, .. } if dx.hypot(dy) > 4.0 => {
                if matches!(self.pull.take(), Some(Pull::Item { path, .. }) if path == entry.path) {
                    self.drag_out(entry, cx);
                }
            }
            Drag::Up { moved: true } | Drag::Lost => self.pull = None,
            _ => {}
        }
    }
    /// Klik, w którym wskaźnik nie odjechał. Bez wciśnięcia przyszedł z czytnika ekranu.
    pub(super) fn item_click(&mut self, view: &str, entry: &Rc<Entry>, name: bool, cx: &mut Cx) {
        let late = match self.pull.take() {
            Some(Pull::Item { path, late }) if path == entry.path => late,
            _ => return self.enter(view, Some(vec![entry.path.clone()]), cx),
        };
        let Some(Late { ctrl, alone }) = late else { return };
        let entries = self.entries();
        let Some(at) = entries.iter().position(|each| each.path == entry.path) else { return };
        self.pick(&entries, at, ctrl, false, cx);
        // Drugi klik w nazwę to zmiana nazwy, o ile nie jest to początek dwukliku i do tego czasu nic innego nie zostało wybrane.
        if alone && !ctrl && name {
            self.rename_at = Some((entry.path.clone(), self.hand, cx.now + 550.0));
        }
    }
    pub(super) fn item_double(&mut self, entry: &Rc<Entry>, cx: &mut Cx) {
        (self.rename_at, self.pull) = (None, None);
        if !cx.mods.ctrl && !cx.mods.shift {
            self.open(std::slice::from_ref(entry), cx);
        }
    }
    pub(super) fn item_context(&mut self, view: &str, entry: &Rc<Entry>, cx: &mut Cx) {
        self.rename_at = None;
        cx.focus_unseen(LIST);
        if view != self.path || !self.choice.set.contains(&entry.path) {
            self.enter(view, Some(vec![entry.path.clone()]), cx);
        }
        self.menu_at(cx.pointer.unwrap_or_default(), cx);
    }
    pub(super) fn blank_context(&mut self, view: &str, cx: &mut Cx) {
        self.enter(view, (!cx.mods.ctrl && !cx.mods.shift).then(Vec::new), cx);
        self.menu_at(cx.pointer.unwrap_or_default(), cx);
    }

    /// Zaznaczanie prostokątem od pustego miejsca.
    pub(super) fn blank_drag(&mut self, view: &Rc<str>, drag: Drag, cx: &mut Cx) {
        match drag {
            Drag::Down { .. } => {
                self.rename_at = None;
                let more = cx.mods.ctrl || cx.mods.shift;
                self.enter(view, (!more).then(Vec::new), cx);
                let p = cx.pointer.unwrap_or_default();
                let Some(pane) = self.panes.list.iter().find(|pane| pane.path == *view).filter(|pane| !pane.entries.is_empty()) else { return };
                let kept = if more { self.chosen().iter().map(|entry| entry.path.clone()).collect() } else { Vec::new() };
                self.pull = Some(Pull::Lasso { view: view.clone(), kept, from: pane.spot(p), last: p, shown: false, chosen: Vec::new(), since: cx.now });
            }
            Drag::Move { .. } => {
                if let Some(Pull::Lasso { last, .. }) = &mut self.pull {
                    *last = cx.pointer.unwrap_or(*last);
                    self.lasso(cx);
                }
            }
            Drag::Up { .. } | Drag::Lost => self.pull = None,
        }
    }
    /// Prostokąt we współrzędnych listy, o ile już go widać.
    pub(super) fn lasso_box(&self, pane: &Pane) -> Option<Rect> {
        let Some(Pull::Lasso { view, from, last, shown: true, .. }) = &self.pull else { return None };
        let to = pane.spot(*last);
        (*view == pane.path).then(|| rect(from.x.min(to.x), from.y.min(to.y), (from.x - to.x).abs(), (from.y - to.y).abs()))
    }
    fn lasso(&mut self, cx: &mut Cx) {
        let Some(Pull::Lasso { view, kept, from, last, shown, chosen, .. }) = &mut self.pull else { return };
        let Some(pane) = self.panes.list.iter().find(|pane| pane.path == *view) else { return };
        let to = pane.spot(*last);
        *shown |= (from.x - to.x).abs() >= 5.0 || (from.y - to.y).abs() >= 5.0;
        if !*shown {
            return;
        }
        let r = rect(from.x.min(to.x), from.y.min(to.y), (from.x - to.x).abs(), (from.y - to.y).abs());
        let mut paths = kept.clone();
        paths.extend(pane.plan.inside(r).map(|at| pane.entries[at].path.clone()).filter(|path| !kept.contains(path)));
        if paths != *chosen {
            chosen.clone_from(&paths);
            self.choose(paths, cx);
        }
    }
    /// Przy krawędzi lista sama się przewija.
    pub(super) fn lasso_tick(&mut self, cx: &mut Cx) {
        let Some(Pull::Lasso { view, last, shown: true, since, .. }) = &mut self.pull else { return };
        let Some(pane) = self.panes.list.iter_mut().find(|pane| pane.path == *view) else { return };
        let by = if pane.plan.wide { edge(last.x, pane.area.x, pane.area.right()) } else { edge(last.y, pane.area.y, pane.area.bottom()) };
        let past = ((cx.now - *since) as f32 / 16.7).min(3.0);
        *since = cx.now;
        let to = (pane.to + by * past).clamp(0.0, pane.far());
        if by != 0.0 && to != pane.to {
            pane.jump(to);
            cx.soon();
            self.lasso(cx);
        }
    }

    /* ---- klawiatura ---- */

    /// Strzałki, Home, End i strony. W kolumnach w prawo wchodzi się do folderu, a w lewo z niego wychodzi.
    pub(super) fn press(&mut self, way: Way, mods: Mods, cx: &mut Cx) {
        self.arrange(&self.room(cx), cx);
        let columns = self.mode() == Mode::Columns;
        if columns && way == Way::Right {
            let inside = self.chain().pop().filter(|inside| !same(inside, &self.path) && self.is_known(inside));
            if let Some(inside) = inside {
                let first = self.entries_of(&inside).first().map(|entry| entry.path.clone());
                self.go(&inside, Goal { select: Some(first.into_iter().collect()), root: Some(self.root.clone()), to: None }, cx);
            }
            return;
        }
        if columns && way == Way::Left {
            if !same(&self.path, &self.root) {
                self.up(cx);
            }
            return;
        }
        let Some(pane) = self.active() else { return };
        let entries = pane.entries.clone();
        let index = entries.iter().position(|entry| Some(&entry.path) == self.choice.cursor.as_ref());
        let Some(to) = pane.step(index, way) else { return };
        if mods.ctrl && !mods.shift {
            self.move_cursor(&entries[to].path.clone(), cx);
        } else {
            self.pick(&entries, to, false, mods.shift, cx);
        }
        self.reveal = true;
    }
}

impl Pane {
    fn view_of(&self, kind: Mode) -> f32 {
        if kind == Mode::Gallery { self.area.w } else { self.area.h }
    }
}

pub(super) fn thumb(seen: f32, all: f32) -> f32 {
    (seen * seen / all.max(1.0)).clamp(24.0_f32.min(seen), seen.max(0.0))
}
