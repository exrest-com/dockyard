use super::{
    super::{
        look::{Dial, Pick},
        preview::bit,
        style::{tests::built_in, Flaw, Kept, State, Style},
        talk::Order,
    },
    *,
};
use crate::{keys as code, look::{Edge, Piece, Side}};
use canvas::stage::Button;
use Piece::*;

/// Okno razem z udawanym programem, który odpowiada na polecenia o stylach.
struct Rig {
    stage: Stage<Window>,
    said: Said,
    now: f64,
    known: State,
    sent: Vec<Act>,
    /// Program zwleka z odpowiedzią.
    slow: bool,
    late: Vec<State>,
    refuse: Option<&'static str>,
}

fn kept(id: &str, own: bool, style: Style) -> Kept {
    Kept { id: id.into(), own, style }
}
fn rig(base: &str) -> Rig {
    let (stage, said) = open(1180.0, 800.0);
    let styles = ["dockyard", "macos", "island"].map(|id| kept(id, false, built_in(id))).into();
    let known = State { style: built_in(base), base: base.into(), styles, ..State::default() };
    let mut rig = Rig { stage, said, now: 0.0, known, sent: Vec::new(), slow: false, late: Vec::new(), refuse: None };
    rig.stage.view.wake(&mut rig.stage.cx);
    for part in [Part::Limits, Part::Openbot] {
        rig.stage.view.desk.parts.set(part, false);
    }
    rig.nap(1000.0);
    assert!(rig.sent().is_empty(), "na początku nic się nie zmienia");
    rig
}

impl Rig {
    /// Mija czas, okno się rysuje, a program odpowiada.
    fn nap(&mut self, ms: f64) {
        let end = self.now + ms;
        loop {
            self.pump();
            self.stage.frame(self.now);
            if self.now >= end {
                return;
            }
            self.now = (self.now + 40.0).min(end);
        }
    }
    fn pump(&mut self) {
        loop {
            let acts = std::mem::take(&mut *self.said.borrow_mut());
            if acts.is_empty() {
                return;
            }
            for act in acts {
                if let Act::Styles(order) = &act {
                    let said = match self.refuse.filter(|_| *order != Order::State) {
                        Some(reason) => Err(reason.to_owned()),
                        None => {
                            self.obey(order);
                            Ok(self.known.clone())
                        }
                    };
                    match said {
                        Ok(state) if self.slow => self.late.push(state),
                        said => self.stage.view.styles(said, &mut self.stage.cx),
                    }
                }
                self.sent.push(act);
            }
        }
    }
    fn obey(&mut self, order: &Order) {
        let known = &mut self.known;
        match order {
            Order::State => {}
            Order::Use(id) => (known.style, known.base) = (known.styles.iter().find(|one| one.id == *id).unwrap().style.clone(), id.clone()),
            Order::Change(style) => known.style = (**style).clone(),
            Order::Save(name) => {
                let style = Style { name: name.clone(), ..known.style.clone() };
                known.styles.push(kept(name, true, style.clone()));
                (known.style, known.base) = (style, name.clone());
            }
            Order::Remove(id) => {
                known.styles.retain(|one| one.id != *id);
                if known.base == *id {
                    known.base = "dockyard".into();
                }
            }
        }
        known.changed = known.styles.iter().find(|one| one.id == known.base).is_some_and(|one| one.style != known.style);
    }
    /// Zmiany, które doszły do programu, bez samych pytań.
    fn sent(&mut self) -> Vec<Act> {
        self.pump();
        std::mem::take(&mut self.sent).into_iter().filter(|act| !matches!(act, Act::Ask(_) | Act::Note(_) | Act::Styles(Order::State) | Act::Widgets(_) | Act::Connections(_) | Act::Fans(_) | Act::Assistant(_))).collect()
    }
    /// Style ze zmian; nic innego nie mogło pójść.
    fn styles(&mut self) -> Vec<Style> {
        self.sent().into_iter().map(|act| if let Act::Styles(Order::Change(style)) = act { *style } else { panic!("{act:?}") }).collect()
    }
    fn one(&mut self) -> Style {
        let mut all = self.styles();
        assert_eq!(all.len(), 1);
        all.remove(0)
    }
    fn flips(&mut self) -> Vec<(Part, bool)> {
        self.sent().into_iter().map(|act| if let Act::Set { part, on } = act { (part, on) } else { panic!("{act:?}") }).collect()
    }
    fn at(&self, id: impl Into<Id>) -> Rect {
        let id = id.into();
        self.stage.cx.place(id).unwrap_or_else(|| panic!("nie widać {id:?}"))
    }
    fn move_to(&mut self, x: f32, y: f32) {
        self.stage.pointer(Pointer::Move(pt(x, y)), self.now);
        self.nap(20.0);
    }
    fn down(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.stage.pointer(Pointer::Down(Button::Left, pt(x, y)), self.now);
        self.nap(20.0);
    }
    fn up(&mut self, x: f32, y: f32) {
        self.stage.pointer(Pointer::Up(Button::Left, pt(x, y)), self.now);
        self.nap(20.0);
    }
    fn grab(&mut self, from: Rect, x: f32, y: f32) {
        let at = from.center();
        self.down(at.x, at.y);
        for step in 1..=6 {
            let far = step as f32 / 6.0;
            self.move_to(at.x + (x - at.x) * far, at.y + (y - at.y) * far);
        }
    }
    fn drag(&mut self, from: Rect, x: f32, y: f32) {
        self.grab(from, x, y);
        self.up(x, y);
        self.nap(500.0);
    }
    fn click(&mut self, id: impl Into<Id>) {
        let id = id.into();
        assert!(self.stage.press(id, self.now), "{id:?}");
        self.nap(300.0);
    }
    fn key(&mut self, code: u16) {
        self.stage.key(Key::Down(code, Mods::default()), self.now);
        self.nap(20.0);
    }
    fn shift(&mut self, code: u16) {
        self.stage.key(Key::Down(code, Mods { shift: true, ..Mods::default() }), self.now);
        self.nap(20.0);
    }
    fn focus(&mut self, id: impl Into<Id>) {
        self.stage.cx.focus(id);
        self.nap(20.0);
    }
    fn part(&mut self, at: usize) {
        self.click(Id::from("części wyglądu").of(at));
    }
    /// Ktoś inny, na przykład asystent, wybiera styl.
    fn outside(&mut self, id: &str) {
        self.obey(&Order::Use(id.into()));
        self.stage.view.told(self.known.style.clone(), &mut self.stage.cx);
        self.pump();
    }
    fn sees(&self, words: &str) -> bool {
        self.stage.place_of(words).is_some()
    }
}

