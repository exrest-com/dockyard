//! Góra i dół okna: nawigacja, ścieżka, szukanie, widoki, pasek nad Koszem i stopka.

use super::{
    art::{lively, sign},
    data::*,
    drag::Target,
    go::Goal,
    menu::{Do, Item},
    rows::{plain_button, round_button, Paint},
    words::*,
    Mode, Msg, Room, Window, LIST, SEARCH,
};
use crate::{frame, theme::Theme};
use canvas::{
    color::{black, white},
    curve::{over, EASE, PLAIN},
    field::{Input, Style, Told},
    geom::{Edges, Rect},
    node::{blank, row, text, Drag, Id, Len, Node, Pack, Ring, Role},
    stage::{Cx, Key},
    text::{Text, Type},
};
use words::{pick, say};

pub(super) const NAV: f32 = 112.0;

/// Kawałek ścieżki na ekranie.
enum Link {
    /// Numer okruszka i czy ma być samą ikoną.
    Crumb(usize, bool),
    /// Foldery pomiędzy, od pierwszego do tego.
    More(usize),
}

pub(super) fn icon_of(view: Mode) -> &'static str {
    match view {
        Mode::Grid | Mode::Icons => "grid",
        Mode::List => "list",
        Mode::Columns => "columns",
        Mode::Gallery => "gallery",
    }
}

impl Window {
    /* ---- ścieżka ---- */

    /// W wyglądzie Dockyard droga jest krótka i zaczyna się od miejsca z panelu; w macOS pełna, od dysku.
    pub(super) fn crumbs(&self) -> Vec<Crumb> {
        let place = self.here();
        if is_special(&self.path) {
            return vec![Crumb { name: self.title(), path: self.path.clone() }];
        }
        // Folderu bez dostępu program nie opisze.
        let full = place.map(|place| place.crumbs.clone()).unwrap_or_else(|| steps(&self.path).into_iter().map(|(name, path)| Crumb { name: self.drive_of(&path).map_or(name, |drive| drive.name.clone()), path }).collect());
        if self.mac {
            return full;
        }
        let near = self.places.favorites.iter().filter(|place| under(&place.path, &self.path)).max_by_key(|place| place.path.len());
        let from = near.and_then(|near| Some((full.iter().position(|crumb| same(&crumb.path, &near.path))?, near)));
        let mut list = vec![Crumb { name: pick("Ten komputer", "This PC").into(), path: COMPUTER.into() }];
        match from {
            Some((from, near)) => {
                list.push(Crumb { name: near.name.clone(), path: full[from].path.clone() });
                list.extend(full.into_iter().skip(from + 1));
            }
            None => list.extend(full),
        }
        list
    }
    pub(super) fn title(&self) -> String {
        self.here().map_or_else(|| name_of(&self.path), |place| place.name.clone())
    }

    /// Gdy brakuje miejsca, „Ten komputer” zostaje samą ikoną, a środek drogi chowa się pod kropkami.
    fn links(&self, list: &[Crumb], room: f32, cx: &Cx) -> Vec<Link> {
        let look = |last: bool| Type { size: if self.mac { 12.0 } else { 13.0 }, weight: if last && !self.mac { 600 } else { 400 }, ..Type::default() };
        let (pad, arrow, first, icon_only) = if self.mac { (8.0, 11.0 + 6.0, 14.0 + 3.0, 26.0) } else { (16.0, 13.0, 22.0, 34.0) };
        let width = |at: usize, whole: bool| {
            let wide = cx.width(&Text { words: list[at].name.clone(), look: look(at + 1 == list.len()), ..Text::default() }).ceil() + pad;
            if whole { wide } else { wide.min(240.0) }
        };
        let mut ways = vec![(false, 0)];
        if !self.mac && list.len() > 1 {
            ways.push((true, 0));
        }
        ways.extend((1..list.len().saturating_sub(1)).map(|hidden| (!self.mac, hidden)));
        let mut links = Vec::new();
        for (tight, hidden) in ways {
            links = vec![Link::Crumb(0, tight)];
            let mut wide = if tight { icon_only } else { first + width(0, list.len() == 1) };
            for at in 1..list.len() {
                if at <= hidden {
                    if at == 1 {
                        links.push(Link::More(hidden));
                        wide += arrow + icon_only;
                    }
                    continue;
                }
                links.push(Link::Crumb(at, false));
                wide += arrow + width(at, at + 1 == list.len());
            }
            if wide <= room {
                break;
            }
        }
        links
    }

