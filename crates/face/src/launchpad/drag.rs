//! Przeciąganie ikon i strony oraz kółko i gładzik.

use super::{order::{join, pull, shift}, *};

/// Tyle trzeba postać, żeby ikony się rozsunęły; po drodze na inną ikonę jeszcze nie.
const DWELL: f64 = 130.0;
/// O tyle wolno drgnąć ręce.
const SLACK: f32 = 8.0;

/// Wciśnięty przycisk.
pub struct Hold {
    slot: Option<(Key, usize)>,
    /// W panelu otwartego folderu.
    panel: bool,
    from: Point,
    pub moved: bool,
    swipe: Option<Swipe>,
}

/// Przeciąganie tła.
#[derive(Clone, Copy)]
struct Swipe {
    by: f32,
    at: f64,
    speed: f32,
}

/// Niesiona ikona.
pub struct Carry {
    pub key: Key,
    /// Część ikony, za którą się ją trzyma: duch przejmuje jej nazwę, bo sama ikona może zostać na innej stronie.
    part: usize,
    entry: Entry,
    grab: Point,
    at: Point,
    /// Miejsce, w które się wsunie, albo ikona, z którą utworzy folder.
    to: Option<usize>,
    pub onto: Option<Key>,
    side: isize,
    // Kiedy: rozsunąć ikony, zmienić stronę, wyjść z folderu.
    wait: Option<f64>,
    edge: Option<f64>,
    leave: Option<f64>,
}

/// Upuszczona ikona dolatuje na miejsce, a do folderu wpada, malejąc.
pub struct Flight {
    entry: Entry,
    from: Point,
    to: Point,
    size: f32,
    into: bool,
    since: f64,
}

impl Flight {
    pub fn hides(&self, key: &Key) -> bool {
        !self.into && self.entry.is(key)
    }
}

/// Jeden ruch kółka albo palców. Gładzik wysyła po nim jeszcze długo coraz mniejsze kroki, więc nowy ruch poznajemy
/// po przerwie, zmianie kierunku albo po tym, że kroki znów urosły.
#[derive(Default)]
pub struct Spin {
    at: f64,
    last: f32,
    sum: f32,
    turned: Option<f64>,
}

impl Launchpad {
    pub(super) fn hand(&mut self, slot: Option<(Key, usize)>, inside: bool, pull: Pull, cx: &mut Cx) {
        let at = cx.pointer.unwrap_or_default();
        match pull {
            Pull::Down { .. } => {
                let aside = self.tuning(); // kliknięcie obok panelu tylko go zamyka
                self.tune(None, cx);
                self.field.focus(cx);
                if aside {
                    return;
                }
                if std::mem::take(&mut self.naming) {
                    self.rename(cx);
                    if slot.is_none() {
                        return; // to kliknięcie kończy tylko zmianę nazwy
                    }
                }
                if cx.now >= self.ready {
                    self.hold = Some(Hold { slot, panel: inside, from: at, moved: false, swipe: None });
                }
            }
            Pull::Move { .. } => self.pull(at, cx),
            Pull::Up { .. } => {
                self.acted = cx.now;
                let Some(hold) = &self.hold else { return };
                if hold.moved {
                    return self.drop(true, cx);
                }
                let (slot, panel) = (hold.slot.clone(), hold.panel);
                self.hold = None;
                match slot {
                    Some((key, _)) => self.run(&key, cx),
                    None if self.folder.is_none() => (self.tell)(Act::Close),
                    None if !panel => self.shut(false, cx),
                    None => {}
                }
            }
            Pull::Lost => self.drop(false, cx),
        }
    }

