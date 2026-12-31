//! Dział Wygląd: style do wyboru, kolory i szkło oraz układ. To osobne części, żeby wybór stylu nie mieszał się z jego zmienianiem,
//! a zmiany zapisuje się z każdej.

use super::{
    bits::{self, Span, Tone},
    board::{self, Board},
    desk::Desk,
    hue::{self, Hue},
    parts::Part,
    plan::docks,
    sketch::sketch,
    start,
    style::{readable, Files, Kept, Launcher, Material, Shape, Style},
    talk::Order,
    Act, Section,
};
use crate::{
    keys as code,
    look::{Edge, Life, Side},
    theme,
};
use canvas::{
    color::{rgb, Color},
    curve::{over, EASE, PLAIN},
    field::{Field, Input, Told},
    geom::{rect, Edges, Mat, Rect},
    gfx::{Cmd, Pen, Shape as Form},
    layout::measure,
    node::{blank, column, draw, row, stack, text, Id, Node, Pack, Place, Ring, Role, Side as Along},
    stage::{Cx, Key},
    svg::Path,
    text::{Align, Run},
};
use std::rc::Rc;
use words::pick;

/// Akcenty do wyboru: ten sam odcień na ciemne i na jasne okna.
const ACCENTS: [(&str, &str); 7] = [("#4fb0fe", "#0f6fd0"), ("#a99bff", "#5b49c8"), ("#f29ac4", "#b23a78"), ("#7dcf9f", "#1c7f49"), ("#62cbc9", "#0f7480"), ("#dcbf92", "#86632a"), ("#c9ccd3", "#54575e")];
fn accent_name(at: usize) -> &'static str {
    [pick("Błękit", "Blue"), pick("Fiolet", "Violet"), pick("Róż", "Pink"), pick("Zieleń", "Green"), pick("Morski", "Sea"), pick("Piasek", "Sand"), pick("Grafit", "Graphite")][at]
}
const FOLDER: &str = r#"<path d="M3 6.2c0-1 .7-1.7 1.7-1.7h3l1.8 2h5.8c1 0 1.7.7 1.7 1.7v5.6c0 1-.7 1.7-1.7 1.7H4.7c-1 0-1.7-.7-1.7-1.7Z"/><path d="M10 9.2v3.6M8.2 11h3.6"/>"#;
/// Tyle podgląd pokazuje powiększenie po ruchu suwaka.
const SHOWN: f64 = 1200.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Styles,
    Colours,
    Layout,
}

/// Wybór jednej z kilku możliwości.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Material,
    Life,
    Side,
    Launcher,
    Files,
    Edge,
    Shape,
    Apps,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
    Glass,
    Corners,
    Icon,
    Zoom,
    Height,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Face(Face),
    Use(String),
    Folder,
    /// Pyta, czy usunąć ten styl; `None` go zostawia.
    Doubt(Option<String>),
    Remove(String),
    Restore,
    Naming(bool),
    Name(Input),
    Save,
    Pick(Pick, usize),
    Dial(Dial, Option<f64>),
    Accent(usize),
    Hue(hue::Msg),
    Start(Act),
    Board(board::Msg),
}

const LIVES: [Life; 5] = [Life::None, Life::Wave, Life::Aurora, Life::Light, Life::Weather];
const SIDES: [Side; 3] = [Side::Bottom, Side::Left, Side::Right];
const EDGES: [Edge; 2] = [Edge::Bottom, Edge::Top];
const SHAPES: [Shape; 3] = [Shape::Islands, Shape::Strip, Shape::Island];
const LAUNCHERS: [Launcher; 2] = [Launcher::Menu, Launcher::Launchpad];
const FILES: [Files; 2] = [Files::Tiles, Files::Columns];

