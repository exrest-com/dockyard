//! Kod, różnice i logi: numerowane wiersze z lekkim kolorowaniem. Długi tekst jest pocięty na kawałki, a układa się i maluje
//! tylko to, co widać.

use super::{
    data::{File, Look},
    kit::Kit,
    pages::Inner,
    Msg,
};
use crate::theme::{self, Theme};
use canvas::{
    color::{rgb, Color},
    curve::{over, EASE, OUT},
    geom::{pt, rect, Edges, Mat, Rect, Size},
    gfx::{Cmd, Gfx, Shape},
    layout::measure,
    node::{blank, column, icon, own, row, stack, text, Drag, Id, Node, Own, Place as At, Ring, Role},
    stage::Cx,
    text::{Align, Face, Flow, Run, Text, Type, Words},
};
use std::{ops::Range, rc::Rc};
use words::pick;

/// Więcej niż tyle wierszy różnicy naraz to za dużo do czytania; reszta czeka na kliknięcie.
const OPEN: f32 = 700.0;
/// Tyle znaków zajmuje tyle samo miejsca co jeden wiersz.
const ROW: f32 = 200.0;
/// Dłuższe pliki zostają bez kolorów.
const COLORED: usize = 200_000;
/// Tyle wierszy ma jeden kawałek.
const PIECE: usize = 64;

const CODE: &str = " abstract as async await bool boolean break case catch char class const continue crate debugger def default defer delete do double dyn elif else enum except export extends extern false final finally float fn for from func function global go goto if impl implements import in instanceof int interface is lambda let long loop match mod module mut namespace new nil None not null of or and package pass private protected pub public raise readonly ref return select self Self short signed static str string struct super switch this throw throws trait true True False try type typeof undefined union unsafe unsigned use using var virtual void volatile where while with yield ";
const SQL: &str = " select from where insert into update delete set values create table alter drop index primary key foreign references not null default and or on join left right inner outer group by order having limit offset as distinct union all case when then else end begin commit rollback if exists returning constraint unique check view trigger function grant ";
const HASH: &str = " py rb sh bash zsh ps1 psm1 yml yaml toml ini cfg conf env dockerfile makefile gitignore editorconfig properties r pl tf ";
const MARKED: &str = " html htm xml svg vue svelte xaml csproj ";
const PLAIN: &str = " txt md markdown csv tsv log lock license ";

/// Nasze listy słów mają odstępy po obu stronach każdego.
fn listed(list: &str, word: &str) -> bool {
    list.match_indices(word).any(|(at, _)| list.as_bytes()[at - 1] == b' ' && list.as_bytes()[at + word.len()] == b' ')
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Note,
    Text,
    Number,
    Key,
    /// Nazwa funkcji; tylko w kolorach, które podał GitHub.
    Name,
}

