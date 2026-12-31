//! Okienko z ukrytymi ikonami: ikony zasobnika, a pod nimi obciążenie komputera, jeśli zegary nie stoją na pasku.

use crate::{
    keys,
    meters::{circle, Gauge, Load, Shown, ORDER, VIEW},
    popup::{Frame, Popup, ROOM},
    reel::{Reel, Roll},
    theme::{self, Theme},
    touch::{grown, pose, Pose},
    Tell,
};
use canvas::{
    color::CLEAR,
    curve::{keys as frames, over, Curve, OUT, PLAIN, SPRING},
    geom::{Edges, Mat, Rect},
    gfx::Picture,
    node::{blank, column, draw, picture, row, stack, text, Id, Node, Pack, Place, Role, Side},
    stage::{Cx, Key, View},
    text::Run,
};
use words::pick;

const ACROSS: usize = 8;
/// Co ile zegary pytają o nowe wartości.
const EVERY: f64 = 1500.0;
/// Łuk przeskakuje cel, cofa się i osiada.
const SWING: Curve = Curve::Table(&[(0.0, 0.0), (0.07, 0.32), (0.18, 0.93), (0.27, 1.09), (0.32, 1.11), (0.44, 1.04), (0.56, 0.985), (0.66, 0.99), (0.80, 1.005), (1.0, 1.0)]);
/// Liczba zwalnia tak jak `1 - (1 - t)³`.
const COUNT: Curve = Curve::Bezier(0.215, 0.61, 0.355, 1.0);

