//! GitHub: okienko nad paskiem i to samo w dużym oknie. Wszystko tylko do czytania. Pytania do programu mają numer,
//! a odpowiedź wraca przez `answer`; po zmianie konta albo zamknięciu te sprzed zmiany nic już nie znaczą.

mod account;
mod choice;
mod code;
pub mod data;
mod head;
mod kit;
mod markup;
mod owners;
mod pages;
mod side;
#[cfg(test)]
mod tests;

pub use data::{Data, Lists, Look, Part, Spot, Step, Tab, Trouble};

use crate::{
    frame, keys,
    popup::{Frame, Popup},
    reel::{Reel, Roll},
    theme,
    time::Local,
    Tell,
};
use canvas::{
    field::{Field, Input, Told},
    geom::Edges,
    layout::measure,
    node::{blank, column, row, stack, Drag, Id, Len, Node, Side},
    stage::{Cx, Key, View},
};
use data::{Account, Read, Stop};
use kit::Kit;
use pages::Inner;
use serde_json::Value;
use std::{collections::HashSet, rc::Rc};
use words::pick;

/// Dane młodsze niż tyle są dość świeże, żeby nie pytać drugi raz.
const FRESH: i64 = 60_000;
/// Przypięte zmieniają się rzadko, a pytanie to kolejne pół sekundy pracy GitHuba.
const SIDE_FRESH: i64 = 10 * 60_000;
/// Odpowiedzi bywają duże, więc najdawniejsze wypadają.
const KEPT: usize = 40;
/// Najdłużej tyle kręci się „Odśwież”, gdyby odpowiedź nie przyszła.
const BUSY: f64 = 35_000.0;
/// Zamknięte okienko niczego nie trzyma w pamięci. Sprzątamy, gdy już znikło.
const GONE: f64 = 500.0;

/// O co okno prosi program. W nawiasach polecenie, które robi to dla strony.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Co program wie (`github_state`). Odpowiedź, tak samo jak zdarzenie `github`, wraca do `set`.
    State,
    /// Na jakim kroku jest logowanie (`github_signing`); odpowiedź do `signing`.
    Signing,
    /// Gdzie człowiek był w okienku (`github_place`); odpowiedź do `place`.
    Place,
    /// Sprawdź GitHuba teraz (`github_refresh`).
    Refresh,
    /// Człowiek widział nowości (`github_seen`).
    Seen,
    /// Pytanie z numerem; odpowiedź do `answer`.
    Ask(u64, Ask),
    /// Otwórz stronę w przeglądarce (`github_open`).
    Open(String),
    /// Otwórz duże okno w tym samym miejscu (`github_window`).
    Window(Box<Spot>),
    /// Przerwij logowanie (`github_sign_in_stop`).
    StopSigning,
    /// Nowa nazwa dużego okna na pasku (tytuł strony).
    Title(String),
    /// Zamknij okienko (`close_popup`).
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// `github_repo`
    Repo(String),
    /// `github_look`; `after` to `next` z poprzedniej strony listy.
    Look { look: Look, after: Option<String> },
    /// `github_pinned`
    Pinned,
    /// `github_visit`
    Visit(String),
    /// `github_add_owner`
    AddOwner(String),
    /// `github_remove_owner`
    RemoveOwner(String),
    /// `github_pin`
    Pin { owner: String, name: String, saved: String, on: bool },
    /// `github_arrange`
    Arrange(Vec<String>),
    /// `github_arrange_pins`
    ArrangePins { owner: String, names: Vec<String> },
    /// `github_fold`
    Fold { login: String, on: bool },
    /// `github_accounts`
    Accounts,
    /// `github_switch`
    Switch(String),
    /// `github_sign_in`
    SignIn,
}

/// Co zrobić z odpowiedzią o tym numerze.
enum Wait {
    Look(Look),
    More(u64),
    Picture { place: u64, key: (String, Option<String>) },
    Pins,
    Visit(String),
    Add,
    Remove(String),
    Pin(Box<owners::Pinning>),
    Arrange(Vec<String>),
    ArrangePins { owner: String, before: Vec<data::Pinned>, late: bool },
    Fold(Vec<String>),
    Accounts,
    Switch,
    SignIn,
}

#[derive(Clone)]
pub enum Msg {
    Owner(String),
    Nail(String),
    Rest(String),
    Fold(String, bool),
    Remove(String),
    Add,
    Adding(Input),
    Account,
    Login(usize),
    SignIn,
    SignGo,
    SignStop,
    Back,
    Refresh,
    Enlarge,
    Visit,
    /// Przycisk ramy dużego okna.
    Frame(frame::Act),
    /// Wciśnięcie na pustym miejscu.
    Ground(Drag),
    Tab(Tab),
    Part(Part),
    Go(Look),
    /// To tylko inna zakładka albo filtr, więc zamienia to, na co patrzymy.
    Swap(Look),
    Open(String),
    Branch,
    BranchPick(usize),
    BranchOver(usize),
    BranchRoll(Roll),
    Search(Input),
    Fix,
    Pin(String, bool),
    More,
    Toggle(Id, bool),
    Raw,
    Copy,
    Roll(Roll),
    Nav(Roll),
    Hold(side::Grip, Drag),
    /// Kółko nad czymś, co przewija się też w bok.
    Turn(Id, f32),
    Pull(Id, Drag),
}

