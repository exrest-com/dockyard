//! Nagłówek, zakładki i szukanie, a pod nimi lista główna: zmiany, repozytoria i przypięte.

use super::{
    data::{Change, Page, Part, Pull, Repo, State, Trouble},
    kit::{away, count, join, lit, play, swing, tests, Kit},
    matches, owner_of, pages, short_name, GitHub, Look, Msg, Place, Tab,
};
use crate::{frame, news::Kind, theme};
use canvas::{
    color::Color,
    curve::{keys, over, Move, EASE, PLAIN, SPRING},
    field::Style,
    geom::{Edges, Mat},
    node::{blank, column, icon, part, row, text, Id, Node, Pack, Place as At, Ring, Role, Side},
    stage::Cx,
    text::{Align, Face, Run, Type},
};
use words::{pick, say};

const FADE: Move = over(160.0, PLAIN);

const BACK: &str = r#"<svg viewBox="0 0 20 20"><path class="nudge" d="m12 5-5 5 5 5"/></svg>"#;
const REFRESH: &str = r#"<svg viewBox="0 0 20 20"><path d="M16 10a6 6 0 1 1-1.8-4.3M16 3v3.4h-3.4"/></svg>"#;
const ENLARGE: &str = r#"<svg viewBox="0 0 20 20"><path class="up" d="M11.5 4H16v4.5M16 4l-5.2 5.2"/><path class="down" d="M8.5 16H4v-4.5M4 16l5.2-5.2"/></svg>"#;
const VISIT: &str = r#"<svg viewBox="0 0 20 20"><path d="M8 5H5v10h10v-3"/><path class="off" d="M11 4h5v5m0-5-7 7"/></svg>"#;
const LOCK: &str = r#"<svg viewBox="0 0 20 20"><rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/></svg>"#;
const PIN: &str = r#"<svg viewBox="0 0 20 20"><path class="in" fill="currentColor" stroke="none" d="M7.4 3.5h5.2M8.2 3.5v4.3l-2.4 3.5h8.4l-2.4-3.5V3.5M10 11.3v5.2"/><path d="M7.4 3.5h5.2M8.2 3.5v4.3l-2.4 3.5h8.4l-2.4-3.5V3.5M10 11.3v5.2"/></svg>"#;

/// Zakładka repozytorium.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Changes,
    Files,
    Pulls,
    Issues,
    Commits,
    Runs,
    Releases,
}

impl Section {
    const ALL: [Section; 7] = [Section::Changes, Section::Files, Section::Pulls, Section::Issues, Section::Commits, Section::Runs, Section::Releases];

    fn name(self) -> &'static str {
        match self {
            Section::Changes => pick("Zmiany", "Changes"),
            Section::Files => pick("Kod", "Code"),
            Section::Pulls => pick("Pull requesty", "Pull requests"),
            Section::Issues => pick("Zgłoszenia", "Issues"),
            Section::Commits => pick("Commity", "Commits"),
            Section::Runs => pick("Testy", "Checks"),
            Section::Releases => pick("Wydania", "Releases"),
        }
    }
    /// Zakładka, w której leży to, na co patrzymy.
    fn of(look: &Look) -> Self {
        match look {
            Look::Changes { .. } => Section::Changes,
            Look::Files { .. } => Section::Files,
            Look::Pulls { .. } | Look::Pull { .. } => Section::Pulls,
            Look::Issues { .. } | Look::Issue { .. } => Section::Issues,
            Look::Commits { .. } | Look::Commit { .. } => Section::Commits,
            Look::Runs { .. } | Look::Run { .. } | Look::Log { .. } => Section::Runs,
            Look::Releases { .. } => Section::Releases,
        }
    }
    /// Od czego zaczyna się zakładka.
    pub fn start(self, repo: &str) -> Look {
        let repo = repo.to_owned();
        match self {
            Section::Changes => Look::Changes { repo },
            Section::Files => Look::files(&repo, None, ""),
            Section::Pulls => Look::Pulls { repo, state: State::Open },
            Section::Issues => Look::Issues { repo, state: State::Open },
            Section::Commits => Look::Commits { repo, branch: None, path: None },
            Section::Runs => Look::Runs { repo },
            Section::Releases => Look::Releases { repo },
        }
    }
}

