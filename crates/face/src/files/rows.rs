//! Jak wyglądają listy: kafelki i karty Dockyard, ikony, wiersze, kolumny i galeria, nagłówki, zdanie na pustym miejscu i pasek.

use super::{
    art::{doc, fit, is_media, lift, lively, meter, pictured, shaded_fold, sign, Seen},
    data::*,
    drag::Target,
    list::{thumb, Pane, Roll, BAR, HEADS},
    words::*,
    Mode, Msg, Room, Window, NAMING,
};
use crate::theme::Theme;
use canvas::{
    color::{black, white, Color},
    curve::{over, BOTH, EASE, OUT, PLAIN},
    field::Style,
    geom::{Edges, Mat, Rect},
    node::{blank, column, icon, row, stack, text, Id, Len, Node, Pack, Place, Ring, Role, Side},
    stage::Cx,
    text::Align,
};
use std::rc::Rc;
use words::{pick, say};

/// Zanim ktoś przewinie, wczytują się obrazki tuż obok.
const SPARE: f32 = 400.0;

/// Kolory, których nie ma w motywie.
#[derive(Clone, Copy)]
pub(super) struct Paint {
    pub soft: Color,
    pub pill: Color,
    pub pane: Color,
    pub over: Color,
    pub picked: Color,
    pub faint: Color,
}

impl Paint {
    pub fn new(theme: &Theme) -> Self {
        let (soft, pill, pane) = if theme.light { (black(0.1), black(0.06), white(0.58)) } else { (white(0.14), white(0.08), canvas::color::rgb(0x101013).alpha(0.52)) };
        Paint { soft, pill, pane, over: theme.accent.fade(0.38), picked: theme.accent.fade(0.24), faint: theme.raised.fade(0.6) }
    }
}

/// Mały szary napis.
pub(super) fn small<M>(words: impl Into<String>, theme: &Theme) -> Node<M> {
    text(words).font(12.0, 400).ink(theme.muted)
}

/// Co jest z pozycją na liście.
struct State {
    id: Id,
    hot: bool,
    chosen: bool,
    past: bool,
    over: bool,
    /// Wycięta albo ukryta: obrazek jest przygaszony.
    faint: bool,
    cut: bool,
    low: bool,
}

/// Obrazek z pudełkiem: ile miejsca ma i kto się w nim rusza.
fn moving<M>(node: Node<M>, far: f32, lift: f32, scale: f32) -> Node<M> {
    node.mat(Mat::scale(1.0 + scale * far, 1.0 + scale * far).then(&Mat::shift(0.0, -lift * far)))
}

impl Window {
    pub(super) fn lists(&mut self, room: &Room, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let paint = Paint::new(theme);
        let kind = self.mode();
        let list = std::mem::take(&mut self.panes.list);
        let turn = self.panes.turn;
        let come = cx.enter(("lists", turn), 0.0, 1.0, over(140.0, OUT));
        let mut kids: Vec<Node<Msg>> = Vec::new();
        for pane in &list {
            if pane.whole.right() > room.main.x && pane.whole.x < room.main.right() {
                self.pane(pane, kind, theme, &paint, cx, &mut kids);
            }
        }
        if let Some(see) = self.panes.see {
            let node = self.see(kind, see, theme, cx);
            kids.extend(node);
        }
        self.panes.list = list;
        let main = room.main;
        let kids = kids.into_iter().map(|kid| moved(kid, -main.x, -main.y));
        let mut node = stack(kids).id("main").at(main.x, main.y).size(main.w, main.h).clip().layer().opacity(come.max(0.01)); // niewidoczna zgubiłaby klawiaturę
        if self.panes.wide > main.w + 0.5 && kind == Mode::Columns {
            let wide = thumb(main.w, self.panes.wide);
            let left = (main.w - wide) * (self.panes.at / (self.panes.wide - main.w)).clamp(0.0, 1.0);
            node = node.kid(bar(cx, "across-bar".into(), theme, true, wide).at(left, main.h - BAR).drag(Msg::Across));
        }
        node
    }

