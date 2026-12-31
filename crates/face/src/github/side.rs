//! Lewa strona: organizacje, pod każdą jej przypięte repozytoria, i konto na dole. Kolejność zmienia się myszą albo Alt ze strzałkami,
//! a organizacja jedzie razem ze swoimi przypiętymi.

use super::{
    data::{self, Account, Trouble, Visit},
    kit::{lit, tests, Kit},
    owner_of, short_name, Ask, GitHub, Msg, Wait,
};
use crate::{news::GITHUB, reel::Reel, theme};
use canvas::{
    color::black,
    curve::{over, Curve, Move, PLAIN, SPRING},
    field::{Field, Style},
    geom::{Edges, Mat},
    node::{blank, column, icon, row, stack, text, Cursor, Drag, Id, Node, Place as At, Ring, Role},
    stage::Cx,
};
use serde_json::Value;
use words::{pick, say};

pub const LIST: &str = "owners";
/// Tyle przypiętych stoi pod organizacją; reszta jest w zakładce.
const SHOWN: usize = 6;
/// Tyle ręka może zadrżeć przy zwykłym kliknięciu.
const FAR: f32 = 4.0;
/// Tak blisko brzegu lista sama się przewija, i tyle pikseli na milisekundę.
const EDGE: f32 = 28.0;
const SPEED: f32 = 0.36;
const SLIDE: Move = over(180.0, Curve::Bezier(0.2, 0.8, 0.2, 1.0));
const SHADE: Move = over(120.0, PLAIN);

const LINE: f32 = 40.0;
const NAIL: f32 = 28.0;
const GAP: f32 = 2.0;

const FOLD: &str = r#"<svg viewBox="0 0 20 20"><path d="m6.5 8.5 3.5 3.5 3.5-3.5"/></svg>"#;
const CROSS: &str = r#"<svg viewBox="0 0 20 20"><path d="m6.5 6.5 7 7m0-7-7 7"/></svg>"#;
const PLUS: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 4.5v11M4.5 10h11"/></svg>"#;

pub fn wide(big: bool) -> f32 {
    if big { 256.0 } else { 220.0 }
}

/// Co człowiek trzyma.
#[derive(Clone, PartialEq, Debug)]
pub enum Grip {
    Owner(String),
    Nail(String, String),
}

struct Held {
    grip: Grip,
    from: f32,
    /// Jak daleko od góry elementu go złapano.
    off: f32,
    moved: bool,
    changed: bool,
    /// Kolejność, którą widać, dopóki nie puści.
    order: Vec<String>,
    /// Góra elementu w treści listy.
    top: f32,
    /// Kiedy lista ostatnio sama się przewinęła.
    rolled: f64,
}

#[derive(Default)]
pub struct Adding {
    pub field: Field,
    note: String,
    /// Człowiek mógł w międzyczasie zrezygnować albo wpisać coś innego.
    asked: Option<u64>,
}

#[derive(Default)]
pub struct Aside {
    pub reel: Reel,
    pub adding: Option<Adding>,
    held: Option<Held>,
    /// Kiedy coś zmieniło miejsce: przez chwilę wszystko dojeżdża na swoje.
    settled: Option<f64>,
}

impl Aside {
    fn moving(&self) -> Option<&Held> {
        self.held.as_ref().filter(|held| held.moved)
    }
    pub fn order(&self) -> Option<&Vec<String>> {
        self.moving().filter(|held| matches!(held.grip, Grip::Owner(_))).map(|held| &held.order)
    }
}

/// Organizacja na liście i to, co pod nią widać.
struct Group {
    account: Account,
    pins: Vec<data::Repo>,
    /// Ile jest wszystkich przypiętych.
    all: usize,
    folded: bool,
}

impl Group {
    fn rows(&self) -> usize {
        if self.folded || self.all == 0 { 0 } else { self.pins.len() + usize::from(self.all > SHOWN) }
    }
    fn high(&self) -> f32 {
        LINE + if self.rows() == 0 { 0.0 } else { 7.0 + NAIL * self.rows() as f32 }
    }
}

/// Wiersz z twarzą i nazwą.
pub fn line(cx: &mut Cx, kit: &Kit, id: Id, kids: Vec<Node<Msg>>) -> Node<Msg> {
    let on = lit(cx, id);
    let fill = cx.on(id.of("fill"), on, SHADE);
    row(kids).id(id).gap(10.0).h(LINE).pad(Edges::css(0.0, 10.0, 0.0, 8.0)).round(12.0).fill(kit.theme.raised.fade(fill)).ring(Ring::Off).shrink(0.0)
}