impl Tone {
    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Tone::Note => theme.muted,
            Tone::Text => theme.good,
            Tone::Number => theme.sun,
            Tone::Key => rgb(if theme.light { 0x7a3fd1 } else { 0xc79bff }),
            Tone::Name => theme.accent,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tongue {
    Marked,
    Sql,
    Hash,
    /// W Ruście pojedynczy cudzysłów zaczyna też nazwy takie jak 'static, więc liczy się tylko jeden znak.
    Slash { rust: bool },
}

/// Jak kolorować plik o tej nazwie; `None` zostawia zwykły tekst.
fn tongue(path: &str) -> Option<Tongue> {
    let file = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let end = file.rsplit('.').next().unwrap_or(&file);
    if end.is_empty() || end.contains(' ') {
        return Some(Tongue::Slash { rust: false });
    }
    match end {
        _ if listed(PLAIN, end) => None,
        _ if listed(MARKED, end) => Some(Tongue::Marked),
        "sql" => Some(Tongue::Sql),
        _ if listed(HASH, end) => Some(Tongue::Hash),
        _ => Some(Tongue::Slash { rust: end == "rs" }),
    }
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Napis do cudzysłowu, najdalej do końca wiersza. To cudze pliki: napis bez końca nie może kazać szukać go od nowa od każdego cudzysłowu.
fn quoted(b: &[u8], at: usize, end: u8, long: bool, most: usize) -> (usize, bool) {
    let mut to = at + 1;
    let mut count = 0;
    while to < b.len() && b[to] != end && (long || b[to] != b'\n') && count < most {
        to += if b[to] == b'\\' {
            if to + 1 >= b.len() || !long && b[to + 1] == b'\n' {
                break;
            }
            2
        } else {
            1
        };
        // Znaki spoza ASCII mają kilka bajtów, a liczą się za jeden.
        while to < b.len() && b[to] & 0xc0 == 0x80 {
            to += 1;
        }
        count += 1;
    }
    let to = to.min(b.len());
    if to < b.len() && b[to] == end { (to + 1, true) } else { (to, false) }
}

/// Jedyny znak w pojedynczym cudzysłowie, na przykład '\u{1f}'.
fn letter(words: &str, at: usize) -> Option<usize> {
    let mut rest = words[at + 1..].char_indices().map(|(i, c)| (at + 1 + i, c));
    let (_, first) = rest.next()?;
    if matches!(first, '\'' | '\n') {
        return None;
    }
    if first != '\\' {
        return rest.next().filter(|(_, c)| *c == '\'').map(|(i, _)| i + 1);
    }
    rest.next().filter(|(_, c)| *c != '\n')?;
    rest.take(9).take_while(|(_, c)| *c != '\n').find(|(_, c)| *c == '\'').map(|(i, _)| i + 1)
}

/// Kolorowe kawałki tekstu, w bajtach.
fn colored(words: &str, tongue: Tongue) -> Vec<(Range<usize>, Tone)> {
    let b = words.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    let line = |at: usize| b[at..].iter().position(|b| *b == b'\n').map_or(b.len(), |to| at + to);
    let until = |at: usize, end: &str| words.get(at..).and_then(|rest| rest.find(end)).map_or(b.len(), |to| at + to + end.len());
    while at < b.len() {
        let rest = &b[at..];
        let long = tongue != Tongue::Hash;
        let hit = match tongue {
            Tongue::Marked => match b[at] {
                b'<' if rest.starts_with(b"<!--") => Some((until(at + 4, "-->"), Tone::Note)),
                b'"' => b[at + 1..].iter().position(|b| matches!(b, b'"' | b'\n')).map(|to| at + 1 + to).filter(|to| b[*to] == b'"').map(|to| (to + 1, Tone::Text)),
                b'<' => {
                    let from = at + 1 + usize::from(rest.get(1) == Some(&b'/'));
                    let to = b[from.min(b.len())..].iter().position(|b| !is_word(*b) && !matches!(b, b':' | b'-')).map_or(b.len(), |to| from + to);
                    (to > from).then_some((to, Tone::Key))
                }
                b'/' if rest.get(1) == Some(&b'>') => Some((at + 2, Tone::Key)),
                b'>' => Some((at + 1, Tone::Key)),
                _ => None,
            },
            Tongue::Sql if rest.starts_with(b"--") => Some((line(at), Tone::Note)),
            Tongue::Sql if b[at] == b'\'' => {
                // Dwa cudzysłowy obok siebie to jeden w środku napisu.
                let (mut to, mut last) = (at + 1, None);
                loop {
                    match b[to..].iter().position(|b| *b == b'\'').map(|step| to + step) {
                        Some(end) if b.get(end + 1) == Some(&b'\'') => (last, to) = (Some(end + 1), end + 2),
                        Some(end) => break Some((end + 1, Tone::Text)),
                        None => break last.map(|end| (end, Tone::Text)),
                    }
                }
            }
            Tongue::Hash if b[at] == b'#' => Some((line(at), Tone::Note)),
            Tongue::Slash { .. } if rest.starts_with(b"//") => Some((line(at), Tone::Note)),
            Tongue::Sql | Tongue::Slash { .. } if rest.starts_with(b"/*") => Some((until(at + 2, "*/"), Tone::Note)),
            Tongue::Hash | Tongue::Slash { .. } if b[at] == b'"' => Some((quoted(b, at, b'"', false, usize::MAX).0, Tone::Text)),
            Tongue::Slash { rust: true } if b[at] == b'\'' => letter(words, at).map(|to| (to, Tone::Text)),
            Tongue::Hash | Tongue::Slash { .. } if b[at] == b'\'' => Some(quoted(b, at, b'\'', false, 400)).filter(|found| found.1).map(|found| (found.0, Tone::Text)),
            Tongue::Slash { .. } if long && b[at] == b'`' => Some((quoted(b, at, b'`', true, usize::MAX).0, Tone::Text)),
            _ if b[at].is_ascii_digit() && (at == 0 || !is_word(b[at - 1])) => Some((b[at..].iter().position(|b| !is_word(*b) && *b != b'.').map_or(b.len(), |to| at + to), Tone::Number)),
            _ if b[at].is_ascii_alphabetic() || b[at] == b'_' => {
                let to = b[at..].iter().position(|b| !is_word(*b)).map_or(b.len(), |to| at + to);
                let word = &words[at..to];
                let known = if tongue == Tongue::Sql { listed(SQL, &word.to_lowercase()) } else { listed(CODE, word) };
                if !known {
                    at = to;
                    continue;
                }
                Some((to, Tone::Key))
            }
            _ => None,
        };
        match hit {
            Some((to, tone)) => {
                found.push((at..to, tone));
                at = to;
            }
            None => at += 1,
        }
    }
    found
}

/// Tabulator sięga do następnej czwórki.
fn spaced(line: &str) -> String {
    if !line.contains('\t') {
        return line.trim_end_matches('\r').to_owned();
    }
    let mut made = String::new();
    let mut at = 0;
    for letter in line.trim_end_matches('\r').chars() {
        if letter == '\t' {
            let step = 4 - at % 4;
            made.extend(std::iter::repeat_n(' ', step));
            at += step;
        } else {
            made.push(letter);
            at += 1;
        }
    }
    made
}

/// Wiersz różnicy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Same,
    Add,
    Del,
    /// Miejsce w pliku; nie ma numerów.
    Part,
}

/// Kawałek tekstu: tyle wierszy, ile układa się i maluje razem.
#[derive(Default)]
struct Piece {
    words: String,
    tones: Vec<(u32, u32, Tone)>,
    count: usize,
    /// Numery przed zmianą i po niej, a w zwykłym pliku tylko drugie.
    old: String,
    now: String,
    signs: String,
    rows: Vec<Row>,
    /// Wiersze logu z błędem, w znakach.
    bad: Vec<(u32, u32)>,
    warn: Vec<(u32, u32)>,
    head: Vec<(u32, u32)>,
}

/// Cały tekst przygotowany raz, dopóki się nie zmieni.
pub struct Sheet {
    pieces: Vec<Rc<Piece>>,
    /// Najdłuższy wiersz.
    wide: f32,
    count: usize,
    /// Wysokość kawałków logu przy tej szerokości.
    high: std::cell::RefCell<(f32, Vec<f32>)>,
}

fn units(words: &str) -> u32 {
    if words.is_ascii() { words.len() as u32 } else { words.encode_utf16().count() as u32 }
}

pub fn look(big: bool) -> Type {
    let size = if big { 13.0 } else { 12.0 };
    Type { size, face: Face::Code, line: size * 1.6, ..Type::default() }
}

impl Sheet {
    fn new(cx: &Cx, big: bool, pieces: Vec<Piece>) -> Self {
        let look = look(big);
        let lines = || pieces.iter().flat_map(|piece| piece.words.split('\n'));
        let long = lines().max_by_key(|line| line.len()).unwrap_or("");
        // Znaki spoza zwykłego alfabetu bywają szersze, więc takie wiersze mierzymy osobno.
        let odd = lines().filter(|line| !line.is_ascii()).take(400);
        let wide = odd.chain([long]).map(|line| cx.words().width(line, look)).fold(0.0, f32::max);
        Sheet { count: pieces.iter().map(|piece| piece.count).sum(), pieces: pieces.into_iter().map(Rc::new).collect(), wide, high: Default::default() }
    }