fn bar(style: &Style) -> [Vec<Piece>; 3] {
    [style.bar.left.clone(), style.bar.center.clone(), style.bar.right.clone()]
}
fn chip(piece: Piece) -> Id {
    Id::from("element tablicy").of(piece as usize)
}
/// To samo poza kolejnością na pasku.
fn only_bar(style: &Style, before: &Style) {
    assert_eq!(Style { bar: before.bar.clone(), ..style.clone() }, *before);
}

/* ---- podgląd ---- */

#[test]
fn a_piece_is_carried_to_a_new_place_and_only_then_sent() {
    let (mut rig, dock) = (rig("dockyard"), built_in("dockyard"));
    let (weather, music) = (rig.at(bit(Weather)), rig.at(bit(Music)));
    let (x, y) = (music.right() - 6.0, weather.center().y - 26.0);
    rig.grab(weather, x, y);
    rig.nap(400.0);
    assert!(rig.sent().is_empty());
    // Sąsiad robi miejsce.
    assert!(rig.at(bit(Music)).x < music.x - 20.0);
    rig.up(x, y);
    let next = rig.one();
    assert_eq!(bar(&next), [vec![Music, Weather, Github, Limits, Openbot], dock.bar.center.clone(), dock.bar.right.clone()]);
    only_bar(&next, &dock);

    // Do innej części.
    rig.nap(500.0);
    let (music, meters) = (rig.at(bit(Music)), rig.at(bit(Meters)));
    rig.drag(music, meters.right() - music.w / 2.0, music.center().y);
    assert_eq!(bar(&rig.one())[2], [Meters, Music, Tray, Status, Notices, Clock, Desktop]);
    let (clock, start) = (rig.at(bit(Clock)), rig.at(bit(Start)));
    rig.drag(clock, start.x, clock.center().y);
    assert_eq!(bar(&rig.one())[1], [Clock, Start, Search, Assistant, Apps]);
}

