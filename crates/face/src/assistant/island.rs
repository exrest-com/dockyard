//! Wyspa u góry ekranu: asystent, gdy okno rozmowy jest schowane. Mówi, co robi, i słucha.
//! Rozwinięta pokazuje ostatnie kroki i Stop. Okno jest większe od wyspy, a poza nią przepuszcza kliknięcia.

use super::{
    aura::Glow,
    bits::{self, arrive, arrives, clock, glyph, short, sign, Rolling, Tone},
    event::{Event, Phase, State, Voice},
    sphere::{Mood, Sphere},
};
use crate::{popup::ROOM, sign::Orb, theme, Tell};
use canvas::{
    color::black,
    curve::{over, Curve, EASE, PLAIN},
    geom::{rect, Edges, Mat, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    layout::measure,
    node::{blank, column, draw, row, spring, stack, text, Node, Pack, Place, Ring, Role, Side},
    stage::{Cx, View},
    svg::Path,
};
use std::rc::Rc;
use words::pick;

/// Tyle widać wynik.
const STAY: f64 = 6000.0;
/// Inna aplikacja nie mówi, że skończyła, więc poznajemy to po ciszy.
const SILENCE: f64 = 12_000.0;
/// Po tylu milisekundach schowanej wyspy nie widać.
const HIDE: f64 = 170.0;
const WIDE: f32 = 340.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Pokazuje się albo już jej nie widać (`island_shape`): wtedy okno można schować. Rozmiaru program nie potrzebuje.
    Shown(bool),
    /// Poświata u góry ekranu (`aura`).
    Aura(Option<Glow>),
    /// Otwiera rozmowę (`toggle_assistant`).
    Open,
    /// Kursor jest nad przyciskiem rozmowy, więc jej okno może się już przygotować (`warm_popup`).
    Warm,
    /// `agent_stop`.
    Stop,
    /// Kończy rozmowę głosową (`voice_talk` z `on: false`).
    Hush,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Expand,
    Open,
    Warm,
    Stop,
    Dismiss,
}

struct Work {
    /// Nazwa innej aplikacji.
    by: Option<String>,
    since: f64,
    /// Ile pokazuje zegar, gdy praca się skończyła.
    took: Option<f64>,
    /// Podczas słuchania nie ma czego liczyć.
    timed: bool,
    answer: String,
    writing: bool,
    stopped: bool,
    over: bool,
    /// Samo słuchanie.
    ear: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    None,
    Halted,
    Good(f64),
    Bad,
}

pub struct Island {
    tell: Tell<Act>,
    work: Option<Work>,
    phase: Phase,
    /// Inna aplikacja właśnie wykonuje polecenie.
    active: bool,
    chat_open: bool,
    shown: bool,
    /// Kiedy wyspa zniknie do końca.
    gone: Option<f64>,
    leave: Option<f64>,
    expanded: Option<f64>,
    glow: Option<Glow>,
    who: String,
    line: Rolling,
    shines: bool,
    working: bool,
    end: End,
    steps: Vec<(String, f64)>,
    answer: String,
    ball: Sphere,
    /// Które to pokazanie: nowe zaczyna od swojego rozmiaru.
    turn: usize,
}

impl Island {
    pub fn new(tell: Tell<Act>) -> Self {
        Island {
            tell, work: None, phase: Phase::Off, active: false, chat_open: false, shown: false, gone: None, leave: None, expanded: None, glow: None, who: String::new(), line: Rolling::new(""), shines: false, working: false,
            end: End::None, steps: Vec::new(), answer: String::new(), ball: Sphere::new(78.0, 170), turn: 0,
        }
    }

    /* ---- kształt ---- */

