//! Lista powiadomień po programach: co na niej stoi, co właśnie wjeżdża albo odjeżdża i jak wygląda.

use super::{said::{exact, moment}, Msg, Stop};
use crate::{
    album::{find, Key},
    theme::{self, Theme},
    time::Local,
};
use canvas::{
    curve::{over, Curve, EASE, PLAIN},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, icon, picture, row, stack, text, Id, Kind, Node, Pack, Place, Role, Side},
    stage::Cx,
};
use serde::Deserialize;
use words::{pick, say};

const CROSS: &str = r#"<svg viewBox="0 0 20 20"><path d="m6 6 8 8M14 6l-8 8"/></svg>"#;
const ARROW: &str = r#"<svg viewBox="0 0 20 20"><path d="m5.500 8 4.500 4.500L14.500 8"/></svg>"#;
const FADE: Curve = Curve::Bezier(0.42, 0.0, 1.0, 1.0);
const COMES: f64 = 260.0;
/// Tyle wierszy treści widać, zanim ktoś ją rozwinie.
const ROWS: u32 = 3;
const LINE: f32 = 13.0 * 1.45;

/* ---- co mówi program ---- */

// Treść jest cudza i prywatna, więc te typy celowo nie mają `Debug`: nie da się ich przez pomyłkę wypisać w dzienniku.

/// Wpis z powiadomieniem.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: u32,
    /// Kiedy przyszło, w milisekundach od 1970 roku.
    pub when: i64,
    pub title: String,
    pub text: String,
    /// Przyszło, odkąd ostatnio ktoś tu zajrzał.
    pub fresh: bool,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Skąd wziąć ikonę i co otworzyć. Bez niego kliknięcie niczego nie robi.
    pub target: Option<String>,
    pub notes: Vec<Note>,
}

/* ---- ruch ---- */

/// Rzecz na liście wjeżdża, stoi albo odjeżdża. Zegar rusza dopiero z pierwszą narysowaną klatką.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Here,
    Comes,
    /// `away`: zniknęła naprawdę, więc odjeżdża w bok, a nie tylko się zwija.
    Goes { away: bool, wait: f64 },
}

#[derive(Clone, Copy)]
struct Life {
    way: Way,
    start: Option<f64>,
}

impl Life {
    fn new(comes: bool) -> Life {
        Life { way: if comes { Way::Comes } else { Way::Here }, start: None }
    }
    fn goes(&self) -> bool {
        matches!(self.way, Way::Goes { .. })
    }
    fn send(&mut self, away: bool, wait: f64) {
        *self = Life { way: Way::Goes { away, wait }, start: None };
    }
    /// Element z odstępem `below` pod spodem, w takim miejscu swojego ruchu, w jakim teraz jest. Gdy już odjechał, nie ma go wcale.
    fn wrap(&mut self, cx: &mut Cx, node: Node<Msg>, wide: f32, below: f32) -> Option<Node<Msg>> {
        let t = cx.now - *self.start.get_or_insert(cx.now);
        let under = |by: f32| Edges { b: by, ..Edges::default() };
        let part = |from: f64, ms: f64| ((t - from) / ms).clamp(0.0, 1.0) as f32;
        let (shown, mat, high) = match self.way {
            Way::Comes if t < COMES && !cx.still => {
                let near = EASE.at(part(0.0, COMES));
                (near, Mat::scale(0.98 + 0.02 * near, 0.98 + 0.02 * near).then(&Mat::shift(0.0, -6.0 * (1.0 - near))), near)
            }
            Way::Goes { away, wait } => {
                let from = wait + if away { 110.0 } else { 0.0 };
                if t >= from + 230.0 || cx.still {
                    return None;
                }
                let gone = FADE.at(part(wait, if away { 170.0 } else { 130.0 }));
                (1.0 - gone, Mat::shift(if away { 36.0 * gone } else { 0.0 }, 0.0), 1.0 - EASE.at(part(from, 230.0)))
            }
            _ => {
                self.way = Way::Here;
                return Some(node.margin(under(below)));
            }
        };
        cx.soon();
        let size = measure(&node, Some(wide), cx.words()).h;
        let node = if self.goes() { node.off() } else { node };
        let below = if self.goes() { below * high } else { below };
        Some(column([node]).h(size * high).clip().opacity(shown.max(0.01)).mat(mat).layer().margin(under(below)))
    }
}

