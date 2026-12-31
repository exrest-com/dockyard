//! Okienko z powiadomieniami Windows, zebranymi po programach. Ich treść jest cudza i prywatna: jest tylko w stanie
//! tego widoku, zawsze jako zwykły tekst, i nie trafia do żadnej prośby ani do dziennika.

mod list;
mod said;

pub use list::{Group, Note};

use crate::{
    bell::DRAWING,
    keys,
    popup::{self, Frame, Popup},
    reel::{Reel, Roll},
    theme::{self, Theme},
    time::Local,
    Tell,
};
use canvas::{
    curve::{keys as frames, over, BOTH, EASE, PLAIN},
    geom::{pt, Edges, Mat},
    layout::measure,
    node::{column, icon, part, row, stack, text, Id, Node, Pack, Role, Side},
    stage::{Cx, Key, View},
    text::Align,
};
use list::List;
use serde::Deserialize;
use words::{pick, say};

/// Odpowiedź wysłana tuż przed usunięciem ma jeszcze to, czego już nie ma.
const LATE: i64 = 1500;
/// „12 min temu” się starzeje, ale tylko wtedy, gdy ktoś patrzy.
const BEAT: f64 = 20_000.0;

/// O co okienko prosi program.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Powiadomienia, które program już zna (`notices_state`). Odpowiedź, tak samo jak zdarzenie `notices`, wraca do `set`.
    State,
    /// Sprawdź, czy coś się zmieniło (`notices_check`).
    Check,
    /// Zapytaj Windows o zgodę na czytanie (`notices_allow`).
    Allow,
    /// Usuń te (`notices_remove`).
    Remove(Vec<u32>),
    /// Usuń wszystkie, razem ze starszymi, których nie widać (`notices_clear`). To numery tych, które widać.
    Clear(Vec<u32>),
    /// Otwórz program z tej grupy (`notices_open`).
    Launch(String),
    /// Ustawienia powiadomień w Centrum (`widget_settings` z nazwą `notices`).
    Settings,
    /// Ustawienia Windows (`open_from_popup`).
    Open(&'static str),
    /// Powiadomienia Windows (`system` z akcją `notifications`).
    Native,
    /// Zamknij okienko (`close_popup`).
    Close,
}

/// Czy Windows pozwala czytać powiadomienia.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Unknown,
    Allowed,
    Denied,
    /// Nikt jeszcze nie pytał.
    Unasked,
}

/// Wszystko, co okienko ma pokazać.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct News {
    pub access: Access,
    /// Windows ostatnio nie odpowiedział.
    pub trouble: bool,
    /// Ile jest wszystkich; na liście mieszczą się tylko najnowsze.
    pub total: usize,
    pub groups: Vec<Group>,
}

/// Coś, na czym stają strzałki.
#[derive(Clone, PartialEq)]
pub enum Stop {
    Note(u32),
    /// „jeszcze 4” pod wpisem z tej grupy.
    More(String),
}

#[derive(Clone, PartialEq)]
pub enum Msg {
    Remove(Vec<u32>),
    Clear,
    Open(u32),
    Unfold(u32),
    Spread(String),
    Roll(Roll),
    Main,
    Native,
    Settings,
}

pub struct Card {
    tell: Tell<Act>,
    frame: Frame,
    /// Czas od 1970 roku w milisekundach i przesunięcie strefy w minutach. Próby podają swój.
    clock: fn() -> (i64, i64),
    /// Przesunięcie strefy w minutach w chwili podanej w milisekundach: latem jest inne niż zimą.
    zone: Option<fn(i64) -> i64>,
    news: Option<News>,
    list: List,
    /// Numer usuniętego i kiedy to było.
    gone: Vec<(u32, i64)>,
    reel: Reel,
    /// Kiedyś coś na liście było, więc napis bez listy wchodzi dopiero po niej.
    were: bool,
    /// Napis zamiast listy: czy już stoi i od kiedy wchodzi.
    blank: bool,
    rises: Option<f64>,
}

impl Card {
    /// Bez tego każda chwila jest liczona z dzisiejszym przesunięciem.
    pub fn zone(self, zone: fn(i64) -> i64) -> Self {
        Card { zone: Some(zone), ..self }
    }
    pub fn new(tell: Tell<Act>, clock: fn() -> (i64, i64)) -> Self {
        Card { tell, frame: Frame::hugging(), clock, zone: None, news: None, list: List::default(), gone: Vec::new(), reel: Reel::default(), were: false, blank: false, rises: None }
    }

