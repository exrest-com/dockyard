//! Wybór aplikacji na półkę. Stoi nad półką także wtedy, gdy pasek jest u góry.

use crate::{
    dock::Pin,
    find::{icons, keys, order, plain, App},
    popup::{Frame, Popup, ROOM},
    theme, Tell,
};
use canvas::{
    curve::{over, Curve, OUT, PLAIN},
    field::{Field, Input, Style, Told},
    geom::{pt, Edges, Point},
    node::{blank, column, row, text, Drag, Id, Node, Place, Ring, Role},
    stage::{Cx, Key, View},
    text::{Align, Type},
};
use std::collections::HashSet;
use words::{pick, say};

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Lista programów (`list_apps`); odpowiedź przychodzi do `apps`.
    Apps,
    /// Co jest na półce (`items`); odpowiedź przychodzi do `items`, tak samo jak późniejsze zmiany.
    Items,
    /// Dodaje program na półkę albo go z niej zdejmuje (`toggle_app`). Błąd przychodzi do `refused`.
    Toggle { name: String, target: String },
    /// `close_popup`
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Say(Input),
    Toggle(usize),
    Focus,
    Wheel(f32),
    Bar(Drag),
}

struct Row {
    app: App,
    key: String,
}

enum Note {
    None,
    Loading,
    /// Nic nie pasuje do tego, co wpisano.
    Nothing(String),
    Lost(String),
    Refused(String),
}

pub struct Picker {
    tell: Tell<Act>,
    frame: Frame,
    field: Field,
    rows: Vec<Row>,
    /// Pasujące do zapytania.
    seen: Vec<usize>,
    /// Miejsce w `seen`.
    current: Option<usize>,
    pinned: HashSet<String>,
    note: Note,
    to: f32,
    glide: bool,
    y: f32,
    high: f32,
    grip: Option<f32>,
}

const ROW: f32 = 40.0;
const LIST: &str = "aplikacje";

impl Picker {
    pub fn new(tell: Tell<Act>) -> Self {
        Picker { tell, frame: Frame::default(), field: Field::new().named("szukaj").most(300), rows: Vec::new(), seen: Vec::new(), current: None, pinned: HashSet::new(), note: Note::Loading, to: 0.0, glide: false, y: 0.0, high: 0.0, grip: None }
    }

    /// Programy z menu Start (`list_apps`) albo powód, dla którego ich nie ma.
    pub fn apps(&mut self, apps: Result<Vec<App>, String>, cx: &mut Cx) {
        match apps {
            Ok(mut apps) => {
                apps.sort_by_cached_key(|app| order(&app.name));
                self.rows = apps.into_iter().map(|app| Row { key: plain(&app.name), app }).collect();
                self.filter();
            }
            Err(why) if self.rows.is_empty() => self.note = Note::Lost(why),
            Err(_) => {}
        }
        cx.redraw();
    }
    /// To, co stoi na półce (`items`).
    pub fn items(&mut self, items: &[Pin], cx: &mut Cx) {
        self.pinned = items.iter().map(|item| item.target.clone()).collect();
        cx.redraw();
    }
    /// Programu nie dało się dodać albo zdjąć.
    pub fn refused(&mut self, why: String, cx: &mut Cx) {
        self.note = Note::Refused(why);
        cx.redraw();
    }

    fn filter(&mut self) {
        let asked = plain(self.field.text());
        let words: Vec<&str> = asked.split_whitespace().collect();
        self.seen = (0..self.rows.len()).filter(|n| words.iter().all(|word| self.rows[*n].key.contains(word))).collect();
        self.current = (!self.seen.is_empty()).then_some(0);
        self.note = if self.seen.is_empty() { Note::Nothing(self.field.text().trim().to_owned()) } else { Note::None };
        self.jump(0.0);
    }

    fn jump(&mut self, y: f32) {
        (self.to, self.glide) = (y, false);
    }
    fn tall(&self) -> f32 {
        self.seen.len() as f32 * ROW + 6.0
    }
    fn far(&self) -> f32 {
        (self.tall() - self.high).max(0.0)
    }
    fn thumb(&self) -> f32 {
        (self.high * self.high / self.tall().max(1.0)).max(24.0).min(self.high)
    }

    fn step(&mut self, by: isize) {
        let Some(last) = self.seen.len().checked_sub(1) else { return };
        let at = self.current.map_or(0, |at| at.saturating_add_signed(by).min(last));
        self.current = Some(at);
        let y = at as f32 * ROW;
        let to = self.to.min(self.far());
        self.jump(if y < to { y } else { to.max(y + ROW - self.high) });
    }

