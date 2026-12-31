//! Repozytorium w okienku: kod, pull requesty, zgłoszenia, commity, testy i wydania.

use super::{
    code,
    data::{Check, Ci, Commit, Files, Look, Page, Part, Pull, Read, Release, Run, Said, State, Tag},
    kit::{count, join, seconds, size, tests, Kit},
    markup::{self, From},
    matches, Msg, Place,
};
use crate::news::Kind;
use canvas::{
    color::Color,
    geom::{Edges, Size},
    gfx::Picture,
    node::{column, icon, part, picture, row, stack, text, Id, Node, Pack, Role},
    stage::Cx,
};
use std::{collections::HashMap, rc::Rc};
use words::{pick, say};

const FOLDER: &str = r#"<svg viewBox="0 0 20 20"><path class="in" fill="currentColor" stroke="none" d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.8 2h5.8A1.7 1.7 0 0 1 17 8.2v5.6a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 13.8Z"/><path d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.8 2h5.8A1.7 1.7 0 0 1 17 8.2v5.6a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 13.8Z"/></svg>"#;
const FILE: &str = r#"<svg viewBox="0 0 20 20"><path d="M5.5 3h5.8L15 6.7V16a1 1 0 0 1-1 1H5.5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM11 3v4h4"/></svg>"#;
const ISSUE: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><circle cx="10" cy="10" r="1.2" fill="currentColor"/></svg>"#;
const DONE: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="m7 10.2 2.1 2.1 4-4.3"/></svg>"#;
const CLOSED: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="m7.8 7.8 4.4 4.4m0-4.4-4.4 4.4"/></svg>"#;
const SKIPPED: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.6"/><path d="M7 10h6"/></svg>"#;
const BUSY: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 3.4a6.6 6.6 0 1 0 6.6 6.6"/></svg>"#;
const ASSET: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 3.5v8.5m-3.4-3.2L10 12.2l3.4-3.4M4 15.8h12"/></svg>"#;

/// Tyle trwa „Skopiowane”.
const COPIED: f64 = 1500.0;
/// Obrazek z repozytorium to osobne pytanie do GitHuba, a w długiej rozmowie bywają ich setki.
const PICTURES: usize = 24;
const AT_ONCE: usize = 3;
/// Większych i tak nie widać całych.
const LARGEST: u32 = 2400;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum More {
    #[default]
    Ready,
    Asked,
    Failed,
}

/// Ścieżka i gałąź.
pub type File = (String, Option<String>);

#[derive(Clone)]
pub enum Shot {
    Wanted,
    Asked,
    Here(Picture),
    Missing,
}

#[derive(Default)]
enum Readme {
    #[default]
    None,
    Wanted(Look),
    Asked(u64),
    Here(Rc<Read>),
    Missing,
}

/// Co człowiek zrobił w tym miejscu i co z odpowiedzi już przygotowano do malowania.
#[derive(Default)]
pub struct Inner {
    /// Rozwinięte i zwinięte przez człowieka.
    pub open: HashMap<Id, bool>,
    pub raw: bool,
    pub copied: Option<f64>,
    pub more: More,
    /// Element treści i wysokość w nim, od której ma się zacząć lista.
    pub goal: Option<(Id, f32)>,
    /// Gdzie lista była w poprzedniej klatce.
    pub before: f32,
    /// Przesunięcie w bok i to, od którego zaczęło się ciągnięcie paska.
    pub sides: HashMap<Id, (f32, f32)>,
    pub sheets: HashMap<Id, Rc<code::Sheet>>,
    pub docs: HashMap<Id, Rc<markup::Doc>>,
    pub shots: HashMap<File, Shot>,
    /// Obrazek z samej odpowiedzi.
    image: Option<Option<(Picture, Picture)>>,
    readme: Readme,
}

impl Inner {
    /// Przyszła nowa odpowiedź. Obrazki zostają: nie zmieniły się od tego.
    pub fn forget(&mut self) {
        *self = Inner { shots: std::mem::take(&mut self.shots), before: self.before, ..Inner::default() };
    }

    pub fn wants_readme(&self) -> Option<Look> {
        match &self.readme {
            Readme::Wanted(look) => Some(look.clone()),
            _ => None,
        }
    }
    pub fn readme_asked(&mut self, found: Result<Rc<Read>, u64>) {
        self.readme = match found {
            Ok(read) => Readme::Here(read),
            Err(turn) => Readme::Asked(turn),
        };
    }
    pub fn readme_came(&mut self, turn: u64, read: Option<&Rc<Read>>) {
        if matches!(self.readme, Readme::Asked(asked) if asked == turn) {
            self.readme = read.map_or(Readme::Missing, |read| Readme::Here(read.clone()));
        }
    }