    fn source(cx: &Cx, big: bool, whole: &str, path: &str) -> Self {
        let lines: Vec<String> = whole.strip_suffix('\n').unwrap_or(whole).split('\n').map(spaced).collect();
        let all = lines.join("\n");
        let tones = tongue(path).filter(|_| all.len() <= COLORED).map(|tongue| colored(&all, tongue)).unwrap_or_default();
        let (mut at, mut next) = (0, 0);
        let pieces = lines.chunks(PIECE).enumerate().map(|(index, lines)| {
            let words = lines.join("\n");
            let (from, to) = (at, at + words.len());
            at = to + 1;
            let mut piece = Piece { count: lines.len(), now: (0..lines.len()).map(|line| (index * PIECE + line + 1).to_string()).collect::<Vec<_>>().join("\n"), ..Piece::default() };
            // Kolorowy kawałek może się ciągnąć przez kilka kawałków tekstu.
            while let Some((range, tone)) = tones.get(next) {
                let (a, b) = (range.start.max(from), range.end.min(to));
                if a < b {
                    let start = units(&all[from..a]);
                    piece.tones.push((start, units(&all[a..b]), *tone));
                }
                if range.end > to {
                    break;
                }
                next += 1;
            }
            piece.words = words;
            piece
        }).collect();
        Self::new(cx, big, pieces)
    }

