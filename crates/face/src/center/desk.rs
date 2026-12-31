//! To, co wspólne wszystkim działom: które części są włączone, na co ktoś wskazuje, styl i dopisek o kłopocie. Dostaje to każdy dział.

use super::{
    parts::{Part, Parts},
    plan::{docks, edges, Auto},
    style::Style,
    talk::Talk,
    bits::{line, Line},
    Act, Chapter,
};
use crate::look::{Piece, Side};
use canvas::{node::Id, stage::Cx};

/// Te elementy znikają z paska razem ze swoim przełącznikiem. Przełączniki pozostałych zmieniają tylko to, co się po kliknięciu otwiera.
pub const SWITCHED: [Piece; 8] = [Piece::Weather, Piece::Music, Piece::Github, Piece::Meters, Piece::Limits, Piece::Openbot, Piece::Notices, Piece::Assistant];
/// Bez tych pasek się obejdzie, więc chowa się je, wyjmując ze stylu (`Piece::optional` w src/style.rs).
pub const OPTIONAL: [Piece; 2] = [Piece::Title, Piece::Desktop];

/// Układ pokazany na podglądzie na czas przeciągania na tablicy.
#[derive(Clone, PartialEq, Debug)]
pub struct Peek {
    pub piece: Piece,
    pub shown: bool,
    pub style: Style,
}

#[derive(Default)]
pub struct Desk {
    pub parts: Parts,
    /// Część, na którą wskazuje kursor albo klawiatura: świeci się i jej karta, i miejsce na pulpicie.
    pub hot: Option<Part>,
    /// Kłopot do pokazania pod podglądem.
    pub note: String,
    pub talk: Talk,
    pub peek: Option<Peek>,
    /// Element wybrany na tablicy.
    pub picked: Option<Piece>,
    /// Do kiedy podgląd pokazuje powiększoną ikonę, bo ktoś przesuwa suwak.
    pub zooming: Option<f64>,
    pub auto: Auto,
    /// Element, który przed chwilą wyłączono kliknięciem; maleje dopiero, gdy kursor z niego zejdzie, żeby drugie kliknięcie w niego trafiło.
    pub steady: Option<Piece>,
    /// Okno jest na ekranie i ktoś na nie patrzy.
    pub open: bool,
    /// Czeka nowa wersja, więc przy dziale Program świeci kropka.
    pub waiting: bool,
    /// Przesunięcie strefy w minutach.
    pub offset: i64,
    /// Teraz, w sekundach od 1970 roku.
    pub unix: i64,
    /// Ile strona jest przewinięta i dokąd ma stanąć od razu, bez przejazdu.
    pub rolled: f32,
    pub roll: Option<f32>,
    /// Strona ma wrócić na górę.
    pub(super) top: bool,
    pub(super) target: Option<Id>,
    pub(super) goes: Option<(Chapter, String)>,
    out: Vec<Act>,
}

impl Desk {
    /// Wysyła prośbę do programu.
    pub fn tell(&mut self, act: Act) {
        self.out.push(act);
    }
    pub(super) fn take(&mut self) -> Vec<Act> {
        self.out.extend(self.talk.take().into_iter().map(Act::Styles));
        std::mem::take(&mut self.out)
    }

