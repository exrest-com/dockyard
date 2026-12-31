//! Przeciąganie w obie strony. Wyciąganie prowadzi Windows (`Act::Drag`), a pliki nad oknem przychodzą przez `View::drop`, także własne.

use super::{
    data::*,
    go::Goal,
    list::edge,
    words::*,
    Msg, Window,
};
use crate::{reel::Roll, theme::Theme};
use canvas::{
    color::black,
    geom::{Edges, Point},
    layout::measure,
    node::{row, text, Id, Node},
    stage::{Cx, Drop, Effect, Mods},
};
use std::rc::Rc;
use words::{pick, say};

/// Po tylu milisekundach nad folderem otwiera się on sam.
const HOLD: f64 = 700.0;

/// Co świeci pod plikami.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Target {
    /// Folder na liście: lista i ścieżka.
    Item(String, String),
    Pane(String),
    /// Okruszek albo miejsce z panelu bocznego.
    Spot(Id),
}

/// Pliki nad oknem.
#[derive(Default)]
pub(super) struct Carry {
    /// Ścieżki, które przeciągamy z tego okna.
    pub mine: Option<Vec<String>>,
    to: String,
    hint: Option<String>,
    at: Option<Point>,
    since: f64,
    /// Kiedy otworzyć folder pod wskaźnikiem.
    opening: Option<f64>,
}

/// Ten sam dysk przenosi, inny kopiuje; Ctrl i Shift decydują za człowieka.
fn is_copy(paths: &[String], to: &str, mods: Mods) -> bool {
    mods.ctrl || !mods.shift && !paths.iter().all(|path| disk(path) == disk(to))
}

#[cfg(test)]
impl Carry {
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }
}

impl Window {
    /// Wskaźnik odjechał z trzymanym plikiem: dalej prowadzi Windows.
    pub(super) fn drag_out(&mut self, entry: &Rc<Entry>, cx: &mut Cx) {
        self.rename_at = None;
        if self.carry.mine.is_some() || self.path == BIN || self.is_drives() {
            return;
        }
        if !self.choice.set.contains(&entry.path) {
            let alone: List = Rc::new(vec![entry.clone()]);
            self.pick(&alone, 0, false, false, cx);
        }
        let paths: Vec<String> = self.chosen().iter().map(|entry| entry.path.clone()).collect();
        if !paths.is_empty() {
            self.carry.mine = Some(paths.clone());
            self.act(Act::Drag(paths));
        }
    }
    /// Przeciąganie z `Act::Drag` się skończyło, gdziekolwiek pliki trafiły. Z powodem, gdy się nie udało.
    pub fn dragged(&mut self, trouble: Option<String>, cx: &mut Cx) {
        self.stop_carry();
        self.carry.mine = None;
        self.pull = None;
        if let Some(reason) = trouble {
            self.failed(reason, cx);
        }
        cx.redraw();
    }
    fn stop_carry(&mut self) {
        self.target = None;
        self.carry = Carry { mine: self.carry.mine.take(), ..Carry::default() };
    }

    /// Pod wskaźnikiem: folder, okruszek, miejsce, dysk, Kosz albo puste miejsce listy.
    fn target_at(&self, at: Point, cx: &Cx) -> Option<(Target, String)> {
        let main = self.room(cx).main;
        if main.contains(at) {
            let pane = self.panes.list.iter().find(|pane| pane.area.contains(at))?;
            let spot = pane.spot(at);
            let entry = pane.plan.item_at(spot.x, spot.y).map(|at| &pane.entries[at]).filter(|entry| entry.folder && *pane.path != *BIN && self.trouble(&pane.path).is_none());
            return Some(match entry {
                Some(entry) => (Target::Item(pane.path.to_string(), entry.path.clone()), entry.path.clone()),
                None => (Target::Pane(pane.path.to_string()), pane.path.to_string()),
            });
        }
        self.crumb_spots.iter().chain(&self.side_spots).find(|(id, _)| cx.visible(*id).is_some_and(|r| r.contains(at))).map(|(id, path)| (Target::Spot(*id), path.clone()))
    }

    fn allowed(&self, to: &str, mods: Mods) -> bool {
        let mine = self.carry.mine.as_ref();
        if to == BIN {
            return !(mine.is_some() && self.path == BIN);
        }
        if is_special(to) || self.listing(to).is_some_and(|place| !place.writable) {
            return false;
        }
        let Some(mine) = mine else { return true };
        !super::acts::is_inside(mine, to) && (is_copy(mine, to, mods) || !mine.iter().all(|path| same(&above(path), to)))
    }