    fn patch(cx: &Cx, big: bool, patch: &str, path: &str) -> Self {
        let tongue = tongue(path).filter(|_| patch.len() <= COLORED);
        let mut pieces: Vec<Piece> = Vec::new();
        for (row, old, now, line) in lines(patch) {
            let line = spaced(line);
            if row == Row::Part || pieces.last().is_none_or(|piece| piece.count == PIECE || piece.rows[0] == Row::Part) {
                pieces.push(Piece::default());
            }
            let Some(piece) = pieces.last_mut() else { continue };
            if piece.count > 0 {
                for part in [&mut piece.words, &mut piece.old, &mut piece.now, &mut piece.signs] {
                    part.push('\n');
                }
            }
            let from = units(&piece.words);
            if let Some(tongue) = tongue.filter(|_| row != Row::Part) {
                piece.tones.extend(colored(&line, tongue).into_iter().map(|(range, tone)| (from + units(&line[..range.start]), units(&line[range]), tone)));
            }
            let number = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
            piece.words.push_str(if row == Row::Part && line.is_empty() { "…" } else { &line });
            piece.old.push_str(&number(old));
            piece.now.push_str(&number(now));
            piece.signs.push_str(match row { Row::Add => "+", Row::Del => "−", _ => "" });
            piece.rows.push(row);
            piece.count += 1;
        }
        Self::new(cx, big, pieces)
    }

    /// Wiersze z błędem wyróżnia już GitHub znacznikiem `##[error]`.
    fn log(cx: &Cx, big: bool, whole: &str) -> Self {
        let mut pieces: Vec<Piece> = Vec::new();
        for line in whole.split('\n') {
            let mark = line.strip_prefix("##[").and_then(|rest| rest.split_once(']')).filter(|(mark, _)| !mark.is_empty() && mark.bytes().all(is_word));
            if mark.is_some_and(|(mark, _)| mark == "endgroup") {
                continue;
            }
            if pieces.last().is_none_or(|piece| piece.count == PIECE) {
                pieces.push(Piece::default());
            }
            let Some(piece) = pieces.last_mut() else { continue };
            if piece.count > 0 {
                piece.words.push('\n');
            }
            let (from, line) = (units(&piece.words), spaced(mark.map_or(line, |(_, rest)| rest)));
            let place = (from, units(&line).max(1));
            match mark.map_or("", |(mark, _)| mark) {
                "error" => piece.bad.push(place),
                "warning" => piece.warn.push(place),
                "group" | "section" => piece.head.push(place),
                _ => {}
            }
            piece.words.push_str(&line);
            piece.count += 1;
        }
        Self::new(cx, big, pieces)
    }
}

/// Wiersze różnicy z numerami przed zmianą i po niej.
fn lines(patch: &str) -> Vec<(Row, Option<u64>, Option<u64>, &str)> {
    let mut found = Vec::new();
    let (mut old, mut now) = (0, 0);
    for line in patch.split('\n') {
        if let Some((from, to, rest)) = part(line) {
            (old, now) = (from, to);
            found.push((Row::Part, None, None, rest));
        } else if let Some(rest) = line.strip_prefix('+') {
            found.push((Row::Add, None, Some(now), rest));
            now += 1;
        } else if let Some(rest) = line.strip_prefix('-') {
            found.push((Row::Del, Some(old), None, rest));
            old += 1;
        } else if !line.starts_with('\\') {
            let mut letters = line.chars();
            letters.next();
            found.push((Row::Same, Some(old), Some(now), letters.as_str()));
            (old, now) = (old + 1, now + 1);
        }
    }
    found
}

/// `@@ -1,7 +1,8 @@ fn main()`
fn part(line: &str) -> Option<(u64, u64, &str)> {
    let (places, rest) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, now) = places.split_once(" +")?;
    let first = |place: &str| place.split(',').next().and_then(|number| number.parse().ok());
    Some((first(old)?, first(now)?, rest.strip_prefix(' ').unwrap_or(rest)))
}

/// Co malować z kawałka.
enum What {
    Code,
    Numbers,
    /// Szerokość kolumny z numerem.
    Patch(f32),
    Log,
}

struct Paper {
    piece: Rc<Piece>,
    what: What,
    look: Type,
    gfx: Rc<Gfx>,
}

fn written(piece: &Piece, look: Type, flow: Flow, theme: &Theme) -> Text {
    let tones = piece.tones.iter().map(|(from, len, tone)| Run { from: *from, len: *len, color: Some(tone.color(theme)), italic: *tone == Tone::Note, ..Run::default() });
    let warn = piece.warn.iter().map(|(from, len)| Run { from: *from, len: *len, color: Some(theme.sun), ..Run::default() });
    let bad = piece.bad.iter().map(|(from, len)| Run { from: *from, len: *len, color: Some(theme.danger), ..Run::default() });
    let head = piece.head.iter().map(|(from, len)| Run { from: *from, len: *len, weight: Some(600), ..Run::default() });
    Text { words: piece.words.clone(), look, runs: tones.chain(warn).chain(bad).chain(head).collect(), flow }
}

impl Own for Paper {
    fn size(&self, room: Option<f32>, _: &Words) -> Size {
        Size { w: room.unwrap_or(0.0), h: self.piece.count as f32 * self.look.height() }
    }