#[test]
fn escape_a_click_and_the_same_place_change_nothing_in_the_style() {
    let mut rig = rig("dockyard");
    let github = rig.at(bit(Github));
    let y = github.center().y;
    rig.grab(github, github.center().x + 300.0, y);
    rig.key(code::ESCAPE);
    rig.up(github.center().x + 200.0, y);
    rig.nap(500.0);
    assert!(rig.sent().is_empty() && (rig.at(bit(Github)).x - github.x).abs() < 1.0);
    rig.drag(github, github.center().x + 9.0, y);
    assert!(rig.sent().is_empty());
    for on in [false, true] {
        rig.down(github.center().x, y);
        rig.up(github.center().x, y);
        assert_eq!(rig.flips(), [(Part::Github, on)]);
        rig.nap(600.0);
    }
}

#[test]
fn an_edge_makes_a_piece_wider_or_leaves_only_its_picture() {
    let mut rig = rig("dockyard");
    let pull = |rig: &mut Rig, piece: Piece, side: usize, by: f32| {
        let spot = rig.at(bit(piece)).center();
        rig.move_to(spot.x, spot.y);
        rig.nap(100.0);
        let edge = rig.at(bit(piece).of("brzeg").of(side));
        rig.drag(edge, edge.center().x + by, edge.center().y);
        rig.one().widths.get(piece).unwrap()
    };
    assert!(pull(&mut rig, Music, 2, 30.0) > 260.0);
    assert!(pull(&mut rig, Github, 0, 25.0) < 280.0);
    assert_eq!(pull(&mut rig, Github, 2, -200.0), 42.0);
    assert_eq!(pull(&mut rig, Weather, 2, 500.0), 360.0);

    // Escape oddaje szerokość, a dwuklik wraca do dopasowanej.
    let wide = rig.known.style.widths.get(Music);
    let spot = rig.at(bit(Music)).center();
    rig.move_to(spot.x, spot.y);
    let edge = rig.at(bit(Music).of("brzeg").of(2));
    rig.grab(edge, edge.x + 40.0, edge.center().y);
    rig.key(code::ESCAPE);
    rig.up(edge.x + 40.0, edge.center().y);
    rig.nap(400.0);
    assert!(rig.sent().is_empty() && rig.stage.view.desk.style().widths.get(Music) == wide);
    rig.move_to(spot.x, spot.y);
    let edge = rig.at(bit(Music).of("brzeg").of(2)).center();
    for _ in 0..2 {
        rig.down(edge.x, edge.y);
        rig.up(edge.x, edge.y);
    }
    rig.nap(200.0);
    assert_eq!(rig.one().widths.get(Music), None);
}

#[test]
fn the_keys_move_a_piece_and_change_its_width() {
    let (mut rig, dock) = (rig("dockyard"), built_in("dockyard"));
    rig.focus(bit(Weather));
    rig.key(code::RIGHT);
    rig.nap(200.0);
    assert_eq!(bar(&rig.one())[0], [Music, Weather, Github, Limits, Openbot]);
    assert!(rig.stage.cx.focused(bit(Weather)));
    for _ in 0..4 {
        rig.key(code::RIGHT);
        rig.nap(200.0);
    }
    let all = rig.styles();
    assert_eq!((all.len(), bar(&all[3])[1].clone()), (4, vec![Weather, Start, Search, Assistant, Apps]));

    rig.focus(bit(Music));
    rig.shift(code::RIGHT);
    rig.nap(200.0);
    let start = rig.one().widths.get(Music).unwrap();
    assert_eq!(start, dock.widths.get(Music).unwrap_or(232.0) + 10.0);
    // Szybkie klawisze idą rzadko, a ostatni zawsze.
    for _ in 0..24 {
        rig.shift(code::LEFT);
    }
    rig.nap(400.0);
    let all = rig.styles();
    assert!(all.len() < 10, "{}", all.len());
    assert_eq!(all.last().unwrap().widths.get(Music), Some(42.0));
}