/// Twarz rośnie pod wskaźnikiem.
pub fn face(cx: &mut Cx, id: Id, on: bool, face: Node<Msg>) -> Node<Msg> {
    let grown = 1.0 + 0.1 * cx.on(id.of("face"), on, SPRING);
    face.mat(Mat::scale(grown, grown)).shrink(0.0)
}

/// „Dodaj…” z plusem, który obraca się pod wskaźnikiem.
pub fn plus(cx: &mut Cx, kit: &Kit, id: Id, name: &str) -> Node<Msg> {
    let theme = &kit.theme;
    let on = lit(cx, id);
    let turned = 90.0 * cx.on(id.of("turn"), on, SPRING);
    let sign = stack([icon(PLUS, 14.0).mat(Mat::turn(turned))]).size(26.0, 26.0).round(8.0).edge(1.5, theme.edge);
    let on = cx.hovered(id);
    let sign = face(cx, id, on, sign);
    line(cx, kit, id, vec![sign, text(name).flex()]).ink(if on { theme.text } else { theme.muted })
}

fn owner_id(login: &str) -> Id {
    Id::from("owner").of(login)
}
fn nail_id(login: &str, repo: &str) -> Id {
    Id::from("nail").of(login).of(repo)
}

impl GitHub {
    fn groups(&self) -> Vec<Group> {
        let order = |login: &str| self.side.moving().filter(|held| matches!(&held.grip, Grip::Nail(owner, _) if owner == login)).map(|held| &held.order);
        self.everyone().into_iter().map(|account| {
            let mut pins: Vec<_> = self.owners.pinned(&account.login).into_iter().map(|pinned| pinned.repo).collect();
            let all = pins.len();
            pins.truncate(SHOWN);
            if let Some(order) = order(&account.login) {
                pins.sort_by_key(|repo| order.iter().position(|name| *name == repo.name).unwrap_or(usize::MAX));
            }
            Group { folded: self.data.folded.contains(&account.login), account, pins, all }
        }).collect()
    }

    fn above(&self) -> f32 {
        // „Wszystko” ma pod sobą większy odstęp.
        let pad = if !self.big { 14.0 } else if theme::look().mac_windows() { 2.0 } else { 18.0 };
        pad + LINE + 8.0 + GAP
    }

    /// Nazwa, góra i wysokość każdego elementu, z którym trzymany może się zamienić.
    fn places(&self, grip: &Grip) -> Vec<(String, f32, f32)> {
        let mut top = self.above();
        let mut all = Vec::new();
        for group in self.groups() {
            let high = group.high();
            match grip {
                Grip::Owner(_) => all.push((group.account.login, top, high)),
                Grip::Nail(owner, _) if *owner == group.account.login && !group.folded => {
                    return group.pins.into_iter().enumerate().map(|(at, repo)| (repo.name, top + LINE + 1.0 + NAIL * at as f32, NAIL)).collect();
                }
                Grip::Nail(..) => {}
            }
            top += high + GAP;
        }
        all
    }

    /* ---- przestawianie ---- */

    pub(super) fn hold(&mut self, grip: Grip, drag: Drag, cx: &mut Cx) {
        let Some(pointer) = cx.pointer else { return };
        match drag {
            Drag::Down { .. } => {
                let Some(y) = self.spot_of(pointer.y, cx) else { return };
                let places = self.places(&grip);
                let name = match &grip { Grip::Owner(name) | Grip::Nail(_, name) => name };
                let Some(top) = places.iter().find(|place| place.0 == *name).map(|place| place.1) else { return };
                let order = places.into_iter().map(|place| place.0).collect();
                self.side.held = Some(Held { grip, from: pointer.y, off: y - top, moved: false, changed: false, order, top, rolled: cx.now });
            }
            Drag::Move { .. } => {
                let Some(held) = &mut self.side.held else { return };
                held.moved |= (pointer.y - held.from).abs() > FAR;
                self.follow(pointer.y, cx);
            }
            Drag::Up { .. } => self.put(true, cx),
            Drag::Lost => self.put(false, cx),
        }
        cx.redraw();
    }

    /// Miejsce wskaźnika w treści listy.
    fn spot_of(&self, y: f32, cx: &mut Cx) -> Option<f32> {
        let frame = cx.place(LIST)?;
        Some(y - frame.y + self.side.reel.now(cx, LIST.into()))
    }