impl Pick {
    pub fn id(self) -> Id {
        Id::from("wybór wyglądu").of(self as usize)
    }
    fn name(self) -> &'static str {
        match self {
            Pick::Material => pick("Materiał", "Material"),
            Pick::Life => pick("Tło", "Background"),
            Pick::Side => pick("Dok", "Dock"),
            Pick::Launcher => pick("Menu programów", "Program menu"),
            Pick::Files => pick("Wygląd okien", "Window look"), // Pliki, Centrum sterowania i Centrum Dockyard
            Pick::Edge => pick("Miejsce", "Position"),
            Pick::Shape => pick("Kształt paska", "Bar shape"),
            Pick::Apps => pick("Otwarte programy", "Open programs"),
        }
    }
    fn options(self) -> Vec<&'static str> {
        match self {
            Pick::Material => Material::ALL.map(|one| one.name(theme::now().light)).into(),
            Pick::Life => vec![pick("Brak", "None"), pick("Fala", "Wave"), pick("Zorza", "Aurora"), pick("Latarnia", "Lighthouse"), pick("Pogoda", "Weather")],
            Pick::Side => vec![pick("Na dole", "Bottom"), pick("Z lewej", "Left"), pick("Z prawej", "Right")],
            Pick::Launcher => vec!["Start", "Launchpad"],
            Pick::Files => vec!["Dockyard", "macOS"],
            Pick::Edge => vec![pick("Na dole", "At the bottom"), pick("U góry", "At the top")],
            Pick::Shape => vec![pick("Wyspy", "Islands"), pick("Jeden pas", "One strip"), pick("Pigułka", "Pill")],
            Pick::Apps => vec![pick("Na pasku", "On the bar"), pick("Na półce", "On the shelf")],
        }
    }
    fn now(self, style: &Style) -> Option<usize> {
        match self {
            Pick::Material => Material::ALL.iter().position(|one| *one == style.material()),
            Pick::Life => LIVES.iter().position(|one| *one == style.life),
            Pick::Side => SIDES.iter().position(|one| *one == style.dock.side),
            Pick::Launcher => LAUNCHERS.iter().position(|one| Some(*one) == style.launcher),
            Pick::Files => FILES.iter().position(|one| Some(*one) == style.files),
            Pick::Edge => EDGES.iter().position(|one| *one == style.bar.edge),
            Pick::Shape => SHAPES.iter().position(|one| *one == style.shape()),
            Pick::Apps => Some(style.dock.apps as usize),
        }
    }
    fn put(self, at: usize, desk: &Desk) -> Style {
        let style = desk.style();
        let mut next = style.clone();
        match self {
            Pick::Material => return style.made(Material::ALL[at], desk.talk.base().map(|base| &base.style)),
            Pick::Edge => return style.at_edge(EDGES[at]),
            Pick::Shape => return style.shaped(SHAPES[at]),
            Pick::Apps if at == 0 => return style.undocked(),
            Pick::Apps => next.dock.apps = true,
            Pick::Life => next.life = LIVES[at],
            Pick::Side => next.dock.side = SIDES[at],
            Pick::Launcher => next.launcher = Some(LAUNCHERS[at]),
            Pick::Files => next.files = Some(FILES[at]),
        }
        next
    }
    /// Czy ma teraz sens.
    fn fits(self, desk: &Desk) -> bool {
        match self {
            Pick::Side => docks(desk.style()) && desk.docked(),
            Pick::Launcher => desk.on(Part::Bar) && desk.on(Part::Launchpad),
            Pick::Apps => desk.style().bar.edge == Edge::Top && desk.on(Part::Shelf),
            _ => true,
        }
    }
}