#[test]
fn the_same_preview_works_in_every_section_but_the_arrows_only_in_wyglad() {
    let mut rig = rig("dockyard");
    let place = rig.at("podgląd");
    let (bar_at, start) = (rig.at(bit(Start)), rig.at(bit(Clock)));
    for chapter in [Chapter::Overlays, Chapter::Widgets] {
        rig.click(chapter.button());
        assert_eq!((rig.at("podgląd"), rig.at(bit(Start)), rig.at(bit(Clock))), (place, bar_at, start));
    }
    let (weather, music) = (rig.at(bit(Weather)), rig.at(bit(Music)));
    rig.drag(weather, music.right() - 6.0, weather.center().y);
    assert_eq!(bar(&rig.one())[0][..2], [Music, Weather]);
    rig.focus(bit(Search));
    rig.key(code::RIGHT);
    rig.nap(200.0);
    assert!(rig.sent().is_empty());
    // A z wyłączonym paskiem nie ma czego układać.
    rig.click(Chapter::Look.button());
    rig.stage.view.desk.parts.set(Part::Bar, false);
    rig.focus(bit(Search));
    rig.key(code::RIGHT);
    rig.nap(200.0);
    assert!(rig.sent().is_empty());
}

#[test]
fn a_style_chosen_elsewhere_is_not_undone_by_a_hand_that_holds_a_piece() {
    let mut rig = rig("dockyard");
    let github = rig.at(bit(Github));
    let (x, y) = (github.center().x + 300.0, github.center().y);
    rig.grab(github, x, y);
    rig.outside("macos");
    rig.up(x, y);
    rig.nap(500.0);
    assert!(rig.sent().is_empty());
    assert_eq!((rig.known.base.as_str(), rig.stage.view.desk.style().bar.edge), ("macos", Edge::Top));

    rig.outside("dockyard");
    rig.nap(500.0);
    rig.grab(github, x, y);
    rig.outside("macos");
    rig.key(code::ESCAPE);
    rig.up(x, y);
    rig.part(1);
    rig.focus(Dial::Corners.id());
    rig.key(code::HOME);
    rig.nap(300.0);
    let next = rig.one();
    assert_eq!((next.bar.edge, next.corners), (Edge::Top, 0.0));
}

/* ---- style ---- */

#[test]
fn a_changed_style_is_saved_removed_and_restored() {
    let mut rig = rig("dockyard");
    assert!(!rig.sees("Zmieniono styl Dockyard"));
    rig.focus(bit(Music));
    rig.shift(code::RIGHT);
    rig.nap(300.0);
    rig.sent();
    assert!(rig.sees("Zmieniono styl Dockyard"));
    let write = |rig: &mut Rig| {
        rig.click("zapisz jako własny");
        rig.stage.key(Key::Typed("Mój pasek".into()), rig.now);
        rig.nap(20.0);
    };
    write(&mut rig);
    rig.key(code::ESCAPE);
    assert!(rig.stage.cx.place("nazwa stylu").is_none() && rig.sent().is_empty());
    write(&mut rig);
    rig.click("zapisz styl");
    assert_eq!(rig.sent(), [Act::Styles(Order::Save("Mój pasek".into()))]);
    assert!(!rig.sees("Zmieniono styl Dockyard") && rig.stage.cx.place("nazwa stylu").is_none());

    let own = Id::from(("styl", "Mój pasek"));
    rig.click(own.of("usuń"));
    assert!(rig.sees("Usunąć styl Mój pasek?") && rig.stage.cx.focused(own.of("zostaw")));
    rig.key(code::ESCAPE);
    assert!(!rig.sees("Usunąć styl Mój pasek?") && rig.sent().is_empty());
    rig.click(own.of("usuń"));
    rig.click(own.of("usuń na pewno"));
    assert_eq!(rig.sent(), [Act::Styles(Order::Remove("Mój pasek".into()))]);
    assert!(rig.stage.cx.place(own).is_none() && rig.sees("Zmieniono styl Dockyard"));
    rig.click("przywróć styl");
    assert_eq!(rig.sent(), [Act::Styles(Order::Use("dockyard".into()))]);
    assert_eq!(*rig.stage.view.desk.style(), built_in("dockyard"));
}