    pub(super) fn carried(&mut self, drop: &Drop, cx: &mut Cx) -> Effect {
        match drop {
            Drop::Over { at, mods, .. } => self.carry_over(*at, *mods, cx),
            Drop::Leave => {
                self.stop_carry();
                Effect::None
            }
            Drop::Done { at, files, mods } => {
                let effect = self.carry_over(*at, *mods, cx);
                let to = std::mem::take(&mut self.carry.to);
                self.stop_carry();
                if effect == Effect::None || self.is_asking() {
                    return Effect::None;
                }
                let paths = self.carry.mine.clone().unwrap_or_else(|| files.to_vec());
                if paths.is_empty() {
                    self.failed(pick("Tego nie da się tu upuścić.", "This cannot be dropped here.").into(), cx);
                    return Effect::None;
                }
                let copy = is_copy(&paths, &to, *mods);
                self.put(paths, &to, copy, cx);
                effect
            }
        }
    }
    fn carry_over(&mut self, at: Point, mods: Mods, cx: &mut Cx) -> Effect {
        if self.carry.at.is_none() {
            self.carry.since = cx.now;
        }
        self.carry.at = Some(at);
        let found = if self.is_asking() || self.is_peeking() { None } else { self.target_at(at, cx).filter(|(_, to)| self.allowed(to, mods)) };
        let Some((target, to)) = found else {
            (self.target, self.carry.hint, self.carry.opening) = (None, None, None);
            return Effect::None;
        };
        if self.target.as_ref() != Some(&target) || self.carry.to != to {
            let opens = to != BIN && !same(&to, &self.path) && !matches!(target, Target::Pane(_));
            self.carry.opening = opens.then_some(cx.now + HOLD);
            (self.target, self.carry.to) = (Some(target), to.clone());
        }
        let copy = match &self.carry.mine {
            Some(mine) => Some(is_copy(mine, &to, mods)),
            None if mods.ctrl => Some(true),
            None => mods.shift.then_some(false),
        };
        let name = quoted(&self.listing(&to).map_or_else(|| name_of(&to), |place| place.name.clone()));
        self.carry.hint = Some(match copy {
            _ if to == BIN => pick("Do kosza", "Recycle Bin").into(),
            Some(true) => say!("Kopiuj do {name}", "Copy to {name}"),
            Some(false) => say!("Przenieś do {name}", "Move to {name}"),
            None => say!("Upuść w {name}", "Drop in {name}"),
        });
        // Cudze przenosimy sami i dopiero po chwili, czasem wcale. Gdyby tamten program usłyszał „przeniesiono”, mógłby usunąć swoje,
        // więc słyszy zawsze o kopii, a kto na kopię nie pozwala, ten niczego tu nie upuści.
        if self.carry.mine.is_none() || copy == Some(true) && to != BIN { Effect::Copy } else { Effect::Move }
    }

    /// Lista pod wskaźnikiem przewija się przy krawędzi, a folder, nad którym ktoś czeka, otwiera się.
    pub(super) fn carry_tick(&mut self, cx: &mut Cx) {
        let Some(at) = self.carry.at else { return };
        let past = ((cx.now - self.carry.since) as f32 / 16.7).min(3.0);
        self.carry.since = cx.now;
        let room = self.room(cx);
        let list = self.panes.list.iter().find(|pane| room.main.contains(at) && pane.area.contains(at)).map(|pane| (pane.path.clone(), pane.plan.wide, pane.area, pane.to, pane.far()));
        if let Some((view, wide, area, to, far)) = list {
            let by = if wide { edge(at.x, area.x, area.right()) } else { edge(at.y, area.y, area.bottom()) };
            if by < 0.0 && to > 0.0 || by > 0.0 && to < far {
                self.push_list(&view, by * past);
                cx.soon();
            }
        } else if room.side.contains(at) {
            let by = edge(at.y, room.side.y, room.side.bottom());
            if by != 0.0 && cx.roll("side").is_some_and(|(seen, all)| all.h > seen.h + 0.5) {
                self.side_reel.update(cx, "side".into(), Roll::Turn(-by * past / 100.0));
                cx.soon();
            }
        }
        if let Some(when) = self.carry.opening {
            if cx.now >= when {
                self.carry.opening = None;
                let to = self.carry.to.clone();
                self.go(&to, Goal::default(), cx);
            } else {
                let left = when - cx.now;
                cx.later(left);
            }
        }
    }

    pub(super) fn hint_node(&self, theme: &Theme, cx: &Cx) -> Option<Node<Msg>> {
        let (hint, at) = (self.carry.hint.as_ref()?, self.carry.at?);
        let node = row([text(hint.as_str()).font(12.0, 600)]).pad(Edges::sides(5.0, 11.0)).max_w(320.0).round(10.0).fill(theme.accent).ink(theme.on_accent).shadow(0.0, 4.0, 14.0, black(0.3));
        let size = measure(&node, Some(320.0), cx.words());
        Some(node.at((at.x + 16.0).min(cx.size.w - size.w - 6.0), (at.y + 20.0).min(cx.size.h - size.h - 6.0)).w(size.w.ceil()).off().layer())
    }
}
