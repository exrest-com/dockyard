//! Szczegóły zaznaczonego: panel z boku, podgląd za kolumnami, scena galerii i duży podgląd pod spacją.

use super::{
    art::{fit, is_seen, lively, pictured, shaded_fold, sign, Seen},
    code::{colored, Ink, Spot},
    data::*,
    list::{thumb, Roll, BAR},
    rows::{primary, round_button, shaded_doc, waiting},
    words::*,
    Mode, Msg, Window,
};
use crate::{keys, theme::Theme};
use canvas::{
    color::{black, rgb, Color},
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat, Point, Rect},
    gfx::Picture,
    node::{blank, column, row, stack, text, Cursor, Drag, Id, Node, Pack, Ring, Role, Side},
    stage::{Cx, Key},
    text::{Align, Face, Run, Text as Words, Type},
};
use std::{cell::RefCell, rc::Rc};
use words::{pick, say};

const DEEP: f32 = 20.0;
const MONO: Type = Type { size: 12.5, weight: 400, face: Face::Mono, tabular: false, italic: false, spacing: 0.0, line: DEEP, align: Align::Start };

/// Drugi wiersz: rodzaj i rozmiar.
fn about(entry: &Entry) -> String {
    let size = entry.size.filter(|_| !entry.folder).map(bytes);
    [Some(entry.kind.clone()).filter(|kind| !kind.is_empty()), size].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Duży podgląd pliku, na którym stoi klawiatura.
pub(super) struct Peek {
    turn: u32,
    entry: Rc<Entry>,
    /// Dokąd wraca klawiatura.
    from: Option<Id>,
    body: Body,
}

impl Peek {
    pub fn entry(&self) -> Rc<Entry> {
        self.entry.clone()
    }
}

enum Body {
    Wait,
    Image(Picture),
    Text(Box<Code>),
    Plain,
}

/// Tekst z numerami wierszy. Rysuje się tylko to, co widać.
struct Code {
    text: String,
    cut: bool,
    /// Początki wierszy.
    lines: Vec<usize>,
    spots: Vec<Spot>,
    /// Najdłuższy wiersz w pikselach.
    wide: f32,
    at: (f32, f32),
    grip: Option<f32>,
    /// Zaznaczenie w bajtach: skąd i dokąd.
    choice: Option<(usize, usize)>,
    room: RefCell<Rect>,
}

impl Code {
    fn new(Text { text, cut }: Text, name: &str, cx: &Cx) -> Self {
        let text = text.replace("\r\n", "\n");
        let text = text.strip_suffix('\n').map(str::to_owned).unwrap_or(text);
        let spots = colored(&text, name);
        let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
        let one = cx.width(&Words { words: "0".repeat(20), look: MONO, ..Words::default() }) / 20.0;
        let most = text.lines().map(|line| wide(line).0.chars().count()).max().unwrap_or(0);
        Code { cut, lines, spots, wide: most as f32 * one + 28.0, at: (0.0, 0.0), grip: None, choice: None, room: RefCell::default(), text }
    }
    fn line(&self, at: usize) -> (usize, &str) {
        let from = self.lines[at];
        let to = self.lines.get(at + 1).map_or(self.text.len(), |next| next - 1);
        (from, &self.text[from..to])
    }
    fn length(&self) -> f32 {
        self.lines.len() as f32 * DEEP + 22.0 + if self.cut { 60.0 } else { 0.0 }
    }
    fn numbers(&self) -> f32 {
        (24.0 + self.lines.len().to_string().len() as f32 * 7.4).max(46.0) + 1.0
    }
    fn far(&self) -> (f32, f32) {
        let room = self.room.borrow();
        ((self.wide - (room.w - self.numbers())).max(0.0), (self.length() - room.h).max(0.0))
    }
    fn scroll(&mut self, x: f32, y: f32) {
        let far = self.far();
        self.at = ((self.at.0 + x).clamp(0.0, far.0), (self.at.1 + y).clamp(0.0, far.1));
    }
    /// Miejsce w tekście pod wskaźnikiem.
    fn place(&self, p: Point, cx: &Cx) -> usize {
        let room = self.room.borrow();
        let at = (((p.y - room.y - 11.0 + self.at.1) / DEEP).floor().max(0.0) as usize).min(self.lines.len() - 1);
        let (from, line) = self.line(at);
        let (shown, map) = wide(line);
        let block = cx.words().block(&Words { words: shown.clone(), look: MONO, ..Words::default() }, None);
        let unit = block.index(Point { x: p.x - room.x - self.numbers() - 14.0 + self.at.0, y: DEEP / 2.0 });
        let mut units = 0;
        let char_at = shown.chars().take_while(|c| { units += c.len_utf16(); units <= unit }).count();
        from + map.get(char_at).copied().unwrap_or(line.len())
    }
}

/// Wiersz z tabulatorami zamienionymi na spacje do co czwartego miejsca i skąd wziął się każdy znak.
fn wide(line: &str) -> (String, Vec<usize>) {
    let (mut out, mut map, mut column) = (String::with_capacity(line.len()), Vec::with_capacity(line.len()), 0);
    for (at, c) in line.char_indices() {
        let many = if c == '\t' { 4 - column % 4 } else { 1 };
        out.extend(std::iter::repeat_n(if c == '\t' { ' ' } else { c }, many));
        map.extend(std::iter::repeat_n(at, many));
        column += many;
    }
    (out, map)
}

impl Window {
    /* ---- tabelka ---- */

    fn room_rows(free: Option<u64>, total: Option<u64>) -> Vec<(&'static str, String)> {
        [(pick("Wolne miejsce", "Free space"), free), (pick("Cały dysk", "Whole drive"), total)].into_iter().filter_map(|(name, size)| Some((name, bytes(size?)))).collect()
    }
    fn rows_of(&self, entry: &Entry, info: Option<&Info>, side: bool) -> Vec<(&'static str, String)> {
        let mut rows = if self.is_drives() { self.drive_of(&entry.path).map_or(Vec::new(), |drive| Self::room_rows(drive.free, drive.total)) } else { Vec::new() };
        let (created, changed) = (self.clock.when(info.and_then(|info| info.created), true), self.clock.when(entry.changed, true));
        let more = [
            (pick("Rozmiar", "Size"), entry.size.filter(|_| side && !entry.folder).map(bytes)),
            (pick("Zawartość", "Contents"), info.and_then(|info| info.items).map(|items| things(items as usize))),
            (pick("Wymiary", "Dimensions"), info.and_then(|info| info.dimensions).map(|(w, h)| format!("{w} × {h}"))),
            (pick("Długość", "Length"), info.and_then(|info| info.duration).filter(|long| *long > 0.0).map(length)),
            (if side { pick("Dodano", "Added") } else { pick("Utworzono", "Created") }, Some(created.clone())),
            (pick("Zmieniono", "Changed"), (changed != created).then_some(changed)),
            (if self.path == BIN { pick("Było w", "Was in") } else { pick("Miejsce", "Place") }, entry.place.clone()),
            (pick("Prowadzi do", "Points to"), info.and_then(|info| info.target.clone())),
        ];
        rows.extend(more.into_iter().filter_map(|(name, value)| Some((name, value.filter(|value| !value.is_empty())?))));
        rows
    }
    /// `lines`: każdy wiersz ma nad sobą kreskę, jak w podglądzie za kolumnami.
    fn width_of(words: &str, cx: &Cx) -> f32 {
        cx.width(&Words { words: words.to_owned(), look: Type { tabular: true, ..Type::default() }, ..Words::default() }).ceil()
    }
    fn table(rows: &[(&'static str, String)], w: f32, gap: f32, lines: bool, theme: &Theme, cx: &Cx) -> Node<Msg> {
        let names = rows.iter().map(|(name, _)| Self::width_of(name, cx)).fold(0.0, f32::max);
        let space = if lines { 14.0 } else { gap };
        column(rows.iter().map(|(name, value)| {
            let value_node = text(value.as_str()).lines(0).tabular().text_align(Align::End).w((w - names - space).max(20.0)).tip(value.as_str()).role(Role::Text, format!("{name}: {value}"));
            let line = row([text(*name).ink(theme.muted).w(names), value_node.margin(Edges::css(0.0, 0.0, 0.0, space))]).align(Side::Start);
            if lines { column([blank().h(1.0).fill(theme.line), line.pad(Edges::sides(7.0, 0.0))]) } else { line }
        })).gap(if lines { 0.0 } else if gap > 12.0 { 9.0 } else { 7.0 })
    }

    /* ---- obrazek ---- */

    /// Obrazek w podglądzie: `large` i `small` to rozmiary miniatury i ikony, a `round` rogi obrazka.
    #[allow(clippy::too_many_arguments)]
    fn big(&mut self, entry: &Entry, drive: Option<&Drive>, (large, small): (f32, f32), w: f32, h: f32, round: f32, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let seen = self.seen(entry, (large, small), drive, cx.scale);
        let inside = match seen {
            Seen::Fold(shape) => shaded_fold(theme, 104.0, shape, 0.0, (8.0, 14.0, 0.26)),
            Seen::Thumb { picture, sheet: true, .. } => {
                let k = (h * 0.92 / picture.h as f32).min(w / picture.w as f32);
                pictured(picture.clone(), picture.w as f32 * k, picture.h as f32 * k).round(6.0).shadow(0.0, 6.0, 18.0, black(0.3))
            }
            Seen::Thumb { picture, whole: true, .. } => {
                let k = (h / picture.h as f32).min(w / picture.w as f32);
                pictured(picture.clone(), picture.w as f32 * k, picture.h as f32 * k).round(round)
            }
            Seen::Thumb { picture, .. } => pictured(picture, w, h).round(round).cover(),
            Seen::Sign(picture) => {
                let (w, h) = fit(&picture, 96.0, 96.0, cx.scale);
                pictured(picture, w, h)
            }
            Seen::Doc => shaded_doc(66.0),
            Seen::Wait => blank().size(w, h).round(round.max(10.0)).fill(theme.raised).opacity(waiting(cx, Id::from("info").of(&entry.path))),
        };
        stack([inside]).size(w, h).clip()
    }
    fn pile(many: usize, w: f32, h: f32, theme: &Theme) -> Node<Msg> {
        let digits = many.to_string();
        let wide = (28.0 + 18.5 * digits.len() as f32).max(84.0);
        let pile = stack([blank().at(10.0, -6.0).size(wide - 4.0, 80.0).round(20.0).fill(theme.accent.fade(0.4)), blank().at(0.0, 0.0).size(wide, 84.0).round(22.0).fill(theme.accent), text(digits).font(32.0, 600).ink(theme.on_accent)]).size(wide, 84.0);
        stack([pile]).size(w, h).clip()
    }

    /* ---- panel z boku ---- */

    /// Szczegóły zaznaczonych, a gdy nic nie jest zaznaczone, samego folderu.
    pub(super) fn side_info(&mut self, r: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let entries = self.chosen();
        let (w, h) = (r.w - 24.0, if cx.size.h <= 620.0 { 120.0 } else { 156.0 });
        let sizes = (340.0, 72.0);
        let (picture, title, line, rows) = match &entries[..] {
            [] => {
                let place = self.here().cloned();
                let own = Entry { path: self.path.clone(), folder: true, ..Entry::default() };
                let picture = match self.path.as_str() {
                    BIN | RECENT => stack([sign(if self.path == BIN { "bin" } else { "recent" }, 72.0).stroke(1.1).ink(theme.accent)]).size(w, h),
                    _ => {
                        let drive = if self.path == COMPUTER { Some(Drive::default()) } else { self.drive_of(&self.path).cloned() };
                        self.big(&own, drive.as_ref(), sizes, w, h, 0.0, theme, cx)
                    }
                };
                let line = place.as_ref().map_or(String::new(), |_| things(self.entries().len()));
                (picture, self.title(), line, place.map_or(Vec::new(), |place| Self::room_rows(place.free, place.total)))
            }
            [one] => {
                let drive = if self.is_drives() { self.drive_of(&one.path).cloned() } else { None };
                let info = self.info_of(one);
                (self.big(one, drive.as_ref(), sizes, w, h, 0.0, theme, cx), one.name.clone(), one.kind.clone(), self.rows_of(one, info.as_deref(), true))
            }
            many => self.many(many, w, h, theme),
        };
        let table = Self::table(&rows, w - 4.0, 12.0, false, theme, cx).margin(Edges::sides(0.0, 2.0));
        let id = Id::from("info-rows");
        let mut node = column([
            picture.round(10.0).fill(theme.raised), text(title.as_str()).font(16.0, 600).line(20.8).lines(3).margin(Edges::css(13.0, 2.0, 2.0, 2.0)).tip(title.as_str()).role(Role::Heading, title.as_str()),
            text(line.as_str()).ink(theme.muted).min_h(17.55).margin(Edges::css(0.0, 2.0, 12.0, 2.0)).role(Role::Text, line.as_str()), column([self.info_reel.node(cx, id, table, Msg::InfoRoll)]).flex(),
        ]);
        if !entries.is_empty() && self.path != BIN && !self.is_drives() {
            let small = |cx: &mut Cx, id: &'static str, shape: &str, name: &'static str| {
                let near = cx.hovered(id);
                let near = cx.on(Id::from(id).of("near"), near, over(140.0, PLAIN));
                row([lively(cx, id.into(), shape, 18.0)]).pack(Pack::Center).id(id).size(38.0, 38.0).round(11.0).fill(theme.raised.mix(theme.text, 0.1 * near)).tip(name).role(Role::Button, name)
            };
            let open = primary(cx, "info-open".into(), pick("Otwórz", "Open"), 38.0, theme, 1.0).click(Msg::InfoOpen);
            node = node.kid(row([open.flex(), small(cx, "info-share", "share", pick("Udostępnij", "Share")).click(Msg::InfoShare), small(cx, "info-bin", "bin", pick("Do kosza", "Recycle Bin")).click(Msg::InfoTrash)]).gap(7.0).pad(Edges::css(10.0, 0.0, 0.0, 0.0)));
        }
        node.at(r.x, r.y).size(r.w, r.h).pad(Edges::all(12.0)).round(theme.radius).fill(theme.raised).shine(theme.shine)
    }

    #[allow(clippy::type_complexity)]
    fn many(&self, many: &[Rc<Entry>], w: f32, h: f32, theme: &Theme) -> (Node<Msg>, String, String, Vec<(&'static str, String)>) {
        let folders = many.iter().filter(|entry| entry.folder).count();
        let size: u64 = many.iter().filter(|entry| !entry.folder).filter_map(|entry| entry.size).sum();
        let rows = if folders > 0 && folders < many.len() { vec![(pick("Foldery", "Folders"), folders.to_string()), (pick("Pliki", "Files"), (many.len() - folders).to_string())] } else { Vec::new() };
        (Self::pile(many.len(), w, h, theme), things(many.len()), bytes(size), rows)
    }

    /// Co widać obok: zaznaczony plik, a w galerii cokolwiek, na czym stoi klawiatura.
    pub(super) fn subject(&self, kind: Mode) -> List {
        let entries = self.chosen();
        if kind == Mode::Gallery && entries.is_empty() {
            return Rc::new(self.entries().iter().take(1).cloned().collect());
        }
        if kind != Mode::Gallery && entries.len() == 1 && entries[0].folder { List::default() } else { entries }
    }

    /// Podgląd za kolumnami albo nad galerią.
    pub(super) fn see(&mut self, kind: Mode, r: Rect, theme: &Theme, cx: &mut Cx) -> Option<Node<Msg>> {
        let entries = self.subject(kind);
        let stage = kind == Mode::Gallery;
        let small = cx.size.w < 900.0;
        let pad = if stage { Edges::css(22.0, 24.0, 14.0, 24.0) } else if small { Edges::sides(14.0, 16.0) } else { Edges::sides(18.0, 20.0) };
        let w = (r.w - pad.across()).max(10.0);
        if entries.is_empty() {
            return None;
        }
        let tools = !stage && self.path != BIN && !self.is_drives();
        let tall = r.h - pad.down();
        let h = if stage { (tall - 14.0 - 20.8 - 17.55).max(10.0) } else {
            let rest = tall - 18.0 - 20.8 - 2.0 - 17.55 - 14.0 - if tools { 66.0 } else { 0.0 };
            rest.clamp(90.0, if cx.size.h <= 620.0 { 140.0 } else { 246.0 })
        };
        let sizes = (if stage { 900.0 } else { 640.0 }, 96.0);
        let (picture, title, line, rows) = match &entries[..] {
            [one] => {
                let drive = if self.is_drives() { self.drive_of(&one.path).cloned() } else { None };
                let info = if stage { None } else { self.info_of(one) };
                let picture = if stage { self.on_stage(one, drive.as_ref(), sizes, w, h, theme, cx) } else { self.big(one, drive.as_ref(), sizes, w, h, 12.0, theme, cx) };
                (picture, one.name.clone(), about(one), self.rows_of(one, info.as_deref(), false))
            }
            many => self.many(many, w, h, theme),
        };
        let align = if stage { Align::Center } else { Align::Start };
        let mut node = column([
            picture, text(title.as_str()).font(16.0, 600).line(20.8).text_align(align).margin(Edges::css(if stage { 14.0 } else { 18.0 }, 0.0, if stage { 0.0 } else { 2.0 }, 0.0)).tip(title.as_str()).role(Role::Heading, title.as_str()),
            text(line.as_str()).ink(theme.muted).text_align(align).min_h(17.55).role(Role::Text, line.as_str()),
        ]);
        if !stage {
            let table = Self::table(&rows, w, 14.0, true, theme, cx);
            node = node.kid(column([self.info_reel.node(cx, "info-rows".into(), table, Msg::InfoRoll)]).flex().margin(Edges::css(14.0, 0.0, 0.0, 0.0)));
        }
        if tools {
            let mut tool = |id: &'static str, shape: &str, name: &'static str, act: Msg| {
                let near = cx.hovered(id);
                let near = cx.on(Id::from(id).of("near"), near, over(140.0, PLAIN));
                let node = column([lively(cx, id.into(), shape, 20.0), text(name).font(11.5, 400)]).align(Side::Center).gap(4.0).pad(Edges::sides(6.0, if small { 2.0 } else { 8.0 })).id(id).round(10.0).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).tip(name).role(Role::Button, name).click(act);
                if small { node.grow(1.0) } else { node.min_w(72.0) }
            };
            node = node.kid(row([tool("info-share", "share", pick("Udostępnij", "Share"), Msg::InfoShare), tool("info-copy", "copy", pick("Kopiuj", "Copy"), Msg::InfoCopy), tool("info-bin", "bin", pick("Do kosza", "Recycle Bin"), Msg::InfoTrash)])
                .pack(Pack::Center).gap(if small { 0.0 } else { 12.0 }).pad(Edges::css(10.0, 0.0, 0.0, 0.0)));
        }
        Some(node.at(r.x, r.y).size(r.w, r.h).pad(pad))
    }
    #[allow(clippy::too_many_arguments)]
    fn on_stage(&mut self, entry: &Entry, drive: Option<&Drive>, sizes: (f32, f32), w: f32, h: f32, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        match self.seen(entry, sizes, drive, cx.scale) {
            Seen::Thumb { picture, .. } => {
                let (pw, ph) = fit(&picture, w, h, cx.scale);
                stack([pictured(picture, pw, ph).round(12.0).shadow(0.0, 10.0, 26.0, black(0.34))]).size(w, h)
            }
            _ => self.big(entry, drive, sizes, w, h, 12.0, theme, cx),
        }
    }

    /* ---- podgląd pod spacją ---- */

    pub(super) fn is_peeking(&self) -> bool {
        self.peek.is_some()
    }
    pub(super) fn close_peek(&mut self, cx: &mut Cx) {
        if let Some(peek) = self.peek.take() {
            match peek.from {
                Some(from) => cx.focus(from),
                None => cx.blur(),
            }
        }
    }
    /// Podgląd zawsze dotyczy zaznaczonego, więc bez wyboru zaczyna od pierwszego pliku.
    pub(super) fn toggle_peek(&mut self, cx: &mut Cx) {
        if self.is_peeking() {
            return self.close_peek(cx);
        }
        if self.choice.cursor.is_none() && self.choice.set.is_empty() {
            if let Some(first) = self.entries().first() {
                self.choose(vec![first.path.clone()], cx);
            }
        }
        self.show_peek(cx);
    }
    /// Pokazuje plik, na którym stoi klawiatura. Woła się też po strzałce, gdy podgląd jest otwarty.
    pub(super) fn show_peek(&mut self, cx: &mut Cx) {
        let entries = self.entries();
        let entry = entries.iter().find(|entry| Some(&entry.path) == self.choice.cursor.as_ref()).or_else(|| entries.iter().find(|entry| self.choice.set.contains(&entry.path))).cloned();
        let Some(entry) = entry else { return self.close_peek(cx) };
        let turn = self.number();
        let from = match &self.peek {
            Some(peek) => peek.from,
            None => cx.focus_id(),
        };
        let body = if entry.folder { Body::Plain } else { Body::Wait };
        if !entry.folder {
            if is_seen(&ending(&entry)) { self.ask_image(turn, &entry.path) } else { self.act(Act::Text { turn, path: entry.path.clone() }) }
        }
        self.peek = Some(Peek { turn, entry, from, body });
        cx.focus("peek-card");
    }
    fn ask_image(&self, turn: u32, path: &str) {
        self.act(Act::Image { key: format!("p{turn}"), path: path.into(), size: 1600, kind: Image::Thumb });
    }
    /// Odpowiedź na `Act::Text`; nic, gdy to nie jest tekst.
    pub fn text(&mut self, turn: u32, answer: Option<Text>, cx: &mut Cx) {
        let Some(peek) = self.peek.as_mut().filter(|peek| peek.turn == turn) else { return };
        match answer {
            Some(answer) => peek.body = Body::Text(Box::new(Code::new(answer, &peek.entry.name, cx))),
            None => {
                let path = peek.entry.path.clone();
                self.ask_image(turn, &path);
            }
        }
        cx.redraw();
    }
    /// Czy to obrazek do dużego podglądu; spóźniony przepada.
    pub(super) fn peeked(&mut self, key: &str, picture: &Option<Picture>) -> bool {
        let Some(turn) = key.strip_prefix('p') else { return false };
        if let Some(peek) = self.peek.as_mut().filter(|peek| peek.turn.to_string() == turn) {
            peek.body = picture.clone().map_or(Body::Plain, Body::Image);
        }
        true
    }

    fn code(&mut self) -> Option<&mut Code> {
        match self.peek.as_mut().map(|peek| &mut peek.body) {
            Some(Body::Text(code)) => Some(code),
            _ => None,
        }
    }
    /// Klawisze, które działają w podglądzie; reszta przechodzi dalej do jego przycisków.
    pub(super) fn peek_key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        let on_button = cx.focused("peek-close") || cx.focused("peek-open");
        let columns = matches!(self.mode(), Mode::List | Mode::Columns);
        let Key::Down(code, mods) = key else { return true };
        let way = match *code {
            keys::ESCAPE => {
                self.close_peek(cx);
                return true;
            }
            keys::SPACE if !on_button => {
                self.close_peek(cx);
                return true;
            }
            keys::LEFT if columns => super::list::Way::Up,
            keys::RIGHT if columns => super::list::Way::Down,
            keys::LEFT => super::list::Way::Left,
            keys::RIGHT => super::list::Way::Right,
            keys::UP => super::list::Way::Up,
            keys::DOWN => super::list::Way::Down,
            _ => {
                let page = cx.size.h * 0.7;
                let clip = cx.clip.clone();
                let Some(text) = self.code() else { return mods.ctrl };
                match *code {
                    0x43 if mods.ctrl => {
                        if let Some((from, to)) = text.choice.filter(|(from, to)| from != to) {
                            clip.write(&text.text[from.min(to)..from.max(to)].replace('\n', "\r\n"));
                        }
                    }
                    0x41 if mods.ctrl => text.choice = Some((0, text.text.len())),
                    keys::PAGE_DOWN => text.scroll(0.0, page),
                    keys::PAGE_UP => text.scroll(0.0, -page),
                    keys::HOME => text.at = (0.0, 0.0),
                    keys::END => text.scroll(0.0, f32::MAX),
                    _ => return mods.ctrl,
                }
                cx.redraw();
                return true;
            }
        };
        self.press(way, Default::default(), cx);
        true
    }
    pub(super) fn code_roll(&mut self, roll: Roll, cx: &mut Cx) {
        let across = cx.mods.shift;
        let Some(code) = self.code() else { return };
        match roll {
            Roll::Turn(by) if across => code.scroll(-by * 100.0, 0.0),
            Roll::Turn(by) => code.scroll(0.0, -by * 100.0),
            Roll::Bar(Drag::Down { .. }) => code.grip = Some(code.at.1),
            Roll::Bar(Drag::Move { dy, .. }) => {
                let seen = code.room.borrow().h;
                if let Some(from) = code.grip {
                    let to = from + dy * code.far().1 / (seen - thumb(seen, code.length())).max(1.0);
                    code.scroll(0.0, to - code.at.1);
                }
            }
            Roll::Bar(_) => code.grip = None,
        }
    }
    pub(super) fn code_drag(&mut self, drag: Drag, cx: &mut Cx) {
        let at = cx.pointer.unwrap_or_default();
        let Some(code) = self.code() else { return };
        match drag {
            Drag::Down { .. } => {
                let place = code.place(at, cx);
                code.choice = Some((place, place));
            }
            Drag::Move { .. } => {
                let room = *code.room.borrow();
                code.scroll(0.0, if at.y < room.y { -DEEP } else if at.y > room.bottom() { DEEP } else { 0.0 });
                let place = code.place(at, cx);
                code.choice = code.choice.map(|(from, _)| (from, place));
            }
            _ => {}
        }
    }

    pub(super) fn peek_node(&mut self, theme: &Theme, cx: &mut Cx) -> Option<Node<Msg>> {
        let peek = self.peek.as_ref()?;
        let entry = peek.entry.clone();
        let come = cx.enter("peek-come", 0.0, 1.0, over(160.0, PLAIN));
        let grow = 0.96 + 0.04 * cx.enter(("peek", entry.path.as_str()), 0.0, 1.0, over(240.0, EASE));
        let (w, h) = ((cx.size.w - 80.0).min(1080.0), cx.size.h - 68.0);
        let (left, top) = ((cx.size.w - w) / 2.0, 34.0);
        let info = self.info_of(&entry);
        let mut line = vec![about(&entry)];
        if let Some(info) = info.as_ref().filter(|_| !entry.folder) {
            line.extend(info.dimensions.map(|(w, h)| format!("{w} × {h}")));
            line.extend(info.duration.filter(|long| *long > 0.0).map(length));
        }
        let line = line.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let round = if self.mac { 16.0 } else { 10.0 };
        let close = round_button(cx, "peek-close", "close", 32.0, round, true, theme, pick("Zamknij podgląd", "Close preview")).tip(pick("Zamknij podgląd", "Close preview")).click(Msg::PeekClose);
        let words = column([text(entry.name.as_str()).font(13.0, 600).role(Role::Heading, entry.name.as_str()), text(line.as_str()).font(12.0, 400).ink(theme.muted).role(Role::Text, line.as_str())]).flex();
        let mut head = row([close, words]).gap(10.0).h(54.0).pad(Edges::css(0.0, 12.0, 0.0, 10.0));
        if self.path != BIN {
            head = head.kid(primary(cx, "peek-open".into(), pick("Otwórz", "Open"), 32.0, theme, 1.0).click(Msg::PeekOpen));
        }
        let (bw, bh) = (w - 24.0, h - 54.0 - 12.0);
        let area = Rect { x: left + 12.0, y: top + 54.0, w: bw, h: bh };
        let body = match &self.peek.as_ref()?.body {
            Body::Wait => blank().size(bw, bh),
            Body::Image(picture) => {
                let (pw, ph) = fit(picture, bw, bh, cx.scale);
                stack([pictured(picture.clone(), pw, ph).round(10.0)]).size(bw, bh)
            }
            Body::Text(code) if code.text.is_empty() => column([text(pick("Ten plik jest pusty.", "This file is empty.")).ink(theme.muted).pad(Edges::sides(12.0, 4.0))]).size(bw, bh),
            Body::Text(code) => code_node(code, area, theme, cx),
            Body::Plain => {
                let drive = if self.is_drives() { self.drive_of(&entry.path).cloned() } else { None };
                let picture = self.big(&entry, drive.as_ref(), (256.0, 96.0), 220.0, 220.0, 12.0, theme, cx);
                let rows = self.rows_of(&entry, info.as_deref(), true);
                let room = (bw - 220.0 - 40.0 - 56.0).clamp(120.0, 340.0);
                let (names, values) = rows.iter().fold((0.0_f32, 0.0_f32), |(a, b), (name, value)| (a.max(Self::width_of(name, cx)), b.max(Self::width_of(value, cx))));
                let natural = names + 18.0 + values + 2.0;
                let table = Self::table(&rows, natural.min(room), 18.0, false, theme, cx).w(natural.min(room));
                row([picture, row([table]).pack(Pack::Center).w(room)]).gap(40.0).pack(Pack::Center).size(bw, bh).pad(Edges::css(0.0, 0.0, 28.0, 0.0))
            }
        };
        let card = column([head, row([body]).pad(Edges::css(0.0, 12.0, 12.0, 12.0))]).id("peek-card").at(left, top).size(w, h).clip().round(theme.large).glass(theme.tint, theme.solid).shine(theme.shine).shadow(0.0, 12.0, 34.0, black(0.34)).solid()
            .ring(Ring::Off).role(Role::Text, say!("Podgląd: {}", "Preview: {}", entry.name)).layer().mat(Mat::scale(grow, grow));
        Some(stack([card]).id("peek").over().fill(black(0.38)).click(Msg::PeekClose).layer().opacity(come.max(0.01)))
    }
}

fn code_node(code: &Code, area: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
    *code.room.borrow_mut() = area;
    let (left, all) = (code.numbers(), code.lines.len());
    let first = ((code.at.1 - 11.0) / DEEP).max(0.0) as usize;
    let last = (((code.at.1 + area.h - 11.0) / DEEP).ceil().max(0.0) as usize).min(all);
    let choice = code.choice.map(|(a, b)| (a.min(b), a.max(b)));
    let key: Color = if theme.light { rgb(0x7a3fd1) } else { rgb(0xc79bff) };
    let (mut numbers, mut lines) = (Vec::new(), Vec::new());
    for at in first..last {
        let y = 11.0 + at as f32 * DEEP - code.at.1;
        numbers.push(text((at + 1).to_string()).typed(Type { align: Align::End, ..MONO }).ink(theme.muted).opacity(0.7).at(0.0, y).w(left - 13.0));
        let (from, line) = code.line(at);
        let (shown, map) = wide(line);
        // Miejsca w Windows liczą się w znakach UTF-16.
        let unit = |byte: usize| shown.chars().zip(&map).take_while(|(_, at)| **at < byte).map(|(c, _)| c.len_utf16() as u32).sum::<u32>();
        let to = from + line.len();
        let start = code.spots.partition_point(|spot| spot.1 <= from);
        let mut runs: Vec<Run> = code.spots[start..].iter().take_while(|spot| spot.0 < to).map(|(a, b, ink)| {
            let (a, b) = (unit(a.max(&from) - from), unit(b.min(&to) - from));
            let color = match ink {
                Ink::Note => theme.muted,
                Ink::Text => theme.good,
                Ink::Number => theme.sun,
                Ink::Key => key,
            };
            Run { from: a, len: b - a, color: Some(color), italic: *ink == Ink::Note, ..Run::default() }
        }).collect();
        if let Some((a, b)) = choice.filter(|(a, b)| a < b && *a <= to && *b > from) {
            let (a, b) = (unit(a.max(from) - from), unit(b.min(to) - from));
            runs.push(Run { from: a, len: b - a, back: Some(theme.accent.fade(0.4)), ..Run::default() });
        }
        lines.push(text(shown).typed(MONO).runs(runs).at(14.0 - code.at.0, y).w(code.wide));
    }
    let high = (all as f32 * DEEP + 22.0).min(area.h);
    let mut node = stack([
        blank().at(0.0, -code.at.1.min(0.0)).size(area.w, high).round(12.0).fill(theme.shade),
        stack(numbers).at(0.0, 0.0).size(left - 1.0, area.h).clip(), blank().at(left - 1.0, 0.0).size(1.0, high).fill(theme.line),
        stack(lines).id("code").at(left, 0.0).size(area.w - left, area.h).clip().cursor(Cursor::Text).drag(Msg::CodeDrag),
    ]).size(area.w, area.h).clip().id("code-all").wheel(|by| Msg::Code(Roll::Turn(by))).drag(|_| Msg::Nothing);
    if code.cut {
        let y = all as f32 * DEEP + 22.0 + 12.0 - code.at.1;
        if y < area.h {
            node = node.kid(text(pick("To tylko początek. Resztę pokaże program, w którym otwiera się ten plik.", "This is only the start. The program that opens this file will show the rest.")).ink(theme.muted).at(4.0, y));
        }
    }
    let far = code.far().1;
    if far > 0.5 {
        let long = thumb(area.h, code.length());
        let hot = cx.hovered("code-bar") || cx.held("code-bar");
        let line = blank().size(4.0, long - 6.0).round(2.0).fill(if hot { theme.muted } else { theme.edge }).at(3.0, 3.0);
        node = node.kid(blank().size(BAR, long).kid(line).id("code-bar").drag(|drag| Msg::Code(Roll::Bar(drag))).at(area.w - BAR, (area.h - long) * code.at.1 / far));
    }
    node
}
