//! OpenBot na pasku: same twarze agentów, tyle, ile się zmieści. Co robią, mówi dymek. Gdy agentów nie widać, jest znak z kropką,
//! a obok nazwa i czy działa.

use super::{
    life::{Crew, Who},
    words::{self, SIGN},
    Agent, Bot,
};
use crate::{
    rail::{Rail, Widths},
    theme::{self, Dress},
};
use canvas::{
    curve::{keys, over, EASE, PLAIN, SPRING},
    geom::{pt, Edges, Mat, Rect},
    node::*,
    stage::Cx,
    text::{Text, Type},
};
use std::collections::HashSet;

/// Styl z węższym polem chce samego znaku albo jednej twarzy.
const LONE: f32 = 86.0;
/// Na krótszy napis obok znaku szkoda miejsca.
const BRIEF: f32 = 110.0;
/// Nazwa w widgecie.
pub const ID: &str = "openbot";

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Kliknięto twarz tego agenta albo resztę widgetu.
    Open(Option<String>),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Okienko nad tym miejscem okna: rozmowa z agentem albo lista wszystkich.
    Open { area: Rect, about: Option<String> },
}

pub struct Widget {
    bot: Option<Bot>,
    /// Kto odpowiedział, a nikt tego jeszcze nie widział.
    unread: Vec<String>,
    /// O kim jest teraz otwarte okienko.
    talking: Option<String>,
    /// Agenci w kolejności twarzy i które miejsce ma każdy z nich, gdy wszyscy się nie mieszczą.
    seen: Vec<Agent>,
    turns: Vec<usize>,
    /// Czyje twarze widać.
    shown: HashSet<String>,
    crew: Crew,
    /// Dymek całego widgetu i minuta, z której jest.
    told: Option<(i64, String)>,
    /// Sekundy od 1970 roku; próby podają tu swój czas.
    pub clock: fn() -> i64,
}

impl Default for Widget {
    fn default() -> Self {
        Widget { bot: None, unread: Vec::new(), talking: None, seen: Vec::new(), turns: Vec::new(), shown: HashSet::new(), crew: Crew::default(), told: None, clock: words::now }
    }
}

fn face_id(agent: &str) -> Id {
    ("openbot-face", agent).into()
}

/// Bok twarzy i odstęp między twarzami.
fn sizes(rail: &Rail) -> (f32, f32) {
    if rail.low { ((rail.cell - 4.0).min(20.0), 3.0) } else { (rail.sign + 4.0, 4.0) }
}
/// Pole przed pierwszą twarzą.
const BEFORE: f32 = 5.0;
/// Lewy margines i prawy, gdy widać twarze. W każdym jest piksel obwódki, także na pasie, gdzie jej nie widać.
const LEFT: f32 = 5.0;
const RIGHT: f32 = 10.0;

fn more(gone: usize) -> Node<Msg> {
    let theme = theme::now();
    text(format!("+{gone}")).font(11.5, 600).tabular().ink(theme.muted).shrink(0.0)
}

impl Widget {
    pub fn set(&mut self, bot: Option<Bot>) {
        self.bot = bot;
        self.settle();
    }
    /// Zdarzenie `openbot-unread`.
    pub fn unread(&mut self, list: Vec<String>) {
        self.unread = list;
        self.settle();
    }
    /// Zdarzenie `openbot-about`.
    pub fn talking(&mut self, about: Option<String>) {
        self.talking = about;
        self.settle();
    }
    /// Czy widać twarze, a nie sam znak z napisem.
    pub fn has_faces(&self) -> bool {
        !self.seen.is_empty()
    }
    /// Paska albo widgetu nie widać.
    pub fn sleep(&mut self) {
        self.crew.sleep();
    }