/// Gdzie w okienku jest ta zmiana.
fn place_of(change: &Change) -> Look {
    let change = &change.base;
    let repo = change.repo.clone();
    match (change.kind, change.number) {
        (Kind::Merged | Kind::Opened, number) => Look::Pull { repo, number: number.unwrap_or_default() },
        (Kind::Release, _) => Section::Releases.start(&repo),
        (Kind::Commit, _) if change.count > 1 => Section::Commits.start(&repo),
        _ => Look::Commit { repo, sha: change.id.split(':').nth(1).unwrap_or_default().to_owned() },
    }
}

pub fn hue(kind: Kind, kit: &Kit) -> Option<Color> {
    let theme = &kit.theme;
    match kind {
        Kind::Merged => Some(theme.glow_violet),
        Kind::Opened => Some(theme.accent),
        Kind::Release => Some(theme.sun),
        Kind::Broken => Some(theme.danger),
        Kind::Fixed => Some(theme.good),
        Kind::Commit => None,
    }
}

/// Ucieka w stronę strzałki i wraca z drugiej strony.
fn off(t: Option<f32>) -> canvas::node::Part {
    let Some(t) = t else { return part("off") };
    let drawn = keys(t, &[(0.4, 0.0), (0.41, 0.0)], EASE, 1.0);
    let (x, y) = if t <= 0.4 { let k = EASE.at(t / 0.4); (6.0 * k, -6.0 * k) } else { let k = 1.0 - EASE.at((t - 0.41).max(0.0) / 0.59); (-5.0 * k, 5.0 * k) };
    away("off", x, y).opacity(drawn)
}

impl GitHub {
    /// Czy obok jest co przeszukiwać.
    pub(super) fn searches(&self) -> bool {
        match self.trail.last() {
            None => true,
            Some(place) => match &place.look {
                Look::Files { .. } => place.read.as_ref().and_then(|read| read.files()).is_none_or(|files| files.folder),
                Look::Changes { .. } | Look::Pulls { .. } | Look::Issues { .. } | Look::Commits { .. } | Look::Runs { .. } | Look::Releases { .. } => true,
                _ => false,
            },
        }
    }

    fn repo(&self, name: &str) -> Option<&Repo> {
        self.data.now.as_ref()?.repos.iter().find(|repo| repo.name == name)
    }

    /// Tytuł i podpis tego, na co patrzymy.
    fn caption(&self, kit: &Kit) -> (String, String) {
        let Some(now) = &self.data.now else { return ("GitHub".into(), String::new()) };
        let Some(place) = self.trail.last() else {
            let account = self.accounts().find(|account| account.login == self.owner);
            let mine = self.repos_of(&self.owner).map(|repos| count(repos.len() as u64, ["repozytorium", "repozytoria", "repozytoriów"], ["repository", "repositories"]));
            let who = account.map_or_else(|| say!("Konto {}", "Account {}", now.me.login), |account| account.login.clone());
            return (account.map_or(pick("Wszystko", "Everything"), |account| &account.name).to_owned(), join([who.as_str(), mine.as_deref().unwrap_or("")]));
        };
        let name = place.look.repo();
        if let Some((title, about)) = pages::caption(place, kit) {
            return (title, join([name, about.as_str()]));
        }
        let branch = match place.read.as_ref().map(|read| &read.page) {
            Some(Page::Changes(recent)) => recent.branch.as_deref(),
            Some(Page::Files(files)) => Some(files.branch.as_str()),
            _ => None,
        };
        let repo = self.repo(name);
        (short_name(name).to_owned(), join([owner_of(name), branch.unwrap_or(""), tests(repo.and_then(|repo| repo.ci)), repo.map_or("", |repo| &repo.about)]))
    }

