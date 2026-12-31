//! Start: konto i foldery z boku, szukanie i programy. W wyspie wyrasta z pigułki i jest ułożony inaczej:
//! szukanie z guzikami u góry, wszystko w kafelkach, a na dole miejsce na pigułkę.

mod side;

use crate::{
    dock::{stands, Group, Pin},
    find::{
        icons, lens,
        list::{self, section, waiting, Best, Does, Image, Item, Kind, List, Pressed, Section, Shape},
        App, File, Finder,
    },
    launchpad::Slot,
    popup::{Frame, Popup},
    theme, Tell,
};
use canvas::{
    field::{Field, Input, Style, Told},
    geom::{pt, rect, Edges, Point, Rect},
    gfx::{Paint, Picture},
    color::{black, CLEAR},
    node::{blank, icon, row, stack, text, Id, Node, Ring, Role},
    stage::{Cx, Key, View},
    text::Type,
};
use serde_json::Value;
use words::pick;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// To, o co proszą też inne listy: otwarcie, menu, pliki, programy i zamknięcie.
    Find(crate::find::Act),
    /// Zasilanie komputera (`power`).
    Power(Power),
    /// Nazwa i zdjęcie konta (`user`); odpowiedź przychodzi do `user`.
    User,
    /// Ostatnio otwierane pliki (`recent_files`); odpowiedź przychodzi do `recent`.
    Recent,
    /// Otwarte programy (`groups`); odpowiedź przychodzi do `groups`. Tylko w wyspie.
    Groups,
    /// Grupy z Launchpada (`launchpad_state`); odpowiedź przychodzi do `slots`. Tylko w wyspie.
    Launchpad,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Say(Input),
    List(list::Msg),
    Focus,
    /// Guzik z bocznego panelu.
    Open(usize),
    Power(Power),
    Letter(String),
}

/// Nazwa guzika zasilania w oknie, dla prób i obrazków.
pub fn power(power: Power) -> Id {
    side::power_id(power)
}

struct Folder {
    name: String,
    items: Vec<String>,
}

pub struct Start {
    tell: Tell<Act>,
    frame: Frame,
    field: Field,
    finder: Finder,
    list: List,
    recent: Vec<File>,
    running: Vec<Group>,
    folders: Vec<Folder>,
    /// Otwarta grupa: jej pierwszy program, bo nazwy grup się powtarzają.
    inside: Option<String>,
    /// Start wyrósł z pigułki.
    island: bool,
    user: (String, Option<Picture>),
    /// Guzik, który czeka na drugie kliknięcie, i od kiedy.
    armed: Option<(Power, f64)>,
    letters: Vec<String>,
}

const LIST: &str = "programy";

fn letter_of(app: &App) -> String {
    match app.name.trim().chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().collect(),
        _ => "#".into(),
    }
}

fn hint() -> &'static str {
    pick("Szukaj aplikacji, plików i ustawień", "Search apps, files and settings")
}

impl Start {
    pub fn new(tell: Tell<Act>) -> Self {
        let mut start = Start {
            tell, frame: Frame::default(), field: Field::new().named("szukaj").most(300), finder: Finder::default(), list: List::new(LIST), recent: Vec::new(), running: Vec::new(), folders: Vec::new(), inside: None,
            island: theme::look().style.bar.island, user: Default::default(), armed: None, letters: Vec::new(),
        };
        start.home(0.0);
        start
    }

    fn told(&self) -> impl Fn(crate::find::Act) {
        let tell = self.tell.clone();
        move |act| tell(Act::Find(act))
    }

    /* ---- co mówi program ---- */