    fn toggle(&self, at: usize) {
        let App { name, target, .. } = &self.rows[at].app;
        (self.tell)(Act::Toggle { name: name.clone(), target: target.clone() });
    }

    fn words(&self) -> Option<String> {
        Some(match &self.note {
            Note::None => return None,
            Note::Loading => pick("Wczytuję listę aplikacji…", "Loading the list of apps…").into(),
            Note::Nothing(asked) => say!("Nic nie pasuje do „{asked}”.", "Nothing matches “{asked}”."),
            Note::Lost(why) => say!("Nie udało się wczytać listy aplikacji: {why}", "Could not load the list of apps: {why}"),
            Note::Refused(why) => why.clone(),
        })
    }

    fn list(&mut self, cx: &mut Cx, wide: f32, high: f32) -> Node<Msg> {
        self.high = high;
        self.to = self.to.clamp(0.0, self.far());
        self.y = cx.ease("y", self.to, over(if self.glide { 150.0 } else { 0.0 }, if self.glide { OUT } else { Curve::Linear })).clamp(0.0, self.far());
        let theme = theme::now();
        let first = ((self.y - ROW) / ROW).max(0.0) as usize;
        let last = (((self.y + high + ROW) / ROW).ceil() as usize).min(self.seen.len());
        let mut kids = Vec::new();
        for at in first..last {
            let app = &self.rows[self.seen[at]].app;
            let id = Id::from(("aplikacja", app.target.as_str())).of(app.name.as_str());
            let (on, current) = (self.pinned.contains(&app.target), self.current == Some(at));
            let state = (on || current).then(|| text(if on { pick("Na półce", "On the shelf") } else { pick("Dodaj", "Add") }).font(12.0, 400).ink(if on { theme.accent } else { theme.muted }));
            let pic = icons::icon(cx, id, &app.target, &app.name, 24.0, 13.0);
            let name = text(app.name.as_str()).w(0.0).grow(1.0);
            kids.push(row([pic, name]).kids(state).gap(12.0).pad(Edges::css(0.0, 10.0, 0.0, 10.0)).at(12.0, at as f32 * ROW).size(wide - 18.0, ROW).round(theme.small).when(current, |node| node.fill(theme.raised))
                .id(id).ring(Ring::Off).click(Msg::Toggle(self.seen[at])).role(Role::Item(on), app.name.as_str()));
        }
        let inside = blank().at(0.0, -self.y).size(wide, self.tall()).kids(kids).layer().id("treść");
        let mut node = blank().id(LIST).size(wide, high).clip().kid(inside);
        if self.far() > 0.0 {
            let near = cx.hovered("pasek") || self.grip.is_some();
            let near = cx.on("jasny", near, over(140.0, PLAIN));
            let line = blank().place(Place { l: Some(4.0), t: Some(2.0), r: Some(2.0), b: Some(2.0) }).round(2.5).fill(theme.edge.mix(theme.muted, near));
            node = node.wheel(Msg::Wheel).kid(blank().id("pasek").size(11.0, self.thumb()).at(wide - 11.0, (high - self.thumb()) * self.y / self.far()).kid(line).drag(Msg::Bar).layer());
        }
        node
    }
}