    fn pane(&mut self, pane: &Pane, kind: Mode, theme: &Theme, paint: &Paint, cx: &mut Cx, out: &mut Vec<Node<Msg>>) {
        let (area, path) = (pane.area, pane.path.clone());
        let hunting = self.find.is_some() && same(&path, &self.path);
        let wrong = if hunting { self.find.as_ref().and_then(|find| find.trouble.clone()) } else { self.trouble(&path).map(str::to_owned) };
        let shift = if pane.plan.wide { (-pane.at, 0.0) } else { (0.0, -pane.at) };
        let mut kids: Vec<Node<Msg>> = Vec::new();
        if wrong.is_none() {
            for row in pane.rows(0.0) {
                if let Some(title) = &row.title {
                    kids.push(text(title.as_str()).font(12.0, 600).ink(theme.muted).at(14.0, row.at + 7.0 + shift.1).role(Role::Heading, title.as_str()));
                    continue;
                }
                for at in row.from..row.to {
                    let place = pane.plan.rects[at].0.shift(shift.0, shift.1);
                    kids.push(self.item(pane, kind, &pane.entries[at], place, theme, paint, cx));
                }
            }
            // To, co zaraz wjedzie na ekran, wczytuje się wcześniej.
            let near: Vec<usize> = pane.rows((pane.view() / 2.0).min(SPARE)).filter(|row| row.title.is_none() && (row.at + row.size < pane.at || row.at > pane.at + pane.view())).flat_map(|row| row.from..row.to).collect();
            for at in near {
                self.seen(&pane.entries[at], sizes(kind, &pane.entries[at]), None, cx.scale);
            }
        }
        if let Some(r) = self.lasso_box(pane) {
            let all = canvas::geom::rect(0.0, 0.0, if pane.plan.wide { pane.plan.length } else { area.w }, if pane.plan.wide { area.h } else { pane.plan.length.max(area.h) });
            let r = r.cut(&all).shift(shift.0, shift.1);
            kids.push(blank().at(r.x, r.y).size(r.w, r.h).round(6.0).fill(theme.accent.fade(0.18)).edge(1.0, theme.accent.fade(0.7)).layer());
        }
        let name = match &self.find {
            Some(find) => say!("Wyniki szukania: {}", "Search results: {}", find.query),
            None => self.listing(&path).map_or_else(|| path.to_string(), |listing| listing.name.clone()),
        };
        let over = self.target == Some(Target::Pane(path.to_string()));
        let (blank_view, wheel_view, context_view) = (path.clone(), path.clone(), path.clone());
        let mut list = stack(kids).id(pane.id()).at(area.x, area.y).size(area.w, area.h).clip()
            .drag(move |drag| Msg::Blank(blank_view.clone(), drag)).context(Msg::BlankContext(context_view)).wheel(move |by| Msg::Roll(wheel_view.clone(), Roll::Turn(by)));
        if over {
            list = list.kid(blank().over().round(theme.radius).edge(2.0, theme.accent.fade(0.6)).layer());
        }
        if pane.far() > 0.5 {
            let (seen, all) = (pane.view(), pane.plan.length);
            let long = thumb(seen, all);
            let at = (seen - long) * (pane.at / pane.far()).clamp(0.0, 1.0);
            let view = path.clone();
            let id = pane.id().of("bar");
            let node = bar(cx, id, theme, pane.plan.wide, long).drag(move |drag| Msg::Roll(view.clone(), Roll::Bar(drag))).layer();
            list = list.kid(if pane.plan.wide { node.at(at, area.h - BAR) } else { node.at(area.w - BAR, at) });
        }
        // Zdanie zamiast listy: wczytywanie, kłopot albo pusty folder.
        if wrong.is_some() || pane.entries.is_empty() {
            list = list.kid(self.note(&path, hunting, wrong, area, theme, cx));
        }
        if same(&path, &self.path) {
            // Klawiaturę ma lista, a nie jej pozycje; obwódka jest na tej, na której stoi.
            out.push(blank().id(super::LIST).at(area.x, area.y).size(area.w, area.h).ring(Ring::Off).click(Msg::Nothing).role(Role::Item(false), name));
        }
        out.push(list);
        if kind == Mode::List {
            out.push(self.heads(pane, theme, cx));
        }
        if kind == Mode::Columns {
            out.push(blank().at(pane.whole.right() - 1.0, area.y).size(1.0, area.h).fill(theme.line));
        }
        if kind == Mode::Gallery {
            out.push(blank().at(area.x, area.y - 1.0).size(area.w, 1.0).fill(theme.line));
        }
    }

