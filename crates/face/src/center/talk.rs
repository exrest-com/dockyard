//! Rozmowa z programem o stylu. Zmianę widać od razu, a program dostaje ją najwyżej raz na 150 ms i zawsze tę ostatnią. Polecenia
//! idą po jednym, żeby starszy styl nie zapisał się na nowszym, a odpowiedź na wcześniejsze niczego już nie cofa.

use super::style::{State, Style};
use canvas::stage::Cx;
use std::collections::VecDeque;

/// Polecenie o stylach. Odpowiedzią na każde jest `State` albo powód, dla którego się nie udało.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// Co jest teraz (`styles_state`).
    State,
    /// Wybiera styl (`styles_use`).
    Use(String),
    /// Zmienia obecny (`styles_change`).
    Change(Box<Style>),
    /// Zapisuje zmiany jako własny styl o tej nazwie (`styles_save`).
    Save(String),
    /// Usuwa własny styl (`styles_remove`).
    Remove(String),
}

struct Job {
    order: Order,
    turn: u32,
    /// Pytanie po nieudanym poleceniu; samo już o kłopocie nie mówi.
    quiet: bool,
}

const PACE: f64 = 150.0;

#[derive(Default)]
pub struct Talk {
    /// To, co widać: obecny styl razem ze zmianami, o których program jeszcze nie wie.
    pub style: Style,
    /// Ostatnia odpowiedź programu.
    pub known: Option<State>,
    /// Czy styl w ogóle już przyszedł.
    pub ready: bool,
    /// Ktoś trzyma element na podglądzie, więc odpowiedzi czekają.
    held: bool,
    later: Option<State>,
    due: Option<f64>,
    last: f64,
    turn: u32,
    line: VecDeque<Job>,
    flying: Option<Job>,
    /// Czy udało się ostatnie zapisanie własnego stylu; zabiera to dział Wygląd.
    pub saved: Option<bool>,
    out: Vec<Order>,
}

impl Talk {
    /// Polecenia do wysłania.
    pub fn take(&mut self) -> Vec<Order> {
        std::mem::take(&mut self.out)
    }

    fn send(&mut self, order: Order) {
        self.turn += 1;
        self.line.push_back(Job { order, turn: self.turn, quiet: false });
        self.pump();
    }

    fn pump(&mut self) {
        while self.flying.is_none() {
            let Some(job) = self.line.pop_front() else { return };
            // Gdy zmiana czekała w kolejce, a jest już nowsza, starej nie warto wysyłać.
            if matches!(&job.order, Order::Change(style) if **style != self.style) {
                continue;
            }
            self.out.push(job.order.clone());
            self.flying = Some(job);
        }
    }

    /// Odpowiedź na polecenie, które jest w drodze. Zwraca dopisek pod podgląd: pusty, gdy się udało.
    pub fn answer(&mut self, said: Result<State, String>) -> Option<String> {
        let job = self.flying.take()?;
        let note = match said {
            Ok(state) => {
                if matches!(job.order, Order::Save(_)) {
                    self.saved = Some(true);
                }
                let note = (job.order != Order::State).then(String::new);
                if job.turn == self.turn {
                    self.adopt(state);
                }
                note
            }
            Err(reason) => {
                if matches!(job.order, Order::Save(_)) {
                    self.saved = Some(false);
                }
                if !job.quiet {
                    self.line.push_front(Job { order: Order::State, turn: job.turn, quiet: true });
                }
                (!job.quiet).then_some(reason)
            }
        };
        self.pump();
        note
    }

    fn adopt(&mut self, state: State) {
        if self.held {
            self.later = Some(state);
            return;
        }
        self.style = state.style.clone();
        (self.known, self.ready) = (Some(state), true);
    }