/// O co okienko prosi program.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Ukryte ikony (`tray_icons`). Odpowiedź, tak samo jak zdarzenie `tray`, wraca do `set`.
    Icons,
    /// Kliknięcie dla właściciela ikony (`tray_click`): identyfikator i `left`, `double` albo `right`.
    Click(String, &'static str),
    /// Obciążenie komputera (`load_state`). Odpowiedź wraca do `load` z tym samym numerem.
    Load(u32),
    /// Menedżer zadań (`system` z akcją `tasks`).
    Tasks,
    /// Ustawienia Windows (`open_from_popup`).
    Open(&'static str),
    /// Zamknij okienko (`close_popup`).
    Close,
}

/// Ikona programu w zasobniku.
#[derive(Clone, Default)]
pub struct Icon {
    pub id: String,
    pub tip: String,
    pub image: Option<Picture>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Click(String, &'static str),
    Press(Gauge),
    Roll(Roll),
}

pub struct Card {
    tell: Tell<Act>,
    frame: Frame,
    icons: Vec<Icon>,
    /// Zegary stoją na pasku, więc tu zostają same ikony.
    outside: bool,
    shown: Shown,
    load: Option<Load>,
    /// Numer pytania o obciążenie. Spóźniona odpowiedź sprzed zamknięcia niczego nie zmienia.
    turn: u32,
    /// Kiedy zapytać znowu; przed pierwszą klatką z odpowiedzią jeszcze nie wiadomo.
    next: Option<f64>,
    came: bool,
    /// Rośnie z każdym otwarciem: kółka ruszają wtedy od zera.
    times: usize,
    reel: Reel,
}

impl Card {
    pub fn new(tell: Tell<Act>) -> Self {
        Card { tell, frame: Frame::hugging(), icons: Vec::new(), outside: false, shown: Shown::default(), load: None, turn: 0, next: None, came: false, times: 0, reel: Reel::default() }
    }

    /* ---- co mówi program ---- */

    pub fn set(&mut self, icons: Vec<Icon>, cx: &mut Cx) {
        self.icons = icons;
        cx.redraw();
    }
    /// Czy zegary stoją na pasku (`meters` z `center_state` i zdarzenia `parts`).
    pub fn parts(&mut self, meters: bool, cx: &mut Cx) {
        if self.outside != meters {
            self.outside = meters;
            self.measure();
            cx.redraw();
        }
    }
    /// Które zegary mają być widoczne (`gauges_state` i zdarzenie `gauges`).
    pub fn show(&mut self, shown: Shown, cx: &mut Cx) {
        self.shown = shown;
        cx.redraw();
    }
    /// Odpowiedź na `Act::Load` z tym numerem. Po nieudanej zostają poprzednie wartości.
    pub fn load(&mut self, turn: u32, answer: Option<Load>, cx: &mut Cx) {
        if turn != self.turn {
            return;
        }
        if let Some(mut load) = answer {
            // Bez dysków w odpowiedzi zostają te z poprzedniej.
            if load.disks.is_empty() {
                load.disks = self.load.take().map(|old| old.disks).unwrap_or_default();
            }
            self.load = Some(load);
        }
        self.came = true;
        cx.redraw();
    }

    fn act(&self, act: Act) {
        (self.tell)(act);
    }
    /// Pyta o obciążenie, o ile ktoś je widzi.
    fn measure(&mut self) {
        self.turn += 1;
        (self.next, self.came) = (None, false);
        if self.frame.is_open() && !self.outside {
            self.act(Act::Load(self.turn));
        }
    }

    /* ---- ikony ---- */

    fn icon(&self, cx: &mut Cx, theme: &Theme, at: usize, wide: f32) -> Node<Msg> {
        let icon = &self.icons[at];
        let id = Id::from("icon").of(icon.id.as_str());
        let (hovered, pressed) = (cx.hovered(id), cx.pressed(id));
        let part = cx.on(id.of("lit"), hovered, over(120.0, PLAIN));
        let mat = pose(cx, id.of("pose"), hovered, pressed, Pose { y: -1.0, ..grown(1.2) }, grown(0.84));
        let turn = cx.play(id.of("jiggle"), usize::from(hovered), 500.0).filter(|_| hovered).map_or(0.0, |t| frames(t, &[(0.0, 0.0), (0.25, -7.0), (0.55, 5.0), (0.8, -2.0), (1.0, 0.0)], OUT, 0.0));
        let image = icon.image.clone().map(|image| {
            // Tylko ta, która się rusza, potrzebuje własnej warstwy.
            picture(image, 20.0, 20.0).when(hovered || mat != Mat::ID, |node| node.mat(mat.then(&Mat::turn(turn))).sharp(if hovered { 1.2 } else { 1.0 }))
        });
        let name = if icon.tip.is_empty() { pick("Ikona zasobnika", "Tray icon") } else { &icon.tip };
        let say = |button| Msg::Click(icon.id.clone(), button);
        row(image).id(id).size(wide, 42.0).pack(Pack::Center).round(13.0).when(part > 0.0, |node| node.fill(theme.raised.fade(part)))
            .click(say("left")).double(say("double")).context(say("right")).role(Role::Button, name.to_owned()).tip(icon.tip.clone())
    }

    /* ---- kółka ---- */

    fn sees(&self, gauge: Gauge) -> bool {
        match gauge {
            Gauge::Cpu => self.shown.cpu,
            Gauge::Memory => self.shown.memory,
            Gauge::Disk => self.shown.disk,
            // Temperatury procesora Windows zwykle nie zdradza, a zegar bez odczytu tylko zajmowałby miejsce.
            Gauge::CpuHeat => self.shown.cpu_heat && self.load.as_ref().is_some_and(|load| load.cpu_heat.is_some()),
            Gauge::GpuHeat => self.shown.gpu_heat,
        }
    }

    fn meter(&self, cx: &mut Cx, theme: &Theme, gauge: Gauge) -> Node<Msg> {
        let id = Id::from("load").of(gauge as usize);
        let value = self.load.as_ref().and_then(|load| load.reading(gauge));
        let goal = value.map_or(0.0, |value| gauge.part(value));
        let part = cx.enter(id.of("arc").of(self.times), 0.0, goal, over(1100.0, SWING));
        let tone = cx.tint(id.of("tone"), gauge.tone(value, theme), over(400.0, PLAIN));
        // Krótszy od procenta byłby samą kropką.
        let (tone, track) = (if goal < 1.0 { CLEAR } else { tone }, theme.raised);
        let ring = draw(VIEW, VIEW, move |r: Rect, _| circle(r.center(), 24.0, 4.5, track, part, tone));
        let words = match (value, &self.load) {
            (Some(value), _) => {
                let now = cx.enter(id.of("number").of(self.times), 0.0, value, over(420.0, COUNT)).round().to_string();
                let unit = Run { from: now.len() as u32, len: 1, weight: Some(500), size: Some(10.0), color: Some(theme.muted), ..Run::default() };
                text(format!("{now}{}", if gauge.heat() { "°" } else { "%" })).runs(vec![unit])
            }
            (None, Some(_)) => text("–"),
            (None, None) => text(""),
        };
        let hovered = cx.hovered(id);
        let size = cx.ease(id.of("grow"), if hovered { 1.07 } else { 1.0 }, SPRING);
        let ring = stack([ring, words.font(15.0, 600).tabular().spacing(-0.01).shrink(0.0)]).size(VIEW, VIEW).mat(Mat::scale(size, size)).sharp(if size == 1.0 { 1.0 } else { 1.07 });
        let name = match gauge {
            Gauge::Cpu | Gauge::CpuHeat => pick("Procesor", "Processor"),
            Gauge::Memory => pick("Pamięć", "Memory"),
            Gauge::Disk => pick("Dysk", "Disk"),
            Gauge::GpuHeat => pick("Grafika", "Graphics"),
        };
        let hint = self.load.as_ref().map_or(String::new(), |load| load.hint(gauge, words::english()));
        let said = if hint.is_empty() { name.to_owned() } else { format!("{name}: {hint}") };
        column([ring, text(name).font(11.5, 400).ink(theme.muted)]).id(id).flex().align(Side::Center).gap(7.0).click(Msg::Press(gauge)).role(Role::Button, said).tip(hint)
    }

    fn gauges(&self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let shown: Vec<_> = ORDER.into_iter().filter(|gauge| self.sees(*gauge)).collect();
        // Obciążenie po lewej, temperatury po prawej.
        let first = shown.iter().position(|gauge| gauge.heat()).filter(|at| *at > 0);
        let all: Vec<_> = shown.iter().enumerate().map(|(at, gauge)| {
            let node = self.meter(cx, theme, *gauge);
            node.when(first == Some(at), |node| node.pad(Edges { l: 1.0, ..Edges::default() }).kid(blank().w(1.0).place(Place { l: Some(0.0), t: Some(0.0), b: Some(0.0), r: None }).fill(theme.line)))
        }).collect();
        row(all).align(Side::Start).id("load").pad(Edges::css(13.0, 4.0, 11.0, 4.0)).round(16.0).fill(theme.shade).edge(1.0, theme.line).role(Role::None, pick("Obciążenie komputera", "Load"))
    }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, _: &mut Cx) {
        self.times += 1;
        self.reel.top();
        self.act(Act::Icons);
        self.measure();
    }
    fn closed(&mut self, _: &mut Cx) {
        self.measure();
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        if std::mem::take(&mut self.came) {
            self.next = Some(cx.now + EVERY);
        }
        if let Some(next) = self.next.filter(|_| self.frame.is_open()) {
            let left = next - cx.now;
            if left <= 0.0 {
                self.measure();
            } else {
                cx.later(left);
            }
        }
        let mut kids = Vec::new();
        if !self.icons.is_empty() {
            let (count, wide) = (self.icons.len(), (cx.size.w - 2.0 * (ROOM.0 + 1.0 + 12.0) - 2.0 * (ACROSS - 1) as f32) / ACROSS as f32);
            let rows: Vec<_> = (0..count).step_by(ACROSS).map(|first| row((first..count.min(first + ACROSS)).map(|at| self.icon(cx, &theme, at, wide)).collect::<Vec<_>>()).gap(2.0)).collect();
            // Lista wystaje o tyle, ile ma obwódka, bo inaczej przycinałaby ją na skrajnych ikonach.
            let list = self.reel.node(cx, "icons".into(), column(rows).gap(2.0).pad(Edges::all(2.0)), Msg::Roll).margin(Edges::all(-2.0)).role(Role::None, pick("Ukryte ikony", "Hidden icons"));
            kids.push(self.frame.enter(cx, list).shrink(1.0));
        } else if self.outside {
            let words = text(pick("Brak ukrytych ikon", "No hidden icons")).role(Role::Text, "").ink(theme.muted).own(Side::Center).margin(Edges::all(10.0));
            kids.push(self.frame.enter(cx, words));
        }
        if !self.outside {
            let load = self.gauges(cx, &theme);
            kids.push(self.frame.enter(cx, load));
        }
        self.frame.node(cx, vec![column(kids).gap(12.0).pad(Edges::all(12.0)).shrink(1.0)])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Click(id, button) => self.act(Act::Click(id, button)),
            Msg::Press(Gauge::Cpu | Gauge::Memory) => self.act(Act::Tasks),
            Msg::Press(Gauge::Disk) => self.act(Act::Open("ms-settings:storagesense")),
            Msg::Press(_) => (),
            Msg::Roll(roll) => self.reel.update(cx, "icons".into(), roll),
        }
    }

    fn key(&mut self, key: Key, _: &mut Cx) -> bool {
        let used = matches!(key, Key::Down(keys::ESCAPE, _));
        if used {
            self.act(Act::Close);
        }
        used
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.reel.show(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meters::{Disk, Space};
    use canvas::{geom::Size, gfx::Gfx, stage::{Button, Mods, Pointer, Stage}};
    use std::{cell::RefCell, rc::Rc};

    type Asked = Rc<RefCell<Vec<Act>>>;

    fn icons(count: usize) -> Vec<Icon> {
        (0..count).map(|i| Icon { id: format!("i{i}"), tip: if i == 0 { String::new() } else { format!("Program {i}") }, image: None }).collect()
    }
    fn load(cpu: f32) -> Load {
        let gb = 1u64 << 30;
        Load { cpu, memory: Space { used: 18 * gb, total: 32 * gb }, disks: vec![Disk { letter: "C".into(), used: 90 * gb, total: 100 * gb }], cpu_heat: None, gpu: None }
    }
    fn opened(count: usize, meters: bool) -> (Stage<Card>, Asked) {
        let asked = Asked::default();
        let tell = asked.clone();
        let mut stage = Stage::new(Card::new(Rc::new(move |act| tell.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 400.0, h: 460.0 }, 1.0));
        stage.view.parts(meters, &mut stage.cx);
        stage.view.set(icons(count), &mut stage.cx);
        stage.view.frame.open(None, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        go(&mut stage, 0.0, 600.0);
        (stage, asked)
    }
    fn go(stage: &mut Stage<Card>, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            stage.frame(now);
            now += 20.0;
        }
    }
    fn high(stage: &Stage<Card>) -> f32 {
        stage.cx.place("card").unwrap().h.round()
    }
    fn says(stage: &Stage<Card>, words: &str) -> bool {
        stage.said().any(|text| text == words)
    }

    #[test]
    fn icons_alone_are_a_low_card_by_the_bar() {
        let (mut stage, asked) = opened(6, true);
        assert_eq!((high(&stage), stage.cx.place("card").unwrap().bottom()), (68.0, 450.0));
        assert_eq!(stage.roles().filter(|(_, role, ..)| *role == Role::Button).count(), 6);
        assert!(stage.roles().any(|(_, _, name, ..)| name == pick("Ikona zasobnika", "Tray icon")));
        assert_eq!(*asked.borrow(), [Act::Icons], "zegary na pasku mierzą same");
        assert_eq!(stage.due(), None);
        stage.view.set(Vec::new(), &mut stage.cx);
        stage.frame(700.0);
        assert!(says(&stage, pick("Brak ukrytych ikon", "No hidden icons")));
        assert_eq!(high(&stage), 64.0);
        assert!(stage.key(Key::Down(keys::ESCAPE, Mods::default()), 710.0));
        assert_eq!(asked.borrow().last(), Some(&Act::Close));
    }

    #[test]
    fn every_button_of_the_mouse_reaches_the_icon() {
        let (mut stage, asked) = opened(3, true);
        let p = stage.cx.place(Id::from("icon").of("i1")).unwrap().center();
        for (button, now) in [(Button::Left, 700.0), (Button::Left, 800.0), (Button::Right, 2000.0)] {
            stage.pointer(Pointer::Down(button, p), now);
            stage.pointer(Pointer::Up(button, p), now + 10.0);
            stage.frame(now + 20.0);
        }
        let sent = |button| Act::Click("i1".into(), button);
        assert_eq!(asked.borrow()[1..], [sent("left"), sent("double"), sent("right")]);
    }

    #[test]
    fn the_meters_grow_from_zero_and_ask_again_while_open() {
        let (mut stage, asked) = opened(0, false);
        let turn = stage.view.turn;
        assert_eq!(*asked.borrow(), [Act::Icons, Act::Load(turn)]);
        stage.view.load(turn, Some(load(16.0)), &mut stage.cx);
        stage.frame(620.0);
        assert!(says(&stage, "0%"));
        go(&mut stage, 640.0, 1800.0);
        assert!(says(&stage, "16%") && says(&stage, "56%") && says(&stage, "90%") && says(&stage, "–"), "karta nie podaje temperatury");
        assert!(!stage.said().any(|text| text == "°"));
        assert!(stage.due().is_some_and(|due| (2100.0..2130.0).contains(&due)), "{:?}", stage.due());
        go(&mut stage, 2100.0, 2140.0);
        assert_eq!(asked.borrow().len(), 3, "czeka na odpowiedź, zanim zapyta znowu");
        stage.view.load(turn, Some(load(99.0)), &mut stage.cx);
        go(&mut stage, 2160.0, 2600.0);
        assert!(says(&stage, "16%"), "spóźniona odpowiedź się nie liczy");

        for (gauge, act) in [(Gauge::Memory, Act::Tasks), (Gauge::Disk, Act::Open("ms-settings:storagesense"))] {
            assert!(stage.press(Id::from("load").of(gauge as usize), 2600.0));
            assert_eq!(asked.borrow().last(), Some(&act));
        }
        stage.view.show(Shown { disk: false, ..Shown::default() }, &mut stage.cx);
        go(&mut stage, 2620.0, 2660.0);
        assert!(!says(&stage, "90%"));

        stage.view.frame.close(&mut stage.cx);
        stage.view.closed(&mut stage.cx);
        go(&mut stage, 2700.0, 6000.0);
        assert_eq!((stage.due(), asked.borrow().len()), (None, 5), "zamknięte o nic nie pyta");
        stage.view.frame.open(None, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        stage.frame(6020.0);
        assert!(says(&stage, "0%"), "po otwarciu znowu od zera");
    }

    #[test]
    fn many_icons_scroll_and_the_meters_stay() {
        let (mut stage, _) = opened(90, false);
        assert_eq!(high(&stage), 440.0);
        let place = stage.cx.place("load").unwrap();
        assert!((place.bottom() - 437.0).abs() < 0.6, "{place:?}");
        let icon = Id::from("icon").of("i0");
        let before = stage.cx.place(icon).unwrap();
        stage.pointer(Pointer::Wheel(-1.0, before.center()), 700.0);
        go(&mut stage, 700.0, 900.0);
        assert_eq!(stage.cx.place(icon).map_or(-100.0, |r| r.y - before.y), -100.0);
    }

    #[test]
    fn tab_goes_over_the_icons_and_then_the_meters() {
        let (mut stage, asked) = opened(90, false);
        let mut now = 700.0;
        let mut press = |stage: &mut Stage<Card>, code, shift| {
            stage.key(Key::Down(code, Mods { shift, ..Mods::default() }), now);
            go(stage, now, now + 240.0);
            now += 260.0;
        };
        press(&mut stage, keys::TAB, false);
        assert!(stage.cx.ringed(Id::from("icon").of("i0")));
        press(&mut stage, keys::TAB, true);
        assert!(stage.cx.ringed(Id::from("load").of(Gauge::GpuHeat as usize)), "za pierwszą ikoną jest ostatni zegar");
        for _ in 0..4 {
            press(&mut stage, keys::TAB, true);
        }
        let last = Id::from("icon").of("i89");
        let (icon, load) = (stage.cx.place(last).unwrap(), stage.cx.place("load").unwrap());
        assert!(stage.cx.ringed(last) && icon.bottom() <= load.y, "lista sama do niej dojechała: {icon:?}");
        press(&mut stage, keys::ENTER, false);
        assert_eq!(asked.borrow().last(), Some(&Act::Click("i89".into(), "left")));
    }
}