    /// Twarze stoją według nazw i nie zamieniają się miejscami, gdy ktoś zaczyna albo kończy pracę: inaczej rozmowa otwarta nad twarzą
    /// zostałaby nad cudzą. Gdy wszystkie się nie mieszczą, kto już stoi, zostaje. Miejsca ustępuje tylko pilniejszemu, a ten, z kim się
    /// rozmawia, nikomu.
    fn settle(&mut self) {
        self.told = None;
        self.seen = self.bot.as_ref().map(Bot::agents).unwrap_or_default().to_vec();
        self.seen.sort_by_cached_key(|agent| (words::order(agent.name.as_deref().unwrap_or("")), agent.id.clone()));
        let rank = |agent: &Agent| {
            let first = if self.talking.as_ref() == Some(&agent.id) { 0 } else if self.unread.contains(&agent.id) { 1 } else { 1 + words::urgency(agent.status) };
            (first, !self.shown.contains(&agent.id))
        };
        let mut urgent: Vec<usize> = (0..self.seen.len()).collect();
        urgent.sort_by_key(|i| rank(&self.seen[*i]));
        self.turns = vec![0; urgent.len()];
        for (turn, i) in urgent.into_iter().enumerate() {
            self.turns[i] = turn;
        }
    }

    /// Szerokości z coraz mniejszą liczbą twarzy: najpierw wszystkie, na końcu jedna i „+4”. Bez agentów z napisem i sam znak.
    pub fn widths(&self, cx: &Cx, rail: &Rail) -> Widths {
        let all = self.seen.len();
        if all == 0 {
            return vec![self.natural(cx, rail), small(rail)];
        }
        let (face, gap) = sizes(rail);
        let look = Type { size: 11.5, weight: 600, tabular: true, ..Type::default() };
        (0..all).map(|gone| {
            let count = (all - gone) as f32;
            let faces = BEFORE + count * face + (count - 1.0) * gap;
            let note = if gone > 0 { gap + 1.0 + cx.words().width(&format!("+{gone}"), look) } else { 0.0 };
            (LEFT + (faces + note).max(rail.picture) + RIGHT).ceil()
        }).collect()
    }

    /// Ile weźmie z danego miejsca przy szerokości, którą podaje styl. Bez granic (`f32::INFINITY`) to tyle, ile chce, a najmniej to `small`.
    pub fn fit(&self, cx: &Cx, rail: &Rail, room: f32) -> f32 {
        let chosen = theme::look().style.widths.openbot;
        let small = small(rail);
        let widths = self.widths(cx, rail);
        if !self.seen.is_empty() {
            // Widget jest tak szeroki jak twarze, które się w nim mieszczą, bo zapas zostawiałby puste szkło.
            let most = chosen.unwrap_or(f32::INFINITY);
            return if most <= small { small } else { widths.into_iter().find(|width| *width <= most.min(room)).unwrap_or(small) };
        }
        let natural = widths[0];
        let want = match chosen {
            None => natural,
            Some(width) if width < LONE => small,
            Some(width) => width.min(natural),
        };
        if want.min(room) < natural.min(BRIEF) { small } else { want.min(room) }
    }

    fn natural(&self, cx: &Cx, rail: &Rail) -> f32 {
        let wide = |node: Node<Msg>| if let Kind::Text(Text { words, look, .. }) = node.kind { cx.words().width(&words, look) } else { 0.0 };
        let (name, what) = self.names(rail);
        let (name, what) = (wide(name).min(150.0), what.map_or(0.0, wide));
        let both = if rail.low { name + if what > 0.0 { 6.0 + what } else { 0.0 } } else { name.max(what) };
        LEFT + rail.picture + gap(rail) + both + after(rail)
    }

    fn names(&self, rail: &Rail) -> (Node<Msg>, Option<Node<Msg>>) {
        let what = words::status(self.bot.as_ref());
        let small = if rail.low { text(what).font(12.0, 400).line(18.0) } else { text(what).font(11.5, 400).line(15.0) };
        (text("OpenBot").font(13.0, 600).line(18.0).max_w(150.0), (!what.is_empty()).then(|| small.tabular().ink(theme::now().muted)))
    }

