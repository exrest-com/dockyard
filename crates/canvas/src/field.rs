//! Pole tekstowe. Widok trzyma je w swoim stanie, wstawia do drzewa (`Field::node`) i oddaje mu wszystko, co przyszło jako `Input`
//! (`Field::take`), a w odpowiedzi słyszy, czy treść się zmieniła. Klawisze przynosi scena, gdy pole ma klawiaturę.
//!
//! Miejsca w tekście to bajty, zawsze na granicy tego, co człowiek uważa za jeden znak: litera z dostawionym akcentem i emoji złożone
//! z kilku części nigdy się nie rozpadają. Windows liczy w UTF-16, więc przelicza się dopiero przy pytaniu o układ.

use crate::{
    color::{white, Color},
    geom::{pt, rect, Point, Rect, Size},
    gfx::{Cmd, Shape},
    node::{draw, own, row, stack, Cursor, Drag, Id, Len, Node, Own, Role, Side},
    stage::{Cx, Key, Mods},
    text::{Align, Block, Flow, Run, Text, Type, Words},
};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::Win32::Globalization::{GetStringTypeW, CT_CTYPE3};

/// Schowek. Próby mają swój, a prawdziwy daje okno (`host`).
pub trait Clip {
    fn read(&self) -> Option<String>;
    fn write(&self, words: &str);
}

/// Schowek tylko w pamięci widoku.
#[derive(Default)]
pub struct Pocket(RefCell<Option<String>>);

impl Clip for Pocket {
    fn read(&self) -> Option<String> {
        self.0.borrow().clone()
    }
    fn write(&self, words: &str) {
        self.0.replace(Some(words.to_owned()));
    }
}

/// Co przyszło do pola. Widok tylko podaje to dalej.
#[derive(Clone, PartialEq, Debug)]
pub enum Input {
    Key(Key),
    Drag(Drag),
    Wheel(f32),
    /// Tekst układany w IME, jeszcze niezatwierdzony; kursor w znakach UTF-16.
    Compose { text: String, caret: u32 },
    /// Cała treść naraz: z czytnika ekranu.
    Write(String),
    /// Pole dostało klawiaturę; `tab`, gdy klawiszem Tab.
    Focus { tab: bool },
    Blur,
}

/// Odpowiedź pola.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Told {
    /// Treść jest ta sama.
    Nothing,
    Changed,
    /// Enter bez Shift. Pole nic z nim nie robi: widok wysyła, a jeśli woli nowy wiersz, woła `put("\n")`.
    Enter,
    Focused,
    /// Straciło klawiaturę; treść jest ostateczna.
    Blurred,
}

/// Wygląd treści. Ramkę, tło i odstępy ma sam element, który oddaje `node`.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub look: Type,
    /// Napis w pustym polu.
    pub hint: String,
    pub faint: Color,
    pub select: Color,
    /// Bez tego kursor ma kolor tekstu.
    pub caret: Option<Color>,
}

impl Default for Style {
    fn default() -> Self {
        Style { look: Type::default(), hint: String::new(), faint: white(0.5), select: crate::color::rgb(0x4d8dff).alpha(0.45), caret: None }
    }
}

mod key {
    pub const BACK: u16 = 0x08;
    pub const ENTER: u16 = 0x0d;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const INSERT: u16 = 0x2d;
    pub const DELETE: u16 = 0x2e;
}

/* ---- granice znaków i słów ---- */

/// Znak, który nie zajmuje miejsca i należy do poprzedniego.
fn is_mark(c: char) -> bool {
    match c as u32 {
        0..0x300 => false,
        0x200d | 0xfe00..=0xfe0f | 0x1f3fb..=0x1f3ff | 0xe0020..=0xe007f | 0xe0100..=0xe01ef => true,
        code @ ..0x10000 => {
            let mut kind = 0u16;
            unsafe { GetStringTypeW(CT_CTYPE3, &[code as u16], &mut kind) }.is_ok() && kind & 1 != 0 // C3_NONSPACING
        }
        _ => false,
    }
}

fn is_flag(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}

/// Czy w tym miejscu nie wolno stanąć, bo rozdzieliłoby jeden znak.
fn joined(words: &str, at: usize) -> bool {
    if !words.is_char_boundary(at) {
        return true;
    }
    let (Some(next), Some(last)) = (words[at..].chars().next(), words[..at].chars().next_back()) else { return false };
    if last == '\n' {
        return false;
    }
    // Dwie litery kraju to jedna flaga.
    let flags = || words[..at].chars().rev().take_while(|c| is_flag(*c)).count();
    is_mark(next) || last == '\u{200d}' || is_flag(next) && flags() % 2 == 1
}

fn next(words: &str, at: usize) -> usize {
    (at + 1..words.len()).find(|at| !joined(words, *at)).unwrap_or(words.len())
}

fn prev(words: &str, at: usize) -> usize {
    (0..at).rev().find(|at| !joined(words, *at)).unwrap_or(0)
}

/// Najbliższe dozwolone miejsce, nie dalej niż `at`.
fn settle(words: &str, at: usize) -> usize {
    let at = at.min(words.len());
    if joined(words, at) { prev(words, at) } else { at }
}

#[derive(PartialEq, Clone, Copy)]
enum Sort {
    Space,
    Letter,
    Other,
}

fn sort(c: char) -> Sort {
    if c.is_whitespace() {
        Sort::Space
    } else if c.is_alphanumeric() || c == '_' || is_mark(c) {
        Sort::Letter
    } else {
        Sort::Other
    }
}

/// Początek następnego słowa.
fn next_word(words: &str, at: usize) -> usize {
    let rest = &words[at..];
    let Some(first) = rest.chars().next().map(sort) else { return at };
    let over = rest.trim_start_matches(|c| sort(c) == first).trim_start_matches(char::is_whitespace);
    settle(words, words.len() - over.len())
}

/// Początek tego słowa albo poprzedniego.
fn prev_word(words: &str, at: usize) -> usize {
    let before = words[..at].trim_end_matches(char::is_whitespace);
    let Some(last) = before.chars().next_back().map(sort) else { return 0 };
    settle(words, before.trim_end_matches(|c| sort(c) == last).len())
}

/// Słowo, odstęp albo znaki przestankowe w tym miejscu.
fn word_at(words: &str, at: usize) -> Range<usize> {
    let Some(kind) = words[at..].chars().next().filter(|c| *c != '\n').or(words[..at].chars().next_back()).map(sort) else { return at..at };
    let same = |c: char| sort(c) == kind && c != '\n';
    words[..at].trim_end_matches(same).len()..words.len() - words[at..].trim_start_matches(same).len()
}

fn line_at(words: &str, at: usize) -> Range<usize> {
    words[..at].rfind('\n').map_or(0, |n| n + 1)..words[at..].find('\n').map_or(words.len(), |n| at + n)
}

fn units(words: &str) -> usize {
    words.chars().map(char::len_utf16).sum()
}

/// Miejsce w bajtach po tylu znakach UTF-16.
fn byte_at(words: &str, unit: usize) -> usize {
    let mut left = unit;
    for (at, c) in words.char_indices() {
        if left < c.len_utf16() {
            return at;
        }
        left -= c.len_utf16();
    }
    words.len()
}

/* ---- pole ---- */

/// Po czym przeciąganie zaznacza.
#[derive(Clone, Copy, PartialEq)]
enum Grain {
    Letter,
    Word,
    Line,
}

/// Zmiany tego samego rodzaju, jedna po drugiej, cofają się razem.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Typing,
    Erasing,
    Whole,
    /// Podmiana od programu.
    Swap,
}

struct Past {
    words: String,
    at: usize,
    from: usize,
}

/// Tyle zmian można cofnąć.
const DEEP: usize = 100;
/// Po takiej przerwie w pisaniu cofa się osobno.
const PAUSE: f64 = 1000.0;
/// Kliknięcia tak bliskie w czasie i miejscu liczą się razem.
const TWICE: f64 = 500.0;
const NEAR: f32 = 4.0;