impl Dial {
    const ALL: [Dial; 5] = [Dial::Glass, Dial::Corners, Dial::Icon, Dial::Zoom, Dial::Height];
    pub fn id(self) -> Id {
        Id::from("suwak wyglądu").of(self as usize)
    }
    fn name(self) -> &'static str {
        match self {
            Dial::Glass => pick("Szkło", "Glass"),
            Dial::Corners => pick("Zaokrąglenia", "Rounding"),
            Dial::Icon => pick("Ikony na półce", "Icons on the shelf"),
            Dial::Zoom => pick("Powiększenie", "Zoom"),
            Dial::Height => pick("Wysokość paska", "Bar height"),
        }
    }
    fn span(self) -> Span {
        match self {
            Dial::Glass => bits::span(0.0, 100.0, 1.0),
            Dial::Corners => bits::span(0.0, 20.0, 1.0),
            Dial::Icon => bits::span(24.0, 64.0, 1.0),
            Dial::Zoom => bits::span(1.0, 2.0, 0.05),
            Dial::Height => bits::span(28.0, 48.0, 1.0),
        }
    }
    fn said(self, value: f64) -> String {
        match self {
            Dial::Glass => format!("{value}%"),
            Dial::Zoom => format!("{}×", value.to_string().replace('.', pick(",", "."))),
            _ => format!("{value} px"),
        }
    }
    fn now(self, style: &Style) -> f64 {
        match self {
            Dial::Glass => style.glass(theme::now().light),
            Dial::Corners => style.corners,
            Dial::Icon => style.dock.icon,
            Dial::Zoom => style.dock.zoom,
            Dial::Height => style.bar.height,
        }
    }
    fn put(self, value: f64, style: &Style) -> Style {
        let mut next = style.clone();
        match self {
            Dial::Glass => next.glass = Some(value),
            Dial::Corners => next.corners = value,
            Dial::Icon => next.dock.icon = value,
            Dial::Zoom => next.dock.zoom = value,
            Dial::Height => next.bar.height = value,
        }
        next
    }
    fn fits(self, desk: &Desk) -> bool {
        !matches!(self, Dial::Icon | Dial::Zoom) || desk.on(Part::Shelf)
    }
}

pub struct Page {
    face: Face,
    board: Board,
    hue: Hue,
    /// Styl, o którego usunięcie pyta kafelek.
    asking: Option<String>,
    naming: bool,
    name: Field,
    /// Nazwa już poszła do programu.
    saving: bool,
}

impl Default for Page {
    fn default() -> Self {
        Page { face: Face::Styles, board: Board::default(), hue: Hue::default(), asking: None, naming: false, name: Field::new().most(40).named("nazwa stylu"), saving: false }
    }
}

const OWN: &str = "własny kolor";
fn tile_id(id: &str) -> Id {
    ("styl", id).into()
}

impl Page {
    fn show(&mut self, face: Face, desk: &mut Desk, cx: &mut Cx) {
        if face != Face::Layout {
            self.board.stop(desk, cx);
        }
        if face != self.face {
            desk.top = true;
        }
        self.face = face;
        self.hue.shut();
    }
    fn label(&mut self, yes: bool, desk: &Desk, cx: &mut Cx) {
        (self.naming, self.saving) = (yes, false);
        if yes {
            self.name.set(desk.talk.base().filter(|base| base.own).map_or("", |base| &base.style.name));
            self.name.focus(cx);
            self.name.choose_all();
        }
    }
    fn doubt(&mut self, id: Option<String>, cx: &mut Cx) {
        let before = std::mem::replace(&mut self.asking, id);
        match (&self.asking, before) {
            (Some(id), _) => cx.focus(tile_id(id).of("zostaw")),
            (None, Some(id)) => cx.focus(tile_id(&id).of("usuń")),
            _ => {}
        }
    }
    /// Własny kolor na te okna, które widać, i jego odpowiednik na drugi motyw.
    fn tint(&self, color: &str, desk: &mut Desk, cx: &mut Cx) {
        let light = theme::now().light;
        let other = readable(color, !light);
        let (dark, bright) = if light { (other.as_str(), color) } else { (color, other.as_str()) };
        desk.change(desk.style().tinted(dark, bright), cx);
    }
}