    fn show(&mut self, on: bool, now: f64) {
        if self.shown == on {
            return;
        }
        self.shown = on;
        self.gone = (!on).then_some(now + HIDE);
        if on {
            self.turn += 1;
            (self.tell)(Act::Shown(true));
        }
    }
    /// Poświata od górnej krawędzi ekranu: najmocniejsza w rozmowie, słabsza przy pracy, a po niej żadna.
    fn shine(&mut self) {
        let glow = match &self.work {
            None => None,
            Some(_) if self.chat_open => None,
            Some(_) if self.phase.talks() => Some(match bits::mood_of(self.phase) {
                Mood::Idle => Glow::Idle,
                Mood::Listen => Glow::Listen,
                Mood::Think => Glow::Think,
                Mood::Speak => Glow::Speak,
            }),
            Some(work) => (!work.over).then_some(Glow::Work),
        };
        if glow != self.glow {
            self.glow = glow;
            (self.tell)(Act::Aura(glow));
        }
    }
    fn refresh(&mut self, now: f64) {
        self.show(self.work.is_some() && !self.chat_open, now);
        self.shine();
    }
    fn drop(&mut self, now: f64) {
        (self.leave, self.work) = (None, None);
        self.spin(false);
        self.refresh(now);
    }
    /// Wynik znika po chwili, samo słuchanie od razu, a w trakcie rozmowy nic.
    fn rest(&mut self, now: f64) {
        match &self.work {
            Some(work) if work.over => {
                if self.phase.talks() {
                    self.leave = None;
                } else if work.ear {
                    self.drop(now);
                } else {
                    self.leave = Some(now + STAY);
                }
            }
            _ => {}
        }
    }
    /// To, na co przyszła pora, także wtedy, gdy schowane okno dawno się nie rysowało.
    fn tick(&mut self, cx: &Cx) {
        let now = cx.now;
        if self.leave.is_some_and(|at| now >= at) {
            // Kto trzyma na niej kursor, jeszcze czyta.
            if self.shown && cx.pointer.is_some_and(|p| cx.place("island").is_some_and(|place| place.contains(p))) {
                self.leave = Some(now + 1500.0);
            } else {
                self.drop(now);
            }
        }
        if self.gone.is_some_and(|at| now >= at) {
            (self.gone, self.expanded) = (None, None);
            (self.tell)(Act::Shown(false));
        }
    }

    /* ---- praca ---- */

    fn clean(&mut self, by: Option<String>, ear: bool, now: f64) {
        self.leave = None;
        self.who = by.clone().unwrap_or_else(|| pick("Asystent", "Assistant").into());
        self.work = Some(Work { by, since: now, took: None, timed: !ear, answer: String::new(), writing: false, stopped: false, over: ear, ear });
        self.steps.clear();
        self.answer.clear();
        self.end = End::None;
        self.spin(!ear);
    }
    fn begin(&mut self, by: Option<String>, now: f64) {
        self.clean(by, false, now);
        self.say(pick("Myślę", "Thinking"), now);
        self.refresh(now);
    }
    fn spin(&mut self, on: bool) {
        (self.working, self.shines) = (on, on);
    }
    fn say(&mut self, words: &str, now: f64) {
        if self.line.text() == words {
            return;
        }
        if !self.line.text().is_empty() && words.starts_with(self.line.text()) {
            self.line.put(words); // odpowiedź tylko urosła
        } else {
            self.line.say(words, now);
        }
    }
    fn finish(&mut self, words: &str, good: bool, now: f64) {
        // Koniec poprzedniej pracy może przyjść, gdy już słuchamy dalej.
        let Some(work) = self.work.as_mut().filter(|work| !work.ear) else { return };
        if !work.over {
            work.took = Some(now - work.since);
        }
        work.over = true;
        let stopped = work.stopped;
        self.shine();
        self.spin(false);
        self.end = if stopped { End::Halted } else if good { End::Good(now) } else { End::Bad };
        self.answer = plain(words);
        if self.expanded.is_some() {
            self.steps.clear(); // jest miejsce na odpowiedź
        }
        let said = if stopped { pick("Zatrzymano", "Stopped").into() } else if self.answer.is_empty() { pick("Gotowe", "Done").into() } else { self.answer.clone() };
        self.say(&said, now);
        self.rest(now);
    }

    /* ---- rozmowa głosowa ---- */