/// Prostokąt od Windows stoi w wierszu trochę niżej albo wyżej, zależnie od pisma; ten zajmuje cały wiersz.
fn in_line(r: Rect, line: f32) -> Rect {
    rect(r.x, (r.center().y / line).floor().max(0.0) * line, r.w, line)
}

/// To, co wiadomo dopiero po ułożeniu. Zapisuje to malowanie, a czyta następne zdarzenie.
#[derive(Default)]
struct Seen {
    /// Widoczne miejsce na treść, w oknie.
    area: Cell<Rect>,
    /// Róg treści w oknie; przesuwa go przewijanie.
    origin: Cell<Point>,
    scroll: Cell<(f32, f32)>,
    all: Cell<Size>,
    /// Kursor od rogu widocznego miejsca.
    caret: Cell<Option<Rect>>,
    /// Kursor się ruszył, więc trzeba go pokazać.
    follow: Cell<bool>,
}

pub struct Field {
    id: Id,
    words: String,
    /// Kursor i drugi koniec zaznaczenia.
    at: usize,
    from: usize,
    many: bool,
    secret: bool,
    /// Najwięcej znaków UTF-16, jak `maxlength`.
    most: usize,
    look: Type,
    compose: Option<(String, u32)>,
    undo: Vec<Past>,
    redo: Vec<Past>,
    last: Option<(Change, f64)>,
    grain: Grain,
    /// Od czego zaczęło się zaznaczanie wskaźnikiem.
    pivot: Range<usize>,
    pulls: bool,
    clicks: u32,
    clicked: (f64, Point),
    /// Kolumna, której trzyma się chodzenie w górę i w dół.
    goal: Option<f32>,
    /// Od tej chwili liczy się mruganie: przy pisaniu kursor nie gaśnie.
    woke: f64,
    seen: Rc<Seen>,
}

impl Default for Field {
    fn default() -> Self {
        Field::new()
    }
}