impl View for Picker {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let (w, h) = (cx.size.w - 2.0 * ROOM.0 - 2.0, cx.size.h - 2.0 * ROOM.1 - 2.0);
        let hint = pick("Szukaj aplikacji", "Search apps");
        let style = Style { look: Type { size: 14.0, ..Type::default() }, hint: hint.into(), faint: theme.muted, ..Style::default() };
        let words = self.field.node(cx, &style, Msg::Say).flex().ring(Ring::Off).role(Role::Input, hint);
        const FIELD: f32 = 39.0;
        let field = row([words]).pad(Edges::css(0.0, 14.0, 0.0, 14.0)).at(12.0, 12.0).size(w - 24.0, FIELD).round(FIELD / 2.0).fill(theme.raised).id("pole").click(Msg::Focus);
        const FOOT: f32 = 1.0 + 9.0 + 16.2 + 11.0;
        let foot = pick("Plik, folder lub skrót możesz też przeciągnąć prosto na półkę.", "You can also drag a file, folder or shortcut straight onto the shelf.");
        let foot = blank().at(0.0, h - FOOT).size(w, FOOT).kids([
            blank().at(0.0, 0.0).size(w, 1.0).fill(theme.line),
            text(foot).font(12.0, 400).ink(theme.muted).at(16.0, 10.0).w(w - 32.0),
        ]);
        let top = 12.0 + FIELD + 8.0;
        let middle = match self.words() {
            Some(words) => column([text(words.as_str()).lines(0).text_align(Align::Center).ink(theme.muted).role(Role::Heading, words.as_str())]).at(24.0, top + 24.0).w(w - 48.0),
            None => self.list(cx, w, h - FOOT - top).at(0.0, top),
        };
        let inside = blank().size(w, h).kids([field, middle, foot]);
        self.frame.node(cx, vec![inside])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Say(input) => {
                if self.field.take(input, cx) == Told::Changed {
                    self.filter();
                    cx.redraw();
                }
                return;
            }
            Msg::Toggle(at) => self.toggle(at),
            Msg::Focus => {}
            Msg::Wheel(notches) => (self.to, self.glide) = ((self.to.min(self.far()) - notches * 100.0).clamp(0.0, self.far()), true),
            Msg::Bar(Drag::Down { .. }) => self.grip = Some(self.y),
            Msg::Bar(Drag::Move { dy, .. }) => {
                let room = (self.high - self.thumb()).max(1.0);
                self.jump(self.grip.unwrap_or(self.y) + dy * self.far() / room);
            }
            Msg::Bar(_) => self.grip = None,
        }
        self.field.focus(cx);
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        match key {
            Key::Typed(words) if !cx.typing() && !words.trim().is_empty() => {
                self.field.focus(cx);
                self.field.put(&words, cx);
                self.filter();
            }
            Key::Down(keys::ESCAPE, _) => (self.tell)(Act::Close),
            Key::Down(keys::ENTER, _) if cx.focused(self.field.id()) || cx.focus_id().is_none() => {
                if let Some(at) = self.current.filter(|_| !cx.again) {
                    self.toggle(self.seen[at]);
                }
            }
            Key::Down(keys::DOWN, mods) if !mods.shift => self.step(1),
            Key::Down(keys::UP, mods) if !mods.shift => self.step(-1),
            _ => return false,
        }
        cx.redraw();
        true
    }

    fn moved(&mut self, at: Option<Point>, cx: &mut Cx) -> bool {
        let (Some(p), Some(r)) = (at.filter(|_| cx.hovered(LIST) && self.grip.is_none()), cx.place(LIST)) else { return false };
        let p = pt(p.x - r.x, p.y - r.y + self.y);
        let at = (p.y / ROW) as usize;
        let news = (12.0..r.w - 6.0).contains(&p.x) && at < self.seen.len() && self.current != Some(at);
        if news {
            self.current = Some(at);
        }
        news
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        let found = self.seen.iter().position(|n| Id::from(("aplikacja", self.rows[*n].app.target.as_str())).of(self.rows[*n].app.name.as_str()) == id);
        if let (Some(at), Some(now)) = (found, found.map(|at| at as isize - self.current.unwrap_or(0) as isize)) {
            self.current.get_or_insert(at);
            self.step(now);
        }
    }
}

