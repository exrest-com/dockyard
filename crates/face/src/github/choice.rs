//! Lista gałęzi w kodzie repozytorium: przycisk z obecną nazwą i lista na szkle, także z klawiatury.

use super::{data::Look, kit::Kit, GitHub, Msg};
use crate::{keys, popup::ROOM, reel::Reel};
use canvas::{
    color::black,
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat},
    node::{column, icon, row, text, Id, Node, Ring, Role},
    stage::{Cx, Key},
    text::Type,
};
use words::pick;

pub const LIST: &str = "branches";
/// Odstęp od przycisku i od brzegu okienka.
const GAP: f32 = 6.0;
const EDGE: f32 = 8.0;
const HIGHEST: f32 = 320.0;
const ROW: f32 = 32.0;
/// Dwie litery szybko po sobie to początek słowa, a nie dwa skoki.
const TYPING: f64 = 700.0;

const ARROW: &str = r#"<svg viewBox="0 0 20 20"><path d="m6 8 4 4 4-4"/></svg>"#;
const TICK: &str = r#"<svg viewBox="0 0 20 20"><path d="m4.5 10.5 3.6 3.6 7.4-8"/></svg>"#;

#[derive(Default)]
pub struct Choice {
    pub open: bool,
    pub active: usize,
    pub reel: Reel,
    typed: String,
    since: f64,
}

impl Choice {
    pub fn close(&mut self) {
        *self = Choice::default();
    }
    pub fn toggle(&mut self, now: usize) {
        *self = Choice { open: !self.open, ..Choice::default() };
        self.mark(now);
    }
    fn mark(&mut self, at: usize) {
        self.active = at;
        self.reel.show(Id::from(LIST).of(at));
    }
}

fn named(branch: &str) -> String {
    if branch.len() == 40 && branch.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) { format!("commit {}", &branch[..7]) } else { branch.to_owned() }
}

impl GitHub {
    /// Gałęzie do wyboru i obecna; bez wyboru nie ma też przycisku.
    fn branch_names(&self) -> Option<(Vec<String>, usize)> {
        let files = self.trail.last()?.read.as_ref()?.files().filter(|files| files.branches.len() > 1)?;
        let mut all = files.branches.clone();
        let at = all.iter().position(|name| *name == files.branch).unwrap_or_else(|| {
            all.insert(0, files.branch.clone());
            0
        });
        Some((all, at))
    }
    pub(super) fn branch_now(&self) -> usize {
        self.branch_names().map_or(0, |(_, at)| at)
    }

    pub(super) fn pick_branch(&mut self, at: usize, cx: &mut Cx) {
        self.choice.close();
        let Some((names, now)) = self.branch_names() else { return };
        if at != now && at < names.len() {
            let look = Look::files(self.trail.last().map_or("", |place| place.look.repo()), Some(&names[at]), "");
            self.go(look, true, cx);
        }
    }

    pub(super) fn branch_button(&self, cx: &mut Cx, kit: &Kit) -> Option<Node<Msg>> {
        let (names, now) = self.branch_names()?;
        let theme = &kit.theme;
        let id = Id::from("branch");
        let (hovered, open) = (cx.hovered(id), self.choice.open);
        let turned = cx.on(id.of("turn"), open, over(250.0, EASE));
        let down = cx.on(id.of("down"), hovered && !open, over(250.0, EASE));
        let fill = cx.tint(id.of("fill"), if hovered || open { theme.edge } else { theme.raised }, over(150.0, PLAIN));
        let name = named(&names[now]);
        let arrow = icon(ARROW, 16.0).stroke(1.7).ink(theme.muted).shrink(0.0).mat(Mat::turn(180.0 * turned).then(&Mat::shift(0.0, down)));
        Some(row([text(&name).shrink(1.0), arrow]).gap(6.0).max_w(220.0).h(34.0).pad(Edges::css(0.0, 7.0, 0.0, 12.0)).round(12.0).fill(fill).shrink(0.0).id(id).click(Msg::Branch).tip(pick("Gałąź", "Branch"))
            .role(Role::Button, pick("Gałąź", "Branch")).value(name))
    }