    /// Trzymany element jest tam, gdzie wskaźnik, a sąsiad ustępuje, gdy minie się jego połowę.
    fn follow(&mut self, y: f32, cx: &mut Cx) {
        let Some(y) = self.spot_of(y, cx) else { return };
        let Some(mut held) = self.side.held.take().filter(|held| held.moved) else { return };
        held.top = y - held.off;
        let name = match &held.grip { Grip::Owner(name) | Grip::Nail(_, name) => name.clone() };
        let grip = held.grip.clone();
        self.side.held = Some(held);
        loop {
            let places = self.places(&grip);
            let Some(at) = places.iter().position(|place| place.0 == name) else { return };
            let Some(held) = &mut self.side.held else { return };
            let middle = |at: usize| places[at].1 + places[at].2 / 2.0;
            let next = if at > 0 && held.top < middle(at - 1) {
                at - 1
            } else if at + 1 < places.len() && held.top + places[at].2 > middle(at + 1) {
                at + 1
            } else {
                return;
            };
            held.order = places.iter().map(|place| place.0.clone()).collect();
            held.order.swap(at, next);
            held.changed = true;
        }
    }

    /// Puszcza to, co trzymane: na nowym miejscu albo z powrotem na starym.
    fn put(&mut self, keep: bool, cx: &mut Cx) {
        let Some(held) = self.side.held.take().filter(|held| held.moved) else { return };
        self.side.settled = Some(cx.now);
        if keep && held.changed {
            self.arranged(held.grip, held.order);
        }
    }

    fn arranged(&mut self, grip: Grip, order: Vec<String>) {
        match grip {
            Grip::Owner(_) => self.arrange(order),
            Grip::Nail(owner, _) => self.arrange_pins(owner, order),
        }
    }

    /// Escape odkłada trzymane na miejsce, a okienka nie zamyka.
    pub(super) fn put_back(&mut self, cx: &mut Cx) -> bool {
        let moving = self.side.moving().is_some();
        if moving {
            self.put(false, cx);
            cx.redraw();
        }
        moving
    }

    /// Alt ze strzałką przestawia to, co ma klawiaturę.
    pub(super) fn shift(&mut self, way: isize, cx: &mut Cx) -> bool {
        let Some(focus) = cx.focus_id() else { return false };
        let found = self.groups().into_iter().find_map(|group| {
            let login = group.account.login;
            let nail = group.pins.iter().find(|repo| nail_id(&login, &repo.name) == focus).map(|repo| repo.name.clone());
            let own = [owner_id(&login), Id::from("fold").of(&login), Id::from("drop").of(&login), Id::from("rest").of(&login)].contains(&focus);
            nail.map(|name| (Grip::Nail(login.clone(), name.clone()), name)).or_else(|| own.then(|| (Grip::Owner(login.clone()), login)))
        });
        let Some((grip, name)) = found else { return false };
        let mut order: Vec<String> = self.places(&grip).into_iter().map(|place| place.0).collect();
        let at = order.iter().position(|one| *one == name).unwrap_or(0);
        if let Some(next) = at.checked_add_signed(way).filter(|next| *next < order.len()) {
            order.swap(at, next);
            self.side.settled = Some(cx.now);
            self.arranged(grip, order);
            self.side.reel.show(focus);
            cx.redraw();
        }
        true
    }

    /// Lista jedzie sama, gdy trzymane jest przy jej brzegu.
    fn roll_held(&mut self, cx: &mut Cx) {
        let (now, Some(pointer), Some(frame)) = (cx.now, cx.pointer, cx.place(LIST)) else { return };
        let Some(held) = self.side.held.as_mut().filter(|held| held.moved) else { return };
        let ms = (now - std::mem::replace(&mut held.rolled, now)).clamp(0.0, 50.0) as f32;
        let way = if pointer.y < frame.y + EDGE { -1.0 } else if pointer.y > frame.bottom() - EDGE { 1.0 } else { return };
        let far = cx.roll(LIST).map_or(0.0, |(seen, all)| (all.h - seen.h).max(0.0));
        let to = (self.side.reel.at() + way * SPEED * ms).clamp(0.0, far);
        if (way < 0.0 && self.side.reel.at() > 0.0) || (way > 0.0 && self.side.reel.at() < far) {
            self.side.reel.go(to);
            cx.soon();
        }
        self.follow(pointer.y, cx);
    }