    fn note(&self, path: &str, hunting: bool, wrong: Option<String>, area: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let (words, button): (String, Option<(&str, Msg)>) = match wrong {
            Some(wrong) if hunting => (wrong, Some((pick("Wróć wyżej", "Go up"), Msg::Climb))),
            Some(wrong) if path == COMPUTER => (wrong, Some((pick("Spróbuj ponownie", "Try again"), Msg::Again(path.into())))),
            Some(wrong) => (wrong, Some((pick("Wróć wyżej", "Go up"), Msg::Climb))),
            None if hunting => (if self.find.as_ref().is_some_and(|find| find.done) { pick("Nic takiego tu nie ma.", "Nothing like that is here.") } else { pick("Szukam…", "Searching…") }.into(), None),
            None => match self.listing(path) {
                None => (pick("Wczytuję…", "Loading…").into(), None),
                Some(listing) if !listing.entries.is_empty() => (pick("Są tu tylko ukryte pliki.", "There are only hidden files here.").into(), None),
                Some(_) => (Self::empty_words(path).into(), None),
            },
        };
        let id = Id::from("note").of(path);
        let come = cx.enter(id.of(&words), 0.0, 1.0, over(200.0, PLAIN).after(120.0));
        column([text(words.as_str()).lines(0).text_align(Align::Center).ink(theme.muted).max_w((area.w - 60.0).clamp(60.0, 330.0)).role(Role::Text, words.as_str())])
            .with(button, |node, (name, act)| node.kid(primary(cx, id.of("button"), name, 38.0, theme, 1.0).click(act)))
            .align(Side::Center).pack(Pack::Center).gap(14.0).pad(Edges::css(20.0, 30.0, 60.0, 30.0)).over().opacity(come).layer()
    }

    /// Nagłówki listy: kliknięcie układa po tej kolumnie, drugie odwraca kolejność.
    fn heads(&self, pane: &Pane, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let (sort, down) = self.order_of(&self.path);
        let placed = pane.entries.first().is_some_and(|entry| entry.place.is_some());
        let drives = self.is_drives();
        let names = [(Sort::Name, pick("Nazwa", "Name")), (Sort::Changed, if drives { pick("Wolne miejsce", "Free space") } else { pick("Data", "Date") }), (Sort::Kind, if placed { pick("Miejsce", "Place") } else { pick("Rodzaj", "Type") }), (Sort::Size, pick("Rozmiar", "Size"))];
        let w = pane.whole.w;
        let mut line = stack([blank().at(0.0, HEADS - 1.0).size(w, 1.0).fill(theme.line)]).at(pane.whole.x, pane.whole.y).size(w, HEADS);
        for ((sort_by, name), (x, wide)) in names.into_iter().zip(table(w, 56.0, w - 76.0)) {
            if wide <= 0.0 {
                continue;
            }
            let id = Id::from("head").of(sort_by as usize);
            let sorts = sort == Some(sort_by) && !drives; // dyski stoją zawsze po literach
            let off = drives || (sort_by == Sort::Kind && placed);
            let hot = cx.hovered(id) && !off;
            let ink = if hot || sorts { theme.text } else { theme.muted };
            let mut head = row([text(name).font(12.0, if sorts { 600 } else { 400 })]).id(id).h(26.0).pad(Edges::sides(0.0, 8.0)).gap(6.0).round(7.0).ink(ink).max_w(wide + 16.0);
            if sorts {
                head = head.kid(icon(ARROW, 8.0).when(down, |node| node.mat(Mat::scale(1.0, -1.0))));
            }
            let said = if sorts { format!("{name}, {}", if down { pick("malejąco", "descending") } else { pick("rosnąco", "ascending") }) } else { name.to_owned() };
            head = head.when(hot, |node| node.fill(theme.raised)).when(!off, |node| node.click(Msg::Order(sort_by)).role(Role::Button, said));
            let right = sort_by == Sort::Size;
            line = line.kid(row([head]).pack(if right { Pack::End } else { Pack::Start }).at(x - 8.0, 2.0).size(wide + 16.0, 26.0));
        }
        line
    }

