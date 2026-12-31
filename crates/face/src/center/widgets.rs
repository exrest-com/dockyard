//! Dział Widgety: kafelek dla każdego widgetu z paska, a pod nim jego przełącznik i ustawienia. Większe strony mają własne pliki.
//!
//! Dział pyta przez `Act::Ask(co, numer)`, a program odpowiada przez `Window::hear(center::Said::Widgets(..))` z tym samym numerem. To, co
//! program mówi sam (zdarzenie), ma numer zero. Prośby bez treści w odpowiedzi kończą się w `Window::answered`.

pub mod accounts;
pub mod faces;
pub mod limits;
pub mod server;
pub mod weather;

use super::{
    bits::{self, line, CALLED},
    desk::Desk,
    follow::{Known, Secret},
    pages::{below, small, Pages},
    parts::Part,
    Section,
};
use crate::{
    choice::{self, item, Choice},
    install::{self, Install, Program},
    limits::Data,
    openbot::{words::how, Bot},
    sky::{Place, Weather as Report},
};
use canvas::{
    geom::Rect,
    gfx::Picture,
    node::{column, Id, Node, Role},
    stage::{Cx, Key},
};
use serde::Deserialize;
use words::{pick, say};

/// O co dział pyta. Obok polecenia stoi to, w czym przychodzi odpowiedź.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// `weather`: `Said::Forecast`.
    Forecast,
    /// `place_kept`: `Said::Place`. Po zdarzeniu `place` program woła `Said::Moved`.
    Place,
    /// `music_state`: `Said::Music`, także zdarzenie `music`.
    Music,
    /// `install_state`: `Said::Programs`, także zdarzenie `install`.
    Programs,
    /// `limits_state` i zegar: `Said::Limits`, także zdarzenie `limits`.
    Limits,
    /// `accounts_state`: `Said::Accounts`, także zdarzenie `accounts`. Numeru nie potrzebuje, bo ma własny.
    Accounts,
    /// `openbot_server`: `Said::Server`. Po zdarzeniu `openbot-server` program woła `Said::Served`.
    Server,
    /// `openbot_chats`, z tego samo `allowed`: `Said::Chats`, także zdarzenie `openbot-chats`.
    Chats,
    /// `openbot_state`: `Said::Bot`, także zdarzenie `openbot`.
    Bot,
    /// `openbot_faces`: odpowiedzi nie ma, program kładzie album przez `openbot::faces::show`. Także po zdarzeniu `openbot-faces`.
    Faces,
    /// `openbot_folder` i `openbot_faces_own` naraz: `Said::Folder`. Po zdarzeniu `openbot-faces` program woła `Said::Dressed`.
    Folder,
    /// `openbot_notices_state`: `Said::Notes`.
    Notes,
    /// `notices_sign`, z tego samo `number`: `Said::Bell`.
    Bell,
    /// `gauges_state`: `Said::Gauges`.
    Gauges,
}