    fn path_node(&mut self, r: Rect, theme: &Theme, cx: &mut Cx) -> Node<Msg> {
        let size = if self.mac { 12.0 } else { 13.0 };
        let inner = r.w - if self.mac { 0.0 } else { 28.0 };
        let hint = pick("Kliknij puste miejsce, żeby wpisać ścieżkę", "Click an empty space to type a path");
        let mut node = row([]).id("path").at(r.x, r.y).size(r.w, r.h).pad(Edges::sides(0.0, if self.mac { 0.0 } else { 14.0 })).tip(hint).drag(Msg::Path).when(!self.mac, |node| node.fill(theme.raised).round(theme.radius).shine(theme.shine));
        if self.editing {
            let style = Style { look: Type { size, ..Type::default() }, select: theme.accent.fade(0.45), ..Style::default() };
            return node.kid(self.address.node(cx, &style, Msg::Address).ink(theme.text).role(Role::Input, pick("Ścieżka folderu", "Folder path")).ring(Ring::Off).flex());
        }
        let list = self.crumbs();
        let first = match self.path.as_str() {
            RECENT => "recent",
            BIN => "bin",
            COMPUTER => "home",
            _ if self.mac => "drive",
            _ => "home",
        };
        let (arrow, sign_size) = if self.mac { (11.0, 14.0) } else { (13.0, 18.0) };
        let links = self.links(&list, inner, cx);
        self.crumb_spots.clear();
        let cramped = links.iter().any(|link| matches!(link, Link::More(_) | Link::Crumb(0, true)));
        if self.mac {
            node = node.gap(3.0);
        }
        for link in links {
            match link {
                Link::Crumb(at, tight) => {
                    let crumb = &list[at];
                    let id = Id::from("crumb").of(at);
                    let last = at + 1 == list.len();
                    let here = same(&crumb.path, &self.path);
                    let hot = cx.hovered(id);
                    let over_it = self.target == Some(Target::Spot(id));
                    let ink = if hot || over_it || (here && !self.mac) { theme.text } else { theme.muted };
                    let ink = cx.tint(id.of("ink"), ink, over(140.0, PLAIN));
                    if at > 0 {
                        node = node.kid(sign("next", arrow).opacity(if self.mac { 0.5 } else { 0.45 }));
                    } else if !tight {
                        node = node.kid(sign(first, sign_size).opacity(if self.mac { 0.5 } else { 0.45 }).margin(Edges::css(0.0, if self.mac { 0.0 } else { 4.0 }, 0.0, 0.0)));
                    }
                    let inside = if tight { sign(first, 18.0) } else { text(crumb.name.as_str()).font(size, if here && !self.mac { 600 } else { 400 }) };
                    let round = if self.mac { 6.0 } else { 8.0 };
                    let mut button = row([inside]).id(id).pad(if self.mac { Edges::sides(2.0, 4.0) } else { Edges::sides(4.0, 8.0) }).round(round).ink(ink)
                        .fill(if over_it { theme.accent.fade(0.34) } else if hot { theme.raised } else { canvas::color::CLEAR })
                        .click(Msg::Crumb(crumb.path.clone(), list.get(at + 1).map(|next| next.path.clone()))).context(Msg::CrumbMenu(crumb.clone()))
                        .tip(if is_special(&crumb.path) { crumb.name.clone() } else { crumb.path.clone() }).role(Role::Link, crumb.name.as_str());
                    if !last {
                        button = button.max_w(240.0);
                    } else if cramped {
                        button = button.shrink(1.0).min_w(0.0);
                    }
                    self.crumb_spots.push((id, crumb.path.clone()));
                    node = node.kid(button);
                }
                Link::More(to) => {
                    let id = Id::from("between");
                    let items: Vec<Crumb> = list[1..=to].to_vec();
                    let name = pick("Foldery pomiędzy", "Folders in between");
                    let hot = cx.hovered(id);
                    node = node.kid(sign("next", arrow).opacity(0.45)).kid(row([sign("dots", 18.0)]).id(id).pad(if self.mac { Edges::sides(2.0, 4.0) } else { Edges::sides(4.0, 8.0) }).round(8.0).ink(if hot { theme.text } else { theme.muted })
                        .when(hot, |node| node.fill(theme.raised)).click(Msg::Between(items)).tip(name).role(Role::Button, name));
                }
            }
        }
        node.clip()
    }