    /// Widget o tej szerokości, wziętej z `fit`.
    pub fn node(&mut self, cx: &mut Cx, rail: &Rail, width: f32) -> Node<Msg> {
        let theme = theme::now();
        let now = (self.clock)();
        let hover = cx.hovered(ID);
        let tight = width <= small(rail) + 0.5;
        let inside = if self.seen.is_empty() { self.robot(cx, rail, hover, tight) } else { self.faces(cx, rail, hover, tight, width, now) };
        if self.told.as_ref().is_none_or(|(minute, _)| *minute != now / 60) {
            self.told = Some((now / 60, words::about(self.bot.as_ref(), now)));
        }
        let about = self.told.as_ref().map(|told| told.1.clone()).unwrap_or_default();
        let (left, right) = if tight { (0.0, 0.0) } else { (LEFT, if self.seen.is_empty() { after(rail) } else { RIGHT }) };
        let whole = row([]).pad(Edges::css(0.0, right, 0.0, left)).gap(gap(rail)).pack(if tight { Pack::Center } else { Pack::Start }).size(width, rail.widget())
            .id(ID).layer().click(Msg::Open(None)).follow().role(Role::Button, about.replace('\n', ". ")).tip(about);
        let whole = if rail.strip {
            let glow = cx.on((ID, "tło"), hover, over(120.0, PLAIN));
            // Mysz dosunięta do samej krawędzi ekranu też trafia.
            whole.round(theme.small).fill(theme.raised.fade(glow)).kid(blank().place(Place { l: Some(1.0), t: Some(-6.0), r: Some(1.0), b: Some(-6.0) }).solid())
        } else {
            let edge = cx.tint((ID, "obwódka"), if hover { theme.shine } else { theme.edge }, over(120.0, PLAIN));
            whole.round(theme.radius).glassy(&theme).edge(1.0, edge)
        };
        whole.kids(inside)
    }

    fn faces(&mut self, cx: &mut Cx, rail: &Rail, hover: bool, tight: bool, width: f32, now: i64) -> Vec<Node<Msg>> {
        let all = self.seen.len();
        let count = if tight { 1 } else { all - self.widths(cx, rail).iter().position(|one| *one <= width + 0.5).unwrap_or(all - 1) };
        self.shown = self.seen.iter().zip(&self.turns).filter(|(_, turn)| **turn < count).map(|(agent, _)| agent.id.clone()).collect();
        self.crew.begin(cx, hover);
        let (face, gap) = sizes(rail);
        // Podskok zaczyna się od pierwszej twarzy i idzie dalej.
        let since = cx.since((ID, "podskok"), hover as usize).filter(|_| hover && !cx.still);
        let (server, away) = self.bot.as_ref().map_or((false, false), |bot| (bot.server, bot.trouble.is_some()));
        // Pas jest niższy od paska, a do twarzy należy też kawałek nad nią, pod nią i obok.
        let high = rail.widget() + if rail.strip { 14.0 } else { 0.0 };
        let mut kids = Vec::with_capacity(count + 1);
        for (i, agent) in self.seen.iter().enumerate().filter(|(i, _)| self.turns[*i] < count) {
            let gone = since.map_or(f64::MAX, |since| since - 50.0 * i.min(8) as f64);
            if gone < 450.0 {
                cx.soon();
            }
            let hop = if (0.0..450.0).contains(&gone) { keys(gone as f32 / 450.0, &[(0.4, 1.0)], EASE, 0.0) } else { 0.0 };
            let unread = self.unread.contains(&agent.id);
            let who = Who { hop, ..Who::of(agent, unread) };
            let face = self.crew.face(cx, face_id(&agent.id), &who, face, true).tip(words::whole(agent, unread, now));
            let field = stack([face]).size(sizes(rail).0 + gap, high).id(("openbot-pole", &agent.id));
            // Agenci z tego komputera poleceń stąd nie przyjmują, więc ich twarz otwiera całą listę.
            kids.push(if server { field.click(Msg::Open(Some(agent.id.clone()))) } else { field });
        }
        let start = if tight { 0.0 } else { BEFORE - gap / 2.0 };
        let mut crowd = row(kids).pad(Edges { l: start, ..Edges::default() }).min_w(if tight { 0.0 } else { rail.picture });
        if count < all && !tight {
            crowd = crowd.kid(more(all - count).margin(Edges { l: gap / 2.0 + 1.0, ..Edges::default() }));
        }
        vec![if away { crowd.layer().id((ID, "twarze")).opacity(0.45) } else { crowd }]
    }