/// Miejsce na drodze od listy do tego, na co patrzymy.
struct Place {
    id: u64,
    look: Look,
    part: Option<Part>,
    read: Option<Rc<Read>>,
    trouble: Option<Trouble>,
    asked: Option<u64>,
    reel: Reel,
    inner: Inner,
}

impl Place {
    fn part(&self) -> Part {
        self.part.unwrap_or_default()
    }
    fn set(&mut self, read: Rc<Read>) {
        if self.read.as_ref().is_none_or(|old| !Rc::ptr_eq(old, &read)) {
            self.inner.forget();
        }
        (self.read, self.trouble) = (Some(read), None);
    }
}

/// Co już przeczytano, dopóki okienko jest otwarte.
struct Kept {
    look: Look,
    read: Option<Rc<Read>>,
    at: i64,
    asked: Option<u64>,
}

pub struct GitHub {
    tell: Tell<Act>,
    /// Czas od 1970 roku w milisekundach i przesunięcie strefy w minutach.
    clock: fn() -> (i64, i64),
    zone: Option<fn(i64) -> i64>,
    /// Ta sama treść w zwykłym, dużym oknie.
    big: bool,
    frame: Frame,
    data: Data,
    /// Pusty to wszystkie konta naraz.
    owner: String,
    tab: Tab,
    trail: Vec<Place>,
    home: Reel,
    kept: Vec<Kept>,
    /// Co jest nowe od ostatniego zajrzenia; zostaje oznaczone do zamknięcia okienka.
    marks: HashSet<String>,
    search: Field,
    waits: Vec<(u64, Wait)>,
    turn: u64,
    busy: Option<f64>,
    closed: Option<f64>,
    /// Dokąd przewinąć po powrocie z okienka, gdy lista już będzie.
    goal: Option<f32>,
    active: bool,
    title: String,
    owners: owners::Owners,
    side: side::Aside,
    account: account::Menu,
    signing: account::Signing,
    choice: choice::Choice,
}

fn owner_of(repo: &str) -> &str {
    repo.split('/').next().unwrap_or(repo)
}
fn short_name(repo: &str) -> &str {
    repo.split_once('/').map_or(repo, |(_, name)| name)
}
fn matches(text: &str, wanted: &[String]) -> bool {
    let text = text.to_lowercase();
    wanted.iter().all(|word| text.contains(word.as_str()))
}

impl GitHub {
    /// Okienko nad paskiem. Okno ma 1016 na 720 pikseli.
    pub fn new(tell: Tell<Act>, clock: fn() -> (i64, i64)) -> Self {
        GitHub {
            tell, clock, zone: None, big: false, frame: Frame::default(), data: Data::default(), owner: String::new(), tab: Tab::Changes, trail: Vec::new(), home: Reel::default(), kept: Vec::new(), marks: HashSet::new(),
            search: Field::new().named("search").most(300), waits: Vec::new(), turn: 0, busy: None, closed: None, goal: None, active: false, title: "GitHub".into(), owners: Default::default(), side: Default::default(), account: Default::default(),
            signing: Default::default(), choice: Default::default(),
        }
    }

    /// Bez tego każda chwila jest liczona z dzisiejszym przesunięciem.
    pub fn zone(self, zone: fn(i64) -> i64) -> Self {
        GitHub { zone: Some(zone), ..self }
    }

    /// Duże okno. Samo pyta o miejsce, stan i logowanie.
    pub fn window(tell: Tell<Act>, clock: fn() -> (i64, i64)) -> Self {
        let window = GitHub { big: true, ..Self::new(tell, clock) };
        window.act(Act::Signing);
        window.act(Act::Place);
        window
    }

    /* ---- co przychodzi z programu ---- */

