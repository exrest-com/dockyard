//! GitHub na pasku: ostatnia zmiana, a gdy przyjdzie coś nowego, każda nowość przez chwilę na szerszym polu.

use crate::{
    album::{self, Key},
    rail::Rail,
    theme,
    time::{self, Local},
    touch::{grown, isle, pose, REST},
};
use canvas::{
    color::{rgb, white, Color},
    curve::{keys, EASE, OUT},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, icon, picture, row, stack, text, Id, Len, Node, Place, Role, Side},
    stage::Cx,
    text::Align,
};
use serde::Deserialize;
use std::collections::VecDeque;
use words::{pick, plural, say};

pub const GITHUB: &str = r#"<svg viewBox="0 0 16 16"><path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"/></svg>"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Merged,
    #[default]
    Commit,
    Opened,
    Release,
    Broken,
    Fixed,
}

impl Kind {
    pub fn sign(self) -> &'static str {
        match self {
            Kind::Merged => r#"<svg viewBox="0 0 20 20"><circle cx="6" cy="5" r="2"/><circle cx="6" cy="15" r="2"/><circle cx="14" cy="11" r="2"/><path d="M6 7v6M6 7c.4 2.6 2.6 4 6 4"/></svg>"#,
            Kind::Commit => r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="3"/><path d="M2.8 10H7m6 0h4.2"/></svg>"#,
            Kind::Opened => r#"<svg viewBox="0 0 20 20"><circle cx="6" cy="5" r="2"/><circle cx="6" cy="15" r="2"/><circle cx="14" cy="15" r="2"/><path d="M6 7v6m8 0V8a2.4 2.4 0 0 0-2.4-2.4H10m1.7-2-2 2 2 2"/></svg>"#,
            Kind::Release => r#"<svg viewBox="0 0 20 20"><path d="M4 4.8v4.4l7.2 7.2 5.2-5.2L9.2 4H4.8a.8.8 0 0 0-.8.8Z"/><circle cx="7.3" cy="7.3" r=".7"/></svg>"#,
            Kind::Broken => r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="m7.8 7.8 4.4 4.4m0-4.4-4.4 4.4"/></svg>"#,
            Kind::Fixed => r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="m7 10.2 2.1 2.1 4-4.3"/></svg>"#,
        }
    }
    pub fn hue(self) -> Color {
        rgb(match self {
            Kind::Merged => 0x8957e5,
            Kind::Commit => 0x6e7681,
            Kind::Opened => 0x1f7ae0,
            Kind::Release => 0xb7791f,
            Kind::Broken => 0xd1372b,
            Kind::Fixed => 0x2a8f4f,
        })
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Change {
    pub id: String,
    pub kind: Kind,
    pub repo: String,
    pub title: String,
    pub number: Option<u64>,
    pub count: u64,
    pub into: Option<String>,
    pub when: String,
    pub avatar: String,
}

impl Change {
    /// Co się stało, np. „Weszło #41”. Zmiana testów mówi za siebie samym tytułem.
    pub fn what(&self) -> String {
        let tail = self.number.map(|number| format!(" #{number}")).unwrap_or_default();
        match (self.kind, &self.into) {
            (Kind::Merged, Some(into)) => say!("Weszło do {into}{tail}", "Merged into {into}{tail}"),
            (Kind::Merged, None) => say!("Weszło{tail}", "Merged{tail}"),
            (Kind::Opened, _) => say!("Nowy PR{tail}", "New PR{tail}"),
            (Kind::Commit, _) if self.count > 1 => format!("{} {}", self.count, plural(self.count, ["commit", "commity", "commitów"], ["commit", "commits"])),
            (Kind::Commit, _) => "Commit".into(),
            (Kind::Release, _) => pick("Nowa wersja", "New version").into(),
            _ => String::new(),
        }
    }
    /// Całość w jednym wierszu: „Weszło #41: Logowanie przez Google”.
    pub fn sentence(&self) -> String {
        [self.what(), self.title.clone()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(": ")
    }
    fn name(&self) -> &str {
        self.repo.split('/').nth(1).unwrap_or(&self.repo)
    }
}

/// „teraz”, „5 min”, „3 godz.”, „2 dni”, a dawniej niż tydzień temu sama data.
pub fn ago(when: &str, now: Local, offset: i64) -> String {
    let Some(at) = time::read(when) else { return String::new() };
    let minutes = (now.unix - at).div_euclid(60_000);
    let days = (minutes / (24 * 60)) as u64;
    match minutes {
        ..1 => pick("teraz", "now").into(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{} {}", minutes / 60, pick("godz.", "h")),
        _ if days < 7 => format!("{days} {}", plural(days, ["dzień", "dni", "dni"], ["day", "days"])),
        _ => Local::new(at, offset).brief(),
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Trouble {
    pub kind: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub on: bool,
    pub ready: bool,
    pub trouble: Option<Trouble>,
    pub latest: Option<Change>,
    pub unread: usize,
    /// Co właśnie przyszło, od najstarszej.
    pub arrived: Vec<Change>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Open,
}

/// Tyle widać jedną nowość, zanim przyjdzie następna.
const SHOWN: f64 = 5500.0;

#[derive(Default)]
pub struct News {
    data: Data,
    /// Zmiana, którą widać; bez niej sam znak GitHuba.
    latest: Option<Change>,
    queue: VecDeque<Change>,
    /// Do kiedy widać nowość.
    until: Option<f64>,
    /// Treść, która właśnie wyjeżdża do góry.
    old: Option<(String, String)>,
    slides: usize,
    grown: usize,
}

impl News {
    pub fn is_on(&self) -> bool {
        self.data.on
    }

    /// Pole jest na chwilę szersze, żeby zmieściło całe zdanie.
    pub fn is_loud(&self) -> bool {
        self.until.is_some()
    }

    pub fn set(&mut self, data: Data) {
        if data.unread > self.data.unread {
            self.grown += 1;
        }
        self.data = data;
        let arrived = std::mem::take(&mut self.data.arrived);
        if !arrived.is_empty() {
            self.queue.extend(arrived);
            while self.queue.len() > 3 {
                self.queue.pop_front();
            }
        } else if let Some(change) = self.change() {
            if self.until.is_none() && self.queue.is_empty() && self.latest.as_ref().map(|old| &old.id) != Some(&change.id) {
                self.latest = Some(change.clone());
            }
        } else {
            (self.latest, self.until) = (None, None);
            self.queue.clear();
        }
    }

    /// Ostatnia zmiana, chyba że coś trzeba najpierw naprawić samemu.
    fn change(&self) -> Option<&Change> {
        let broken = self.data.trouble.as_ref().is_some_and(|trouble| ["missing", "signedOut"].contains(&trouble.kind.as_str()));
        self.data.latest.as_ref().filter(|_| !broken)
    }

    /// Nowości po kolei. Woła się co klatkę, więc kolejka nie idzie, dopóki paska nie widać. Mówi, czy zmieniła się szerokość.
    pub fn step(&mut self, cx: &mut Cx) -> bool {
        let was = self.is_loud();
        if self.until.is_none_or(|until| cx.now >= until) {
            self.until = None;
            if let Some(change) = self.queue.pop_front() {
                self.old = Some(self.words());
                self.latest = Some(change);
                self.until = Some(cx.now + SHOWN);
                self.slides += 1;
            }
        }
        if let Some(until) = self.until {
            let left = until - cx.now;
            cx.later(left);
        }
        was != self.is_loud()
    }

    fn words(&self) -> (String, String) {
        if let Some(change) = &self.latest {
            return (change.name().to_owned(), change.sentence());
        }
        let text = match &self.data.trouble {
            Some(trouble) => match trouble.kind.as_str() {
                "missing" => pick("Brak programu GitHub CLI", "GitHub CLI is missing").to_owned(),
                "signedOut" => pick("Zaloguj się", "Sign in").to_owned(),
                "offline" => pick("Brak połączenia", "No connection").to_owned(),
                _ => trouble.message.clone(),
            },
            None if self.data.ready => pick("Brak zmian", "No changes").to_owned(),
            None => pick("Sprawdzam zmiany…", "Checking for changes…").to_owned(),
        };
        ("GitHub".into(), text)
    }

    /// Podpowiedź i nazwa dla czytnika.
    fn about(&self) -> Vec<String> {
        let unread = self.data.unread as u64;
        let news = (unread > 0).then(|| format!("{unread} {}", plural(unread, ["nowa zmiana", "nowe zmiany", "nowych zmian"], ["change", "changes"])));
        let words = match self.change() {
            Some(change) => vec![change.repo.clone(), change.sentence()],
            None => {
                let (title, text) = self.words();
                vec![title, text]
            }
        };
        news.into_iter().chain(words).filter(|line| !line.is_empty()).collect()
    }

    pub fn node(&mut self, cx: &mut Cx, rail: &Rail, id: Id, width: f32, small: bool, now: Local, offset: i64) -> Node<Msg> {
        let theme = theme::now();
        let low = rail.low;
        let about = self.about();
        let mut inside = row([self.face(cx, rail, id, small)]).w(Len::Part(1.0)).gap(9.0).pad(if small { Edges::sides(0.0, 4.0) } else { Edges::css(0.0, 11.0, 0.0, 4.0) });
        let mut tail = Vec::new();
        if !small {
            let when = self.latest.as_ref().map(|change| ago(&change.when, now, offset)).unwrap_or_default();
            if self.latest.is_some() {
                cx.later(30_000.0);
            }
            if !when.is_empty() {
                let when = text(when).font(11.5, 400).tabular().line(18.0).ink(theme.muted).shrink(0.0);
                tail.push(if low { when } else { when.own(Side::Start).margin(Edges::css(6.0, 0.0, 0.0, 0.0)) });
            }
        }
        if self.data.unread > 0 {
            let words = if self.data.unread > 99 { "99+".to_owned() } else { self.data.unread.to_string() };
            // Wymiary znaczka: najmniejsza szerokość, odstęp z boków, wielkość liter i wysokość.
            let (least, side, size, line) = match (small, low) {
                (false, false) => (20.0, 6.0, 11.5, 20.0),
                (false, true) => (18.0, 5.0, 11.0, 16.0),
                (true, false) => (16.0, 4.0, 10.0, 16.0),
                (true, true) => (14.0, 3.0, 9.5, 13.0),
            };
            let pop = cx.play(id.of("pop"), self.grown, 450.0).map_or(1.0, |t| keys(t, &[(0.0, 0.5), (0.5, 1.25), (1.0, 1.0)], OUT, 1.0));
            let count = row([text(words).font(size, 600).tabular().line(line).text_align(Align::Center).ink(theme.on_accent).grow(1.0)])
                .min_w(least).pad(Edges::sides(0.0, side)).round(10.0f32.min(line / 2.0)).fill(theme.accent).id(id.of("count")).layer().mat(Mat::scale(pop, pop));
            let corner = if low { 0.0 } else { 1.0 };
            tail.push(if small { count.place(Place { t: Some(corner), r: Some(corner), ..Place::default() }) } else { count });
        }
        if !small {
            let room = width - 2.0 - 15.0 - rail.picture - 9.0 - tail.iter().map(|node| measure(node, None, cx.words()).w + 9.0).sum::<f32>();
            inside = inside.kid(self.lines(cx, rail, id, room));
        }
        inside = inside.kids(tail);
        let node = isle(cx, rail, inside, id, self.is_loud(), 300.0).w(width).click(Msg::Open);
        node.role(Role::Button, format!("GitHub. {}", about.join(". "))).tip(about.join("\n")).when(!rail.strip, Node::clip)
    }

    fn lines(&mut self, cx: &mut Cx, rail: &Rail, id: Id, room: f32) -> Node<Msg> {
        let muted = theme::now().muted;
        let line = |(title, words): (String, String)| {
            let title = text(title).font(13.0, 600).line(18.0);
            let words = text(words).font(11.5, 400).ink(muted);
            if rail.low {
                // Nazwa repozytorium bierze najwyżej połowę miejsca.
                row([title.shrink(0.0).max_w(room / 2.0), words.line(15.0).flex()]).gap(6.0)
            } else {
                column([title.margin(Edges::css(0.0, 0.0, -1.0, 0.0)), words.line(15.0)]).pack(canvas::node::Pack::Center)
            }
            .over()
        };
        let slide = cx.play(id.of("slide"), self.slides, 420.0).map(|t| EASE.at(t));
        if slide.is_none() {
            self.old = None;
        }
        let k = slide.unwrap_or(1.0);
        let mut news = stack([]).own(Side::Stretch).flex().clip();
        if let Some(old) = self.old.clone() {
            news = news.kid(line(old).id(id.of("old")).layer().opacity(1.0 - k).mat(Mat::shift(0.0, -28.0 * k)));
        }
        let new = line(self.words());
        news.kid(if k < 1.0 { new.id(id.of("new")).layer().opacity(k).mat(Mat::shift(0.0, 28.0 * (1.0 - k))) } else { new })
    }

    fn face(&self, cx: &mut Cx, rail: &Rail, id: Id, small: bool) -> Node<Msg> {
        let theme = theme::now();
        let side = rail.picture;
        let hovered = cx.hovered(id);
        let pop = cx.play(id.of("face-pop"), self.slides, 480.0).map_or(1.0, |t| keys(t, &[(0.0, 0.7), (0.55, 1.12), (1.0, 1.0)], OUT, 1.0));
        let whole = Mat::scale(pop, pop).then(&pose(cx, id.of("face"), hovered, false, grown(1.06), REST));
        let mut face = blank().size(side, side).id(id.of("face")).layer().mat(whole);
        let Some(change) = &self.latest else {
            return face.kid(blank().full().round((side * 0.25).min(8.0)).fill(theme.raised).kid(icon(GITHUB, rail.sign).filled().place(Place::default())));
        };
        face = face.kid(portrait(&change.repo, &change.avatar, side));
        if !(small && rail.low) {
            // Znak zmiany w rogu obrazka: scalenie, commit, testy…
            let (size, sign, ring, right) = if rail.low { (12.0, 9.0, 1.5, -5.0) } else { (16.0, 11.0, 2.0, -3.0) };
            let badge = blank().size(size, size).round(size / 2.0).fill(change.kind.hue()).ink(white(1.0)).kid(icon(change.kind.sign(), sign).stroke(2.2).place(Place::default()));
            let ringed = blank().size(size + 2.0 * ring, size + 2.0 * ring).round(size / 2.0 + ring).fill(theme.solid).kid(badge.at(ring, ring));
            face = face.kid(ringed.place(Place { r: Some(right - ring), b: Some(-3.0 - ring), ..Place::default() }));
        }
        face
    }

}

/// Obrazek konta, a dopóki go nie ma, pierwsza litera.
pub fn portrait<M>(login: &str, avatar: &str, side: f32) -> Node<M> {
    let round = (side * 0.25).min(8.0);
    let found = (!avatar.is_empty()).then(|| album::find(&Key::Face(avatar.to_owned()))).and_then(album::Found::picture);
    match found {
        Some(face) => picture(face, side, side).cover().round(round),
        None => {
            let letter = login.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            blank().size(side, side).round(round).fill(theme::now().raised).kid(text(letter).font(13.0, 600).place(Place::default()))
        }
    }
}