    /// Menu z folderami, które nie zmieściły się w ścieżce.
    pub(super) fn between(&mut self, list: Vec<Crumb>, cx: &mut Cx) {
        let Some(r) = cx.place("between") else { return };
        let y = if self.mac { r.y - 6.0 - list.len() as f32 * 32.0 } else { r.bottom() + 6.0 };
        let items = list.into_iter().map(|crumb| Some(Item::new(crumb.name, Do::Go(crumb.path, None)))).collect();
        self.show_menu(items, r.x, y, cx);
    }

    /// Pole do wpisania ścieżki.
    pub(super) fn edit(&mut self, cx: &mut Cx) {
        if !self.editing {
            self.editing = true;
            self.address.set(if is_special(&self.path) { "" } else { &self.path });
        }
        self.address.choose_all();
        self.address.focus(cx);
    }
    pub(super) fn address_input(&mut self, input: Input, cx: &mut Cx) {
        match self.address.take(input, cx) {
            Told::Enter => {
                let path = self.address.text().trim().to_owned();
                let path = path.strip_prefix('"').and_then(|path| path.strip_suffix('"')).unwrap_or(&path).to_owned();
                self.editing = false;
                cx.focus(LIST);
                self.go(&path, Goal::default(), cx);
            }
            Told::Blurred => self.editing = false,
            _ => {}
        }
    }
    /// Klik w puste miejsce ścieżki otwiera pole, a pociągnięcie przesuwa okno, bo tu chwyta się je najczęściej.
    pub(super) fn path_drag(&mut self, drag: Drag, cx: &mut Cx) {
        match drag {
            Drag::Move { dx, dy, .. } if dx.hypot(dy) >= 5.0 => cx.lift = true,
            Drag::Up { moved: false } if !self.editing => self.edit(cx),
            _ => {}
        }
    }

    /* ---- szukanie ---- */

    pub(super) fn search_input(&mut self, input: Input, cx: &mut Cx) {
        if let Input::Key(Key::Down(crate::keys::DOWN, _)) = input {
            return self.leave_search(cx);
        }
        match self.search.take(input, cx) {
            Told::Changed => {
                let text = self.search.text().to_owned();
                self.seek(&text, false, cx);
            }
            Told::Enter => self.leave_search(cx),
            _ => {}
        }
    }
    /// Z pola szukania na listę, gdy tylko są na niej wyniki tego, co wpisano.
    fn leave_search(&mut self, cx: &mut Cx) {
        if cx.again {
            return;
        }
        if !self.search.text().trim().is_empty() {
            let text = self.search.text().to_owned();
            return self.seek_first(&text, cx);
        }
        let entries = self.entries();
        let Some(first) = entries.first() else { return };
        if self.chosen().is_empty() {
            self.choose(vec![first.path.clone()], cx);
        }
        self.enter_list(cx);
    }
    pub(super) fn end_find(&mut self, cx: &mut Cx) {
        self.search.set("");
        self.seek("", false, cx);
        cx.focus(LIST);
    }
    pub(super) fn go_back(&mut self, cx: &mut Cx) {
        if self.find.is_some() { self.end_find(cx) } else { self.back(cx) }
    }