    /// Odpowiedź na `Act::State` i zdarzenie `github`.
    pub fn set(&mut self, next: Data, cx: &mut Cx) {
        cx.redraw();
        self.busy = None;
        let before = self.data.now.as_ref().map(|now| now.me.login.clone());
        let fresh: Vec<String> = next.unread.iter().filter(|id| !self.marks.contains(*id)).cloned().collect();
        self.marks.extend(fresh.iter().cloned());
        // Dodane w drugim oknie: o jego przypięte jeszcze nie pytaliśmy.
        let came = next.added.iter().any(|new| !self.data.added.iter().any(|old| old.login == new.login));
        self.data = next;
        let login = self.data.now.as_ref().map(|now| now.me.login.clone());
        if before.is_some() && before != login {
            self.other_account();
        } else if came && self.owners.pins.data.is_some() {
            self.ask_pins();
        }
        // Przypięte znane sprzed otwarcia widać od razu, a o świeższe pytamy, gdy są stare.
        if let Some(pins) = self.data.pins.take() {
            if self.owners.pins.data.is_none() && self.owners.pins.asked.is_none() {
                self.owners.pins.put(pins.lists, self.unix() - (pins.age * 1000.0) as i64);
            }
        }
        if self.data.now.is_some() && !self.owner.is_empty() && !self.accounts().any(|account| account.login == self.owner) {
            self.choose(String::new(), cx);
        }
        self.seen();
        // Tego, co człowiek właśnie czyta, nie ruszamy. Zmiany w repozytorium odświeżają się same.
        let place = self.trail.last().filter(|place| matches!(place.look, Look::Changes { .. }));
        let news = place.zip(self.data.now.as_ref()).is_some_and(|(place, now)| now.changes.iter().any(|change| change.base.repo == place.look.repo() && fresh.contains(&change.base.id)));
        if news {
            self.look(true);
        }
    }

    /// Zdarzenie `github-pins`: zmiana przypiętych w drugim oknie albo świeższa odpowiedź po naszej.
    pub fn pins(&mut self, lists: Lists, cx: &mut Cx) {
        // Przepadające pytanie mogło dotyczyć kogoś, kogo tu jeszcze nie ma.
        let late = self.owners.pins.asked.is_some();
        self.owners.pins.put(lists, self.unix());
        if late {
            self.ask_pins();
        }
        cx.redraw();
    }

    /// Odpowiedź na `Act::Signing` i zdarzenie `github-signing`.
    pub fn signing(&mut self, step: Option<Step>, cx: &mut Cx) {
        self.signing.show(step);
        cx.redraw();
    }

    /// Odpowiedź na `Act::Place`: duże okno zaczyna tam, gdzie człowiek był w okienku.
    pub fn place(&mut self, spot: Option<Spot>, cx: &mut Cx) {
        if self.data.now.is_none() {
            self.act(Act::State);
        }
        let Some(spot) = spot else { return self.moved(cx) };
        (self.owner, self.tab, self.home) = (spot.owner, spot.tab, Reel::default());
        self.trail.clear();
        for Stop { look, part, data } in spot.trail {
            let read = data.and_then(|data| Read::new(&look, data).ok()).map(Rc::new);
            if let Some(read) = &read {
                self.keep(Kept { look: look.clone(), read: Some(read.clone()), at: self.unix(), asked: None });
            }
            let id = self.count();
            self.trail.push(Place { id, look, part, read, trouble: None, asked: None, reel: Reel::default(), inner: Inner::default() });
        }
        self.marks = spot.marks.into_iter().collect();
        self.moved(cx);
        self.search.set(&spot.wanted);
        self.goal = Some(spot.at);
        if !self.trail.is_empty() {
            self.look(false);
        }
    }

    /// Zdarzenie `github-place`: człowiek jeszcze raz powiększył okienko, a duże okno już stoi.
    pub fn place_changed(&mut self) {
        self.act(Act::Place);
    }

    /// „Wstecz” na myszy.
    pub fn back(&mut self, cx: &mut Cx) {
        if !self.trail.is_empty() {
            self.leave(false, cx);
        }
    }