    fn robot(&self, cx: &mut Cx, rail: &Rail, hover: bool, tight: bool) -> Vec<Node<Msg>> {
        let theme = theme::now();
        let runs = words::alive(self.bot.as_ref());
        let grown = 1.0 + 0.08 * cx.on((ID, "znak"), hover, SPRING);
        let seen = cx.ease((ID, "działa"), if runs { 1.0 } else { 0.5 }, over(200.0, PLAIN));
        let since = cx.since((ID, "podskok"), hover as usize).filter(|gone| hover && !cx.still && *gone < 800.0);
        if since.is_some() {
            cx.soon();
        }
        let gone = since.map_or(f32::MAX, |gone| gone as f32);
        let lid = if (100.0..800.0).contains(&gone) { keys((gone - 100.0) / 700.0, &[(0.2, 0.1), (0.4, 1.0), (0.6, 0.1)], PLAIN, 1.0) } else { 1.0 };
        let nod = if gone < 600.0 { keys(gone / 600.0, &[(0.4, -1.3)], EASE, 0.0) } else { 0.0 };
        let sign = icon(SIGN, rail.sign + 2.0).opacity(seen).part(part("eyes").mat(Mat::scale(1.0, lid).around(pt(10.0, 11.05)))).part(part("mast").mat(Mat::shift(0.0, nod)));
        let (side, right, below, ring) = if rail.low { (6.0, 0.0, 1.0, 1.5) } else { (8.0, 2.0, 3.0, 2.0) };
        let dot = |grow: f32, color| blank().place(Place { r: Some(right - grow), b: Some(below - grow), ..Place::default() }).size(side + 2.0 * grow, side + 2.0 * grow).round(side / 2.0 + grow).fill(color);
        // Kropka: działa. Ma obwódkę z koloru szkła, żeby nie zlewała się z rysunkiem.
        let sign = stack([sign]).size(rail.picture, rail.picture).layer().id((ID, "robot")).mat(Mat::scale(grown, grown)).when(runs, |sign| sign.kid(dot(ring, theme.solid)).kid(dot(0.0, theme.accent)));
        if tight {
            return vec![sign];
        }
        let (name, what) = self.names(rail);
        let names = if rail.low { row([name.shrink(0.0)]).gap(6.0).kids(what) } else { column([name.margin(Edges { b: -1.0, ..Edges::default() })]).kids(what) };
        vec![sign, names.flex().clip()]
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<Act> {
        let Msg::Open(about) = message;
        let area = cx.place(about.as_deref().map_or_else(|| ID.into(), face_id))?;
        Some(Act::Open { area, about })
    }
}

/// Sam znak albo sama jedna twarz.
pub fn small(rail: &Rail) -> f32 {
    rail.cell + 8.0
}
fn gap(rail: &Rail) -> f32 {
    if rail.low { 6.0 } else { 9.0 }
}
/// Prawy margines z obwódką, gdy obok znaku jest napis.
fn after(rail: &Rail) -> f32 {
    if rail.low { 10.0 } else { 14.0 }
}

#[cfg(test)]
mod tests {
    use super::{super::Status, *};
    use crate::look::{Bar, Glass};
    use canvas::{geom::{Point, Size}, gfx::Gfx, stage::{Button, Pointer, Stage, View}};
    use std::rc::Rc;

    struct Panel {
        widget: Widget,
        rail: Rail,
        room: f32,
        acts: Vec<Act>,
    }
    impl View for Panel {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            let width = self.widget.fit(cx, &self.rail, self.room);
            row([self.widget.node(cx, &self.rail, width)]).pad(Edges::sides(0.0, 10.0)).h(Len::Part(1.0))
        }
        fn update(&mut self, message: Msg, cx: &mut Cx) {
            self.acts.extend(self.widget.update(message, cx));
        }
    }