    /// Pole szukania: w Dockyard zawsze otwarte, w macOS samo szkło powiększające, które po kliknięciu się rozwija.
    fn find_node(&mut self, theme: &Theme, paint: &Paint, cx: &mut Cx) -> Node<Msg> {
        let inside = cx.focused(SEARCH) || cx.focused("seek") || cx.focused("clear");
        let typed = !self.search.is_empty();
        let style = Style { hint: say!("Szukaj: {}", "Search {}", self.title()), faint: theme.muted, select: theme.accent.fade(0.45), ..Style::default() };
        let field = self.search.node(cx, &style, Msg::Search).role(Role::Input, pick("Szukaj w tym folderze", "Search this folder")).ring(Ring::Off).ink(theme.text);
        let (seek, clear) = (pick("Szukaj", "Search"), pick("Wyczyść szukanie", "Clear search"));
        let button = |cx: &mut Cx, id: &'static str, shape: &str, side: f32| row([lively(cx, id.into(), shape, 18.0)]).pack(Pack::Center).id(id).size(side, if self.mac { 32.0 } else { 18.0 }).round(side / 2.0);
        let ink = if inside || self.mac { theme.text } else { theme.muted };
        if self.mac {
            let wide = if cx.size.w < 900.0 { 120.0 } else { 150.0 };
            let wide = cx.ease("find-wide", if inside || typed { wide } else { 0.0 }, over(280.0, EASE)).max(if inside { 1.0 } else { 0.0 }); // pole bez szerokości nie dostałoby klawiatury
            let hot = cx.hovered("seek");
            return row([button(cx, "seek", "search", 32.0).when(hot, |node| node.fill(theme.raised)).click(Msg::Seek).skip().tip(pick("Szukaj (Ctrl+F)", "Search (Ctrl+F)")).role(Role::Button, seek)])
                .kid(row([field.w(wide)]).w(wide).clip().when(wide < 1.0, |node| node.opacity(0.0)))
                .when(typed, |node| node.kid(button(cx, "clear", "close", 32.0).click(Msg::Clear).tip(pick("Wyczyść", "Clear")).role(Role::Button, clear)))
                .h(32.0).round(16.0).fill(paint.pill).shine(theme.shine).ink(ink).when(inside, |node| node.kid(crate::theme::ring(16.0)));
        }
        row([button(cx, "seek", "search", 18.0).click(Msg::Seek).skip().tip(pick("Szukaj (Ctrl+F)", "Search (Ctrl+F)")).role(Role::Button, seek), field.flex()])
            .when(typed, |node| node.kid(button(cx, "clear", "close", 18.0).click(Msg::Clear).tip(pick("Wyczyść", "Clear")).role(Role::Button, clear)))
            .gap(8.0).pad(Edges::css(0.0, 12.0, 0.0, 14.0)).h(44.0).round(theme.radius).fill(theme.raised).shine(theme.shine).ink(ink).when(inside, |node| node.edge(2.0, theme.focus))
    }

    /* ---- nagłówek ---- */

    fn views(&self, theme: &Theme, cx: &mut Cx) -> Vec<Node<Msg>> {
        let now = self.mode(); // wyniki szukania zamiast kolumn są listą
        self.ways().iter().map(|(view, name)| {
            let id = Id::from("view").of(*view as usize);
            let on = *view == now;
            let node = if self.mac {
                let lit = on || cx.hovered(id);
                let ink = cx.tint(id.of("ink"), if lit { theme.text } else { theme.muted }, over(140.0, PLAIN));
                let node = row([lively(cx, id, icon_of(*view), 16.0)]).pack(Pack::Center).id(id).size(34.0, 26.0).round(13.0).ink(ink).role(Role::Tab(on), *name);
                match on {
                    true if theme.light => node.fill(white(1.0)).shadow(0.0, 1.0, 3.0, black(0.16)),
                    true => node.fill(white(0.17)),
                    false => node,
                }
            } else {
                round_button(cx, id, icon_of(*view), 32.0, 10.0, true, theme, name).role(Role::Tab(on), *name).when(on, |node| node.fill(theme.raised).ink(theme.accent))
            };
            node.tip(*name).click(Msg::View(*view)).when(!on, |node| node.skip())
        }).collect()
    }
    /// Strzałki na przyciskach widoków przechodzą po nich.
    pub(super) fn turn_view(&mut self, by: i32, cx: &mut Cx) -> bool {
        let ways = self.ways();
        let Some(at) = ways.iter().position(|(view, _)| cx.focused(Id::from("view").of(*view as usize))) else { return false };
        let (view, _) = ways[(at as i32 + by).rem_euclid(ways.len() as i32) as usize];
        self.set_view(view, cx);
        cx.focus(Id::from("view").of(view as usize));
        true
    }

    fn nav(&self, theme: &Theme, cx: &mut Cx) -> Vec<Node<Msg>> {
        let round = if self.mac { 16.0 } else { 10.0 };
        let all = [
            ("back", self.can_back() || self.find.is_some(), Msg::Back, pick("Wstecz", "Back"), pick("Wstecz (Alt+strzałka w lewo)", "Back (Alt+left arrow)")),
            ("next", self.can_next(), Msg::Next, pick("Dalej", "Forward"), pick("Dalej (Alt+strzałka w prawo)", "Forward (Alt+right arrow)")),
            ("up", self.upper(&self.path).is_some(), Msg::Up, pick("Wyżej", "Up"), pick("Wyżej (Alt+strzałka w górę)", "Up (Alt+up arrow)")),
        ];
        all.into_iter().take(if self.mac { 2 } else { 3 }).map(|(id, on, act, name, tip)| round_button(cx, id, id, 32.0, round, on, theme, name).tip(tip).when(on, |node| node.click(act))).collect()
    }