    /// Odpowiedź na `Act::Ask` o tym numerze.
    pub fn answer(&mut self, turn: u64, reply: Result<Value, Trouble>, cx: &mut Cx) {
        let Some(at) = self.waits.iter().position(|wait| wait.0 == turn) else { return };
        cx.redraw();
        let unix = self.unix();
        match self.waits.remove(at).1 {
            Wait::Look(look) => self.read(turn, look, reply),
            Wait::More(id) => {
                let Some(place) = self.trail.iter_mut().find(|place| place.id == id) else { return };
                let Some(old) = place.read.clone() else { return };
                match reply.and_then(|next| old.with(&place.look, next)) {
                    Ok(read) => {
                        let read = Rc::new(read);
                        // To dalszy ciąg tej samej listy, więc rozwinięte zostaje.
                        (place.read, place.trouble, place.inner.more) = (Some(read.clone()), None, pages::More::Ready);
                        let look = place.look.clone();
                        self.keep(Kept { look, read: Some(read), at: unix, asked: None });
                    }
                    Err(_) => place.inner.more = pages::More::Failed,
                }
            }
            Wait::Picture { place, key } => {
                if let Some(place) = self.trail.iter_mut().find(|one| one.id == place) {
                    place.inner.picture(key, reply.ok());
                }
            }
            Wait::Pins => self.owners.pins.hear(turn, reply.and_then(data::read), unix),
            Wait::Visit(login) => self.owners.visit(&login).hear(turn, reply.and_then(data::read), unix),
            Wait::Add => self.added(turn, reply, cx),
            Wait::Remove(login) => match reply {
                Ok(_) => {
                    self.data.added.retain(|each| each.login != login);
                    self.ask_pins();
                    if self.owner == login {
                        self.choose(String::new(), cx);
                    }
                }
                Err(trouble) => self.data.trouble = Some(trouble),
            },
            Wait::Pin(step) => self.pinned_one(*step, reply.err()),
            Wait::Arrange(before) => {
                if let Err(trouble) = reply {
                    (self.data.order, self.data.trouble) = (before, Some(trouble));
                }
            }
            Wait::ArrangePins { owner, before, late } => {
                if let Err(trouble) = reply {
                    if self.owners.has(&owner) {
                        self.owners.change(&owner, unix, |_| before);
                    }
                    self.data.trouble = Some(trouble);
                }
                if late {
                    self.ask_pins();
                }
            }
            Wait::Fold(before) => {
                if let Err(trouble) = reply {
                    (self.data.folded, self.data.trouble) = (before, Some(trouble));
                }
            }
            Wait::Accounts => self.account.hear(turn, reply, cx),
            Wait::Switch => match reply {
                Ok(_) => self.account.close(),
                Err(trouble) => self.account.refuse(&trouble),
            },
            // Kod przychodzi zdarzeniem. W odpowiedzi jest tylko wtedy, gdy logowanie już trwało.
            Wait::SignIn => match reply.and_then(data::read::<Option<Step>>) {
                Ok(step) => {
                    if let Some(step) = step.filter(|step| step.code.is_some()) {
                        self.signing.show(Some(step));
                    }
                }
                Err(trouble) => self.signing.show(Some(Step { trouble: Some(trouble), ..Step::default() })),
            },
        }
    }

    /* ---- pytania ---- */

    fn act(&self, act: Act) {
        (self.tell)(act);
    }
    fn unix(&self) -> i64 {
        (self.clock)().0
    }
    fn count(&mut self) -> u64 {
        self.turn += 1;
        self.turn
    }
    fn ask(&mut self, ask: Ask, wait: Wait) -> u64 {
        let turn = self.count();
        self.waits.push((turn, wait));
        self.act(Act::Ask(turn, ask));
        turn
    }

    fn keep(&mut self, new: Kept) {
        self.kept.retain(|one| one.look != new.look);
        self.kept.push(new);
        if self.kept.len() > KEPT {
            self.kept.remove(0);
        }
    }

    /// To, co wiadomo o tym miejscu, albo numer pytania, które już trwa.
    fn fetch(&mut self, look: &Look, again: bool) -> Result<Rc<Read>, u64> {
        let now = self.unix();
        let (mut read, mut at) = (None, 0);
        if let Some(old) = self.kept.iter().find(|one| one.look == *look) {
            if let Some(read) = old.read.as_ref().filter(|_| !again && now - old.at < FRESH) {
                return Ok(read.clone());
            }
            if let Some(turn) = old.asked {
                return Err(turn);
            }
            (read, at) = (old.read.clone(), old.at);
        }
        let ask = match look {
            Look::Changes { repo } => Ask::Repo(repo.clone()),
            look => Ask::Look { look: look.clone(), after: None },
        };
        let turn = self.ask(ask, Wait::Look(look.clone()));
        self.keep(Kept { look: look.clone(), read, at, asked: Some(turn) });
        Err(turn)
    }

    fn read(&mut self, turn: u64, look: Look, reply: Result<Value, Trouble>) {
        let read = reply.and_then(|raw| Read::new(&look, raw)).map(Rc::new);
        // Po zmianie konta ta odpowiedź nic już nie znaczy.
        if self.kept.iter().any(|one| one.look == look && one.asked == Some(turn)) {
            match &read {
                Ok(read) => self.keep(Kept { look, read: Some(read.clone()), at: self.unix(), asked: None }),
                Err(_) => self.kept.retain(|one| one.look != look),
            }
        }
        for place in &mut self.trail {
            if place.asked == Some(turn) {
                place.asked = None;
                match &read {
                    Ok(read) => place.set(read.clone()),
                    Err(trouble) => place.trouble = Some(trouble.clone()),
                }
            }
            place.inner.readme_came(turn, read.as_ref().ok());
        }
    }

    /// Pyta o to, na co patrzymy.
    fn look(&mut self, again: bool) {
        let Some(look) = self.trail.last().map(|place| place.look.clone()) else { return };
        let found = self.fetch(&look, again);
        let Some(place) = self.trail.last_mut() else { return };
        match found {
            Ok(read) => place.set(read),
            Err(turn) => place.asked = Some(turn),
        }
    }

