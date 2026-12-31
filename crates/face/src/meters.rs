//! Zegary obciążenia na pasku: procesor, pamięć, dysk i temperatury. Program mierzy co dwie sekundy, więc liczba i łuk ruszają się
//! oszczędnie (`Motion::glide`), a kółko ma własną warstwę i przerysowuje się tylko to, które się zmieniło.

use crate::{
    rail::{Rail, Widths},
    theme::{self, Dress, Theme},
};
use canvas::{
    color::{Color, CLEAR},
    curve::SPRING,
    geom::{Edges, Mat, Point, Rect},
    gfx::{pen, Cmd, Shape},
    layout::measure,
    node::*,
    stage::Cx,
    svg::Path,
};
use serde::Deserialize;
use std::rc::Rc;

/// Bok rysunku kółka, zegarów i limitów.
pub(crate) const VIEW: f32 = 54.0;
/// Ile trwa zmiana liczby i od jakiej zmiany kółko rysuje się na nowo.
pub(crate) const GLIDE: (f32, f32) = (600.0, 0.5);
/// O tyle rośnie kółko pod wskaźnikiem.
const GROWN: f32 = 1.07;

/// Jak `words::pick`, ale język podaje ten, kto pyta: próby sprawdzają oba naraz.
pub(crate) fn pick<T>(polish: T, english: T, en: bool) -> T {
    if en { english } else { polish }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gauge {
    Cpu,
    Memory,
    Disk,
    CpuHeat,
    GpuHeat,
}

/// Które zegary człowiek chce widzieć. Zgodne z `load::Shown` w programie.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub cpu: bool,
    pub memory: bool,
    pub disk: bool,
    pub cpu_heat: bool,
    pub gpu_heat: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Shown { cpu: true, memory: true, disk: true, cpu_heat: true, gpu_heat: true }
    }
}

/// Miejsce na dysku albo w pamięci, w bajtach.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Space {
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Disk {
    pub letter: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Card {
    pub name: String,
    pub heat: f32,
}

/// Odczyt z programu. `cpu_heat` i `gpu` są puste, gdy nikt ich nie podaje.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Load {
    pub cpu: f32,
    pub memory: Space,
    pub disks: Vec<Disk>,
    pub cpu_heat: Option<f32>,
    pub gpu: Option<Card>,
}

/// Ile procent jest zajęte.
pub fn share(used: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (used as f64 / total as f64 * 100.0).round() as f32 }
}

/// Liczba tak, jak pisze ją `Intl.NumberFormat`: najwyżej tyle miejsc po przecinku, bez zer na końcu.
fn number(value: f64, digits: i32, en: bool) -> String {
    let k = 10f64.powi(digits);
    let text = ((value * k).round() / k).to_string();
    let (whole, rest) = text.split_once('.').map_or((text.as_str(), None), |(whole, rest)| (whole, Some(rest)));
    // Polski oddziela tysiące dopiero od pięciu cyfr.
    let whole = match whole.len() {
        n if n > if en { 3 } else { 4 } => format!("{}{}{}", &whole[..n - 3], pick('\u{a0}', ',', en), &whole[n - 3..]),
        _ => whole.to_owned(),
    };
    rest.map_or(whole.clone(), |rest| format!("{whole}{}{rest}", pick(',', '.', en)))
}

/// „93,1 GB”, „410 GB”, „2,7 TB”.
pub fn size(bytes: u64, en: bool) -> String {
    let value = bytes as f64 / (1u64 << 30) as f64;
    if value < 1000.0 { format!("{} GB", number(value, i32::from(value < 100.0), en)) } else { format!("{} TB", number(value / 1024.0, 1, en)) }
}

impl Load {
    /// Dysk z systemem, a bez niego pierwszy z listy.
    fn system(&self) -> Option<&Disk> {
        self.disks.iter().find(|disk| disk.letter == "C").or(self.disks.first())
    }