    /// Programy z menu Start (`list_apps`).
    pub fn apps(&mut self, apps: Vec<App>, cx: &mut Cx) {
        if self.finder.set_apps(apps) {
            self.news(cx);
        }
    }
    /// Ile programów już zna.
    pub fn programs(&self) -> usize {
        self.finder.apps().len()
    }
    /// Ostatnio otwierane pliki (`recent_files`).
    pub fn recent(&mut self, files: Vec<File>, cx: &mut Cx) {
        if self.recent != files {
            self.recent = files;
            self.news(cx);
        }
    }
    /// Pliki znalezione dla zapytania z `Act::Files` (`find_files`).
    pub fn files(&mut self, query: &str, files: Vec<File>, cx: &mut Cx) {
        if self.finder.set_files(query, files) {
            self.results(false, cx.now);
            cx.redraw();
        }
    }
    /// Otwarte programy (`groups`).
    pub fn groups(&mut self, groups: Vec<Group>, cx: &mut Cx) {
        let same = self.running.len() == groups.len() && self.running.iter().zip(&groups).all(|(a, b)| a.target == b.target);
        if !same {
            self.running = groups;
            self.news(cx);
        }
    }
    /// Układ Launchpada (`slots` z `launchpad_state`).
    pub fn slots(&mut self, slots: Vec<Slot>, cx: &mut Cx) {
        self.folders = slots.into_iter().filter_map(|slot| match slot {
            Slot::Folder { name, items } => Some(Folder { name, items }),
            Slot::App { .. } => None,
        }).collect();
        self.news(cx);
    }
    /// Asystent: `assistant` z `center_state` i `problem` z `agent_state`.
    pub fn assistant(&mut self, on: bool, problem: Option<&Value>) {
        self.finder.set_assistant(on, problem);
    }
    /// Konto (`user`): nazwa i zdjęcie.
    pub fn user(&mut self, name: String, picture: Option<Picture>, cx: &mut Cx) {
        self.user = (name, picture);
        cx.redraw();
    }

    /// Coś doszło. Wyniki szukania stoją, bo zmienia je tylko pisanie.
    fn news(&mut self, cx: &mut Cx) {
        if self.finder.query().is_empty() {
            self.home(cx.now);
        }
        cx.redraw();
    }

    fn refresh(&mut self, cx: &Cx) {
        self.finder.refresh(cx, &self.told());
        (self.tell)(Act::Recent);
        if self.island {
            (self.tell)(Act::Groups);
            (self.tell)(Act::Launchpad);
        }
    }

    /* ---- zanim się coś wpisze ---- */

    fn often(&self, most: usize) -> Vec<&App> {
        let mut often: Vec<&App> = self.finder.apps().iter().filter(|app| app.used > 0).collect();
        often.sort_by_key(|app| std::cmp::Reverse(app.used));
        often.truncate(most);
        often
    }

    fn home(&mut self, now: f64) {
        let sections = if self.island { self.tiles() } else { self.columns() };
        self.list.show(sections, Best::None, now);
    }

    fn files_part(&self, most: usize) -> Section {
        let files = self.recent.iter().take(most).map(|file| Item { place: String::new(), ..file.item() }).collect();
        section(pick("Ostatnie pliki", "Recent files"), Kind::Columns, files)
    }

    fn columns(&mut self) -> Vec<Section> {
        let mut letters: Vec<(String, Vec<Item>)> = Vec::new();
        for app in self.finder.apps() {
            let letter = letter_of(app);
            match letters.iter_mut().find(|one| one.0 == letter) {
                Some(one) => one.1.push(app.item()),
                None => letters.push((letter, vec![app.item()])),
            }
        }
        let title = if letters.is_empty() { waiting() } else { pick("Wszystkie aplikacje", "All apps") };
        let often = self.often(12).into_iter().map(App::item).collect();
        let mut all = vec![section(pick("Często używane", "Often used"), Kind::Tiles, often), self.files_part(6), section(title, Kind::Title, Vec::new())];
        self.letters = letters.iter().map(|one| one.0.clone()).collect();
        all.extend(letters.into_iter().map(|(letter, items)| section(letter, Kind::Columns, items)));
        all
    }