    /// Styl, który program ogłosił wszystkim. `bar`: nasz pasek jest włączony. Zwraca, czy zmienił go ktoś inny, na przykład asystent.
    pub fn told(&mut self, told: Style, bar: bool) -> bool {
        if !self.ready {
            (self.style, self.ready) = (told, true);
            return false;
        }
        // Bez paska program podaje krawędź dolną i zwykły pas, choć styl mówi co innego.
        let alike = |ours: &Style| {
            let mut told = told.clone();
            if !bar {
                (told.bar.edge, told.bar.island) = (ours.bar.edge, ours.bar.island);
            }
            told == *ours
        };
        let own = self.flying.iter().chain(&self.line).any(|job| matches!(&job.order, Order::Change(style) if alike(style)));
        if self.due.is_some() || own || alike(&self.style) {
            return false;
        }
        self.send(Order::State);
        true
    }

    pub fn change(&mut self, next: Style, cx: &mut Cx) {
        if next == self.style {
            return;
        }
        self.style = next;
        self.turn += 1;
        self.due.get_or_insert((self.last + PACE).max(cx.now));
        cx.redraw();
    }

    /// To samo, ale od razu do programu.
    pub fn change_now(&mut self, next: Style, cx: &mut Cx) {
        if next != self.style {
            self.change(next, cx);
            self.flush(cx.now);
        }
    }

    /// W każdej klatce: wysyła to, na co przyszła pora.
    pub fn tick(&mut self, cx: &mut Cx) {
        match self.due {
            Some(due) if cx.now >= due => self.flush(cx.now),
            Some(due) => {
                let left = due - cx.now;
                cx.later(left);
            }
            None => {}
        }
    }

    /// Wysyła zmianę, która czeka na swoją porę.
    pub fn flush(&mut self, now: f64) {
        if self.due.take().is_some() {
            self.last = now;
            self.send(Order::Change(Box::new(self.style.clone())));
        }
    }

    /// Polecenie po niewysłanych jeszcze zmianach.
    pub fn order(&mut self, order: Order, now: f64) {
        self.flush(now);
        self.send(order);
    }

    /// Pyta o stan, o ile nie czekają własne zmiany.
    pub fn ask(&mut self) {
        if self.due.is_none() && !self.held {
            self.send(Order::State);
        }
    }

    /// Wybiera styl. Widać go od razu, żeby zmiana zrobiona przed odpowiedzią dotyczyła już jego.
    pub fn pick(&mut self, id: &str) {
        self.due = None; // niewysłana zmiana i tak zaraz zniknie
        let Some(known) = &mut self.known else { return };
        let Some(style) = known.styles.iter().find(|one| one.id == id).map(|one| one.style.clone()) else { return };
        (known.base, known.changed, known.style) = (id.into(), false, style.clone());
        self.style = style;
        self.send(Order::Use(id.into()));
    }

    /// Od teraz odpowiedzi czekają, aż ręka puści element.
    pub fn hold(&mut self) {
        self.held = true;
    }
    /// Ręka puściła. Zwraca, czy w tym czasie przyszedł inny styl.
    pub fn release(&mut self, adopt: bool) {
        self.held = false;
        if let (Some(state), true) = (self.later.take(), adopt) {
            self.adopt(state);
        }
    }

    /// Styl, z którego wyszły zmiany.
    pub fn base(&self) -> Option<&super::style::Kept> {
        let known = self.known.as_ref()?;
        known.styles.iter().find(|one| one.id == known.base)
    }
    pub fn changed(&self) -> bool {
        self.known.as_ref().is_some_and(|known| known.changed)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::style::{tests::built_in, Kept}, *};
    use canvas::{geom::Size, gfx::Gfx};
    use std::rc::Rc;