    /* ---- pozycje ---- */

    #[allow(clippy::too_many_arguments)]
    fn item(&mut self, pane: &Pane, kind: Mode, entry: &Rc<Entry>, r: Rect, theme: &Theme, paint: &Paint, cx: &mut Cx) -> Node<Msg> {
        let view = &pane.path;
        let id = item(view, &entry.path);
        let mine = same(view, &self.path);
        // Zostaje dyskiem także w kolumnie, gdy otwarty jest już folder na nim.
        let drive = (entry.folder && entry.path.len() == 3).then(|| self.drive_of(&entry.path).cloned()).flatten();
        let chosen = mine && self.choice.set.contains(&entry.path);
        let cut = self.cut.contains(&entry.path);
        let state = State {
            id, chosen, cut, hot: cx.hovered(id), past: pane.next.as_deref() == Some(&entry.path) && !chosen, over: matches!(&self.target, Some(Target::Item(at, path)) if *at == **view && *path == entry.path), faint: cut || entry.hidden,
            low: drive.as_ref().is_some_and(|drive| room_of(drive).low),
        };
        let tip = match (&drive, &entry.place) {
            (Some(drive), _) => room_of(drive).hint,
            (_, Some(place)) => format!("{}\n{place}", entry.name),
            _ => entry.name.clone(),
        };
        let seen = self.seen(entry, sizes(kind, entry), drive.as_ref(), cx.scale);
        let name = self.name(entry, mine, kind, &state, drive.as_ref(), theme, cx);
        let body = match kind {
            Mode::Grid if entry.folder => self.tile(entry, drive.as_ref(), seen, name, &state, theme, cx),
            Mode::Grid => self.card(entry, seen, name, &state, r, theme, cx),
            Mode::Icons => self.icons(drive.as_ref(), seen, name, &state, r, theme, cx),
            Mode::List => self.row(entry, drive.as_ref(), seen, name, &state, r.w, pane.whole.w, theme, cx),
            Mode::Columns => self.line(entry, seen, name, &state, theme, cx),
            Mode::Gallery => row([dimmed(gallery(seen, theme, cx.scale), &state)]).pack(Pack::Center),
        };
        let round = match kind {
            Mode::Grid => 14.0,
            Mode::Icons => 12.0,
            Mode::List if !self.mac => 10.0,
            Mode::Gallery => 10.0,
            _ => 7.0,
        };
        let rest = if kind == Mode::Grid && entry.folder { theme.raised } else { canvas::color::CLEAR };
        let solid = self.mac && matches!(kind, Mode::List) || kind == Mode::Columns;
        let fill = if state.over {
            paint.over
        } else if chosen {
            match kind {
                _ if solid => theme.accent,
                Mode::Icons | Mode::Gallery => paint.soft,
                _ => paint.picked,
            }
        } else if state.past {
            paint.soft
        } else if state.hot && kind == Mode::Grid && entry.folder {
            theme.raised.mix(theme.text, 0.05)
        } else if state.hot && kind != Mode::Icons {
            paint.faint
        } else {
            rest
        };
        let fill = if kind == Mode::Grid { cx.tint(id.of("fill"), fill, over(140.0, PLAIN)) } else { fill };
        let mut node = body.id(id).at(r.x, r.y).size(r.w, r.h).round(round).fill(fill).layer().ring(Ring::Off).role(Role::Item(chosen), entry.name.as_str()).skip().tip(tip);
        if solid && chosen {
            node = node.ink(theme.on_accent);
        }
        if mine && cx.ringed(super::LIST) && self.choice.cursor.as_ref() == Some(&entry.path) {
            node = node.kid(blank().over().round(round).edge(2.0, theme.focus));
        } else if kind == Mode::Gallery && chosen {
            node = node.edge(2.0, theme.accent);
        }
        let (a, b, c) = ((view.clone(), entry.clone()), (view.clone(), entry.clone()), (view.clone(), entry.clone()));
        node.drag(move |drag| Msg::Item(a.0.clone(), a.1.clone(), drag)).click(Msg::Click(b.0, b.1)).double(Msg::Double(entry.clone())).context(Msg::Context(c.0, c.1))
    }