    /// Wartość zegara albo `None`, gdy nikt jej nie podaje.
    pub fn reading(&self, gauge: Gauge) -> Option<f32> {
        match gauge {
            Gauge::Cpu => Some(self.cpu),
            Gauge::Memory => Some(share(self.memory.used, self.memory.total)),
            Gauge::Disk => self.system().map(|disk| share(disk.used, disk.total)),
            Gauge::CpuHeat => self.cpu_heat,
            Gauge::GpuHeat => self.gpu.as_ref().map(|card| card.heat),
        }
    }

    /// Dymek zegara. Dysków może być kilka, każdy w swoim wierszu.
    pub fn hint(&self, gauge: Gauge, en: bool) -> String {
        let size = |bytes| size(bytes, en);
        match gauge {
            Gauge::Cpu => pick(format!("Procesor pracuje na {}%", self.cpu), format!("Processor at {}%", self.cpu), en),
            Gauge::Memory => {
                let (used, total) = (size(self.memory.used), size(self.memory.total));
                pick(format!("Pamięć: zajęte {used} z {total}"), format!("Memory: {used} used of {total}"), en)
            }
            Gauge::Disk => {
                let line = |disk: &Disk| {
                    let (letter, used, free) = (&disk.letter, share(disk.used, disk.total), size(disk.total.saturating_sub(disk.used)));
                    pick(format!("{letter}: zajęte {used}%, wolne {free}"), format!("{letter}: {used}% used, {free} free"), en)
                };
                self.disks.iter().map(line).collect::<Vec<_>>().join("\n")
            }
            Gauge::CpuHeat => self.cpu_heat.map_or(String::new(), |heat| pick(format!("Temperatura procesora: {heat}°C"), format!("Processor temperature: {heat}°C"), en)),
            Gauge::GpuHeat => match &self.gpu {
                Some(Card { name, heat }) => pick(format!("Temperatura {name}: {heat}°C"), format!("{name} temperature: {heat}°C"), en),
                None => pick("Karta graficzna nie podaje temperatury", "The graphics card does not report a temperature", en).to_owned(),
            },
        }
    }
}

pub(crate) const ORDER: [Gauge; 5] = [Gauge::Cpu, Gauge::Memory, Gauge::Disk, Gauge::CpuHeat, Gauge::GpuHeat];

impl Gauge {
    pub fn name(self, en: bool) -> &'static str {
        match self {
            Gauge::Cpu => "CPU",
            Gauge::Memory => "RAM",
            Gauge::Disk => pick("Dysk", "Disk", en),
            Gauge::CpuHeat => "CPU °C",
            Gauge::GpuHeat => "GPU °C",
        }
    }

    pub(crate) fn heat(self) -> bool {
        matches!(self, Gauge::CpuHeat | Gauge::GpuHeat)
    }

    /// Od czego zaczyna się skala: 25 stopni to zimny komputer.
    fn low(self) -> f32 {
        if self.heat() { 25.0 } else { 0.0 }
    }

    pub(crate) fn tone(self, value: Option<f32>, theme: &Theme) -> Color {
        let (warm, hot) = match self {
            Gauge::CpuHeat => (85.0, 92.0),
            Gauge::GpuHeat => (80.0, 88.0),
            _ => (85.0, 95.0),
        };
        match value {
            Some(value) if value >= hot => theme.danger,
            Some(value) if value >= warm => theme.sun,
            _ => theme.accent,
        }
    }

    /// Ile procent kółka zajmuje wartość.
    pub(crate) fn part(self, value: f32) -> f32 {
        ((value - self.low()) / (100.0 - self.low()) * 100.0).clamp(0.0, 100.0)
    }

    /// Nazwa przycisku w oknie.
    pub fn id(self) -> Id {
        ("meters", self as usize).into()
    }
}