impl Field {
    /// Jeden wiersz.
    pub fn new() -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        Field {
            id: Id(crate::mix(&[0xf1e1d, COUNT.fetch_add(1, Ordering::Relaxed)])), words: String::new(), at: 0, from: 0, many: false, secret: false, most: usize::MAX, look: Type::default(), compose: None,
            undo: Vec::new(), redo: Vec::new(), last: None, grain: Grain::Letter, pivot: 0..0, pulls: false, clicks: 0, clicked: (f64::NEG_INFINITY, Point::default()), goal: None, woke: 0.0, seen: Rc::default(),
        }
    }
    /// Rośnie z treścią, a najwyższe miejsce daje mu widok (`max_h`); potem się przewija.
    pub fn many_lines() -> Self {
        Field { many: true, ..Field::new() }
    }
    /// Kropki zamiast liter. Nie da się tego skopiować ani przeczytać czytnikiem.
    pub fn secret(self) -> Self {
        Field { secret: true, ..self }
    }
    pub fn most(self, units: usize) -> Self {
        Field { most: units, ..self }
    }
    pub fn named(self, id: impl Into<Id>) -> Self {
        Field { id: id.into(), ..self }
    }

    pub fn id(&self) -> Id {
        self.id
    }
    /// Treść bez tego, co dopiero się układa w IME.
    pub fn text(&self) -> &str {
        &self.words
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// Więcej się nie zmieści, więc z wklejonego tekstu mogło czegoś ubyć.
    pub fn is_full(&self) -> bool {
        units(&self.words) + 1 >= self.most
    }
    pub fn chosen(&self) -> &str {
        &self.words[self.span()]
    }
    pub fn focus(&self, cx: &mut Cx) {
        cx.focus(self.id);
    }
    /// Oddaje klawiaturę, jeśli to pole ją ma.
    pub fn blur(&self, cx: &mut Cx) {
        if cx.focused(self.id) {
            cx.blur();
        }
    }

    /// Nowa treść od programu. Tego nie da się cofnąć.
    pub fn set(&mut self, words: &str) {
        self.words = self.fit(words, self.most);
        (self.at, self.from) = (self.words.len(), self.words.len());
        (self.undo, self.redo, self.last, self.compose, self.goal) = Default::default();
        self.pulls = false;
        self.seen.scroll.set((0.0, 0.0));
        self.seen.follow.set(true);
    }

    pub fn choose_all(&mut self) {
        (self.from, self.at) = (0, self.words.len());
        self.last = None;
    }

    /// Zaznacza kawałek, na przykład nazwę pliku bez końcówki. Miejsca są w bajtach.
    pub fn choose(&mut self, span: Range<usize>) {
        let whole = |at: usize| (0..=at.min(self.words.len())).rfind(|at| self.words.is_char_boundary(*at)).unwrap_or(0);
        (self.from, self.at) = (whole(span.start), whole(span.end));
        self.last = None;
    }

    /// Wstawia w miejscu kursora, zamiast zaznaczenia.
    pub fn put(&mut self, words: &str, cx: &mut Cx) -> Told {
        self.insert(words, Change::Whole, cx)
    }
    /// Kursor i drugi koniec zaznaczenia, w bajtach treści.
    pub fn caret(&self) -> (usize, usize) {
        (self.at, self.from)
    }
    /// Podmienia kawałek treści, nie zabierając kursora: kto stał dalej, zostaje przy swoim tekście. `span` musi trafiać w granice liter.
    /// Podmiany tuż po sobie cofają się razem.
    pub fn swap(&mut self, span: Range<usize>, words: &str, cx: &mut Cx) -> Told {
        let words = self.fit(words, usize::MAX);
        if self.words[span.clone()] == words {
            return Told::Nothing;
        }
        self.keep(Change::Swap, cx.now);
        let grown = span.start + words.len();
        let last = self.at == self.words.len();
        self.words.replace_range(span.clone(), &words);
        let moved = |at: usize| if at >= span.end { at - span.end + grown } else { at.min(grown) };
        (self.at, self.from) = (settle(&self.words, moved(self.at)), settle(&self.words, moved(self.from)));
        self.goal = None;
        // Kto czyta albo poprawia środek, nie chce, żeby mu go odsunięto.
        if last {
            self.seen.follow.set(true);
        }
        cx.redraw();
        Told::Changed
    }
    pub fn copy(&self, cx: &Cx) {
        if !self.secret && self.at != self.from {
            cx.clip.write(self.chosen());
        }
    }
    pub fn cut(&mut self, cx: &mut Cx) -> Told {
        if self.secret || self.at == self.from {
            return Told::Nothing;
        }
        self.copy(cx);
        self.erase(self.span(), Change::Whole, cx)
    }
    pub fn paste(&mut self, cx: &mut Cx) -> Told {
        let clip = cx.clip.clone();
        clip.read().map_or(Told::Nothing, |words| self.insert(&words, Change::Whole, cx))
    }
    pub fn undo(&mut self, cx: &mut Cx) -> Told {
        self.back(false, cx)
    }
    pub fn redo(&mut self, cx: &mut Cx) -> Told {
        self.back(true, cx)
    }

    fn back(&mut self, again: bool, cx: &mut Cx) -> Told {
        let Some(past) = (if again { &mut self.redo } else { &mut self.undo }).pop() else { return Told::Nothing };
        let now = Past { words: std::mem::replace(&mut self.words, past.words), at: self.at, from: self.from };
        if again { self.undo.push(now) } else { self.redo.push(now) }
        (self.at, self.from, self.last, self.pulls) = (past.at, past.from, None, false);
        self.moved(cx);
        Told::Changed
    }

    fn span(&self) -> Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    /// Kursor albo treść się zmieniły.
    fn moved(&mut self, cx: &mut Cx) {
        self.goal = None;
        self.woke = cx.now;
        self.seen.follow.set(true);
        cx.redraw();
    }

    fn go(&mut self, to: usize, select: bool, cx: &mut Cx) {
        self.at = settle(&self.words, to);
        if !select {
            self.from = self.at;
        }
        self.last = None;
        self.moved(cx);
    }

    /// Zapamiętuje stan przed zmianą, chyba że to dalszy ciąg poprzedniej.
    fn keep(&mut self, change: Change, now: f64) {
        self.pulls = false; // zaczęte przeciąganiem zaznaczenie pamięta miejsca w starym tekście
        let same = change != Change::Whole && self.at == self.from && self.last.is_some_and(|(was, at)| was == change && now - at < PAUSE);
        self.last = Some((change, now));
        self.redo.clear();
        if !same {
            if self.undo.len() == DEEP {
                self.undo.remove(0);
            }
            self.undo.push(Past { words: self.words.clone(), at: self.at, from: self.from });
        }
    }

    /// Tekst taki, jaki może stać w tym polu, nie dłuższy niż `room`.
    fn fit(&self, words: &str, room: usize) -> String {
        let words = words.replace("\r\n", "\n").replace('\r', "\n");
        let mut clean: String = words.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).map(|c| if c == '\n' && !self.many { ' ' } else { c }).collect();
        if room < usize::MAX && units(&clean) > room {
            clean.truncate(settle(&clean, byte_at(&clean, room)));
        }
        clean
    }

    fn insert(&mut self, words: &str, change: Change, cx: &mut Cx) -> Told {
        let span = self.span();
        let room = if self.most == usize::MAX { self.most } else { (self.most + units(&self.words[span.clone()])).saturating_sub(units(&self.words)) };
        let words = self.fit(words, room);
        if words.is_empty() {
            return Told::Nothing;
        }
        self.keep(change, cx.now);
        self.words.replace_range(span.clone(), &words);
        self.land(span.start + words.len(), cx);
        Told::Changed
    }

    fn erase(&mut self, span: Range<usize>, change: Change, cx: &mut Cx) -> Told {
        if span.is_empty() {
            return Told::Nothing;
        }
        self.keep(change, cx.now);
        self.words.replace_range(span.clone(), "");
        self.land(span.start, cx);
        Told::Changed
    }

    /// Po zmianie znaki obok mogły się skleić, na przykład akcent z nową literą.
    fn land(&mut self, at: usize, cx: &mut Cx) {
        self.at = if joined(&self.words, at) { next(&self.words, at) } else { at };
        self.from = self.at;
        self.moved(cx);
    }

    /// Kończy układanie tekstu tak, jak stoi.
    fn finish(&mut self, cx: &mut Cx) -> Told {
        let Some((text, _)) = self.compose.take() else { return Told::Nothing };
        cx.settled = true;
        self.insert(&text, Change::Whole, cx)
    }

    /* ---- układ ---- */

    /// To, co widać: treść z układanym tekstem w środku, a w tajnym polu kropki.
    fn shown(&self) -> Text {
        let (made, at) = (self.compose.as_ref().map_or("", |made| made.0.as_str()), self.at);
        let mut words = [&self.words[..at], made, &self.words[at..]].concat();
        let runs = if made.is_empty() { Vec::new() } else { vec![Run { from: self.unit(at) as u32, len: if self.secret { made.chars().count() } else { units(made) } as u32, underline: true, ..Run::default() }] };
        if self.secret {
            words = "•".repeat(words.chars().count());
        }
        let align = if self.many { self.look.align } else { Align::Start }; // jeden wiersz wyrównuje malowanie
        Text { words, look: Type { align, ..self.look }, runs, flow: if self.many { Flow::Wrap } else { Flow::One } }
    }

    /// Miejsce w tym, co widać, liczone przez Windows.
    fn unit(&self, at: usize) -> usize {
        if self.secret { self.words[..at].chars().count() } else { units(&self.words[..at]) }
    }

    fn place(&self, unit: usize) -> usize {
        let at = if self.secret { self.words.char_indices().nth(unit).map_or(self.words.len(), |(at, _)| at) } else { byte_at(&self.words, unit) };
        settle(&self.words, at)
    }

    fn block(&self, cx: &Cx) -> Rc<Block> {
        cx.words().block(&self.shown(), self.many.then(|| self.seen.area.get().w))
    }

    /// Miejsce w tekście pod punktem okna. Za końcem zawiniętego wiersza zostaje w tym wierszu.
    fn under(&self, p: Point, cx: &Cx) -> usize {
        let (origin, block) = (self.seen.origin.get(), self.block(cx));
        self.spot(&block, pt(p.x - origin.x, (p.y - origin.y).clamp(0.0, (block.size.h - 1.0).max(0.0))))
    }

    fn spot(&self, block: &Block, p: Point) -> usize {
        let at = self.place(block.index(p));
        if at > 0 && self.caret_at(block, at).y > p.y { prev(&self.words, at) } else { at }
    }

    fn caret_at(&self, block: &Block, at: usize) -> Rect {
        in_line(block.caret(self.unit(at)), self.look.height())
    }

    /// O tyle wierszy w górę albo w dół, w tej samej kolumnie.
    fn climb(&mut self, lines: f32, select: bool, cx: &mut Cx) {
        let block = self.block(cx);
        let here = self.caret_at(&block, self.at);
        let (x, y) = (self.goal.unwrap_or(here.x), here.y + here.h / 2.0 + lines * self.look.height());
        let to = if y < 0.0 { 0 } else if y >= block.size.h { self.words.len() } else { self.spot(&block, pt(x, y)) };
        self.go(to, select, cx);
        self.goal = Some(x);
    }

    /// Początek albo koniec wiersza, który widać.
    fn edge(&self, end: bool, cx: &Cx) -> usize {
        if !self.many || self.secret {
            return if end { self.words.len() } else { 0 };
        }
        let block = self.block(cx);
        let here = self.caret_at(&block, self.at);
        self.spot(&block, pt(if end { 1e6 } else { -1.0 }, here.y + here.h / 2.0))
    }

    /* ---- zdarzenia ---- */

    /// Oddaje polu to, co przyszło z jego elementu.
    pub fn take(&mut self, input: Input, cx: &mut Cx) -> Told {
        match input {
            Input::Key(Key::Typed(words)) => {
                self.compose = None; // zatwierdzony tekst zastępuje układany
                self.insert(&words, Change::Typing, cx)
            }
            Input::Key(Key::Down(code, mods)) => self.press(code, mods, cx),
            Input::Drag(drag) => self.pull(drag, cx),
            Input::Wheel(notches) => {
                let (x, y) = self.seen.scroll.get();
                // Trzy wiersze na ząbek; dalej niż do końca nie puści malowanie.
                self.seen.scroll.set((x, y - notches * 3.0 * self.look.height()));
                cx.redraw();
                Told::Nothing
            }
            Input::Compose { text, .. } if text.is_empty() => {
                self.compose = None;
                self.moved(cx);
                Told::Nothing
            }
            Input::Compose { text, caret } => {
                // Układany tekst zastępuje zaznaczenie od razu, jak w przeglądarce.
                let told = if self.compose.is_none() { self.erase(self.span(), Change::Whole, cx) } else { Told::Nothing };
                (self.compose, self.pulls) = (Some((text, caret)), false);
                self.moved(cx);
                told
            }
            Input::Write(words) => {
                self.compose = None;
                self.choose_all();
                if words.is_empty() { self.erase(self.span(), Change::Whole, cx) } else { self.insert(&words, Change::Whole, cx) }
            }
            Input::Focus { tab } => {
                self.woke = cx.now;
                self.seen.follow.set(true);
                if tab && !self.many {
                    self.choose_all();
                }
                Told::Focused
            }
            Input::Blur => {
                self.finish(cx);
                self.pulls = false;
                Told::Blurred
            }
        }
    }

    fn press(&mut self, code: u16, Mods { ctrl, shift, alt }: Mods, cx: &mut Cx) -> Told {
        // Ctrl z Altem to AltGr, czyli polskie litery, a nie skróty.
        if alt {
            return Told::Nothing;
        }
        let (at, span) = (self.at, self.span());
        let chosen = !span.is_empty();
        // Granice słów zdradzałyby tajną treść.
        let word = |to: fn(&str, usize) -> usize, far: usize| if self.secret { far } else { to(&self.words, at) };
        let to = match code {
            key::LEFT if ctrl => word(prev_word, 0),
            key::RIGHT if ctrl => word(next_word, self.words.len()),
            key::LEFT if chosen && !shift => span.start,
            key::RIGHT if chosen && !shift => span.end,
            key::LEFT => prev(&self.words, at),
            key::RIGHT => next(&self.words, at),
            key::HOME if ctrl => 0,
            key::END if ctrl => self.words.len(),
            key::HOME => self.edge(false, cx),
            key::END => self.edge(true, cx),
            key::UP | key::PAGE_UP if !self.many => 0,
            key::DOWN | key::PAGE_DOWN if !self.many => self.words.len(),
            key::UP | key::DOWN | key::PAGE_UP | key::PAGE_DOWN => {
                let page = (self.seen.area.get().h / self.look.height() - 1.0).max(1.0).floor();
                let lines = match code {
                    key::UP => -1.0,
                    key::DOWN => 1.0,
                    key::PAGE_UP => -page,
                    _ => page,
                };
                self.climb(lines, shift, cx);
                return Told::Nothing;
            }
            key::BACK | key::DELETE if chosen => {
                return if shift && code == key::DELETE { self.cut(cx) } else { self.erase(span, Change::Whole, cx) };
            }
            key::BACK => {
                let from = if ctrl { word(prev_word, 0) } else { prev(&self.words, at) };
                return self.erase(from..at, Change::Erasing, cx);
            }
            key::DELETE if shift => return Told::Nothing,
            key::DELETE => {
                let to = if ctrl { word(next_word, self.words.len()) } else { next(&self.words, at) };
                return self.erase(at..to, Change::Erasing, cx);
            }
            key::ENTER if self.many && shift => return self.insert("\n", Change::Typing, cx),
            key::ENTER => return Told::Enter,
            key::INSERT if ctrl => return { self.copy(cx); Told::Nothing },
            key::INSERT if shift => return self.paste(cx),
            _ if !ctrl => return Told::Nothing,
            code => return match code as u8 {
                b'A' => {
                    self.choose_all();
                    self.woke = cx.now;
                    cx.redraw();
                    Told::Nothing
                }
                b'C' => { self.copy(cx); Told::Nothing }
                b'X' => self.cut(cx),
                b'V' => self.paste(cx),
                b'Z' if shift => self.redo(cx),
                b'Z' => self.undo(cx),
                b'Y' => self.redo(cx),
                _ => Told::Nothing,
            },
        };
        self.go(to, shift, cx);
        Told::Nothing
    }

    fn pull(&mut self, drag: Drag, cx: &mut Cx) -> Told {
        match drag {
            Drag::Down { .. } => {
                let told = self.finish(cx);
                let p = cx.pointer.unwrap_or_default();
                let (when, near) = self.clicked;
                let again = cx.now - when < TWICE && (p.x - near.x).hypot(p.y - near.y) < NEAR;
                self.clicks = if again { self.clicks % 3 + 1 } else { 1 };
                (self.clicked, self.pulls) = ((cx.now, p), true);
                self.grain = [Grain::Letter, Grain::Word, Grain::Line][self.clicks as usize - 1];
                let at = self.under(p, cx);
                if cx.mods.shift && self.clicks == 1 {
                    self.pivot = self.from..self.from;
                } else {
                    self.pivot = self.whole(at);
                }
                self.reach(at, cx);
                told
            }
            Drag::Move { .. } => {
                if let (true, Some(p)) = (self.pulls, cx.pointer) {
                    self.reach(self.under(p, cx), cx);
                }
                Told::Nothing
            }
            Drag::Up { .. } | Drag::Lost => {
                self.pulls = false;
                Told::Nothing
            }
        }
    }

    /// Cała litera, słowo albo wiersz w tym miejscu.
    fn whole(&self, at: usize) -> Range<usize> {
        match self.grain {
            Grain::Letter => at..at,
            _ if self.secret || self.grain == Grain::Line && !self.many => 0..self.words.len(),
            Grain::Word => word_at(&self.words, at),
            Grain::Line => line_at(&self.words, at),
        }
    }

    /// Zaznacza od miejsca kliknięcia aż dotąd.
    fn reach(&mut self, at: usize, cx: &mut Cx) {
        self.stretch(at);
        self.last = None;
        self.moved(cx);
    }

    /// Zwraca, czy zaznaczenie jest inne.
    fn stretch(&mut self, at: usize) -> bool {
        let (whole, pivot, was) = (self.whole(at), self.pivot.clone(), (self.from, self.at));
        (self.from, self.at) = if whole.start < pivot.start { (pivot.end, whole.start) } else { (pivot.start, whole.end.max(pivot.end)) };
        was != (self.from, self.at)
    }

    /* ---- obraz ---- */

    /// Element pola. Widok daje mu rozmiar, odstępy, tło i nazwę dla czytnika: `.role(Role::Input, "Szukaj")`.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, style: &Style, say: impl Fn(Input) -> M + 'static) -> Node<M> {
        self.look = style.look;
        let focused = cx.focused(self.id);
        if !focused {
            self.finish(cx);
        }
        // Wskaźnik trzymany za brzegiem przewija dalej, choć stoi w miejscu.
        if let (true, Some(p)) = (self.pulls, cx.pointer) {
            let area = self.seen.area.get();
            if !area.is_empty() && (p.x < area.x || p.x > area.right() || self.many && (p.y < area.y || p.y > area.bottom())) {
                // Póki się przesuwa, za brzegiem pojawia się dalszy ciąg.
                if self.stretch(self.under(p, cx)) || self.seen.follow.get() {
                    self.seen.follow.set(true);
                    cx.later(50.0);
                }
            }
        }
        let lit = focused && cx.active;
        let blinks = lit && self.at == self.from;
        let mut shines = blinks;
        if blinks && cx.blink > 0.0 && !cx.still {
            let gone = (cx.now - self.woke).max(0.0);
            let beats = (gone / cx.blink + 1e-6).floor();
            shines = beats % 2.0 == 0.0;
            let left = (beats + 1.0) * cx.blink - gone;
            cx.later(left);
        }
        let say = Rc::new(say);
        let (pull, turn, seen) = (say.clone(), say.clone(), self.seen.clone());
        let caret = {
            let color = style.caret;
            draw(0.0, 0.0, move |r, ink| {
                // Warstwa stoi na pełnych pikselach, więc kursor nie ma rozmytych krawędzi.
                seen.caret.get().map(|c| Cmd::Fill(Shape::Box(rect(r.x + c.x.round(), r.y + c.y.round(), c.w, c.h), [0.0; 4]), color.unwrap_or(ink).into())).into_iter().collect()
            }).over().w(Len::Auto).h(Len::Auto).layer().id(self.id.of("caret")).off().opacity(if shines { 1.0 } else { 0.001 })
        };
        let made = self.compose.as_ref().map_or(0, |(text, caret)| if self.secret { text.chars().count() } else { (*caret as usize).min(units(text)) });
        let sight = Sight {
            text: self.shown(), caret: self.unit(self.at) + made, choice: if focused { self.unit(self.span().start)..self.unit(self.span().end) } else { 0..0 }, style: style.clone(), many: self.many, secret: self.secret, focused,
            faded: !lit, words: cx.gfx.clone(), seen: self.seen.clone(),
        };
        let rolls = self.many && self.seen.all.get().h > self.seen.area.get().h + 0.5;
        // Warstwa zostaje także wtedy, gdy kursor zgasł: miganie to tylko krycie, bez malowania.
        let inside = stack([own(Rc::new(sight))]).align(Side::Stretch).when(blinks, |inside| inside.kid(caret));
        row([inside.w(Len::Part(1.0))]).align(Side::Stretch).id(self.id).cursor(Cursor::Text).role(Role::Input, style.hint.as_str())
            .when(!self.secret, |node| node.value(self.words.as_str())).when(self.secret, Node::secret)
            .drag(move |drag| pull(Input::Drag(drag))).when(rolls, |node| node.wheel(move |by| turn(Input::Wheel(by)))).typing(move |input| say(input))
    }
}