    fn more(&mut self) {
        let Some(place) = self.trail.last_mut() else { return };
        let Some(after) = place.read.as_ref().and_then(|read| read.next()).map(str::to_owned) else { return };
        if place.inner.more == pages::More::Asked {
            return;
        }
        place.inner.more = pages::More::Asked;
        let (id, look) = (place.id, place.look.clone());
        self.ask(Ask::Look { look, after: Some(after) }, Wait::More(id));
    }

    /* ---- ruch ---- */

    fn wanted(&self) -> Vec<String> {
        self.search.text().to_lowercase().split_whitespace().map(str::to_owned).collect()
    }

    fn go(&mut self, look: Look, instead: bool, cx: &mut Cx) {
        // Po powrocie pole szukania jest puste, więc miejsce na przefiltrowanej liście nic już nie znaczy.
        if !self.wanted().is_empty() {
            self.reel().top();
        }
        if instead {
            self.trail.pop();
        }
        let read = self.kept.iter().find(|one| one.look == look).and_then(|one| one.read.clone());
        let id = self.count();
        self.trail.push(Place { id, look, part: None, read, trouble: None, asked: None, reel: Reel::default(), inner: Inner::default() });
        self.moved(cx);
        self.look(false);
    }

    /// Przypięte po lewej otwiera się od razu, a „wstecz” wraca na listę, nie do poprzedniego repozytorium.
    fn jump(&mut self, name: &str, cx: &mut Cx) {
        if self.trail.len() == 1 && self.trail[0].look.repo() == name {
            return;
        }
        if !self.trail.is_empty() {
            self.search.set("");
        }
        self.trail.clear();
        self.go(head::Section::Changes.start(name), false, cx);
    }

    fn leave(&mut self, home: bool, cx: &mut Cx) {
        if home {
            self.trail.clear();
            self.home.top();
        } else {
            self.trail.pop();
        }
        self.moved(cx);
        // Reszta zostaje taka, jaka była: nowa odpowiedź ucięłaby wczytaną listę. Świeże dane daje „Odśwież”.
        if self.trail.last().is_some_and(|place| place.read.is_none() || matches!(place.look, Look::Changes { .. })) {
            self.look(false);
        }
    }

    /// Inne miejsce w oknie. Kliknięty przycisk właśnie zniknął, więc pisanie trafia do szukania.
    fn moved(&mut self, cx: &mut Cx) {
        self.search.set("");
        self.choice.close();
        self.goal = None;
        if self.searches() { self.search.focus(cx) } else { cx.blur() }
        cx.redraw();
    }

    fn choose(&mut self, login: String, cx: &mut Cx) {
        self.owner = login;
        if self.is_added(&self.owner) && self.tab == Tab::Changes {
            self.tab = Tab::Repos;
        }
        self.leave(true, cx);
    }

    fn refresh(&mut self, cx: &mut Cx) {
        self.busy = Some(cx.now);
        self.act(Act::Refresh);
        if !self.trail.is_empty() {
            return self.look(true);
        }
        self.ask_pins();
        if self.is_added(&self.owner) {
            self.ask_visit(self.owner.clone());
        }
    }

    /// Nic z poprzedniego konta nie zostaje: nowe może nie mieć do tego dostępu.
    fn other_account(&mut self) {
        self.owner.clear();
        self.trail.clear();
        self.home.top();
        self.marks = self.data.unread.iter().cloned().collect();
        self.kept.clear();
        self.owners.clear();
        self.account.close();
        self.search.set("");
    }

    /// Duże okno może stać pod innymi. Dopóki człowiek do niego nie zajrzy, licznik na pasku zostaje.
    fn seen(&self) {
        if !self.data.unread.is_empty() && if self.big { self.active } else { self.frame.is_open() } {
            self.act(Act::Seen);
        }
    }

    fn reel(&mut self) -> &mut Reel {
        match self.trail.last_mut() {
            Some(place) => &mut place.reel,
            None => &mut self.home,
        }
    }
    /// Każde miejsce ma własną nazwę listy, więc po powrocie stoi tam, gdzie stało.
    fn list(&self) -> Id {
        let (id, part) = self.trail.last().map_or((0, 0), |place| (place.id, place.part() as usize));
        Id::from("content").of(id as usize).of(part)
    }

    fn accounts(&self) -> impl Iterator<Item = &Account> {
        self.data.now.iter().flat_map(|now| &now.owners).chain(self.data.added.iter().filter(|added| !self.own(&added.login)))
    }
    fn own(&self, login: &str) -> bool {
        self.data.now.as_ref().is_some_and(|now| now.owners.iter().any(|each| each.login == login))
    }
    /// Dodanej ręcznie nie ma wśród zmian, więc pytamy o nią osobno.
    fn is_added(&self, login: &str) -> bool {
        !login.is_empty() && !self.own(login)
    }

