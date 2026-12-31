//! Obraz półki. Szkło, obwódka, ikony, kropki, kreski i podpis to osobne warstwy: powiększanie tylko je przesuwa, skaluje i przycina,
//! więc niczego nie maluje od nowa.

use super::{
    drag::{puff, HELD, ROOM},
    due,
    pose::{pose, Pose, REST},
    slid, Cell, Dock, Kind, Mode, Msg, AT_ONCE, HINT_ID, SLIDE,
};
use crate::{look::Side, theme::{light, Theme}};
use canvas::{
    color::black,
    curve::{keys, over, Curve, Move, BOTH, EASE, OUT, PLAIN, SPRING},
    geom::{pt, rect, Mat, Point, Rect},
    node::{blank, picture, stack, text, Id, Node, Place, Role},
    stage::Cx,
};
use std::rc::Rc;
use words::pick;

/// Program zwykle odpowiada szybciej; dopiero potem brak obrazka zastępuje litera.
const LETTER: f64 = 250.0;
const HOVERED: f32 = 0.55;

/// Przekształcenie podane w oknie dla elementu, którego róg stoi w `at`.
fn about(mat: Mat, at: Point) -> Mat {
    mat.around(pt(-at.x, -at.y))
}

/// Element w swoim miejscu, przesunięty i powiększony na ekranie.
fn put(node: Node<Msg>, r: &Rect, mat: Mat) -> Node<Msg> {
    node.at(r.x, r.y).size(r.w, r.h).when(mat != Mat::ID, |node| node.pivot(0.0, 0.0).mat(about(mat, pt(r.x, r.y))))
}

/// Szkło, które widać przez `r`. Tapeta pod nim stoi w miejscu, więc rusza się tylko przycięcie, a warstwa ma od razu całe `all`.
fn pane(name: &str, r: &Rect, round: f32, all: &Rect, theme: &Theme) -> Node<Msg> {
    let glass = blank().at(all.x - r.x, all.y - r.y).size(all.w, all.h).glass(theme.tint, theme.solid).layer().id(name);
    blank().at(r.x, r.y).size(r.w, r.h).round(round).clip().off().kid(glass)
}

/// Cienka krawędź i światło pod nią. W stylu macOS szkło jest grubsze i światło zbiera się w dwóch rogach.
fn frame(node: Node<Msg>, round: f32, theme: &Theme, gleams: bool) -> Node<Msg> {
    let inside = Place { l: Some(1.0), t: Some(1.0), r: Some(1.0), b: Some(1.0) };
    node.round(round).edge(1.0, theme.edge).kid(light(round - 1.0, theme, gleams).place(inside))
}

/// Pierwsza litera nazwy, gdy nie ma obrazka.
fn letter(name: &str, side: f32, theme: &Theme) -> Node<Msg> {
    let first = name.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    stack([text(first).font(13.0, 600)]).size(side, side).round(side * 0.25).fill(theme.raised)
}

impl Dock {
    pub(super) fn paint(&mut self, cx: &mut Cx) -> Node<Msg> {
        let seen = self.lift_up(cx);
        self.follow(cx);
        let mut all = vec![];
        let label = self.place_label(cx);
        let theme = self.theme.clone();
        let window = rect(0.0, 0.0, cx.size.w, cx.size.h);
        if let Some((node, r, seen)) = label {
            let ink = if self.label.is_problem() { theme.danger } else { theme.text };
            let front = frame(node.ink(ink).at(r.x, r.y).size(r.w, r.h), theme.small, &theme, false).layer().id("podpis").off();
            all.push(blank().over().opacity(seen).off().kids([pane("szkło podpisu", &r, theme.small, &window, &theme), front]));
        }
        let shelf = self.shelf(cx, &theme);
        all.push(stack([]).over().opacity(seen).pivot(0.0, 0.0).mat(self.lift).kids(shelf).layer().id("półka"));
        all.extend(self.handle(cx, &theme));
        stack(all).full().ink(theme.text).context(Msg::Menu(None)).id("okno półki")
    }