#[test]
fn a_question_about_removing_does_not_wait_in_another_section() {
    let mut rig = rig("dockyard");
    rig.known.styles.push(kept("mój", true, Style { name: "Mój".into(), ..built_in("dockyard") }));
    rig.known.broken = vec![Flaw { file: "zepsuty.json".into(), reason: "Plik nie jest poprawnym JSON-em (wiersz 3).".into() }];
    rig.stage.focus(false, rig.now);
    rig.stage.focus(true, rig.now);
    rig.nap(100.0);
    assert!(rig.sees("Mój") && rig.sees("zepsuty.json Plik nie jest poprawnym JSON-em (wiersz 3)."));
    rig.click(Id::from(("styl", "mój")).of("usuń"));
    rig.click(Chapter::Overlays.button());
    assert!(!rig.stage.key(Key::Down(code::ESCAPE, Mods::default()), rig.now));
    rig.click(Chapter::Look.button());
    assert!(!rig.sees("Usunąć styl Mój?"));
    rig.click("folder ze stylami");
    assert_eq!(rig.sent(), [Act::StylesFolder]);
}

/* ---- kolory i układ ---- */

#[test]
fn a_slider_tells_the_program_rarely_and_a_late_answer_undoes_nothing() {
    let mut rig = rig("dockyard");
    rig.part(1);
    let glass = Dial::Glass.id();
    rig.focus(glass);
    rig.key(code::HOME);
    rig.nap(300.0);
    rig.sent();
    for _ in 0..40 {
        rig.stage.key(Key::Down(code::RIGHT, Mods::default()), rig.now);
        rig.nap(10.0);
    }
    rig.nap(300.0);
    let all = rig.styles();
    assert!((2..=6).contains(&all.len()) && all.last().unwrap().glass == Some(40.0), "{}", all.len());

    rig.slow = true;
    rig.key(code::RIGHT);
    rig.nap(200.0);
    rig.key(code::END);
    let late = std::mem::take(&mut rig.late);
    assert!(!late.is_empty());
    late.into_iter().for_each(|state| rig.stage.view.styles(Ok(state), &mut rig.stage.cx));
    assert_eq!(rig.stage.view.desk.style().glass, Some(100.0));
    rig.slow = false;
    rig.nap(400.0);
    assert_eq!(rig.known.style.glass, Some(100.0));
    rig.sent();

    rig.refuse = Some("Nie udało się zapisać ustawień");
    rig.key(code::HOME);
    rig.nap(300.0);
    assert!(rig.sees("Nie udało się zapisać ustawień"));
    assert_eq!(rig.stage.view.desk.style().glass, Some(100.0));
}

#[test]
fn an_accent_an_edge_a_shape_and_the_dock_go_to_the_style() {
    let mut rig = rig("dockyard");
    rig.part(1);
    rig.click(Id::from("akcent").of(3));
    let green = rig.one();
    assert_eq!((green.accent(false), green.accent(true)), ("#7dcf9f", "#1c7f49"));
    rig.part(2);
    assert!(!rig.sees("Dok"));
    for (what, at) in [(Pick::Edge, 1), (Pick::Shape, 1), (Pick::Apps, 1)] {
        rig.click(what.id().of(at));
    }
    let last = rig.styles().pop().unwrap();
    assert!(last.bar.edge == Edge::Top && last.shape() == super::super::style::Shape::Strip && last.dock.apps);
    for (at, side) in [(1, Side::Left), (2, Side::Right)] {
        rig.click(Pick::Side.id().of(at));
        assert_eq!(rig.one().dock.side, side);
    }
    // Zwykła półka stoi tylko na dole, a pasek na dole zabiera z niej programy.
    rig.click(Pick::Apps.id().of(0));
    assert_eq!(rig.one().dock.side, Side::Bottom);
    rig.click(Pick::Apps.id().of(1));
    rig.click(Pick::Edge.id().of(0));
    assert!(!rig.styles().pop().unwrap().dock.apps);
    assert!(rig.sees("Przycisk Start"));
    rig.click(Id::from("znak startu").of(1));
    rig.click(Id::from("znak startu").of(6));
    assert_eq!(rig.sent(), [Act::Mark("windows"), Act::OwnMark]);
}