    /// Teraz wyspa należy do rozmowy, więc kroki innych aplikacji jej nie zabierają.
    fn taken(&self) -> bool {
        matches!(self.phase, Phase::Connecting | Phase::Listening | Phase::Speaking)
    }
    fn hearken(&mut self, words: &str, now: f64) {
        self.clean(None, true, now);
        self.say(words, now);
        self.refresh(now);
    }
    /// To, co już słychać: całe zdania odpowiedzi, która może się jeszcze pisać.
    fn speak(&mut self, now: f64) {
        let Some(work) = self.work.as_ref().filter(|work| work.by.is_none() && !work.over) else { return };
        let answer = plain(if work.writing { sentences(&work.answer).unwrap_or(&work.answer) } else { &work.answer });
        if !answer.is_empty() {
            self.shines = false;
            self.say(&answer, now);
            self.answer = answer;
        }
    }
    /// Krótko, co przeszkodziło w rozmowie.
    fn complain(&mut self, problem: &str, now: f64) {
        let Some(work) = &mut self.work else { return };
        work.ear = false; // jest co przeczytać
        if work.over {
            self.spin(false);
            self.end = End::Bad;
        }
        self.say(problem, now);
    }
    fn voice(&mut self, voice: Voice, now: f64) {
        let (before, next) = (self.phase, voice.phase);
        self.phase = next;
        self.ball.mood(bits::mood_of(next));
        self.ball.level(0.0);
        if before != next {
            match next {
                Phase::Listening => self.hearken(pick("Słucham…", "Listening…"), now),
                Phase::Connecting => {
                    self.hearken(pick("Łączę…", "Connecting…"), now);
                    self.shines = true;
                }
                _ => {}
            }
        }
        if next == Phase::Thinking {
            if self.work.as_ref().is_some_and(|work| work.ear) {
                self.spin(true);
                self.say(pick("Myślę", "Thinking"), now);
            }
            if before == Phase::Speaking && self.work.as_ref().is_some_and(|work| !work.over) {
                self.shines = true;
                self.say(pick("Myślę", "Thinking"), now);
            }
        }
        if next == Phase::Speaking {
            self.speak(now);
        }
        if let Some(problem) = voice.problem.filter(|problem| !problem.is_empty() && (before.talks() || next.talks())) {
            self.complain(&problem, now);
        }
        if before != next {
            self.shine();
            self.rest(now);
        }
    }

    /// Stan z `agent_state` zaraz po utworzeniu okna.
    pub fn load(&mut self, state: State, cx: &mut Cx) {
        let now = cx.now;
        self.chat_open = state.shown;
        if state.busy && self.work.is_none() {
            self.begin(None, now);
        }
        if let Some(voice) = state.voice.filter(|_| self.phase == Phase::Off) {
            self.voice(voice, now);
        }
        self.refresh(now);
        cx.redraw();
    }

