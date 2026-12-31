//! Jedna praca asystenta w rozmowie: „Myślę”, potem kroki jeden pod drugim, na końcu zwinięte podsumowanie.

use super::bits::{self, arrive, glyph, seconds, short, sign, Rolling, CHEVRON, FLOW};
use crate::{
    sign::Orb,
    theme::{self, Theme},
};
use canvas::{
    curve::{over, BOTH, EASE, PLAIN},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, row, stack, text, Id, Node, Pack, Ring, Role, Side},
    stage::Cx,
};
use words::{pick, say};

/// Po tylu milisekundach od końca kroki się zwijają, chyba że ktoś je właśnie czyta.
const FOLD: f64 = 900.0;

/// Co stoi w nagłówku albo w wierszu. Słowa powstają dopiero przy rysowaniu, bo język może się zmienić w trakcie pracy.
#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    /// Opis od programu.
    Told(String),
    Works,
    /// Komputerem steruje aplikacja o tej nazwie.
    Visits(String),
    Thinks,
    Waits,
    Writes,
    Steps(usize),
    /// Po tylu milisekundach.
    Done(f64),
    Stopped(Option<f64>),
    Broken,
}

impl Line {
    fn words(&self) -> String {
        match self {
            Line::Told(words) => words.clone(),
            Line::Works => pick("Pracuję", "Working").into(),
            Line::Visits(name) => say!("Steruje {name}", "{name} is controlling"),
            Line::Thinks => pick("Myślę", "Thinking").into(),
            Line::Waits => pick("Czekam na kolejny krok", "Waiting for the next step").into(),
            Line::Writes => pick("Piszę odpowiedź", "Writing the answer").into(),
            Line::Steps(count) => bits::steps(*count),
            Line::Done(ms) => say!("Gotowe w {}", "Done in {}", seconds(*ms)),
            Line::Broken => pick("Przerwane", "Interrupted").into(),
            Line::Stopped(None) => pick("Zatrzymano", "Stopped").into(),
            Line::Stopped(Some(ms)) => say!("Zatrzymano po {}", "Stopped after {}", seconds(*ms)),
        }
    }
}

struct Row {
    /// Cały opis, bo w wierszu widać tylko początek.
    tip: String,
    line: Line,
    words: Rolling,
    /// `None`: model decyduje, co dalej.
    glyph: Option<&'static str>,
    born: f64,
}

pub struct Run {
    id: Id,
    label: Line,
    head: Line,
    title: Rolling,
    rows: Vec<Row>,
    /// Ile było kroków; wiersz „Myślę” nim nie jest.
    count: usize,
    since: f64,
    born: f64,
    /// Wczytana z historii, bez zegara.
    past: bool,
    /// Odpowiedź już się pisze, a kroków nie ma, więc nie ma czego pokazać.
    hidden: bool,
    over: Option<(f64, bool)>,
    folded: bool,
    /// Kiedy sprawdzić, czy można zwinąć.
    fold: Option<f64>,
    /// Kiedy ostatnio zmieniła wysokość.
    turned: f64,
}