    fn paint(&self, r: Rect, _: Rect, ink: Color) -> Vec<Cmd> {
        let theme = theme::now();
        let (piece, look, words) = (&self.piece, self.look, &self.gfx.words);
        let plain = |words: &str| Text { words: words.to_owned(), look, runs: Vec::new(), flow: Flow::Wrap };
        // Bez granicy, żeby długi wiersz się nie złamał.
        let free = |text: Text| words.block(&text, Some(1e5));
        let numbers = |list: &str, w: f32| words.block(&Text { look: Type { align: Align::End, ..look }, ..plain(list) }, Some(w));
        match self.what {
            What::Code => vec![Cmd::Text(free(written(piece, look, Flow::Wrap, &theme)), pt(r.x, r.y), ink)],
            What::Numbers => vec![Cmd::Text(numbers(&piece.now, r.w), pt(r.x, r.y), theme.muted.fade(0.7))],
            What::Patch(wide) => {
                let mut cmds = Vec::new();
                let high = look.height();
                let mut at = 0;
                for same in piece.rows.chunk_by(|a, b| a == b) {
                    let color = match same[0] {
                        Row::Add => Some(theme.good.fade(0.15)),
                        Row::Del => Some(theme.danger.fade(0.14)),
                        Row::Part => Some(theme.raised),
                        Row::Same => None,
                    };
                    cmds.extend(color.map(|color| Cmd::Fill(Shape::Box(rect(r.x, r.y + at as f32 * high, r.w, same.len() as f32 * high), [0.0; 4]), color.into())));
                    at += same.len();
                }
                let faint = theme.muted.fade(0.75);
                cmds.push(Cmd::Text(numbers(&piece.old, wide - 9.0), pt(r.x, r.y), faint));
                cmds.push(Cmd::Text(numbers(&piece.now, wide - 9.0), pt(r.x + wide, r.y), faint));
                let x = r.x + 2.0 * wide + 10.0;
                cmds.push(Cmd::Text(free(plain(&piece.signs)), pt(x, r.y), theme.muted));
                // Dodane wiersze są przygaszone, a ich słowa zachowują kolory.
                let mut text = written(piece, look, Flow::Wrap, &theme);
                let mut from = 0;
                for (row, line) in piece.rows.iter().zip(piece.words.split('\n')) {
                    let len = units(line);
                    if matches!(row, Row::Add | Row::Part) {
                        text.runs.insert(0, Run { from, len, color: Some(theme.muted), ..Run::default() });
                    }
                    from += len + 1;
                }
                cmds.push(Cmd::Text(free(text), pt(x + 1.3 * look.size, r.y), ink));
                cmds
            }
            What::Log => {
                let block = words.block(&written(piece, look, Flow::Wrap, &theme), Some(r.w));
                let mut cmds: Vec<Cmd> = piece.bad.iter().flat_map(|(from, len)| {
                    let lines = block.range(*from as usize, (*from + *len) as usize);
                    let top = lines.iter().map(|line| line.y).fold(f32::INFINITY, f32::min);
                    let bottom = lines.iter().map(|line| line.bottom()).fold(0.0, f32::max);
                    (bottom > top).then(|| Cmd::Fill(Shape::Box(rect(r.x, r.y + top, r.w, bottom - top), [0.0; 4]), theme.danger_soft.into()))
                }).collect();
                cmds.push(Cmd::Text(block, pt(r.x, r.y), ink));
                cmds
            }
        }
    }

    fn said(&self) -> Option<String> {
        (!matches!(self.what, What::Numbers)).then(|| self.piece.words.clone())
    }
}

fn paper(cx: &Cx, big: bool, piece: &Rc<Piece>, what: What) -> Node<Msg> {
    let look = look(big);
    own(Rc::new(Paper { piece: piece.clone(), what, look, gfx: cx.gfx.clone() })).h(piece.count as f32 * look.height()).shrink(0.0)
}