impl Section for Page {
    type Msg = Msg;

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<Act> {
        match message {
            Msg::Face(face) => self.show(face, desk, cx),
            Msg::Use(id) => {
                self.naming = false;
                desk.talk.pick(&id);
            }
            Msg::Folder => return Some(Act::StylesFolder),
            Msg::Doubt(id) => self.doubt(id, cx),
            Msg::Remove(id) => {
                self.asking = None;
                desk.talk.order(Order::Remove(id), cx.now);
            }
            Msg::Restore => {
                let base = desk.talk.known.as_ref().map(|known| known.base.clone())?;
                desk.talk.pick(&base);
            }
            Msg::Naming(yes) => self.label(yes, desk, cx),
            Msg::Name(input) => match self.name.take(input, cx) {
                Told::Changed => self.saving = false,
                Told::Enter => return self.update(Msg::Save, desk, cx),
                _ => {}
            },
            Msg::Save => {
                let name = self.name.text().trim().to_owned();
                if !name.is_empty() && !self.saving {
                    self.saving = true;
                    desk.talk.order(Order::Save(name), cx.now);
                }
            }
            Msg::Pick(what, at) => desk.change(what.put(at, desk), cx),
            Msg::Dial(what, value) => {
                desk.change(what.put(value?, desk.style()), cx);
                if what == Dial::Zoom {
                    desk.zooming = Some(cx.now + SHOWN); // powiększenie widać dopiero pod kursorem, więc podgląd pokazuje je sam
                }
            }
            Msg::Accent(at) => desk.change(desk.style().tinted(ACCENTS[at].0, ACCENTS[at].1), cx),
            Msg::Hue(message) => {
                let now = desk.style().accent(theme::now().light).to_owned();
                if let Some(color) = self.hue.update(message, &now, OWN.into(), cx) {
                    self.tint(&color, desk, cx);
                }
            }
            Msg::Start(act) => return Some(act),
            Msg::Board(message) => self.board.update(message, desk, cx),
        }
        None
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        if let Some(color) = self.hue.key(key, OWN.into(), cx) {
            if let Some(color) = color {
                self.tint(&color, desk, cx);
            }
            return true;
        }
        let Key::Down(key_code, _) = key else { return false };
        // Escape odkłada to, co się właśnie dzieje.
        if *key_code == code::ESCAPE {
            if self.board.busy() {
                self.board.cancel(desk, cx);
            } else if self.naming {
                self.label(false, desk, cx);
            } else if self.asking.is_some() {
                self.doubt(None, cx);
            } else {
                return false;
            }
            return true;
        }
        if let Some((dial, value)) = Dial::ALL.into_iter().find(|dial| cx.focused(dial.id())).and_then(|dial| Some((dial, dial.span().key(*key_code, dial.now(desk.style()))?))) {
            self.update(Msg::Dial(dial, Some(value)), desk, cx);
            return true;
        }
        self.face == Face::Layout && self.board.key(key, desk, cx)
    }

    fn stop(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.board.stop(desk, cx);
        desk.talk.flush(cx.now);
        self.hue.shut();
        (self.naming, self.asking) = (false, None);
    }

    fn outrun(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.board.cancel(desk, cx);
    }

    fn over(&mut self, cx: &mut Cx, _: &mut Desk, room: Rect) -> Option<Node<Msg>> {
        self.hue.node(cx, OWN.into(), room, Msg::Hue)
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        match desk.talk.saved.take() {
            Some(true) => self.label(false, desk, cx),
            Some(false) => self.saving = false,
            None => {}
        }
        self.naming &= desk.talk.changed();
        if desk.zooming.is_some_and(|until| cx.now >= until) {
            desk.zooming = None;
        }
        if let Some(until) = desk.zooming {
            let left = until - cx.now;
            cx.later(left);
        }
        let head = self.heading(cx, desk, room);
        let body = match self.face {
            Face::Styles => self.styles(cx, desk, room),
            Face::Colours => self.colours(cx, desk, room),
            Face::Layout => self.layout(cx, desk, room),
        };
        column([head, body])
    }
}