    /// Zdarzenie `island`, a z `agent` głośność.
    pub fn hear(&mut self, event: Event, cx: &mut Cx) {
        let now = cx.now;
        self.tick(cx);
        let runs = self.work.as_ref().is_some_and(|work| !work.over);
        match event {
            // Spóźniony zapis: odpowiedź już się pokazuje, więc nie zaczynamy od nowa.
            Event::User { late: false, .. } => self.begin(None, now),
            Event::Voice(voice) => self.voice(voice, now),
            Event::Level { level } if self.phase.talks() => self.ball.level(level),
            Event::Caption { who, text } if who == "user" && self.phase == Phase::Listening && self.work.as_ref().is_some_and(|work| work.ear) => self.say(&plain(&text), now),
            Event::Step { by: Some(_), .. } if self.taken() => {}
            Event::Step { text, by } => {
                if !runs {
                    self.begin(by.clone(), now);
                }
                let (active, talks) = (self.active, self.phase == Phase::Speaking);
                let Some(work) = &mut self.work else { return };
                if work.by.is_some() {
                    self.leave = (!active).then_some(now + SILENCE);
                }
                let what = short(&match &by {
                    Some(name) if by != work.by => format!("{name}: {text}"),
                    _ => text,
                });
                work.writing = false;
                self.steps.push((what.clone(), now));
                if self.steps.len() > 3 {
                    self.steps.remove(0);
                }
                if !talks {
                    self.say(&what, now);
                }
            }
            Event::Think if runs && self.phase != Phase::Speaking => self.say(pick("Myślę", "Thinking"), now),
            Event::Text { delta, fresh } => {
                // Odpowiedź wyprzedziła zapis pytania.
                if fresh && self.work.as_ref().is_none_or(|work| work.over || work.ear) {
                    self.begin(None, now);
                }
                let Some(work) = self.work.as_mut().filter(|work| !work.over) else { return };
                if !std::mem::replace(&mut work.writing, true) {
                    work.answer.clear();
                }
                work.answer.push_str(&delta);
                if self.phase == Phase::Speaking {
                    self.speak(now);
                } else {
                    self.say(pick("Piszę odpowiedź", "Writing the answer"), now);
                }
            }
            Event::Say { text } => {
                if let Some(work) = &mut self.work {
                    (work.answer, work.writing) = (text, false);
                }
                if self.phase == Phase::Speaking {
                    self.speak(now);
                }
            }
            Event::Stopped => {
                self.active = false;
                let Some(work) = self.work.as_mut().filter(|work| !work.over) else { return };
                work.stopped = true;
                // O końcu własnej pracy powie `done`.
                if work.by.is_some() {
                    self.finish("", true, now);
                }
            }
            Event::Done { .. } => {
                let answer = self.work.as_ref().map(|work| work.answer.clone()).unwrap_or_default();
                // Zdanie, na które nikt nie odpowiedział (np. z telewizora), nie zostawia wyspy na „Myślę”.
                if self.phase == Phase::Listening && runs && answer.is_empty() {
                    self.hearken(pick("Słucham…", "Listening…"), now);
                } else {
                    self.finish(&answer, true, now);
                }
            }
            Event::Error { message, .. } => self.finish(&message, false, now),
            Event::Outside { on, name } => {
                self.active = on;
                if !self.taken() {
                    if on && !runs {
                        self.begin(Some(name), now);
                    }
                    if self.work.as_ref().is_some_and(|work| work.by.is_some() && !work.over) {
                        self.leave = (!on).then_some(now + SILENCE);
                    }
                }
            }
            Event::Window { shown } => {
                self.chat_open = shown;
                // Wynik widać było w rozmowie.
                if self.work.as_ref().is_some_and(|work| work.over) && !self.phase.talks() {
                    self.drop(now);
                } else {
                    self.refresh(now);
                }
            }
            Event::Reset => self.drop(now),
            _ => return,
        }
        cx.redraw();
    }

    /* ---- obraz ---- */

    /// Kręci się, dopóki trwa praca, a potem zamienia się w znaczek.
    fn ring(&self, cx: &mut Cx) -> Option<Node<Msg>> {
        let theme = theme::now();
        if self.working {
            let turn = cx.round(900.0, 15.0) * 360.0;
            let (accent, line) = (theme.accent, theme.line);
            return Some(draw(14.0, 14.0, move |r, _| {
                let arc = |from: f32, sweep: f32, ink| Cmd::Line(Shape::Path(Rc::new(Path::arc(r.center(), 6.03, from, sweep)), Mat::ID), Paint::Solid(ink), pen(1.95));
                vec![arc(-90.0, 100.8, accent), arc(10.8, 259.2, line)]
            }).mat(Mat::turn(turn)).shrink(0.0).layer());
        }
        let mark = match self.end {
            End::None => return None,
            End::Halted => bits::halted().ink(theme.muted),
            End::Good(at) => bits::tick(cx, cx.now - at).ink(theme.good),
            End::Bad => bits::bad().ink(theme.danger),
        };
        // Znaczek jest odrobinę większy od pierścienia.
        Some(stack([mark.at(-1.0, -1.0)]).size(14.0, 14.0).shrink(0.0))
    }