/// Treść szersza niż jej miejsce: przewija się kółkiem z Shiftem i cienkim paskiem na dole. `wide` to szerokość treści razem z marginesami.
pub fn across(cx: &mut Cx, kit: &Kit, inner: &mut Inner, id: Id, content: Node<Msg>, wide: f32) -> Node<Msg> {
    let at = inner.aside(cx, id);
    let at = cx.ease(id.of("at"), at, over(180.0, OUT)).round();
    let inside = column([content.shrink(0.0).w(wide)]).id(id).scroll(at, 0.0).wheel(move |by| Msg::Turn(id, by));
    let whole = column([inside]).flex();
    let Some((seen, all)) = cx.roll(id).filter(|(seen, all)| all.w > seen.w + 0.5) else { return whole };
    let bar = id.of("bar");
    let long = (seen.w * seen.w / all.w).max(24.0);
    let left = 2.0 + (seen.w - long - 4.0) * at / (all.w - seen.w);
    let over_it = cx.hovered(bar) || cx.held(bar);
    let near = cx.on(bar.of("near"), over_it, over(140.0, OUT));
    let line = blank().h(4.0).round(2.0).fill(kit.theme.edge.mix(kit.theme.muted, near * 0.6)).place(At { l: Some(0.0), r: Some(0.0), b: Some(2.0), t: None });
    whole.kid(blank().id(bar).size(long, 10.0).kid(line).drag(move |drag| Msg::Pull(id, drag)).place(At { l: Some(left), b: Some(0.0), ..At::default() }).layer())
}

impl Inner {
    /// Dokąd przesunięto to w bok.
    fn aside(&mut self, cx: &Cx, id: Id) -> f32 {
        let far = cx.roll(id).map_or(f32::INFINITY, |(seen, all)| (all.w - seen.w).max(0.0));
        let side = self.sides.entry(id).or_default();
        side.0 = side.0.clamp(0.0, far);
        side.0
    }
    /// Kółko z Shiftem. `false`, gdy nie ma czego przesuwać.
    pub fn turn(&mut self, cx: &Cx, id: Id, by: f32) -> bool {
        let wide = cx.roll(id).is_some_and(|(seen, all)| all.w > seen.w + 0.5);
        self.sides.entry(id).or_default().0 -= by * 100.0;
        self.aside(cx, id);
        wide
    }
    pub fn pull(&mut self, cx: &Cx, id: Id, drag: Drag) {
        let side = self.sides.entry(id).or_default();
        match drag {
            Drag::Down { .. } => side.1 = side.0,
            Drag::Move { dx, .. } => if let Some((seen, all)) = cx.roll(id) {
                let long = (seen.w * seen.w / all.w).max(24.0);
                side.0 = side.1 + dx * (all.w - seen.w) / (seen.w - long - 4.0).max(1.0);
            },
            _ => {}
        }
        self.aside(cx, id);
    }

    fn sheet(&mut self, id: Id, make: impl FnOnce() -> Sheet) -> Rc<Sheet> {
        self.sheets.entry(id).or_insert_with(|| Rc::new(make())).clone()
    }
}

/// Plik z numerami wierszy.
pub fn source(cx: &mut Cx, kit: &Kit, inner: &mut Inner, words: &str, path: &str) -> Node<Msg> {
    let theme = &kit.theme;
    let sheet = inner.sheet("source".into(), || Sheet::source(cx, kit.big, words, path));
    let digits = cx.words().width(&sheet.count.to_string(), look(kit.big)).ceil();
    let numbers = column(sheet.pieces.iter().map(|piece| paper(cx, kit.big, piece, What::Numbers))).w((digits + 24.0).max(45.0)).pad(Edges::sides(11.0, 12.0)).shrink(0.0);
    let code = column(sheet.pieces.iter().map(|piece| paper(cx, kit.big, piece, What::Code))).pad(Edges::sides(11.0, 14.0));
    let code = across(cx, kit, inner, "code".into(), code, sheet.wide.ceil() + 28.0);
    row([numbers, blank().w(1.0).own(canvas::node::Side::Stretch).fill(theme.line).shrink(0.0), code]).align(canvas::node::Side::Stretch).round(12.0).fill(theme.shade).edge(1.0, theme.line).clip()
}

fn patch_body(cx: &mut Cx, kit: &Kit, inner: &mut Inner, id: Id, file: &File) -> Node<Msg> {
    let Some(patch) = file.patch.as_deref().filter(|patch| !patch.is_empty()) else {
        return kit.quiet(if file.kind == "renamed" { pick("Zmieniła się tylko nazwa.", "Only the name changed.") } else { pick("Tej zmiany GitHub nie pokazuje jako tekst (plik binarny albo bardzo duży).", "GitHub does not show this change as text (a binary file or a very large one).") });
    };
    let sheet = inner.sheet(id, || Sheet::patch(cx, kit.big, patch, &file.path));
    let number = if kit.big { 54.0 } else { 46.0 };
    let wide = (sheet.wide.ceil() + 2.0 * number + 24.0 + 1.3 * look(kit.big).size).max(kit.wide);
    let pieces = sheet.pieces.iter().map(|piece| {
        let part = piece.rows.first() == Some(&Row::Part);
        paper(cx, kit.big, piece, What::Patch(number)).when(part, |node| node.margin(Edges::sides(4.0, 0.0)))
    });
    let content = column(pieces).pad(Edges::css(4.0, 0.0, 8.0, 0.0));
    across(cx, kit, inner, id.of("across"), content, wide)
}