/// Uzgadnia listę z tym, co ma na niej być. Odjeżdżające zostają na swoich miejscach, dopóki nie znikną.
fn merge<T, K: PartialEq>(list: &mut Vec<T>, wanted: &[K], key: impl Fn(&T) -> Option<K>, mut make: impl FnMut(usize) -> T) {
    let mut old: Vec<Option<T>> = std::mem::take(list).into_iter().map(Some).collect();
    let mut at = 0;
    for (i, want) in wanted.iter().enumerate() {
        let found = (0..old.len()).find(|j| old[*j].as_ref().is_some_and(|one| key(one).as_ref() == Some(want)));
        let end = found.unwrap_or(old.len());
        while at < end && old[at].as_ref().is_none_or(|one| key(one).is_none()) {
            list.extend(old[at].take());
            at += 1;
        }
        list.push(found.and_then(|j| old[j].take()).unwrap_or_else(|| make(i)));
    }
    list.extend(old.into_iter().flatten().filter(|one| key(one).is_none()));
}

/* ---- lista ---- */

struct Slip {
    /// Numer na liście: ten sam wpis może wrócić, zanim jego poprzednik odjedzie.
    n: usize,
    note: Note,
    whole: bool,
    life: Life,
}

struct Batch {
    n: usize,
    group: Group,
    slips: Vec<Slip>,
    wide: bool,
    life: Life,
}

#[derive(Default)]
pub struct List {
    packs: Vec<Batch>,
    next: usize,
}

impl List {
    /// Nic na niej nie ma, także odjeżdżającego.
    pub fn is_empty(&self) -> bool {
        self.packs.is_empty()
    }
    /// Każde otwarcie zaczyna od przeglądu.
    pub fn fold(&mut self) {
        for pack in &mut self.packs {
            pack.wide = false;
            pack.slips.iter_mut().for_each(|slip| slip.whole = false);
        }
    }

    pub fn settle(&mut self, groups: &[Group], moving: bool) {
        let mut late = 0;
        for pack in self.packs.iter_mut().filter(|pack| !pack.life.goes()) {
            if !groups.iter().any(|group| group.id == pack.group.id) {
                pack.life.send(true, late.min(6) as f64 * 35.0);
                late += 1;
            }
        }
        if !moving {
            self.packs.retain(|pack| !pack.life.goes());
        }
        let ids: Vec<_> = groups.iter().map(|group| group.id.clone()).collect();
        let next = &mut self.next;
        let mut number = || {
            *next += 1;
            *next
        };
        let mut fresh = Vec::new();
        merge(&mut self.packs, &ids, |pack| (!pack.life.goes()).then(|| pack.group.id.clone()), |i| {
            let n = number();
            fresh.push(n);
            Batch { n, group: groups[i].clone(), slips: Vec::new(), wide: false, life: Life::new(moving) }
        });
        for pack in self.packs.iter_mut().filter(|pack| !pack.life.goes()) {
            pack.group = groups.iter().find(|group| group.id == pack.group.id).expect("jest na liście").clone();
            let notes = &pack.group.notes;
            pack.wide &= notes.len() > 1;
            let seen = &notes[..if pack.wide { notes.len() } else { notes.len().min(1) }];
            let ids: Vec<_> = seen.iter().map(|note| note.id).collect();
            for (late, slip) in pack.slips.iter_mut().filter(|slip| !slip.life.goes() && !ids.contains(&slip.note.id)).enumerate() {
                slip.life.send(!notes.iter().any(|note| note.id == slip.note.id), late.min(6) as f64 * 22.0);
            }
            if !moving {
                pack.slips.retain(|slip| !slip.life.goes());
            }
            // Nowa grupa wjeżdża cała, więc jej wpisy już osobno nie muszą.
            let comes = moving && !fresh.contains(&pack.n);
            merge(&mut pack.slips, &ids, |slip| (!slip.life.goes()).then_some(slip.note.id), |i| Slip { n: number(), note: seen[i].clone(), whole: false, life: Life::new(comes) });
            for slip in pack.slips.iter_mut().filter(|slip| !slip.life.goes()) {
                slip.note = seen.iter().find(|note| note.id == slip.note.id).expect("jest w grupie").clone();
            }
        }
    }

    /* ---- klawiatura ---- */