#[test]
fn an_own_colour_is_picked_with_the_hand_the_keys_or_its_number() {
    let mut rig = rig("dockyard");
    rig.part(1);
    let own = Id::from("własny kolor");
    let place = rig.at(own).center();
    rig.down(place.x, place.y);
    rig.up(place.x, place.y);
    rig.nap(400.0);
    let shade = rig.at(own.of("biel i czerń"));
    assert!(rig.stage.cx.focused(own.of("biel i czerń")) && rig.sent().is_empty());
    rig.drag(shade, shade.right() - 1.0, shade.y + 1.0);
    let color = rig.styles().pop().unwrap();
    assert_ne!(color.accent(false), built_in("dockyard").accent(false));
    rig.key(code::LEFT);
    rig.nap(300.0);
    assert_ne!(rig.one().accent(false), color.accent(false));
    rig.key(code::ESCAPE);
    assert!(rig.stage.cx.place(own.of("biel i czerń")).is_none() && rig.stage.cx.focused(own));
}

/* ---- tablica ---- */

#[test]
fn a_chip_is_carried_between_the_columns_and_the_preview_follows() {
    let (mut rig, mac) = (rig("macos"), built_in("macos"));
    rig.part(2);
    assert!(rig.stage.cx.place(chip(Apps)).is_none(), "programy są w doku");
    let stage = rig.at("podgląd").center().x;
    let (from, music) = (rig.at(chip(Clock)), rig.at(chip(Music)));
    let to = rig.at(Id::from("tablica"));
    rig.grab(from, to.center().x, from.center().y);
    rig.nap(500.0);
    assert!(rig.sent().is_empty() && (rig.at(bit(Clock)).center().x - stage).abs() < 1.0);
    rig.up(to.center().x, from.center().y);
    rig.nap(400.0);
    let next = rig.one();
    assert!(next.bar.center.contains(&Clock) && !next.bar.right.contains(&Clock));
    only_bar(&next, &mac);

    let weather = rig.at(chip(Weather));
    rig.drag(weather, music.right() - 4.0, music.center().y + 2.0);
    assert_eq!(rig.one().bar.left[..5], [Start, Title, Music, Weather, Github]);
    let github = rig.at(chip(Github));
    rig.drag(github, github.center().x + 9.0, github.center().y);
    rig.grab(github, to.right() - 60.0, github.center().y);
    rig.key(code::ESCAPE);
    rig.up(to.right() - 60.0, github.center().y);
    rig.nap(400.0);
    assert!(rig.sent().is_empty());
    let back = rig.at(chip(Github));
    assert!((back.x - github.x).abs() < 1.0);
}

#[test]
fn hiding_switches_a_part_off_or_takes_a_piece_out_of_the_style() {
    let mut rig = rig("macos");
    rig.part(2);
    let tray = |rig: &Rig| rig.at(chip(Limits)).center();
    for piece in [Github, Title, Search] {
        let (from, to) = (rig.at(chip(piece)), tray(&rig));
        rig.drag(from, to.x, to.y);
        match piece {
            Github => assert_eq!(rig.flips(), [(Part::Github, false)]),
            Title => assert!(!rig.one().bar.all().any(|one| one == Title)),
            _ => assert!(rig.sent().is_empty(), "szukajki nie da się schować"),
        }
    }
    let (from, to) = (rig.at(chip(Github)), rig.at("tablica"));
    rig.drag(from, to.center().x, to.y + 60.0);
    let sent = rig.sent();
    assert!(sent.contains(&Act::Set { part: Part::Github, on: true }) && rig.known.style.bar.center.contains(&Github), "{sent:?}");
    rig.click(chip(Title));
    rig.click("schowaj element");
    assert_eq!(rig.one().bar.left[..2], [Start, Title]);
}