    fn head(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let (talks, wide) = (self.phase.talks(), self.expanded.is_some());
        let outside = self.work.as_ref().is_some_and(|work| work.by.is_some());
        let mut inside: Vec<Node<Msg>> = Vec::new();
        if talks {
            inside.push(self.ball.node(cx).margin(Edges::css(-4.0, 2.0, -4.0, -6.0)));
        } else {
            let orb = Orb::chosen(&theme::look(), 20.0).working(self.working).node_in(cx, "island-mark");
            inside.push(bits::nudged(orb.when(self.working, |orb| orb.layer()), -1.0, 0.0));
            if wide || outside {
                inside.push(text(&self.who).font(13.0, 600).line(17.55).max_w(130.0).shrink(0.0));
            }
        }
        let shines = self.shines.then_some(("island-shine".into(), WIDE - if talks { 112.0 } else { 90.0 }));
        inside.push(self.line.node(cx, |words| if talks { text(words).font(15.0, 500).line(20.25).lines(2).ink(theme.text) } else { text(words).font(13.0, if wide { 400 } else { 500 }).line(17.55).ink(theme.text) }, shines));
        if !talks {
            let time = self.work.as_ref().filter(|work| work.timed).map(|work| {
                let gone = work.took.unwrap_or_else(|| (cx.now - work.since).max(0.0));
                if work.took.is_none() {
                    cx.later(1000.0 - gone % 1000.0);
                }
                clock(gone)
            });
            if let Some(time) = time {
                inside.push(spring());
                inside.push(text(time).font(13.0, 400).line(17.55).tabular().ink(theme.muted).margin(Edges { l: 6.0 - 8.0, ..Edges::default() }).shrink(0.0));
            }
            inside.extend(self.ring(cx));
        }
        let name = if talks { self.line.text().to_owned() } else { format!("{}: {}", self.who, self.line.text()) };
        let head = row(inside).id("island-head").click(Msg::Expand).role(Role::Button, name).ring(Ring::Inside(theme.focus)).shrink(0.0);
        if talks { head.gap(6.0).h(78.0).pad(Edges::css(0.0, 22.0, 0.0, 12.0)) } else { head.gap(8.0).h(38.0).pad(Edges::css(0.0, 13.0, 0.0, 12.0)) }
    }

    /// Stała szerokość, żeby tekst nie łamał się na nowo podczas rośnięcia.
    fn more(&mut self, cx: &mut Cx, since: f64) -> Node<Msg> {
        let theme = theme::now();
        let mut inside: Vec<Node<Msg>> = Vec::new();
        if !self.steps.is_empty() {
            let last = self.steps.len() - 1;
            let rows: Vec<Node<Msg>> = self.steps.iter().enumerate().map(|(at, (what, born))| {
                let now = self.working && at == last;
                let node = row([sign(glyph(what)).ink(if now { theme.accent } else { theme.muted }), text(what).font(13.0, 400).line(17.55).ink(if now { theme.text } else { theme.muted })]).gap(9.0).h(28.0).role(Role::Item(false), what);
                arrive(cx, node, born.max(since), 420.0, 8.0)
            }).collect();
            inside.push(column(rows).pack(Pack::End).h(84.0));
        }
        if !self.answer.is_empty() {
            inside.push(text(&self.answer).font(13.0, 400).line(18.85).lines(5).margin(Edges::css(4.0, 0.0, 0.0, 0.0)).role(Role::Text, &self.answer));
        }
        let half = (WIDE - 28.0 - 6.0) / 2.0;
        let open = bits::button(cx, "island-open", pick("Otwórz rozmowę", "Open conversation"), Tone::Plain, Msg::Open).enter(Msg::Warm).w(half);
        let end = if self.working { bits::button(cx, "island-stop", pick("Zatrzymaj", "Stop"), Tone::Danger, Msg::Stop) } else { bits::button(cx, "island-dismiss", pick("Zamknij", "Close"), Tone::Plain, Msg::Dismiss) };
        inside.push(row([open, end.w(half)]).gap(6.0).margin(Edges { t: 10.0, ..Edges::default() }));
        let node = column(inside).w(WIDE).pad(Edges::css(4.0, 14.0, 14.0, 14.0)).shrink(0.0);
        match arrives(cx, since, 320.0) {
            Some(near) => node.opacity(near.max(0.01)).layer(),
            None => node,
        }
    }
}

