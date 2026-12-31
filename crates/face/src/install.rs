//! Guziki „Zainstaluj” i „Zaktualizuj” przy programach, których Dockyard potrzebuje, i postęp obok nich.
//! Resztę robi src/install.rs, zawsze dopiero po kliknięciu. Korzystają z tego limity, a później też Centrum.

use crate::theme;
use canvas::{
    curve::{over, Curve, BOTH, EASE},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, icon, part, row, text, Len, Node, Pack, Role, Side},
    stage::Cx,
    text::Align,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use words::{english, pick};

/// Jeden program: `View` z `src/install.rs`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Program {
    /// `claude`, `codex`, `gemini`, `openbot` albo `aeri`.
    pub id: String,
    pub there: bool,
    pub can: bool,
    pub newer: Option<String>,
    pub busy: bool,
    pub trouble: Option<String>,
    pub stage: Option<String>,
    pub share: Option<f64>,
    pub done: Option<f64>,
    pub all: Option<f64>,
    pub ended: Option<Ended>,
    /// Ile milisekund ma jeszcze stać wiadomość, że się udało.
    pub left: Option<f64>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Ended {
    pub what: What,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Installed,
    Updated,
    Same,
    Done,
}

/// Co da się teraz zrobić.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Offer {
    Install,
    Update,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Busy,
    /// Udało się przed chwilą.
    Done,
    Failed,
}

/// Guzik przy programie.
#[derive(Clone, PartialEq, Debug)]
pub struct Dress {
    pub words: String,
    /// Dla czytnika ekranu: zawsze z nazwą programu.
    pub name: String,
    pub tip: String,
    pub busy: bool,
    /// Drugie pole `install_start`: nowszej wersji nie widać, ale ze starą nie da się odczytać limitów.
    pub stale: bool,
}

const TICK: &str = r#"<svg viewBox="0 0 20 20"><path class="tick" d="m4.5 10.5 3.6 3.6 7.4-8"/></svg>"#;

fn named(id: &str) -> &'static str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "gemini" => "Antigravity CLI",
        "openbot" => "OpenBot",
        _ => "Aeri",
    }
}

/// Instalowanie to też zgoda na warunki, więc mówimy o tym przed kliknięciem.
pub fn terms() -> &'static str {
    pick("Program pobierzemy z oficjalnego źródła. Instalując go, zgadzasz się na warunki jego autorów.", "The program comes from its official source. By installing it you accept the terms of its makers.")
}

/// Liczba z najwyżej jednym miejscem po przecinku, tak jak pisze ją dany język.
fn number(value: f64, en: bool) -> String {
    let tenths = (value * 10.0).round() as u64;
    let (whole, rest) = ((tenths / 10).to_string(), tenths % 10);
    let (between, dot, least) = if en { (",", ".", 4) } else { ("\u{a0}", ",", 5) };
    let mut out = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) && whole.len() >= least {
            out.push_str(between);
        }
        out.push(digit);
    }
    if rest > 0 { format!("{out}{dot}{rest}") } else { out }
}

impl Program {
    /// Etap zwykłymi słowami, bez liczb.
    fn stage(&self) -> String {
        match self.stage.as_deref() {
            Some("downloading") => pick("Pobieram", "Downloading").into(),
            Some("checking") => pick("Sprawdzam pobrany plik", "Checking the downloaded file").into(),
            Some("finishing") => pick("Kończę", "Finishing").into(),
            Some("installing") if self.there => pick("Aktualizuję, to może potrwać minutę", "Updating, this may take a minute").into(),
            Some("installing") => {
                let words = pick("Instaluję, to może potrwać minutę", "Installing, this may take a minute");
                // Te programy przynoszą własny instalator albo części wspólne dla całego komputera.
                let asks = matches!(&*self.id, "codex" | "openbot");
                if asks { format!("{words}. {}", pick("Windows może zapytać o zgodę", "Windows may ask for permission")) } else { words.into() }
            }
            _ => pick("Przygotowuję", "Getting ready").into(),
        }
    }

    fn amount(&self) -> Option<String> {
        let (en, done) = (english(), self.done?);
        Some(match self.all.filter(|all| *all > 0.0) {
            Some(all) => format!(": {} {} {} MB", number(done, en), pick("z", "of"), number(all, en)),
            None => format!(": {} MB", number(done, en)),
        })
    }
}