    fn state(name: &str) -> State {
        let styles = ["dockyard", "macos", "island"].map(|id| Kept { id: id.into(), own: false, style: built_in(id) }).into();
        State { style: built_in(name), base: name.into(), styles, ..State::default() }
    }
    fn round(style: &Style, corners: f64) -> Style {
        Style { corners, ..style.clone() }
    }
    fn open() -> (Talk, Cx) {
        let mut talk = Talk::default();
        talk.ask();
        assert_eq!(talk.take(), [Order::State]);
        assert_eq!(talk.answer(Ok(state("dockyard"))), None);
        let mut cx = Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 10.0, h: 10.0 }, 1.0);
        cx.now = 1000.0;
        (talk, cx)
    }
    fn corners(orders: Vec<Order>) -> Vec<f64> {
        orders.into_iter().map(|order| if let Order::Change(style) = order { style.corners } else { panic!("{order:?}") }).collect()
    }

    #[test]
    fn many_changes_become_few_and_the_last_one_always_goes() {
        let (mut talk, mut cx) = open();
        let style = talk.style.clone();
        let mut sent = Vec::new();
        for step in 0..40 {
            cx.now += 10.0;
            talk.change(round(&style, step as f64 / 2.0), &mut cx);
            talk.tick(&mut cx);
            if let Some(Order::Change(one)) = talk.take().pop() {
                sent.push(one.corners);
                talk.answer(Ok(State { style: *one, changed: true, ..state("dockyard") }));
                assert_eq!(talk.style.corners, step as f64 / 2.0, "odpowiedź na starsze niczego nie cofa");
            }
        }
        talk.flush(cx.now);
        sent.extend(corners(talk.take()));
        assert!((3..=5).contains(&sent.len()) && sent.last() == Some(&19.5), "{sent:?}");
    }

    #[test]
    fn orders_wait_for_each_other_and_stale_changes_are_dropped() {
        let (mut talk, mut cx) = open();
        let style = talk.style.clone();
        talk.change_now(round(&style, 1.0), &mut cx);
        talk.change_now(round(&style, 2.0), &mut cx);
        talk.change_now(round(&style, 3.0), &mut cx);
        assert_eq!(corners(talk.take()), [1.0]);
        talk.answer(Ok(State { style: round(&style, 1.0), changed: true, ..state("dockyard") }));
        assert_eq!((corners(talk.take()), talk.style.corners), (vec![3.0], 3.0));
        talk.pick("macos");
        assert!(talk.take().is_empty() && talk.style == built_in("macos"));
        talk.answer(Ok(State { style: round(&style, 3.0), changed: true, ..state("dockyard") }));
        assert_eq!((talk.take(), talk.style.clone()), (vec![Order::Use("macos".into())], built_in("macos")));
    }

    #[test]
    fn a_failure_is_said_once_and_the_truth_comes_back() {
        let (mut talk, mut cx) = open();
        let style = talk.style.clone();
        talk.change_now(round(&style, 1.0), &mut cx);
        talk.take();
        assert_eq!(talk.answer(Err("Dysk jest pełny".into())), Some("Dysk jest pełny".into()));
        assert_eq!(talk.take(), [Order::State]);
        assert_eq!(talk.answer(Ok(state("dockyard"))), None);
        assert_eq!(talk.style, style);
        talk.order(Order::Save("Mój".into()), 0.0);
        talk.take();
        talk.answer(Err("Nie".into()));
        assert_eq!((talk.saved.take(), talk.take()), (Some(false), vec![Order::State]));
        assert_eq!(talk.answer(Err("Nie".into())), None, "drugi raz już nie mówi");
    }

    #[test]
    fn own_changes_that_come_back_are_nothing_new_but_a_strangers_are_asked_about() {
        let (mut talk, mut cx) = open();
        let style = talk.style.clone();
        talk.change_now(round(&style, 1.0), &mut cx);
        talk.change_now(round(&style, 2.0), &mut cx);
        talk.take();
        assert!(!talk.told(round(&style, 1.0), true) && !talk.told(round(&style, 2.0), true));
        assert!(talk.told(round(&style, 9.0), true));
        let mut mac = Talk::default();
        assert!(!mac.told(built_in("macos"), true) && mac.ready);
        let mut without = built_in("macos");
        without.bar.edge = crate::look::Edge::Bottom;
        assert!(!mac.told(without.clone(), false), "bez paska krawędź się nie liczy");
        assert!(mac.told(without, true));
    }

    #[test]
    fn answers_wait_while_a_piece_is_held() {
        let (mut talk, _) = open();
        talk.order(Order::Use("macos".into()), 0.0);
        talk.hold();
        talk.answer(Ok(state("macos")));
        assert_eq!(talk.style, built_in("dockyard"));
        talk.release(true);
        assert_eq!(talk.style, built_in("macos"));
    }
}
