//! Opisy, komentarze i README z GitHuba. To cudza treść w naszym oknie, więc z gotowego HTML bierzemy tylko znane znaczniki
//! i sami składamy je od nowa. Reszta zostaje samym tekstem.

use super::{
    code::{across, Tone},
    data::Look,
    kit::Kit,
    pages::{Inner, Shot},
    Msg,
};
use crate::album::{self, Found, Key};
use canvas::{
    color::Color,
    curve::{over, EASE},
    geom::{Edges, Mat},
    gfx::Picture,
    layout::measure,
    node::{blank, column, icon, picture, row, stack, text as words, Id, Node, Place as At, Role, Side},
    stage::Cx,
    text::{Align, Face, Flow, Run, Text, Type},
};
use std::{collections::HashMap, rc::Rc};

/// Skąd jest ta treść. `path` to plik, od którego liczą się ścieżki, albo nic.
#[derive(Clone, Default)]
pub struct From {
    pub repo: String,
    pub path: String,
    pub branch: Option<String>,
}

/// Głębszych zagnieżdżeń nikt nie pisze ręcznie.
const DEEP: usize = 64;
/// Tabela składa komórki dwa razy, do zmierzenia i do pokazania, więc każda w środku następnej podwaja pracę. Głębsze to zwykłe akapity.
const TABLES: usize = 3;
/// Strony samego GitHuba, których adres wygląda jak repozytorium.
const NOT_OWNERS: &str = " about account apps codespaces collections contact customer-stories enterprise explore features login marketplace notifications organizations orgs pricing readme resources search security sessions settings site solutions sponsors stars topics trending users ";
const DROPPED: &str = " script style template iframe object embed svg math form button select textarea video audio link meta base noscript title ";
const BLOCKS: &str = " p h1 h2 h3 h4 h5 h6 ul ol li blockquote pre table thead tbody tr td th details summary dl dt dd div hr ";

fn listed(list: &str, word: &str) -> bool {
    !word.is_empty() && list.contains(&format!(" {word} "))
}

/* ---- HTML ---- */

enum Html {
    Words(String),
    Tag(Tag),
}

#[derive(Default)]
struct Tag {
    name: String,
    list: HashMap<String, String>,
    kids: Vec<Html>,
}

impl Tag {
    fn get(&self, name: &str) -> &str {
        self.list.get(name).map_or("", String::as_str)
    }
    fn number(&self, name: &str) -> Option<f32> {
        let given = self.get(name).trim();
        let digits = given.len() - given.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        given[..digits].parse().ok().filter(|n| *n > 0.0 && !given.ends_with('%'))
    }
    fn classes(&self) -> impl Iterator<Item = &str> {
        self.get("class").split_whitespace()
    }
}

/// `&amp;`, `&#39;` i podobne.
fn plain(given: &str) -> String {
    let mut made = String::with_capacity(given.len());
    let mut rest = given;
    while let Some(at) = rest.find('&') {
        made.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let found = end.and_then(|end| {
            let name = &rest[1..end];
            let known = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                "copy" => '©',
                "reg" => '®',
                "trade" => '™',
                "hellip" => '…',
                "mdash" => '—',
                "ndash" => '–',
                "bull" => '•',
                "middot" => '·',
                "times" => '×',
                "larr" => '←',
                "rarr" => '→',
                "laquo" => '«',
                "raquo" => '»',
                "ldquo" => '“',
                "rdquo" => '”',
                "bdquo" => '„',
                "lsquo" => '‘',
                "rsquo" => '’',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let number = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(number).filter(|c| *c != '\0').unwrap_or('\u{fffd}')
                }
            };
            Some((known, end + 1))
        });
        let (letter, long) = found.unwrap_or(('&', 1));
        made.push(letter);
        rest = &rest[long..];
    }
    made + rest
}

/// Znacznik od `<` do `>`: nazwa, właściwości i to, ile zajął. `None`, gdy to zwykły znak mniejszości.
fn opened(given: &str) -> Option<(Tag, usize)> {
    let b = given.as_bytes();
    let mut at = 1;
    let name = |at: &mut usize, stop: &[u8]| {
        let from = *at;
        while *at < b.len() && !b[*at].is_ascii_whitespace() && !stop.contains(&b[*at]) {
            *at += 1;
        }
        given[from..*at].to_ascii_lowercase()
    };
    if !b.get(1)?.is_ascii_alphabetic() {
        return None;
    }
    let mut tag = Tag { name: name(&mut at, b"/>"), ..Tag::default() };
    loop {
        while at < b.len() && (b[at].is_ascii_whitespace() || b[at] == b'/') {
            at += 1;
        }
        match b.get(at) {
            None => return Some((tag, b.len())),
            Some(b'>') => return Some((tag, at + 1)),
            _ => {}
        }
        let from = at;
        let key = name(&mut at, b"=>/");
        while at < b.len() && b[at].is_ascii_whitespace() {
            at += 1;
        }
        let mut value = String::new();
        if b.get(at) == Some(&b'=') {
            at += 1;
            while at < b.len() && b[at].is_ascii_whitespace() {
                at += 1;
            }
            value = match b.get(at) {
                Some(end @ (b'"' | b'\'')) => {
                    let start = at + 1;
                    at = given[start..].find(*end as char).map_or(b.len(), |to| start + to);
                    let value = plain(&given[start..at]);
                    at = (at + 1).min(b.len());
                    value
                }
                _ => {
                    let start = at;
                    while at < b.len() && !b[at].is_ascii_whitespace() && b[at] != b'>' {
                        at += 1;
                    }
                    plain(&given[start..at])
                }
            };
        }
        tag.list.entry(key).or_insert(value);
        // Sam znak równości nie może nas tu zatrzymać.
        at = at.max(from + 1);
        while !given.is_char_boundary(at) {
            at += 1;
        }
    }
}