impl Run {
    pub fn new(key: usize, label: Line, past: bool, now: f64) -> Self {
        Run {
            id: Id::from(("assistant-run", key)), label, head: Line::Thinks, title: Rolling::new(&Line::Thinks.words()),
            rows: Vec::new(), count: 0, since: now, born: if past { f64::NEG_INFINITY } else { now }, past, hidden: false, over: None, folded: false, fold: None, turned: f64::NEG_INFINITY,
        }
    }
    fn idle(&self) -> bool {
        self.rows.last().is_some_and(|row| row.glyph.is_none())
    }
    fn call(&mut self, line: Line, now: f64) {
        self.title.say(&line.words(), now);
        self.head = line;
    }
    fn say(&mut self, glyph: Option<&'static str>, tip: &str, line: Line, now: f64) {
        if !self.idle() {
            self.rows.push(Row { tip: String::new(), line: Line::Thinks, words: Rolling::new(""), glyph: None, born: if self.past { f64::NEG_INFINITY } else { now } });
        }
        // „Myślę” zamienia się w krok, który z tego wyszedł.
        if let Some(row) = self.rows.last_mut() {
            (row.tip, row.glyph) = (tip.into(), glyph);
            row.words.say(&line.words(), now);
            row.line = line;
        }
    }
    pub fn step(&mut self, step: &str, now: f64) {
        self.hidden = false;
        if self.count == 0 {
            self.call(self.label.clone(), now);
        }
        self.count += 1;
        self.say(Some(glyph(step)), step, Line::Told(short(step)), now);
    }
    /// Krok się skończył, a model decyduje, co dalej.
    pub fn think(&mut self, line: Line, now: f64) {
        self.hidden = false;
        if self.count == 0 {
            self.call(line, now);
        } else {
            self.say(None, "", line, now);
        }
    }
    pub fn write(&mut self, now: f64) {
        if self.count > 0 {
            self.think(Line::Writes, now);
        } else {
            self.hidden = true;
        }
    }
    /// Koniec; `false`, gdy nie było ani jednego kroku i nie ma po czym zostać śladu.
    pub fn end(&mut self, line: Option<Line>, broken: bool, now: f64) -> bool {
        if self.count == 0 {
            return false;
        }
        if self.idle() {
            self.rows.pop();
        }
        self.over = Some((if self.past { f64::NEG_INFINITY } else { now }, broken));
        let line = line.unwrap_or(Line::Steps(self.count));
        if self.past {
            self.title.put(&line.words());
            self.head = line;
            self.folded = true;
        } else {
            self.call(line, now);
            self.fold = Some(now + FOLD);
        }
        true
    }
    pub fn toggle(&mut self, now: f64) {
        if self.count > 0 {
            self.turned = now;
            self.folded = !self.folded;
        }
    }
    /// Skończona i w spoczynku, więc poza ekranem nic się w niej nie zmieni.
    pub fn rests(&self, now: f64) -> bool {
        self.over.is_some() && self.fold.is_none() && now - self.turned > 400.0
    }
    pub fn shown(&self) -> bool {
        !self.hidden
    }