    fn spot(&self) -> Spot {
        let last = self.trail.len();
        Spot {
            owner: self.owner.clone(),
            tab: self.tab,
            trail: self.trail.iter().enumerate().map(|(at, place)| Stop { look: place.look.clone(), part: place.part, data: place.read.as_ref().filter(|_| at + 1 == last).map(|read| read.raw.clone()) }).collect(),
            marks: self.marks.iter().cloned().collect(),
            wanted: self.search.text().to_owned(),
            at: self.trail.last().map_or(self.home.at(), |place| place.reel.at()),
        }
    }

    /// Co zrobić z tym kłopotem: zdanie, przycisk i to, co on robi.
    fn about(trouble: &Trouble) -> (String, &'static str, Msg) {
        match trouble.kind.as_str() {
            "missing" => (
                pick("Do czytania zmian potrzebny jest bezpłatny program GitHub CLI.\nPo zainstalowaniu zaloguj się w nim, a zmiany pojawią się same.", "Reading changes needs GitHub CLI, a free program.\nInstall it and sign in, and the changes will appear by themselves.").into(),
                pick("Otwórz stronę programu", "Open its website"),
                Msg::Open("https://cli.github.com/".into()),
            ),
            "signedOut" => (
                pick("GitHub CLI nie jest zalogowany.\nPokażemy kod, który przepiszesz na stronie GitHuba.", "GitHub CLI is not signed in.\nWe will show a code for you to type on the GitHub website.").into(),
                pick("Zaloguj się", "Sign in"),
                Msg::SignIn,
            ),
            "offline" => (pick("Brak połączenia z GitHubem. Spróbuję znowu za chwilę.", "No connection to GitHub. Trying again in a moment.").into(), pick("Spróbuj teraz", "Try now"), Msg::Refresh),
            _ => (trouble.message.clone(), pick("Spróbuj ponownie", "Try again"), Msg::Refresh),
        }
    }

    /* ---- całość ---- */

    /// Główna część: nagłówek, narzędzia i treść.
    fn main(&mut self, cx: &mut Cx, kit: &mut Kit, wide: f32) -> Node<Msg> {
        let mut kids = vec![self.header(cx, kit)];
        if self.signing.shown() {
            kids.push(self.signing_card(cx, kit));
            return column(kids).flex();
        }
        let edge = if self.big { 20.0 } else { 12.0 };
        // Pasek przewijania ma na stronie własne miejsce.
        kit.wide = wide - 2.0 * edge - 10.0;
        if self.data.now.is_some() {
            kids.push(self.tools(cx, kit));
        }
        kids.extend(self.trouble_bar(cx, kit));
        kit.list = self.list();
        let at = self.reel().now(cx, kit.list);
        if let Some(place) = self.trail.last_mut() {
            kit.scroll = (at, std::mem::replace(&mut place.inner.before, at));
        }
        match self.content(cx, kit) {
            Ok(nodes) => {
                let list = self.list();
                let inside = column(nodes).pad(Edges::css(0.0, edge + 10.0, if self.big { 24.0 } else { 14.0 }, edge));
                if let Some(goal) = self.goal.take_if(|_| self.trail.last().is_none_or(|place| place.read.is_some())) {
                    self.reel().go(goal);
                }
                // Kto otwiera log, zwykle szuka błędu, więc ten wiersz staje na środku.
                if let Some((place, (id, y))) = self.trail.last_mut().and_then(|place| place.inner.goal.take().map(|goal| (place, goal))) {
                    let above: f32 = inside.kids.iter().take_while(|kid| kid.id != Some(id)).map(|kid| measure(kid, Some(kit.wide), cx.words()).h).sum();
                    let high = cx.size.h - if self.big { 114.0 } else { 134.0 };
                    place.reel.go(above + y - high / 2.0);
                }
                kids.push(self.reel().node(cx, list, inside, Msg::Roll).grow(1.0));
            }
            Err(empty) => kids.push(empty),
        }
        column(kids).flex()
    }

    /// Pyta o to, czego brakuje do obecnego obrazu.
    fn mind(&mut self) {
        if self.data.now.is_none() || !(self.big || self.frame.is_open()) {
            return;
        }
        let list = self.trail.is_empty() && self.tab != Tab::Changes;
        let now = self.unix();
        if self.owners.pins.stale(now, if list { FRESH } else { SIDE_FRESH }) {
            self.ask_pins();
        }
        let owner = self.owner.clone();
        if list && self.tab == Tab::Repos && self.is_added(&owner) && self.owners.visit(&owner).stale(now, FRESH) {
            self.ask_visit(owner);
        }
        // README pod folderem i obrazki z treści to osobne pytania.
        let Some(mut place) = self.trail.pop() else { return };
        if let Some(look) = place.inner.wants_readme() {
            place.inner.readme_asked(self.fetch(&look, false));
        }
        let repo = place.look.repo().to_owned();
        for key in place.inner.wants_pictures() {
            let look = Look::files(&repo, key.1.as_deref(), &key.0);
            self.ask(Ask::Look { look, after: None }, Wait::Picture { place: place.id, key });
        }
        self.trail.push(place);
    }