    /// Nazwa albo pole, w które ktoś wpisuje nową.
    #[allow(clippy::too_many_arguments)]
    fn name(&mut self, entry: &Entry, mine: bool, kind: Mode, state: &State, drive: Option<&Drive>, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        if mine && kind != Mode::Gallery && self.naming.as_ref().is_some_and(|naming| naming.entry.path == entry.path) {
            let style = Style { select: theme.accent.fade(0.45), ..Style::default() };
            let field = self.field.node(cx, &style, Msg::Name).h(22.0).pad(Edges::sides(0.0, 6.0)).round(6.0).fill(theme.solid).ink(theme.text).ring(Ring::Outside(theme.accent));
            debug_assert!(self.field.id() == Id::from(NAMING));
            let node = row([field.flex()]).role(Role::Input, say!("Nowa nazwa: {}", "New name: {}", entry.name));
            let margin = match kind {
                Mode::Icons => Edges::css(-1.0, 0.0, -2.0, 0.0),
                _ => Edges::css(-2.2, 0.0, -2.2, -6.0),
            };
            let node = row([node.margin(margin).flex()]).w(Len::Part(1.0));
            // W kolumnie rozciągnęłoby się w dół.
            return if matches!(kind, Mode::Grid | Mode::Icons) { node } else { node.flex() };
        }
        let weight = if kind == Mode::Grid { 600 } else { 400 };
        let mut name = text(entry.name.as_str()).font(13.0, weight);
        if kind == Mode::Icons {
            name = name.lines(2).text_align(Align::Center);
        }
        let letter = drive.map(letter_of).filter(|letter| !letter.is_empty());
        row([name]).with(letter, |node, letter| node.kid(text(letter).font(11.0, 400).opacity(0.62).margin(Edges::css(0.0, 0.0, 0.0, 7.0)))).id(state.id.of("name")).opacity(if state.cut { 0.6 } else { 1.0 })
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(&mut self, entry: &Rc<Entry>, drive: Option<&Drive>, seen: Seen, name: Node<Msg>, state: &State, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let far = lift(cx, state.id, state.hot || state.over);
        let Seen::Fold(shape) = seen else { return blank() };
        let move_by = Mat::scale(1.0 + 0.08 * far, 1.0 + 0.08 * far).then(&Mat::turn(-5.0 * far)).then(&Mat::shift(0.0, -3.0 * far));
        let art = dimmed(shaded_fold(theme, 46.0, shape, far, (4.0, 7.0, 0.28)).mat(move_by), state);
        let words = match drive {
            Some(drive) => {
                let room = room_of(drive);
                let words = if room.low { format!("{}, {}", pick("Mało miejsca", "Low on space"), room.words) } else { room.words };
                column([name]).with(meter(cx, state.id, theme, drive, 5.0, room.low), |node, bar| node.kid(bar.margin(Edges::css(7.0, 0.0, 5.0, 0.0)))).kid(self.scarce(small(words, theme).min_h(16.0), state, theme))
            }
            None => {
                let words = self.told(entry);
                column([name, small(words, theme).min_h(16.0)])
            }
        };
        row([art, words.flex()]).gap(13.0).pad(Edges::sides(0.0, 14.0))
    }

    fn scarce(&self, node: Node<Msg>, state: &State, theme: &Theme) -> Node<Msg> {
        if state.low { node.ink(theme.text).font(12.0, 700) } else { node }
    }

    /// Czego lista nie wie, dopisuje się samo: ile rzeczy jest w folderze i jak długie jest nagranie.
    fn told(&mut self, entry: &Entry) -> String {
        let size = entry.size.map(bytes).unwrap_or_default();
        if self.path == BIN || !(entry.folder || is_media(&ending(entry))) {
            return size;
        }
        match self.info_of(entry) {
            Some(info) if entry.folder => match info.items {
                Some(0) => pick("Pusty", "Empty").into(),
                Some(items) => things(items as usize),
                None => size,
            },
            Some(info) => info.duration.filter(|long| *long > 0.0).map_or(size, length),
            None => size,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card(&mut self, entry: &Rc<Entry>, seen: Seen, name: Node<Msg>, state: &State, r: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        const DEEP: f32 = 104.0;
        let wide = r.w - 16.0;
        let far = lift(cx, state.id, state.hot);
        let grow = 1.0 + 0.05 * cx.on(state.id.of("grow"), state.hot, over(450.0, EASE));
        let art = stack([]).size(wide, DEEP).round(10.0).fill(theme.raised).clip();
        let art = match seen {
            Seen::Thumb { picture, sheet: true, .. } => {
                let (w, h) = ((90.0 * picture.w as f32 / picture.h.max(1) as f32).min(wide * 0.8), 90.0);
                art.kid(pictured(picture, w, h).round(4.0).shadow(0.0, 4.0, 12.0, black(0.28)).at((wide - w) / 2.0, 14.0).mat(Mat::scale(grow, grow)))
            }
            Seen::Thumb { picture, whole, .. } => art.kid(pictured(picture, wide, DEEP).when(!whole, |node| node.cover()).mat(Mat::scale(grow, grow))),
            Seen::Sign(picture) => {
                let (w, h) = fit(&picture, 64.0, 64.0, cx.scale);
                art.kid(moving(pictured(picture, w, h), far, 3.0, 0.06))
            }
            Seen::Doc => art.kid(moving(shaded_doc(50.0), far, 3.0, 0.06)),
            Seen::Wait => art.opacity(waiting(cx, state.id)),
            Seen::Fold(_) => art,
        };
        let words = self.told(entry);
        column([dimmed(art, state).margin(Edges::css(0.0, 0.0, 8.0, 0.0)), name.margin(Edges::sides(0.0, 4.0)), small(words, theme).min_h(16.0).margin(Edges::sides(0.0, 4.0))]).pad(Edges::all(8.0))
    }

    #[allow(clippy::too_many_arguments)]
    fn icons(&mut self, drive: Option<&Drive>, seen: Seen, name: Node<Msg>, state: &State, r: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let far = lift(cx, state.id, state.hot || state.over);
        let wide = r.w - 12.0;
        let art = match seen {
            Seen::Fold(shape) => shaded_fold(theme, 74.0, shape, far, (4.0, 7.0, 0.24)),
            Seen::Thumb { picture, .. } => {
                let (w, h) = fit(&picture, 92.0_f32.min(wide), 72.0, cx.scale);
                pictured(picture, w, h).round(6.0).shadow(0.0, 3.0, 10.0, black(0.28))
            }
            Seen::Sign(picture) => {
                let (w, h) = fit(&picture, 64.0, 64.0, cx.scale);
                pictured(picture, w, h)
            }
            Seen::Doc => shaded_doc(50.0),
            Seen::Wait => blank().size(64.0, 64.0).round(10.0).fill(theme.raised).opacity(waiting(cx, state.id)),
        };
        let renaming = cx.focused(NAMING) && self.naming.is_some() && state.chosen;
        let name = row([name.shrink(1.0)]).pad(Edges::sides(1.0, 6.0)).round(6.0).max_w(wide).when(state.chosen && !renaming, |node| node.fill(theme.accent).ink(theme.on_accent)).when(renaming, |node| node.w(wide));
        let room = drive.map(|drive| (room_of(drive), meter(cx, state.id, theme, drive, 4.0, state.low)));
        let mut node = column([row([dimmed(art, state)]).pack(Pack::Center).size(wide, 72.0), name]).align(Side::Center).gap(8.0).pad(Edges::css(10.0, 6.0, 6.0, 6.0));
        if let Some((room, bar)) = room {
            let words = if room.low { format!("{}\n{}", pick("Mało miejsca", "Low on space"), room.words) } else { room.words };
            let words = small(words, theme).font(11.5, if state.low { 700 } else { 400 }).lines(0).text_align(Align::Center).max_w(wide).when(state.low, |node| node.ink(theme.text));
            node = node.with(bar, |node, bar| node.kid(bar.w(100.0))).kid(words);
        }
        node
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, entry: &Rc<Entry>, drive: Option<&Drive>, seen: Seen, name: Node<Msg>, state: &State, w: f32, view: f32, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let on = (self.mac && state.chosen).then_some(theme.on_accent);
        let art = little(seen, state, on, theme, cx);
        let date = match drive {
            Some(drive) => drive.free.map(bytes).unwrap_or_default(),
            None => self.clock.when(entry.changed, false),
        };
        let size = match drive {
            Some(drive) => drive.total,
            None => entry.size,
        }.map(bytes).unwrap_or_default();
        let kind = entry.place.as_deref().map_or_else(|| entry.kind.clone(), name_of);
        let dim = on.unwrap_or(theme.muted);
        let mut node = stack([row([art]).pack(Pack::Center).place(Place { l: Some(12.0), t: Some(0.0), b: Some(0.0), r: None }).w(24.0)]);
        let mut cells = table(view, 50.0, w - 64.0).into_iter();
        let mut cell = |node: Node<Msg>, what: Node<Msg>, end: bool| match cells.next() {
            Some((x, wide)) if wide > 0.0 => node.kid(row([what.shrink(1.0)]).pack(if end { Pack::End } else { Pack::Start }).place(Place { l: Some(x), t: Some(0.0), b: Some(0.0), r: None }).w(wide)),
            _ => node,
        };
        node = cell(node, name, false);
        node = cell(node, small(date, theme).tabular().ink(dim).when(state.low, |node| node.font(12.0, 700).ink(on.unwrap_or(theme.text))), false);
        node = cell(node, small(kind, theme).tabular().ink(dim), false);
        cell(node, small(size, theme).tabular().ink(dim), true)
    }

    fn line(&mut self, entry: &Rc<Entry>, seen: Seen, name: Node<Msg>, state: &State, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let on = state.chosen.then_some(theme.on_accent);
        let art = row([little(seen, state, on, theme, cx)]).pack(Pack::Center).w(22.0);
        row([art, name.flex()]).when(entry.folder, |node| node.kid(sign("next", 13.0).opacity(0.55))).gap(9.0).pad(Edges::sides(0.0, 9.0))
    }
}

const ARROW: &str = r#"<svg viewBox="0 0 8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square"><path d="M1.2 5.2 4 2.4l2.800 2.800"/></svg>"#;

/// Ile pikseli ma mieć miniatura i ikona w tym widoku.
fn sizes(kind: Mode, entry: &Entry) -> (f32, f32) {
    match kind {
        Mode::Grid if entry.folder => (46.0, 46.0),
        Mode::Grid => (256.0, 64.0),
        Mode::Icons => (160.0, 64.0),
        Mode::Gallery => (128.0, 40.0),
        _ => (48.0, 22.0),
    }
}

/// Początek i szerokość kolumn listy: nazwa, data, rodzaj i rozmiar. Gdy lista jest wąska, dalsze znikają (szerokość zero).
fn table(view: f32, left: f32, width: f32) -> [(f32, f32); 4] {
    let wide = if view <= 400.0 { [0.0, 0.0, 70.0] } else if view <= 640.0 { [140.0, 0.0, 70.0] } else { [156.0, 168.0, 78.0] };
    let rest: f32 = wide.iter().filter(|wide| **wide > 0.0).map(|wide| wide + 14.0).sum();
    let mut x = left + width - rest + 14.0;
    let mut out = [(left, width - rest), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)];
    for (at, wide) in wide.into_iter().enumerate().filter(|(_, wide)| *wide > 0.0) {
        out[at + 1] = (x, wide);
        x += wide + 14.0;
    }
    out
}

/// Obrazek w wierszu.
fn little(seen: Seen, state: &State, on: Option<Color>, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
    let node = if seen.is_fold() || !matches!(seen, Seen::Wait) { seen.small(theme, 21.0, (22.0, 17.0, 3.0), 19.0, on) } else { blank().size(19.0, 19.0).round(4.0).fill(theme.raised).opacity(waiting(cx, state.id)) };
    dimmed(node, state)
}
fn gallery(seen: Seen, theme: &Theme, scale: f32) -> Node<Msg> {
    match seen {
        Seen::Thumb { picture, .. } => {
            let (w, h) = fit(&picture, 66.0, 54.0, scale);
            pictured(picture, w, h).round(5.0)
        }
        Seen::Sign(picture) => pictured(picture, 38.0, 44.0),
        Seen::Doc => doc(35.0, 44.0),
        Seen::Fold(_) => seen.small(theme, 44.0, (0.0, 0.0, 0.0), 0.0, None),
        Seen::Wait => blank(),
    }
}

/// Kartka z cieniem.
pub(super) fn shaded_doc(w: f32) -> Node<Msg> {
    let k = w / 48.0;
    stack([blank().size(38.0 * k, 54.0 * k).at(5.0 * k, 3.0 * k).round(5.0 * k).shadow(0.0, 5.0, 9.0, black(0.26)), doc(w, w * 1.25).at(0.0, 0.0)]).size(w, w * 1.25)
}

fn dimmed(node: Node<Msg>, state: &State) -> Node<Msg> {
    if state.faint { row([node]).opacity(0.5) } else { node }
}

/// Miejsce na obrazek, który się wczytuje, oddycha.
pub(super) fn waiting(cx: &mut Cx, id: Id) -> f32 {
    let age = cx.age(id.of("wait")) as f32 - 150.0;
    if cx.still {
        return 1.0;
    }
    cx.later(33.0);
    let beat = (age.max(0.0) / 1100.0) % 2.0;
    1.0 - 0.55 * BOTH.at(if beat > 1.0 { 2.0 - beat } else { beat })
}

/// Uchwyt przewijania: cienki pasek w miejscu szerokości `BAR`.
fn bar(cx: &mut Cx, id: Id, theme: &Theme, wide: bool, long: f32) -> Node<Msg> {
    let near = cx.hovered(id) || cx.held(id);
    let color = if near { theme.muted } else { theme.edge };
    let line = blank().round(2.0).fill(color).at(3.0, 3.0);
    let node = if wide { blank().size(long, BAR).kid(line.size(long - 6.0, 4.0)) } else { blank().size(BAR, long).kid(line.size(4.0, long - 6.0)) };
    node.id(id)
}

/// Ciemny albo jasny przycisk, na który czeka okno.
pub(super) fn primary(cx: &mut Cx, id: Id, name: &str, h: f32, theme: &Theme, shown: f32) -> Node<Msg> {
    let near = cx.hovered(id);
    let near = 1.0 - 0.12 * cx.on(id.of("near"), near, over(140.0, PLAIN));
    let small = if cx.pressed(id) { 0.98 } else { 1.0 };
    row([text(name).font(13.0, 600)]).id(id).h(h).pad(Edges::sides(0.0, 18.0)).pack(Pack::Center).round(11.0).fill(theme.primary).ink(theme.on_primary).opacity(near * shown).mat(Mat::scale(small, small)).role(Role::Button, name)
}
/// Zwykły przycisk na szkle.
pub(super) fn plain_button(cx: &mut Cx, id: Id, name: &str, h: f32, round: f32, theme: &Theme) -> Node<Msg> {
    let near = cx.hovered(id);
    let near = cx.on(id.of("near"), near, over(140.0, PLAIN));
    let small = if cx.pressed(id) { 0.98 } else { 1.0 };
    row([text(name).font(13.0, 600)]).id(id).h(h).pad(Edges::sides(0.0, 14.0)).pack(Pack::Center).round(round).fill(theme.raised.mix(theme.text, 0.1 * near)).mat(Mat::scale(small, small)).role(Role::Button, name)
}

/// Element ustawiony w oknie, przeniesiony do rodzica, który zaczyna się gdzie indziej.
fn moved<M>(mut node: Node<M>, x: f32, y: f32) -> Node<M> {
    if let Some(at) = &mut node.lay.at {
        (at.l, at.t) = (at.l.map(|l| l + x), at.t.map(|t| t + y));
    }
    node
}

/// Okrągły przycisk z ikoną, która rusza się po najechaniu.
#[allow(clippy::too_many_arguments)]
pub(super) fn round_button(cx: &mut Cx, id: impl Into<Id>, shape: &str, size: f32, round: f32, on: bool, theme: &Theme, name: &str) -> Node<Msg> {
    let id = id.into();
    let hot = on && cx.hovered(id);
    let near = cx.on(id.of("near"), hot, over(140.0, PLAIN));
    let seen = if on { 1.0 } else { 0.4 };
    let seen = cx.ease(id.of("seen"), seen, over(140.0, PLAIN));
    let sign = if on { lively(cx, id, shape, 18.0) } else { sign(shape, 18.0) };
    let node = row([sign]).pack(Pack::Center).id(id).size(size, size).round(round).fill(theme.raised.fade(near)).opacity(seen);
    if on { node.role(Role::Button, name) } else { node }
}