    fn row<M: 'static>(&mut self, cx: &mut Cx, theme: &Theme, at: usize, wide: f32) -> Node<M> {
        let (id, last) = (self.id.of(at), at + 1 == self.rows.len());
        let now = last && self.over.is_none();
        let row = &mut self.rows[at];
        row.words.again(&row.line.words());
        let mark = match row.glyph {
            Some(svg) => sign(svg).ink(if now { theme.accent } else { theme.muted }),
            None => {
                let t = cx.round(2000.0, FLOW) * 2.0;
                let t = BOTH.at(if t > 1.0 { 2.0 - t } else { t });
                blank().size(5.0, 5.0).round(1.5).fill(theme.accent).opacity(1.0 - 0.65 * t).mat(Mat::scale(1.0 - 0.3 * t, 1.0 - 0.3 * t)).layer()
            }
        };
        let ink = theme.muted;
        let words = row.words.node(cx, |words| text(words).font(13.0, 400).line(20.0).ink(ink), now.then_some((id.of("shine"), wide - 26.0)));
        let node = canvas::node::row([stack([mark]).size(16.0, 20.0).align(Side::Center).pack(Pack::Center), column([words]).flex()]).gap(10.0).pad(Edges::sides(4.0, 0.0)).id(id)
            .when(!row.tip.is_empty(), |node| node.tip(row.tip.clone())).role(Role::Item(false), row.words.text());
        let node = if last { node } else { node.kid(blank().at(7.5, 25.0).size(1.0, 6.0).fill(theme.edge)) };
        arrive(cx, node, row.born, 520.0, 6.0).when(at == 0, |node| node.margin(Edges { t: 2.0, ..Edges::default() }))
    }

    pub fn node<M: 'static>(&mut self, cx: &mut Cx, look: &crate::look::Look, wide: f32, toggle: M) -> Node<M> {
        let (theme, now, head) = (theme::now(), cx.now, self.id.of("head"));
        if let Some(at) = self.fold {
            if now >= at {
                (self.fold, self.turned) = (None, now);
                // Kto właśnie czyta kroki, temu nie znikną sprzed oczu.
                self.folded |= !cx.pointer.is_some_and(|p| cx.place(self.id).is_some_and(|place| place.contains(p)));
            } else {
                cx.later(at - now);
            }
        }
        self.title.again(&self.head.words());
        let thinking = self.count == 0;
        let near = cx.hovered(head) && !thinking;
        let mut inside: Vec<Node<M>> = Vec::new();
        inside.push(match self.over {
            Some((_, true)) => bits::halted().ink(theme.muted),
            Some((at, false)) => bits::tick(cx, now - at).ink(theme.accent),
            None if thinking => bits::rays(cx),
            None => bits::nudged(Orb::chosen(look, 18.0).working(true).node(cx, self.id.of("orb")).layer(), -1.0, -1.0),
        });
        let ink = if self.over.is_some() && !near { theme.muted } else { theme.text };
        let shines = self.over.is_none().then_some((self.id.of("shine"), wide - 60.0));
        inside.push(self.title.node(cx, |words| text(words).font(13.0, 500).line(20.0).ink(ink), shines));
        if self.over.is_none() && !self.past {
            let gone = (now - self.since).max(0.0);
            if gone >= 1000.0 {
                inside.push(text(seconds((gone / 1000.0).floor() * 1000.0)).font(13.0, 400).line(20.0).tabular().ink(theme.muted).shrink(0.0));
            }
            cx.later(1000.0 - gone % 1000.0);
        }
        if !thinking {
            let seen = near || cx.ringed(head) || self.folded;
            let seen = cx.on(head.of("seen"), seen, over(160.0, PLAIN));
            let turn = cx.on(head.of("turn"), self.folded, over(220.0, EASE));
            inside.push(bits::nudged(sign(CHEVRON).ink(theme.muted).opacity(seen).mat(Mat::turn(-90.0 * turn)), -4.0, 0.0));
        }
        let title = self.title.text().to_owned();
        let top = row(inside).gap(10.0).h(32.0).round(16.0).id(head).own(Side::Start).shrink(1.0).ring(Ring::Outside(theme.focus)).role(Role::Button, title);
        let top = if thinking {
            top.pad(Edges::css(0.0, 13.0, 0.0, 9.0)).fill(theme.raised).kid(blank().place(canvas::node::Place { l: Some(-1.0), t: Some(-1.0), r: Some(-1.0), b: Some(-1.0) }).round(17.0).edge(1.0, theme.line).off())
        } else {
            top.pad(Edges::sides(0.0, 10.0)).margin(Edges { l: -10.0, ..Edges::default() }).click(toggle)
        };
        let open = 1.0 - cx.on(self.id.of("fold"), self.folded, over(320.0, EASE));
        let bright = 1.0 - cx.on(self.id.of("fade"), self.folded, over(220.0, PLAIN));
        let list = (open > 0.0 && !self.rows.is_empty()).then(|| {
            let rows: Vec<Node<M>> = (0..self.rows.len()).map(|at| self.row(cx, &theme, at, wide)).collect();
            let list = column(rows).w(wide);
            if open >= 1.0 {
                return list;
            }
            let high = measure(&list, Some(wide), cx.words()).h;
            column([list.shrink(0.0)]).h(high * open).clip().opacity(bright.max(0.01)).layer().off()
        });
        let node = column([top]).kids(list).id(self.id);
        arrive(cx, node, self.born, 420.0, 6.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx, stage::{Stage, View}};
    use std::rc::Rc;

    struct Alone(Run);
    impl View for Alone {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            self.0.node(cx, &Default::default(), 300.0, ())
        }
        fn update(&mut self, (): (), _: &mut Cx) {}
    }

    /// Język jest wspólny dla wszystkich prób, więc stare słowa są tu wpisane ręcznie.
    #[test]
    fn words_are_made_when_they_are_drawn() {
        let mut run = Run::new(1, Line::Works, false, 0.0);
        let mut stage = {
            run.step("Czytam plik", 0.0);
            run.think(Line::Thinks, 0.0);
            Stage::new(Alone(run), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 400.0, h: 300.0 }, 1.0))
        };
        let old = |run: &mut Run| {
            run.title.put("poprzedni język");
            run.rows.last_mut().unwrap().words.put("poprzedni język");
        };
        let said = |stage: &Stage<Alone>| stage.said().map(str::to_owned).collect::<Vec<_>>();
        old(&mut stage.view.0);
        stage.frame(1000.0);
        let all = said(&stage);
        for words in [pick("Pracuję", "Working"), pick("Myślę", "Thinking"), "Czytam plik"] {
            assert!(all.iter().any(|one| one == words), "{words}: {all:?}");
        }
        assert!(!all.iter().any(|one| one == "poprzedni język"), "{all:?}");
        stage.view.0.end(Some(Line::Done(2500.0)), false, 1000.0);
        stage.view.0.title.put("poprzedni język");
        stage.frame(2000.0);
        assert!(said(&stage).contains(&pick("Gotowe w 2,5 s", "Done in 2.5 s").to_owned()), "{:?}", said(&stage));
    }
}