    /// Ruch całej półki: unosi się na spotkanie pliku, ugina pod lądującą ikoną, chowa i zmienia miejsce. Oddaje jej krycie.
    fn lift_up(&mut self, cx: &mut Cx) -> f32 {
        const LEAVES: Curve = Curve::Bezier(0.5, 0.0, 0.9, 0.5);
        let shelf = self.plan().shelf;
        let hides = self.mode != Mode::Open;
        let thick = if self.side.upright() { shelf.w } else { shelf.h };
        let (deep, size, seen) = if self.shift.away() {
            (-(thick + 16.0), 1.0, 0.0)
        } else if hides {
            (-20.0, 0.94, 0.0)
        } else if self.hold.dropping {
            (4.0, 1.05, 1.0)
        } else {
            (0.0, 1.0, 1.0)
        };
        let (moves, fades) = if self.shift.waits() {
            (AT_ONCE, AT_ONCE)
        } else if self.shift.leaves() {
            (over(180.0, LEAVES), over(160.0, Curve::Linear).after(20.0))
        } else if self.shift.arrives().is_some() {
            (over(550.0, EASE), over(200.0, PLAIN))
        } else {
            (over(200.0, EASE), over(140.0, PLAIN))
        };
        let mut deep = cx.ease("półka w głąb", deep, moves);
        let size = cx.ease("wielkość półki", size, moves);
        let seen = cx.ease("krycie półki", seen, fades);
        let mut flat = 1.0;
        if let Some(since) = self.caught {
            const DIP: (f64, f64) = (160.0, 420.0);
            let t = ((cx.now - since - DIP.0) / DIP.1) as f32;
            if cx.still || t >= 1.0 {
                self.caught = None;
            } else if due(cx, since + DIP.0) {
                cx.soon();
                deep = keys(t, &[(0.35, -4.0), (0.7, 1.0)], EASE, deep);
                flat = keys(t, &[(0.35, 0.96), (0.7, 1.0)], EASE, 1.0);
            }
        }
        let (across, along) = (size * flat, size);
        let (sx, sy) = if self.side.upright() { (across, along) } else { (along, across) };
        let (root, (x, y)) = (self.side.root(), self.side.deep(deep));
        self.lift = if sx == 1.0 && sy == 1.0 && deep == 0.0 { Mat::ID } else { Mat::scale(sx, sy).around(pt(shelf.x + shelf.w * root.0, shelf.y + shelf.h * root.1)).then(&Mat::shift(x, y)) };
        seen
    }

    /// Trzymana ikona jest zawsze pod wskaźnikiem, także gdy półka w tym czasie się układa.
    fn follow(&mut self, cx: &mut Cx) {
        let Some((id, to)) = self.drag.as_ref().filter(|drag| drag.moved).map(|drag| (drag.id, drag.at)) else { return };
        let Some(at) = self.at(id) else { return };
        let r = self.plan().cells[at];
        let turned = self.turned(at, &r, cx.now);
        if let Some(back) = turned.back() {
            let p = back.apply(to);
            self.list[at].hand = Some(pt(p.x - r.center().x, p.y - r.center().y));
        }
    }