fn parsed(given: &str) -> Vec<Html> {
    let mut open = vec![Tag::default()];
    fn close(open: &mut Vec<Tag>, to: usize) {
        while open.len() > to.max(1) {
            let Some(tag) = open.pop() else { return };
            if let Some(over) = open.last_mut() {
                over.kids.push(Html::Tag(tag));
            }
        }
    }
    let mut rest = given;
    while !rest.is_empty() {
        let words = rest.find('<').unwrap_or(rest.len());
        let step = if words > 0 {
            if let Some(over) = open.last_mut() {
                over.kids.push(Html::Words(plain(&rest[..words])));
            }
            words
        } else if let Some(note) = rest.strip_prefix("<!--") {
            note.find("-->").map_or(rest.len(), |to| to + 7)
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest.find('>').map_or(rest.len(), |to| to + 1)
        } else if let Some(end) = rest.strip_prefix("</") {
            let to = end.find('>').unwrap_or(end.len());
            let name = end[..to].trim().to_ascii_lowercase();
            if let Some(at) = open.iter().rposition(|tag| tag.name == name).filter(|at| *at > 0) {
                close(&mut open, at);
            }
            (to + 3).min(rest.len())
        } else if let Some((tag, step)) = opened(rest) {
            // Tych wolno nie zamykać.
            let (ends, within): (&str, &str) = match tag.name.as_str() {
                "li" => (" li ", " ul ol "),
                "tr" => (" tr ", " table thead tbody "),
                "td" | "th" => (" td th ", " tr table "),
                "thead" | "tbody" => (" thead tbody ", " table "),
                "dt" | "dd" => (" dt dd ", " dl "),
                _ => ("", ""),
            };
            if let Some(at) = open.iter().rposition(|tag| listed(ends, &tag.name) || listed(within, &tag.name)).filter(|at| listed(ends, &open[*at].name)) {
                close(&mut open, at);
            }
            if listed(BLOCKS, &tag.name) && open.last().is_some_and(|over| over.name == "p") {
                let to = open.len() - 1;
                close(&mut open, to);
            }
            let raw = matches!(tag.name.as_str(), "script" | "style" | "textarea" | "title");
            let alone = matches!(tag.name.as_str(), "img" | "br" | "hr" | "input" | "link" | "meta" | "base" | "embed" | "source" | "wbr" | "area" | "col" | "track");
            let name = tag.name.clone();
            if raw {
                // W środku nie ma znaczników, a treści i tak nie chcemy.
                let end = rest[step..].to_ascii_lowercase().find(&format!("</{name}")).map_or(rest.len(), |to| step + to);
                rest = &rest[end..];
                continue;
            }
            if alone {
                if let Some(over) = open.last_mut() {
                    over.kids.push(Html::Tag(tag));
                }
            } else if open.len() < DEEP {
                open.push(tag);
            }
            step
        } else {
            if let Some(over) = open.last_mut() {
                over.kids.push(Html::Words("<".into()));
            }
            1
        };
        rest = &rest[step..];
    }
    close(&mut open, 1);
    open.pop().map_or(Vec::new(), |tag| tag.kids)
}

/* ---- adresy ---- */

/// `%20` i podobne; zepsuty zapis zostaje, jaki był.
fn decoded(path: &str) -> String {
    let b = path.as_bytes();
    let mut made = Vec::with_capacity(b.len());
    let mut at = 0;
    while at < b.len() {
        if b[at] == b'%' {
            let Some(byte) = path.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()) else { return path.to_owned() };
            made.push(byte);
            at += 3;
        } else {
            made.push(b[at]);
            at += 1;
        }
    }
    String::from_utf8(made).unwrap_or_else(|_| path.to_owned())
}