fn chips(cx: &mut Cx, what: Pick, desk: &Desk) -> Option<Node<Msg>> {
    what.fits(desk).then(|| {
        let node = bits::chips(cx, what.id(), what.name(), &what.options(), what.now(desk.style()), move |at| Msg::Pick(what, at));
        bits::knob(what.name(), vec![node])
    })
}

fn dial(cx: &mut Cx, what: Dial, desk: &Desk) -> Option<Node<Msg>> {
    what.fits(desk).then(|| {
        let value = what.now(desk.style());
        let said = what.said(value);
        let slider = bits::slider(cx, what.id(), what.name(), 178.0, what.span(), value, &said, move |value| Msg::Dial(what, value));
        bits::knob(what.name(), vec![slider, bits::output(said.clone(), 40.0)])
    })
}

/// Panel z tytułem; bez wierszy go nie ma.
fn panel(name: &str, rows: impl IntoIterator<Item = Option<Node<Msg>>>) -> Option<Node<Msg>> {
    let rows: Vec<_> = rows.into_iter().flatten().collect();
    (!rows.is_empty()).then(|| bits::group(name, bits::sheet(rows)))
}

impl Page {
    /// Trzy części, a obok to, co można zrobić ze zmienionym stylem.
    fn heading(&mut self, cx: &mut Cx, desk: &Desk, room: f32) -> Node<Msg> {
        let faces = [Face::Styles, Face::Colours, Face::Layout];
        let names = [pick("Style", "Styles"), pick("Kolory i szkło", "Colours and glass"), pick("Układ", "Layout")];
        let tabs = bits::chips(cx, "części wyglądu", pick("Część wyglądu", "Part of the look"), &names, Some(self.face as usize), move |at| Msg::Face(faces[at]));
        let theme = theme::now();
        let mut mend = Vec::new();
        if self.naming {
            let ready = !self.saving && !self.name.text().trim().is_empty();
            mend.push(bits::field(cx, &mut self.name, 210.0, pick("Nazwa stylu", "Style name"), Msg::Name));
            mend.push(bits::button(cx, "zapisz styl", pick("Zapisz", "Save"), Tone::Main, ready.then_some(Msg::Save)));
            mend.push(bits::button(cx, "nie zapisuj stylu", pick("Anuluj", "Cancel"), Tone::Quiet, Some(Msg::Naming(false))));
        } else if desk.talk.changed() {
            let base = desk.talk.base().map_or("", |base| &base.style.name);
            mend.push(text(format!("{} {base}", pick("Zmieniono styl", "Changed style"))).font(12.0, 400).ink(theme.muted).margin(Edges::css(0.0, 6.0, 0.0, 0.0)));
            mend.push(bits::button(cx, "przywróć styl", pick("Przywróć", "Restore"), Tone::Quiet, Some(Msg::Restore)));
            mend.push(bits::button(cx, "zapisz jako własny", pick("Zapisz jako własny", "Save as own"), Tone::Quiet, Some(Msg::Naming(true))));
        }
        let mend = row(mend).gap(6.0);
        // W wąskim oknie guziki schodzą pod części.
        let free = |node: &Node<Msg>| measure(node, None, cx.words()).w;
        if free(&tabs) + 12.0 + free(&mend) > room {
            return column([row([tabs]), row([mend]).pack(Pack::End)]).gap(6.0).pad(Edges::css(10.0, 0.0, 10.0, 0.0));
        }
        row([tabs, canvas::node::spring(), mend]).min_h(52.0)
    }