    fn shelf(&mut self, cx: &mut Cx, theme: &Rc<Theme>) -> Vec<Node<Msg>> {
        let plan = self.plan();
        let (side, r, round) = (self.side, plan.shelf, theme.radius + 2.0);
        let (from, long) = side.span(&r);
        let (cross, thick) = if side.upright() { (r.x, r.w) } else { (r.y, r.h) };
        let whole = if side.upright() { cx.size.h } else { cx.size.w };
        let gleams = self.style().mac_windows();
        let mut kids = vec![pane("szkło półki", &r, round, &side.lay((0.0, whole), (cross, thick)), theme)];
        // Obwódka to dwie połowy, przyczepione do końców półki. Każda jest dłuższa, niż trzeba, więc przy zmianie długości tylko się przesuwają.
        let middle = ((from + long / 2.0) * cx.scale).round() / cx.scale;
        for (name, start, end, at) in [("początek obwódki", from, middle, from), ("koniec obwódki", middle, from + long, from + long - whole)] {
            let (part, ring) = (side.lay((start, end - start), (cross, thick)), side.lay((at, whole), (cross, thick)));
            let ring = frame(blank().at(ring.x - part.x, ring.y - part.y).size(ring.w, ring.h), round, theme, gleams).layer().id(name);
            kids.push(blank().at(part.x, part.y).size(part.w, part.h).clip().off().kid(ring));
        }
        kids.extend(plan.hint.map(|r| self.hint(cx, &r, theme)));
        // Ikona pod wskaźnikiem i ta, którą ktoś trzyma, leżą nad sąsiednimi.
        let above = |cell: &Cell| cell.hand.is_some() || Some(cell.id) == self.near;
        let (top, rest): (Vec<usize>, Vec<usize>) = (0..self.list.len()).filter(|at| self.seen(&self.list[*at])).partition(|at| above(&self.list[*at]));
        for at in rest.into_iter().chain(top) {
            kids.push(self.piece(at, &plan.cells[at], cx, theme));
        }
        kids
    }

    fn piece(&mut self, at: usize, r: &Rect, cx: &mut Cx, theme: &Rc<Theme>) -> Node<Msg> {
        let now = cx.now;
        let cell = &mut self.list[at];
        if cell.from.is_some_and(|(_, start)| due(cx, start + SLIDE.ms as f64)) {
            cell.from = None;
        }
        if let Some((start, far)) = cell.ripple {
            let begin = start + 230.0 + far as f64 * 45.0;
            if cx.still || due(cx, begin + 320.0) {
                cell.ripple = None;
            } else if due(cx, begin) {
                cx.soon();
            }
        }
        if cell.from.is_some() {
            cx.soon();
        }
        // `turned` liczy razem z ruchem całej półki, a ten ma już warstwa pod spodem.
        let mat = self.placed(at, r, now);
        match self.list[at].kind {
            Kind::Divider | Kind::Edge => put(blank().off().kid(self.line(self.list[at].id, r, 0.25, 1.0, theme)), r, mat),
            Kind::Gap => self.gap(at, r, mat, cx, theme),
            Kind::Slot => self.slot(at, r, mat, cx, theme),
            _ => self.app(at, r, mat, cx, theme),
        }
    }

    /// Kreska na środku pozycji.
    fn line(&self, id: Id, r: &Rect, seen: f32, long: f32, theme: &Theme) -> Node<Msg> {
        let (w, h) = if self.side.upright() { (super::RULE, 1.0) } else { (1.0, super::RULE) };
        let long = if self.side.upright() { Mat::scale(long, 1.0) } else { Mat::scale(1.0, long) };
        blank().at((r.w - w) / 2.0, (r.h - h) / 2.0).size(w, h).round(1.0).fill(theme.text).opacity(seen).mat(long).layer().id((id, "kreska"))
    }

    /// Separator zajmuje tyle co sama kreska, ale chwyta się go także kawałek obok. Nie rośnie i nie ma podpisu.
    fn gap(&mut self, at: usize, r: &Rect, mat: Mat, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let cell = &self.list[at];
        let (id, hovered) = (cell.id, cx.hovered(cell.id) && self.drag.is_none());
        let held = cell.hand.is_some();
        let goal = if held && !cell.leaving { 0.8 } else if cell.leaving { 0.4 } else if hovered { HOVERED } else { 0.25 };
        let mut seen = cx.ease((id, "krycie"), goal, if held { AT_ONCE } else { over(150.0, PLAIN) });
        let mut long = cx.ease((id, "długość kreski"), if hovered { 1.15 } else { 1.0 }, over(300.0, EASE));
        let land = cell.land;
        let mut hand = self.hand(at, cx);
        if let Some(since) = land.filter(|_| !cx.still) {
            let t = ((cx.now - since) / 450.0) as f32;
            if t < 1.0 {
                cx.soon();
                long = keys(t, &[(0.0, 0.0)], EASE, 1.0);
            }
        }
        if let Some(since) = self.list[at].puff {
            (hand.sx, seen) = puff((cx.now - since) as f32);
            hand.sy = hand.sx;
            cx.soon();
        }
        let wide = self.side.slide(4.0);
        let area = rect(r.x - wide.0, r.y - wide.1, r.w + 2.0 * wide.0, r.h + 2.0 * wide.1);
        let line = blank().at(wide.0, wide.1).size(r.w, r.h).kid(self.line(id, r, seen, long, theme)).mat(hand.mat());
        put(blank().id(id).kid(line).drag(move |how| Msg::Pull(id, how)).context(Msg::Menu(Some(id))), &area, mat)
    }