    /* ---- dodawanie ---- */

    pub(super) fn start_adding(&mut self, cx: &mut Cx) {
        let adding = Adding { field: Field::new().named("added-name").most(300), ..Adding::default() };
        adding.field.focus(cx);
        self.side.adding = Some(adding);
    }

    pub(super) fn add(&mut self) {
        let Some(name) = self.side.adding.as_ref().map(|adding| adding.field.text().trim().to_owned()) else { return };
        if name.is_empty() {
            self.side.adding = None;
            return;
        }
        let asked = self.ask(Ask::AddOwner(name), Wait::Add);
        if let Some(adding) = &mut self.side.adding {
            (adding.asked, adding.note) = (Some(asked), pick("Szukam…", "Searching…").into());
        }
    }

    pub(super) fn added(&mut self, turn: u64, reply: Result<Value, Trouble>, cx: &mut Cx) {
        let mine = self.side.adding.as_ref().is_some_and(|adding| adding.asked == Some(turn));
        match reply.and_then(data::read::<Visit>) {
            Ok(visit) => {
                let account = visit.account.clone();
                let now = self.unix();
                self.owners.visit(&account.login).put(visit, now);
                if !self.own(&account.login) && !self.data.added.iter().any(|each| each.login == account.login) {
                    self.data.added.push(account.clone());
                }
                self.ask_pins();
                if mine {
                    self.side.adding = None;
                    self.choose(account.login, cx);
                }
            }
            Err(trouble) => if let Some(adding) = self.side.adding.as_mut().filter(|_| mine) {
                adding.note = if trouble.message.is_empty() { pick("Brak połączenia z GitHubem.", "No connection to GitHub.").into() } else { trouble.message };
            },
        }
    }

    /* ---- obraz ---- */

    pub(super) fn aside(&mut self, cx: &mut Cx, kit: &Kit) -> Node<Msg> {
        self.roll_held(cx);
        if self.side.settled.is_some_and(|at| cx.now - at > 200.0) {
            self.side.settled = None;
        }
        let theme = &kit.theme;
        let mac = self.big && theme::look().mac_windows();
        let groups = self.groups();
        let inside = self.trail.last().map(|place| place.look.repo().to_owned()).unwrap_or_default();
        let nailed = groups.iter().any(|group| !group.folded && group.pins.iter().any(|repo| repo.name == inside));
        let fresh = |fits: &dyn Fn(&str) -> bool| self.data.now.iter().flat_map(|now| &now.changes).filter(|change| self.marks.contains(&change.base.id) && fits(&change.base.repo)).count();
        let everything = pick("Wszystko", "Everything");
        let mark = stack([icon(GITHUB, 18.0).filled()]).size(26.0, 26.0).round(8.0).fill(theme.raised);
        let mut kids = vec![self.owner(cx, kit, "", everything, mark, fresh(&|_| true), self.owner.is_empty() && !nailed).margin(Edges { b: 8.0, ..Edges::default() })];
        let mut top = self.above();
        for group in &groups {
            let high = group.high();
            kids.push(self.group(cx, kit, group, top, &inside, nailed, &fresh));
            top += high + GAP;
        }
        let add = pick("Dodaj organizację", "Add organization");
        kids.push(plus(cx, kit, "add".into(), add).click(Msg::Add).tip(pick("Dodaj organizację albo osobę z GitHuba", "Add an organization or a person from GitHub")).role(Role::Button, add));
        let (down, across) = (if self.big { 18.0 } else { 14.0 }, if self.big { 12.0 } else { 10.0 });
        let list = column(kids).gap(GAP).pad(Edges::css(if mac { 2.0 } else { down }, across, down, across));
        let mut parts = Vec::new();
        if mac {
            parts.push(blank().h(52.0).shrink(0.0).grip());
        }
        parts.push(self.side.reel.node(cx, LIST.into(), list, Msg::Nav).grow(1.0));
        if let Some(adding) = &mut self.side.adding {
            let style = Style { hint: pick("Nazwa albo adres", "Name or address").into(), faint: theme.muted, ..Style::default() };
            let name = pick("Nazwa organizacji albo adres jej strony", "Name of an organization or the address of its page");
            let field = adding.field.node(cx, &style, Msg::Adding).role(Role::Input, name).h(34.0).pad(Edges::sides(0.0, 12.0)).round(12.0).fill(theme.raised);
            let note = (!adding.note.is_empty()).then(|| kit.small(&adding.note).lines(0).line(16.8).pad(Edges::css(6.0, 10.0, 2.0, 10.0)));
            parts.push(column([field].into_iter().chain(note)).pad(Edges::css(0.0, 10.0, 6.0, 10.0)).shrink(0.0));
        }
        parts.extend(self.account_button(cx, kit));
        let whole = column(parts).w(wide(self.big)).shrink(0.0).fill(theme.shade);
        if !self.big {
            return whole.corners([21.0, 0.0, 0.0, 21.0]);
        }
        whole.pad(Edges { r: 1.0, ..Edges::default() }).kid(blank().w(1.0).fill(theme.line).place(At { t: Some(0.0), r: Some(0.0), b: Some(0.0), l: None }))
    }