    fn styles(&mut self, cx: &mut Cx, desk: &Desk, room: f32) -> Node<Msg> {
        let Some(known) = &desk.talk.known else { return column([]) };
        let (least, gap) = (230.0, 8.0);
        let across = (((room + gap) / (f32::min(least, room) + gap)).floor() as usize).clamp(1, known.styles.len() + 1);
        let wide = (room - gap * (across - 1) as f32) / across as f32;
        let mut all: Vec<_> = known.styles.iter().map(|one| self.tile(cx, one, one.id == known.base, wide)).collect();
        all.push(folder(cx));
        let theme = theme::now();
        let flaws = (!known.broken.is_empty()).then(|| {
            column(known.broken.iter().map(|flaw| {
                let bold = Run { len: flaw.file.encode_utf16().count() as u32, weight: Some(600), color: Some(theme.text), ..Run::default() };
                text(format!("{} {}", flaw.file, flaw.reason)).font(12.0, 400).line(18.0).lines(0).ink(theme.muted).runs(vec![bold])
            })).margin(Edges::css(9.0, 6.0, 0.0, 6.0))
        });
        column([bits::grid(room, least, gap, true, true, all)]).kids(flaws)
    }

    fn tile(&self, cx: &mut Cx, kept: &Kept, on: bool, wide: f32) -> Node<Msg> {
        let (id, theme, style) = (tile_id(&kept.id), theme::now(), &kept.style);
        let asks = self.asking.as_deref() == Some(&kept.id);
        let hot = cx.hovered(id);
        let near = hot || cx.focused(id.of("usuń"));
        let fill = cx.tint(id.of("tło"), if hot { theme.raised } else { theme.shade }, over(150.0, PLAIN));
        let by = if !kept.own { format!("{} {}", pick("od", "from"), style.author) } else if style.author.is_empty() { pick("własny", "own").into() } else { style.author.clone() };
        let about = if style.about.is_empty() && kept.own { pick("Zapisany na tym komputerze", "Saved on this computer") } else { &style.about };
        let small = |words: &str| text(words).font(11.5, 400).line(16.0).ink(theme.muted);
        let words = column([row([text(style.name.clone()).font(13.0, 600).line(18.0).flex(), small(&by).max_w(110.0)]).gap(8.0), small(about).h(16.0)]).pad(Edges::css(7.0, 13.0, 10.0, 13.0));
        let high = (wide * 260.0 / 844.0).round();
        let edge = cx.on(id.of("wybrany"), on, over(150.0, PLAIN));
        let (width, color) = if cx.ringed(id) { (2.0, theme.focus) } else { (1.0 + edge, theme.line.mix(theme.accent, edge)) };
        let mut node = column([sketch(cx, id, style, wide, high), words]).id(id).fill(fill).round(16.0).clip().ring(Ring::Off).kid(blank().over().round(16.0).edge(width, color).off().layer().id(id.of("brzeg")));
        if !asks {
            node = node.click(Msg::Use(kept.id.clone())).role(Role::Item(on), style.name.clone()).when(!style.about.is_empty(), |node| node.tip(style.about.clone()));
        }
        if kept.own && !asks {
            let seen = cx.on(id.of("krzyżyk"), near, over(150.0, PLAIN));
            let cross = bits::extra(cx, id.of("usuń"), bits::CROSS, pick("Usuń styl", "Delete style"), 26.0, Msg::Doubt(Some(kept.id.clone())));
            node = node.kid(row([cross]).round(13.0).fill(theme.solid).ink(theme.text).place(Place { t: Some(7.0), r: Some(7.0), ..Place::default() }).opacity((0.9 * seen).max(0.001)).layer()); // schowany musi dać się znaleźć klawiaturą
        }
        if asks {
            let buttons = row([
                bits::button(cx, id.of("usuń na pewno"), pick("Usuń", "Delete"), Tone::Main, Some(Msg::Remove(kept.id.clone()))),
                bits::button(cx, id.of("zostaw"), pick("Zostaw", "Keep"), Tone::Quiet, Some(Msg::Doubt(None))),
            ]).gap(6.0);
            let name = text(format!("{} {}?", pick("Usunąć styl", "Delete style"), style.name)).font(13.0, 600);
            let far = cx.enter(id.of("pytanie"), 0.0, 1.0, over(200.0, EASE));
            node = node.kid(column([name, buttons]).align(Along::Center).pack(Pack::Center).gap(11.0).pad(Edges::css(0.0, 14.0, 0.0, 14.0)).over().round(16.0).fill(theme.solid).opacity(far.max(0.01)).solid().layer());
        }
        node
    }