/// Ścieżka względna liczona od pliku, w którym stoi; `None`, gdy wychodzi poza repozytorium.
pub fn resolve(from: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = if path.starts_with('/') { Vec::new() } else { from.rsplit_once('/').map_or(Vec::new(), |(folder, _)| folder.split('/').collect()) };
    for part in path.split('/') {
        match part {
            ".." => drop(parts.pop()?),
            "" | "." => {}
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn has_scheme(href: &str) -> bool {
    href.starts_with("//") || href.split_once(':').is_some_and(|(scheme, _)| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b)))
}

/// Cały adres na https, komputer i ścieżka. Tylko strony.
fn web(href: &str) -> Option<(String, String, String)> {
    let rest = if let Some(rest) = href.strip_prefix("//") {
        rest
    } else if href.starts_with('/') {
        return web(&format!("https://github.com{href}"));
    } else {
        let (scheme, rest) = href.split_once(':')?;
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return None;
        }
        rest.strip_prefix("//")?
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (who, tail) = rest.split_at(end);
    let who = who.to_lowercase();
    let host = who.rsplit('@').next()?.split(':').next()?.to_owned();
    if host.is_empty() || who.contains(['\\', ' ']) {
        return None;
    }
    let path = tail.split(['?', '#']).next().unwrap_or("");
    let mut url = format!("https://{who}{}", if path.is_empty() { "/" } else { "" });
    for b in tail.bytes() {
        if b.is_ascii_graphic() && !b"\"<>`".contains(&b) { url.push(b as char) } else { url.push_str(&format!("%{b:02X}")) }
    }
    Some((url, host, path.to_owned()))
}

/// Co pokazać w okienku pod tym adresem z github.com, a nic, gdy tego w nim nie ma.
pub fn inside(url: &str) -> Option<Look> {
    let (url, host, path) = web(url)?;
    if host != "github.com" {
        return None;
    }
    let path = decoded(&path);
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?);
    let fine = |name: &str| name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    if !fine(owner) || !fine(name) || listed(NOT_OWNERS, owner) {
        return None;
    }
    let repo = format!("{owner}/{name}");
    let Some(kind) = parts.next() else { return Some(Look::files(&repo, None, "")) };
    let id = parts.next().unwrap_or("");
    let digits = |id: &str, most: usize| (1..=most).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    let number = digits(id, 9).then(|| id.parse::<u64>().unwrap_or(0)).filter(|number| *number > 0);
    match kind {
        "pull" => number.map(|number| Look::Pull { repo, number }),
        "issues" => number.map(|number| Look::Issue { repo, number }),
        "commit" => ((7..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| Look::Commit { repo, sha: id.into() }),
        "blob" | "tree" if !id.is_empty() => Some(Look::Files { repo, branch: Some(id.into()), path: parts.collect::<Vec<_>>().join("/"), url: Some(url) }),
        "actions" if id == "runs" => parts.next().filter(|id| digits(id, 19)).and_then(|id| id.parse().ok()).map(|id| Look::Run { repo, id }),
        _ => None,
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Link {
    tip: String,
    go: Go,
}

#[derive(Clone, PartialEq, Debug)]
enum Go {
    Look(Look),
    Open(String),
}

fn link(href: &str, from: &From) -> Option<Link> {
    if href.is_empty() || href.starts_with('#') {
        return None;
    }
    if has_scheme(href) || href.starts_with('/') {
        let (url, ..) = web(href)?;
        let go = inside(&url).map_or_else(|| Go::Open(url.clone()), Go::Look);
        return Some(Link { tip: url, go });
    }
    let path = resolve(&from.path, &decoded(href.split(['?', '#']).next().unwrap_or("")))?;
    Some(Link { go: Go::Look(Look::files(&from.repo, from.branch.as_deref(), &path)), tip: path })
}

/* ---- treść ---- */

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    small: bool,
    link: Option<usize>,
    tone: Option<Tone>,
}

#[derive(Clone, PartialEq, Debug)]
enum Source {
    /// Obrazek z serwera GitHuba.
    Web(String),
    /// Leży w repozytorium, być może prywatnym, więc czytamy go tak samo jak pliki.
    Repo(String),
    /// Skądinąd niczego nie pobieramy.
    None,
}

#[derive(Clone, PartialEq, Debug)]
struct Image {
    source: Source,
    alt: String,
    w: Option<f32>,
    h: Option<f32>,
    link: Option<usize>,
}

#[derive(Clone, PartialEq, Debug)]
enum Piece {
    Words(String, Vec<(u32, u32, Style)>),
    Tick(bool),
    Image(Image),
}

/// Kawałki jednego akapitu. Odstępy łączą się w jeden, tak jak na stronie.
#[derive(Clone, PartialEq, Debug, Default)]
struct Line(Vec<Piece>);

impl Line {
    fn push(&mut self, given: &str, style: Style) {
        let glued = match self.0.last() {
            None => true,
            Some(Piece::Words(words, _)) => words.ends_with([' ', '\n']),
            Some(_) => false,
        };
        let mut made = String::new();
        for letter in given.chars() {
            if !matches!(letter, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                made.push(letter);
            } else if !made.ends_with(' ') && !(made.is_empty() && glued) {
                made.push(' ');
            }
        }
        self.add(&made, style);
    }
    fn add(&mut self, given: &str, style: Style) {
        if given.is_empty() {
            return;
        }
        if !matches!(self.0.last(), Some(Piece::Words(..))) {
            self.0.push(Piece::Words(String::new(), Vec::new()));
        }
        let Some(Piece::Words(words, spans)) = self.0.last_mut() else { return };
        let (from, len) = (words.encode_utf16().count() as u32, given.encode_utf16().count() as u32);
        match spans.last_mut() {
            Some(last) if last.2 == style => last.1 += len,
            _ => spans.push((from, len, style)),
        }
        words.push_str(given);
    }
    fn is_empty(&self) -> bool {
        self.0.iter().all(|piece| matches!(piece, Piece::Words(words, _) if words.trim_matches([' ', '\n']).is_empty()))
    }
    /// Odstępy na końcu nic nie znaczą.
    fn done(mut self) -> Self {
        if let Some(Piece::Words(words, _)) = self.0.last_mut() {
            words.truncate(words.trim_end_matches([' ', '\n']).len());
            if words.is_empty() {
                self.0.pop();
            }
        }
        self
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Cell {
    head: bool,
    align: Align,
    span: usize,
    blocks: Vec<Block>,
}

#[derive(Clone, PartialEq, Debug)]
enum Block {
    /// `true` to akapit z odstępem pod spodem.
    Words(Line, bool),
    Head(u8, Line),
    List { start: Option<i64>, items: Vec<Vec<Block>> },
    Quote(Vec<Block>),
    Alert(String, Vec<Block>),
    Pre(String, Vec<(u32, u32, Tone)>),
    Table(Vec<Vec<Cell>>),
    Details { title: Line, open: bool, blocks: Vec<Block> },
    /// Objaśnienie pojęcia, trochę w głąb.
    Deep(Vec<Block>),
    Rule,
}

/// Treść złożona raz, dopóki się nie zmieni.
#[derive(Default)]
pub struct Doc {
    blocks: Vec<Block>,
    links: Vec<Link>,
}

struct Reader<'a> {
    from: &'a From,
    links: Vec<Link>,
    /// W ilu tabelach naraz jesteśmy.
    tables: usize,
}

impl Reader<'_> {
    fn blocks(&mut self, nodes: &[Html], style: Style) -> Vec<Block> {
        let (mut made, mut line) = (Vec::new(), Line::default());
        self.read(nodes, style, &mut made, &mut line);
        flush(&mut made, &mut line, false);
        made
    }

    fn line(&mut self, nodes: &[Html], style: Style) -> Line {
        let (mut made, mut line) = (Vec::new(), Line::default());
        self.read(nodes, style, &mut made, &mut line);
        // Akapit w nagłówku albo w podpisie to wciąż jeden wiersz.
        match made.into_iter().next() {
            Some(Block::Words(first, _)) if line.is_empty() => first,
            _ => line.done(),
        }
    }

    fn read(&mut self, nodes: &[Html], style: Style, made: &mut Vec<Block>, line: &mut Line) {
        for node in nodes {
            let tag = match node {
                Html::Words(words) => {
                    line.push(words, style);
                    continue;
                }
                Html::Tag(tag) => tag,
            };
            let name = tag.name.as_str();
            if listed(DROPPED, name) {
                continue;
            }
            if listed(BLOCKS, name) {
                flush(made, line, false);
                self.block(tag, style, made);
                continue;
            }
            match name {
                "br" => line.add("\n", style),
                "input" => if tag.get("type").eq_ignore_ascii_case("checkbox") {
                    line.0.push(Piece::Tick(tag.list.contains_key("checked")));
                },
                "img" => line.0.push(Piece::Image(self.image(tag, style))),
                _ => {
                    let mut style = style;
                    match name {
                        "a" => if let Some(link) = link(tag.get("href").trim(), self.from) {
                            style.link = Some(self.links.len());
                            self.links.push(link);
                        },
                        "strong" | "b" => style.bold = true,
                        "em" | "i" => style.italic = true,
                        "code" | "kbd" | "samp" => style.code = true,
                        "del" | "s" => style.strike = true,
                        "sup" | "sub" => style.small = true,
                        _ => {}
                    }
                    style.tone = tone(tag).or(style.tone);
                    self.read(&tag.kids, style, made, line);
                }
            }
        }
    }

    fn block(&mut self, tag: &Tag, style: Style, made: &mut Vec<Block>) {
        let kids = &tag.kids;
        let inside = |name: &str| kids.iter().filter_map(|kid| match kid { Html::Tag(tag) => Some(tag), _ => None }).filter(|tag| tag.name == name).collect::<Vec<_>>();
        match tag.name.as_str() {
            "p" => {
                let mut line = Line::default();
                self.read(kids, style, made, &mut line);
                flush(made, &mut line, true);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let line = self.line(kids, style);
                if !line.is_empty() {
                    made.push(Block::Head(tag.name.as_bytes()[1] - b'0', line));
                }
            }
            "ul" | "ol" => {
                let items = inside("li").into_iter().map(|item| self.blocks(&item.kids, style)).collect();
                let start = (tag.name == "ol").then(|| tag.get("start").parse().ok().filter(|start| *start != 0).unwrap_or(1));
                made.push(Block::List { start, items });
            }
            "blockquote" => made.push(Block::Quote(self.blocks(kids, style))),
            "pre" => {
                let (mut words, mut tones) = (String::new(), Vec::new());
                raw(kids, None, &mut words, &mut tones);
                let shift = u32::from(words.starts_with('\n'));
                if shift > 0 {
                    words.remove(0);
                    tones.iter_mut().for_each(|tone| tone.0 = tone.0.saturating_sub(1));
                }
                if words.ends_with('\n') {
                    words.pop();
                }
                made.push(Block::Pre(words.replace('\t', "        "), if words.contains('\t') { Vec::new() } else { tones }));
            }
            "table" => {
                let mut rows = inside("tr");
                for part in kids {
                    if let Html::Tag(part) = part {
                        if part.name == "thead" || part.name == "tbody" {
                            rows.extend(part.kids.iter().filter_map(|kid| match kid { Html::Tag(tag) if tag.name == "tr" => Some(tag), _ => None }));
                        }
                    }
                }
                self.tables += 1;
                let rows: Vec<_> = rows.into_iter().map(|row| row.kids.iter().filter_map(|cell| match cell { Html::Tag(cell) if cell.name == "td" || cell.name == "th" => Some(cell), _ => None }).map(|cell| {
                    let head = cell.name == "th";
                    Cell {
                        head,
                        align: match cell.get("align") { "center" => Align::Center, "right" => Align::End, _ if head => Align::Center, _ => Align::Start },
                        span: cell.number("colspan").map_or(1, |span| (span as usize).clamp(1, 50)),
                        blocks: self.blocks(&cell.kids, Style { bold: head || style.bold, ..style }),
                    }
                }).collect::<Vec<_>>()).filter(|row| !row.is_empty()).collect();
                self.tables -= 1;
                if self.tables >= TABLES {
                    made.extend(rows.into_iter().flatten().flat_map(|cell| cell.blocks));
                } else if !rows.is_empty() {
                    made.push(Block::Table(rows));
                }
            }
            "details" => {
                let title = inside("summary").first().map(|title| self.line(&title.kids, style)).unwrap_or_default();
                let (mut blocks, mut line) = (Vec::new(), Line::default());
                for kid in kids {
                    if !matches!(kid, Html::Tag(tag) if tag.name == "summary") {
                        self.read(std::slice::from_ref(kid), style, &mut blocks, &mut line);
                    }
                }
                flush(&mut blocks, &mut line, false);
                made.push(Block::Details { title, open: tag.list.contains_key("open"), blocks });
            }
            "dd" => made.push(Block::Deep(self.blocks(kids, style))),
            "hr" => made.push(Block::Rule),
            "div" if tag.classes().any(|name| name == "markdown-alert") => {
                let kind = tag.classes().find_map(|name| name.strip_prefix("markdown-alert-")).unwrap_or("").to_owned();
                made.push(Block::Alert(kind, self.blocks(kids, style)));
            }
            _ => made.extend(self.blocks(kids, style)),
        }
    }

    fn image(&self, tag: &Tag, style: Style) -> Image {
        let src = tag.get("src").trim();
        let source = match web(src).filter(|_| has_scheme(src)) {
            Some((_, host, path)) if host == "github.com" => {
                let mut parts = path.trim_start_matches('/').splitn(5, '/');
                let repo = format!("{}/{}", parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let raw = matches!(parts.next(), Some("raw" | "blob"));
                match parts.nth(1).filter(|_| raw && repo == self.from.repo) {
                    Some(path) => Source::Repo(decoded(path)),
                    None => Source::None,
                }
            }
            Some((url, host, _)) if src.starts_with("https:") && (host.ends_with(".githubusercontent.com") || host == "github.githubassets.com") => Source::Web(url),
            Some(_) => Source::None,
            None if src.is_empty() || has_scheme(src) => Source::None,
            None => resolve(&self.from.path, &decoded(src.split(['?', '#']).next().unwrap_or(""))).filter(|path| !path.is_empty()).map_or(Source::None, Source::Repo),
        };
        let side = |name| tag.number(name).map(|side| side.min(2000.0));
        Image { source, alt: tag.get("alt").to_owned(), w: side("width"), h: side("height"), link: style.link }
    }
}

/// Kończy akapit, jeśli coś w nim jest.
fn flush(made: &mut Vec<Block>, line: &mut Line, gap: bool) {
    let line = std::mem::take(line);
    if !line.is_empty() {
        made.push(Block::Words(line.done(), gap));
    }
}

/// Kolory kodu GitHub oznacza klasami `pl-…`.
fn tone(tag: &Tag) -> Option<Tone> {
    tag.classes().find_map(|name| match name {
        "pl-c" => Some(Tone::Note),
        "pl-s" | "pl-pds" => Some(Tone::Text),
        "pl-c1" => Some(Tone::Number),
        "pl-k" | "pl-ent" => Some(Tone::Key),
        "pl-en" => Some(Tone::Name),
        _ => None,
    })
}

/// Tekst z `<pre>`, znak w znak.
fn raw(nodes: &[Html], over: Option<Tone>, made: &mut String, tones: &mut Vec<(u32, u32, Tone)>) {
    for node in nodes {
        match node {
            Html::Words(words) => {
                if let Some(tone) = over {
                    tones.push((made.encode_utf16().count() as u32, words.encode_utf16().count() as u32, tone));
                }
                made.push_str(words);
            }
            Html::Tag(tag) if tag.name == "br" => made.push('\n'),
            Html::Tag(tag) if listed(DROPPED, &tag.name) => {}
            Html::Tag(tag) => raw(&tag.kids, tone(tag).or(over), made, tones),
        }
    }
}

fn read(html: &str, from: &From) -> Doc {
    let mut reader = Reader { from, links: Vec::new(), tables: 0 };
    let blocks = reader.blocks(&parsed(html), Style::default());
    Doc { blocks, links: reader.links }
}

/* ---- obraz ---- */

const TRIANGLE: &str = r#"<svg viewBox="0 0 10 10"><path fill="currentColor" stroke="none" d="M0 .5v9L8 5Z"/></svg>"#;
const YES: &str = r#"<svg viewBox="0 0 14 14"><path d="m3.6 7.4 2.3 2.4 4.5-5.4"/></svg>"#;

/// Gotowy element i odstępy nad nim i pod nim. Sąsiednie łączą się w jeden, większy.
struct Made(Node<Msg>, f32, f32);

struct Draw<'a> {
    kit: &'a Kit,
    inner: &'a mut Inner,
    doc: Rc<Doc>,
    branch: Option<String>,
    /// Numer kolejnego elementu: jego nazwa, dopóki treść jest ta sama.
    id: Id,
    next: usize,
}

/// Składa treść w kolumnę o szerokości `room`.
#[allow(clippy::too_many_arguments)]
pub fn text(cx: &mut Cx, kit: &Kit, inner: &mut Inner, id: Id, html: &str, from: &From, room: f32) -> Node<Msg> {
    let doc = inner.docs.entry(id).or_insert_with(|| Rc::new(read(html, from))).clone();
    let mut draw = Draw { kit, inner, doc: doc.clone(), branch: from.branch.clone(), id: id.of("text"), next: 0 };
    let look = Type { size: if kit.big { 14.0 } else { 13.0 }, ..Type::default() };
    draw.flow(cx, &doc.blocks, Type { line: look.size * 1.55, ..look }, room, 0).0.shrink(0.0)
}

impl Draw<'_> {
    fn count(&mut self) -> Id {
        self.next += 1;
        self.id.of(self.next)
    }

    fn flow(&mut self, cx: &mut Cx, blocks: &[Block], look: Type, room: f32, deep: usize) -> Made {
        let (mut kids, mut top, mut last) = (Vec::new(), 0.0, 0.0);
        for block in blocks {
            let Made(node, above, below) = self.block(cx, block, look, room, deep);
            if kids.is_empty() {
                top = above;
                kids.push(node);
            } else {
                kids.push(node.margin(Edges { t: above.max(last), ..Edges::default() }));
            }
            last = below;
        }
        Made(column(kids).align(Side::Stretch), top, last)
    }

    fn block(&mut self, cx: &mut Cx, block: &Block, look: Type, room: f32, deep: usize) -> Made {
        let theme = self.kit.theme.clone();
        match block {
            Block::Words(line, gap) => Made(self.line(cx, line, look, room), 0.0, if *gap { 10.0 } else { 0.0 }),
            Block::Head(level, line) => {
                let size = match level { 1 if self.kit.big => 22.0, 1 => 20.0, 2 => 17.0, _ => 15.0 };
                let look = Type { size, weight: 600, face: Face::Display, line: size * 1.35, ..Type::default() };
                Made(self.line(cx, line, look, room).ink(theme.text).role(Role::Heading, ""), 18.0, 8.0)
            }
            Block::List { start, items } => {
                let mut below: f32 = 0.0;
                let mut kids = Vec::new();
                for (at, item) in items.iter().enumerate() {
                    let Made(node, above, after) = self.flow(cx, item, look, room - 22.0, deep + 1);
                    let sign = match start {
                        Some(start) => {
                            let number = format!("{}. ", start + at as i64);
                            let wide = cx.words().width(&number, look).round();
                            words(number).typed(look).shrink(0.0).at(22.0 - wide, 0.0)
                        }
                        None => {
                            let (left, side) = if deep == 1 { (4.0, 7.0) } else { (5.0, 5.0) };
                            let dot = blank().size(side, side).at(left, ((look.height() - side) / 2.0).round());
                            match deep { 0 => dot.round(2.5).fill(cx.ink), 1 => dot.round(3.5).edge(1.0, cx.ink), _ => dot.fill(cx.ink) }
                        }
                    };
                    let gap = if at == 0 { 0.0 } else { above.max(below) };
                    kids.push(column([node, sign]).align(Side::Stretch).min_h(look.height()).pad(Edges { l: 22.0, ..Edges::default() }).margin(Edges { t: gap, ..Edges::default() }));
                    below = after;
                }
                Made(column(kids).align(Side::Stretch), 0.0, below.max(10.0))
            }
            Block::Quote(blocks) => {
                let Made(node, top, below) = self.flow(cx, blocks, look, room - 15.0, deep);
                let line = blank().w(3.0).fill(theme.edge).place(At { l: Some(0.0), t: Some(0.0), b: Some(0.0), r: None });
                Made(column([node, line]).align(Side::Stretch).pad(Edges { l: 15.0, ..Edges::default() }).ink(theme.muted), top, below.max(10.0))
            }
            Block::Alert(kind, blocks) => {
                let tone = match kind.as_str() { "tip" => theme.good, "important" => theme.glow_violet, "warning" => theme.sun, "caution" => theme.danger, _ => theme.accent };
                let mut kids = Vec::new();
                let rest = match blocks.first() {
                    Some(Block::Words(title, _)) => {
                        kids.push(self.line(cx, title, Type { weight: 600, ..look }, room - 26.0).ink(tone).margin(Edges { b: 4.0, ..Edges::default() }));
                        &blocks[1..]
                    }
                    _ => blocks,
                };
                kids.push(self.flow(cx, rest, look, room - 26.0, deep).0);
                Made(column(kids).align(Side::Stretch).pad(Edges::sides(9.0, 13.0)).round(10.0).fill(tone.fade(0.09)).edge(1.0, tone.fade(0.4)), 0.0, 10.0)
            }
            Block::Pre(words_in, tones) => {
                let id = self.count();
                let code = Type { size: 12.0, face: Face::Code, line: look.height(), ..Type::default() };
                let runs = tones.iter().map(|(from, len, tone)| Run { from: *from, len: *len, color: Some(tone.color(&theme)), italic: *tone == Tone::Note, ..Run::default() }).collect();
                let node = words(words_in).typed(code).lines(0).runs(runs);
                let wide = measure(&node, None, cx.words()).w.ceil() + 26.0;
                let node = across(cx, self.kit, self.inner, id, node.w((room - 26.0).max(wide - 26.0)).pad(Edges::sides(10.0, 13.0)), wide.max(room));
                Made(row([node]).round(10.0).fill(theme.shade).edge(1.0, theme.line).clip(), 0.0, 10.0)
            }
            Block::Table(rows) => Made(self.table(cx, rows, look, room, deep), 0.0, 10.0),
            Block::Details { title, open, blocks } => {
                let id = self.count();
                let before = self.next;
                let open = self.inner.open.get(&id).copied().unwrap_or(*open);
                let turned = 90.0 * cx.on(id.of("mark"), open, over(140.0, EASE));
                let name: String = title.0.iter().filter_map(|piece| match piece { Piece::Words(words, _) => Some(words.as_str()), _ => None }).collect();
                let head = self.line(cx, title, look, room - 15.0).flex();
                let head = row([icon(TRIANGLE, 10.0).mat(Mat::turn(turned)).margin(Edges { r: 5.0, ..Edges::default() }).shrink(0.0), head]).id(id).round(3.0).click(Msg::Toggle(id, !open)).role(Role::Switch(open), if name.is_empty() { "…" } else { &name });
                let mut kids = vec![head];
                let mut below = 10.0_f32;
                if open {
                    let Made(node, above, after) = self.flow(cx, blocks, look, room, deep);
                    kids.push(node.margin(Edges { t: above, ..Edges::default() }));
                    below = below.max(after);
                }
                // Zwinięcie nie może zmienić nazw tego, co stoi niżej.
                self.next = before + 10_000;
                Made(column(kids).align(Side::Stretch), 0.0, below)
            }
            Block::Deep(blocks) => {
                let Made(node, top, below) = self.flow(cx, blocks, look, room - 40.0, deep);
                Made(node.pad(Edges { l: 40.0, ..Edges::default() }), top, below)
            }
            Block::Rule => Made(blank().h(1.0).fill(theme.line).shrink(0.0), 16.0, 16.0),
        }
    }

    fn table(&mut self, cx: &mut Cx, rows: &[Vec<Cell>], look: Type, room: f32, deep: usize) -> Node<Msg> {
        const SIDE: f32 = 23.0; // zapas po bokach i jedna kreska
        let line = self.kit.theme.line;
        let many = rows.iter().map(|row| row.iter().map(|cell| cell.span).sum()).max().unwrap_or(1);
        let mut wide = vec![0.0_f32; many];
        let first = self.next;
        for row in rows {
            let mut at = 0;
            for cell in row {
                let node = self.flow(cx, &cell.blocks, look, 1e4, deep).0;
                let own = measure(&node, None, cx.words()).w.ceil() + SIDE;
                let there: f32 = wide[at..at + cell.span].iter().sum();
                wide[at..at + cell.span].iter_mut().for_each(|one| *one += (own - there).max(0.0) / cell.span as f32);
                at += cell.span;
            }
        }
        self.next = first;
        let all: f32 = wide.iter().sum();
        if all > room - 1.0 {
            // Każda kolumna oddaje tyle, ile ma ponad najwęższą.
            let least = SIDE + look.size;
            let spare = all - least * many as f32;
            let left = (room - 1.0 - least * many as f32).max(0.0);
            wide.iter_mut().for_each(|one| *one = if spare > 0.0 { least + (*one - least).max(0.0) * left / spare } else { (room - 1.0) / many as f32 });
        }
        let mut lines = Vec::new();
        for cells in rows {
            let mut at = 0;
            let mut kids = Vec::new();
            for cell in cells {
                let own: f32 = wide[at..at + cell.span].iter().sum();
                at += cell.span;
                let node = self.flow(cx, &cell.blocks, Type { align: cell.align, weight: if cell.head { 700 } else { look.weight }, ..look }, own - SIDE, deep).0;
                let node = if cell.align == Align::Start { node } else { node.w(own - SIDE) };
                // Sąsiednie komórki mają wspólną kreskę.
                kids.push(row([node]).w(own + 1.0).pad(Edges::sides(6.0, 12.0)).edge(1.0, line).margin(Edges { r: -1.0, ..Edges::default() }).shrink(0.0));
            }
            lines.push(row(kids).align(Side::Stretch).margin(Edges { b: -1.0, ..Edges::default() }));
        }
        column(lines).own(Side::Start).pad(Edges { r: 1.0, b: 1.0, ..Edges::default() })
    }

    /// Akapit. Same słowa to jeden napis, a z obrazkami staje się rzędem, który się zawija.
    fn line(&mut self, cx: &mut Cx, line: &Line, look: Type, room: f32) -> Node<Msg> {
        if let [Piece::Words(words, spans)] = &line.0[..] {
            return self.words(cx, words, spans, look, room);
        }
        let tick = |on: bool| {
            let theme = &self.kit.theme;
            let node = stack(on.then(|| icon(YES, 14.0).stroke(1.8).ink(theme.on_accent))).size(14.0, 14.0).round(4.0).margin(Edges::css(((look.height() - 14.0) / 2.0).round() + 1.0, 4.0, 0.0, 0.0)).shrink(0.0);
            if on { node.fill(theme.accent) } else { node.edge(1.5, theme.muted) }
        };
        if let [Piece::Tick(on), Piece::Words(words, spans)] = &line.0[..] {
            let sign = tick(*on);
            let cut = words.len() - words.trim_start().len();
            let spans: Vec<_> = spans.iter().map(|(from, len, style)| (from.saturating_sub(cut as u32), len - (cut as u32).saturating_sub(*from).min(*len), *style)).collect();
            let space = cx.words().width("a a", look) - cx.words().width("aa", look);
            let text = self.words(cx, words.trim_start(), &spans, look, room - 18.0 - space).margin(Edges { l: space, ..Edges::default() }).flex();
            return row([sign, text]).align(Side::Start);
        }
        let mut lines = vec![Vec::new()];
        for piece in &line.0 {
            let node = match piece {
                Piece::Tick(on) => Some(tick(*on)),
                Piece::Image(image) => self.image(image, look, room),
                Piece::Words(words, spans) => {
                    let mut from = 0;
                    for (at, part) in words.split('\n').enumerate() {
                        if at > 0 {
                            lines.push(Vec::new());
                        }
                        let len = part.encode_utf16().count() as u32;
                        let spans: Vec<_> = spans.iter().filter_map(|(a, long, style)| {
                            let (start, end) = ((*a).max(from), (a + long).min(from + len));
                            (start < end).then(|| (start - from, end - start, *style))
                        }).collect();
                        from += len + 1;
                        let node = if part.trim().is_empty() {
                            (!part.is_empty()).then(|| blank().w(look.size * 0.27))
                        } else {
                            Some(self.words(cx, part, &spans, look, room))
                        };
                        if let Some(line) = lines.last_mut() {
                            line.extend(node);
                        }
                    }
                    continue;
                }
            };
            if let Some(line) = lines.last_mut() {
                line.extend(node);
            }
        }
        column(lines.into_iter().map(|line| row(line).wrap().min_h(look.height()))).align(Side::Stretch)
    }

    fn click(&self, link: usize) -> (Msg, String) {
        let link = &self.doc.links[link];
        (match &link.go { Go::Look(look) => Msg::Go(look.clone()), Go::Open(url) => Msg::Open(url.clone()) }, link.tip.clone())
    }

    fn words(&mut self, cx: &mut Cx, given: &str, spans: &[(u32, u32, Style)], look: Type, room: f32) -> Node<Msg> {
        let theme = self.kit.theme.clone();
        let mut runs: Vec<Run> = Vec::new();
        for (from, len, style) in spans {
            if *style == Style::default() {
                continue;
            }
            let color: Option<Color> = if style.link.is_some() { Some(theme.accent) } else { style.tone.map(|tone| tone.color(&theme)) };
            runs.push(Run {
                from: *from, len: *len, color,
                weight: style.bold.then_some(700), italic: style.italic, strike: style.strike,
                code: style.code, back: style.code.then_some(theme.raised),
                size: if style.code { Some(12.0) } else { style.small.then_some(look.size * 0.83) },
                ..Run::default()
            });
        }
        let mut links = Vec::new();
        if spans.iter().any(|span| span.2.link.is_some()) {
            let block = cx.words().block(&Text { words: given.to_owned(), look, runs: runs.clone(), flow: Flow::Wrap }, Some(room));
            for same in spans.chunk_by(|a, b| a.2.link.is_some() && a.2.link == b.2.link) {
                let Some(link) = same[0].2.link else { continue };
                let (from, to) = (same[0].0, same[same.len() - 1].0 + same[same.len() - 1].1);
                let id = self.count();
                let places = block.range(from as usize, to as usize);
                let hovered = (0..places.len()).any(|at| cx.hovered(id.of(at)));
                if hovered {
                    runs.iter_mut().filter(|run| run.from >= from && run.from < to).for_each(|run| run.underline = true);
                }
                let (click, tip) = self.click(link);
                let name: String = String::from_utf16_lossy(&given.encode_utf16().skip(from as usize).take((to - from) as usize).collect::<Vec<_>>());
                links.extend(places.into_iter().enumerate().map(|(at, place)| {
                    let node = blank().id(id.of(at)).at(place.x, place.y).size(place.w, place.h).round(3.0).click(click.clone()).tip(tip.clone());
                    // Złamany odnośnik to wciąż jeden: klawiatura i czytnik widzą tylko jego początek.
                    if at == 0 { node.role(Role::Link, name.clone()) } else { node.skip() }
                }));
            }
        }
        let node = words(given).typed(look).lines(0).runs(runs);
        if links.is_empty() { node } else { column([node]).align(Side::Stretch).kids(links) }
    }

    fn image(&mut self, image: &Image, look: Type, room: f32) -> Option<Node<Msg>> {
        let id = self.count();
        let found: Result<Picture, bool> = match &image.source {
            Source::Web(url) => match album::find(&Key::Face(url.clone())) {
                Found::Here(picture) => Ok(picture),
                Found::Soon => Err(true),
                Found::Missing => Err(false),
            },
            Source::Repo(path) => match self.inner.shot((path.clone(), self.branch.clone())) {
                Shot::Here(picture) => Ok(picture),
                Shot::Wanted | Shot::Asked => Err(true),
                Shot::Missing => Err(false),
            },
            Source::None => Err(false),
        };
        let node = match found {
            // Wysokość ze strony się nie liczy: obrazek zachowuje proporcje.
            Ok(here) => {
                let wide = image.w.unwrap_or(here.w as f32).min(room);
                picture(here.clone(), wide, wide * here.h as f32 / here.w.max(1) as f32).round(6.0).shrink(0.0).role(Role::Image, image.alt.clone())
            }
            Err(true) => {
                let (w, h) = image.w.zip(image.h)?;
                let wide = w.min(room);
                blank().size(wide, wide * h / w)
            }
            Err(false) if image.alt.is_empty() => return None,
            Err(false) => words(&image.alt).typed(look).lines(0).ink(self.kit.theme.muted),
        };
        Some(match image.link {
            Some(link) => {
                let (click, tip) = self.click(link);
                let name = if image.alt.is_empty() { tip.clone() } else { image.alt.clone() };
                node.id(id).click(click).tip(tip).role(Role::Link, name)
            }
            None => node,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from() -> From {
        From { repo: "acme/panel".into(), path: "docs/start.md".into(), branch: Some("main".into()) }
    }
    fn blocks(html: &str) -> Vec<Block> {
        read(html, &from()).blocks
    }
    fn said(line: &Line) -> String {
        line.0.iter().map(|piece| match piece { Piece::Words(words, _) => words.as_str(), Piece::Tick(true) => "[x]", Piece::Tick(false) => "[ ]", Piece::Image(_) => "[img]" }).collect()
    }
    fn paragraph(html: &str) -> String {
        blocks(html).iter().map(|block| match block { Block::Words(line, _) | Block::Head(_, line) => said(line), other => format!("{other:?}") }).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn only_known_tags_are_taken() {
        assert_eq!(paragraph("<p>Ala  ma\n kota</p><script>alert('<p>x</p>')</script><style>p{}</style><svg><path/></svg>ok"), "Ala ma kota|ok");
        assert_eq!(paragraph("<p>a < b &amp;&lt; &#39;c&#x27; &nieznane; <!-- nie --><marquee>d</marquee>"), "a < b &< 'c' &nieznane; d");
        assert_eq!(paragraph("<h2><a href=\"#x\"><svg></svg></a>Tytuł</h2><p>jeden<br>dwa</p><p>  </p>"), "Tytuł|jeden\ndwa");
        assert_eq!(paragraph("<p>jeden<p>dwa<div>trzy</div>"), "jeden|dwa|trzy");
        assert_eq!(paragraph(&"<div>".repeat(5000)), "");
        assert_eq!(paragraph("<a =\"x\" =y><b"), "");
        assert_eq!(paragraph("ż<ż>ó"), "ż<ż>ó");
    }

    #[test]
    fn links_lead_to_our_own_window_when_they_can() {
        let look = |url: &str| inside(url);
        assert_eq!(look("https://github.com/acme/panel"), Some(Look::files("acme/panel", None, "")));
        assert_eq!(look("https://github.com/acme/panel/pull/41#issuecomment-1"), Some(Look::Pull { repo: "acme/panel".into(), number: 41 }));
        assert_eq!(look("https://github.com/acme/panel/issues/7?x=1"), Some(Look::Issue { repo: "acme/panel".into(), number: 7 }));
        assert_eq!(look("https://github.com/acme/panel/actions/runs/123/job/4"), Some(Look::Run { repo: "acme/panel".into(), id: 123 }));
        assert_eq!(look("https://github.com/acme/panel/commit/0123abc"), Some(Look::Commit { repo: "acme/panel".into(), sha: "0123abc".into() }));
        assert!(matches!(look("https://github.com/acme/panel/blob/main/a%20b/c.rs"), Some(Look::Files { branch: Some(branch), path, url: Some(_), .. }) if branch == "main" && path == "a b/c.rs"));
        for other in ["https://github.com/settings/tokens", "https://github.com/acme", "https://github.com@evil.example/acme/panel", "https://example.com/acme/panel", "https://github.com/acme/panel/wiki", "https://github.com/acme/panel/commit/xyz"] {
            assert_eq!(look(other), None, "{other}");
        }
        let go = |href: &str| link(href, &from()).map(|link| (link.tip, matches!(link.go, Go::Look(_))));
        assert_eq!(go("http://example.com"), Some(("https://example.com/".into(), false)));
        assert_eq!(go("/acme/site"), Some(("https://github.com/acme/site".into(), true)));
        assert_eq!(go("../src/main.rs#L3"), Some(("src/main.rs".into(), true)));
        assert_eq!(go("dalej.md"), Some(("docs/dalej.md".into(), true)));
        assert_eq!((go("../../../x"), go("javascript:alert(1)"), go("#kotwica"), go("mailto:a@b.c")), (None, None, None, None));
    }

    #[test]
    fn pictures_come_only_from_github() {
        let source = |src: &str| match &blocks(&format!("<img src=\"{src}\" alt=\"a\" width=\"50%\" height=\"3000\">"))[..] {
            [Block::Words(line, _)] => match &line.0[..] { [Piece::Image(image)] => { assert_eq!((image.w, image.h), (None, Some(2000.0))); image.source.clone() } other => panic!("{other:?}") },
            other => panic!("{other:?}"),
        };
        assert_eq!(source("https://camo.githubusercontent.com/x"), Source::Web("https://camo.githubusercontent.com/x".into()));
        assert_eq!(source("../img/a%20b.png?raw=true"), Source::Repo("img/a b.png".into()));
        assert_eq!(source("https://github.com/acme/panel/raw/main/img/a.png"), Source::Repo("img/a.png".into()));
        for other in ["https://github.com/other/panel/raw/main/a.png", "https://evil.example/a.png", "https://githubusercontent.com.evil.example/a", "http://camo.githubusercontent.com/x", "data:image/png;base64,xx", ""] {
            assert_eq!(source(other), Source::None, "{other}");
        }
    }

    #[test]
    fn lists_tables_code_and_notes_keep_their_shape() {
        let list = blocks("<ol start=\"3\"><li><p>a</p></li><li>b<ul><li><input type=\"checkbox\" checked> c<li>d</ul></li></ol>");
        let [Block::List { start: Some(3), items }] = &list[..] else { panic!("{list:?}") };
        let Block::List { start: None, items: inner } = &items[1][1] else { panic!("{items:?}") };
        assert!(inner.len() == 2 && matches!(&inner[0][0], Block::Words(line, false) if said(line) == "[x] c"));
        let table = blocks("<table><thead><tr><th>A<th align=\"right\">B</tr></thead><tbody><tr><td colspan=\"2\">c</td></tr></tbody></table>");
        let [Block::Table(rows)] = &table[..] else { panic!("{table:?}") };
        assert_eq!((rows.len(), rows[0][1].align, rows[0][0].head, rows[1][0].span), (2, Align::End, true, 2));
        let code = blocks("<pre>\n<span class=\"pl-k\">let</span> x = <span class=\"pl-s\"><span class=\"pl-pds\">\"</span>a\"</span>;\n</pre>");
        assert_eq!(code, [Block::Pre("let x = \"a\";".into(), vec![(0, 3, Tone::Key), (8, 1, Tone::Text), (9, 2, Tone::Text)])]);
        assert!(matches!(&blocks("<div class=\"markdown-alert markdown-alert-tip x\"><p class=\"markdown-alert-title\">Tip</p><p>a</p></div>")[..], [Block::Alert(kind, inside)] if kind == "tip" && inside.len() == 2));
        assert!(matches!(&blocks("<details><summary>Więcej</summary><p>a</p>b</details>")[..], [Block::Details { title, open: false, blocks }] if said(title) == "Więcej" && blocks.len() == 2));
        assert_eq!(resolve("a/b.md", "/c/./d"), Some("c/d".into()));
    }

    #[test]
    fn tables_inside_tables_stop_multiplying() {
        fn deep(blocks: &[Block]) -> usize {
            blocks.iter().map(|block| match block { Block::Table(rows) => 1 + rows.iter().flatten().map(|cell| deep(&cell.blocks)).max().unwrap_or(0), _ => 0 }).max().unwrap_or(0)
        }
        let made = blocks(&format!("{}środek", "<table><tr><td>obok</td><td>".repeat(20)));
        assert_eq!(deep(&made), TABLES);
        let whole = format!("{made:?}");
        assert!(whole.contains("środek") && whole.matches("obok").count() == 20, "treść zostaje");
        assert_eq!(deep(&blocks(&"<table><tr><td>a</td></tr></table>".repeat(9))), 1, "tabele obok siebie się nie liczą");
    }
}