    /// Obrazek z repozytorium. Pierwsze pytanie o niego tylko zapisuje, że jest potrzebny.
    pub fn shot(&mut self, file: File) -> Shot {
        if let Some(shot) = self.shots.get(&file) {
            return shot.clone();
        }
        if self.shots.len() >= PICTURES {
            return Shot::Missing;
        }
        self.shots.insert(file, Shot::Wanted);
        Shot::Wanted
    }
    /// O które teraz zapytać: najwyżej kilka naraz.
    pub fn wants_pictures(&mut self) -> Vec<File> {
        let asked = self.shots.values().filter(|shot| matches!(shot, Shot::Asked)).count();
        let next: Vec<File> = self.shots.iter().filter(|(_, shot)| matches!(shot, Shot::Wanted)).map(|(file, _)| file.clone()).take(AT_ONCE.saturating_sub(asked)).collect();
        for file in &next {
            self.shots.insert(file.clone(), Shot::Asked);
        }
        next
    }
    pub fn picture(&mut self, file: File, reply: Option<serde_json::Value>) {
        let here = reply.as_ref().and_then(|reply| reply["image"].as_str()).and_then(decoded);
        self.shots.insert(file, here.map_or(Shot::Missing, Shot::Here));
    }
}

/// Obrazek z adresu `data:…;base64,…`.
fn decoded(address: &str) -> Option<Picture> {
    let (kind, body) = address.strip_prefix("data:")?.split_once(',')?;
    if !kind.ends_with(";base64") {
        return None;
    }
    let mut bytes = Vec::with_capacity(body.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for b in body.bytes().filter(|b| *b != b'=') {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (held, bits) = (held << 6 | value as u32, bits + 6);
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Picture::decode(&bytes, LARGEST)
}

fn pull_state(state: &str) -> &'static str {
    match state {
        "draft" => pick("Szkic", "Draft"),
        "merged" => pick("Weszło", "Merged"),
        "closed" => pick("Odrzucony", "Closed"),
        _ => pick("Czeka na scalenie", "Waiting to be merged"),
    }
}

/// Tytuł i podpis miejsca, które ma własny.
pub fn caption(place: &Place, kit: &Kit) -> Option<(String, String)> {
    let page = place.read.as_ref().map(|read| &read.page);
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    Some(match (&place.look, page) {
        (Look::Pull { .. }, Some(Page::Pull(pull))) => (pull.title.clone(), join([format!("#{}", pull.number).as_str(), pull_state(&pull.state), &pull.who, &kit.ago(&pull.when)])),
        (Look::Pull { number, .. }, _) => (format!("Pull request #{number}"), String::new()),
        (Look::Issue { .. }, Some(Page::Issue(issue))) => (issue.title.clone(), join([format!("#{}", issue.number).as_str(), &issue.who, &kit.ago(&issue.when)])),
        (Look::Issue { number, .. }, _) => (format!("{} #{number}", pick("Zgłoszenie", "Issue")), String::new()),
        (Look::Commit { .. }, Some(Page::Commit(commit))) => (commit.title.clone(), join([short(&commit.sha).as_str(), &commit.who, &kit.ago(&commit.when), tests(commit.ci)])),
        (Look::Commit { sha, .. }, _) => (format!("Commit {}", short(sha)), String::new()),
        (Look::Run { .. }, Some(Page::Run(run))) => (run.title.clone(), join([run.name.as_str(), &format!("#{}", run.number), &kit.ago(&run.when)])),
        (Look::Run { .. }, _) => (pick("Testy", "Checks").into(), String::new()),
        (Look::Log { title, .. }, _) => (title.clone(), pick("Log testu", "Log of a check").into()),
        _ => return None,
    })
}

pub fn verdict(kit: &Kit, approved: Option<bool>) -> Option<Node<Msg>> {
    approved.map(|yes| if yes { kit.good(pick("zaakceptowany", "approved")) } else { kit.bad(pick("do poprawy", "needs changes")) })
}

/// Znak testu, jego kolor i to, czy jeszcze trwa.
fn check_sign(kit: &Kit, ci: Option<Ci>) -> (&'static str, Option<Color>, bool) {
    let theme = &kit.theme;
    match ci {
        Some(Ci::Good) => (DONE, Some(theme.good), false),
        Some(Ci::Bad) => (CLOSED, Some(theme.danger), false),
        Some(Ci::Busy) => (BUSY, Some(theme.sun), true),
        _ => (SKIPPED, None, false),
    }
}

/// GitHub daje najwyżej sto pozycji naraz.
fn limited(kit: &Kit, many: usize, words: &'static str) -> Option<Node<Msg>> {
    (many >= 100).then(|| kit.quiet(words))
}

/// Rysuje jedno miejsce. Trzyma to, co każdy kawałek treści musi znać.
struct Draw<'a> {
    kit: &'a Kit,
    repo: String,
    inner: &'a mut Inner,
}

/// Treść miejsca.
pub fn view(cx: &mut Cx, kit: &Kit, place: &mut Place, read: &Read, wanted: &[String]) -> Vec<Node<Msg>> {
    let part = place.part();
    let look = place.look.clone();
    let mut draw = Draw { kit, repo: look.repo().to_owned(), inner: &mut place.inner };
    let number = |pull: &Pull| format!("#{} {} {}", pull.number, pull.title, pull.who);
    match &read.page {
        Page::Changes(_) => Vec::new(),
        Page::Files(files) if files.folder => draw.folder(cx, files, wanted),
        Page::Files(files) => draw.file(cx, files),
        Page::Pull(pull) => draw.pull(cx, pull, part),
        Page::Issue(issue) => draw.issue(cx, issue),
        Page::Commit(commit) => draw.commit(cx, commit),
        Page::Run(run) => draw.run(cx, run),
        Page::Log(log) => {
            let note = log.cut.then(|| kit.quiet(pick("To koniec logu. Całość jest na GitHubie.", "This is the end of the log. All of it is on GitHub.")));
            note.into_iter().chain([code::log(cx, kit, draw.inner, &log.text)]).collect()
        }
        Page::Pulls(list) => draw.list(cx, &look, &list.items, number, wanted, Draw::pull_row, read.next().is_some()),
        Page::Issues(list) => draw.list(cx, &look, &list.items, number, wanted, Draw::issue_row, read.next().is_some()),
        Page::Commits(list) => draw.list(cx, &look, &list.items, |commit| format!("{} {} {}", commit.sha, commit.title, commit.who), wanted, Draw::commit_row, read.next().is_some()),
        Page::Runs(list) => draw.list(cx, &look, &list.items, |run| format!("{} {} {} {}", run.title, run.name, run.branch, run.who), wanted, Draw::run_row, read.next().is_some()),
        Page::Releases(list) => draw.list(cx, &look, &list.items, |release| format!("{} {}", release.tag, release.name), wanted, Draw::release, read.next().is_some()),
    }
}