    /// To samo miejsce na stronie GitHuba.
    pub(super) fn address(&self) -> String {
        let Some(place) = self.trail.last() else {
            let login = if self.owner.is_empty() { self.data.now.as_ref().map_or("", |now| &now.me.login) } else { &self.owner };
            return format!("https://github.com/{login}");
        };
        if let Some(url) = place.read.as_ref().and_then(|read| read.url()) {
            return url.to_owned();
        }
        let page = match &place.look {
            Look::Files { url: Some(url), .. } | Look::Log { url, .. } if !url.is_empty() => return url.clone(),
            Look::Pulls { .. } => "/pulls",
            Look::Issues { .. } => "/issues",
            Look::Commits { .. } => "/commits",
            Look::Runs { .. } => "/actions",
            Look::Releases { .. } => "/releases",
            _ => "",
        };
        let name = place.look.repo();
        format!("{}{page}", self.repo(name).map_or_else(|| format!("https://github.com/{name}"), |repo| repo.url.clone()))
    }

    pub(super) fn header(&mut self, cx: &mut Cx, kit: &Kit) -> Node<Msg> {
        let theme = kit.theme.clone();
        let (title, about) = self.caption(kit);
        let name = if self.trail.is_empty() { "GitHub".to_owned() } else { format!("{title} – GitHub") };
        if self.big && self.title != name {
            self.title = name.clone();
            self.act(super::Act::Title(name));
        }
        let mac = theme::look().mac_windows();
        let mut kids = Vec::new();
        if !self.trail.is_empty() && self.data.now.is_some() {
            let t = play(cx, "back".into(), 600.0);
            kids.push(kit.round(cx, "back".into(), pick("Wróć", "Back"), icon(BACK, 18.0).part(away("nudge", swing(t, -3.0), 0.0)), Msg::Back).margin(Edges { l: -8.0, ..Edges::default() }));
        }
        let size = if self.big { 22.0 } else { 19.0 };
        kids.push(column([
            text(title.clone()).font(size, 600).face(Face::Display).line(size * 1.3).tip(title.clone()).role(Role::Heading, title).when(self.big, Node::grip),
            text(about.clone()).ink(theme.muted).min_h(18.0).when(!about.is_empty(), |node| node.tip(about)).when(self.big, Node::grip),
        ]).flex());
        if self.data.now.is_some() {
            let id = Id::from("refresh");
            let turned = match self.busy {
                Some(at) if !cx.still => { cx.soon(); ((cx.now - at) / 900.0).fract() as f32 }
                _ => play(cx, id, 800.0).map_or(0.0, |t| EASE.at(t)),
            };
            kids.push(kit.round(cx, id, pick("Odśwież", "Refresh"), icon(REFRESH, 18.0).mat(Mat::turn(360.0 * turned)), Msg::Refresh));
            if !self.big {
                let far = swing(play(cx, "enlarge".into(), 600.0), 2.2);
                kids.push(kit.round(cx, "enlarge".into(), pick("Otwórz w dużym oknie", "Open in a large window"), icon(ENLARGE, 18.0).part(away("up", far, -far)).part(away("down", -far, far)), Msg::Enlarge));
            }
            let t = play(cx, "visit".into(), 600.0);
            kids.push(kit.round(cx, "visit".into(), pick("Otwórz na GitHubie", "Open on GitHub"), icon(VISIT, 18.0).part(off(t)), Msg::Visit));
        }
        if self.big {
            if !mac {
                let buttons = frame::buttons(cx, "frame", false, (34.0, 17.0), Msg::Frame);
                kids.push(row([blank().size(1.0, 34.0).fill(theme.line).shrink(0.0), buttons.shrink(0.0)]).gap(9.0).margin(Edges { l: 4.0, ..Edges::default() }).shrink(0.0));
            }
            // Bez listy po lewej kółka stoją przed tytułem.
            let left = if mac && self.data.now.is_none() { 92.0 } else { 28.0 };
            return row(kids).id("head").gap(6.0).pad(Edges::css(20.0, 14.0, 0.0, left)).grip();
        }
        row(kids).id("head").gap(6.0).pad(Edges::css(16.0, 14.0, 0.0, 20.0))
    }