    fn forget(&mut self) {
        self.trail.clear();
        self.kept.clear();
        self.owners.clear();
        self.waits.clear();
    }

    /// Kliknięcie gdzie indziej zamyka menu.
    fn let_go(&mut self, message: &Msg) {
        if !matches!(message, Msg::Account | Msg::Login(_) | Msg::SignIn | Msg::Nav(_) | Msg::Roll(_) | Msg::Turn(..) | Msg::Search(_) | Msg::Adding(_)) {
            self.account.close();
        }
        if !matches!(message, Msg::Branch | Msg::BranchPick(_) | Msg::BranchOver(_) | Msg::BranchRoll(_) | Msg::Search(_) | Msg::Adding(_)) {
            self.choice.close();
        }
    }
}

impl Popup for GitHub {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }

    /// Okienko zaczyna zawsze od listy głównej.
    fn opened(&mut self, cx: &mut Cx) {
        self.forget();
        self.closed = None;
        self.marks.clear();
        self.owner.clear();
        self.tab = Tab::Changes;
        self.home.top();
        self.side = Default::default();
        self.account.close();
        self.act(Act::Signing);
        self.act(Act::State);
        self.moved(cx);
    }

    fn closed(&mut self, cx: &mut Cx) {
        self.closed = Some(cx.now);
        self.kept.clear();
        self.choice.close();
    }
}