    pub(super) fn head(&mut self, room: &Room, theme: &Theme, paint: &Paint, cx: &mut Cx) -> Vec<Node<Msg>> {
        let r = room.head;
        let isl = |node: Node<Msg>| node.h(44.0).round(theme.radius).fill(theme.raised).shine(theme.shine);
        let can_share = self.path != BIN && self.chosen().iter().any(|entry| !entry.folder);
        let sort_name = pick("Widok i sortowanie", "View and sorting");
        let mut out = Vec::new();
        if !self.mac {
            let views = self.views(theme, cx);
            let show = 12.0 + 34.0 * (views.len() + 1) as f32 - 2.0;
            let frame = 12.0 + 32.0 * 3.0 + 4.0;
            let rest = r.w - NAV - show - frame - 32.0;
            // Pole szukania ustępuje ścieżce dopiero wtedy, gdy brakuje miejsca.
            let find = (if cx.size.w < 900.0 { 150.0_f32 } else { 220.0 }).min(rest - 40.0).max(120.0);
            let path = rest - find;
            out.push(blank().at(r.x, r.y).size(r.w, r.h).grip());
            out.push(isl(row(self.nav(theme, cx)).gap(2.0).pad(Edges::sides(0.0, 6.0))).at(r.x, r.y));
            out.push(self.path_node(canvas::geom::rect(r.x + NAV + 8.0, r.y, path, 44.0), theme, cx));
            out.push(self.find_node(theme, paint, cx).at(r.x + NAV + 16.0 + path, r.y).w(find));
            let sort = round_button(cx, "sort", "sort", 32.0, 10.0, true, theme, sort_name).tip(sort_name).click(Msg::Sort);
            out.push(isl(row(views).kid(sort).gap(2.0).pad(Edges::sides(0.0, 6.0))).at(r.right() - frame - 8.0 - show, r.y));
            out.push(isl(row([frame::buttons(cx, "frame", false, (32.0, 10.0), Msg::Frame)]).pad(Edges::sides(0.0, 6.0))).at(r.right() - frame, r.y));
            return out;
        }
        let half = |node: Node<Msg>, hot: bool, corners: [f32; 4]| node.w(36.0).corners(corners).fill(if hot { paint.soft } else { paint.pill }).shine(theme.shine);
        let nav = row(self.nav(theme, cx)).round(16.0).fill(paint.pill).shine(theme.shine);
        let views = row(self.views(theme, cx)).pad(Edges::all(3.0)).round(16.0).fill(paint.pill).shine(theme.shine).margin(Edges::css(0.0, 8.0, 0.0, 0.0));
        let (hot_sort, hot_share) = (cx.hovered("sort"), cx.hovered("share"));
        let sort = half(round_button(cx, "sort", "sort", 32.0, 16.0, true, theme, sort_name).tip(sort_name).click(Msg::Sort), hot_sort, [16.0, 0.0, 0.0, 16.0]);
        let share_name = pick("Udostępnij", "Share");
        let share = row([if can_share { lively(cx, "share".into(), "share", 18.0) } else { sign("share", 18.0).opacity(0.4) }]).pack(Pack::Center).id("share").h(32.0).when(can_share, |node| node.click(Msg::Share).role(Role::Button, share_name).tip(share_name));
        let share = half(share, hot_share && can_share, [0.0, 16.0, 16.0, 0.0]);
        let title = self.title();
        let head = row([nav, text(title.as_str()).font(15.0, 600).margin(Edges::css(0.0, 0.0, 1.0, 4.0)).tip(title.as_str()).role(Role::Heading, title).flex(), row([views, sort, share]), self.find_node(theme, paint, cx)]).gap(8.0).pad(Edges::sides(0.0, 12.0));
        out.push(head.at(r.x, r.y).size(r.w, r.h).fill(paint.pane).grip());
        out.push(blank().at(r.x, r.bottom() - 1.0).size(r.w, 1.0).fill(theme.line));
        out.push(blank().at(0.0, 0.0).size(room.side.w, 52.0).grip());
        out.push(frame::buttons(cx, "frame", true, (20.0, 10.0), Msg::Frame).at(14.0, 15.0));
        out
    }