    /// Zakładki repozytorium, wybór nad listą, gałąź i szukanie.
    pub(super) fn tools(&mut self, cx: &mut Cx, kit: &Kit) -> Node<Msg> {
        let theme = &kit.theme;
        let mut line = Vec::new();
        let mut whole = Vec::new();
        match self.trail.last() {
            None => {
                let names = [(Tab::Changes, pick("Zmiany", "Changes")), (Tab::Repos, pick("Repozytoria", "Repositories")), (Tab::Pinned, pick("Przypięte", "Pinned"))];
                let added = self.is_added(&self.owner);
                line.push(pill(cx, kit, "tabs", names.into_iter().filter(|(tab, _)| *tab != Tab::Changes || !added).map(|(tab, name)| (name.to_owned(), tab == self.tab, Msg::Tab(tab)))));
            }
            Some(place) => {
                let now = Section::of(&place.look);
                let kids: Vec<_> = Section::ALL.into_iter().map(|section| {
                    let (id, on) = (Id::from("section").of(section as usize), section == now);
                    let shown = on || lit(cx, id);
                    let near = on || cx.ringed(id);
                    let grown = cx.on(id.of("line"), near, over(250.0, EASE));
                    let ink = cx.tint(id.of("ink"), if shown { theme.text } else { theme.muted }, FADE);
                    let under = blank().h(2.0).round(1.0).fill(theme.accent).mat(Mat::scale(grown, 1.0)).place(At { l: Some(0.0), r: Some(0.0), b: Some(-1.0), t: None });
                    row([text(section.name()).font(13.0, if on { 600 } else { 400 }).shrink(0.0)]).h(32.0).ink(ink).when(grown > 0.0, |node| node.kid(under)).id(id).ring(Ring::Off).click(Msg::Swap(section.start(place.look.repo()))).role(Role::Tab(on), section.name())
                }).collect();
                let border = blank().h(1.0).fill(theme.line).place(At { l: Some(0.0), r: Some(0.0), t: Some(32.0), b: None });
                whole.push(column([border, row(kids).gap(20.0)]).h(33.0).margin(Edges { b: 2.0, ..Edges::default() }));
                line.extend(choices(place).map(|names| pill(cx, kit, "choice", names)));
                line.extend(self.branch_button(cx, kit));
            }
        }
        if self.searches() {
            let hint = match (self.trail.is_empty(), self.tab) {
                (true, Tab::Changes) => pick("Szukaj w zmianach", "Search changes"),
                (true, _) => pick("Szukaj repozytorium", "Search repositories"),
                _ => pick("Szukaj na liście", "Search the list"),
            };
            let style = Style { hint: hint.into(), look: Type::default(), faint: theme.muted, ..Style::default() };
            let field = self.search.node(cx, &style, Msg::Search).role(Role::Input, pick("Szukaj", "Search")).h(34.0).pad(Edges::sides(0.0, 14.0)).round(12.0).fill(theme.raised).ring(Ring::Off).flex();
            line.push(if self.big { field.max_w(420.0) } else { field });
        }
        if !line.is_empty() {
            whole.push(row(line).gap(12.0).min_h(34.0));
        }
        column(whole).gap(10.0).pad(if self.big { Edges::css(14.0, 28.0, 12.0, 28.0) } else { Edges::css(12.0, 20.0, 10.0, 20.0) })
    }

    /// Kłopot nad danymi, które już są.
    pub(super) fn trouble_bar(&mut self, cx: &mut Cx, kit: &Kit) -> Option<Node<Msg>> {
        let trouble = self.data.trouble.as_ref().filter(|_| self.data.now.is_some())?;
        let theme = &kit.theme;
        let (words, button, fix) = Self::about(trouble);
        let _ = cx;
        let fix = text(button).font(13.0, 600).pad(Edges::sides(4.0, 12.0)).round(9.0).fill(theme.danger_soft).shrink(0.0).id("trouble-fix").click(fix).role(Role::Button, button);
        Some(row([text(words.replacen('\n', " ", 1)).lines(0).shrink(1.0), fix]).pack(Pack::Between).gap(12.0).pad(Edges::sides(8.0, 12.0)).round(10.0).ink(theme.danger).fill(theme.danger_soft)
            .margin(if self.big { Edges::css(0.0, 28.0, 10.0, 28.0) } else { Edges::css(0.0, 20.0, 8.0, 20.0) }))
    }