fn finish(ended: &Ended) -> String {
    let words = match ended.what {
        What::Installed => pick("Zainstalowano", "Installed"),
        What::Updated => pick("Zaktualizowano", "Updated"),
        What::Same => pick("Nie ma nic nowszego", "There is nothing newer"),
        What::Done => pick("Gotowe", "Done"),
    };
    ended.version.as_ref().map_or(words.to_owned(), |version| format!("{words}, {} {version}", pick("wersja", "version")))
}

/// Co program mówi o instalowaniu (`install_state` i zdarzenie `install`).
#[derive(Default)]
pub struct Install {
    all: Vec<Program>,
    /// Program i chwila, w której schować wiadomość, że się udało.
    until: HashMap<String, f64>,
    /// Wiadomość, której czas już minął; starsza lista może ją jeszcze przynieść.
    hidden: HashMap<String, Ended>,
    /// Programy, przy których widok prosi o nowszą wersję, choć jej nie widać.
    stales: HashSet<String>,
}

impl Install {
    pub fn set(&mut self, all: Vec<Program>, now: f64) {
        for one in &all {
            if one.trouble.is_none() {
                self.stales.remove(&one.id);
            }
            match &one.ended {
                None => {
                    self.until.remove(&one.id);
                    self.hidden.remove(&one.id);
                }
                Some(ended) if !self.until.contains_key(&one.id) && self.hidden.get(&one.id) != Some(ended) => {
                    if let Some(left) = one.left.filter(|left| *left > 0.0) {
                        self.until.insert(one.id.clone(), now + left);
                    }
                }
                _ => {}
            }
        }
        self.all = all;
    }

    /// `install_start` odmówiło.
    pub fn refused(&mut self, id: &str, reason: String) {
        if let Some(one) = self.all.iter_mut().find(|one| one.id == id) {
            one.trouble = Some(reason);
        }
    }

    /// Na początku klatki: gdy minie czas ostatniej wiadomości, wraca zwykły wygląd.
    pub fn tick(&mut self, cx: &mut Cx) {
        let now = cx.now;
        let gone: Vec<String> = self.until.iter().filter(|(_, until)| **until <= now).map(|(id, _)| id.clone()).collect();
        for id in gone {
            self.until.remove(&id);
            if let Some(ended) = self.one(&id).and_then(|one| one.ended.clone()) {
                self.hidden.insert(id, ended);
            }
        }
        if let Some(next) = self.until.values().copied().reduce(f64::min) {
            cx.later(next - now + 1.0);
        }
    }

    fn one(&self, id: &str) -> Option<&Program> {
        self.all.iter().find(|one| one.id == id)
    }

    /// `stale`: limitów nie da się odczytać, więc pomóc może nowsza wersja.
    pub fn step(&self, id: &str, stale: bool) -> Option<Offer> {
        let one = self.one(id)?;
        if !one.there {
            return Some(Offer::Install);
        }
        (one.can && (one.newer.is_some() || stale || one.busy)).then_some(Offer::Update)
    }

    pub fn state(&self, id: &str) -> Option<State> {
        let one = self.one(id)?;
        if one.busy {
            Some(State::Busy)
        } else if self.until.contains_key(id) {
            Some(State::Done)
        } else {
            // Gdy program już jest i działa, dawny kłopot nic nie znaczy.
            (one.trouble.is_some() && self.step(id, self.stales.contains(id)).is_some()).then_some(State::Failed)
        }
    }

    /// Guzik, o ile jest po co. `brief`: obok stoi już nazwa programu.
    pub fn dress(&mut self, id: &str, stale: bool, brief: bool) -> Option<Dress> {
        if stale {
            self.stales.insert(id.to_owned());
        }
        let (offer, state) = (self.step(id, stale)?, self.state(id));
        if state == Some(State::Done) {
            return None; // na jego miejscu stoi wtedy, że się udało
        }
        let one = self.one(id)?;
        let words = match offer {
            Offer::Install if id == "aeri" => [pick("Pobierz", "Download"), pick("Instaluję…", "Installing…")],
            Offer::Install => [pick("Zainstaluj", "Install"), pick("Instaluję…", "Installing…")],
            Offer::Update => [pick("Zaktualizuj", "Update"), pick("Aktualizuję…", "Updating…")],
        };
        let (again, failed, name) = (pick("Spróbuj ponownie", "Try again"), state == Some(State::Failed), named(id));
        Some(Dress {
            words: match (one.busy, failed) {
                (true, _) => words[1].into(),
                (_, true) => again.into(),
                _ if brief => words[0].into(),
                _ => format!("{} {name}", words[0]),
            },
            name: if failed { format!("{again}: {name}") } else { format!("{} {name}", words[usize::from(one.busy)]) },
            tip: match (offer, &one.newer) {
                (Offer::Install, _) => terms().into(),
                (_, Some(newer)) => format!("{} {newer}", pick("Jest wersja", "There is version")),
                _ => String::new(),
            },
            busy: one.busy,
            stale: stale && one.newer.is_none(),
        })
    }