impl View for GitHub {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        if let Some(at) = self.closed {
            if cx.now - at >= GONE {
                self.forget();
                self.closed = None;
            } else {
                let left = GONE - (cx.now - at);
                cx.later(left);
            }
        }
        if let Some(at) = self.busy {
            let left = BUSY - (cx.now - at);
            if left <= 0.0 { self.busy = None } else { cx.later(left) }
        }
        self.mind();
        let (unix, offset) = (self.clock)();
        let mut kit = Kit { zone: self.zone, ..Kit::new(theme.clone(), Local::new(unix, offset), offset, self.big) };
        let whole = cx.size.w - if self.big { 0.0 } else { 2.0 * crate::popup::ROOM.0 + 2.0 };
        let side = self.data.now.is_some().then(|| self.aside(cx, &kit));
        let wide = whole - if side.is_some() { side::wide(self.big) } else { 0.0 };
        let main = self.main(cx, &mut kit, wide);
        self.mind();
        let kids: Vec<_> = side.into_iter().chain([main]).map(|kid| if self.big { kid } else { self.frame.enter(cx, kid) }).collect();
        let mut kids = vec![row(kids).align(Side::Stretch).flex().w(Len::Part(1.0)).id("ground").drag(Msg::Ground)];
        kids.extend(self.accounts_menu(cx, &kit));
        kids.extend(self.branches(cx, &kit));
        if !self.big {
            return self.frame.node(cx, kids);
        }
        cx.ring = theme.focus;
        if theme::look().mac_windows() {
            // Kółka stoją nad listą po lewej, a gdy jej nie ma, przed tytułem.
            kids.push(blank().at(0.0, 0.0).size(side::wide(true), 52.0).grip());
            kids.push(frame::buttons(cx, "frame", true, (34.0, 17.0), Msg::Frame).at(14.0, 15.0));
        }
        stack([frame::back(&theme), column(kids).over()]).full()
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        self.let_go(&message);
        match message {
            Msg::Owner(login) => self.choose(login, cx),
            Msg::Nail(name) => self.jump(&name, cx),
            Msg::Rest(login) => {
                self.tab = Tab::Pinned;
                self.choose(login, cx);
            }
            Msg::Fold(login, on) => self.fold(login, on),
            Msg::Remove(login) => drop(self.ask(Ask::RemoveOwner(login.clone()), Wait::Remove(login))),
            Msg::Add => if self.side.adding.is_some() { self.side.adding = None } else { self.start_adding(cx) },
            Msg::Adding(input) => {
                if self.side.adding.as_mut().is_some_and(|adding| adding.field.take(input, cx) == Told::Enter) {
                    self.add();
                }
            }
            Msg::Account => if self.account.open { self.account.close() } else { self.open_accounts() },
            Msg::Login(at) => self.pick_account(at),
            Msg::SignIn => self.sign_in(),
            Msg::SignGo => self.sign_go(cx),
            Msg::SignStop => {
                self.act(Act::StopSigning);
                self.signing.show(None);
            }
            Msg::Back => self.leave(false, cx),
            Msg::Refresh => self.refresh(cx),
            Msg::Enlarge => self.act(Act::Window(Box::new(self.spot()))),
            Msg::Visit => self.act(Act::Open(self.address())),
            Msg::Frame(act) => frame::obey(act, cx),
            Msg::Ground(_) => {}
            Msg::Tab(tab) => {
                self.tab = tab;
                self.home.top();
            }
            Msg::Part(part) => {
                if let Some(place) = self.trail.last_mut() {
                    place.part = Some(part);
                    place.reel.top();
                }
            }
            Msg::Go(look) => self.go(look, false, cx),
            Msg::Swap(look) => self.go(look, true, cx),
            Msg::Open(url) => self.act(Act::Open(url)),
            Msg::Branch => {
                let now = self.branch_now();
                self.choice.toggle(now);
            }
            Msg::BranchPick(at) => self.pick_branch(at, cx),
            Msg::BranchOver(at) => self.choice.active = at,
            Msg::BranchRoll(roll) => self.choice.reel.update(cx, choice::LIST.into(), roll),
            Msg::Search(input) => drop(self.search.take(input, cx)),
            Msg::Fix => match self.tab {
                Tab::Pinned => self.ask_pins(),
                _ => self.ask_visit(self.owner.clone()),
            },
            Msg::Pin(name, on) => self.pin(&name, on, cx),
            Msg::More => self.more(),
            Msg::Toggle(id, open) => {
                if let Some(place) = self.trail.last_mut() {
                    place.inner.open.insert(id, open);
                }
            }
            Msg::Raw => {
                if let Some(place) = self.trail.last_mut() {
                    place.inner.raw = !place.inner.raw;
                }
            }
            Msg::Copy => {
                if let Some(place) = self.trail.last_mut() {
                    if let Some(text) = place.read.as_ref().and_then(|read| read.files()).and_then(|file| file.text.as_deref()) {
                        cx.clip.write(text);
                        place.inner.copied = Some(cx.now);
                    }
                }
            }
            Msg::Roll(roll) => {
                let list = self.list();
                self.reel().update(cx, list, roll);
            }
            Msg::Nav(roll) => self.side.reel.update(cx, side::LIST.into(), roll),
            Msg::Hold(grip, drag) => self.hold(grip, drag, cx),
            Msg::Turn(id, by) => {
                let across = cx.mods.shift && self.trail.last_mut().is_some_and(|place| place.inner.turn(cx, id, by));
                if !across {
                    self.update(Msg::Roll(Roll::Turn(by)), cx);
                }
            }
            Msg::Pull(id, drag) => {
                if let Some(place) = self.trail.last_mut() {
                    place.inner.pull(cx, id, drag);
                }
            }
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        if self.choice_key(&key, cx) {
            return true;
        }
        let Key::Down(code, mods) = key else { return false };
        const F5: u16 = 0x74;
        match code {
            keys::ESCAPE if self.put_back(cx) => {}
            keys::ESCAPE if self.account.open => {
                self.account.close();
                cx.focus("account");
            }
            keys::ESCAPE if self.side.adding.is_some() => self.side.adding = None,
            keys::ESCAPE if !self.trail.is_empty() => self.leave(false, cx),
            keys::ESCAPE if !self.big => self.act(Act::Close),
            F5 => self.refresh(cx),
            0x52 if mods.ctrl => self.refresh(cx),
            keys::LEFT if mods.alt => self.back(cx),
            keys::UP | keys::DOWN if mods.alt => return self.shift(if code == keys::UP { -1 } else { 1 }, cx),
            keys::PAGE_UP | keys::PAGE_DOWN | keys::UP | keys::DOWN | keys::HOME | keys::END | keys::SPACE if !mods.ctrl && !mods.alt => {
                // W polu szukania strzałki i spacja są od pisania, a spacja na przycisku go wciska.
                if !matches!(code, keys::PAGE_UP | keys::PAGE_DOWN) && (cx.typing() || code == keys::SPACE && cx.focus_id().is_some()) {
                    return false;
                }
                let list = self.list();
                let Some((seen, all)) = cx.roll(list) else { return false };
                let page = seen.h * 0.875;
                let by = match code {
                    keys::UP => -40.0,
                    keys::DOWN => 40.0,
                    keys::HOME => -all.h,
                    keys::END => all.h,
                    keys::PAGE_UP => -page,
                    keys::SPACE if mods.shift => -page,
                    _ => page,
                };
                self.reel().update(cx, list, Roll::Turn(-by / 100.0));
            }
            _ => return false,
        }
        true
    }

    fn focus(&mut self, has: bool, cx: &mut Cx) {
        self.active = has;
        if has {
            self.seen();
        } else {
            self.choice.close();
            // To już człowiek widział.
            if self.big {
                self.marks.clear();
            }
        }
        cx.redraw();
    }

    fn focused(&mut self, id: Id, cx: &mut Cx) {
        // Przewinie się tylko ta lista, na której to leży.
        self.reel().show(id);
        self.side.reel.show(id);
        cx.redraw();
    }
}