    /// Napis na środku zamiast listy, czasem z przyciskiem.
    fn empty(&self, cx: &Cx, kit: &Kit, words: String, fix: Option<(&'static str, Msg)>) -> Node<Msg> {
        let theme = &kit.theme;
        let _ = cx;
        column([text(words).lines(0).text_align(Align::Center).margin(Edges::all(8.0))].into_iter().chain(fix.map(|(name, message)| {
            text(name).font(13.0, 400).pad(Edges::sides(9.0, 18.0)).round(18.0).ink(theme.on_primary).fill(theme.primary).id("fix").click(message).role(Role::Button, name)
        }))).align(Side::Center).pack(Pack::Center).gap(4.0).pad(Edges::css(0.0, 40.0, 60.0, 40.0)).flex()
    }

    /// Lista, a gdy nie ma czego pokazać, napis zamiast niej.
    #[allow(clippy::result_large_err)] // to nie błąd, tylko drugi wygląd listy
    pub(super) fn content(&mut self, cx: &mut Cx, kit: &mut Kit) -> Result<Vec<Node<Msg>>, Node<Msg>> {
        let waits = |cx: &mut Cx, many: usize| (0..many).map(|_| kit.wait(cx, 50.0)).collect::<Vec<_>>();
        if self.data.now.is_none() {
            return match &self.data.trouble {
                Some(trouble) => {
                    let (words, button, fix) = Self::about(trouble);
                    Err(self.empty(cx, kit, words, Some((button, fix))))
                }
                None => Ok(waits(cx, 8)),
            };
        }
        let wanted = self.wanted();
        let nodes = if !self.trail.is_empty() {
            self.inside(cx, kit, &wanted)
        } else if self.tab == Tab::Changes {
            let now = self.data.now.as_ref().expect("sprawdzone wyżej");
            let mine: Vec<Change> = now.changes.iter().filter(|change| (self.owner.is_empty() || owner_of(&change.base.repo) == self.owner) && matches(&format!("{} {} {}", change.base.repo, change.base.sentence(), change.who), &wanted)).cloned().collect();
            self.changes(cx, kit, &mine, true)
        } else {
            let pinned = self.tab == Tab::Pinned;
            let (mine, trouble): (Option<Vec<Repo>>, Option<&Trouble>) = if pinned {
                (self.owners.pins.data.is_some().then(|| self.owners.pinned(&self.owner).into_iter().map(|pinned| pinned.repo).collect()), self.owners.pins.trouble.as_ref())
            } else {
                (self.repos_of(&self.owner), self.owners.known(&self.owner).filter(|_| self.is_added(&self.owner)).and_then(|visit| visit.trouble.as_ref()))
            };
            match (mine, trouble) {
                (None, Some(trouble)) => return Err(self.empty(cx, kit, Self::about(trouble).0, Some((pick("Spróbuj ponownie", "Try again"), Msg::Fix)))),
                (None, None) => waits(cx, 6),
                (Some(mine), _) => mine.iter().filter(|repo| matches(&format!("{} {}", repo.name, repo.about), &wanted)).map(|repo| self.repo_row(cx, kit, repo)).collect(),
            }
        };
        if !nodes.is_empty() {
            return Ok(nodes);
        }
        let words = if !wanted.is_empty() {
            pick("Nic nie pasuje do szukanych słów.", "Nothing matches your search.")
        } else {
            match self.tab {
                Tab::Changes => pick("Nic tu ostatnio nie weszło.", "Nothing new here lately."),
                Tab::Repos => pick("Nie ma tu żadnych repozytoriów.", "No repositories here."),
                Tab::Pinned => pick("Nic tu jeszcze nie jest przypięte.\nPinezkę ma każde repozytorium na liście „Repozytoria”.", "Nothing is pinned here yet.\nEvery repository on the “Repositories” list has a pin."),
            }
        };
        Err(self.empty(cx, kit, words.into(), None))
    }

    fn inside(&mut self, cx: &mut Cx, kit: &mut Kit, wanted: &[String]) -> Vec<Node<Msg>> {
        let mut place = self.trail.pop().expect("jest na co patrzeć");
        let mut nodes = Vec::new();
        if let Some(trouble) = &place.trouble {
            nodes.push(text(Self::about(trouble).0).lines(0).pad(Edges::sides(8.0, 12.0)).margin(Edges::css(0.0, 8.0, 8.0, 8.0)).round(10.0).ink(kit.theme.danger).fill(kit.theme.danger_soft));
        }
        if let Look::Changes { repo } = &place.look {
            nodes.extend(self.recent(cx, kit, repo, place.read.as_ref().map(|read| &read.page), wanted));
        } else if let Some(read) = place.read.clone() {
            nodes.extend(pages::view(cx, kit, &mut place, &read, wanted));
        }
        if place.read.is_none() && place.trouble.is_none() {
            let many = if nodes.is_empty() { 6 } else { 1 };
            nodes.extend((0..many).map(|_| kit.wait(cx, 50.0)));
        }
        self.trail.push(place);
        nodes
    }

    /// Ostatnie zmiany w repozytorium i to, co czeka na scalenie.
    fn recent(&self, cx: &mut Cx, kit: &Kit, repo: &str, page: Option<&Page>, wanted: &[String]) -> Vec<Node<Msg>> {
        let recent = match page {
            Some(Page::Changes(recent)) => Some(recent),
            _ => None,
        };
        let mut nodes = Vec::new();
        let pulls: Vec<&Pull> = recent.iter().flat_map(|recent| &recent.pulls).filter(|pull| matches(&format!("#{} {} {}", pull.number, pull.title, pull.who), wanted)).collect();
        if !pulls.is_empty() {
            let many = if recent.is_some_and(|recent| recent.pulls.len() == 25) { pick("25 najnowszych", "the newest 25").to_owned() } else { pulls.len().to_string() };
            nodes.push(kit.heading(format!("{}: {many}", pick("Czeka na scalenie", "Waiting to be merged"))));
            nodes.extend(pulls.into_iter().map(|pull| self.open_pull(cx, kit, repo, pull)));
        }
        let known: Vec<Change> = match recent {
            Some(recent) => recent.changes.clone(),
            None => self.data.now.iter().flat_map(|now| &now.changes).filter(|change| change.base.repo == repo && change.base.kind != Kind::Opened).cloned().collect(),
        };
        let known: Vec<Change> = known.into_iter().filter(|change| matches(&format!("{} {}", change.base.sentence(), change.who), wanted)).collect();
        nodes.extend(self.changes(cx, kit, &known, false));
        nodes
    }

    fn open_pull(&self, cx: &mut Cx, kit: &Kit, repo: &str, pull: &Pull) -> Node<Msg> {
        let id = Id::from("open").of(pull.number as usize);
        let about = join([format!("#{}", pull.number).as_str(), &pull.who, &kit.ago(&pull.when)]);
        let mut kids = vec![kit.sign(cx, id, Kind::Opened.sign(), Some(kit.theme.accent), false), kit.body(text(&pull.title), about)];
        if pull.draft {
            kids.push(kit.chip(pick("szkic", "draft")));
        }
        kids.extend(pages::verdict(kit, pull.approved));
        kids.extend(pull.ci.map(|ci| kit.dot(Some(ci)).tip(tests(Some(ci)))));
        kit.row(cx, id, &pull.title, kids, Some(Msg::Go(Look::Pull { repo: repo.into(), number: pull.number }))).tip(&pull.title)
    }

    fn changes(&self, cx: &mut Cx, kit: &Kit, changes: &[Change], named: bool) -> Vec<Node<Msg>> {
        let mut nodes = Vec::new();
        let mut last = String::new();
        for (at, change) in changes.iter().enumerate() {
            let day = kit.day(&change.base.when);
            if day != last {
                nodes.push(kit.heading(day.clone()));
                last = day;
            }
            let base = &change.base;
            // Ta sama zmiana bywa na liście tylko raz, ale nazwę daje GitHub, więc miejsce też się liczy.
            let id = Id::from("change").of(&base.id).of(at);
            let name = if named { self.named(&base.repo) } else { String::new() };
            let body = kit.body(text(&base.title), join([name.as_str(), &base.what(), &change.who]));
            let time = kit.note(kit.clock(&base.when)).tip(kit.moment(&base.when));
        let sign = kit.sign(cx, id, base.kind.sign(), hue(base.kind, kit), false);
            let line = kit.row(cx, id, &base.sentence(), vec![sign, body, time], Some(Msg::Go(place_of(change)))).tip(base.sentence());
            nodes.push(if self.marks.contains(&base.id) { line.kid(middle(blank().size(6.0, 6.0).round(3.0).fill(kit.theme.accent), Some(1.0), None)) } else { line });
        }
        nodes
    }

    fn repo_row(&self, cx: &mut Cx, kit: &Kit, repo: &Repo) -> Node<Msg> {
        let theme = &kit.theme;
        let id = Id::from("repo").of(&repo.name);
        let changes: Vec<&Change> = self.data.now.iter().flat_map(|now| &now.changes).filter(|change| change.base.repo == repo.name).collect();
        let fresh = changes.iter().filter(|change| self.marks.contains(&change.base.id)).count();
        let name = self.named(&repo.name);
        let mut title = text(&name).font(13.0, 600);
        if self.owner.is_empty() {
            let len = owner_of(&repo.name).encode_utf16().count() as u32 + 1;
            title = title.runs(vec![Run { from: 0, len, weight: Some(400), color: Some(theme.muted), ..Run::default() }]);
        }
        let title = if repo.private { row([title.when(kit.big, |title| title.lines(0)), icon(LOCK, 13.0).ink(theme.muted).shrink(0.0).role(Role::Image, pick("Prywatne", "Private"))]).gap(6.0) } else { title };
        let about = if repo.archived {
            pick("Zarchiwizowane", "Archived").to_owned()
        } else if let Some(change) = changes.first() {
            change.base.sentence()
        } else if repo.about.is_empty() {
            pick("Dawno bez zmian", "No changes for a long time").to_owned()
        } else {
            repo.about.clone()
        };
        let known = tests(repo.ci);
        let mut kids = vec![kit.dot(repo.ci).tip(if known.is_empty() { pick("Bez testów", "No checks") } else { known }), kit.body(title, about)];
        if fresh > 0 {
            kids.push(kit.badge(fresh, false));
        }
        if repo.open > 0 {
            let many = count(repo.open, ["prośba", "prośby", "próśb"], ["pull request", "pull requests"]);
            kids.push(kit.chip(&format!("{} PR", repo.open)).tip(say!("Czeka {many} o scalenie", "{many} waiting")));
        }
        kids.push(kit.note(kit.ago(&repo.pushed)).tip(format!("{} {}", pick("Ostatnio wysłane", "Last pushed"), kit.moment(&repo.pushed))));
        let tip = if repo.about.is_empty() { repo.name.clone() } else { format!("{}\n{}", repo.name, repo.about) };
        let line = kit.row(cx, id, &repo.name, kids, Some(Msg::Go(Section::Changes.start(&repo.name)))).pad(Edges::css(7.0, 44.0, 7.0, 10.0)).tip(tip);
        let whole = id.of("line");
        let pin = self.pin_button(cx, kit, repo, whole);
        column([line, middle(pin, None, Some(8.0))]).id(whole)
    }

    fn pin_button(&self, cx: &mut Cx, kit: &Kit, repo: &Repo, line: Id) -> Node<Msg> {
        let theme = &kit.theme;
        let id = Id::from("pin").of(&repo.name);
        let on = self.owners.pinned(&self.owner).iter().any(|pinned| pinned.repo.name == repo.name);
        let can = on || self.owners.can_pin(&repo.name, &self.owner);
        let (over_it, near) = (lit(cx, id), cx.hovered(line) || cx.focused(id) || cx.focused(Id::from("repo").of(&repo.name)));
        // Całkiem niewidoczna nie dostałaby klawiatury.
        let shown = cx.on(id.of("shown"), on || near, over(140.0, PLAIN));
        let turned = -14.0 * cx.on(id.of("turn"), over_it, SPRING);
        let name = if on { pick("Odepnij", "Unpin") } else { pick("Przypnij", "Pin") };
        let ink = if on { theme.accent } else if over_it { theme.text } else { theme.muted };
        let drawn = icon(PIN, 16.0).part(part("in").opacity(if on { 0.26 } else { 0.0 })).mat(Mat::turn(turned)).pivot(0.5, 0.9);
        canvas::node::stack([drawn]).size(28.0, 28.0).round(14.0).ink(ink).when(over_it, |node| node.fill(theme.edge)).opacity(shown.max(0.001)).id(id).ring(Ring::Off).tip(name).role(Role::Switch(on), format!("{name}: {}", repo.name)).when(can, |node| node.click(Msg::Pin(repo.name.clone(), !on))).solid()
    }
}

/// Na wysokości środka rodzica, tyle od jego brzegu.
fn middle(node: Node<Msg>, left: Option<f32>, right: Option<f32>) -> Node<Msg> {
    column([blank().flex(), node, blank().flex()]).place(At { l: left, r: right, t: Some(0.0), b: Some(0.0) })
}

fn pill(cx: &mut Cx, kit: &Kit, name: &str, items: impl IntoIterator<Item = (String, bool, Msg)>) -> Node<Msg> {
    let theme = &kit.theme;
    let kids: Vec<_> = items.into_iter().enumerate().map(|(at, (words, on, message))| {
        let id = Id::from(name).of(at);
        let shown = on || lit(cx, id);
        let ink = cx.tint(id.of("ink"), if shown { theme.text } else { theme.muted }, FADE);
        let fill = cx.on(id.of("on"), on, FADE);
        row([text(&words).shrink(0.0)]).h(28.0).pad(Edges::sides(0.0, 14.0)).round(9.0).ink(ink).fill(theme.raised.fade(fill)).id(id).ring(Ring::Off).click(message).role(Role::Tab(on), words).shrink(0.0)
    }).collect();
    row(kids).pad(Edges::all(3.0)).round(12.0).fill(theme.shade).shrink(0.0)
}

/// Wybór nad listą.
fn choices(place: &Place) -> Option<Vec<(String, bool, Msg)>> {
    let part = place.part();
    let states = |list: &[(State, &str)], now: State, make: &dyn Fn(State) -> Look| list.iter().map(|(state, name)| ((*name).to_owned(), *state == now, Msg::Swap(make(*state)))).collect();
    match &place.look {
        Look::Pull { .. } => {
            let Page::Pull(pull) = &place.read.as_ref()?.page else { return None };
            let talk = if pull.talk.is_empty() { String::new() } else { format!(" {}", pull.talk.len()) };
            Some(vec![
                (format!("{}{talk}", pick("Rozmowa", "Conversation")), part == Part::Talk, Msg::Part(Part::Talk)),
                (format!("{} {}", pick("Pliki", "Files"), pull.files.len() as u64 + pull.more), part == Part::Files, Msg::Part(Part::Files)),
                (format!("{} {}", pick("Commity", "Commits"), pull.commits.len()), part == Part::Commits, Msg::Part(Part::Commits)),
                (format!("{} {}", pick("Testy", "Checks"), pull.checks.len()), part == Part::Checks, Msg::Part(Part::Checks)),
            ])
        }
        Look::Pulls { repo, state } => Some(states(&[(State::Open, pick("Otwarte", "Open")), (State::Merged, pick("Weszły", "Merged")), (State::Closed, pick("Odrzucone", "Closed"))], *state, &|state| Look::Pulls { repo: repo.clone(), state })),
        Look::Issues { repo, state } => Some(states(&[(State::Open, pick("Otwarte", "Open")), (State::Closed, pick("Zamknięte", "Closed"))], *state, &|state| Look::Issues { repo: repo.clone(), state })),
        _ => None,
    }
}