    /// Nowa lista: odpowiedź na `Act::State` albo zdarzenie `notices`. Można ją podać przed otwarciem.
    pub fn set(&mut self, news: News, cx: &mut Cx) {
        self.take(news, cx);
    }

    fn act(&self, act: Act) {
        (self.tell)(act);
    }

    /// Lista bez tego, co człowiek właśnie usunął.
    fn take(&mut self, mut news: News, cx: &mut Cx) {
        let now = (self.clock)().0;
        self.gone.retain(|(_, since)| (0..=LATE).contains(&(now - since)));
        for group in &mut news.groups {
            let before = group.notes.len();
            group.notes.retain(|note| !self.gone.iter().any(|(id, _)| *id == note.id));
            news.total = news.total.saturating_sub(before - group.notes.len());
        }
        news.groups.retain(|group| !group.notes.is_empty());
        self.news = Some(news);
        self.draw(self.frame.is_open() && !cx.still, cx);
    }

    fn draw(&mut self, moving: bool, cx: &mut Cx) {
        if let Some(news) = &self.news {
            self.list.settle(&news.groups, moving);
            self.were |= !news.groups.is_empty();
        }
        cx.redraw();
    }

    /// Wpis albo guzik, na którym są strzałki, także wtedy, gdy klawiatura jest na krzyżyku tego wpisu.
    fn here(&self, cx: &Cx) -> Option<Stop> {
        let at = cx.focus_id()?;
        self.list.stops().into_iter().find(|stop| self.list.spot(stop).is_some_and(|id| [id, id.of("cross"), id.of("fold")].contains(&at)))
    }

    /// Po usunięciu z klawiatury (`from`) skupienie przechodzi na wpis, który wszedł na to miejsce, albo na sąsiada.
    fn remove(&mut self, ids: Vec<u32>, from: Option<u32>, all: bool, cx: &mut Cx) {
        let Some(mut news) = self.news.take() else { return };
        let heir = from.map(|id| {
            let from = Stop::Note(id);
            let next = self.list.neighbour(&from, 1, &ids).or_else(|| self.list.neighbour(&from, -1, &ids));
            (self.list.home(id).map(|group| group.id.clone()), next)
        });
        let now = (self.clock)().0;
        self.gone.extend(ids.iter().map(|id| (*id, now)));
        if all {
            // Razem ze starszymi, których tu nie widać.
            news.total = ids.len();
        }
        self.take(news, cx);
        self.act(if all { Act::Clear(ids) } else { Act::Remove(ids) });
        if let Some((group, next)) = heir {
            self.go(group.and_then(|group| self.list.heir(&group)).or(next), cx);
        }
    }

    fn go(&mut self, stop: Option<Stop>, cx: &mut Cx) {
        if let Some(id) = stop.and_then(|stop| self.list.spot(&stop)) {
            cx.focus(id);
            self.reel.show(id);
        }
    }

    fn launch(&self, id: u32) {
        if let Some(group) = self.list.home(id).filter(|group| group.target.is_some()) {
            self.act(Act::Launch(group.id.clone()));
        }
    }

    /* ---- wygląd ---- */

    fn header(&self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let mut kids = vec![text(pick("Powiadomienia", "Notifications")).font(15.0, 600).shrink(0.0).role(Role::Heading, "")];
        let some = self.news.as_ref().filter(|news| !news.groups.is_empty());
        if let Some(news) = some {
            kids.push(row([text(news.total.to_string()).font(12.0, 600).line(22.0).tabular().ink(theme.muted)]).pack(Pack::Center).min_w(22.0).pad(Edges::sides(0.0, 7.0)).round(11.0).fill(theme.raised).role(Role::Text, ""));
        }
        kids.push(canvas::node::spring());
        if some.is_some() {
            let hovered = cx.hovered("clear");
            let lit = cx.on("clear-lit", hovered, over(140.0, PLAIN));
            let name = pick("Wyczyść wszystko", "Clear all");
            kids.push(row([text(name).font(12.5, 400)]).id("clear").pad(Edges::sides(5.0, 12.0)).round(14.0).fill(theme.raised.mix(theme.edge, lit)).click(Msg::Clear).role(Role::Button, name));
        }
        kids.push(popup::gear(cx, "setup", pick("Ustawienia powiadomień", "Notification settings"), Msg::Settings));
        row(kids).gap(9.0).pad(Edges::css(14.0, 16.0, 8.0, 18.0))
    }