    fn colours(&mut self, cx: &mut Cx, desk: &Desk, room: f32) -> Node<Msg> {
        let theme = theme::now();
        let now = desk.style().accent(theme.light).to_owned();
        let picked = ACCENTS.iter().position(|(dark, light)| *(if theme.light { light } else { dark }) == now);
        let mut all: Vec<_> = ACCENTS.iter().enumerate().map(|(at, (dark, light))| {
            let color = Color::parse(if theme.light { light } else { dark }).unwrap_or(theme.accent);
            swatch(cx, Id::from("akcent").of(at), accent_name(at), picked == Some(at), Msg::Accent(at), blank().size(22.0, 22.0).round(11.0).fill(color))
        }).collect();
        let own = wheel(picked.is_none().then(|| Color::parse(&now)).flatten());
        all.push(swatch(cx, OWN.into(), pick("Własny kolor", "Own colour"), picked.is_none(), Msg::Hue(hue::Msg::Open), own));
        let palette = row(all).gap(8.0).role(Role::None, pick("Kolor akcentu", "Accent colour"));

        let style = desk.style();
        let place = if style.bar.island {
            pick("w pigułce i w tym, co z niej wyrasta", "in the pill and in what grows out of it")
        } else if style.shape() == Shape::Strip {
            pick("na pasku i w okienkach", "on the bar and in the pop-ups")
        } else {
            pick("w okienkach", "in the pop-ups")
        };
        let more = match style.life {
            Life::Wave => pick(" Fala płynie, gdy gra muzyka, i cichnie razem z nią.", " The wave flows while music plays and calms down with it."),
            Life::Weather => pick(" Pogoda pokazuje to, co jest teraz za oknem.", " The weather shows what is outside right now."),
            _ => "",
        };
        let about = bits::aside(&words::say!("Rusza się {place}.{more}", "It moves {place}.{more}"));
        let life = chips(cx, Pick::Life, desk).map(|knob| column([knob, about]));
        let pair = vec![
            panel(pick("Kolor", "Colour"), [Some(bits::knob(pick("Akcent", "Accent"), vec![palette]))]),
            panel(pick("Szkło i rogi", "Glass and corners"), [chips(cx, Pick::Material, desk), dial(cx, Dial::Glass, desk), dial(cx, Dial::Corners, desk)]),
        ];
        pairs(room, None, pair.into_iter().flatten().collect(), panel(pick("Żywe tło", "Living background"), [life])).margin(Edges::css(-6.0, 0.0, 0.0, 0.0))
    }

    fn layout(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let bar_on = desk.on(Part::Bar);
        let table = bar_on.then(|| bits::group(pick("Elementy paska", "Pieces of the bar"), bits::sheet(vec![self.board.node(cx, desk, room).map(Msg::Board)])));
        let start = bar_on.then(|| bits::knob(pick("Przycisk Start", "Start button"), vec![start::signs(cx, "znak startu", Msg::Start)]));
        let bar = panel(pick("Pasek", "Bar"), [chips(cx, Pick::Edge, desk), chips(cx, Pick::Shape, desk), chips(cx, Pick::Apps, desk), dial(cx, Dial::Height, desk), start]);
        let shelf = panel(pick("Półka", "Shelf"), [chips(cx, Pick::Side, desk), dial(cx, Dial::Icon, desk), dial(cx, Dial::Zoom, desk)]);
        let menu = panel(pick("Menu i okna", "Menu and windows"), [chips(cx, Pick::Launcher, desk), chips(cx, Pick::Files, desk)]);
        pairs(room, table, bar.into_iter().chain([column(shelf.into_iter().chain(menu))]).collect(), None)
    }
}