    /// Miejsce, które ikony robią dla przeciąganego pliku.
    fn slot(&mut self, at: usize, r: &Rect, mat: Mat, cx: &mut Cx, theme: &Rc<Theme>) -> Node<Msg> {
        let (id, born) = (self.list[at].id, self.list[at].born);
        // Tam i z powrotem, po sekundzie w każdą stronę.
        let size = if cx.still {
            0.94
        } else {
            cx.soon();
            let t = ((cx.now - born) / 1000.0) as f32 % 2.0;
            0.8 + 0.14 * BOTH.at(if t > 1.0 { 2.0 - t } else { t })
        };
        let icon = self.image(at, 0.94, cx, theme).mat(Mat::scale(size, size)).opacity(0.45);
        put(blank().round(theme.small).clip().off().id(id).kid(icon), r, mat)
    }

    /// Obrazek programu na środku swojego miejsca, w warstwie namalowanej na tyle dokładnie, żeby wytrzymała powiększenie.
    fn image(&mut self, at: usize, sharp: f32, cx: &mut Cx, theme: &Rc<Theme>) -> Node<Msg> {
        let (side, thick) = (self.icon, self.icon + super::CELL);
        let cell = &self.list[at];
        let (id, name, born) = (cell.id, cell.name.clone(), cell.born);
        let (w, h) = if self.side.upright() { (thick, cell.long) } else { (cell.long, thick) };
        let held = cell.hand.is_some();
        let front = match self.art.get(&cell.target).and_then(|art| art.picture.clone()) {
            Some(image) => picture(image, side, side),
            // Litera ma cień od swojego tła, a obrazek w swoim kształcie.
            None if due(cx, born + LETTER) => letter(&name, side, theme).when(held, |node| node.shadow(0.0, 6.0, 20.0, black(0.35))),
            None => blank().size(side, side),
        };
        let node = if cell.kind == Kind::Bin {
            let full = cx.on("papiery", self.bin.full, over(400.0, EASE));
            let seen = cx.on("krycie papierów", self.bin.full, over(200.0, PLAIN));
            self.trash.node(side, sharp, theme, full, seen).layer()
        } else {
            let room = ROOM as f32;
            let shade = cell.shade.clone().filter(|_| held).map(|shade| picture(shade, side + 2.0 * room, side + 2.0 * room).at(-room, 6.0 - room));
            blank().size(side, side).kids(shade).kid(front.at(0.0, 0.0)).sharp(sharp)
        };
        node.at((w - side) / 2.0, (h - side) / 2.0).id((id, "obrazek"))
    }

    /// Przesunięcie trzymanej pozycji do wskaźnika i powrót na miejsce.
    fn hand(&mut self, at: usize, cx: &mut Cx) -> Pose {
        let goal = self.list[at].hand.map_or(REST, |hand| pose((hand.x, hand.y), HELD));
        let how = if self.list[at].hand.is_some() || self.shift.waits() { AT_ONCE } else { self.list[at].back.unwrap_or(SPRING) };
        self.glides(at, goal, how, cx)
    }

    fn glides(&mut self, at: usize, goal: Pose, how: Move, cx: &mut Cx) -> Pose {
        let id: Id = self.list[at].id;
        let x = cx.ease((id, "x"), goal.x, how);
        let y = cx.ease((id, "y"), goal.y, how);
        let size = cx.ease((id, "wielkość"), goal.sx, how);
        let now = pose((x, y), size);
        if now == goal {
            self.list[at].back = None;
        }
        now
    }