    fn here(&self) -> impl DoubleEndedIterator<Item = &Batch> {
        self.packs.iter().filter(|pack| !pack.life.goes())
    }
    /// Po czym chodzą strzałki: wpisy i to, co pod nimi rozwija resztę.
    pub fn stops(&self) -> Vec<Stop> {
        self.here().flat_map(|pack| {
            let slips = pack.slips.iter().filter(|slip| !slip.life.goes()).map(|slip| Stop::Note(slip.note.id));
            slips.chain((pack.group.notes.len() > 1).then(|| Stop::More(pack.group.id.clone())))
        }).collect()
    }
    pub fn neighbour(&self, from: &Stop, step: isize, without: &[u32]) -> Option<Stop> {
        let all = self.stops();
        let mut at = all.iter().position(|stop| stop == from)? as isize + step;
        while let Some(stop) = usize::try_from(at).ok().and_then(|at| all.get(at)) {
            if !matches!(stop, Stop::Note(id) if without.contains(id)) {
                return Some(stop.clone());
            }
            at += step;
        }
        None
    }
    /// Element okna, w którym stoi ten wpis albo guzik.
    pub fn spot(&self, stop: &Stop) -> Option<Id> {
        match stop {
            Stop::Note(id) => self.here().flat_map(|pack| &pack.slips).find(|slip| !slip.life.goes() && slip.note.id == *id).map(|slip| Id::from("note").of(slip.n)),
            Stop::More(group) => self.here().find(|pack| pack.group.id == *group).map(|pack| Id::from("more").of(pack.n)),
        }
    }
    /// Pierwszy wpis z tej grupy, o ile jest zwinięta: po usunięciu stanął tam następny.
    pub fn heir(&self, group: &str) -> Option<Stop> {
        let pack = self.here().find(|pack| pack.group.id == group).filter(|pack| !pack.wide)?;
        pack.slips.iter().find(|slip| !slip.life.goes()).map(|slip| Stop::Note(slip.note.id))
    }
    pub fn home(&self, id: u32) -> Option<&Group> {
        self.here().find(|pack| pack.group.notes.iter().any(|note| note.id == id)).map(|pack| &pack.group)
    }

    pub fn spread(&mut self, group: &str) {
        if let Some(pack) = self.packs.iter_mut().find(|pack| !pack.life.goes() && pack.group.id == group) {
            pack.wide = !pack.wide;
        }
    }
    pub fn unfold(&mut self, id: u32, whole: Option<bool>) {
        let slips = self.packs.iter_mut().filter(|pack| !pack.life.goes()).flat_map(|pack| &mut pack.slips);
        if let Some(slip) = slips.filter(|slip| !slip.life.goes()).find(|slip| slip.note.id == id) {
            slip.whole = whole.unwrap_or(!slip.whole);
        }
    }

    /* ---- wygląd ---- */

    /// `wide` to szerokość wpisu, `offset` to minuty względem czasu uniwersalnego w podanej chwili.
    pub fn node(&mut self, cx: &mut Cx, wide: f32, now: Local, offset: impl Fn(i64) -> i64) -> Vec<Node<Msg>> {
        let theme = theme::now();
        let mac = theme::look().mac_windows();

        let mut all = Vec::new();
        self.packs.retain_mut(|pack| {
            let mut cards = Vec::new();
            let last = pack.slips.last().map(|slip| slip.n);
            let opens = pack.group.target.is_some();
            pack.slips.retain_mut(|slip| {
                let node = slip.node(cx, &theme, mac, opens, wide, (now, Local::new(slip.note.when, offset(slip.note.when))));
                let node = slip.life.wrap(cx, node, wide, if last == Some(slip.n) { 0.0 } else { 6.0 });
                let stays = node.is_some();
                cards.extend(node);
                stays
            });
            let mut node = column([pack.header(cx, &theme)]).kids(cards);
            if pack.group.notes.len() > 1 {
                node = node.kid(pack.more(cx, &theme, mac));
            }
            let node = pack.life.wrap(cx, node, wide, 12.0);
            let stays = node.is_some();
            all.extend(node);
            stays
        });
        all
    }
}