    /// Przycisk konta z listy; tło ma wiersz, w którym stoi.
    #[allow(clippy::too_many_arguments)]
    fn owner(&self, cx: &mut Cx, kit: &Kit, login: &str, name: &str, picture: Node<Msg>, fresh: usize, current: bool) -> Node<Msg> {
        let id = owner_id(login);
        let on = self.side.moving().is_none() && cx.hovered(id);
        let mut kids = vec![face(cx, id, on, picture), text(name).font(13.0, if current { 600 } else { 400 }).flex()];
        kids.extend((fresh > 0).then(|| kit.badge(fresh, false)));
        let tip = if login.is_empty() { name.to_owned() } else { format!("{login}\n{}", pick("Przeciągnij, żeby przestawić", "Drag to move")) };
        line(cx, kit, id, kids).when(current, |line| line.fill(kit.theme.raised)).click(Msg::Owner(login.to_owned())).tip(tip).role(Role::Item(current), name)
    }

    /// Mały, drugi przycisk w wierszu organizacji.
    #[allow(clippy::too_many_arguments)]
    fn small(&self, cx: &mut Cx, kit: &Kit, id: Id, svg: &str, turned: f32, shown: f32, name: String, title: &str, click: Msg) -> Node<Msg> {
        let theme = &kit.theme;
        let on = lit(cx, id);
        let turned = cx.ease(id.of("turn"), turned, SPRING);
        stack([icon(svg, 16.0).mat(Mat::turn(turned))]).size(24.0, 24.0).round(12.0).ink(if on { theme.text } else { theme.muted }).when(on, |node| node.fill(theme.edge)).opacity(cx.ease(id.of("shown"), shown, over(140.0, PLAIN)).max(0.001))
            .id(id).ring(Ring::Off).click(click).tip(title).role(Role::Button, name).shrink(0.0)
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn group(&self, cx: &mut Cx, kit: &Kit, group: &Group, top: f32, inside: &str, nailed: bool, fresh: &dyn Fn(&dyn Fn(&str) -> bool) -> usize) -> Node<Msg> {
        let theme = &kit.theme;
        let Account { login, name, avatar } = &group.account;
        let whole = Id::from("group").of(login);
        let (owner, fold, drop) = (owner_id(login), Id::from("fold").of(login), Id::from("drop").of(login));
        let current = *login == self.owner && !nailed;
        let row_id = whole.of("line");
        // Dopóki coś trzyma ręka, reszta nie odpowiada na wskaźnik.
        let free = self.side.moving().is_none();
        let hovered = free && cx.hovered(row_id);
        let near = hovered || free && [owner, fold, drop].into_iter().any(|id| cx.focused(id));
        let hold = |grip: Grip| move |drag| Msg::Hold(grip.clone(), drag);
        let mut small = Vec::new();
        if group.all > 0 {
            let title = if group.folded { pick("Pokaż przypięte", "Show pinned") } else { pick("Zwiń przypięte", "Fold pinned") };
            small.push(self.small(cx, kit, fold, FOLD, if group.folded { -90.0 } else { 0.0 }, if near || group.folded { 1.0 } else { 0.0 }, format!("{title}: {name}"), title, Msg::Fold(login.clone(), !group.folded)));
        }
        if self.is_added(login) {
            let title = pick("Usuń z listy", "Remove from the list");
            let turned = if lit(cx, drop) { 90.0 } else { 0.0 };
            small.push(self.small(cx, kit, drop, CROSS, turned, if near { 1.0 } else { 0.7 }, format!("{title}: {name}"), title, Msg::Remove(login.clone())));
        }
        let ringed = cx.ringed(owner);
        let count = fresh(&|repo| owner_of(repo) == login);
        let mut button = self.owner(cx, kit, login, name, kit.face(login, avatar, 26.0, 8.0), count, current).flex().drag(hold(Grip::Owner(login.clone())));
        // Wiersz ma jedno tło, razem z małymi przyciskami.
        button.look.fill = None;
        if ringed {
            button = button.fill(theme.raised);
        }
        if let Some(last) = small.last_mut() {
            button.lay.pad.r = 4.0;
            last.lay.margin.r = 6.0;
        }
        let fill = cx.on(row_id.of("fill"), hovered || current, SHADE);
        let mut kids = vec![row([button].into_iter().chain(small)).id(row_id).round(12.0).fill(theme.raised.fade(fill))];
        if group.rows() > 0 {
            let mut nails: Vec<_> = group.pins.iter().enumerate().map(|(at, repo)| {
                let id = nail_id(login, &repo.name);
                let on = repo.name == inside;
                let (over_it, shown) = (free && cx.hovered(id), on || if free { lit(cx, id) } else { self.side.moving().is_some_and(|held| held.grip == Grip::Nail(login.clone(), repo.name.clone())) });
                let grown = 1.0 + 0.35 * cx.on(id.of("dot"), over_it, SPRING);
                let fill = cx.on(id.of("fill"), shown, SHADE);
                let mut kids = vec![kit.dot(repo.ci).mat(Mat::scale(grown, grown)).shrink(0.0), text(short_name(&repo.name)).font(13.0, if on { 600 } else { 400 }).flex()];
                let new = fresh(&|name| name == repo.name);
                kids.extend((new > 0).then(|| kit.badge(new, true)));
                let known = tests(repo.ci);
                let tip = if known.is_empty() { repo.name.clone() } else { format!("{}\n{known}", repo.name) };
                let nail = row(kids).id(id).gap(9.0).h(NAIL).pad(Edges::css(0.0, 8.0, 0.0, 17.0)).round(9.0).ink(if shown { theme.text } else { theme.muted }).fill(theme.raised.fade(fill)).ring(Ring::Off).shrink(0.0)
                    .click(Msg::Nail(repo.name.clone())).tip(tip).role(Role::Item(on), short_name(&repo.name));
                let grip = Grip::Nail(login.clone(), repo.name.clone());
                self.stand(cx, kit, nail.drag(hold(grip.clone())), &grip, id, top, LINE + 1.0 + NAIL * at as f32)
            }).collect();
            if group.all > SHOWN {
                let id = Id::from("rest").of(login);
                let on = lit(cx, id);
                let fill = cx.on(id.of("fill"), on, SHADE);
                let words = say!("Jeszcze {}", "{} more", group.all - SHOWN);
                nails.push(row([text(&words).font(12.0, 400).flex()]).id(id).h(NAIL).pad(Edges::css(0.0, 8.0, 0.0, 34.0)).round(9.0).ink(if on { theme.text } else { theme.muted }).fill(theme.raised.fade(fill)).ring(Ring::Off).shrink(0.0)
                    .click(Msg::Rest(login.clone())).drag(hold(Grip::Owner(login.clone()))).role(Role::Button, words));
            }
            kids.push(column(nails).margin(Edges::css(1.0, 0.0, 6.0, 0.0)));
        }
        self.stand(cx, kit, column(kids).id(whole).round(12.0).shrink(0.0), &Grip::Owner(login.clone()), whole, 0.0, top)
    }

    /// Trzymane unosi się nad resztą i idzie za ręką, a to, co zmieniło miejsce, dojeżdża na nowe. `top` liczy się od `base`.
    #[allow(clippy::too_many_arguments)]
    fn stand(&self, cx: &mut Cx, kit: &Kit, node: Node<Msg>, grip: &Grip, id: Id, base: f32, top: f32) -> Node<Msg> {
        let held = self.side.moving().filter(|held| held.grip == *grip);
        let slow = self.side.moving().is_some() || self.side.settled.is_some();
        let to = held.map_or(top, |held| held.top - base);
        let at = cx.ease(id.of("top"), to, if held.is_none() && slow { SLIDE } else { over(0.0, PLAIN) });
        let node = if (at - top).abs() > 0.01 { node.mat(Mat::shift(0.0, at - top)) } else { node };
        match held {
            Some(_) => node.fill(kit.theme.solid).ink(kit.theme.text).shadow(0.0, 8.0, 24.0, black(0.3)).cursor(Cursor::Move).layer(),
            None => node,
        }
    }
}