    fn pull(&mut self, at: Point, cx: &mut Cx) {
        let Some(hold) = &mut self.hold else { return };
        if !hold.moved {
            if (at.x - hold.from.x).hypot(at.y - hold.from.y) < SLACK {
                return;
            }
            hold.moved = true;
            if let (Some(slot), None) = (hold.slot.clone(), &self.found) {
                let from = hold.from;
                self.lift(slot, from);
            }
        }
        if let Some(carry) = &mut self.carry {
            carry.at = at;
            self.aim(cx);
        } else if let (None, Some(hold)) = (&self.folder, &mut self.hold) {
            let by = at.x - hold.from.x;
            let before = hold.swipe.unwrap_or(Swipe { by: 0.0, at: cx.now - 16.0, speed: 0.0 });
            hold.swipe = Some(Swipe { by, at: cx.now, speed: (by - before.by) / (cx.now - before.at).max(1.0) as f32 });
        }
    }

    /// O ile strona idzie za wskaźnikiem. Za ostatnią stawia opór.
    pub(super) fn sway(&self) -> Option<f32> {
        let by = self.hold.as_ref()?.swipe?.by;
        let end = if by > 0.0 { self.page == 0 } else { self.page == self.pages() - 1 };
        Some(if end { by * 0.25 } else { by })
    }

    fn lift(&mut self, (key, part): (Key, usize), from: Point) {
        let Some(at) = self.on_screen(&key) else { return };
        let entry = match &key {
            Key::App(target) => Entry::App(target.clone()),
            Key::Folder(_) => self.now().iter().find(|one| one.is(&key)).cloned().expect("folder, który właśnie widać"),
        };
        self.select(None);
        self.draft = Some(self.slots.clone());
        self.flight = None;
        self.carry = Some(Carry { key, part, entry, grab: pt(from.x - at.x, from.y - at.y), at: from, to: None, onto: None, side: 0, wait: None, edge: None, leave: None });
    }

    /// Sprawdza, co jest pod niesioną ikoną.
    pub(super) fn aim(&mut self, cx: &mut Cx) {
        let Some(carry) = &mut self.carry else { return };
        let (at, x, y) = (carry.at, carry.at.x - carry.grab.x, carry.at.y - carry.grab.y);
        if self.folder.is_some() {
            let out = self.inner.outside(at);
            carry.leave = if out { carry.leave.or(Some(cx.now + 280.0)) } else { None };
            if out {
                return self.plan(None, None, None, cx);
            }
            return self.look(x - self.inner.at.x, y - self.inner.at.y + self.scroll.now, cx);
        }
        let brim = ((self.shape.left - self.free.left) * 0.7).min(self.size.w * 0.1);
        let side = if at.x < self.free.left + brim { -1 } else if at.x > self.size.w - self.free.right - brim { 1 } else { 0 };
        // Ikona przytrzymana przy krawędzi zmienia stronę, a potem następne.
        if side != carry.side {
            (carry.side, carry.edge) = (side, (side != 0).then_some(cx.now + 550.0));
        }
        self.look(x, y, cx);
    }

    fn look(&mut self, x: f32, y: f32, cx: &mut Cx) {
        let Some(carry) = &self.carry else { return };
        let (inside, shape) = (self.folder.is_some(), self.shape);
        let (col, row) = if inside { self.inner.cell_at(x, y) } else { (((x - shape.left) / shape.cell.w).floor(), ((y - shape.top) / shape.cell.h).floor()) };
        let cols = if inside { self.inner.cols } else { shape.cols };
        if col < 0.0 || col >= cols as f32 || row < 0.0 || (!inside && row >= shape.rows as f32) {
            return self.plan(None, None, None, cx);
        }
        let list = if inside { self.contents() } else { self.now().to_vec() };
        let index = if inside { 0 } else { self.page * shape.per } + row as usize * cols + col as usize;
        let from = list.iter().position(|one| one.is(&carry.key));
        let Some(under) = list.get(index) else { return self.plan(Some(list.len().saturating_sub(1)), None, from, cx) };
        if under.is(&carry.key) {
            return self.plan(None, None, None, cx);
        }
        let spot = if inside { self.inner.center(index, shape.icon) } else { shape.center(index) };
        if !inside && matches!(carry.key, Key::App(_)) && (x - spot.x).hypot(y - spot.y) < shape.icon * 0.4 {
            return self.plan(None, Some(under.key()), None, cx);
        }
        let to = index - from.is_some_and(|from| index > from) as usize + (x > spot.x) as usize;
        self.plan(Some(to), None, from, cx);
    }