    /// W wyspie wszystko jest kafelkami, a otwarte programy mają kropkę.
    fn tiles(&mut self) -> Vec<Section> {
        let alive = |app: &App| {
            let pin = Pin { name: String::new(), target: app.target.clone(), also: Vec::new() };
            Item { runs: self.running.iter().any(|group| stands(&pin, group)), ..app.item() }
        };
        let known = |target: &String| self.finder.apps().iter().find(|app| app.target == *target);
        let groups: Vec<(&Folder, Vec<App>)> = self.folders.iter().map(|folder| (folder, folder.items.iter().filter_map(known).cloned().collect())).filter(|(_, apps): &(_, Vec<App>)| apps.len() > 1).collect();
        if let Some((folder, apps)) = groups.iter().find(|(folder, _)| self.inside.is_some() && folder.items.first() == self.inside.as_ref()) {
            return vec![section(folder.name.as_str(), Kind::Back, Vec::new()), section("", Kind::Tiles, apps.iter().map(alive).collect())];
        }
        let bunches: Vec<Item> = groups.into_iter().map(|(folder, apps)| {
            let key = folder.items[0].clone();
            let shown: Vec<&str> = apps.iter().take(4).map(|app| app.target.as_str()).collect();
            Item {
                name: folder.name.clone(), target: format!("group:{key}:{}:{}", folder.name, shown.join(",")), runs: apps.iter().any(|app| alive(app).runs), fixed: true, does: Does::Enter(Some(key)),
                icon: Image::Bunch(apps), ..Item::default()
            }
        }).collect();
        let often = self.often(14usize.saturating_sub(bunches.len()).max(7)).into_iter().map(alive).chain(bunches).collect();
        let all: Vec<Item> = self.finder.apps().iter().map(alive).collect();
        let rest = if all.is_empty() { section(waiting(), Kind::Title, all) } else { section(pick("Wszystkie aplikacje", "All apps"), Kind::Tiles, all) };
        self.inside = None;
        vec![section(pick("Często używane", "Often used"), Kind::Tiles, often), self.files_part(4), rest]
    }

    fn enter(&mut self, key: Option<String>, cx: &mut Cx) {
        let goes = key.is_some();
        self.inside = key;
        self.home(cx.now);
        self.list.jump(0.0);
        if goes {
            self.list.arrive(cx.now);
        }
    }

    /* ---- wyniki ---- */

    fn results(&mut self, fresh: bool, now: f64) {
        if fresh {
            self.list.forget();
        }
        let groups = self.finder.groups();
        self.list.show(vec![
            section(pick("Wynik", "Result"), Kind::Rows, groups.sums),
            section(pick("Aplikacje", "Apps"), Kind::Rows, groups.apps),
            section(pick("Ustawienia", "Settings"), Kind::Rows, groups.pages),
            section(pick("Pliki i foldery", "Files and folders"), Kind::Rows, groups.files),
            section(pick("Więcej", "More"), Kind::Rows, groups.more),
        ], Best::First, now);
        if fresh {
            self.list.jump(0.0);
        }
    }

    fn typed(&mut self, cx: &mut Cx) {
        let query = self.field.text().trim().to_owned();
        self.finder.typed(&query, cx);
        if query.is_empty() { self.home(cx.now) } else { self.results(true, cx.now) }
        cx.redraw();
    }

    fn after(&mut self, does: Option<Does>, cx: &mut Cx) {
        if let Some(Does::Enter(key)) = does {
            self.enter(key, cx);
        }
    }

    fn search(&mut self, cx: &mut Cx, r: Rect, side: f32) -> Node<Msg> {
        let theme = theme::now();
        let style = Style { look: Type { size: 15.0, ..Type::default() }, hint: hint().into(), faint: theme.muted, ..Style::default() };
        let field = self.field.node(cx, &style, Msg::Say).flex().ring(Ring::Off).role(Role::Input, hint());
        row([icon(lens(), side).opacity(0.8), field]).gap(10.0).pad(Edges::css(0.0, 16.0, 0.0, 16.0)).id("pole").at(r.x, r.y).size(r.w, r.h).round(r.h / 2.0).fill(theme.raised).click(Msg::Focus)
    }

    /// Skoki do litery przy długiej liście aplikacji.
    fn strip(&self, cx: &mut Cx, r: Rect) -> Node<Msg> {
        let theme = theme::now();
        let each = 18f32.min((r.h - 20.0) / self.letters.len().max(1) as f32);
        let top = 10.0 + (r.h - 20.0 - each * self.letters.len() as f32) / 2.0;
        let kids = self.letters.iter().enumerate().map(|(n, letter)| {
            let id = Id::from(("litera", letter.as_str()));
            let near = cx.hovered(id);
            let words = text(letter.as_str()).font(10.5, 600).line(10.5).ink(if near { theme.text } else { theme.muted });
            stack([words]).at(0.0, top + n as f32 * each).size(24.0, each).round(6.0).when(near, |node| node.fill(theme.raised)).id(id).click(Msg::Letter(letter.clone()))
        });
        blank().at(r.x, r.y).size(r.w, r.h).kids(kids)
    }
}