    /// Co powiedzieć, gdy nie ma listy: nagłówek, zdanie i główny guzik.
    fn words(news: &News) -> (&'static str, &'static str, Option<&'static str>) {
        match news.access {
            Access::Denied => (
                pick("Windows nie pozwala czytać powiadomień", "Windows does not allow reading notifications"),
                pick("Włącz „Dostęp do powiadomień” w ustawieniach prywatności, a pojawią się tutaj.", "Turn on “Notification access” in the privacy settings and they will appear here."),
                Some(pick("Otwórz ustawienia Windows", "Open Windows settings")),
            ),
            Access::Unasked => (
                pick("Potrzebna jest zgoda Windows", "Windows needs your permission"),
                pick("Bez niej Dockyard nie widzi powiadomień. Zostają na tym komputerze i nigdzie się nie zapisują.", "Without it Dockyard cannot see notifications. They stay on this computer and are not saved anywhere."),
                Some(pick("Zezwól", "Allow")),
            ),
            _ if news.trouble => (pick("Windows nie odpowiada", "Windows is not answering"), pick("Nie udało się odczytać powiadomień.", "Notifications could not be read."), Some(pick("Spróbuj ponownie", "Try again"))),
            Access::Unknown => (pick("Sprawdzam…", "Checking…"), "", None),
            Access::Allowed => (pick("Nie ma nowych powiadomień", "No new notifications"), "", None),
        }
    }

    fn state(&mut self, cx: &mut Cx, theme: &Theme, news: &News, wide: f32) -> Node<Msg> {
        if !std::mem::replace(&mut self.blank, true) && self.were && self.frame.is_open() && !cx.still {
            self.rises = Some(cx.now);
        }
        let (title, more, main) = Self::words(news);
        // Dzwonek i jego serce kołyszą się w przeciwne strony, serce chwilę później.
        let hovered = cx.hovered("sign");
        let at = cx.play("sway", usize::from(hovered), 1180.0).filter(|_| hovered).map(|t| t * 1180.0);
        let turn = |late: f32, sway: &[(f32, f32)]| Mat::turn(at.map_or(0.0, |t| frames(((t - late) / 1100.0).clamp(0.0, 1.0), sway, BOTH, 0.0))).around(pt(10.0, 3.0));
        let bell = icon(DRAWING, 26.0).stroke(1.3).part(part("bell").mat(turn(0.0, &[(0.2, 11.0), (0.45, -8.0), (0.7, 4.0)]))).part(part("clapper").mat(turn(80.0, &[(0.3, 4.0), (0.55, -8.0), (0.8, 11.0)])));
        let sign = stack([bell]).id("sign").solid().size(54.0, 54.0).round(27.0).fill(theme.shade).ink(theme.muted).own(Side::Center).margin(Edges { b: 12.0, ..Edges::default() });
        let title = text(title).role(Role::Text, "").font(14.0, if main.is_some() { 600 } else { 400 }).when(main.is_none(), |node| node.ink(theme.muted));
        let mut kids = vec![sign, balance(cx, title, wide)];
        if !more.is_empty() {
            kids.push(balance(cx, text(more).role(Role::Text, "").line(13.0 * 1.45).ink(theme.muted), wide).margin(Edges { t: 5.0, ..Edges::default() }));
        }
        if let Some(main) = main {
            let lit = cx.hovered("main");
            let button = |id: &'static str, name: &str, weight, above, click| row([text(name).font(13.0, weight)]).id(id).own(Side::Center).margin(Edges { t: above, ..Edges::default() }).pad(Edges::sides(8.0, 18.0)).round(17.0).click(click).role(Role::Button, name);
            let shown = 1.0 - 0.12 * cx.on("main-lit", lit, over(140.0, PLAIN));
            kids.push(button("main", main, 600, 16.0, Msg::Main).fill(theme.primary).ink(theme.on_primary).opacity(shown));
            let lit = cx.hovered("native");
            let lit = cx.on("native-lit", lit, over(140.0, PLAIN));
            kids.push(button("native", pick("Powiadomienia Windows", "Windows notifications"), 400, 8.0, Msg::Native).fill(theme.raised.mix(theme.edge, lit)));
        }
        let node = column(kids).id("state").pad(Edges::css(14.0, 28.0, 26.0, 28.0));
        match self.rises.map(|since| (cx.now - since) as f32 / 260.0).filter(|t| *t < 1.0) {
            Some(t) => {
                cx.soon();
                let near = EASE.at(t);
                node.opacity(near.max(0.01)).mat(Mat::shift(0.0, 6.0 * (1.0 - near))).layer()
            }
            None => {
                self.rises = None;
                node
            }
        }
    }
}