    fn plan(&mut self, to: Option<usize>, onto: Option<Key>, from: Option<usize>, cx: &mut Cx) {
        let Some(carry) = &mut self.carry else { return };
        carry.onto = onto;
        let to = to.filter(|_| to != from);
        if to != carry.to {
            (carry.to, carry.wait) = (to, to.map(|_| cx.now + DWELL));
        }
    }

    /// Ikony rozsuwają się i robią miejsce niesionej.
    fn part(&mut self) {
        let Some(carry) = &mut self.carry else { return };
        carry.wait = None;
        let (Some(to), key) = (carry.to.take(), carry.key.clone()) else { return };
        let next = if let Some(folder) = self.folder.clone() {
            let items = self.unfolded().and_then(Entry::items).unwrap_or_default();
            let Some(from) = items.iter().position(|item| Key::App(item.clone()) == key) else { return };
            edit(self.now(), &folder, None, Some(shift(items, from, to)))
        } else {
            let Some(from) = self.now().iter().position(|one| one.is(&key)) else { return };
            shift(self.now(), from, to)
        };
        self.draft = Some(next);
        self.paint(true);
    }

    /// Ikona wyciągnięta z folderu: folder się zamyka, a ona wędruje dalej po siatce.
    fn take_out(&mut self, cx: &mut Cx) {
        if let Some(carry) = &mut self.carry {
            carry.leave = None;
        }
        self.plan(None, None, None, cx);
        let (Some(folder), Some(Key::App(target))) = (self.folder.clone(), self.carry.as_ref().map(|carry| carry.key.clone())) else { return };
        self.shut(false, cx);
        self.draft = Some(pull(self.now(), &folder, &target));
        self.paint(true);
        self.aim(cx);
    }

    pub(super) fn tick_carry(&mut self, cx: &mut Cx) {
        let now = cx.now;
        // Prawy przycisk wciśnięty w trakcie przerywa trzymanie i puszczenie lewego już tu nie przyjdzie.
        let lost = self.hold.as_ref().is_some_and(|hold| {
            let grip = hold.slot.as_ref().map_or(if hold.panel { PANEL.into() } else { GROUND.into() }, |(key, part)| part_id(key, *part));
            !cx.held(grip)
        });
        if lost {
            self.drop(false, cx);
        }
        let due = |at: Option<f64>| at.is_some_and(|at| now >= at);
        if self.carry.as_ref().is_some_and(|carry| due(carry.leave)) {
            self.take_out(cx);
        }
        if self.carry.as_ref().is_some_and(|carry| due(carry.wait)) {
            self.part();
            self.aim(cx);
        }
        if let Some(side) = self.carry.as_ref().filter(|carry| due(carry.edge)).map(|carry| carry.side) {
            if let Some(carry) = &mut self.carry {
                carry.edge = Some(now + 900.0);
            }
            self.turn(side, cx);
        }
        if let Some(carry) = &self.carry {
            for at in [carry.leave, carry.wait, carry.edge].into_iter().flatten() {
                cx.later((at - now).max(0.0));
            }
        }
    }