/// Ślad koła i łuk od góry. Bez koloru łuku zostaje sam ślad.
pub(crate) fn circle(at: Point, r: f32, width: f32, track: Color, part: f32, tone: Color) -> Vec<Cmd> {
    let mut cmds = vec![Cmd::Line(Shape::Oval(Rect { x: at.x - r, y: at.y - r, w: 2.0 * r, h: 2.0 * r }), track.into(), pen(width))];
    if part > 0.0 && tone.a > 0.0 {
        cmds.push(Cmd::Line(Shape::Path(Rc::new(Path::arc(at, r, 0.0, part.min(100.0) * 3.6)), Mat::ID), tone.into(), pen(width)));
    }
    cmds
}

/// Kółko rośnie na własnej warstwie. Powiększone maluje się dokładniej, a w spoczynku piksel w piksel.
pub(crate) fn grown<M>(node: Node<M>, by: f32) -> Node<M> {
    node.mat(Mat::scale(by, by)).sharp(if by == 1.0 { 1.0 } else { GROWN })
}

pub(crate) fn grow(cx: &mut Cx, id: Id, over: bool) -> f32 {
    cx.ease(id.of("grow"), if over { GROWN } else { 1.0 }, SPRING)
}

/// Pole widgetu: osobne szkło, które rozjaśnia obwódkę, albo miejsce na wspólnym pasie, które rozjaśnia tło. `glow` mówi, jak mocno.
/// Obwódka zabiera piksel z każdej strony także na pasie, gdzie jej nie widać.
pub(crate) fn field<M>(kids: Vec<Node<M>>, rail: &Rail, left: f32, right: f32, glow: f32) -> Node<M> {
    let theme = theme::now();
    let node = row(kids).h(rail.widget()).pad(Edges::css(0.0, right + 1.0, 0.0, left + 1.0));
    match rail.strip {
        true => node.round(theme.small).when(glow > 0.0, |node| node.fill(theme.raised.fade(glow))),
        false => node.glassy(&theme).round(theme.radius).when(glow > 0.0, |node| node.edge(1.0, theme.edge.mix(theme.shine, glow))),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Press(Gauge),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Menedżer zadań: kliknięty procesor albo pamięć.
    Tasks,
    /// Ustawienia miejsca na dysku (`ms-settings:storagesense`).
    Storage,
}

#[derive(Default)]
pub struct Meters {
    /// `None`, dopóki nie przyszedł pierwszy pomiar: kółka są puste i bez liczb.
    load: Option<Load>,
    shown: Shown,
    /// Czy ostatni pomiar podał temperaturę procesora.
    warm: bool,
}

impl Meters {
    /// Co program mówi o obciążeniu.
    pub fn set(&mut self, mut load: Load) {
        self.warm = load.cpu_heat.is_some();
        // Czego nie ma w tym pomiarze, zostaje z poprzedniego.
        if let Some(old) = self.load.take() {
            load.cpu_heat = load.cpu_heat.or(old.cpu_heat);
            if load.disks.is_empty() {
                load.disks = old.disks;
            }
        }
        self.load = Some(load);
    }

    /// Które zegary są widoczne.
    pub fn show(&mut self, shown: Shown) {
        self.shown = shown;
    }

    /// Windows zwykle nie zdradza temperatury procesora, a zegar bez odczytu tylko zajmowałby miejsce.
    fn sees(&self, gauge: Gauge, shape: usize) -> bool {
        let wanted = match gauge {
            Gauge::Cpu => self.shown.cpu,
            Gauge::Memory => self.shown.memory,
            Gauge::Disk => self.shown.disk,
            Gauge::CpuHeat => self.shown.cpu_heat && self.warm,
            Gauge::GpuHeat => self.shown.gpu_heat,
        };
        wanted && !(shape >= 2 && gauge.heat())
    }

    /// Szerokości w trzech postaciach: pełnej, bez podpisów i bez temperatur.
    pub fn widths(&self, cx: &Cx, rail: &Rail) -> Widths {
        let usual = ORDER.map(|gauge| (self.value(gauge), 1.0));
        (0..3).map(|shape| measure(&self.tree(rail, shape, &usual), None, cx.words()).w).collect()
    }

    fn value(&self, gauge: Gauge) -> Option<f32> {
        self.load.as_ref()?.reading(gauge)
    }

    /// Zegary w danej postaci: 0 pełna, 1 bez podpisów, 2 bez podpisów i temperatur.
    pub fn node(&mut self, cx: &mut Cx, rail: &Rail, shape: usize) -> Node<Msg> {
        // Także te, których teraz nie widać: po powrocie nie ruszają od zera.
        let live = ORDER.map(|gauge| {
            let over = cx.hovered(gauge.id());
            let value = self.value(gauge).map(|to| cx.glide(gauge.id().of("value"), Some(gauge.low()), to, GLIDE.0, GLIDE.1));
            (value, grow(cx, gauge.id(), over))
        });
        self.tree(rail, shape, &live)
    }

    fn tree(&self, rail: &Rail, shape: usize, live: &[(Option<f32>, f32); 5]) -> Node<Msg> {
        let (left, right) = if rail.low { (8.0, 8.0) } else if shape > 0 { (5.0, 5.0) } else { (6.0, 12.0) };
        let gap = match (rail.low, shape > 0) {
            (true, true) => 4.0,
            (true, false) => 8.0,
            (false, true) => 5.0,
            (false, false) => 10.0,
        };
        let items = ORDER.into_iter().zip(live).filter(|(gauge, _)| self.sees(*gauge, shape)).map(|(gauge, live)| self.item(rail, gauge, shape, *live)).collect();
        field(items, rail, left, right, 0.0).gap(gap).id("meters").role(Role::None, words::pick("Obciążenie komputera", "Load"))
    }

    fn item(&self, rail: &Rail, gauge: Gauge, shape: usize, (now, grow): (Option<f32>, f32)) -> Node<Msg> {
        let theme = theme::now();
        let en = words::english();
        let goal = self.value(gauge);
        // Łuk znika od razu, gdy cel jest poniżej procenta: krótszy byłby samą kropką.
        let tone = if goal.is_some_and(|goal| gauge.part(goal) >= 1.0) { gauge.tone(goal, &theme) } else { CLEAR };
        let part = now.map_or(0.0, |now| (gauge.part(now) * 10.0).round() / 10.0);
        let (side, width) = if rail.low { ((rail.cell - 4.0).min(16.0), 8.0) } else { (rail.picture, 5.0) };
        let (k, track) = (side / VIEW, theme.raised);
        let ring = draw(side, side, move |r: Rect, _| circle(r.center(), 24.0 * k, width * k, track, part, tone));
        let number = match (now, &self.load) {
            (Some(now), _) => now.round().to_string(),
            (None, Some(_)) => "–".into(),
            (None, None) => String::new(),
        };
        let number = text(number).tabular().shrink(0.0);
        let face = if rail.low { row([ring, number.font(12.0, 600).w(22.0)]).gap(5.0) } else { stack([ring, number.font(11.5, 600)]) };
        let hint = self.load.as_ref().map_or(String::new(), |load| load.hint(gauge, en));
        let name = gauge.name(en);
        let said = if hint.is_empty() { name.to_owned() } else { format!("{name}: {hint}") };
        row([grown(face.id(gauge.id().of("face")), grow)])
            .when(shape == 0, |item| item.kid(text(name).font(12.0, 400).ink(theme.muted).shrink(0.0)))
            .gap(if rail.low { 0.0 } else { 6.0 }).h(rail.cell).id(gauge.id()).tip(hint).role(Role::Button, said).click(Msg::Press(gauge))
    }

    pub fn update(&mut self, message: Msg, _: &mut Cx) -> Option<Act> {
        let Msg::Press(gauge) = message;
        match gauge {
            Gauge::Cpu | Gauge::Memory => Some(Act::Tasks),
            Gauge::Disk => Some(Act::Storage),
            Gauge::CpuHeat | Gauge::GpuHeat => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Bar, Glass};
    use canvas::{
        geom::{pt, Size},
        gfx::Gfx,
        stage::{Pointer, Stage, View},
    };

    struct Show {
        meters: Meters,
        rail: Rail,
        shape: usize,
        done: Vec<Act>,
    }

    impl View for Show {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            row([self.meters.node(cx, &self.rail, self.shape)])
        }
        fn update(&mut self, message: Msg, cx: &mut Cx) {
            self.done.extend(self.meters.update(message, cx));
        }
    }

    fn rail(height: f32, look: Glass) -> Rail {
        Rail::new(&Bar { height, look, ..Bar::default() })
    }

    fn load() -> Load {
        serde_json::from_str(r#"{ "cpu": 16, "memory": { "used": 19327352832, "total": 34359738368 }, "disks": [{ "letter": "D", "used": 1000000000000, "total": 4000000000000 }, { "letter": "C", "used": 900000000000, "total": 1000000000000 }], "cpu_heat": 48, "gpu": { "name": "Karta", "heat": 82, "fan": 0 } }"#).unwrap()
    }

    fn stage(load: Option<Load>, rail: Rail, shape: usize) -> Stage<Show> {
        let mut meters = Meters::default();
        load.into_iter().for_each(|load| meters.set(load));
        let mut stage = Stage::new(Show { meters, rail, shape, done: Vec::new() }, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 500.0, h: rail.height }, 1.0));
        stage.frame(0.0);
        stage
    }

    #[test]
    fn hints_say_the_same_in_both_languages() {
        let load = load();
        let say = |en| ORDER.map(|gauge| format!("{}: {}", gauge.name(en), load.hint(gauge, en)));
        assert_eq!(say(false), ["CPU: Procesor pracuje na 16%", "RAM: Pamięć: zajęte 18 GB z 32 GB", "Dysk: D: zajęte 25%, wolne 2,7 TB\nC: zajęte 90%, wolne 93,1 GB", "CPU °C: Temperatura procesora: 48°C", "GPU °C: Temperatura Karta: 82°C"]);
        assert_eq!(say(true), ["CPU: Processor at 16%", "RAM: Memory: 18 GB used of 32 GB", "Disk: D: 25% used, 2.7 TB free\nC: 90% used, 93.1 GB free", "CPU °C: Processor temperature: 48°C", "GPU °C: Karta temperature: 82°C"]);
        let none = Load { gpu: None, ..load };
        assert_eq!([false, true].map(|en| none.hint(Gauge::GpuHeat, en)), ["Karta graficzna nie podaje temperatury", "The graphics card does not report a temperature"]);
    }

    #[test]
    fn sizes_are_written_like_in_each_language() {
        let gb = |value: f64| [false, true].map(|en| size((value * (1u64 << 30) as f64) as u64, en));
        assert_eq!(gb(93.13), ["93,1 GB", "93.1 GB"]);
        assert_eq!(gb(410.4), ["410 GB", "410 GB"]);
        assert_eq!(gb(999.7), ["1000 GB", "1,000 GB"]);
        assert_eq!(gb(2794.0), ["2,7 TB", "2.7 TB"]);
    }

    #[test]
    fn every_shape_is_as_wide_as_before() {
        // Zmierzone na poprzedniej stronie; w pełnej postaci liczą się podpisy.
        for (height, look, widths) in [(48.0, Glass::Islands, [399.5, 192.0, 118.0]), (40.0, Glass::Islands, [414.5, 249.0, 155.0]), (32.0, Glass::Strip, [414.5, 249.0, 155.0]), (28.0, Glass::Strip, [414.5, 249.0, 155.0]), (28.0, Glass::Islands, [404.5, 239.0, 149.0])] {
            let stage = stage(Some(load()), rail(height, look), 0);
            let seen = stage.view.meters.widths(&stage.cx, &stage.view.rail);
            assert!(seen.iter().zip(widths).all(|(seen, old)| (seen - old).abs() < 0.2), "{height} {look:?}: {seen:?}");
        }
    }

    #[test]
    fn nothing_sticks_out_of_the_field() {
        for (height, look) in [(48.0, Glass::Islands), (40.0, Glass::Islands), (32.0, Glass::Strip), (28.0, Glass::Strip)] {
            for shape in 0..3 {
                let rail = rail(height, look);
                let stage = stage(Some(load()), rail, shape);
                let field = stage.cx.place("meters").unwrap();
                assert_eq!(field.h, rail.widget());
                for (_, _, name, _, r) in stage.roles() {
                    assert!(r.x >= field.x && r.right() <= field.right() && r.y >= field.y && r.bottom() <= field.bottom(), "{height} {shape} {name}: {r:?} w {field:?}");
                }
            }
        }
    }

    #[test]
    fn a_gauge_without_a_reading() {
        let texts = |stage: &Stage<Show>| stage.said().map(str::to_owned).collect::<Vec<_>>();
        let rail = rail(48.0, Glass::Islands);
        let mut s = stage(None, rail, 0);
        assert_eq!(texts(&s), ["", "CPU", "", "RAM", "", "Dysk", "", "GPU °C"], "przed pierwszym pomiarem");
        s.view.meters.set(Load { cpu_heat: None, gpu: None, ..load() });
        s.frame(1000.0);
        s.frame(1700.0);
        assert_eq!(texts(&s), ["16", "CPU", "56", "RAM", "90", "Dysk", "–", "GPU °C"]);
        s.view.meters.set(Load { disks: Vec::new(), ..load() });
        s.frame(2000.0);
        s.frame(2700.0);
        assert_eq!(texts(&s), ["16", "CPU", "56", "RAM", "90", "Dysk", "48", "CPU °C", "82", "GPU °C"], "dysk zostaje z poprzedniego pomiaru");
        s.view.meters.show(Shown { memory: false, gpu_heat: false, ..Shown::default() });
        s.frame(2710.0);
        assert_eq!(texts(&s), ["16", "CPU", "90", "Dysk", "48", "CPU °C"]);
    }

    #[test]
    fn a_number_glides_in_few_frames_and_then_the_program_sleeps() {
        let mut s = stage(Some(load()), rail(48.0, Glass::Islands), 1);
        s.frame(700.0);
        assert_eq!(s.due(), None);
        s.view.meters.set(Load { cpu: 20.0, ..load() });
        s.frame(1000.0);
        let mut frames = 0;
        while let Some(at) = s.due() {
            s.frame(at);
            frames += 1;
        }
        assert_eq!((frames, s.said().next()), (8, Some("20")), "co pół punktu");
    }

    #[test]
    fn a_ring_grows_under_the_pointer_and_clicks_open_the_right_place() {
        let mut s = stage(Some(load()), rail(48.0, Glass::Islands), 1);
        let mut at = 1000.0;
        for (index, gauge) in ORDER.into_iter().enumerate() {
            let p = s.cx.place(gauge.id()).unwrap().center();
            s.pointer(Pointer::Move(p), at);
            s.frame(at);
            s.frame(at + 551.0);
            assert!((s.root.kids[index].mat.a - GROWN).abs() < 1e-4, "{gauge:?}");
            at += 1000.0;
            s.press(gauge.id(), at);
        }
        assert_eq!(s.view.done, [Act::Tasks, Act::Tasks, Act::Storage]);
        s.pointer(Pointer::Move(pt(490.0, 5.0)), at);
        s.frame(at);
        s.frame(at + 551.0);
        assert!(s.root.kids.iter().all(|kid| kid.mat.a == 1.0));
    }
}