const MARK: &str = r#"<svg viewBox="0 0 12 12" stroke-linecap="butt"><path d="M8.25 3v5.25H3"/></svg>"#;

/// Strzałka, która mówi, czy to rozwinięte.
pub fn mark(cx: &mut Cx, kit: &Kit, id: Id, open: bool) -> Node<Msg> {
    let turned = -45.0 + 90.0 * cx.on(id.of("mark"), open, over(200.0, EASE));
    icon(MARK, 12.0).stroke(1.5).ink(kit.theme.muted).mat(Mat::turn(turned)).shrink(0.0)
}

/// Nagłówek, który zwija i rozwija to, co pod nim.
pub fn summary(cx: &mut Cx, kit: &Kit, id: Id, name: &str, open: bool, kids: Vec<Node<Msg>>) -> Node<Msg> {
    let hovered = cx.hovered(id);
    let sign = mark(cx, kit, id, open);
    row([sign].into_iter().chain(kids)).id(id).gap(9.0).min_h(40.0).pad(Edges::sides(6.0, 12.0)).round(12.0).shrink(0.0).when(hovered, |head| head.fill(kit.theme.raised)).ring(Ring::Inside(kit.theme.focus))
        .click(Msg::Toggle(id, !open)).role(Role::Switch(open), name)
}

/// Pudełko z nagłówkiem na górze.
pub fn fold(kit: &Kit, kids: Vec<Node<Msg>>) -> Node<Msg> {
    column(kids).margin(Edges { b: 8.0, ..Edges::default() }).round(12.0).fill(kit.theme.shade).edge(1.0, kit.theme.line).clip().shrink(0.0)
}

/// Koniec ścieżki jest ważniejszy niż początek, więc gdy brakuje miejsca, urywa się początek.
fn tail(cx: &Cx, words: &str, look: Type, room: f32) -> String {
    let fits = |words: &str| cx.words().width(words, look) <= room;
    if fits(words) {
        return words.to_owned();
    }
    let starts: Vec<usize> = words.char_indices().map(|(at, _)| at).collect();
    let at = starts.partition_point(|at| !fits(&format!("…{}", &words[*at..])));
    format!("…{}", starts.get(at).map_or("", |at| &words[*at..]))
}

/// Pliki ze zmianami. Rozwinięte są pierwsze.
pub fn changes(cx: &mut Cx, kit: &Kit, inner: &mut Inner, repo: &str, files: &[File], branch: &str) -> Vec<Node<Msg>> {
    let theme = &kit.theme;
    let mut shown = 0.0;
    files.iter().map(|file| {
        let long = file.patch.as_ref().filter(|patch| !patch.is_empty()).map_or(1.0, |patch| patch.split('\n').count() as f32 + patch.len() as f32 / ROW);
        let id = Id::from("file").of(&file.path);
        let open = inner.open.get(&id).copied().unwrap_or(shown + long <= OPEN);
        shown += long;
        let small = |node: Node<Msg>| node.face(Face::Code);
        let mut rest = Vec::new();
        let kind = match file.kind.as_str() {
            "added" => pick("nowy", "new"),
            "removed" => pick("usunięty", "removed"),
            "renamed" => pick("nowa nazwa", "renamed"),
            _ => "",
        };
        if !kind.is_empty() {
            rest.push(small(kit.chip(kind)));
        }
        rest.push(small(kit.plus(file.added)));
        rest.push(small(kit.minus(file.removed)));
        if file.kind != "removed" {
            let whole = id.of("whole");
            let (hovered, name) = (cx.hovered(whole), pick("Cały plik", "Whole file"));
            rest.push(text(name).font(12.0, 400).line(16.8).pad(Edges::sides(3.0, 9.0)).round(8.0).ink(if hovered { theme.text } else { theme.muted }).when(hovered, |node| node.fill(theme.edge)).shrink(0.0).id(whole)
                .click(Msg::Go(Look::files(repo, Some(branch), &file.path))).role(Role::Button, name));
        }
        let name = file.was.as_ref().map_or_else(|| file.path.clone(), |was| format!("{was} → {}", file.path));
        let look = Type { size: 12.0, face: Face::Code, line: 19.2, ..Type::default() };
        let taken: f32 = rest.iter().map(|node| measure(node, None, cx.words()).w + 9.0).sum();
        let path = text(tail(cx, &name, look, kit.wide - 24.0 - 21.0 - taken)).typed(look).flex().tip(&file.path);
        let head = summary(cx, kit, id, &name, open, [path].into_iter().chain(rest).collect());
        if !open {
            return fold(kit, vec![head]);
        }
        let high = measure(&head, Some(kit.wide), cx.words()).h;
        let body = patch_body(cx, kit, inner, id.of("body"), file);
        // Nagłówek trzyma się góry listy, dopóki widać jego plik. Szkło zasłania to, co przejeżdża pod nim.
        let whole = id.of("whole-file");
        let down = kit.stuck(cx, whole).min(cx.place(whole).map_or(0.0, |place| place.h) - high).max(0.0);
        let head = if down > 0.0 { stack([head]).align(canvas::node::Side::Stretch).fill(theme.shade).round(0.0) } else { stack([head]).align(canvas::node::Side::Stretch) };
        let head = if down > 0.0 { column([head]).glass(theme.tint, theme.solid) } else { column([head]) };
        fold(kit, vec![blank().h(high).shrink(0.0), body, head.place(At { l: Some(0.0), r: Some(0.0), t: Some(down), b: None }).layer()]).id(whole)
    }).collect()
}