    /// Lista nad całym oknem.
    pub(super) fn branches(&mut self, cx: &mut Cx, kit: &Kit) -> Option<Node<Msg>> {
        let (names, now) = self.branch_names().filter(|_| self.choice.open)?;
        let button = cx.place("branch")?;
        let theme = &kit.theme;
        // Miejsca liczą się w karcie, a karta stoi w oknie z zapasem na cień.
        let (dx, dy) = if self.big { (0.0, 0.0) } else { ROOM };
        let (wide, high) = (cx.size.w - 2.0 * dx, cx.size.h - 2.0 * dy);
        let (x, y) = (button.x - dx, button.y - dy);
        let weight = |at: usize| if at == now { 600 } else { 400 };
        let widest = names.iter().enumerate().map(|(at, name)| cx.words().width(&named(name), Type { size: 12.5, weight: weight(at), line: 17.0, ..Type::default() })).fold(0.0, f32::max);
        let w = (widest.ceil() + 54.0).clamp(button.w, 360.0);
        let whole = (names.len() as f32 * ROW + 10.0).min(HIGHEST);
        let (below, above) = (high - EDGE - y - button.h - GAP, y - GAP - EDGE);
        let up = whole > below && above > below;
        let h = whole.min((if up { above } else { below }).max(80.0));
        let left = if x + w > wide - EDGE { x + button.w - w } else { x };
        let top = if up { y - GAP - h } else { y + button.h + GAP };
        let rows = names.iter().enumerate().map(|(at, name)| {
            let name = named(name);
            let tick = icon(TICK, 15.0).stroke(2.1).ink(theme.accent).opacity(if at == now { 1.0 } else { 0.0 }).shrink(0.0);
            row([tick, text(&name).font(12.5, weight(at)).line(17.0).flex()]).gap(8.0).h(ROW).pad(Edges::css(5.0, 13.0, 5.0, 8.0)).round(11.0).shrink(0.0).when(at == self.choice.active, |row| row.fill(theme.raised))
                .id(Id::from(LIST).of(at)).ring(Ring::Off).skip().enter(Msg::BranchOver(at)).click(Msg::BranchPick(at)).role(Role::Item(at == now), name)
        });
        let list = column(rows).pad(Edges::all(5.0));
        let come = cx.enter(Id::from(LIST).of("come"), 0.0, 1.0, over(160.0, EASE));
        let mat = Mat::scale(0.97 + 0.03 * come, 0.97 + 0.03 * come).then(&Mat::shift(0.0, (1.0 - come) * if up { 6.0 } else { -6.0 }));
        let (left, top) = (left.clamp(EDGE, (wide - EDGE - w).max(EDGE)), top.clamp(EDGE, (high - EDGE - h).max(EDGE)));
        Some(column([self.choice.reel.node(cx, LIST.into(), list, Msg::BranchRoll)]).size(w, h).at(left, top).round(16.0).glass(theme.tint, theme.solid).edge(1.0, theme.edge).shadow(0.0, 12.0, 34.0, black(0.34)).shadow(0.0, 2.0, 8.0, black(0.22))
            .mat(mat).pivot(0.5, if up { 1.0 } else { 0.0 }).opacity(come.max(0.001)).layer().solid().id("branch-list"))
    }

    /// Klawisze przycisku i otwartej listy.
    pub(super) fn choice_key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        const PAGE: usize = 8;
        if !self.choice.open && !cx.focused("branch") {
            return false;
        }
        let Some((names, now)) = self.branch_names() else { return false };
        let (at, last) = (self.choice.active, names.len() - 1);
        match key {
            Key::Typed(letter) if !letter.trim().is_empty() || self.choice.open && !self.choice.typed.is_empty() => {
                if !self.choice.open {
                    self.choice.toggle(now);
                }
                let choice = &mut self.choice;
                if cx.now - choice.since > TYPING {
                    choice.typed.clear();
                }
                choice.typed.push_str(&letter.to_lowercase());
                choice.since = cx.now;
                // Ta sama litera kilka razy chodzi po kolejnych.
                let first = choice.typed.chars().next().unwrap_or_default();
                let one = choice.typed.chars().all(|each| each == first);
                let wanted = if one { first.to_string() } else { choice.typed.clone() };
                let from = choice.active + usize::from(one);
                if let Some(at) = (0..names.len()).map(|step| (from + step) % names.len()).find(|at| named(&names[*at]).to_lowercase().starts_with(&wanted)) {
                    choice.mark(at);
                }
            }
            Key::Down(_, mods) if mods.ctrl => return false,
            Key::Down(code, mods) if self.choice.open => match *code {
                keys::ESCAPE => self.choice.close(),
                keys::ENTER | keys::SPACE => self.pick_branch(at, cx),
                keys::UP if mods.alt => self.pick_branch(at, cx),
                // Dalej idzie jak zwykle.
                keys::TAB => {
                    self.pick_branch(at, cx);
                    return false;
                }
                keys::DOWN => self.choice.mark((at + 1).min(last)),
                keys::UP => self.choice.mark(at.saturating_sub(1)),
                keys::PAGE_DOWN => self.choice.mark((at + PAGE).min(last)),
                keys::PAGE_UP => self.choice.mark(at.saturating_sub(PAGE)),
                keys::HOME => self.choice.mark(0),
                keys::END => self.choice.mark(last),
                _ => return false,
            },
            Key::Down(keys::DOWN | keys::UP, mods) if !mods.alt => self.choice.toggle(now),
            Key::Down(keys::HOME, _) => self.choice.toggle(0),
            Key::Down(keys::END, _) => self.choice.toggle(last),
            _ => return false,
        }
        cx.redraw();
        true
    }
}
