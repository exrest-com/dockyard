//! Pliki trzymane nad półką: trafią albo do Kosza, albo w miejsce, które robią dla nich ikony.
//!
//! Po przeciąganiu z naszego okna wejście, ruch i upuszczenie przychodzą naraz, zanim powstanie choćby jedna klatka, a człowiek celował
//! tam, gdzie wszystko stało wcześniej. Miejsce na plik ma na początku zerową długość i rośnie dopiero w klatkach, więc takie
//! zdarzenia liczą się od niezmienionego układu.

use super::{due, Cell, Dock, Kind, Taken, BIN, FILES};
use canvas::{
    geom::Point,
    node::Id,
    stage::{Cx, Drop, Effect},
};
use words::{pick, say};

/// Kto na chwilę wyszedł poza pole, ten nie zaczyna od nowa.
const AWAY: f64 = 140.0;
/// Tyle zamyka się miejsce na plik.
const SHUT: f64 = 200.0;

#[derive(Default)]
pub struct Hold {
    /// Półka uniesiona na spotkanie pliku.
    pub dropping: bool,
    /// Pliki są nad samym Koszem.
    pub feeding: bool,
    pub slot: Option<Id>,
    /// Kiedy uznać, że pliki zabrano.
    gone: Option<f64>,
    count: usize,
}

impl Dock {
    /// Pliki nad oknem, zabrane i upuszczone (zdarzenia `files-enter`, `files-over`, `files-leave` i `files-drop`).
    pub fn files(&mut self, drop: &Drop, cx: &mut Cx) -> Effect {
        match drop {
            Drop::Over { at, files, .. } if !files.is_empty() => {
                self.hold.gone = None;
                self.feed(self.over_bin(*at, self.hold.feeding, cx.now));
                if self.hold.feeding {
                    self.shut_slot(cx); // uniesiona półka zostaje uniesiona, żeby Kosz nie uciekał spod wskaźnika
                } else {
                    self.open_slot(&files[0], *at, cx);
                }
                return Effect::Link;
            }
            Drop::Over { .. } => {}
            Drop::Leave => self.hold.gone = Some(cx.now + AWAY),
            Drop::Done { at, files, .. } => {
                self.hold.gone = None;
                let eaten = self.over_bin(*at, self.hold.feeding, cx.now);
                self.feed(false);
                if eaten {
                    self.close_slot(cx);
                    if let Some(cell) = self.list.iter_mut().find(|cell| cell.kind == Kind::Bin) {
                        cell.gulp = Some(cx.now);
                    }
                    self.tell(super::Act::Trash(files.to_vec()));
                } else {
                    let index = self.drop_index(*at);
                    self.hold.dropping = false;
                    self.tell(super::Act::Add { paths: files.to_vec(), index });
                }
                return Effect::Link;
            }
        }
        Effect::None
    }

    /// Odpowiedź na `Act::Add`: adresy, które już tu były, więc zamiast się pojawić, podskakują.
    pub fn added(&mut self, done: Result<Vec<String>, String>, cx: &mut Cx) {
        match done {
            Ok(present) => {
                let now = cx.now;
                self.list.iter_mut().filter(|cell| cell.kind == Kind::Pin && present.contains(&cell.target)).for_each(|cell| cell.hop = Some(now));
            }
            Err(reason) => self.problem(reason, cx),
        }
        self.close_slot(cx);
    }

    /// Odpowiedź na `Act::Trash`. Czego nie da się włożyć do Kosza, zostaje na miejscu, a półka mówi dlaczego.
    pub fn taken(&mut self, done: Result<Taken, String>, cx: &mut Cx) {
        match done {
            // Gdy zdanie już mówi, co zostało, nic nie dopisujemy.
            Ok(Taken { undo: Some(undo), stopped: true, skipped }) => self.problem(if skipped { undo } else { say!("{undo}. Reszta została pominięta.", "{undo}. The rest was skipped.") }, cx),
            Ok(_) => {}
            Err(reason) => self.problem(reason, cx),
        }
    }

    /// Czy wskaźnik jest nad Koszem. Okno, które łapie pliki, sięga wysoko nad półkę i zasłania cudze okna, a tam nikt nie celuje
    /// w Kosz. Gdy wskaźnik już nad nim jest (`already`), granica na końcu półki się odsuwa: miejsce na plik się zamyka i Kosz cofa się
    /// o połowę jego długości, a bez tego wracałby i uciekał w kółko.
    pub(super) fn over_bin(&self, p: Point, already: bool, now: f64) -> bool {
        let Some(at) = self.list.iter().position(|cell| cell.kind == Kind::Bin) else { return false };
        let plan = self.plan();
        let (glass, own) = (self.glass(), self.turned(at, &plan.cells[at], now).bounds(&plan.cells[at]));
        if self.side.far(&glass, p).min(self.side.far(&own, p)) > if already { 14.0 } else { 4.0 } {
            return false;
        }
        // Pod półką leży pasek, a pod dokiem jest już tylko krawędź ekranu. Długa półka ma kilka rzędów, a Kosz stoi w ostatnim.
        if !self.docked && (p.y > glass.bottom() + 8.0 || plan.rows > 1 && p.y < own.y - 2.0) {
            return false;
        }
        let (start, long) = self.side.span(&self.lift.bounds(&plan.cells[at]));
        let along = self.side.along(p);
        along >= start - 2.0 && along <= start + long + if already { self.list[at].long / 2.0 + 14.0 } else { 6.0 }
    }