#[test]
fn a_chosen_piece_is_set_with_the_buttons() {
    let mut rig = rig("macos");
    rig.part(2);
    rig.click(chip(Weather));
    assert_eq!(rig.stage.view.desk.picked, Some(Weather));
    assert!(rig.sees("Dopasuj") && !rig.sees("Sam obrazek") && rig.sees("Schowaj"));
    let area = |at: usize| Id::from("część elementu").of(at);
    rig.click(area(1));
    assert!(rig.one().bar.center.contains(&Weather));
    rig.click(area(0));
    rig.sent();
    rig.click(Id::from("krok elementu").of(0));
    let left = rig.one().bar.left;
    assert_eq!(left.iter().filter(|one| ![Limits, Openbot].contains(one)).copied().collect::<Vec<_>>(), [Start, Title, Music, Weather, Github]);

    rig.click(chip(Music));
    rig.focus("szerokość elementu na tablicy");
    rig.key(code::END);
    rig.nap(300.0);
    assert!(rig.one().widths.get(Music).unwrap() > 300.0);
    rig.click("sam obrazek");
    assert_eq!(rig.one().widths.get(Music), Some(42.0));
    rig.click("dopasuj element");
    assert_eq!(rig.one().widths.get(Music), None);
    for on in [false, true] {
        rig.click("schowaj element");
        assert_eq!(rig.flips(), [(Part::Music, on)]);
        assert_eq!(rig.sees("Pokaż"), !on);
    }
    rig.click(chip(Clock));
    assert!(rig.stage.cx.place("schowaj element").is_none() && !rig.sees("Dopasuj"));
    rig.click(chip(Assistant));
    assert!(rig.sees("Wyłącz"));
}

#[test]
fn the_board_works_from_the_keyboard() {
    let mut rig = rig("macos");
    rig.part(2);
    rig.focus(chip(Title));
    rig.key(code::RIGHT);
    rig.nap(300.0);
    assert_eq!(rig.one().bar.left[..3], [Start, Weather, Title]);
    assert!(rig.stage.cx.focused(chip(Title)));
    rig.key(code::ENTER);
    rig.key(code::TAB);
    let area = |at: usize| Id::from("część elementu").of(at);
    assert!(rig.stage.cx.focused(area(0)));
    rig.shift(code::TAB);
    assert!(rig.stage.cx.focused(chip(Title)));
    rig.key(code::DELETE);
    rig.nap(300.0);
    assert!(!rig.one().bar.all().any(|one| one == Title) && rig.stage.cx.focused(chip(Title)));
    // Delete nie wyłącza asystenta.
    rig.focus(chip(Assistant));
    rig.key(code::DELETE);
    assert!(rig.sent().is_empty());
    rig.focus(chip(Weather));
    rig.shift(code::RIGHT);
    rig.nap(300.0);
    assert!(rig.one().widths.get(Weather).is_some());
}

#[test]
fn the_board_follows_what_was_changed_elsewhere() {
    let mut rig = rig("macos");
    rig.part(2);
    let (from, to) = (rig.at(chip(Music)), rig.at("tablica"));
    rig.grab(from, to.right() - 60.0, from.center().y);
    rig.outside("dockyard");
    rig.up(to.right() - 60.0, from.center().y);
    rig.nap(400.0);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.stage.view.desk.style(), built_in("dockyard"));
    assert!(rig.stage.cx.place(chip(Apps)).is_some());
    rig.stage.view.desk.parts.set(Part::Bar, false);
    rig.nap(100.0);
    assert!(rig.stage.cx.place("tablica").is_none());
}

#[test]
fn nothing_on_the_board_sticks_out_in_any_window() {
    for (base, size) in [("dockyard", (760.0, 640.0)), ("macos", (760.0, 640.0)), ("island", (1180.0, 800.0)), ("macos", (1500.0, 960.0))] {
        let mut rig = rig(base);
        rig.stage.cx.size = Size { w: size.0, h: size.1 };
        rig.part(2);
        rig.click(chip(Music));
        let table = rig.at("tablica");
        let all: Vec<_> = rig.known.style.bar.all().filter_map(|piece| rig.stage.cx.place(chip(piece)).map(|r| (piece, r))).collect();
        assert!(all.len() > 9);
        for (piece, r) in all {
            assert!(r.x >= table.x && r.right() <= table.right() && r.bottom() <= table.bottom() + 0.5, "{base} {size:?} {piece:?} {r:?} {table:?}");
        }
    }
}