fn nothing(look: &Look) -> &'static str {
    match look {
        Look::Pulls { state: State::Open, .. } => pick("Żaden pull request nie czeka.", "No pull requests are waiting."),
        Look::Pulls { state: State::Merged, .. } => pick("Nic jeszcze nie weszło.", "Nothing has been merged yet."),
        Look::Pulls { .. } => pick("Nic nie odrzucono.", "Nothing was closed."),
        Look::Issues { state: State::Open, .. } => pick("Nie ma otwartych zgłoszeń.", "No open issues."),
        Look::Issues { .. } => pick("Nie ma zamkniętych zgłoszeń.", "No closed issues."),
        Look::Commits { .. } => pick("Nie ma tu żadnych commitów.", "No commits here."),
        Look::Runs { .. } => pick("To repozytorium nie ma testów na GitHubie.", "This repository has no checks on GitHub."),
        _ => pick("Nie ma jeszcze żadnego wydania.", "No releases yet."),
    }
}

impl Draw<'_> {
    #[allow(clippy::too_many_arguments)]
    fn list<T>(&mut self, cx: &mut Cx, look: &Look, items: &[T], words: impl Fn(&T) -> String, wanted: &[String], make: fn(&mut Self, &mut Cx, &T) -> Node<Msg>, next: bool) -> Vec<Node<Msg>> {
        let kit = self.kit;
        if items.is_empty() {
            return vec![kit.quiet(nothing(look))];
        }
        let mut nodes: Vec<_> = match look {
            Look::Commits { path: Some(path), .. } if !path.is_empty() => vec![kit.quiet(say!("Historia pliku {path}", "History of {path}"))],
            _ => Vec::new(),
        };
        nodes.extend(items.iter().filter(|item| matches(&words(item), wanted)).map(|item| make(self, cx, item)));
        if nodes.is_empty() {
            nodes.push(kit.quiet(pick("Nic nie pasuje do szukanych słów.", "Nothing matches your search.")));
        }
        if next {
            let words = match self.inner.more {
                More::Ready => pick("Pokaż więcej", "Show more"),
                More::Asked => pick("Wczytuję…", "Loading…"),
                More::Failed => pick("Nie udało się. Spróbuj jeszcze raz", "It did not work. Try again"),
            };
            let button = kit.push(cx, "more".into(), words, Msg::More).pad(Edges::sides(7.0, 18.0)).round(16.0);
            nodes.push(row([button]).pack(Pack::Center).pad(Edges::all(10.0)));
        }
        nodes
    }

    #[allow(clippy::too_many_arguments)]
    fn line(&self, cx: &mut Cx, id: Id, sign: (&str, Option<Color>, bool), title: &str, about: String, rest: Vec<Node<Msg>>, click: Option<Msg>) -> Node<Msg> {
        let kit = self.kit;
        let sign = kit.sign(cx, id, sign.0, sign.1, sign.2);
        kit.row(cx, id, title, [sign, kit.body(text(title).tip(title), about)].into_iter().chain(rest).collect(), click)
    }

    fn facts(&self, kids: Vec<Node<Msg>>) -> Node<Msg> {
        row(kids).wrap().gap(8.0).pad(Edges::css(6.0, 10.0, 10.0, 10.0))
    }

    /* ---- pull requesty i zgłoszenia ---- */

    fn pull_row(&mut self, cx: &mut Cx, pull: &Pull) -> Node<Msg> {
        let kit = self.kit;
        let theme = &kit.theme;
        let sign = match pull.state.as_str() {
            "draft" => (Kind::Opened.sign(), None, false),
            "merged" => (Kind::Merged.sign(), Some(theme.glow_violet), false),
            "closed" => (CLOSED, Some(theme.danger), false),
            _ => (Kind::Opened.sign(), Some(theme.accent), false),
        };
        let mut rest: Vec<_> = pull.labels.iter().take(2).map(|tag| kit.label(tag)).collect();
        if pull.state == "draft" {
            rest.push(kit.chip(pick("szkic", "draft")));
        }
        rest.extend(verdict(kit, pull.approved));
        rest.extend(pull.ci.map(|ci| self.dot(Some(ci))));
        rest.push(kit.time(&pull.when));
        self.line(cx, Id::from("pull").of(pull.number as usize), sign, &pull.title, talked(pull), rest, Some(Msg::Go(Look::Pull { repo: self.repo.clone(), number: pull.number })))
    }

    fn issue_row(&mut self, cx: &mut Cx, issue: &Pull) -> Node<Msg> {
        let kit = self.kit;
        let sign = if issue.state == "open" { (ISSUE, Some(kit.theme.good), false) } else { (DONE, Some(kit.theme.glow_violet), false) };
        let rest = issue.labels.iter().take(3).map(|tag| kit.label(tag)).chain([kit.time(&issue.when)]).collect();
        self.line(cx, Id::from("issue").of(issue.number as usize), sign, &issue.title, talked(issue), rest, Some(Msg::Go(Look::Issue { repo: self.repo.clone(), number: issue.number })))
    }

    fn dot(&self, ci: Option<Ci>) -> Node<Msg> {
        let known = tests(ci);
        self.kit.dot(ci.or(Some(Ci::Skipped))).tip(if known.is_empty() { pick("Testy pominięte", "Checks skipped") } else { known })
    }

    /// Najszerszy tekst do czytania.
    fn page_wide(&self) -> f32 {
        if self.kit.big { self.kit.wide.min(1040.0) } else { self.kit.wide }
    }

    fn from(&self, path: &str, branch: Option<&str>) -> From {
        From { repo: self.repo.clone(), path: path.to_owned(), branch: branch.map(str::to_owned) }
    }

    fn say(&mut self, cx: &mut Cx, id: Id, said: &Said) -> Node<Msg> {
        let kit = self.kit;
        let theme = &kit.theme;
        let did = match said.verdict.as_deref() {
            Some("approved") => pick("akceptuje zmiany", "approves the changes").to_owned(),
            Some(_) => pick("prosi o poprawki", "asks for changes").to_owned(),
            None if said.kind == "line" => format!("{}{}", said.path.as_deref().unwrap_or(""), said.line.map(|line| say!(", wiersz {line}", ", line {line}")).unwrap_or_default()),
            None => String::new(),
        };
        let edge = match said.verdict.as_deref() {
            Some("approved") => theme.good.fade(0.55),
            Some(_) => theme.danger.fade(0.55),
            None => theme.line,
        };
        let who = if said.who.is_empty() { "?" } else { &said.who };
        let mut head = vec![kit.face(who, &said.face, 24.0, 12.0).shrink(0.0), text(&said.who).font(13.0, 600).shrink(0.0), kit.small(&did).flex().when(!did.is_empty(), |node| node.tip(&did))];
        if said.solved == Some(true) {
            head.push(kit.good(pick("załatwione", "resolved")));
        }
        head.push(kit.time(&said.when));
        let body = (!said.html.trim().is_empty()).then(|| {
            let from = self.from("", None);
            markup::text(cx, kit, self.inner, id, &said.html, &from, self.page_wide() - 28.0).pad(Edges::css(2.0, 14.0, 13.0, 14.0))
        });
        self.sheet(row(head).gap(8.0).pad(Edges::sides(9.0, 12.0)), body).edge(1.0, edge)
    }

    /// Kartka z nagłówkiem: wypowiedź albo wydanie.
    fn sheet(&self, head: Node<Msg>, body: Option<Node<Msg>>) -> Node<Msg> {
        column([head].into_iter().chain(body)).w(self.page_wide()).margin(Edges { b: 10.0, ..Edges::default() }).round(14.0).fill(self.kit.theme.shade).edge(1.0, self.kit.theme.line).shrink(0.0)
    }

    fn conversation(&mut self, cx: &mut Cx, item: &Pull) -> Vec<Node<Msg>> {
        let html = if item.html.trim().is_empty() { pick("<p><em>Bez opisu.</em></p>", "<p><em>No description.</em></p>").to_owned() } else { item.html.clone() };
        let first = Said { kind: "comment".into(), who: item.who.clone(), face: item.face.clone(), when: item.when.clone(), html, ..Said::default() };
        let mut nodes = vec![self.say(cx, "said".into(), &first)];
        if item.older {
            nodes.push(self.kit.quiet(pick("Starsze wypowiedzi są na GitHubie. Tutaj jest ostatnie sto.", "Older comments are on GitHub. Here are the last hundred.")));
        }
        nodes.extend(item.talk.iter().enumerate().map(|(at, said)| self.say(cx, Id::from("said").of(at), said)));
        nodes
    }

    fn tags(&self, tags: &[Tag]) -> Vec<Node<Msg>> {
        tags.iter().map(|tag| self.kit.label(tag)).collect()
    }

    fn pull(&mut self, cx: &mut Cx, pull: &Pull, part: Part) -> Vec<Node<Msg>> {
        let kit = self.kit;
        match part {
            Part::Files => {
                let branch = pull.commits.last().map_or(pull.from.as_str(), |commit| &commit.sha).to_owned();
                return self.files(cx, &pull.files, pull.more, &branch);
            }
            Part::Commits => {
                let note = limited(kit, pull.commits.len(), pick("To ostatnie sto commitów. Całość jest na GitHubie.", "These are the last hundred commits. All of them are on GitHub."));
                return note.into_iter().chain(pull.commits.iter().map(|commit| self.commit_row(cx, commit))).collect();
            }
            Part::Checks => return self.checks(cx, &pull.checks),
            Part::Talk => {}
        }
        let state = pull_state(&pull.state);
        let mut facts = vec![match pull.state.as_str() {
            "merged" => kit.violet(state),
            "closed" => kit.bad(state),
            _ => kit.chip(state),
        }];
        facts.extend(self.tags(&pull.labels));
        if let Some(ci) = pull.ci {
            facts.extend([self.dot(Some(ci)), kit.note(tests(Some(ci)))]);
        }
        facts.extend([kit.note(format!("{} → {}", pull.from, pull.into)), kit.plus(pull.added), kit.minus(pull.removed)]);
        let mut nodes = vec![self.facts(facts)];
        nodes.extend(self.conversation(cx, pull));
        nodes.extend(pull.ended.as_ref().map(|ended| {
            let how = if pull.state == "merged" { pick("Scalone", "Merged") } else { pick("Zamknięte bez scalenia", "Closed without merging") };
            kit.quiet(join([how, pull.ender.as_deref().unwrap_or(""), &kit.moment(ended)]))
        }));
        nodes
    }

    fn issue(&mut self, cx: &mut Cx, issue: &Pull) -> Vec<Node<Msg>> {
        let state = if issue.state == "open" { self.kit.good(pick("Otwarte", "Open")) } else { self.kit.violet(pick("Zamknięte", "Closed")) };
        let facts = self.facts([state].into_iter().chain(self.tags(&issue.labels)).collect());
        [facts].into_iter().chain(self.conversation(cx, issue)).collect()
    }

    /* ---- commity i testy ---- */

    fn commit_row(&mut self, cx: &mut Cx, commit: &Commit) -> Node<Msg> {
        let kit = self.kit;
        let id = Id::from("commit").of(&commit.sha);
        let who = if commit.who.is_empty() { "?" } else { &commit.who };
        let about = join([commit.sha.get(..7).unwrap_or(&commit.sha), &commit.who]);
        let mut kids = vec![kit.face(who, &commit.face, 26.0, 8.0).shrink(0.0), kit.body(text(&commit.title).tip(&commit.title), about)];
        kids.extend(commit.ci.map(|ci| self.dot(Some(ci))));
        kids.push(kit.time(&commit.when));
        kit.row(cx, id, &commit.title, kids, Some(Msg::Go(Look::Commit { repo: self.repo.clone(), sha: commit.sha.clone() })))
    }

    fn files(&mut self, cx: &mut Cx, files: &[super::data::File], more: u64, branch: &str) -> Vec<Node<Msg>> {
        let mut nodes = code::changes(cx, self.kit, self.inner, &self.repo, files, branch);
        if more > 0 {
            let many = count(more, ["plik", "pliki", "plików"], ["more file", "more files"]);
            nodes.push(self.kit.quiet(say!("Jeszcze {many}. Całość jest na GitHubie.", "{many}. All of them are on GitHub.")));
        }
        if nodes.is_empty() {
            nodes.push(self.kit.quiet(pick("Żaden plik się nie zmienił.", "No files changed.")));
        }
        nodes
    }

    fn checks(&mut self, cx: &mut Cx, checks: &[Check]) -> Vec<Node<Msg>> {
        let kit = self.kit;
        if checks.is_empty() {
            return vec![kit.quiet(pick("Ten commit nie ma testów.", "This commit has no checks."))];
        }
        let mut nodes: Vec<_> = checks.iter().enumerate().map(|(at, check)| {
            let result = match check.ci {
                Some(Ci::Good) => pick("przeszedł", "passed"),
                Some(Ci::Bad) => pick("nie przeszedł", "failed"),
                Some(Ci::Busy) => pick("trwa", "running"),
                Some(Ci::Skipped) => pick("pominięty", "skipped"),
                None => "",
            };
            // Innych adresów program nie otwiera.
            let click = match check.job {
                Some(job) => Some(Msg::Go(Look::Log { repo: self.repo.clone(), job, title: check.name.clone(), url: check.url.clone() })),
                None => check.url.starts_with("https://").then(|| Msg::Open(check.url.clone())),
            };
            self.line(cx, Id::from("check").of(at), check_sign(kit, check.ci), &check.name, join([result, &check.about]), vec![kit.note(seconds(check.seconds))], click)
        }).collect();
        nodes.extend(limited(kit, checks.len(), pick("To pierwsze sto testów. Reszta jest na GitHubie.", "These are the first hundred checks. The rest is on GitHub.")));
        nodes
    }

    fn message(&self, words: &str) -> Node<Msg> {
        text(words).typed(code::look(self.kit.big)).lines(0).pad(Edges::css(4.0, 12.0, 10.0, 12.0)).shrink(0.0)
    }

    fn commit(&mut self, cx: &mut Cx, commit: &Commit) -> Vec<Node<Msg>> {
        let kit = self.kit;
        let mut nodes = Vec::new();
        if !commit.text.trim().is_empty() {
            nodes.push(self.message(commit.text.trim()));
        }
        let who = if commit.who.is_empty() { "?" } else { &commit.who };
        let mut facts = vec![kit.face(who, &commit.face, 22.0, 7.0), kit.note(join([commit.who.as_str(), &kit.moment(&commit.when)])), kit.plus(commit.added), kit.minus(commit.removed)];
        for pull in &commit.pulls {
            facts.push(kit.push(cx, Id::from("of-pull").of(pull.number as usize), &format!("#{}", pull.number), Msg::Go(Look::Pull { repo: self.repo.clone(), number: pull.number })).tip(&pull.title));
        }
        nodes.push(self.facts(facts));
        if !commit.checks.is_empty() {
            let id = Id::from("checks");
            let open = self.inner.open.get(&id).copied().unwrap_or(commit.ci == Some(Ci::Bad));
            let name = join([format!("{}: {}", pick("Testy", "Checks"), commit.checks.len()).as_str(), tests(commit.ci)]);
            let mut kids = vec![code::summary(cx, kit, id, &name, open, vec![text(&name).lines(0).flex()])];
            if open {
                kids.extend(self.checks(cx, &commit.checks).into_iter().map(|node| node.margin(Edges::sides(0.0, 6.0))));
            }
            nodes.push(code::fold(kit, kids));
        }
        nodes.push(kit.heading(count(commit.files.len() as u64 + commit.more, ["plik", "pliki", "plików"], ["file", "files"])));
        nodes.extend(self.files(cx, &commit.files, commit.more, &commit.sha));
        nodes
    }

    fn run_row(&mut self, cx: &mut Cx, run: &Run) -> Node<Msg> {
        let kit = self.kit;
        let event = match run.event.as_str() {
            "push" => pick("wysłanie", "push"),
            "pull_request" => "pull request",
            "schedule" => pick("harmonogram", "schedule"),
            "workflow_dispatch" => pick("ręcznie", "by hand"),
            "release" => pick("wydanie", "release"),
            other => other,
        };
        let rest = vec![kit.note(seconds(run.seconds)), kit.time(&run.when)];
        self.line(cx, Id::from("run").of(run.id as usize), check_sign(kit, run.ci), &run.title, join([run.name.as_str(), &run.branch, event, &run.who]), rest, Some(Msg::Go(Look::Run { repo: self.repo.clone(), id: run.id })))
    }

    fn run(&mut self, cx: &mut Cx, run: &Run) -> Vec<Node<Msg>> {
        let kit = self.kit;
        let result = match run.ci {
            Some(Ci::Good) => kit.good(pick("Przeszły", "Passed")),
            Some(Ci::Bad) => kit.bad(pick("Nie przeszły", "Failed")),
            Some(Ci::Busy) => kit.chip(pick("Trwają", "Running")),
            _ => kit.chip(pick("Bez wyniku", "No result")),
        };
        let about = join([run.name.as_str(), &run.branch, &seconds(run.seconds), &run.who]);
        let commit = kit.push(cx, "run-commit".into(), run.sha.get(..7).unwrap_or(&run.sha), Msg::Go(Look::Commit { repo: self.repo.clone(), sha: run.sha.clone() })).tip(pick("Pokaż commit", "Show the commit"));
        let mut nodes = vec![self.facts(vec![result, kit.note(about), commit])];
        for job in &run.jobs {
            let id = Id::from("job").of(job.id as usize);
            let open = self.inner.open.get(&id).copied().unwrap_or(job.ci == Some(Ci::Bad) || run.jobs.len() == 1);
            let (sign, hue, turning) = check_sign(kit, job.ci);
            let mut head = vec![kit.sign(cx, id.of("sign"), sign, hue, turning).size(26.0, 26.0).round(8.0), text(&job.name).font(13.0, 600).flex(), kit.note(seconds(job.seconds))];
            if matches!(job.ci, Some(Ci::Good | Ci::Bad)) {
                head.push(kit.push(cx, id.of("log"), "Log", Msg::Go(Look::Log { repo: self.repo.clone(), job: job.id, title: job.name.clone(), url: job.url.clone() })));
            }
            let mut kids = vec![code::summary(cx, kit, id, &job.name, open, head)];
            if open {
                let last = job.steps.len();
                kids.extend(job.steps.iter().enumerate().map(|(at, step)| {
                    row([self.dot(step.ci), text(&step.name).flex(), kit.note(seconds(step.seconds))]).gap(11.0).pad(Edges::css(5.0, 14.0, if at + 1 == last { 11.0 } else { 5.0 }, 30.0))
                }));
            }
            nodes.push(code::fold(kit, kids));
        }
        if run.jobs.is_empty() {
            nodes.push(kit.quiet(pick("GitHub nie podał szczegółów tego przebiegu.", "GitHub gave no details of this run.")));
        }
        nodes.extend(limited(kit, run.jobs.len(), pick("To pierwsze sto zadań. Reszta jest na GitHubie.", "These are the first hundred jobs. The rest is on GitHub.")));
        nodes
    }

    /* ---- kod i wydania ---- */

    fn crumbs(&self, cx: &mut Cx, files: &Files) -> Node<Msg> {
        let theme = &self.kit.theme;
        let branch = Some(files.branch.as_str()).filter(|branch| !branch.is_empty());
        let push = |name: &str, to: &str| {
            let id = Id::from("crumb").of(to);
            let hovered = cx.hovered(id);
            text(name).pad(Edges::sides(2.0, 6.0)).round(6.0).ink(theme.accent).when(hovered, |node| node.fill(theme.raised)).id(id).click(Msg::Go(Look::files(&self.repo, branch, to))).role(Role::Link, name)
        };
        let mut kids = vec![push(super::short_name(&self.repo), "")];
        let parts: Vec<&str> = files.path.split('/').filter(|part| !part.is_empty()).collect();
        for (at, name) in parts.iter().enumerate() {
            kids.push(text("/"));
            kids.push(if at + 1 < parts.len() { push(name, &parts[..=at].join("/")) } else { text(*name).font(13.0, 600).ink(theme.text).pad(Edges::sides(0.0, 6.0)) });
        }
        row(kids).wrap().gap(3.0).ink(theme.muted).pad(Edges::css(4.0, 6.0, 8.0, 6.0))
    }

    fn folder(&mut self, cx: &mut Cx, files: &Files, wanted: &[String]) -> Vec<Node<Msg>> {
        let kit = self.kit;
        if files.entries.is_empty() {
            return vec![self.crumbs(cx, files), kit.quiet(pick("Pusto tutaj.", "Nothing here."))];
        }
        let mut nodes = Vec::new();
        if !files.path.is_empty() {
            nodes.push(self.crumbs(cx, files));
        }
        for entry in files.entries.iter().filter(|entry| matches(&entry.name, wanted)) {
            let kind = if entry.folder { icon(FOLDER, 18.0).part(part("in").opacity(0.22)).ink(kit.theme.accent) } else { icon(FILE, 18.0).ink(kit.theme.muted) };
            let mut kids = vec![stack([kind]).w(24.0).shrink(0.0), text(&entry.name).flex()];
            kids.extend(entry.size.map(|bytes| kit.note(size(bytes))));
            nodes.push(kit.thin(cx, Id::from("entry").of(&entry.path), &entry.name, kids, Msg::Go(Look::files(&self.repo, Some(&files.branch), &entry.path))));
        }
        let readme = files.entries.iter().find(|entry| !entry.folder && matches!(entry.name.to_lowercase().as_str(), "readme" | "readme.md" | "readme.markdown" | "readme.txt"));
        let Some(readme) = readme.filter(|_| wanted.is_empty()) else { return nodes };
        if matches!(self.inner.readme, Readme::None) {
            self.inner.readme = Readme::Wanted(Look::files(&self.repo, Some(&files.branch), &readme.path));
        }
        let Readme::Here(read) = &self.inner.readme else { return nodes };
        let read = read.clone();
        if let Some(file) = read.files() {
            if let Some(html) = file.html.as_deref().filter(|html| !html.is_empty()) {
                nodes.push(self.readme(cx, html, &file.path, &files.branch));
            } else if let Some(words) = file.text.as_deref().filter(|words| !words.is_empty()) {
                nodes.push(self.message(words).margin(Edges { t: 12.0, ..Edges::default() }));
            }
        }
        nodes
    }

    fn readme(&mut self, cx: &mut Cx, html: &str, path: &str, branch: &str) -> Node<Msg> {
        let from = self.from(path, Some(branch));
        let wide = self.page_wide();
        markup::text(cx, self.kit, self.inner, "readme".into(), html, &from, wide - 40.0).w(wide).pad(Edges::css(14.0, 20.0, 18.0, 20.0)).margin(Edges { t: 12.0, ..Edges::default() }).round(14.0).fill(self.kit.theme.shade).edge(1.0, self.kit.theme.line)
    }

    fn file(&mut self, cx: &mut Cx, file: &Files) -> Vec<Node<Msg>> {
        let kit = self.kit;
        let raw = self.inner.raw;
        let html = file.html.as_deref().filter(|html| !html.is_empty());
        let rows = file.text.as_ref().map(|words| count(words.split('\n').count() as u64, ["wiersz", "wiersze", "wierszy"], ["line", "lines"]));
        let mut facts = vec![kit.note(join([size(file.size.unwrap_or(0)).as_str(), rows.as_deref().unwrap_or("")]))];
        if file.text.is_some() {
            if html.is_some() || file.image.is_some() {
                facts.push(kit.push(cx, "raw".into(), if raw { pick("Pokaż gotowe", "Show rendered") } else { pick("Pokaż źródło", "Show source") }, Msg::Raw));
            }
            let copied = self.inner.copied.map(|at| COPIED - (cx.now - at)).filter(|left| *left > 0.0);
            if let Some(left) = copied {
                cx.later(left);
            }
            facts.push(kit.push(cx, "copy".into(), if copied.is_some() { pick("Skopiowane", "Copied") } else { pick("Kopiuj", "Copy") }, Msg::Copy));
        }
        facts.push(kit.push(cx, "history".into(), pick("Historia", "History"), Msg::Go(Look::Commits { repo: self.repo.clone(), branch: Some(file.branch.clone()), path: Some(file.path.clone()) })));
        let mut nodes = vec![self.crumbs(cx, file), self.facts(facts)];
        if file.cut {
            nodes.push(kit.quiet(pick("Plik jest długi, więc to tylko początek. Całość jest na GitHubie.", "The file is long, so this is only the start. All of it is on GitHub.")));
        }
        nodes.push(match (&file.image, html, &file.text) {
            (Some(image), ..) if !raw => self.image(image, &file.path),
            (_, Some(html), _) if !raw => self.readme(cx, html, &file.path, &file.branch),
            (.., Some(words)) => code::source(cx, kit, self.inner, words, &file.path),
            _ => kit.quiet(pick("Tego pliku nie da się pokazać jako tekst.", "This file cannot be shown as text.")),
        });
        nodes
    }

    /// Obrazek na kratce, po której widać przezroczystość.
    fn image(&mut self, address: &str, path: &str) -> Node<Msg> {
        let kit = self.kit;
        let room = kit.wide;
        let made = self.inner.image.get_or_insert_with(|| decoded(address).map(|here| {
            let fit = (room / here.w as f32).min(1.0);
            let (w, h) = ((here.w as f32 * fit).ceil() as u32, (here.h as f32 * fit).ceil() as u32);
            let grey = if kit.theme.light { [0, 0, 0] } else { [255, 255, 255] };
            let shown = (kit.theme.raised.a * 255.0).round() as u8;
            let grid = (0..h).flat_map(|y| (0..w).flat_map(move |x| [grey[0], grey[1], grey[2], if (x / 9 + y / 9) % 2 == 1 { shown } else { 0 }])).collect();
            (here, Picture::from_rgba(w, h, grid))
        }));
        let Some((here, grid)) = made else { return kit.quiet(path) };
        let fit = (room / here.w as f32).min(1.0);
        let Size { w, h } = Size { w: here.w as f32 * fit, h: here.h as f32 * fit };
        row([stack([picture(grid.clone(), w, h).cover(), picture(here.clone(), w, h).at(0.0, 0.0)]).size(w, h).round(10.0).clip().shrink(0.0).role(Role::Image, path)]).pack(Pack::Center).margin(Edges::sides(6.0, 0.0))
    }

    fn release(&mut self, cx: &mut Cx, item: &Release) -> Node<Msg> {
        let kit = self.kit;
        let id = Id::from("release").of(&item.tag);
        let named = !item.name.is_empty();
        let name = if named { &item.name } else { &item.tag };
        let mut head = vec![
            kit.sign(cx, id, Kind::Release.sign(), Some(kit.theme.sun), false),
            text(name).font(13.0, 600).shrink(0.0),
            kit.small(join([if named && item.name != item.tag { item.tag.as_str() } else { "" }, &item.who])).flex(),
        ];
        head.extend(item.latest.then(|| kit.good(pick("najnowsze", "latest"))));
        head.extend(item.pre.then(|| kit.chip(pick("wstępne", "pre-release"))));
        head.extend(item.draft.then(|| kit.chip(pick("szkic", "draft"))));
        head.push(kit.time(&item.when));
        let body = if item.html.trim().is_empty() {
            kit.quiet(pick("Bez opisu.", "No description.")).pad(Edges::css(0.0, 14.0, 13.0, 14.0))
        } else {
            let from = self.from("", Some(&item.tag));
            markup::text(cx, kit, self.inner, id, &item.html, &from, self.page_wide() - 28.0).pad(Edges::css(2.0, 14.0, 13.0, 14.0))
        };
        let mut sheet = self.sheet(row(head).gap(8.0).pad(Edges::sides(9.0, 12.0)), Some(body));
        for (at, asset) in item.assets.iter().enumerate() {
            let about = join([size(asset.size).as_str(), &count(asset.downloads, ["pobranie", "pobrania", "pobrań"], ["download", "downloads"])]);
            let kids = vec![stack([icon(ASSET, 18.0).ink(kit.theme.muted)]).w(24.0).shrink(0.0), text(&asset.name).flex(), kit.note(about)];
            sheet = sheet.kid(kit.thin(cx, id.of(at), &asset.name, kids, Msg::Open(asset.url.clone())).margin(Edges::css(0.0, 6.0, if at + 1 < item.assets.len() { 6.0 } else { 0.0 }, 6.0)).tip(pick("Pobierz w przeglądarce", "Download in the browser")));
        }
        sheet
    }
}