/// Prośby tylko tego działu. Bez dopisku kończą się w `Window::answered`.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Ask(Ask, u32),
    /// Wygląd pogody (`weather_option`, `change`).
    Weather(weather::Change),
    /// Nazwa miejscowości (`show_place`).
    ShowPlace(bool),
    /// Szuka miejscowości (`find_place`). Odpowiedź: `Said::Found`.
    Find(String),
    /// Położenie z Windows (`my_location`). Odpowiedź z tym samym numerem: `Said::Located`.
    Locate(u32),
    /// Wybiera miejscowość (`set_place`).
    Choose(Place),
    /// Otwiera ustawienia Windows (`open_from_popup`, `target`).
    Open(&'static str),
    /// Gdzie otwiera się YouTube Music (`music_place`, `place`).
    MusicPlace(String),
    /// Muzyka z innych aplikacji (`music_others`).
    MusicOthers(bool),
    /// Szuka nowszych wersji programów (`install_check`). Wynik przychodzi zdarzeniem `install`.
    CheckPrograms,
    /// Instaluje albo aktualizuje program (`install_start`).
    Install { id: String, stale: bool },
    /// Odświeża limity, jeśli warto (`limits_check`, `now: false`).
    CheckLimits,
    /// Wygląd limitów (`limits_option`, `change`).
    Limits(limits::Change),
    /// Konto na pasku (`limits_show`).
    ShowAccount { id: String, on: bool },
    /// Wylogowuje i usuwa dodane konto (`accounts_forget`).
    Forget(String),
    /// Zaczyna logowanie (`accounts_add`, `kind`).
    AddAccount(&'static str),
    /// Przerywa logowanie albo zamyka wiadomość o nim (`accounts_cancel`, `kind`).
    CancelAccount(&'static str),
    /// Otwiera stronę logowania jeszcze raz (`accounts_open`, `kind`).
    OpenAccount(&'static str),
    /// Łączy z OpenBotem na serwerze (`openbot_connect`). Klucza nie wolno zapisać ani wypisać.
    Connect { address: String, key: Secret },
    /// Rozłącza (`openbot_disconnect`).
    Disconnect,
    /// Karteczki od agentów (`openbot_notices_set`).
    Notes(bool),
    /// Okno wyboru folderu z obrazkami (`openbot_folder_pick`).
    FolderPick,
    /// Folder już niepotrzebny (`openbot_folder_drop`).
    FolderDrop,
    /// Okno wyboru obrazka dla agenta (`openbot_face_pick`). Odpowiedź: `Said::Picked`.
    FacePick(String),
    /// Czyta obrazek ze schowka dla tego agenta. Odpowiedź: `Said::Pasted`.
    Paste(String),
    /// Zapisuje obrazek agenta jako adres `data:` albo go usuwa (`openbot_face`).
    Face { id: String, image: Option<String> },
    /// Liczba na dzwonku zamiast kropki (`notices_number`).
    Bell(bool),
    /// Zegar na pasku (`gauges_set`).
    Gauge { gauge: &'static str, on: bool },
}

/// Co program mówi temu działowi.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    Forecast(u32, Result<Report, String>),
    Place(u32, Option<weather::Kept>),
    /// Zdarzenie `place`: miejsce albo wygląd pogody ktoś zmienił.
    Moved,
    Found { query: String, places: Result<Vec<Place>, String> },
    Located(u32, Result<Place, String>),
    Music(u32, Option<Music>),
    Programs(u32, Vec<Program>),
    Limits(u32, Option<Data>),
    Accounts(accounts::Courses),
    Server(u32, Result<Option<String>, String>),
    /// Zdarzenie `openbot-server`.
    Served,
    Chats(u32, Option<bool>),
    Bot(u32, Option<Bot>),
    Folder(u32, Option<(Option<faces::Folder>, Vec<String>)>),
    /// Zdarzenie `openbot-faces`.
    Dressed,
    /// Plik z okna wyboru, tak jak leży na dysku; `None`, gdy człowiek zrezygnował albo program zapisał żywą postać sam.
    Picked { id: String, image: Result<Option<Picture>, String> },
    Pasted { id: String, picture: Option<Picture> },
    Notes(u32, Option<bool>),
    Bell(u32, Option<bool>),
    Gauges(u32, Option<Gauges>),
}

/// To, co z muzyki widać w ustawieniach (`music_state`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Music {
    pub places: Vec<Spot>,
    pub place: String,
    pub others: bool,
}

/// Miejsce, w którym otwiera się YouTube Music.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub id: String,
    pub name: String,
}

/// Które zegary widać na pasku (`gauges_state`).
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Gauges {
    pub cpu: bool,
    pub memory: bool,
    pub disk: bool,
    pub cpu_heat: bool,
    pub gpu_heat: bool,
}

const HEAT: &str = r#"<path d="M8 11.400V4.800a2 2 0 1 1 4 0v6.600a3.300 3.300 0 1 1-4 0Z"/><path d="M10 8v5"/>"#;
/// Nazwa w poleceniu i rysunek.
const GAUGES: [(&str, &str); 5] = [
    ("cpu", r#"<rect x="5" y="5" width="10" height="10" rx="2"/><path d="M8 2.500V5M12 2.500V5M8 15v2.500M12 15v2.500M2.500 8H5M2.500 12H5M15 8h2.500M15 12h2.500"/>"#),
    ("memory", r#"<rect x="2.500" y="6" width="15" height="7.500" rx="1.600"/><path d="M6 9v1.600M10 9v1.600M14 9v1.600M5.500 13.500v2M10 13.500v2M14.500 13.500v2"/>"#),
    ("disk", r#"<rect x="3" y="4" width="14" height="12" rx="2.400"/><path d="M3 11.500h14M13.500 13.800h.1"/>"#),
    ("cpu_heat", HEAT),
    ("gpu_heat", HEAT),
];
const SCREEN: &str = r#"<rect x="2.8" y="4.5" width="14.4" height="11" rx="2.6"/><path d="m8.5 7.8 3.8 2.2-3.8 2.2Z"/>"#;
const NOTE: &str = r#"<path d="M4 5.500a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-3.500L7 16.500v-3H6a2 2 0 0 1-2-2z"/><path d="M7.300 7.300h5.400M7.300 10h3.400"/>"#;
const NUMBER: &str = r#"<circle cx="10" cy="10" r="7"/><path d="M8.300 7.800 10.200 6.500v7M8.300 13.500h3.800"/>"#;

impl Gauges {
    fn each(&mut self) -> [&mut bool; 5] {
        [&mut self.cpu, &mut self.memory, &mut self.disk, &mut self.cpu_heat, &mut self.gpu_heat]
    }
}

const TABS: [(Part, &str); 7] = [(Part::Weather, "weather"), (Part::Music, "music"), (Part::Limits, "limits"), (Part::Meters, "meters"), (Part::Github, "github"), (Part::Openbot, "openbot"), (Part::Notices, "notices")];
/// Zanim przyjdą odpowiedzi, wiersze nad miejscem z zębatki dopiero przybywają, więc przez tę chwilę strona przewija się do niego jeszcze raz.
const SETTLE: f64 = 700.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Tab(usize),
    Hover(Option<usize>),
    Flip(Part),
    Point(Part, bool),
    Weather(weather::Msg),
    Player(choice::Msg),
    Others,
    Install(&'static str, bool),
    Limits(limits::Msg),
    Accounts(accounts::Msg),
    Gauge(usize),
    Server(server::Msg),
    Notes,
    Faces(faces::Msg),
    Bell,
}

/// Guzik „Zainstaluj” albo „Zaktualizuj”, o ile jest po co. Zajęty jest przygaszony, ale klawiatury nie traci.
pub(in crate::center) fn get<M: Clone + 'static>(cx: &mut Cx, install: &mut Install, id: Id, program: &str, stale: bool, say: impl Fn(bool) -> M) -> Option<Node<M>> {
    let dress = install.dress(program, stale, true)?;
    let node = bits::button(cx, id, &dress.words, bits::Tone::Quiet, Some(say(dress.stale))).opacity(if dress.busy { 0.55 } else { 1.0 }).role(Role::Button, dress.name);
    Some(if dress.tip.is_empty() { node } else { node.tip(dress.tip) })
}

pub struct Page {
    pages: Pages,
    install: Install,
    programs: super::follow::Follow,
    weather: weather::Weather,
    music: Known<Music>,
    player: Choice,
    limits: Known<Data>,
    look: limits::Look,
    accounts: accounts::Accounts,
    gauges: Known<Gauges>,
    bot: super::follow::Follow,
    server: server::Server,
    faces: faces::Faces,
    notes: Known<bool>,
    bell: Known<bool>,
    /// Dokąd i kiedy przyprowadziła zębatka.
    led: Option<(&'static str, f64)>,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            pages: Pages::default(), install: Install::default(), programs: Default::default(), weather: Default::default(), music: Known::default(), player: Choice::new(pick("Gdzie otwierać YouTube Music", "Where to open YouTube Music")),
            limits: Known::default(), look: Default::default(), accounts: Default::default(), gauges: Known::default(), bot: Default::default(), server: Default::default(), faces: Default::default(), notes: Known::default(),
            bell: Known::default(), led: None,
        }
    }
}

fn send(desk: &mut Desk, act: Act) {
    desk.tell(super::Act::Widgets(act));
}

impl Page {
    fn ask(&mut self, what: Ask, desk: &mut Desk) {
        let follow = match what {
            Ask::Music => &mut self.music.follow,
            Ask::Programs => &mut self.programs,
            Ask::Limits => &mut self.limits.follow,
            Ask::Bot => &mut self.bot,
            Ask::Notes => &mut self.notes.follow,
            Ask::Bell => &mut self.bell.follow,
            Ask::Gauges => &mut self.gauges.follow,
            _ => return send(desk, Act::Ask(what, 0)),
        };
        if let Some(turn) = follow.ask() {
            send(desk, Act::Ask(what, turn));
        }
    }

    /// Odpowiedź programu albo zdarzenie.
    pub fn hear(&mut self, said: Said, desk: &mut Desk, cx: &mut Cx) {
        match said {
            Said::Forecast(turn, answer) => self.weather.forecast(turn, answer),
            Said::Place(turn, kept) => self.weather.place(turn, kept),
            Said::Moved => self.weather.ask(desk),
            Said::Found { query, places } => self.weather.found(&query, places),
            Said::Located(turn, answer) => self.weather.located(turn, answer, desk),
            Said::Music(turn, music) => {
                if self.music.hear(turn, music) {
                    self.dress();
                }
            }
            Said::Programs(turn, all) => {
                if self.programs.takes(turn) {
                    self.install.set(all, cx.now);
                }
            }
            Said::Limits(turn, data) => {
                if self.limits.hear(turn, data) {
                    if let Some(data) = &self.limits.now {
                        self.look.set(data.clone());
                        self.accounts.limits(&data.sources);
                    }
                }
            }
            Said::Accounts(view) => self.accounts.courses(view),
            Said::Server(turn, answer) => self.server.known(turn, answer, desk),
            Said::Served => self.server.ask(desk),
            Said::Chats(turn, allowed) => self.server.chats(turn, allowed),
            Said::Bot(turn, bot) => {
                if self.bot.takes(turn) {
                    self.faces.agents(bot.as_ref().map_or(&[], Bot::agents));
                }
            }
            Said::Folder(turn, answer) => self.faces.folder(turn, answer),
            Said::Dressed => self.faces.learn(desk),
            Said::Picked { id, image } => self.faces.picked(id, image, desk),
            Said::Pasted { id, picture } => self.faces.pasted(id, picture, desk),
            Said::Notes(turn, on) => _ = self.notes.hear(turn, on),
            Said::Bell(turn, on) => _ = self.bell.hear(turn, on),
            Said::Gauges(turn, on) => _ = self.gauges.hear(turn, on),
        }
        if let Some((at, _)) = self.led.filter(|(_, since)| cx.now - since < SETTLE) {
            desk.show(self.spot(at));
        }
    }

    /// Lista miejsc na YouTube Music.
    fn dress(&mut self) {
        let music = self.music.now.clone().unwrap_or_default();
        self.player.fill(music.places.iter().map(|place| item(&*place.id, &*place.name)).collect());
        self.player.set(&music.place);
    }

    fn chosen(&mut self, place: String, desk: &mut Desk) {
        if self.music.change(|music| music.place.clone_from(&place)) {
            send(desk, Act::MusicPlace(place));
        }
    }

    /// Element, do którego prowadzi zębatka.
    fn spot(&self, at: &str) -> Id {
        match at {
            "music" => "ustawienia muzyki".into(),
            "limits" => Id::from("wygląd limitów").of(0),
            "openbot" if self.joined() => self.server.spot(),
            "openbot" => "program OpenBot".into(),
            "notices" => "liczba na dzwonku".into(),
            _ => "karta widgetu".into(),
        }
    }
    /// Bez guzika do programu prowadzi się do połączenia z serwerem.
    fn joined(&self) -> bool {
        self.server.joined() || self.install.step("openbot", false).is_none() && self.install.state("openbot").is_none()
    }

    /* ---- strony ---- */

    fn music(&mut self, cx: &mut Cx, room: f32, called: bool) -> Vec<Node<Msg>> {
        let mut rows = Vec::new();
        let aeri = get(cx, &mut self.install, "pobierz Aeri".into(), "aeri", false, |stale| Msg::Install("aeri", stale));
        let (offered, some) = (aeri.is_some(), self.player.items().len());
        let shown = some >= 2 || offered || self.install.state("aeri").is_some();
        if shown {
            let about = match self.player.items() {
                [only] => { let name = &only.name; say!("Teraz: {name}", "Now: {name}") }
                _ => pick("Gdzie ma się otwierać", "Where it opens").into(),
            };
            let mut one = line("YouTube Music", SCREEN, "YouTube Music", about);
            if let Some(aeri) = aeri {
                one = one.control(aeri);
            }
            if some >= 2 {
                one = one.control(self.player.button(cx, "gdzie muzyka", Msg::Player));
            }
            if let Some(going) = self.install.progress(cx, "aeri", room - 59.0, 0.0, false) {
                one = one.foot(going);
            }
            rows.push(one);
        }
        let others = self.music.now.as_ref().map(|music| music.others);
        rows.push(line("inne aplikacje", Part::Music.icon(), pick("Inne aplikacje", "Other apps"), pick("Muzyka też z przeglądarek", "Music from browsers too")).aloud(pick("Pokazuj muzykę z innych aplikacji", "Show music from other apps")).switch(cx, others, Msg::Others));
        let spot = Id::from("ustawienia muzyki");
        let panel = bits::panel(cx, rows).margin(below());
        let mut all = vec![panel.id(spot).kids(bits::calling(cx, spot, called))];
        let shuffle = pick("Losowanie i powtarzanie włączysz w Aeri: Ustawienia › Połączenia › Stream Deck. Sterować nim mogą wtedy też inne programy.", "Shuffle and repeat need a switch in Aeri: Settings › Connections › Stream Deck. Other programs can then control the player too.");
        let hint = match self.player.value() {
            "aeri" => Some(format!("{} {shuffle}", pick("Do konta zalogujesz się w ustawieniach Aeri.", "Sign in to your account in the Aeri settings."))),
            "own" => Some(pick("Do konta Google zalogujesz się tylko w przeglądarce.", "Sign in to your Google account only in the browser.").into()),
            _ => None,
        };
        all.extend(hint.filter(|_| shown).map(|hint| small(&hint, 8.0)));
        if offered {
            all.push(small(pick("Aeri to lekki, darmowy odtwarzacz YouTube Music. Pobierzemy go z GitHuba jego autorów. Instalując go, zgadzasz się na warunki jego autorów.", "Aeri is a light, free YouTube Music player. It comes from its makers' GitHub. By installing it you accept the terms of its makers."), 8.0));
        }
        all
    }

    fn limits(&mut self, cx: &mut Cx, room: f32, called: bool) -> Vec<Node<Msg>> {
        let options = self.limits.now.as_ref().map(|data| data.options);
        let sample = self.look.sample(cx, room).map(Msg::Limits);
        let looks = self.look.looks(cx, room, options, called).map(Msg::Limits);
        // Dwie szpalty, a gdy na jedną wypada za mało, jedna pod drugą.
        let side = if room >= 708.0 { (room - 8.0) / 2.0 } else { room };
        let panel = self.look.panel(cx, options, called).map(Msg::Limits);
        let what = column([bits::title(pick("Co widać", "What is shown"), 6.0), panel]);
        let accounts = self.accounts.node(cx, &mut self.install, side).map(Msg::Accounts);
        let whose = column([bits::title(pick("Konta na pasku", "Accounts on the bar"), 6.0), accounts]);
        vec![sample, looks, bits::grid(room, 350.0, 8.0, true, false, vec![what, whose]).margin(below())]
    }

    fn meters(&mut self, cx: &mut Cx) -> Vec<Node<Msg>> {
        let names = [
            (pick("Procesor", "Processor"), pick("Jak mocno pracuje", "How hard it works")), (pick("Pamięć", "Memory"), pick("Ile jest zajęte", "How much is taken")), (pick("Dysk", "Disk"), pick("Ile jest zajęte", "How much is taken")),
            (pick("Temperatura procesora", "Processor temperature"), pick("Gdy da się ją odczytać", "When it can be read")), (pick("Temperatura karty", "Card temperature"), pick("Karta graficzna", "Graphics card")),
        ];
        let mut now = self.gauges.now;
        let on: [Option<bool>; 5] = std::array::from_fn(|at| now.as_mut().map(|now| *now.each()[at]));
        let rows = names.into_iter().enumerate().map(|(at, (name, about))| line(("zegar", GAUGES[at].0), GAUGES[at].1, name, about).switch(cx, on[at], Msg::Gauge(at))).collect();
        vec![settings(cx, pick("Które zegary widać", "Which gauges are shown"), rows)]
    }

    fn openbot(&mut self, cx: &mut Cx, desk: &Desk, room: f32, called: bool) -> Vec<Node<Msg>> {
        let mut all = Vec::new();
        let get = get(cx, &mut self.install, "pobierz OpenBota".into(), "openbot", false, |stale| Msg::Install("openbot", stale));
        let offered = get.is_some();
        if offered || self.install.state("openbot").is_some() {
            // Po instalacji widać jeszcze, że się udało.
            let about = if self.install.step("openbot", false) == Some(install::Offer::Install) { pick("Nie ma na tym komputerze", "Not on this computer") } else { pick("Jest na tym komputerze", "On this computer") };
            let mut one = line("program OpenBot", Part::Openbot.icon(), "OpenBot", about).called(called && !self.server.joined());
            if let Some(get) = get {
                one = one.control(get);
            }
            if let Some(going) = self.install.progress(cx, "openbot", room - 55.0, 0.0, false) {
                one = one.foot(going);
            }
            all.push(one.tile(cx));
        }
        if offered {
            all.push(small(install::terms(), 8.0));
        }
        let led = called && self.joined();
        all.push(under(pick("Agenci z serwera", "Agents from a server"), self.server.node(cx, room, led).map(Msg::Server)));
        if !self.server.joined() {
            all.push(small(how(), 7.0)); // z serwerem ustawienia tego komputera nic nie zmieniają
        }
        let notes = line("karteczki od agentów", NOTE, pick("Karteczki od agentów", "Notes from agents"), pick("Gdy agent odpowie, skończy pracę albo czeka na Ciebie", "When an agent answers, finishes or needs you")).switch(cx, self.notes.now, Msg::Notes);
        all.push(settings(cx, pick("Powiadomienia", "Notifications"), vec![notes]));
        if self.faces.some() {
            all.push(under(pick("Wygląd agentów", "How the agents look"), self.faces.node(cx, desk, room).map(Msg::Faces)));
        }
        all
    }

    fn notices(&mut self, cx: &mut Cx, called: bool) -> Vec<Node<Msg>> {
        let bell = line("liczba na dzwonku", NUMBER, pick("Liczba zamiast kropki", "A number instead of the dot"), pick("Ile powiadomień przyszło, odkąd ostatnio je oglądano", "How many have come since they were last looked at")).called(called).switch(cx, self.bell.now, Msg::Bell);
        let about = pick("Okienko otwiera też guzik w kalendarzu, także bez dzwonka. Treść powiadomień widać tylko w nim i Dockyard nigdzie jej nie zapisuje. Wyskakujące dymki dalej pokazuje Windows.", "The button in the calendar opens the pop-up too, even without the bell. Only the pop-up shows what notifications say, and Dockyard saves it nowhere. Windows still shows its own banners.");
        vec![settings(cx, pick("Na dzwonku", "On the bell"), vec![bell]), small(about, 7.0)]
    }
}

/// Grupa na stronie kafelka.
fn under(title: &str, inside: Node<Msg>) -> Node<Msg> {
    column([bits::title(title, 10.0), inside])
}
fn settings(cx: &mut Cx, title: &str, rows: Vec<bits::Line<Msg>>) -> Node<Msg> {
    under(title, bits::panel(cx, rows))
}

impl Section for Page {
    type Msg = Msg;

    fn start(&mut self, desk: &mut Desk, _: &mut Cx) {
        self.weather.ask(desk);
        self.server.ask(desk);
        self.faces.ask(desk);
        for what in [Ask::Music, Ask::Programs, Ask::Limits, Ask::Accounts, Ask::Bot, Ask::Notes, Ask::Bell, Ask::Gauges] {
            self.ask(what, desk);
        }
        // Program najpierw mówi, co wie, a dopiero potem szuka nowszego.
        send(desk, Act::CheckPrograms);
        send(desk, Act::CheckLimits);
    }
    fn stop(&mut self, _: &mut Desk, cx: &mut Cx) {
        self.weather.stop(cx);
        self.server.stop();
        self.faces.stop();
        self.accounts.away(None);
        self.player.shut();
    }

    fn answered(&mut self, act: &super::Act, good: bool, desk: &mut Desk) {
        let super::Act::Widgets(act) = act else { return };
        let again = |follow: &mut super::follow::Follow, what, desk: &mut Desk| {
            if let Some(turn) = follow.done() {
                send(desk, Act::Ask(what, turn));
            }
        };
        match act {
            Act::Weather(_) | Act::ShowPlace(_) => self.weather.done(desk),
            Act::Choose(_) => self.weather.chosen(good, desk),
            Act::MusicPlace(_) | Act::MusicOthers(_) => again(&mut self.music.follow, Ask::Music, desk),
            Act::Install { id, .. } if !good => self.install.refused(id, std::mem::take(&mut desk.note)),
            Act::Limits(_) => again(&mut self.limits.follow, Ask::Limits, desk),
            Act::ShowAccount { id, on } => self.accounts.shown(id, *on, good),
            Act::Forget(id) => self.accounts.forgot(id, good),
            Act::AddAccount(kind) => {
                self.accounts.started(kind, good);
                send(desk, Act::Ask(Ask::Accounts, 0));
            }
            Act::Connect { .. } | Act::Disconnect => self.server.answered(good, desk),
            Act::Notes(_) => again(&mut self.notes.follow, Ask::Notes, desk),
            Act::Bell(_) => again(&mut self.bell.follow, Ask::Bell, desk),
            Act::Gauge { .. } => again(&mut self.gauges.follow, Ask::Gauges, desk),
            Act::FolderPick | Act::FolderDrop => self.faces.settled(desk),
            _ => {}
        }
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        self.install.tick(cx);
        self.player.off = self.music.now.is_none();
        let (part, name) = TABS[self.pages.at()];
        let called = self.led.is_some_and(|(at, since)| at == name && cx.now - since < CALLED as f64);
        let card = desk.card(cx, part, Msg::Flip(part), Msg::Point(part, true), Msg::Point(part, false)).called(called && part == Part::Github).tile(cx);
        let mut page = vec![column([card]).id("karta widgetu")];
        page.extend(match part {
            Part::Weather => vec![self.weather.node(cx, desk, room).map(Msg::Weather)],
            Part::Music => self.music(cx, room, called),
            Part::Limits => self.limits(cx, room, called),
            Part::Meters => self.meters(cx),
            Part::Openbot => self.openbot(cx, desk, room, called),
            Part::Notices => self.notices(cx, called),
            _ => vec![small(pick("Konto, organizacje i przypięte repozytoria ustawisz w oknie GitHuba: kliknij widget, a potem powiększ okienko.", "The account, organizations and pinned repositories are set in the GitHub window: click the widget, then enlarge the pop-up."), 7.0)],
        });
        let tabs: Vec<_> = TABS.iter().map(|(part, _)| bits::Tab { name: part.name(), svg: part.icon(), on: desk.on(*part) }).collect();
        self.pages.node(cx, "widgety", room, &tabs, page, Msg::Tab, Msg::Hover)
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<super::Act> {
        match message {
            Msg::Tab(at) => self.pages.open(at),
            Msg::Hover(at) => desk.hot = at.map(|at| TABS[at].0),
            Msg::Flip(part) => desk.toggle(part),
            Msg::Point(part, inside) => desk.point(part, inside),
            Msg::Weather(message) => self.weather.update(message, desk, cx),
            Msg::Player(message) => {
                if let Some(place) = self.player.update(message, cx) {
                    self.chosen(place, desk);
                }
            }
            Msg::Others => {
                let on = !self.music.now.as_ref()?.others;
                self.music.change(|music| music.others = on);
                send(desk, Act::MusicOthers(on));
            }
            Msg::Install(id, stale) => self.fetch(id, stale, desk),
            Msg::Accounts(accounts::Msg::Install(id, stale)) => self.fetch(id, stale, desk),
            Msg::Limits(message) => self.look.update(message, &mut self.limits, desk),
            Msg::Accounts(message) => self.accounts.update(message, desk, cx),
            Msg::Gauge(at) => {
                let mut on = false;
                if self.gauges.change(|now| { let one = now.each().into_iter().nth(at).expect("zegar"); *one = !*one; on = *one }) {
                    send(desk, Act::Gauge { gauge: GAUGES[at].0, on });
                }
            }
            Msg::Server(message) => self.server.update(message, desk, cx),
            Msg::Notes => {
                let on = !self.notes.now?;
                self.notes.change(|now| *now = on);
                send(desk, Act::Notes(on));
            }
            Msg::Faces(message) => self.faces.update(message, desk, cx),
            Msg::Bell => {
                let on = !self.bell.now?;
                self.bell.change(|now| *now = on);
                send(desk, Act::Bell(on));
            }
        }
        None
    }

    fn over(&mut self, cx: &mut Cx, _: &mut Desk, room: Rect) -> Option<Node<Msg>> {
        self.player.list(cx, room, Msg::Player)
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let part = TABS[self.pages.at()].0;
        if part == Part::Music {
            let told = self.player.key(key, cx);
            if let Some(place) = told.picked {
                self.chosen(place, desk);
            }
            if told.used {
                return true;
            }
        }
        self.pages.key(key, cx) || part == Part::Weather && self.weather.key(key, cx) || part == Part::Openbot && self.faces.key(key, desk, cx)
    }
    fn focused(&mut self, id: Id, _: &mut Desk) {
        self.accounts.away(Some(id));
        self.server.away(Some(id));
    }

    fn lead(&mut self, at: &str, _: &mut Desk, cx: &mut Cx) -> Option<Id> {
        let tab = TABS.iter().position(|(_, name)| *name == at)?;
        self.pages.open(tab);
        // Klawiatura zaczyna od otwartej strony.
        cx.focus_unseen(Id::from("widgety").of(tab));
        self.led = Some((TABS[tab].1, cx.now));
        Some(self.spot(at))
    }
}

impl Page {
    fn fetch(&mut self, id: &str, stale: bool, desk: &mut Desk) {
        if self.install.state(id) != Some(install::State::Busy) {
            desk.note.clear();
            send(desk, Act::Install { id: id.into(), stale });
        }
    }
}

#[cfg(test)]
mod tests;