    /// Co mówi pasek z wynikami szukania.
    fn notice(&self) -> Option<String> {
        let find = self.find.as_ref()?;
        let many = if find.fresh { 0 } else { find.entries.len() };
        let query = quoted(&find.query);
        let rest = match (find.done, many) {
            (false, 0) => pick("szukam…", "searching…").to_owned(),
            (false, _) => say!("na razie {many}, szukam dalej…", "{many} so far, still searching…"),
            _ if find.all => many.to_string(),
            _ => say!("pierwsze {many}. Dopisz coś, żeby zawęzić", "first {many}. Add more to narrow it down"),
        };
        Some(format!("{}: {rest}", say!("Wyniki dla {query}", "Results for {query}")))
    }

    /// Nad listą: wyniki szukania i pasek Kosza.
    pub(super) fn over_list(&self, room: &Room, theme: &Theme, cx: &mut Cx) -> Vec<Node<Msg>> {
        let mut out = Vec::new();
        if let (Some(r), Some(words)) = (room.notice, self.notice()) {
            out.push(row([text(words.as_str()).ink(theme.muted).role(Role::Text, words.as_str()).flex()]).at(r.x, r.y).size(r.w, r.h).pad(Edges::css(0.0, 14.0, if self.mac { 0.0 } else { 2.0 }, 14.0)));
        }
        let Some(r) = room.binned else { return out };
        // Cały Kosz, także przy szukaniu i z ukrytymi, bo tyle zabierze opróżnienie.
        let all = self.here().map_or(0, |place| place.entries.len());
        let some = self.chosen().len();
        let words = if some > 0 { say!("Zaznaczono {some} z {all}", "{some} of {all} selected") } else { things(all) };
        let (h, round) = if self.mac { (28.0, 14.0) } else { (32.0, 10.0) };
        let mut line = row([text(words.as_str()).ink(theme.muted).role(Role::Text, words.as_str()).flex()]).gap(8.0).at(r.x, r.y).size(r.w, r.h).pad(if self.mac { Edges::css(8.0, 12.0, 9.0, 16.0) } else { Edges::css(6.0, 8.0, 8.0, 14.0) });
        if some > 0 {
            line = line.kid(plain_button(cx, "restore".into(), pick("Przywróć", "Restore"), h, round, theme).click(Msg::Restore)).kid(plain_button(cx, "erase".into(), pick("Usuń na zawsze", "Delete permanently"), h, round, theme).click(Msg::Erase));
        }
        out.push(line.kid(plain_button(cx, "empty".into(), pick("Opróżnij Kosz", "Empty Recycle Bin"), h, round, theme).click(Msg::Empty)));
        if self.mac {
            out.push(blank().at(r.x, r.bottom() - 1.0).size(r.w, 1.0).fill(theme.line));
        }
        out
    }

    /// Ile tu jest, co zaznaczono i ile zostało miejsca.
    fn status(&self) -> String {
        let Some(place) = self.here().filter(|_| self.trouble(&self.path).is_none()) else { return String::new() };
        let (some, all) = (self.chosen(), self.entries().len());
        let parts = if some.len() > 1 || some.first().is_some_and(|entry| !entry.folder) {
            let size: u64 = some.iter().filter_map(|entry| entry.size).sum();
            [Some(say!("Zaznaczono {} z {all}", "{} of {all} selected", some.len())), (size > 0).then(|| bytes(size))]
        } else {
            [Some(things(all)), place.free.map(|free| say!("{} wolne", "{} free", bytes(free)))]
        };
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
    pub(super) fn foot(&mut self, r: Rect, theme: &Theme, paint: &Paint, cx: &mut Cx) -> Vec<Node<Msg>> {
        let status = self.status();
        let wide = cx.width(&Text { words: status.clone(), look: Type { size: 12.0, ..Type::default() }, ..Text::default() }).ceil();
        let gap = if status.is_empty() { 0.0 } else { 14.0 };
        let path = canvas::geom::rect(r.x + 14.0, r.y + 1.0, (r.w - 28.0 - wide - gap).max(40.0), r.h - 1.0);
        vec![
            blank().at(r.x, r.y).size(r.w, r.h).fill(paint.pane), blank().at(r.x, r.y).size(r.w, 1.0).fill(theme.line), self.path_node(path, theme, cx),
            row([text(status.as_str()).font(12.0, 400).ink(theme.muted).role(Role::Text, status.as_str())]).at(r.right() - 14.0 - wide, r.y + 1.0).h(Len::Px(r.h - 1.0)),
        ]
    }
}

