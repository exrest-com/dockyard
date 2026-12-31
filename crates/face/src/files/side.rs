//! Panel boczny: miejsca, dyski z zajętością i Kosz.

use super::{
    art::{lively, meter, shape_of, sign},
    data::*,
    drag::Target,
    go::Goal,
    rows::Paint,
    words::*,
    Msg, Room, Window,
};
use crate::theme::Theme;
use canvas::{
    color::{black, white, CLEAR},
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, row, text, Id, Node, Pack, Place as At, Role, Side},
    stage::Cx,
};
use words::{pick, say};

impl Window {
    /// Miejsce, w którym leży otwarty folder.
    fn near(&self) -> Option<String> {
        let own = self.places.favorites.iter().map(|place| place.path.as_str()).chain(self.places.drives.iter().map(|drive| drive.path.as_str())).chain(self.mac.then_some(COMPUTER)).chain([BIN]);
        own.filter(|path| !self.path.is_empty() && under(path, &self.path)).fold(None, |best: Option<&str>, path| if best.is_none_or(|best| path.len() > best.len()) { Some(path) } else { best }).map(str::to_owned)
    }

    pub(super) fn visit(&mut self, path: &str, cx: &mut Cx) {
        self.search.set("");
        if same(path, &self.path) && self.find.is_none() {
            return self.refresh(None, super::acts::After::Nothing, cx);
        }
        self.go(path, Goal { root: Some(path.into()), ..Goal::default() }, cx);
    }

    /// Miejsce, w które się klika i na które się upuszcza; `inside` to jego treść.
    fn spot(&mut self, crumb: Crumb, near: Option<&str>, tip: String, inside: Node<Msg>, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let id = Id::from("place").of(&crumb.path);
        self.side_spots.push((id, crumb.path.clone()));
        let (here, hot) = (near == Some(crumb.path.as_str()), cx.hovered(id));
        let paint = Paint::new(theme);
        let fill = if self.target == Some(Target::Spot(id)) {
            theme.accent.fade(0.34)
        } else if here {
            if self.mac { paint.soft } else { theme.raised }
        } else if hot {
            if !self.mac { paint.faint } else if theme.light { black(0.05) } else { white(0.07) }
        } else {
            CLEAR
        };
        let fill = cx.tint(id.of("fill"), fill, over(140.0, PLAIN));
        let line = cx.on(id.of("line"), here && !self.mac, over(250.0, EASE));
        let line = blank().size(3.0, 16.0).round(2.0).fill(theme.accent).mat(Mat::scale(1.0, line)).opacity(if line > 0.0 { 1.0 } else { 0.0 });
        inside.id(id).round(if self.mac { 8.0 } else { 10.0 }).fill(fill).kid(row([line]).place(At { l: Some(0.0), t: Some(0.0), b: Some(0.0), r: None }))
            .click(Msg::Visit(crumb.path.clone())).context(Msg::CrumbMenu(crumb.clone())).tip(tip).role(Role::Item(here), crumb.name)
    }

    /// Ikona i nazwa, tak samo dla miejsc i dysków.
    fn head_of(&self, crumb: &Crumb, shape: &str, near: Option<&str>, more: Option<Node<Msg>>, seen: f32, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let here = near == Some(crumb.path.as_str());
        let ink = if self.mac { theme.accent } else { theme.accent.mix(theme.text, 0.2) };
        let icon = lively(cx, Id::from("place").of(&crumb.path), shape, 18.0).ink(ink).opacity(seen);
        let name = text(crumb.name.as_str()).font(13.0, if here && !self.mac { 600 } else { 400 });
        row([icon, name.flex()]).with(more, |node, more| node.kid(more)).gap(if self.mac { 9.0 } else { 11.0 })
    }

    fn place(&mut self, crumb: Crumb, shape: &str, near: Option<&str>, more: Option<Node<Msg>>, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let (high, side) = if self.mac { (30.0, 8.0) } else { (34.0, 10.0) };
        let inside = self.head_of(&crumb, shape, near, more, 1.0, theme, cx).min_h(high).pad(Edges::sides(0.0, side));
        self.spot(crumb.clone(), near, crumb.name, inside, theme, cx)
    }

    /// Dysk: nazwa i litera, pod nimi pasek i liczby.
    fn drive(&mut self, drive: &Drive, near: Option<&str>, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let (crumb, room) = (Crumb { name: drive.name.clone(), path: drive.path.clone() }, room_of(drive));
        let (left, side, top, bottom, deep) = if self.mac { (27.0, 8.0, 6.0, 7.0, 4.0) } else { (29.0, 10.0, 7.0, 8.0, 5.0) };
        let letter = Some(letter_of(drive)).filter(|letter| !letter.is_empty()).map(|letter| text(letter).font(11.0, 400).ink(theme.muted));
        let silent = drive.total.is_none_or(|total| total == 0);
        let head = self.head_of(&crumb, shape_of(drive), near, letter, if silent { 0.6 } else { 1.0 }, theme, cx);
        let (weight, ink) = if room.low { (700, theme.text) } else { (400, theme.muted) };
        let under = |top: f32| Edges::css(top, 0.0, 0.0, left);
        let words = |words: String, top: f32| text(words).font(11.5, weight).ink(ink).tabular().margin(under(top));
        let inside = column([head]).with(meter(cx, Id::from("place").of(&drive.path), theme, drive, deep, room.low), |node, bar| node.kid(bar.margin(under(if self.mac { 5.0 } else { 6.0 }))))
            .kid(words(room.words, 4.0)).when(room.low, |node| node.kid(words(pick("Mało miejsca", "Low on space").into(), 0.0))).pad(Edges::css(top, side, bottom, side));
        self.spot(crumb, near, room.hint, inside, theme, cx)
    }