/// Treść pola w jednej klatce.
struct Sight {
    text: Text,
    caret: usize,
    choice: Range<usize>,
    style: Style,
    many: bool,
    secret: bool,
    focused: bool,
    faded: bool,
    words: Rc<crate::gfx::Gfx>,
    seen: Rc<Seen>,
}

impl Own for Sight {
    fn size(&self, room: Option<f32>, words: &Words) -> Size {
        // Szerokość daje widok: pole nie rośnie w bok od pisania.
        let h = if self.many && room.is_some() { words.block(&self.text, room).size.h } else { self.style.look.height() };
        Size { w: 0.0, h }
    }

    fn paint(&self, r: Rect, window: Rect, ink: Color) -> Vec<Cmd> {
        let (words, seen, look) = (&self.words.words, &self.seen, &self.style.look);
        let block = words.block(&self.text, self.many.then_some(r.w));
        let all = Size { w: if self.many { r.w } else { block.size.w + 1.0 }, h: block.size.h };
        let mut caret = in_line(block.caret(self.caret), look.height());
        // Odstępy na końcu wiersza mogą wystawać za pole.
        if self.many {
            caret.x = caret.x.min(r.w - 1.0).max(0.0);
        }
        let whole = caret;
        // Jak w przeglądarce: kursor ma wysokość pisma, a nie wiersza.
        let tall = (look.size * 1.33).round().min(caret.h);
        caret = rect(caret.x, caret.y + ((caret.h - tall) / 2.0).floor(), 1.0, tall);

        let (mut x, mut y) = seen.scroll.get();
        // Bez klawiatury jeden wiersz pokazuje swój początek, jak w przeglądarce.
        if !self.focused && !self.many {
            x = 0.0;
        }
        if seen.follow.take() && self.focused {
            let show = |from: f32, to: f32, at: f32, room: f32| if from < at { from } else if to > at + room { to - room } else { at };
            (x, y) = (show(caret.x, caret.right(), x, r.w), show(whole.y, whole.bottom(), y, r.h));
        }
        (x, y) = (x.clamp(0.0, (all.w - r.w).max(0.0)).round(), y.clamp(0.0, (all.h - r.h).max(0.0)).round());
        seen.scroll.set((x, y));
        // Jeden wiersz stoi na środku wyższego pola i wyrównuje się do boku, dopóki się mieści.
        let free = (r.w - all.w).max(0.0);
        let left = if self.many { 0.0 } else { match look.align { Align::Start => 0.0, Align::Center => free / 2.0, Align::End => free } };
        let top = if self.many { 0.0 } else { ((r.h - all.h) / 2.0).max(0.0) };
        let (dx, dy) = (left - x, top - y);
        seen.area.set(window);
        seen.origin.set(pt(window.x + dx, window.y + dy));
        seen.all.set(all);
        let spot = caret.shift(dx, dy);
        let shows = spot.y < r.h && spot.bottom() > 0.0;
        seen.caret.set((self.focused && shows).then_some(spot));

        let mut cmds = vec![Cmd::Push { mat: crate::geom::Mat::ID, clip: Some((rect(r.x, r.y - 2.0, r.w, r.h + 4.0), 0.0)), opacity: 1.0, mask: None }];
        if self.many {
            cmds = vec![Cmd::Push { mat: crate::geom::Mat::ID, clip: Some((r, 0.0)), opacity: 1.0, mask: None }];
        }
        if !self.choice.is_empty() {
            let color = if self.faded { self.style.select.fade(0.5) } else { self.style.select };
            // Zaznaczony koniec pustego wiersza też widać.
            cmds.extend(block.range(self.choice.start, self.choice.end).into_iter().map(|s| in_line(s, look.height())).map(|s| Cmd::Fill(Shape::Box(rect(r.x + dx + s.x, r.y + dy + s.y, s.w.max(4.0), s.h), [0.0; 4]), color.into())));
        }
        let at = pt(r.x + dx, r.y + dy);
        if self.text.words.is_empty() {
            if !self.style.hint.is_empty() {
                let hint = Text { words: self.style.hint.clone(), look: *look, runs: Vec::new(), flow: if self.many { Flow::Wrap } else { Flow::One } };
                cmds.push(Cmd::Text(words.block(&hint, Some(r.w)), pt(r.x, at.y), self.style.faint));
            }
        } else {
            cmds.push(Cmd::Text(block, at, ink));
        }
        cmds.push(Cmd::Pop);
        cmds
    }