    /// Miejsca skrótów i separatorów wzdłuż półki: początek i koniec. Bez trwających ruchów, przez które ikony zamieniałyby się w kółko.
    pub(super) fn pin_spans(&self) -> Vec<(usize, f32, f32)> {
        let plan = self.plan();
        let span = |at: usize| self.side.span(&self.lift.bounds(&plan.cells[at]));
        (0..self.list.len()).filter(|at| self.list[*at].is_pinned()).map(|at| (at, span(at).0, span(at).0 + span(at).1)).collect()
    }

    /// Pozycja wśród skrótów, na którą wskazuje wskaźnik.
    pub(super) fn drop_index(&self, p: Point) -> usize {
        let (spans, at) = (self.pin_spans(), self.side.along(p));
        spans.iter().position(|(_, start, end)| at < (start + end) / 2.0).unwrap_or(spans.len())
    }

    fn feed(&mut self, on: bool) {
        if std::mem::replace(&mut self.hold.feeding, on) == on {
            return;
        }
        if !on {
            return self.label.hide();
        }
        self.set_near(None);
        let bin = self.list.iter().find(|cell| cell.target == BIN).map(|cell| cell.id);
        self.label.say(pick("Przenieś do Kosza", "Move to Recycle Bin"), bin);
    }

    /// Ustawia miejsce na plik przed skrótem, na który wskazuje wskaźnik.
    fn move_slot(&mut self, p: Point, cx: &Cx) {
        let Some(from) = self.hold.slot.and_then(|slot| self.at(slot)) else { return };
        let pins = self.pin_spans();
        let to = pins.get(self.drop_index(p)).map(|(at, ..)| *at).or(self.list.iter().position(|cell| cell.kind == Kind::Divider)).unwrap_or(self.list.len());
        if to == from + 1 {
            return;
        }
        let before = self.spots(cx.now);
        let slot = self.list.remove(from);
        self.list.insert(if to > from { to - 1 } else { to }, slot);
        self.glide(before, cx);
    }

    fn open_slot(&mut self, path: &str, p: Point, cx: &mut Cx) {
        if self.hold.slot.and_then(|slot| self.at(slot)).is_some_and(|at| self.list[at].target == path) {
            return self.move_slot(p, cx); // plik tylko na chwilę wyszedł poza pole
        }
        self.shut_slot(cx);
        self.set_near(None);
        self.hold.dropping = true;
        if self.is_empty() && self.bin.shown {
            return; // obok Kosza stoi podpowiedź i to ona czeka na plik
        }
        self.hold.count += 1;
        let id: Id = ("miejsce na plik", self.hold.count).into();
        let mut slot = Cell::new(id, Kind::Slot, path, 0.0, cx.now);
        slot.name = path.rsplit('\\').next().unwrap_or(path).into();
        self.want(path);
        let before = self.spots(cx.now);
        let index = self.drop_index(p);
        let to = self.list.iter().enumerate().filter(|(_, cell)| cell.is_pinned()).nth(index).map(|(at, _)| at).or(self.list.iter().position(|cell| cell.kind == Kind::Divider));
        self.list.insert(to.unwrap_or(self.list.len()), slot);
        self.hold.slot = Some(id);
        self.glide(before, cx);
    }

    fn close_slot(&mut self, cx: &Cx) {
        self.hold.dropping = false;
        self.shut_slot(cx);
    }

    fn shut_slot(&mut self, cx: &Cx) {
        if let Some(cell) = self.hold.slot.take().and_then(|slot| self.cell(slot)) {
            cell.shut = Some(cx.now);
        }
    }

    pub(super) fn wait_for_files(&mut self, cx: &mut Cx) {
        if self.hold.gone.is_some_and(|at| due(cx, at)) {
            self.hold.gone = None;
            self.feed(false);
            self.close_slot(cx);
        }
        let mut old = Vec::new();
        for cell in &self.list {
            if cell.shut.is_some_and(|since| due(cx, since + SHUT)) {
                old.push(cell.target.clone());
            }
        }
        self.list.retain(|cell| cell.shut.is_none_or(|since| cx.now + 0.01 < since + SHUT));
        // Obrazki plików, które tylko przeleciały nad półką, nie są już potrzebne.
        for target in old {
            if !self.list.iter().any(|cell| cell.target == target) {
                self.art.remove(&target);
            }
        }
    }

    /// Pod ikoną „Pliki” widać postęp pracy na plikach, w stylu z wyspą.
    pub(super) fn progress(&self, cell: &Cell) -> Option<f32> {
        self.copied.filter(|_| cell.target == FILES && self.style().style.bar.island).map(|percent| (percent / 100.0).clamp(0.0, 1.0))
    }
}