    fn crew(states: &[(&str, Status)]) -> Bot {
        let agents = states.iter().map(|(name, status)| Agent { id: format!("id-{name}"), name: Some(name.to_string()), status: Some(*status), ..Agent::default() }).collect();
        Bot { server: true, agents: Some(agents), ..Bot::default() }
    }
    fn stage(bot: Bot, bar: Bar) -> Stage<Panel> {
        let size = Size { w: 400.0, h: bar.height };
        let mut widget = Widget { crew: Crew::seeded(3), clock: || 1_798_000_000, ..Widget::default() };
        widget.set(Some(bot));
        let mut s = Stage::new(Panel { widget, rail: Rail::new(&bar), room: f32::INFINITY, acts: Vec::new() }, Cx::new(Rc::new(Gfx::new().unwrap()), size, 1.0));
        s.frame(0.0);
        s
    }
    fn four() -> Bot {
        crew(&[("Darek", Status::Ready), ("Ada", Status::Ready), ("Celina", Status::Working), ("Bruno", Status::Ready)])
    }
    fn click(s: &mut Stage<Panel>, x: f32, y: f32) -> Option<Act> {
        s.pointer(Pointer::Down(Button::Left, Point { x, y }), 1.0);
        s.pointer(Pointer::Up(Button::Left, Point { x, y }), 2.0);
        s.view.acts.pop()
    }
    fn faces(s: &Stage<Panel>) -> Vec<&str> {
        ["Ada", "Bruno", "Celina", "Darek"].into_iter().filter(|name| s.cx.place(face_id(&format!("id-{name}"))).is_some()).collect()
    }

    #[test]
    fn the_widget_is_as_wide_as_the_faces_that_fit() {
        let mut s = stage(four(), Bar::default());
        let widths = s.view.widget.widths(&s.cx, &s.view.rail);
        assert_eq!((widths.len(), widths[0]), (4, 5.0 + 5.0 + 4.0 * 24.0 + 3.0 * 4.0 + 10.0));
        assert!(widths.windows(2).all(|pair| pair[0] > pair[1]), "{widths:?}");
        let fit = |s: &Stage<Panel>, room| s.view.widget.fit(&s.cx, &s.view.rail, room);
        assert_eq!([f32::INFINITY, widths[0] - 1.0, widths[2], 10.0].map(|room| fit(&s, room)), [widths[0], widths[1], widths[2], 42.0]);
        assert_eq!(faces(&s), ["Ada", "Bruno", "Celina", "Darek"]);
        s.view.room = widths[2];
        s.frame(1.0);
        assert_eq!((faces(&s), s.said().collect::<Vec<_>>()), (vec!["Ada", "Celina"], vec!["+2"]));
        s.view.room = 10.0;
        s.frame(2.0);
        assert_eq!((faces(&s), s.said().count()), (vec!["Celina"], 0), "sama jedna twarz, bez liczby");
        assert_eq!(s.cx.place(face_id("id-Celina")).unwrap().center().x, 10.0 + 21.0);
    }

    #[test]
    fn who_stands_keeps_the_place_until_somebody_more_urgent_comes() {
        let mut s = stage(crew(&[("Ada", Status::Ready), ("Bruno", Status::Working), ("Celina", Status::Ready), ("Darek", Status::Ready)]), Bar::default());
        s.view.room = s.view.widget.widths(&s.cx, &s.view.rail)[2];
        let see = |s: &mut Stage<Panel>, bot: &[(&str, Status)]| {
            s.view.widget.set(Some(crew(bot)));
            s.frame(1.0);
            faces(s).join(" ")
        };
        let calm = [("Ada", Status::Ready), ("Bruno", Status::Ready), ("Celina", Status::Ready), ("Darek", Status::Ready)];
        let with = |i: usize, status| { let mut all = calm; all[i].1 = status; all };
        assert_eq!(see(&mut s, &with(3, Status::Working)), "Ada Darek");
        assert_eq!(see(&mut s, &calm), "Ada Darek", "kto już stoi, zostaje");
        assert_eq!(see(&mut s, &with(1, Status::NeedsPerson)), "Ada Bruno");
        s.view.widget.talking(Some("id-Celina".into()));
        s.view.widget.unread(vec!["id-Darek".into()]);
        s.frame(1.0);
        assert_eq!(faces(&s), ["Celina", "Darek"], "najpierw ten, z kim się rozmawia, potem nowa odpowiedź");
    }