    fn said(&self) -> Option<String> {
        let words = if self.text.words.is_empty() { &self.style.hint } else { &self.text.words };
        (!self.secret && !words.is_empty()).then(|| words.clone())
    }

    fn caret(&self) -> Option<Rect> {
        let area = self.seen.area.get();
        self.seen.caret.get().map(|c| c.shift(area.x, area.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geom::Edges,
        gfx::Gfx,
        node::{column, text},
        stage::{Button, Pointer, Stage, View},
    };

    #[derive(Clone, PartialEq, Debug)]
    enum Msg {
        Name(Input),
        Note(Input),
        Send,
    }

    struct Form {
        name: Field,
        note: Field,
        told: Vec<Told>,
        sent: Vec<String>,
    }

    impl View for Form {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            let style = Style { hint: "Napisz coś".into(), look: Type { line: 20.0, ..Type::default() }, ..Style::default() };
            column([
                self.name.node(cx, &style, Msg::Name).h(30.0).pad(Edges::sides(0.0, 10.0)).role(Role::Input, "Nazwa"),
                self.note.node(cx, &style, Msg::Note).pad(Edges::all(5.0)).max_h(70.0),
                text("Wyślij").id("send").click(Msg::Send).role(Role::Button, "Wyślij"),
            ]).gap(10.0).align(Side::Stretch)
        }
        fn update(&mut self, m: Msg, cx: &mut Cx) {
            let told = match m {
                Msg::Name(input) => self.name.take(input, cx),
                Msg::Note(input) => self.note.take(input, cx),
                Msg::Send => Told::Enter,
            };
            if told == Told::Enter {
                self.sent.push(self.note.text().to_owned());
                self.note.set("");
            }
            self.told.push(told);
        }
    }

    const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };
    const SHIFT: Mods = Mods { shift: true, ..NONE };
    const CTRL: Mods = Mods { ctrl: true, ..NONE };

    struct Desk {
        s: Stage<Form>,
        now: f64,
    }