    /// Koniec przeciągania. Bez `released` wszystko wraca na miejsce.
    pub(super) fn drop(&mut self, released: bool, cx: &mut Cx) {
        let Some(hold) = self.hold.take() else { return };
        cx.redraw();
        if let Some(Swipe { by, speed, .. }) = hold.swipe {
            let far = by.abs() > self.size.w * 0.12 || speed.abs() > 0.6;
            if released && far && (if speed == 0.0 { by } else { speed }).signum() == by.signum() {
                self.turn(-by.signum() as isize, cx);
            }
            return;
        }
        let Some(carry) = &self.carry else { return };
        if released && self.folder.is_some() && self.inner.outside(carry.at) {
            self.take_out(cx);
        }
        if released {
            self.part();
        }
        let Some(carry) = self.carry.take() else { return };
        let draft = self.draft.take().unwrap_or_default();
        let next = match (&carry.onto, &carry.key) {
            _ if !released => self.slots.clone(),
            (Some(onto), Key::App(target)) => join(&draft, target, onto),
            _ => draft,
        };
        self.commit(&next, cx);

        let home = match &carry.key {
            Key::App(target) if self.folder.is_none() => self.slots.iter().find(|one| one.holds(target)).map(Entry::key),
            key => Some(key.clone()),
        };
        let from = pt(carry.at.x - carry.grab.x, carry.at.y - carry.grab.y);
        if let Some(to) = home.as_ref().and_then(|home| self.on_screen(home)).filter(|_| !cx.still) {
            let into = home != Some(carry.key.clone());
            self.flight = Some(Flight { entry: carry.entry, from, to, size: if carry.onto.is_some() { 0.72 } else { 1.12 }, into, since: cx.now });
        }
        if self.folder.is_none() {
            self.adopt(cx);
        }
    }

    pub(super) fn ghost(&mut self, cx: &mut Cx) -> Option<Node<Msg>> {
        let (entry, at, size, shown, grip) = if let Some(carry) = &self.carry {
            // Spod mniejszej widać, na co spadnie.
            let size = cx.ease("duch", if carry.onto.is_some() { 0.72 } else { 1.12 }, over(280.0, EASE));
            (carry.entry.clone(), pt(carry.at.x - carry.grab.x, carry.at.y - carry.grab.y), size, 1.0, Some((carry.key.clone(), carry.part)))
        } else {
            let flight = self.flight.as_ref()?;
            let t = (cx.now - flight.since) as f32 / if flight.into { 200.0 } else { 260.0 };
            if t >= 1.0 {
                self.flight = None;
                cx.soon(); // ikona na miejscu pokaże się od razu
                return None;
            }
            cx.soon();
            let k = EASE.at(t);
            let mix = |a: f32, b: f32| a + (b - a) * k;
            let size = mix(flight.size, if flight.into { 0.25 } else { 1.0 });
            (flight.entry.clone(), pt(mix(flight.from.x, flight.to.x), mix(flight.from.y, flight.to.y)), size, if flight.into { 1.0 - k } else { 1.0 }, None)
        };
        let side = self.shape.icon;
        let inside = self.image(cx, &entry, true).at(0.0, 0.0);
        let node = blank().size(side, side).at(0.0, 0.0).mat(Mat::scale(size, size).then(&Mat::shift(at.x - side / 2.0, at.y - side / 2.0))).opacity(shown.max(0.01)).layer().sharp(1.12).kid(inside);
        Some(match grip {
            Some((key, part)) => node.id(part_id(&key, part)).drag(move |pull| Msg::Hand(Some((key.clone(), part)), false, pull)).ring(Ring::Off),
            None => node.id("duch").off(),
        })
    }

    /* ---- kółko i gładzik ---- */

    /// Jeden ruch to jedna strona.
    pub(super) fn spun(&mut self, by: f32, cx: &mut Cx) {
        if self.folder.is_some() || cx.mods.ctrl || by == 0.0 {
            return;
        }
        let (now, spin) = (cx.now, &mut self.spin);
        let grew = spin.turned.is_none_or(|turned| now - turned > 300.0) && by.abs() > spin.last.abs() * 1.7 + 12.0;
        if now - spin.at > 160.0 || by * spin.last < 0.0 || grew {
            (spin.sum, spin.turned) = (0.0, None);
        }
        (spin.at, spin.last) = (now, by);
        spin.sum += by;
        if spin.turned.is_some() || spin.sum.abs() < 30.0 {
            return;
        }
        spin.turned = Some(now);
        self.turn(by.signum() as isize, cx);
    }
}