/// Treść odpowiedzi bez znaczników, w jednym kawałku.
fn plain(text: &str) -> String {
    let text = text.replace("**", "").replace('`', "");
    let lines = text.lines().map(|line| {
        let bare = line.trim_start();
        let rest = bare.trim_start_matches('#');
        if rest.len() < bare.len() && rest.starts_with(char::is_whitespace) { rest } else { line }
    });
    lines.flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ")
}

/// Początek, który kończy się całym zdaniem.
fn sentences(text: &str) -> Option<&str> {
    text.char_indices().rev().filter(|(_, c)| matches!(c, '.' | '!' | '?' | '…')).map(|(at, c)| at + c.len_utf8()).find(|end| text[*end..].chars().next().is_none_or(char::is_whitespace)).map(|end| &text[..end])
}

impl View for Island {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        self.tick(cx);
        let now = cx.now;
        for at in [self.leave, self.gone].into_iter().flatten() {
            cx.later(at - now);
        }
        let near = cx.enter("island-seen", 0.0, self.shown as u8 as f32, over(160.0, PLAIN));
        let pose = cx.enter("island-pose", 0.0, self.shown as u8 as f32, over(320.0, Curve::Bezier(0.34, 1.4, 0.64, 1.0)));
        if near <= 0.0 && !self.shown {
            cx.reach = Some(Rect::default());
            return blank().full();
        }
        let theme = theme::now();
        let head = self.head(cx);
        let more = self.expanded.map(|since| self.more(cx, since));
        let inside = column([head]).kids(more);
        // Sama głowa jest tak szeroka jak jej treść, a rozwinięta wyspa ma stałą szerokość.
        let size = measure(&inside, Some(WIDE), cx.words());
        let key = canvas::node::Id::from(("island", self.turn));
        let how = over(320.0, EASE);
        let w = cx.ease(key.of("w"), if self.expanded.is_some() { WIDE } else { size.w.ceil().min(WIDE) }, how);
        let h = cx.ease(key.of("h"), size.h, how);
        let round = cx.ease(key.of("round"), if self.phase.talks() { 32.0 } else if self.expanded.is_some() { 22.0 } else { 19.0 }, how).min(h / 2.0);
        let around = Place { l: Some(-1.0), t: Some(-1.0), r: Some(-1.0), b: Some(-1.0) };
        let place = rect(((cx.size.w - w) / 2.0).round(), ROOM.1, w, h);
        // Poza tym okna nie ma, więc musi się tu zmieścić także cień.
        cx.reach = Some(if self.shown { rect(place.x - ROOM.0, 0.0, w + 2.0 * ROOM.0, h + 2.0 * ROOM.1) } else { Rect::default() });
        let grown = Mat::scale(0.9 + 0.1 * pose, 0.9 + 0.1 * pose).then(&Mat::shift(0.0, -18.0 * (1.0 - pose)));
        let island = blank().id("island").at(place.x, place.y).size(w, h).round(round).fill(theme.island).ink(theme.text).shadow(0.0, 4.0, 9.0, black(0.35)).solid()
            .kid(blank().place(around).round(round + 1.0).edge(1.0, theme.edge).off())
            .kid(inside.at(0.0, 0.0).size(w, h).align(Side::Stretch).round(round).clip())
            .opacity(near.max(0.01)).mat(if cx.still { Mat::ID } else { grown }).pivot(0.5, 0.0).layer();
        blank().full().kid(island)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Expand => self.expanded = if self.expanded.is_some() { None } else { Some(cx.now) },
            Msg::Open => (self.tell)(Act::Open),
            Msg::Warm => (self.tell)(Act::Warm),
            Msg::Stop => (self.tell)(Act::Stop),
            Msg::Dismiss => {
                // Schowana wyspa nie może zostawić otwartego mikrofonu, więc kończymy też rozmowę.
                if self.phase.talks() {
                    (self.tell)(Act::Stop);
                    (self.tell)(Act::Hush);
                }
                self.drop(cx.now);
            }
        }
    }
}

#[cfg(test)]
mod tests;