    fn app(&mut self, at: usize, r: &Rect, mat: Mat, cx: &mut Cx, theme: &Rc<Theme>) -> Node<Msg> {
        let style = self.style();
        let zoom = style.style.dock.zoom;
        let (id, kind, held) = (self.list[at].id, self.list[at].kind, self.list[at].hand);
        let taking = kind == Kind::Bin && (self.hold.feeding || self.drag.as_ref().is_some_and(|drag| drag.binned));
        let pressed = cx.pressed(id) && held.is_none();
        let beside = |other: Option<usize>| other.is_some_and(|other| self.list.get(other).is_some_and(|cell| cell.is_app() && Some(cell.id) == self.near));
        let goal = if let Some(hand) = held {
            pose((hand.x, hand.y), HELD)
        } else if taking {
            pose(self.side.deep(3.0), 1.14)
        } else if !self.docked && self.near == Some(id) {
            pose((0.0, -2.0), zoom)
        } else if !self.docked && (beside(at.checked_sub(1)) || beside(Some(at + 1))) {
            pose((0.0, -1.0), 1.06)
        } else if pressed {
            pose((0.0, 0.0), 0.92)
        } else {
            REST
        };
        let how = if held.is_some() || self.shift.waits() {
            AT_ONCE
        } else if pressed {
            over(100.0, SPRING.curve)
        } else {
            self.list[at].back.unwrap_or(SPRING)
        };
        let mut now = self.glides(at, goal, how, cx);
        let mut seen = if self.list[at].leaving { 0.75 } else { 1.0 };
        if let Some(since) = self.list[at].puff {
            let (size, left) = puff((cx.now - since) as f32);
            (now.sx, now.sy, seen) = (size, size, left);
            cx.soon();
        } else if let Some((play, since)) = self.playing(at, cx.now).filter(|_| !cx.still && held.is_none()) {
            let ms = (cx.now - since) as f32;
            if ms < play.long() {
                cx.soon();
                let (pose, fade) = play.at(ms, self.side, now);
                (now, seen) = (pose, seen * fade);
            }
        }
        // W spoczynku obraz jest piksel w piksel, a w ruchu od razu tak dokładny, jak będzie największy.
        let grows = self.docked && (self.cursor.is_some() || self.chase.is_some());
        let sharp = if grows || !now.flat() || goal != REST { zoom.max(1.2) } else { 1.0 };
        let icon = self.image(at, sharp, cx, theme).mat(now.mat()).opacity(seen);
        let mark = self.mark(at, r, theme);
        let cell = &self.list[at];
        let node = blank().sharp(sharp).kids(mark).kid(icon).id(id).role(Role::Button, cell.name.clone()).click(Msg::Press(id)).context(Msg::Menu(Some(id))).enter(Msg::Enter(id)).leave(Msg::Leave(id));
        put(node.when(kind != Kind::Bin, |node| node.drag(move |how| Msg::Pull(id, how))), r, mat)
    }

    /// Kropka przy otwartym programie, a przy aktywnym kreska w kolorze stylu. Pod ikoną „Pliki” może to być postęp.
    fn mark(&self, at: usize, r: &Rect, theme: &Theme) -> Option<Node<Msg>> {
        let cell = &self.list[at];
        if let Some(part) = self.progress(cell) {
            let (accent, rest) = (theme.accent, theme.text.fade(0.22));
            let wide = r.w - 10.0;
            let bar = blank().size(wide * part, 3.0).at(0.0, 0.0).fill(accent);
            return Some(blank().at(5.0, r.h - 3.0).size(wide, 3.0).round(2.0).clip().fill(rest).kid(bar));
        }
        let group = cell.group.as_ref().filter(|_| self.docked)?;
        let (long, ink) = if group.active { (12.0, theme.accent) } else { (4.0, theme.text.fade(0.5)) };
        // Zawsze od strony krawędzi ekranu.
        let (w, h) = if self.side.upright() { (4.0, long) } else { (long, 4.0) };
        let (x, y) = match self.side {
            Side::Bottom => ((r.w - w) / 2.0, r.h - h - 1.0),
            Side::Left => (1.0, (r.h - h) / 2.0),
            Side::Right => (r.w - w - 1.0, (r.h - h) / 2.0),
        };
        Some(blank().at(x, y).size(w, h).round(2.0).fill(ink))
    }