    #[test]
    fn a_click_opens_the_conversation_at_the_face() {
        let mut s = stage(four(), Bar::default());
        let face = s.cx.place(face_id("id-Bruno")).unwrap();
        assert_eq!((face.w, face.x), (24.0, 10.0 + 10.0 + 28.0));
        let open = |about: Option<&str>, area| Some(Act::Open { area, about: about.map(Into::into) });
        assert_eq!(click(&mut s, face.x + 5.0, 24.0), open(Some("id-Bruno"), face));
        assert_eq!(click(&mut s, face.x - 1.5, 5.0), open(Some("id-Bruno"), face), "obok i nad twarzą też");
        let whole = s.cx.place(ID).unwrap();
        assert_eq!(click(&mut s, 11.0, 24.0), open(None, whole));
        s.view.widget.set(Some(Bot { server: false, running: true, ..four() }));
        s.frame(3.0);
        assert_eq!(click(&mut s, face.x + 5.0, 24.0), open(None, whole), "agenci stąd nie przyjmują poleceń");
        // Na pasie trafia się też przy samej krawędzi ekranu.
        let mut s = stage(four(), Bar { height: 32.0, look: Glass::Strip, ..Bar::default() });
        let face = s.cx.place(face_id("id-Darek")).unwrap();
        assert_eq!((face.w, click(&mut s, face.x + 5.0, 0.0)), (20.0, open(Some("id-Darek"), face)));
        assert!(matches!(click(&mut s, 11.0, 31.0), Some(Act::Open { about: None, .. })));
    }

    #[test]
    fn without_agents_there_is_a_sign_and_a_word() {
        let mut s = stage(Bot { installed: true, ..Bot::default() }, Bar::default());
        assert_eq!(s.said().collect::<Vec<_>>(), ["OpenBot", "Wyłączony"]);
        assert_eq!(s.due(), None, "nic się nie rusza");
        let natural = s.view.widget.natural(&s.cx, &s.view.rail);
        assert!((100.0..130.0).contains(&natural), "{natural}");
        assert_eq!(s.cx.place(ID).unwrap().w.round(), natural.round());
        assert_eq!([natural.min(BRIEF), 80.0].map(|room| s.view.widget.fit(&s.cx, &s.view.rail, room)), [natural.min(BRIEF), 42.0]);
        s.view.room = 80.0;
        s.frame(1.0);
        assert_eq!(s.said().count(), 0);
        s.view.widget.set(None);
        s.view.room = 400.0;
        s.frame(2.0);
        assert_eq!(s.said().collect::<Vec<_>>(), ["OpenBot"], "jeszcze nic nie wiadomo");
        assert!(matches!(click(&mut s, 40.0, 24.0), Some(Act::Open { about: None, .. })));
    }

    #[test]
    fn faces_hop_one_after_another_and_every_one_has_its_own_tip() {
        let mut s = stage(four(), Bar::default());
        s.view.widget.unread(vec!["id-Ada".into()]);
        s.cx.motion.still = false;
        s.frame(1.0);
        let face = s.cx.place(face_id("id-Ada")).unwrap().center();
        s.pointer(Pointer::Move(face), 10.0);
        s.frame(10.0);
        s.frame(190.0);
        let lift = |s: &Stage<Panel>, i: usize| s.root.kids[0].kids.iter().filter(|kid| kid.kids.len() == 1).nth(i).unwrap().mat.y;
        assert!(lift(&s, 0) < lift(&s, 3) - 1.0, "{} {}", lift(&s, 0), lift(&s, 3));
        s.frame(600.0);
        assert!(s.cx.orders.iter().any(|order| matches!(order, canvas::stage::Order::Tip(Some((text, _))) if text == "Ada, nowa odpowiedź")), "{:?}", s.cx.orders);
    }

    #[test]
    fn turned_off_animations_ask_for_nothing() {
        let mut s = stage(four(), Bar::default());
        assert!(s.due().is_some_and(|due| due > 0.0), "pora na następny ruch");
        s.cx.motion.still = true;
        s.frame(1.0);
        assert_eq!(s.due(), None);
    }
}