impl Popup for Picker {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn opened(&mut self, cx: &mut Cx) {
        icons::again();
        self.field.set("");
        if self.rows.is_empty() {
            self.note = Note::Loading;
            (self.tell)(Act::Apps);
        } else {
            self.filter();
        }
        (self.tell)(Act::Items);
        self.field.focus(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{
        geom::Size,
        gfx::Gfx,
        stage::{Button, Mods, Pointer, Stage},
    };
    use std::{cell::RefCell, rc::Rc};

    fn app(name: &str) -> App {
        App { name: name.into(), target: format!("C:\\{name}.exe"), used: 0 }
    }
    fn stage() -> (Stage<Picker>, Rc<RefCell<Vec<Act>>>) {
        crate::album::asks(|key| crate::album::put(key, None));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let list = asked.clone();
        let mut stage = Stage::new(Picker::new(Rc::new(move |act| list.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 396.0, h: 500.0 }, 1.0));
        stage.cx.blink = 0.0;
        stage.focus(true, 0.0);
        stage.view.frame().open(None, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        (stage, asked)
    }
    fn go(stage: &mut Stage<Picker>, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            stage.frame(now);
            now += 10.0;
        }
    }
    fn press(stage: &mut Stage<Picker>, code: u16, now: f64) {
        stage.key(Key::Down(code, Mods::default()), now);
        go(stage, now, now + 20.0);
    }
    fn named(stage: &Stage<Picker>) -> &str {
        let view = &stage.view;
        view.current.map_or("", |at| view.rows[view.seen[at]].app.name.as_str())
    }

    #[test]
    fn a_program_is_found_and_put_on_the_shelf() {
        let (mut stage, asked) = stage();
        go(&mut stage, 0.0, 300.0);
        assert!(stage.place_of("Wczytuję listę aplikacji…").is_some());
        assert_eq!(asked.take(), [Act::Apps, Act::Items]);
        stage.view.apps(Ok(["Żabka", "Zegar", "Łódź", "Notatnik"].map(app).to_vec()), &mut stage.cx);
        stage.view.items(&[Pin { name: "Łódź".into(), target: "C:\\Łódź.exe".into(), also: Vec::new() }], &mut stage.cx);
        go(&mut stage, 300.0, 4990.0); // o zgubione ikony pyta się jeszcze dwa razy
        assert_eq!((named(&stage), stage.due()), ("Łódź", None));
        assert!(stage.place_of("Na półce").is_some() && stage.place_of("Dodaj").is_none());
        press(&mut stage, keys::UP, 5000.0);
        assert_eq!(named(&stage), "Łódź");
        press(&mut stage, keys::DOWN, 5020.0);
        assert!(stage.place_of("Dodaj").is_some());
        press(&mut stage, keys::ENTER, 5040.0);
        assert_eq!(asked.take(), [Act::Toggle { name: "Notatnik".into(), target: "C:\\Notatnik.exe".into() }]);
        stage.key(Key::Typed("lodz".into()), 5060.0);
        go(&mut stage, 5060.0, 5100.0);
        assert_eq!((named(&stage), stage.view.seen.len()), ("Łódź", 1));
        stage.key(Key::Typed("x".into()), 5100.0);
        go(&mut stage, 5100.0, 5120.0);
        assert!(stage.place_of("Nic nie pasuje do „lodzx”.").is_some());
        press(&mut stage, keys::ENTER, 5120.0);
        assert!(asked.take().is_empty());
        press(&mut stage, keys::ESCAPE, 5140.0);
        assert_eq!(asked.take(), [Act::Close]);
    }

    #[test]
    fn a_click_toggles_and_what_went_wrong_is_said() {
        let (mut stage, asked) = stage();
        stage.view.apps(Ok((0..400).map(|n| app(&format!("Program {n:03}"))).collect()), &mut stage.cx);
        go(&mut stage, 0.0, 700.0);
        assert!(stage.roles().filter(|one| matches!(one.1, Role::Item(_))).count() < 15);
        stage.pointer(Pointer::Move(pt(100.0, 200.0)), 700.0);
        stage.pointer(Pointer::Wheel(-1.0, pt(100.0, 200.0)), 700.0);
        go(&mut stage, 700.0, 1000.0);
        assert_eq!(stage.view.y, 100.0);
        let p = stage.place_of("Program 005").unwrap().center();
        for what in [Pointer::Move(p), Pointer::Down(Button::Left, p), Pointer::Up(Button::Left, p)] {
            stage.pointer(what, 1000.0);
            stage.frame(1000.0);
        }
        assert_eq!(asked.take().last(), Some(&Act::Toggle { name: "Program 005".into(), target: "C:\\Program 005.exe".into() }));
        assert_eq!(named(&stage), "Program 005");
        assert!(stage.cx.focused("szukaj"));
        stage.view.refused("Nie ma takiego pliku".into(), &mut stage.cx);
        stage.frame(1010.0);
        assert!(stage.place_of("Nie ma takiego pliku").is_some());
        // Strzałka prowadzi listę za sobą.
        stage.view.filter();
        for _ in 0..30 {
            press(&mut stage, keys::DOWN, 1100.0);
        }
        assert!(stage.place_of("Program 030").is_some());
    }

    #[test]
    fn a_list_that_did_not_come_says_why() {
        let (mut stage, _) = stage();
        stage.view.apps(Err("brak dostępu".into()), &mut stage.cx);
        stage.frame(0.0);
        stage.frame(10.0);
        assert!(stage.place_of("Nie udało się wczytać listy aplikacji: brak dostępu").is_some());
    }
}