    /// Grupa z nagłówkiem, który ją zwija. Co jest zwinięte, pamiętają ustawienia.
    fn group(&self, group: Group, name: &'static str, inside: Vec<Node<Msg>>, here: bool, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let id = Id::from("group").of(group as usize);
        let folded = self.options.folded.contains(&group);
        let lit = here && folded; // jest się gdzieś w środku zwiniętej grupy
        let hot = cx.hovered(id) || cx.ringed(id);
        let ink = cx.tint(id.of("ink"), if hot || lit { theme.text } else { theme.muted }, over(140.0, PLAIN));
        let turn = cx.on(id.of("turn"), !folded, over(200.0, EASE));
        let seen = cx.ease(id.of("seen"), if lit { 1.0 } else if hot || folded { 0.75 } else { 0.0 }, over(140.0, PLAIN));
        let (size, high, pad, gap, under) = if self.mac { (11.5, 24.0, 8.0, 1.0, 0.0) } else { (12.0, 26.0, 10.0, 2.0, 2.0) };
        let arrow = sign("next", 12.0).stroke(2.0).opacity(seen).mat(Mat::turn(90.0 * turn)).when(lit, |node| node.ink(theme.accent));
        let head = row([text(name).font(size, 600), arrow]).pack(Pack::Between).id(id).h(high).pad(Edges::sides(0.0, pad)).round(7.0).ink(ink).click(Msg::Fold(group)).role(Role::Button, name)
            .value(if folded { pick("zwinięte", "collapsed") } else { pick("rozwinięte", "expanded") }).margin(Edges::css(0.0, 0.0, under, 0.0));
        column([head]).when(!folded, |node| node.kid(column(inside).gap(gap)))
    }
    pub(super) fn fold(&mut self, group: Group, cx: &mut Cx) {
        self.set_options(|options| if options.folded.contains(&group) { options.folded.retain(|each| *each != group) } else { options.folded.push(group) }, cx);
    }

    pub(super) fn side(&mut self, room: &Room, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let places = self.places.clone();
        self.side_spots.clear();
        let near = self.near();
        let near = near.as_deref();
        let favorites: Vec<_> = places.favorites.iter().map(|place| self.place(Crumb { name: place.name.clone(), path: place.path.clone() }, &place.id, near, None, theme, cx)).collect();
        let drives: Vec<_> = places.drives.iter().map(|drive| self.drive(drive, near, theme, cx)).collect();
        // Ile rzeczy jest w Koszu: otwarty mówi to sam, a poza nim liczba jest tylko wtedy, gdy program i tak ją zna.
        let many = if self.path == BIN { self.here().map(|place| place.entries.len() as u64) } else { None }.or(places.binned).filter(|many| *many > 0);
        let count = many.map(|many| {
            let many = grouped(many);
            row([text(many.as_str()).font(11.0, 600).tabular().ink(theme.muted)]).pack(Pack::Center).min_w(20.0).pad(Edges::sides(1.0, 6.0)).round(9.0).fill(theme.raised).tip(say!("Rzeczy w Koszu: {many}", "Items in the Recycle Bin: {many}"))
        });
        let bin = Crumb { name: name_of(BIN), path: BIN.into() };
        let is_in = |list: &[&str]| near.is_some_and(|near| list.contains(&near));
        let (in_places, in_drives) = (is_in(&places.favorites.iter().map(|place| place.path.as_str()).collect::<Vec<_>>()), is_in(&places.drives.iter().map(|drive| drive.path.as_str()).collect::<Vec<_>>()));
        let first = self.group(Group::Places, if self.mac { pick("Ulubione", "Favourites") } else { pick("Miejsca", "Places") }, favorites, in_places, theme, cx);
        let second = self.group(Group::Drives, pick("Dyski", "Drives"), drives, in_drives, theme, cx);
        let r = room.side;
        let mut list = if self.mac {
            let computer = self.place(Crumb { name: name_of(COMPUTER), path: COMPUTER.into() }, "computer", near, None, theme, cx);
            let bin = self.place(bin, "bin", near, count, theme, cx);
            let other = self.group(Group::Other, pick("Inne", "Other"), vec![computer, bin], is_in(&[COMPUTER, BIN]), theme, cx);
            column([first, second, other]).gap(14.0).pad(Edges::css(54.0, 10.0, 12.0, 10.0))
        } else {
            let bin = self.place(bin, "bin", near, count, theme, cx);
            let last = column([blank().h(1.0).fill(theme.line), bin]).gap(8.0);
            column([first, second, canvas::node::spring(), last]).gap(12.0).pad(Edges::css(10.0, 8.0, 8.0, 8.0))
        };
        list = list.align(Side::Stretch);
        // Kosz stoi na samym dole, a gdy brakuje miejsca, pod dyskami.
        if !self.mac && measure(&list, Some(r.w), cx.words()).h < r.h {
            list = column([column([list.grow(1.0)]).h(r.h).align(Side::Stretch)]).align(Side::Stretch);
        }
        let node = column([self.side_reel.node(cx, "side".into(), list, Msg::SideRoll)]).at(r.x, r.y).size(r.w, r.h).clip();
        if self.mac { node.fill(if theme.light { black(0.03) } else { white(0.05) }) } else { node.round(theme.radius).fill(theme.raised).shine(theme.shine) }
    }
}