/// Krzyżyk na kółku: pod wskaźnikiem jaśnieje i się obraca. `shown` to jego krycie.
fn cross(cx: &mut Cx, theme: &Theme, id: Id, shown: f32, name: &str, tip: &str, click: Msg) -> Node<Msg> {
    let hovered = cx.hovered(id);
    let near = hovered || cx.ringed(id);
    let lit = cx.on(id.of("lit"), near, over(140.0, PLAIN));
    let turn = 90.0 * cx.on(id.of("turn"), hovered, over(350.0, EASE));
    let node = stack([]).id(id).size(24.0, 24.0).round(12.0).click(click).role(Role::Button, name).tip(tip);
    // Niewidoczny nie potrzebuje warstwy, a kliknąć i tak się da.
    node.when(shown > 0.0, |node| node.kid(stack([icon(CROSS, 14.0).mat(Mat::turn(turn))]).size(24.0, 24.0).round(12.0).fill(theme.edge.fade(lit)).ink(theme.muted.mix(theme.text, lit)).opacity(shown).layer()))
}

/// Strzałka w dół, która po rozwinięciu patrzy w górę.
fn arrow(cx: &mut Cx, id: Id, up: bool, low: f32) -> Node<Msg> {
    let (size, low) = (cx.ease(id.of("flip"), if up { -1.0 } else { 1.0 }, over(300.0, EASE)), cx.ease(id.of("low"), low, over(300.0, EASE)));
    icon(ARROW, 14.0).mat(Mat::scale(1.0, size).then(&Mat::shift(0.0, low)))
}

impl Slip {
    fn node(&self, cx: &mut Cx, theme: &Theme, mac: bool, opens: bool, wide: f32, (now, when): (Local, Local)) -> Node<Msg> {
        let id = Id::from("note").of(self.n);
        let (note, hovered, round) = (&self.note, cx.hovered(id), if mac { 18.0 } else { 16.0 });
        let within = [id, id.of("cross"), id.of("fold")].into_iter().any(|id| cx.focused(id));
        let near = cx.on(id.of("near"), hovered || within, over(140.0, PLAIN));
        let (rest, lit) = if mac { (theme.raised, theme.edge) } else { (theme.shade, theme.raised) };
        let fill = cx.tint(id.of("fill"), if hovered && opens { lit } else { rest }, over(140.0, PLAIN));
        let title = if note.title.is_empty() { pick("Powiadomienie bez treści", "Notification without text") } else { &note.title };
        // Czas stoi na tej samej linii pisma co tytuł, a pod wskaźnikiem ustępuje krzyżykowi.
        let time = text(moment(when, now)).font(12.0, 400).tabular().ink(theme.muted).shrink(0.0).margin(Edges { t: 1.6, ..Edges::default() }).id(id.of("time")).role(Role::Text, "").tip(exact(when)).opacity((1.0 - near).max(0.001)); // czytnik ma go słyszeć także wtedy, gdy go nie widać
        let dot = blank().size(7.0, 7.0).round(3.5).fill(theme.accent).own(Side::Center).margin(Edges::css(1.0, -5.0, 0.0, 0.0));
        let head = row(note.fresh.then_some(dot)).kids([text(title).font(13.5, 600).lines(2).flex(), time]).gap(12.0).align(Side::Start);
        let mut node = column([head]).id(id).pad(Edges::css(10.0, 14.0, 11.0, 14.0)).round(round).fill(fill).when(mac, |node| node.shine(theme.shine));
        if !note.text.is_empty() {
            let body = |words: &str| text(words).line(LINE).lines(0).ink(theme.text.fade(0.82));
            let words = body(&note.text);
            let (rows, cut) = match &words.kind {
                Kind::Text(text) => {
                    let block = cx.words().block(text, Some(wide - 28.0));
                    // Wielokropek, który należy się po końcu akapitu, trzeba dopisać: Windows stawia go tylko w środku zdania.
                    let ends = note.text.match_indices('\n').take(ROWS as usize).map(|(at, _)| at);
                    let cut = ends.filter(|_| block.lines > ROWS).find(|at| (block.caret(note.text[..*at].encode_utf16().count()).y / LINE).round() as u32 == ROWS - 1);
                    (block.lines, cut)
                }
                _ => (0, None),
            };
            // Strzałka jest tylko tam, gdzie coś się nie mieści.
            let (long, whole) = (rows > ROWS, self.whole && rows > ROWS);
            let goal = if whole { rows } else { rows.min(ROWS) } as f32 * LINE;
            let high = cx.ease(id.of("high"), goal, over(240.0, EASE));
            let words = match cut {
                _ if whole => words,
                Some(at) => body(&format!("{}…", &note.text[..at])).lines(ROWS),
                None => words.lines(ROWS),
            };
            let words = if high == goal { words } else { column([words]).h(high).clip().layer() };
            node = node.kid(words.margin(Edges { t: 3.0, ..Edges::default() }).role(Role::Text, &*note.text));
            if long {
                let fold = id.of("fold");
                let near = cx.hovered(fold) || cx.ringed(fold);
                let lit = cx.on(fold.of("lit"), near, over(140.0, PLAIN));
                let name = if whole { pick("Zwiń", "Show less") } else { pick("Pokaż całość", "Show all of it") };
                node = node.kid(row([arrow(cx, fold, whole, 0.0)]).id(fold).h(20.0).pack(Pack::Center).margin(Edges::css(3.0, -8.0, -7.0, -8.0)).round(10.0).fill(theme.raised.fade(lit)).ink(theme.muted.mix(theme.text, lit)).click(Msg::Unfold(note.id)).role(Role::Button, name).tip(name).skip());
            }
        }
        let cross = cross(cx, theme, id.of("cross"), near, pick("Usuń powiadomienie", "Remove the notification"), pick("Usuń", "Remove"), Msg::Remove(vec![note.id]));
        node.kid(cross.place(Place { t: Some(7.0), r: Some(8.0), ..Place::default() })).click(Msg::Open(note.id)).role(Role::Item(false), title)
    }
}