    /// Przewija stronę do tego elementu, gdy tylko się na niej pojawi.
    pub fn show(&mut self, id: impl Into<Id>) {
        self.target = Some(id.into());
    }
    /// Prowadzi do ustawień `at` w innym dziale.
    pub fn go(&mut self, chapter: Chapter, at: &str) {
        self.goes = Some((chapter, at.into()));
    }
    /// Pokazuje się inny dział.
    pub(super) fn leave(&mut self) {
        (self.hot, self.note, self.target, self.peek, self.picked) = (None, String::new(), None, None, None);
    }
    /// Klawiatura na karcie wskazuje jej część tak samo jak kursor.
    pub(super) fn focused(&mut self, id: Id) {
        self.hot = Part::all().find(|part| tile(*part) == id || tile(*part).of("switch") == id);
    }
    /// Karta części: znak, nazwa, co teraz robi i przełącznik. `enter` i `leave` mają ustawić i zdjąć `hot`, na przykład przez `point`.
    pub fn card<M: Clone + 'static>(&self, cx: &mut Cx, part: Part, flip: M, enter: M, leave: M) -> Line<M> {
        let on = self.on(part);
        let idle = part.needs().is_some_and(|other| !self.on(other));
        line(tile(part), part.icon(), part.name(), part.about(on)).switch(cx, Some(on), flip).off(!on || idle).hot(self.hot == Some(part)).watch(enter, leave)
    }
    /// Kursor wszedł na część (`inside`) albo z niej zszedł.
    pub fn point(&mut self, part: Part, inside: bool) {
        if inside {
            self.hot = Some(part);
        } else if self.hot == Some(part) {
            self.hot = None;
        }
    }

    pub fn on(&self, part: Part) -> bool {
        self.parts.on(part)
    }
    /// Przestawia część. Na ekranie zmienia się od razu, a gdy program odmówi, wraca.
    pub fn flip(&mut self, part: Part, on: bool) {
        self.parts.set(part, on);
        self.tell(Act::Set { part, on });
    }
    pub fn toggle(&mut self, part: Part) {
        self.flip(part, !self.on(part));
    }

    pub fn style(&self) -> &Style {
        &self.talk.style
    }
    pub fn change(&mut self, next: Style, cx: &mut Cx) {
        self.talk.change(next, cx);
    }

    /// Dok stoi naprawdę: pasek jest u góry i ani jego, ani półki nikt nie wyłączył.
    pub fn docked(&self) -> bool {
        docks(self.style()) && self.on(Part::Bar) && self.on(Part::Shelf)
    }
    /// Bok ekranu, przy którym stoi dok.
    pub fn side(&self) -> Option<Side> {
        Some(self.style().dock.side).filter(|side| self.docked() && *side != Side::Bottom)
    }
    /// Tych na pasku nie ma, bo stoją na doku.
    pub fn gone(&self) -> &'static [Piece] {
        if self.docked() { &[Piece::Apps] } else { &[] }
    }
    /// Czy element jest włączony; te bez przełącznika zawsze są.
    pub fn stands(&self, piece: Piece) -> bool {
        !SWITCHED.contains(&piece) || Part::of(piece).is_none_or(|part| self.on(part))
    }
    /// Wyłączone, po których na podglądzie zostaje ślad.
    pub fn off(&self) -> Vec<Piece> {
        SWITCHED.into_iter().filter(|piece| match &self.peek {
            _ if self.steady == Some(*piece) => false,
            Some(peek) if peek.piece == *piece => !peek.shown,
            _ => !self.stands(*piece),
        }).collect()
    }
    /// Schowane: wyłączone przełącznikiem i te, których styl w ogóle nie stawia.
    pub fn hidden(&self) -> Vec<Piece> {
        let bar = &self.style().bar;
        OPTIONAL.into_iter().filter(|piece| !bar.all().any(|one| one == *piece)).chain(bar.all().filter(|piece| !self.stands(*piece))).collect()
    }
    /// Szerokość widgetu: ze stylu albo dopasowana.
    pub fn width(&self, piece: Piece) -> f64 {
        self.style().widths.get(piece).unwrap_or(self.auto.of(piece).round() as f64)
    }

    /// Przesuwa element o jedno miejsce, także do sąsiedniej części. `unseen` to te, których tam nie widać.
    pub fn step(&mut self, piece: Piece, way: i32, unseen: &[Piece], cx: &mut Cx) {
        let shown = |style: &Style| [0, 1, 2].map(|area| style.bar.area(area).iter().copied().filter(|other| !unseen.contains(other)).collect::<Vec<_>>());
        let now = shown(self.style());
        let mut spots = super::plan::places(self.style(), piece, unseen);
        let at = spots.iter().position(|(_, next)| shown(next) == now).map_or(-1, |at| at as i32) + way;
        if at >= 0 && (at as usize) < spots.len() {
            self.change(spots.swap_remove(at as usize).1, cx);
        }
    }
    /// Zmienia szerokość widgetu o jeden krok klawisza i oddaje nową.
    pub fn stretch(&mut self, piece: Piece, way: i32, cx: &mut Cx) -> Option<f64> {
        let (low, _) = edges(piece).filter(|_| !self.off().contains(&piece))?;
        let to = self.width(piece) + way as f64 * 10.0;
        let next = if piece == Piece::Weather || to >= low { super::plan::fitting(piece, to) } else if way < 0 && self.width(piece) <= low { super::plan::PICTURE } else { low };
        self.change(self.style().sized(piece, Some(next)), cx);
        Some(next)
    }
}

/// Karta części na stronie działu.
pub fn tile(part: Part) -> Id {
    Id::from("karta").of(part as usize)
}

/// Nazwa elementu paska.
pub fn name(piece: Piece) -> &'static str {
    use words::pick;
    match piece {
        Piece::Apps => pick("Otwarte programy", "Open programs"),
        Piece::Tray => pick("Ukryte ikony", "Hidden icons"),
        Piece::Status => pick("Dźwięk i sieć", "Sound and network"),
        Piece::Clock => pick("Zegar", "Clock"),
        Piece::Title => pick("Nazwa programu", "Program name"),
        Piece::Desktop => pick("Pokaż pulpit", "Show desktop"),
        _ => Part::of(piece).map_or("", Part::name),
    }
}

/// Znak elementu.
pub fn sign(piece: Piece) -> &'static str {
    match piece {
        Piece::Tray => r#"<path d="m5.5 12 4.5-4.5 4.5 4.5"/>"#,
        Piece::Title => r#"<path d="M4.500 6V4.500h11V6M10 4.500v11M7.500 15.500h5"/>"#,
        Piece::Desktop => r#"<rect x="2.800" y="4" width="14.400" height="12" rx="2.200"/><path d="M14 7.500v5"/>"#,
        _ => Part::of(piece).map_or("", Part::icon),
    }
}