fn talked(pull: &Pull) -> String {
    let many = if pull.comments > 0 { count(pull.comments, ["komentarz", "komentarze", "komentarzy"], ["comment", "comments"]) } else { String::new() };
    join([format!("#{}", pull.number).as_str(), &pull.who, &many])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_out_of_its_address() {
        let dot = Picture::from_rgba(1, 1, vec![255, 0, 0, 255]).png();
        const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut body = String::new();
        for three in dot.chunks(3) {
            let all = three.iter().fold(0u32, |all, b| all << 8 | *b as u32) << (8 * (3 - three.len()));
            (0..4).for_each(|at| body.push(if at <= three.len() { LETTERS[(all >> (18 - 6 * at) & 63) as usize] as char } else { '=' }));
        }
        let picture = decoded(&format!("data:image/png;base64,{body}")).unwrap();
        assert_eq!((picture.w, picture.h), (1, 1));
        assert!(decoded("data:image/png,abc").is_none() && decoded("https://a.b/c.png").is_none() && decoded("data:image/png;base64,!!").is_none());
    }

    #[test]
    fn only_a_few_pictures_are_asked_for_at_once() {
        let mut inner = Inner::default();
        (0..30).for_each(|at| drop(inner.shot((format!("{at}.png"), None))));
        assert!(matches!(inner.shot(("next.png".into(), None)), Shot::Missing), "w długiej rozmowie bywają ich setki");
        let asked = inner.wants_pictures();
        assert_eq!((asked.len(), inner.wants_pictures().len()), (3, 0));
        inner.picture(asked[0].clone(), None);
        assert_eq!(inner.wants_pictures().len(), 1);
    }
}