    /// Pasek i zdanie o tym, co się dzieje, jak się skończyło albo co się nie udało. `wide` to szerokość, którą dostanie, a `gap` to
    /// odstęp nad nim: pasek ma własny, więc liczy się większy.
    pub fn progress<M: 'static>(&self, cx: &mut Cx, id: &str, wide: f32, gap: f32, center: bool) -> Option<Node<M>> {
        let (state, one, theme) = (self.state(id)?, self.one(id)?, theme::now());
        let trouble = one.trouble.clone().unwrap_or_default();
        let words = match state {
            State::Busy if !trouble.is_empty() => trouble,
            State::Busy if one.stage.as_deref() == Some("installing") => one.stage(),
            State::Busy => one.stage() + &one.amount().unwrap_or("…".into()),
            State::Done => finish(one.ended.as_ref()?),
            State::Failed => trouble,
        };
        let ink = match state {
            State::Busy => theme.muted,
            State::Done => theme.text,
            State::Failed => theme.danger,
        };
        let key = canvas::node::Id::from(("install", id));
        let mut line = row([text(&words).font(12.0, 400).line(16.8).lines(0).tabular().text_align(if center { Align::Center } else { Align::Start }).shrink(1.0)]).gap(7.0).align(Side::Start);
        if center {
            line = line.pack(Pack::Center);
        }
        if state == State::Done {
            let drawn = cx.enter(key.of("tick"), 0.0, 1.0, over(450.0, EASE));
            line.kids.insert(0, icon(TICK, 16.0).stroke(2.0).ink(theme.good).part(part("tick").drawn(drawn)));
        }
        let mut all = column([]).ink(ink).margin(Edges::css(gap, 0.0, 0.0, 0.0));
        if state == State::Busy {
            let fill = blank().h(4.0).round(2.0).fill(theme.accent);
            let fill = match one.share {
                Some(share) => fill.w(Len::Part(cx.ease(key.of("share"), share as f32, over(300.0, Curve::Linear)))),
                None if cx.still => fill.w(Len::Part(1.0)).opacity(0.45),
                // Nie wiadomo, ile jeszcze: odcinek przesuwa się w kółko.
                None => fill.w(Len::Part(0.35)).mat(Mat::shift(wide * (1.35 * BOTH.at(cx.round(1500.0, 0.0)) - 0.35), 0.0)).layer(),
            };
            let bar = row([fill]).h(4.0).round(2.0).clip().fill(theme.edge).margin(Edges::css((5.0 - gap).max(0.0), 0.0, 6.0, 0.0));
            let bar = bar.role(Role::Meter, named(id)).value(words);
            all = all.kid(match one.share {
                Some(share) => bar.range(100.0 * share as f32, 0.0, 100.0),
                None => bar,
            });
        }
        Some(all.kid(line))
    }
}

/// Najwęższy napis, który ma tyle samo wierszy, więc żaden nie zostaje dużo krótszy (`text-wrap: balance`).
pub fn balance<M>(cx: &Cx, node: Node<M>, wide: f32) -> Node<M> {
    let high = |wide: f32| measure(&node, Some(wide), cx.words()).h;
    let (full, mut low, mut top) = (high(wide), wide / 2.0, wide);
    while top - low > 1.0 {
        let half = (low + top) / 2.0;
        if high(half) > full { low = half } else { top = half }
    }
    node.w(top.ceil().min(wide)).own(Side::Center)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_look_as_people_write_them() {
        let both = |value| format!("{} {}", number(value, false), number(value, true));
        assert_eq!([12.0, 1.3, 1234.5, 12345.0].map(both), ["12 12", "1,3 1.3", "1234,5 1,234.5", "12\u{a0}345 12,345"]);
    }

    #[test]
    fn an_old_trouble_means_nothing_when_the_program_works() {
        let mut install = Install::default();
        install.set(vec![Program { id: "claude".into(), there: true, can: true, trouble: Some("Nie.".into()), ..Program::default() }], 0.0);
        assert_eq!((install.state("claude"), install.dress("claude", false, false)), (None, None));
        assert_eq!(install.dress("claude", true, false).map(|dress| dress.words), Some("Spróbuj ponownie".into()));
        assert_eq!((install.state("claude"), install.step("codex", false)), (Some(State::Failed), None));
    }
}