    impl Desk {
        fn new(name: Field, note: Field) -> Self {
            let mut s = Stage::new(Form { name, note, told: Vec::new(), sent: Vec::new() }, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 200.0, h: 200.0 }, 1.0));
            s.frame(0.0);
            Desk { s, now: 0.0 }
        }
        /// Kursor w polu nazwy.
        fn name() -> Self {
            Desk::over(Field::new())
        }
        fn over(name: Field) -> Self {
            let mut desk = Desk::new(name, Field::many_lines());
            desk.s.view.name.focus(&mut desk.s.cx);
            desk.frame();
            desk
        }
        fn note() -> Self {
            let mut desk = Desk::new(Field::new(), Field::many_lines());
            desk.s.view.note.focus(&mut desk.s.cx);
            desk.frame();
            desk
        }
        fn frame(&mut self) {
            self.now += 10.0;
            self.s.frame(self.now);
        }
        fn typed(&mut self, words: &str) -> &mut Self {
            for c in words.chars() {
                self.s.key(Key::Typed(c.into()), self.now);
            }
            self.frame();
            self
        }
        fn key(&mut self, code: u16, mods: Mods) -> &mut Self {
            self.s.key(Key::Down(code, mods), self.now);
            self.frame();
            self
        }
        fn letter(&mut self, letter: char, mods: Mods) -> &mut Self {
            self.key(letter as u16, mods)
        }
        fn press(&mut self, p: Point) {
            self.s.pointer(Pointer::Down(Button::Left, p), self.now);
        }
        fn click(&mut self, p: Point) {
            self.press(p);
            self.s.pointer(Pointer::Up(Button::Left, p), self.now);
            self.frame();
        }
        /// Treść z kursorem `|` i zaznaczeniem w nawiasach.
        fn see(&self) -> String {
            let view = &self.s.view;
            let f = if self.s.cx.focused(view.note.id) { &view.note } else { &view.name };
            let mut words = f.words.clone();
            if f.at == f.from {
                words.insert(f.at, '|');
            } else {
                let span = f.span();
                words.insert(span.end, ']');
                words.insert(span.start, '[');
            }
            words
        }
        /// Miejsce tuż za tą literą pola.
        fn after(&self, at: usize) -> Point {
            let view = &self.s.view;
            let f = if self.s.cx.focused(view.note.id) { &view.note } else { &view.name };
            let (caret, origin) = (f.block(&self.s.cx).caret(f.unit(at)), f.seen.origin.get());
            pt(origin.x + caret.x + 0.5, origin.y + caret.y + 10.0)
        }
    }

    #[test]
    fn a_swapped_piece_leaves_the_caret_with_its_words() {
        let mut d = Desk::name();
        d.typed("ala ma kota");
        let swap = |d: &mut Desk, span: Range<usize>, words: &str| {
            let told = d.s.view.name.swap(span, words, &mut d.s.cx);
            (told, d.see())
        };
        assert_eq!(swap(&mut d, 4..6, "miała żółtego"), (Told::Changed, "ala miała żółtego kota|".into()), "kto pisze dalej, pisze dalej");
        d.key(key::HOME, NONE);
        assert_eq!(swap(&mut d, 0..3, "ola i ala").1, "|ola i ala miała żółtego kota");
        d.key(key::RIGHT, CTRL).key(key::RIGHT, NONE);
        assert_eq!(swap(&mut d, 0..9, "ewa").1, "ewa| miała żółtego kota", "kursor ze środka staje na końcu nowego");
        assert_eq!(swap(&mut d, 0..3, "ewa").0, Told::Nothing);
        assert_eq!(d.letter('Z', CTRL).letter('Z', CTRL).letter('Z', CTRL).see().replace('|', ""), "ala ma kota");
    }

    #[test]
    fn text_that_changes_under_a_held_button_ends_the_selecting() {
        let change: [fn(&mut Desk); 5] = [
            |d| { d.key(key::BACK, NONE); },
            |d| { d.typed("ż"); },
            |d| { d.letter('Z', CTRL); },
            |d| { d.s.view.name.swap(0..8, "", &mut d.s.cx); },
            |d| { d.s.view.name.take(Input::Compose { text: "に".into(), caret: 1 }, &mut d.s.cx); },
        ];
        for (i, change) in change.into_iter().enumerate() {
            let mut d = Desk::name();
            d.typed("ala ma kota");
            let (end, start) = (d.after(11), d.after(0));
            d.press(end);
            change(&mut d);
            let after = d.see();
            d.s.pointer(Pointer::Move(start), d.now);
            d.frame();
            assert_eq!(d.see(), after, "zmiana {i}");
            d.s.pointer(Pointer::Up(Button::Left, start), d.now);
            d.typed("ola").press(start);
            d.s.pointer(Pointer::Move(d.after(1)), d.now);
            assert!(d.see().starts_with('['), "następne zaznaczanie działa");
        }
    }

    #[test]
    fn typing_moving_and_erasing() {
        let mut d = Desk::name();
        assert_eq!(d.typed("ala ma kota").see(), "ala ma kota|");
        assert_eq!(d.key(key::LEFT, CTRL).see(), "ala ma |kota");
        assert_eq!(d.key(key::LEFT, SHIFT).key(key::LEFT, SHIFT).see(), "ala m[a ]kota");
        assert_eq!(d.key(key::LEFT, NONE).see(), "ala m|a kota", "strzałka bez Shift staje na brzegu zaznaczenia");
        assert_eq!(d.key(key::BACK, NONE).see(), "ala |a kota");
        assert_eq!(d.key(key::DELETE, NONE).key(key::DELETE, CTRL).see(), "ala |kota");
        assert_eq!(d.key(key::END, SHIFT).see(), "ala [kota]");
        assert_eq!(d.typed("x").see(), "ala x|");
        assert_eq!(d.key(key::HOME, NONE).key(key::RIGHT, CTRL).see(), "ala |x");
        assert_eq!(d.key(key::BACK, CTRL).see(), "|x");
        assert_eq!(d.letter('A', CTRL).see(), "[x]");
        assert_eq!(d.key(key::BACK, NONE).see(), "|");
        assert_eq!(d.s.view.told.last(), Some(&Told::Changed));
        d.key(key::BACK, NONE);
        assert_eq!(d.s.view.told.last(), Some(&Told::Nothing));
    }

    #[test]
    fn polish_letters_are_not_shortcuts() {
        let mut d = Desk::name();
        d.typed("ab");
        // AltGr przychodzi jako Ctrl z Altem: ą, ż, ź, ć.
        for letter in ['A', 'Z', 'X', 'C', 'V', 'Y'] {
            d.letter(letter, Mods { ctrl: true, alt: true, shift: false });
        }
        assert_eq!(d.typed("ą").see(), "abą|");
        assert_eq!(d.s.cx.clip.read(), None);
    }

    #[test]
    fn what_looks_like_one_letter_is_never_split() {
        let family = "👩‍👩‍👧";
        for (whole, parts) in [("🙂", 1), ("e\u{301}", 1), ("👍🏽", 1), (family, 1), ("🇵🇱🇩🇪", 2), ("ก็", 1), ("שָׁ", 1), ("❤️", 1), ("Å", 1)] {
            let words = format!("a{whole}b");
            let mut d = Desk::name();
            d.s.view.name.set(&words);
            d.key(key::HOME, NONE).key(key::RIGHT, NONE);
            (0..parts).for_each(|_| { d.key(key::RIGHT, NONE); });
            assert_eq!(d.see(), format!("a{whole}|b"));
            (0..parts).for_each(|_| { d.key(key::BACK, NONE); });
            assert_eq!(d.see(), "a|b", "{whole}");
        }
        // Akcent wpisany osobno skleja się z literą po obu stronach.
        let mut d = Desk::name();
        d.s.view.name.set("ab\u{301}");
        d.key(key::LEFT, NONE);
        assert_eq!(d.see(), "a|b\u{301}");
        d.typed("🙂");
        assert_eq!(d.s.view.name.text(), "a🙂b\u{301}");
        for at in 0..=d.s.view.name.text().len() {
            let at = settle(d.s.view.name.text(), at);
            assert!([0, 1, 5, 8].contains(&at), "{at}");
        }
    }

    #[test]
    fn a_limit_counts_like_the_browser_and_keeps_letters_whole() {
        let mut d = Desk::over(Field::new().most(5));
        assert_eq!(d.typed("abc🙂d").see(), "abc🙂|");
        d.key(key::BACK, NONE).typed("🙂");
        d.s.cx.clip.write("xy🙂zz");
        d.letter('A', CTRL).letter('V', CTRL);
        assert_eq!(d.see(), "xy🙂z|");
        d.key(key::BACK, NONE).letter('A', CTRL).typed("🙂");
        assert_eq!(d.see(), "🙂|", "zaznaczenie zwalnia miejsce");
        assert_eq!(Field::new().most(3).fit("ab🙂", 3), "ab");
    }

    #[test]
    fn copying_cutting_and_pasting() {
        let mut d = Desk::name();
        d.typed("raz dwa").key(key::LEFT, Mods { ctrl: true, ..SHIFT }).letter('C', CTRL);
        assert_eq!(d.s.cx.clip.read().as_deref(), Some("dwa"));
        d.key(key::HOME, NONE).key(key::INSERT, SHIFT);
        assert_eq!(d.see(), "dwa|raz dwa");
        d.key(key::LEFT, Mods { ctrl: true, ..SHIFT }).letter('X', CTRL);
        assert_eq!((d.see().as_str(), d.s.cx.clip.read().as_deref()), ("|raz dwa", Some("dwa")));
        d.letter('C', CTRL);
        assert_eq!(d.s.cx.clip.read().as_deref(), Some("dwa"), "bez zaznaczenia schowek zostaje");
        d.s.cx.clip.write("a\r\nb\u{7}\tc");
        assert_eq!(d.letter('A', CTRL).letter('V', CTRL).see(), "a b\tc|", "jeden wiersz zostaje jednym");
        let mut d = Desk::note();
        d.s.cx.clip.write("a\r\nb\rc");
        assert_eq!(d.letter('V', CTRL).see(), "a\nb\nc|");
    }

    #[test]
    fn taking_changes_back() {
        let mut d = Desk::name();
        d.typed("raz");
        d.now += 2000.0;
        d.typed(" dwa").key(key::BACK, NONE).key(key::BACK, NONE);
        assert_eq!(d.see(), "raz d|");
        assert_eq!(d.letter('Z', CTRL).see(), "raz dwa|", "kasowanie cofa się razem");
        assert_eq!(d.letter('Z', CTRL).see(), "raz|", "po przerwie zaczyna się nowa zmiana");
        assert_eq!(d.letter('Y', CTRL).see(), "raz dwa|");
        assert_eq!(d.letter('Z', CTRL).letter('Z', CTRL).letter('Z', CTRL).see(), "|");
        assert_eq!(d.letter('Z', Mods { ctrl: true, ..SHIFT }).see(), "raz|");
        assert_eq!(d.typed("x").letter('Y', CTRL).see(), "razx|", "nowa zmiana zabiera cofnięte");
        d.letter('A', CTRL).typed("y").letter('Z', CTRL);
        assert_eq!(d.see(), "[razx]");
        d.s.view.name.set("nowe");
        assert_eq!(d.letter('Z', CTRL).see(), "nowe|", "treści od programu nie cofa się");
    }

    #[test]
    fn a_name_is_chosen_without_its_ending() {
        let mut d = Desk::name();
        d.s.view.name.set("świt.jpg");
        d.s.view.name.choose(0.."świt".len());
        assert_eq!(d.see(), "[świt].jpg");
        assert_eq!(d.typed("ranek").see(), "ranek|.jpg");
        d.s.view.name.set("ś");
        d.s.view.name.choose(1..90);
        assert_eq!(d.see(), "[ś]", "nigdy w środku litery ani za końcem");
    }

    #[test]
    fn the_mouse_chooses_letters_words_and_lines() {
        let mut d = Desk::name();
        d.typed("ala ma, kota");
        d.now += 1000.0;
        let (p, far) = (d.after(5), d.after(9));
        d.click(p);
        assert_eq!(d.see(), "ala m|a, kota");
        d.click(p);
        assert_eq!(d.see(), "ala [ma], kota");
        d.press(p);
        assert_eq!(d.see(), "[ala ma, kota]", "trzecie kliknięcie bierze wszystko");
        d.s.pointer(Pointer::Up(Button::Left, p), d.now);
        d.now += 1000.0;
        // Przeciągnięcie po literach, a po podwójnym kliknięciu po słowach.
        d.press(p);
        d.s.pointer(Pointer::Move(far), d.now);
        assert_eq!(d.see(), "ala m[a, k]ota");
        d.s.pointer(Pointer::Up(Button::Left, far), d.now);
        d.now += 1000.0;
        d.click(far);
        d.press(far);
        d.s.pointer(Pointer::Move(p), d.now);
        assert_eq!(d.see(), "ala [ma, kota]");
        d.s.pointer(Pointer::Up(Button::Left, p), d.now);
        d.s.pointer(Pointer::Move(d.after(0)), d.now);
        assert_eq!(d.see(), "ala [ma, kota]", "puszczony przycisk już nie zaznacza");
        d.now += 1000.0;
        d.click(d.after(2));
        d.now += 1000.0;
        d.s.cx.mods = SHIFT;
        d.click(p);
        assert_eq!(d.see(), "al[a m]a, kota");
    }

    #[test]
    fn a_long_line_follows_the_caret() {
        let mut d = Desk::name();
        let words = "Zażółć gęślą jaźń, a potem jeszcze raz to samo";
        d.typed(words);
        let room = d.s.view.name.seen.area.get();
        assert_eq!((room.x, room.w), (10.0, 180.0));
        let caret = d.s.cx.caret.unwrap();
        assert!((caret.right() - room.right()).abs() < 1.5, "{caret:?}");
        d.key(key::HOME, NONE);
        assert_eq!((d.s.cx.caret.unwrap().x, d.s.view.name.seen.scroll.get().0), (10.0, 0.0));
        // Trzymany za brzegiem wskaźnik przewija sam, a na końcu staje.
        d.press(pt(20.0, 15.0));
        d.s.pointer(Pointer::Move(pt(230.0, 15.0)), d.now);
        let mut frames = 0;
        while let Some(due) = { d.s.frame(d.now); d.s.due() }.filter(|due| *due <= d.now + 60.0) {
            d.now = due.max(d.now + 1.0);
            frames += 1;
            assert!(frames < 100);
        }
        assert!(frames > 1 && d.s.view.name.at == words.len(), "{frames}");
        assert_eq!(d.s.due(), None);
        let scroll = |d: &Desk| d.s.view.name.seen.scroll.get().0;
        assert!(scroll(&d) > 50.0);
        d.s.cx.blur();
        d.frame();
        assert_eq!((scroll(&d), d.s.cx.caret), (0.0, None), "bez klawiatury widać początek");
        d.s.view.name.focus(&mut d.s.cx);
        d.frame();
        d.frame();
        assert!(scroll(&d) > 50.0);
    }

    #[test]
    fn a_field_next_to_a_button_grows_with_its_text() {
        struct Talk(Field);
        impl View for Talk {
            type Msg = Input;
            fn view(&mut self, cx: &mut Cx) -> Node<Input> {
                let style = Style { look: Type { line: 20.0, ..Type::default() }, ..Style::default() };
                let field = self.0.node(cx, &style, |input| input).flex().max_h(90.0);
                column([row([field, draw(40.0, 30.0, |_, _| Vec::new())]).id("talk").gap(10.0)])
            }
            fn update(&mut self, input: Input, cx: &mut Cx) {
                self.0.take(input, cx);
            }
        }
        let mut talk = Talk(Field::many_lines());
        talk.0.set("Kilka słów, które zajmą więcej niż jeden wiersz pola");
        let mut s = Stage::new(talk, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 200.0, h: 200.0 }, 1.0));
        s.frame(0.0);
        let (talk, field) = (s.cx.place("talk").unwrap(), s.cx.place(s.view.0.id()).unwrap());
        assert_eq!((field.w, field.h, talk.h), (150.0, 60.0, 60.0), "od pierwszej klatki");
        s.view.0.set("krótko");
        s.frame(1.0);
        assert_eq!(s.cx.place("talk").unwrap().h, 30.0);
    }

    #[test]
    fn many_lines_grow_scroll_and_let_the_view_send() {
        let mut d = Desk::note();
        let tall = |d: &Desk| d.s.cx.place(d.s.view.note.id).unwrap().h;
        assert_eq!(tall(&d), 30.0);
        d.typed("raz").key(key::ENTER, SHIFT).typed("drugi");
        assert_eq!((d.see().as_str(), tall(&d)), ("raz\ndrugi|", 50.0));
        d.key(key::ENTER, SHIFT);
        assert_eq!((tall(&d), d.s.cx.caret.unwrap().x), (70.0, 5.0), "pusty wiersz na końcu też ma miejsce");
        d.typed("a").key(key::ENTER, SHIFT).typed("b").key(key::ENTER, SHIFT).typed("koniec");
        assert_eq!(tall(&d), 70.0, "wyżej nie rośnie");
        let area = d.s.view.note.seen.area.get();
        assert_eq!(d.s.view.note.seen.scroll.get().1, 40.0);
        assert!(area.contains(d.s.cx.caret.unwrap().center()));
        d.s.pointer(Pointer::Wheel(1.0, area.center()), d.now);
        d.frame();
        assert_eq!((d.s.view.note.seen.scroll.get().1, d.s.cx.caret), (0.0, None), "kółko nie rusza kursora, tylko go chowa");
        d.key(key::UP, NONE);
        assert_eq!(d.see(), "raz\ndrugi\na\nb|\nkoniec");
        d.key(key::UP, NONE).key(key::UP, NONE).key(key::HOME, SHIFT);
        assert!(d.see().starts_with("raz\n[") && d.see().contains("]"), "{}", d.see());
        d.key(key::END, CTRL).key(key::HOME, CTRL).key(key::DOWN, NONE).key(key::END, NONE);
        assert_eq!(d.see(), "raz\ndrugi|\na\nb\nkoniec");
        d.key(key::UP, NONE).key(key::DOWN, NONE);
        assert_eq!(d.see(), "raz\ndrugi|\na\nb\nkoniec", "kolumna przeżywa krótszy wiersz");
        d.key(key::ENTER, NONE);
        assert_eq!(d.s.view.sent, ["raz\ndrugi\na\nb\nkoniec"]);
        assert_eq!((d.see().as_str(), tall(&d)), ("|", 30.0));
    }

    #[test]
    fn a_folded_line_has_its_own_ends() {
        let mut d = Desk::note();
        d.typed("Kilka słów, które zajmą więcej niż jeden wiersz pola");
        let block = d.s.view.note.block(&d.s.cx);
        assert!(block.lines > 1);
        d.key(key::HOME, CTRL).key(key::END, NONE);
        let end = d.s.view.note.at;
        assert!(end > 10 && end < d.s.view.note.text().len());
        assert_eq!(d.s.view.note.caret_at(&block, end).y, 0.0, "zostaje w swoim wierszu");
        assert_eq!(d.key(key::END, NONE).s.view.note.at, end);
        let area = d.s.view.note.seen.area.get();
        d.now += 1000.0;
        d.click(pt(area.right() - 1.0, area.y + 5.0));
        assert_eq!(d.s.view.note.at, end, "kliknięcie za końcem wiersza tak samo");
        d.key(key::DOWN, NONE).key(key::HOME, NONE);
        assert!(d.s.view.note.at > end && d.s.view.note.at <= end + 1);
    }

    #[test]
    fn a_password_shows_and_gives_nothing_away() {
        let mut d = Desk::over(Field::new().secret());
        d.typed("moje hasło");
        d.letter('A', CTRL).letter('C', CTRL).letter('X', CTRL);
        assert_eq!((d.see().as_str(), d.s.cx.clip.read()), ("[moje hasło]", None));
        assert_eq!(d.key(key::END, NONE).key(key::LEFT, CTRL).see(), "|moje hasło", "Ctrl nie zdradza granic słów");
        assert!(d.s.said().all(|said| !said.contains("has")));
        let item = d.s.items().into_iter().find(|item| item.name == "Nazwa").unwrap();
        assert_eq!((item.secret, item.value), (true, None));
        assert_eq!(d.s.view.name.shown().words, "••••••••••");
        d.now += 1000.0;
        d.click(d.after("moje hasł".len()));
        assert_eq!(d.see(), "moje hasł|o");
        assert!(d.s.hidden());
    }

    #[test]
    fn the_caret_blinks_and_the_thread_sleeps_in_between() {
        let mut d = Desk::name();
        let caret = |d: &Desk| d.s.root.kids.iter().map(|sheet| sheet.opacity).collect::<Vec<_>>();
        assert_eq!((caret(&d), d.s.due()), (vec![], None), "bez klawiatury okno śpi");
        d.s.focus(true, d.now);
        d.frame();
        let start = d.s.view.name.woke;
        assert_eq!((caret(&d), d.s.due()), (vec![1.0], Some(start + 530.0)));
        let painted = d.s.root.cmds.clone();
        for (beat, seen) in [(1.0, 0.001), (2.0, 1.0), (3.0, 0.001)] {
            d.s.frame(start + beat * 530.0);
            assert_eq!((caret(&d), d.s.due()), (vec![seen], Some(start + (beat + 1.0) * 530.0)));
            assert_eq!(d.s.root.cmds, painted, "miga sama warstwa kursora");
        }
        d.now = start + 1600.0;
        assert_eq!(caret(d.typed("a")), vec![1.0], "przy pisaniu świeci");
        d.key(key::LEFT, SHIFT);
        assert_eq!((caret(&d), d.s.due()), (vec![], None), "z zaznaczeniem nie ma kursora");
        d.key(key::END, NONE);
        d.s.cx.motion.still = true;
        d.frame();
        assert_eq!((caret(&d), d.s.due()), (vec![1.0], None), "bez animacji świeci ciągle");
        d.s.cx.motion.still = false;
        d.s.cx.blink = 0.0;
        d.frame();
        assert_eq!(d.s.due(), None);
        d.s.cx.blink = 530.0;
        d.s.focus(false, d.now);
        d.frame();
        assert_eq!((caret(&d), d.s.due()), (vec![], None));
    }

    #[test]
    fn composed_text_waits_until_it_is_accepted() {
        let mut d = Desk::name();
        d.typed("ab").key(key::LEFT, NONE);
        let before = d.s.cx.caret.unwrap();
        d.s.compose("にほ".into(), 2, d.now);
        d.frame();
        let shown = d.s.view.name.shown();
        assert_eq!((shown.words.as_str(), shown.runs[0].from, shown.runs[0].len, shown.runs[0].underline), ("aにほb", 1, 2, true));
        assert_eq!((d.s.view.name.text(), d.s.said().next()), ("ab", Some("aにほb")));
        assert!(d.s.cx.caret.unwrap().x > before.x + 20.0, "propozycje otwierają się przy układanym tekście");
        d.s.key(Key::Typed("日本".into()), d.now);
        d.s.compose(String::new(), 0, d.now);
        d.frame();
        assert_eq!(d.see(), "a日本|b");
        // Porzucone niczego nie zmienia, a układanie zastępuje zaznaczenie.
        d.key(key::LEFT, SHIFT);
        d.s.compose("x".into(), 1, d.now);
        d.s.compose(String::new(), 0, d.now);
        assert_eq!(d.see(), "a日|b");
        // Kliknięcie obok kończy układanie tak, jak stoi.
        d.s.compose("本".into(), 1, d.now);
        d.click(pt(100.0, 190.0));
        assert_eq!((d.s.view.name.text(), d.s.cx.settled), ("a日本b", true));
        assert_eq!(d.s.view.told.last(), Some(&Told::Blurred));
    }

    #[test]
    fn the_reader_writes_into_a_field() {
        use crate::stage::Deed;
        let mut d = Desk::new(Field::new().most(4), Field::many_lines());
        d.s.view.name.set("stare");
        d.frame();
        let key = d.s.items()[0].key;
        assert!(d.s.act(key, Deed::Write("nowe!".into()), d.now));
        d.frame();
        assert_eq!((d.s.view.name.text(), d.s.items()[0].value.as_deref()), ("nowe", Some("nowe")));
        d.s.view.name.undo(&mut d.s.cx);
        assert_eq!(d.s.view.name.text(), "star");
    }

    #[test]
    fn an_empty_field_says_what_it_is_for() {
        let mut d = Desk::name();
        assert_eq!(d.s.said().filter(|said| *said == "Napisz coś").count(), 2);
        d.typed("a");
        assert_eq!(d.s.said().filter(|said| *said == "Napisz coś").count(), 1);
        assert_eq!(d.s.cursor(), Cursor::Arrow);
        d.s.pointer(Pointer::Move(pt(50.0, 15.0)), d.now);
        assert_eq!(d.s.cursor(), Cursor::Text);
    }

    #[test]
    fn a_long_choice_is_seen_in_every_line() {
        let words = Words::new().unwrap();
        let block = words.block(&Text { words: "a\n".repeat(200), flow: Flow::Wrap, ..Text::default() }, Some(100.0));
        assert!(block.range(0, 400).len() >= 200);
    }
}