    /// Podpowiedź na pustej półce. W wąskim doku z boku napis biegnie wzdłuż krawędzi, od niej w głąb ekranu.
    fn hint(&mut self, cx: &mut Cx, r: &Rect, theme: &Theme) -> Node<Msg> {
        let words = Dock::hint_words();
        let ink = if self.hold.dropping || cx.hovered(HINT_ID) { theme.text } else { theme.muted };
        let (long, thick, turn) = match self.side {
            Side::Bottom => (r.w, r.h, 0.0),
            Side::Left => (r.h, r.w, 270.0),
            Side::Right => (r.h, r.w, 90.0),
        };
        let c = r.center();
        stack([text(words)]).at(c.x - long / 2.0, c.y - thick / 2.0).size(long, thick).ink(ink).when(turn != 0.0, |node| node.mat(Mat::turn(turn))).layer().id(HINT_ID)
            .role(Role::Button, pick("Przeciągnij tu skrót z pulpitu", "Drag a shortcut here from the desktop")).drag(Msg::Hint).click(Msg::OpenPicker).enter(Msg::Enter(HINT_ID.into())).leave(Msg::Leave(HINT_ID.into()))
    }

    /// Uchwyt widoczny na jasnym i ciemnym tle: jasna kreska z ciemnym obrysem.
    fn handle(&self, cx: &mut Cx, theme: &Theme) -> Option<Node<Msg>> {
        let gone = self.shift.away();
        let seen = cx.ease("uchwyt", if self.mode == Mode::Handle && !gone { 0.9 } else { 0.0 }, over(160.0, PLAIN));
        let whole = if self.side.upright() { cx.size.h } else { cx.size.w };
        let across = match self.side {
            Side::Bottom => cx.size.h - 7.0,
            Side::Left => 3.0,
            Side::Right => cx.size.w - 7.0,
        };
        let r = self.side.lay((whole / 2.0 - 36.0, 72.0), (across, 4.0)).grow(1.0);
        let inside = Place { l: Some(1.0), t: Some(1.0), r: Some(1.0), b: Some(1.0) };
        (seen > 0.0 && !gone).then(|| blank().at(r.x, r.y).size(r.w, r.h).round(3.0).edge(1.0, black(0.35)).kid(blank().place(inside).round(2.0).fill(theme.accent)).opacity(seen).off().layer().id("uchwyt"))
    }

    /// Miejsce pozycji bez ruchu całej półki.
    fn placed(&self, at: usize, r: &Rect, now: f64) -> Mat {
        let cell = &self.list[at];
        let (x, y) = slid(cell, now);
        let (rx, ry) = self.side.deep(ripples(cell, now));
        let (px, py) = self.side.slide(self.pushed.get(at).copied().unwrap_or(0.0));
        let root = self.side.root();
        let grown = Mat::scale(cell.size, cell.size).around(pt(r.x + r.w * root.0, r.y + r.h * root.1));
        Mat::shift(x + rx, y + ry).then(&grown).then(&Mat::shift(px, py))
    }

    /// Od miejsca w spoczynku do obecnego, razem z ruchem całej półki.
    pub(super) fn turned(&self, at: usize, r: &Rect, now: f64) -> Mat {
        self.placed(at, r, now).then(&self.lift)
    }
}

/// Jak wysoko podskoczył sąsiad lądującej ikony.
fn ripples(cell: &Cell, now: f64) -> f32 {
    let Some((start, far)) = cell.ripple else { return 0.0 };
    let t = OUT.at(((now - start - 230.0 - far as f64 * 45.0) / 320.0) as f32);
    9.0 / far * (1.0 - (2.0 * t - 1.0).abs())
}