impl Batch {
    fn name(&self) -> &str {
        if self.group.name.is_empty() { pick("Nieznany program", "Unknown app") } else { &self.group.name }
    }

    fn header(&self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let name = self.name();
        let seen = self.group.target.as_ref().and_then(|target| find(&Key::Icon(target.clone())).picture());
        let sign = match seen {
            Some(image) => picture(image, 18.0, 18.0),
            None => {
                let first = name.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
                stack([text(first).font(11.0, 600)]).size(18.0, 18.0).round(4.5).fill(theme.raised)
            }
        };
        let clear = say!("Wyczyść: {}", "Clear: {}", name);
        let cross = cross(cx, theme, Id::from("clear").of(self.n), 1.0, &clear, &clear, Msg::Remove(self.group.notes.iter().map(|note| note.id).collect()));
        row([sign.shrink(0.0), text(name).font(12.5, 600).ink(theme.muted).flex(), cross]).gap(8.0).pad(Edges::css(4.0, 4.0, 6.0, 6.0)).role(Role::Heading, name)
    }

    /// Wystaje spod karty jak następna w stosie.
    fn more(&self, cx: &mut Cx, theme: &Theme, mac: bool) -> Node<Msg> {
        let id = Id::from("more").of(self.n);
        let hovered = cx.hovered(id);
        let lit = cx.on(id.of("lit"), hovered, over(140.0, PLAIN));
        let rest = self.group.notes.len() - 1;
        let words = if self.wide { pick("Pokaż mniej", "Show less").to_owned() } else { say!("jeszcze {}", "{} more", rest) };
        let fill = if mac { theme.raised.fade(0.6) } else { theme.shade.fade(0.7) };
        row([text(words.as_str()).font(12.0, 400), arrow(cx, id, self.wide, if hovered && !self.wide { 1.5 } else { 0.0 })]).id(id).gap(5.0).h(26.0).pack(Pack::Center).margin(Edges::css(2.0, 12.0, 0.0, 12.0)).corners([5.0, 5.0, 14.0, 14.0])
            .fill(fill.mix(theme.raised, lit)).ink(theme.muted.mix(theme.text, lit)).click(Msg::Spread(self.group.id.clone())).role(Role::Button, words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_that_leave_keep_their_places() {
        // Wielkie litery odjeżdżają.
        let run = |old: &str, wanted: &str| {
            let mut list: Vec<char> = old.chars().collect();
            let wanted: Vec<char> = wanted.chars().collect();
            merge(&mut list, &wanted, |one| one.is_lowercase().then_some(*one), |i| wanted[i]);
            list.into_iter().collect::<String>()
        };
        assert_eq!(run("Ab", "b"), "Ab");
        assert_eq!(run("A", "b"), "Ab", "następny staje za tym, który odjeżdża");
        assert_eq!(run("aBc", "ac"), "aBc");
        assert_eq!(run("abC", "xab"), "xabC");
        assert_eq!(run("ab", "ba"), "ba");
        assert_eq!(run("BC", ""), "BC");
    }
}