/// Wyśrodkowany napis, którego wiersze są podobnie długie, jak przy `text-wrap: balance`.
fn balance(cx: &Cx, node: Node<Msg>, wide: f32) -> Node<Msg> {
    let node = node.lines(0).text_align(Align::Center);
    let high = |w: f32| measure(&node, Some(w), cx.words()).h;
    let goal = high(wide);
    let (mut low, mut top) = (wide / 4.0, wide);
    while top - low > 1.0 {
        let half = (low + top) / 2.0;
        if high(half) > goal { low = half } else { top = half }
    }
    let side = ((wide - top.ceil()) / 2.0).max(0.0);
    column([node]).pad(Edges::sides(0.0, side))
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, cx: &mut Cx) {
        self.list.fold();
        self.reel.top();
        self.draw(false, cx);
        if self.news.is_none() {
            self.act(Act::State);
        }
        self.act(Act::Check);
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        let ((unix, offset), zone) = ((self.clock)(), self.zone);
        let wide = cx.size.w - 2.0 * popup::ROOM.0 - 2.0;
        let header = self.header(cx, &theme);
        let mut kids = vec![self.frame.enter(cx, header)];
        if let Some(news) = self.news.take() {
            if self.frame.is_open() && !news.groups.is_empty() {
                cx.later(BEAT);
            }
            let line = |words: String| text(words).role(Role::Text, "").font(12.0, 400).line(12.0 * 1.4).lines(0).ink(theme.muted);
            if news.trouble && !news.groups.is_empty() {
                let words = pick("Windows nie odpowiada, więc ta lista może być nieaktualna.", "Windows is not answering, so this list may be out of date.");
                kids.push(self.frame.enter(cx, column([line(words.into())]).pad(Edges::css(0.0, 18.0, 8.0, 18.0))));
            }
            let list = self.list.node(cx, wide - 24.0, Local::new(unix, offset), |at| zone.map_or(offset, |zone| zone(at)));
            // Napis zamiast listy pokazuje się dopiero wtedy, gdy ostatni wpis odjedzie.
            if !self.list.is_empty() {
                (self.blank, self.rises) = (false, None);
                let list = self.reel.node(cx, "list".into(), column(list).pad(Edges::css(0.0, 12.0, 6.0, 12.0)), Msg::Roll);
                kids.push(self.frame.enter(cx, list).shrink(1.0));
            } else if news.groups.is_empty() {
                let state = self.state(cx, &theme, &news, wide - 56.0);
                kids.push(self.frame.enter(cx, state));
            }
            let extra = news.total.saturating_sub(news.groups.iter().map(|group| group.notes.len()).sum());
            if extra > 0 {
                let words = line(say!("Widać najnowsze. Starszych jest jeszcze {}.", "These are the newest ones. There are {} older.", extra)).text_align(Align::Center);
                kids.push(self.frame.enter(cx, column([words]).pad(Edges::css(2.0, 18.0, 12.0, 18.0))));
            }
            self.news = Some(news);
        }
        // Wpis na samym dole nie może wystawać poza zaokrąglony róg karty.
        self.frame.node(cx, vec![column(kids).shrink(1.0).round(theme.large - 1.0).clip()])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Remove(ids) => {
                // Krzyżyk wpisu znika razem z nim. Ten z nagłówka zabiera całą grupę, więc nie ma na kogo przejść.
                let from = self.here(cx).and_then(|stop| match stop {
                    Stop::Note(id) if ids == [id] => Some(id),
                    _ => None,
                });
                self.remove(ids, from, false, cx);
            }
            Msg::Clear => {
                let ids = self.news.iter().flat_map(|news| &news.groups).flat_map(|group| &group.notes).map(|note| note.id).collect();
                self.remove(ids, None, true, cx);
            }
            Msg::Open(id) => self.launch(id),
            Msg::Unfold(id) => self.list.unfold(id, None),
            Msg::Spread(group) => {
                self.list.spread(&group);
                self.draw(self.frame.is_open() && !cx.still, cx);
            }
            Msg::Roll(roll) => self.reel.update(cx, "list".into(), roll),
            Msg::Main => self.act(match self.news.as_ref().map(|news| news.access) {
                Some(Access::Denied) => Act::Open("ms-settings:privacy-notifications"),
                Some(Access::Unasked) => Act::Allow,
                _ => Act::Check,
            }),
            Msg::Native => {
                self.act(Act::Close);
                self.act(Act::Native);
            }
            Msg::Settings => self.act(Act::Settings),
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let Key::Down(code, _) = key else { return false };
        match (code, self.here(cx)) {
            (keys::ESCAPE, _) => self.act(Act::Close),
            (keys::DOWN | keys::UP, here) => {
                let step = if code == keys::DOWN { 1 } else { -1 };
                let next = match &here {
                    Some(stop) => self.list.neighbour(stop, step, &[]),
                    None if step > 0 => self.list.stops().into_iter().next(),
                    None => self.list.stops().pop(),
                };
                self.go(next, cx);
            }
            (keys::HOME, _) => self.go(self.list.stops().into_iter().next(), cx),
            (keys::END, _) => self.go(self.list.stops().pop(), cx),
            (keys::RIGHT | keys::LEFT, Some(Stop::Note(id))) => self.list.unfold(id, Some(code == keys::RIGHT)),
            (keys::RIGHT | keys::LEFT, Some(Stop::More(group))) => self.update(Msg::Spread(group), cx),
            (keys::DELETE, Some(Stop::Note(id))) => self.remove(vec![id], Some(id), false, cx),
            _ => return false,
        }
        true
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.reel.show(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx, stage::{Mods, Pointer, Stage}};
    use std::{cell::{Cell, RefCell}, rc::Rc};

    /// Środa 23 grudnia 2026, 18:30 w Warszawie.
    const NOW: i64 = 1_798_047_000_000;
    const LONG: &str = "Cześć! Wysyłam plan na piątek: zaczynamy o dziewiątej, potem przegląd zgłoszeń, a po obiedzie próba nowej wersji na dwóch komputerach.\nDaj znać, czy pora pasuje, bo sala jest wolna tylko do piętnastej i trzeba ją zająć jeszcze dziś.";

    thread_local!(static AHEAD: Cell<i64> = const { Cell::new(0) });
    fn clock() -> (i64, i64) {
        (NOW + AHEAD.get(), 60)
    }

    fn note(id: u32, minutes: i64, title: &str, text: &str, fresh: bool) -> Note {
        Note { id, when: NOW - minutes * 60_000, title: title.into(), text: text.into(), fresh }
    }
    fn group(name: &str, notes: Vec<Note>) -> Group {
        Group { id: name.into(), name: name.into(), target: Some(format!("shell:{name}")), notes }
    }
    fn lists() -> Vec<Group> {
        vec![
            group("Rozmowy", vec![note(1, 0, "Ania", "Jesteś?", true), note(2, 12, "Ania", LONG, true), note(3, 95, "Zespół", "Gotowe", false), note(4, 1450, "Bartek", "Dzięki!", false), note(5, 4880, "Celina", "Zdjęcia", false)]),
            group("Poczta", vec![note(6, 31, "Przegląd tygodnia", LONG, true)]),
            group("Kalendarz", vec![note(7, 2070, "Spotkanie", "Sala na parterze", false), note(8, 29_430, "Urodziny", "", false)]),
            Group { target: None, ..group("Kopia zapasowa", vec![note(9, 558_990, "", "", false)]) },
        ]
    }
    fn news(groups: Vec<Group>) -> News {
        News { access: Access::Allowed, trouble: false, total: groups.iter().map(|group| group.notes.len()).sum(), groups }
    }

    struct Page {
        stage: Stage<Card>,
        asked: Rc<RefCell<Vec<Act>>>,
        now: f64,
    }

    impl Page {
        fn new(news: Option<News>) -> Page {
            let asked = Rc::new(RefCell::new(Vec::new()));
            let tell = asked.clone();
            let mut stage = Stage::new(Card::new(Rc::new(move |act| tell.borrow_mut().push(act)), clock), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 400.0, h: 640.0 }, 1.0));
            if let Some(news) = news {
                stage.view.set(news, &mut stage.cx);
            }
            stage.view.frame.open(None, &mut stage.cx);
            stage.view.opened(&mut stage.cx);
            let mut page = Page { stage, asked, now: 0.0 };
            page.go(400.0);
            page
        }
        fn go(&mut self, time: f64) {
            let end = self.now + time;
            while self.now < end {
                self.stage.frame(self.now);
                self.now += 20.0;
            }
        }
        fn set(&mut self, news: News) {
            self.stage.view.set(news, &mut self.stage.cx);
        }
        fn press(&mut self, id: impl Into<Id>) {
            assert!(self.stage.press(id, self.now));
        }
        fn key(&mut self, code: u16) {
            assert!(self.stage.key(Key::Down(code, Mods::default()), self.now));
            self.go(40.0);
        }
        fn spot(&self, stop: Stop) -> Id {
            self.stage.view.list.spot(&stop).unwrap()
        }
        fn says(&self, words: &str) -> bool {
            self.stage.said().any(|text| text == words)
        }
        /// Wpisy, które stoją na liście, razem z guzikami pod nimi.
        fn stops(&self) -> Vec<String> {
            self.stage.view.list.stops().into_iter().map(|stop| match stop {
                Stop::Note(id) => id.to_string(),
                Stop::More(group) => format!("+{group}"),
            }).collect()
        }
        fn here(&self) -> String {
            match self.stage.view.here(&self.stage.cx) {
                Some(Stop::Note(id)) => id.to_string(),
                Some(Stop::More(_)) => "more".into(),
                None => String::new(),
            }
        }
        fn high(&self) -> f32 {
            self.stage.cx.place("card").unwrap().h.round()
        }
        fn last(&self) -> Act {
            self.asked.borrow().last().unwrap().clone()
        }
    }

    #[test]
    fn an_older_moment_has_the_hour_of_its_own_day() {
        // Trzy dni i osiem godzin temu; między tamtym dniem a dzisiejszym zegar cofnięto o godzinę.
        let older = || news(vec![group("Poczta", vec![note(1, 80 * 60, "Ania", "", false)])]);
        let mut page = Page::new(Some(older()));
        assert!(page.says(pick("niedz. 10:30", "Sun 10:30")), "bez strefy liczy się dzisiejsze przesunięcie");
        page.stage.view.zone = Some(|at| if at < NOW - 48 * 3_600_000 { 120 } else { 60 });
        page.set(older());
        page.go(100.0);
        assert!(page.says(pick("niedz. 11:30", "Sun 11:30")));
    }

    #[test]
    fn a_list_shows_the_newest_of_every_program() {
        let mut page = Page::new(Some(news(lists())));
        assert_eq!(page.stops(), ["1", "+Rozmowy", "6", "7", "+Kalendarz", "9"]);
        assert_eq!(*page.asked.borrow(), [Act::Check]);
        for words in ["9", "Rozmowy", pick("przed chwilą", "just now"), pick("jeszcze 4", "4 more"), pick("31 min temu", "31 min ago"), pick("wczoraj 08:00", "yesterday 08:00"), pick("Powiadomienie bez treści", "Notification without text"), pick("Wyczyść wszystko", "Clear all")] {
            assert!(page.says(words), "{words}");
        }
        assert!(page.high() < 620.0 && page.stage.cx.place("card").unwrap().bottom() == 630.0);
        assert!(page.stage.due().is_some_and(|due| due > page.now + 15_000.0), "czeka, aż „31 min temu” się zestarzeje");
        // Długi wpis ma strzałkę, krótki nie.
        let (short, long) = (page.spot(Stop::Note(1)), page.spot(Stop::Note(6)));
        assert!(page.stage.cx.place(short.of("fold")).is_none());
        let before = page.stage.cx.place(long).unwrap().h;
        page.press(long.of("fold"));
        page.go(300.0);
        assert!(page.stage.cx.place(long).unwrap().h > before + 30.0);
        page.press(page.spot(Stop::More("Rozmowy".into())));
        page.go(500.0);
        assert_eq!(page.stops()[..6], ["1", "2", "3", "4", "5", "+Rozmowy"]);
        assert!(page.says(pick("Pokaż mniej", "Show less")) && page.high() == 620.0);
        // Pod wskaźnikiem krzyżyk staje w miejscu czasu.
        let note = page.spot(Stop::Note(3));
        page.stage.pointer(Pointer::Move(page.stage.cx.place(note).unwrap().center()), page.now);
        page.go(200.0);
        assert!(page.stage.cx.hovered(note));
        // Ponowne otwarcie zaczyna od przeglądu.
        page.stage.view.frame.close(&mut page.stage.cx);
        page.stage.pointer(Pointer::Leave, page.now);
        page.go(600.0);
        assert_eq!(page.stage.due(), None, "zamknięte nie prosi o klatki");
        page.stage.view.frame.open(None, &mut page.stage.cx);
        page.stage.view.opened(&mut page.stage.cx);
        page.go(400.0);
        assert_eq!(page.stops()[..2], ["1", "+Rozmowy"]);
    }

    #[test]
    fn taking_one_away_shows_the_next_at_once() {
        let mut page = Page::new(Some(news(lists())));
        page.press(page.spot(Stop::Note(1)).of("cross"));
        page.go(40.0);
        assert_eq!((page.stops()[0].as_str(), page.last()), ("2", Act::Remove(vec![1])));
        assert!(page.says("8") && page.says(pick("jeszcze 3", "3 more")));
        assert!(page.says("Jesteś?"), "jeszcze odjeżdża");
        page.set(news(lists()));
        page.go(40.0);
        assert_eq!(page.stops()[0], "2", "odpowiedź sprzed usunięcia go nie przywraca");
        for _ in 0..25 {
            page.go(20.0);
            assert!((page.stage.cx.place("card").unwrap().bottom() - 630.0).abs() < 0.1, "karta trzyma się paska");
        }
        assert!(!page.says("Jesteś?"));

        let clear = page.stage.roles().find(|(_, _, name, ..)| *name == pick("Wyczyść: Poczta", "Clear: Poczta")).unwrap().0.unwrap();
        page.press(clear);
        page.go(600.0);
        assert_eq!(page.stops(), ["2", "+Rozmowy", "7", "+Kalendarz", "9"]);
        page.press(page.spot(Stop::Note(7)));
        assert_eq!(page.last(), Act::Launch("Kalendarz".into()));
        let asked = page.asked.borrow().len();
        page.press(page.spot(Stop::Note(9)));
        assert_eq!(page.asked.borrow().len(), asked, "nie ma czego otworzyć");

        AHEAD.set(1000);
        page.press("clear");
        assert_eq!(page.last(), Act::Clear(vec![2, 3, 4, 5, 7, 8, 9]));
        page.go(40.0);
        let empty = pick("Nie ma nowych powiadomień", "No new notifications");
        assert!(!page.says(empty) && !page.says(pick("Wyczyść wszystko", "Clear all")), "napis czeka, aż ostatni odjedzie");
        page.go(1000.0);
        assert!(page.says(empty) && page.high() < 230.0 && page.stage.due().is_none());
        AHEAD.set(60_000);
        page.set(news(vec![group("Poczta", vec![note(20, -1, "Nowy list", "Treść", true)])]));
        page.go(600.0);
        assert!(page.says(pick("przed chwilą", "just now")) && !page.says(empty));
        AHEAD.set(0);
    }

    #[test]
    fn the_keyboard_goes_over_the_cards() {
        let mut page = Page::new(Some(news(lists())));
        let went: Vec<_> = [keys::DOWN, keys::DOWN, keys::DOWN, keys::UP, keys::UP].map(|code| {
            page.key(code);
            page.here()
        }).into();
        assert_eq!(went, ["1", "more", "6", "more", "1"]);
        page.key(keys::DELETE);
        assert_eq!((page.last(), page.here().as_str()), (Act::Remove(vec![1]), "2"), "zostaje w tym samym miejscu");
        page.go(500.0);
        let id = page.spot(Stop::Note(2));
        let before = page.stage.cx.place(id).unwrap().h;
        page.key(keys::RIGHT);
        page.go(300.0);
        assert!(page.stage.cx.place(id).unwrap().h > before);
        page.key(keys::LEFT);
        page.go(300.0);
        assert_eq!(page.stage.cx.place(id).unwrap().h, before);
        page.key(keys::DOWN);
        page.key(keys::ENTER);
        page.go(500.0);
        assert_eq!((page.stops()[..5].join(","), page.here().as_str()), ("2,3,4,5,+Rozmowy".into(), "more"));
        page.key(keys::HOME);
        page.key(keys::DOWN);
        page.key(keys::DELETE);
        assert_eq!(page.here(), "4", "w rozwiniętej grupie przechodzi na sąsiada");
        page.key(keys::END);
        page.key(keys::DELETE);
        page.go(500.0);
        assert_eq!(page.here(), "more");
        page.key(keys::HOME);
        page.key(keys::ENTER);
        assert_eq!(page.last(), Act::Launch("Rozmowy".into()));
        page.key(keys::ESCAPE);
        assert_eq!(page.last(), Act::Close);
    }

    #[test]
    fn tab_stops_on_the_crosses_too_and_one_that_removes_passes_the_focus_on() {
        let mut page = Page::new(Some(news(lists())));
        let long = page.spot(Stop::Note(6));
        let order = [Id::from("clear"), "setup".into(), Id::from("clear").of(1usize), page.spot(Stop::Note(1)), page.spot(Stop::Note(1)).of("cross"), page.spot(Stop::More("Rozmowy".into())), Id::from("clear").of(2usize), long, long.of("cross"), Id::from("clear").of(3usize)];
        for id in order {
            page.key(keys::TAB);
            assert!(page.stage.cx.ringed(id), "strzałka pod długim wpisem jest pominięta, bo robią to klawisze w bok");
        }
        page.stage.cx.focus(page.spot(Stop::Note(1)).of("cross"));
        page.go(20.0);
        page.key(keys::ENTER);
        assert_eq!((page.last(), page.here().as_str()), (Act::Remove(vec![1]), "2"));
        assert!(page.stage.cx.ringed(page.spot(Stop::Note(2))));
        let items = page.stage.items();
        let long = items.iter().position(|item| item.name == "Przegląd tygodnia").unwrap();
        assert!(items.iter().any(|item| item.up == Some(long) && item.name == LONG) && items.iter().any(|item| item.up == Some(long) && item.name == pick("31 min temu", "31 min ago")));
    }

    #[test]
    fn without_a_list_it_says_why_and_leads_out() {
        let state = |access, trouble| Page::new(Some(News { access, trouble, ..News::default() }));
        for (access, trouble, main, act) in [
            (Access::Denied, false, pick("Otwórz ustawienia Windows", "Open Windows settings"), Act::Open("ms-settings:privacy-notifications")),
            (Access::Unasked, false, pick("Zezwól", "Allow"), Act::Allow),
            (Access::Allowed, true, pick("Spróbuj ponownie", "Try again"), Act::Check),
        ] {
            let mut page = state(access, trouble);
            assert!(page.says(main) && page.high() < 330.0 && page.stage.due().is_none());
            page.press("main");
            page.press("native");
            assert_eq!(page.asked.borrow()[1..], [act, Act::Close, Act::Native]);
        }
        let page = state(Access::Unknown, false);
        assert!(page.says(pick("Sprawdzam…", "Checking…")) && page.stage.cx.place("main").is_none());
        let page = Page::new(None);
        assert_eq!(*page.asked.borrow(), [Act::State, Act::Check]);
        assert_eq!(page.stage.said().count(), 1, "bez odpowiedzi jest sam nagłówek");
    }

    #[test]
    fn an_old_list_and_a_long_one_say_so() {
        let mut page = Page::new(Some(News { trouble: true, total: 239, ..news(lists()) }));
        assert!(page.says(pick("Windows nie odpowiada, więc ta lista może być nieaktualna.", "Windows is not answering, so this list may be out of date.")));
        assert!(page.says(pick("Widać najnowsze. Starszych jest jeszcze 230.", "These are the newest ones. There are 230 older.")) && page.says("239"));
        let many = vec![group("Rozmowy", (0..200).map(|i| note(i, i64::from(i), "Osoba", LONG, false)).collect())];
        page.set(news(many));
        page.go(600.0);
        page.press(page.spot(Stop::More("Rozmowy".into())));
        page.go(400.0);
        assert_eq!(page.stops().len(), 201);
        page.key(keys::END);
        page.go(300.0);
        let (card, last) = (page.stage.cx.place("card").unwrap(), page.stage.cx.place(page.spot(Stop::More("Rozmowy".into()))).unwrap());
        assert!(last.bottom() <= card.bottom(), "strzałki przewijają: {last:?}");
        page.stage.cx.motion.still = true;
        page.press("clear");
        page.go(20.0);
        assert!(page.says(pick("Nie ma nowych powiadomień", "No new notifications")), "bez animacji od razu");
    }

    #[test]
    fn what_the_program_sends_is_read() {
        let news: News = serde_json::from_str(r#"{ "access": "allowed", "trouble": false, "total": 1, "groups": [{ "id": "a", "name": "A", "target": null, "notes": [{ "id": 4294967295, "when": 5, "title": "<b>x</b>", "text": "", "fresh": true }] }] }"#).unwrap();
        assert!(news.access == Access::Allowed && news.groups[0].notes[0].id == u32::MAX);
        assert!(Page::new(Some(news)).says("<b>x</b>"));
    }
}