/// Log testu.
pub fn log(cx: &mut Cx, kit: &Kit, inner: &mut Inner, words: &str) -> Node<Msg> {
    let fresh = !inner.sheets.contains_key(&"log".into());
    let sheet = inner.sheet("log".into(), || Sheet::log(cx, kit.big, words));
    let room = kit.wide - 28.0;
    if sheet.high.borrow().0 != room {
        let theme = theme::now();
        let high = sheet.pieces.iter().map(|piece| cx.words().block(&written(piece, look(kit.big), Flow::Wrap, &theme), Some(room)).size.h).collect();
        *sheet.high.borrow_mut() = (room, high);
    }
    let high = sheet.high.borrow();
    if fresh {
        let mut above = 11.0;
        let bad = sheet.pieces.iter().zip(&high.1).find_map(|(piece, high)| {
            let line = piece.bad.first().and_then(|(from, len)| cx.words().block(&written(piece, look(kit.big), Flow::Wrap, &kit.theme), Some(room)).range(*from as usize, (*from + *len) as usize).first().copied());
            let place = line.map(|line| above + line.center().y);
            above += high;
            place
        });
        inner.goal = Some(("log".into(), bad.unwrap_or(above)));
    }
    let pieces = sheet.pieces.iter().zip(&high.1).map(|(piece, high)| paper(cx, kit.big, piece, What::Log).h(*high));
    column(pieces).id("log").pad(Edges::sides(11.0, 14.0)).round(12.0).fill(kit.theme.shade)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(words: &str, path: &str) -> Vec<String> {
        colored(words, tongue(path).unwrap()).into_iter().map(|(range, tone)| format!("{tone:?} {}", &words[range])).collect()
    }

    #[test]
    fn code_is_coloured_by_the_kind_of_a_file() {
        assert_eq!(tones("let a = 'x'; // koniec\nlet b: &'static str = \"ż\\\"\";", "src/main.rs"), ["Key let", "Text 'x'", "Note // koniec", "Key let", "Key static", "Key str", "Text \"ż\\\"\""]);
        assert_eq!(tones("const a = `x\ny`; it's 1.5e3 a1 /* koniec", "a.js"), ["Key const", "Text `x\ny`", "Number 1.5e3", "Note /* koniec"]);
        assert_eq!(tones("name = 'a' # nie\n\"bez końca\nx: 3", "a.toml"), ["Text 'a'", "Note # nie", "Text \"bez końca", "Number 3"]);
        assert_eq!(tones("<!-- a --><b class=\"c\">x</b><br/>", "a.html"), ["Note <!-- a -->", "Key <b", "Text \"c\"", "Key >", "Key </b", "Key >", "Key <br", "Key />"]);
        assert_eq!(tones("SELECT 'it''s' from t -- x", "a.sql"), ["Key SELECT", "Text 'it''s'", "Key from", "Note -- x"]);
        assert_eq!(tones("'\\u{1f}' 'ab'", "a.rs"), ["Text '\\u{1f}'"]);
        assert!(tongue("README.md").is_none() && tongue("LICENSE").is_none() && tongue("Dockerfile") == Some(Tongue::Hash));
    }

    #[test]
    fn a_patch_has_numbers_on_both_sides() {
        let rows = lines("@@ -1,3 +1,4 @@ fn main\n a\n-b\n+c\n+d\n\\ No newline at end of file");
        assert_eq!(rows, [
            (Row::Part, None, None, "fn main"), (Row::Same, Some(1), Some(1), "a"), (Row::Del, Some(2), None, "b"), (Row::Add, None, Some(2), "c"), (Row::Add, None, Some(3), "d"),
        ]);
        assert_eq!(spaced("a\tb\t\tc\r"), "a   b       c");
    }
}