/// Dwie szpalty z tym, co stoi nad nimi i pod nimi na całą szerokość.
fn pairs(room: f32, above: Option<Node<Msg>>, pair: Vec<Node<Msg>>, below: Option<Node<Msg>>) -> Node<Msg> {
    column(above).kid(bits::grid(room, 350.0, 8.0, true, false, pair)).kids(below)
}

fn folder(cx: &mut Cx) -> Node<Msg> {
    let (id, theme) = (Id::from("folder ze stylami"), theme::now());
    let fill = bits::warm(cx, id, theme.shade, theme.raised);
    let name = pick("Otwórz folder ze stylami", "Open the styles folder");
    let about = pick("Styl to plik: możesz go komuś wysłać, a od kogoś wrzucić tutaj.", "A style is a file: you can send it to someone, and put one from someone here.");
    let words = column([text(name).font(13.0, 600).lines(0).text_align(Align::Center), text(about).font(11.5, 400).line(15.0).lines(0).ink(theme.muted).text_align(Align::Center).margin(Edges::css(2.0, 0.0, 0.0, 0.0))]);
    column([row([bits::sign(cx, id, FOLDER, 24.0)]).ink(theme.muted).pack(Pack::Center), words]).pack(Pack::Center).gap(9.0).min_h(134.0).pad(Edges::css(12.0, 22.0, 12.0, 22.0)).id(id).round(16.0).fill(fill).edge(1.0, theme.line)
        .ring(Ring::Inside(theme.focus)).click(Msg::Folder).role(Role::Button, name)
}

/// Kółko koloru; wybrane ma wokół siebie pierścień.
fn swatch(cx: &mut Cx, id: Id, name: &str, on: bool, click: Msg, ball: Node<Msg>) -> Node<Msg> {
    let theme = theme::now();
    let (near, ringed) = (cx.hovered(id), cx.ringed(id));
    let grow = 1.0 + 0.16 * cx.on(id.of("rośnie"), near, over(300.0, EASE));
    let seen = cx.on(id.of("pierścień"), on || ringed, over(150.0, PLAIN));
    let around = |by: f32, color: Color| blank().round(11.0 + by).fill(color.fade(seen)).place(Place { l: Some(-by), t: Some(-by), r: Some(-by), b: Some(-by) });
    let rings = (seen > 0.0).then(|| [around(4.0, if ringed { theme.focus } else { theme.text }), around(2.0, theme.solid)]);
    stack([]).size(22.0, 22.0).id(id).round(11.0).ring(Ring::Off).kids(rings.into_iter().flatten()).kid(ball).mat(Mat::scale(grow, grow)).click(click).tip(name).role(Role::Item(on), name).layer()
}

/// Koło wszystkich barw, a w środku własny kolor, gdy jest wybrany.
fn wheel(own: Option<Color>) -> Node<Msg> {
    const AROUND: [u32; 7] = [0xe98a8a, 0xdcbf92, 0x7dcf9f, 0x62cbc9, 0x4fb0fe, 0xa99bff, 0xf29ac4];
    draw(22.0, 22.0, move |r: Rect, _| {
        const PIECES: usize = 42;
        let step = 360.0 / PIECES as f32;
        let at = r.center();
        // Wycinki są o włos szersze, bo inaczej między nimi prześwituje tło.
        let mut all: Vec<_> = (0..PIECES).map(|piece| {
            let far = piece as f32 / PIECES as f32 * AROUND.len() as f32;
            let (from, to) = (AROUND[far as usize], AROUND[(far as usize + 1) % AROUND.len()]);
            let arc = Path::arc(at, 5.5, piece as f32 * step, step + 1.5);
            Cmd::Line(Form::Path(Rc::new(arc), Mat::ID), rgb(from).mix(rgb(to), far.fract()).into(), Pen { width: 11.0, square: true, dash: None })
        }).collect();
        all.extend(own.map(|color| Cmd::Fill(Form::Oval(rect(at.x - 6.0, at.y - 6.0, 12.0, 12.0)), color.into())));
        all
    })
}