impl View for Start {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let tell = self.told();
        let island = theme::look().style.bar.island;
        if self.island != island {
            self.island = island;
            self.news(cx);
            self.refresh(cx);
        }
        self.finder.tick(cx, &tell);
        if self.armed.is_some_and(|(power, _)| !cx.focused(side::power_id(power))) {
            self.armed = None;
        }
        let (w, h) = (cx.size.w - 2.0 * crate::popup::ROOM.0 - 2.0, cx.size.h - 2.0 * crate::popup::ROOM.1 - 2.0);
        let inside = if island { self.grown(cx, w, h) } else { self.flat(cx, w, h) };
        self.frame.node(cx, vec![blank().size(w, h).kids(inside)])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let tell = self.told();
        match message {
            Msg::Say(input) => {
                if self.field.take(input, cx) == Told::Changed {
                    self.typed(cx);
                }
                return;
            }
            Msg::List(message) => {
                let does = self.list.update(message, cx, &tell);
                self.after(does, cx);
            }
            Msg::Focus => {}
            Msg::Open(at) => return tell(crate::find::Act::Open(side::LINKS[at].target.into())),
            Msg::Power(power) => return self.power(power, cx),
            Msg::Letter(letter) => self.list.leap(&letter),
        }
        self.field.focus(cx);
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let tell = self.told();
        let (pressed, does) = self.list.key(&key, &mut self.field, cx, &tell);
        if pressed == Pressed::Cleared {
            self.typed(cx);
        }
        self.after(does, cx);
        pressed != Pressed::Nothing
    }

    fn moved(&mut self, at: Option<Point>, cx: &mut Cx) -> bool {
        self.list.moved(at, cx)
    }

    fn focus(&mut self, has: bool, _: &mut Cx) {
        if !has {
            self.armed = None;
        }
    }

    fn focused(&mut self, id: Id, cx: &mut Cx) {
        self.list.focused(id, cx);
    }
}

impl Popup for Start {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn opened(&mut self, cx: &mut Cx) {
        icons::again();
        (self.armed, self.inside) = (None, None);
        self.field.set("");
        self.list.forget();
        self.typed(cx);
        self.list.arrive(cx.now);
        self.list.jump(0.0);
        self.field.focus(cx);
        self.refresh(cx);
        (self.tell)(Act::User);
    }
}

impl Start {
    fn flat(&mut self, cx: &mut Cx, w: f32, h: f32) -> Vec<Node<Msg>> {
        const NAV: f32 = 178.0;
        let left = NAV + 12.0;
        let field = self.search(cx, rect(left, 14.0, w - left - 14.0, 44.0), 18.0);
        let home = self.finder.query().is_empty();
        let strip = home.then(|| self.strip(cx, rect(w - 24.0, 58.0, 24.0, h - 58.0)));
        let shape = Shape { pad: Edges::css(0.0, 2.0, 14.0, 0.0), ..Shape::default() };
        let list = self.list.node(cx, w - left - if home { 24.0 } else { 0.0 }, h - 58.0, &shape).map(Msg::List).at(left, 58.0);
        let mut kids = vec![field, list];
        kids.extend(strip);
        kids.push(self.nav(cx, NAV, h));
        kids
    }

    fn grown(&mut self, cx: &mut Cx, w: f32, h: f32) -> Vec<Node<Msg>> {
        const TOP: f32 = 70.0;
        const PILL: f32 = 54.0;
        let field = self.search(cx, rect(12.0, 12.0, w - 12.0 - 8.0 * 36.0 - 22.0, 48.0), 20.0);
        let small = Edges::css(12.0, 10.0, 4.0, 10.0);
        let shape = Shape { pad: Edges::css(0.0, 12.0, 22.0, 12.0), head: small, title: small, calm: true, columns: 7, icon: 46.0, gap: 7.0, tile: Edges::css(10.0, 4.0, 13.0, 4.0), flat: true, ..Shape::default() };
        let high = h - TOP - PILL;
        let fade = Paint::Linear { from: pt(0.5, 0.0), to: pt(0.5, 1.0), stops: vec![(0.0, CLEAR), (8.0 / high, black(1.0)), (1.0 - 26.0 / high, black(1.0)), (1.0, CLEAR)] };
        let list = self.list.node(cx, w, high, &shape).map(Msg::List).mask(fade).at(0.0, TOP).layer();
        let mut kids = vec![field, list];
        kids.extend(self.round(cx, w));
        kids.push(self.stack(cx, w, h));
        kids
    }
}

#[cfg(test)]
mod tests;
