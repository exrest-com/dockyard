//! Rozmowa głosowa: kto mówi, rozpoznawanie mowy do pobrania, hasło i głos.

use super::{Act, Ask};
use crate::{
    center::{
        bits::{self, line, Line, Tone},
        desk::Desk,
        follow::Known,
    },
    choice::{self, item, Choice, Item},
    keys, theme,
};
use canvas::{
    field::{Field, Input, Style as Pen, Told},
    geom::{Edges, Rect},
    node::{blank, column, row, text, Id, Node, Place, Ring, Role},
    stage::{Cx, Key},
    text::Type,
};
use serde::{Deserialize, Serialize};
use words::{english, pick, say};

const LOAD: &str = r#"<path d="M10 3.5v8.7M6.4 8.8l3.6 3.6 3.6-3.6M4 16h12"/>"#;
const MIC: &str = r#"<rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/>"#;
const WORDS: &str = r#"<path d="M4.5 4.5h11A1.5 1.5 0 0 1 17 6v6a1.5 1.5 0 0 1-1.5 1.5H10l-3.5 3v-3h-2A1.5 1.5 0 0 1 3 12V6a1.5 1.5 0 0 1 1.5-1.5Z"/>"#;
const VOICE: &str = r#"<path d="M3 8v4h2.8L9.5 15V5L5.8 8ZM12.2 7.8a3.2 3.2 0 0 1 0 4.4M14.5 5.6a6.3 6.3 0 0 1 0 8.8"/>"#;
const LINES: &str = r#"<path d="M4 5.5h12M4 10h12M4 14.5h7"/>"#;

const DOWNLOAD: &str = "pobierz rozpoznawanie mowy";
const CANCEL: &str = "przerwij pobieranie mowy";
const REMOVE: &str = "usuń rozpoznawanie mowy";
const PHRASE: &str = "hasło asystenta";
const WAKE: &str = "reaguj na hasło";
const READ: &str = "czytaj na głos";
const LIVE: &str = "głos OpenAI";
const SPEAKER: &str = "głos Windows";
const GROUP: &str = "rozmowa głosowa";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    #[default]
    OpenAi,
    Local,
}

/// Ustawienia głosu (`Options` w src/voice.rs).
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub wake: bool,
    pub phrase: String,
    /// Nazwa głosu Windows; pusta oznacza domyślny.
    pub voice: String,
    pub rate: f64,
    pub read: bool,
    pub engine: Engine,
    /// Głos OpenAI; pusty oznacza domyślny.
    pub live_voice: String,
}

/// To, co mówi `voice_state`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Speech {
    pub options: Options,
    pub installed: bool,
    pub package: Package,
    pub voices: Vec<Speaker>,
    /// `None`, dopóki Codex nie odpowie.
    pub live: Option<Live>,
    pub loading: Option<Load>,
    pub problem: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Package {
    pub source: String,
    /// W bajtach, tak jak `disk`.
    pub download: u64,
    pub disk: u64,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Speaker {
    pub name: String,
    /// Na przykład `pl-PL`.
    pub language: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Live {
    pub ready: Option<bool>,
    pub problem: Option<String>,
    pub voices: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Load {
    /// `downloading`, `verifying` albo `unpacking`.
    pub stage: String,
    pub done: f64,
    pub total: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Engine(Engine),
    Download,
    Cancel,
    Remove,
    Wake,
    Read,
    Phrase(Input),
    Live(choice::Msg),
    Speaker(choice::Msg),
}

pub struct Voice {
    speech: Known<Speech>,
    /// Przyszła już odpowiedź, choćby odmowna, więc grupa ma swoją wysokość.
    heard: bool,
    /// To, co wysłaliśmy, to, co było przedtem, i czy zmieniało się hasło.
    sent: Vec<(Options, Options, bool)>,
    /// Kłopot pod grupą; zostaje też w notatce okna.
    pub failure: String,
    phrase: Field,
    /// Samo stanie w polu to jeszcze nie zmiana.
    typed: bool,
    wrong: String,
    voices: Choice,
    speakers: Choice,
    cancelling: bool,
    removing: bool,
    /// Ktoś przyszedł tu prosto z asystenta: klawiatura ma stanąć na początku grupy.
    called: bool,
}

impl Default for Voice {
    fn default() -> Self {
        let named = || Choice::new(pick("Głos asystenta", "Assistant's voice"));
        Voice {
            speech: Known::default(), heard: false, sent: Vec::new(), failure: String::new(), phrase: Field::new().named(PHRASE).most(60), typed: false, wrong: String::new(), voices: named(), speakers: named(), cancelling: false,
            removing: false, called: false,
        }
    }
}

fn tile(engine: Engine) -> Id {
    Id::from("silnik głosu").of(engine as usize)
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1e6).round())
}

/// Nazwa języka głosu Windows. Nieznany zostaje skrótem.
fn language(code: &str) -> &str {
    let code = code.split('-').next().unwrap_or_default();
    const ALL: [(&str, &str, &str); 44] = [
        ("ar", "arabski", "Arabic"), ("bg", "bułgarski", "Bulgarian"), ("ca", "kataloński", "Catalan"), ("cs", "czeski", "Czech"), ("cy", "walijski", "Welsh"), ("da", "duński", "Danish"), ("de", "niemiecki", "German"),
        ("el", "grecki", "Greek"), ("en", "angielski", "English"), ("es", "hiszpański", "Spanish"), ("et", "estoński", "Estonian"), ("eu", "baskijski", "Basque"), ("fi", "fiński", "Finnish"), ("fr", "francuski", "French"),
        ("ga", "irlandzki", "Irish"), ("gl", "galicyjski", "Galician"), ("he", "hebrajski", "Hebrew"), ("hi", "hindi", "Hindi"), ("hr", "chorwacki", "Croatian"), ("hu", "węgierski", "Hungarian"), ("id", "indonezyjski", "Indonesian"),
        ("is", "islandzki", "Icelandic"), ("it", "włoski", "Italian"), ("ja", "japoński", "Japanese"), ("ko", "koreański", "Korean"), ("lt", "litewski", "Lithuanian"), ("lv", "łotewski", "Latvian"), ("ms", "malajski", "Malay"),
        ("nb", "norweski (bokmål)", "Norwegian Bokmål"), ("nl", "niderlandzki", "Dutch"), ("pl", "polski", "Polish"), ("pt", "portugalski", "Portuguese"), ("ro", "rumuński", "Romanian"), ("ru", "rosyjski", "Russian"),
        ("sk", "słowacki", "Slovak"), ("sl", "słoweński", "Slovenian"), ("sr", "serbski", "Serbian"), ("sv", "szwedzki", "Swedish"), ("ta", "tamilski", "Tamil"), ("th", "tajski", "Thai"), ("tr", "turecki", "Turkish"),
        ("uk", "ukraiński", "Ukrainian"), ("vi", "wietnamski", "Vietnamese"), ("zh", "chiński", "Chinese"),
    ];
    ALL.iter().find(|(one, ..)| *one == code).map_or(code, |(_, polish, other)| if english() { other } else { polish })
}

/// Zapisany głos zostaje na liście także wtedy, gdy ten komputer go nie zna. Rozwiniętej listy bez potrzeby nie ruszamy.
fn fill(list: &mut Choice, mut all: Vec<Item>, now: &str) {
    if !all.iter().any(|one| one.value == now) {
        all.insert(0, item(now, pick("Domyślny", "Default")));
    }
    if list.items() != all {
        list.fill(all);
    }
    if list.value() != now {
        list.set(now);
    }
}

impl Voice {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.speech.follow.ask() {
            super::tell(desk, Act::Ask(Ask::Speech, turn));
        }
    }
    pub fn hear(&mut self, turn: u32, answer: Result<Speech, String>, desk: &mut Desk) {
        match answer {
            Ok(speech) => {
                if self.speech.hear(turn, Some(speech)) {
                    self.settle();
                    self.heard = true;
                }
            }
            Err(reason) => {
                self.fail(&reason, desk);
                self.heard = true;
            }
        }
    }
    /// Pole, listy i guziki idą za tym, co obowiązuje.
    fn settle(&mut self) {
        let Some(speech) = &self.speech.now else { return };
        if speech.loading.is_none() {
            self.cancelling = false;
        }
        if !self.typed && self.phrase.text() != speech.options.phrase {
            self.phrase.set(&speech.options.phrase);
        }
        let named = |voice: &String| {
            let mut letters = voice.chars();
            item(&**voice, letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default())
        };
        fill(&mut self.voices, speech.live.iter().flat_map(|live| &live.voices).map(named).collect(), &speech.options.live_voice);
        let named = |one: &Speaker| item(&*one.name, format!("{}, {}", one.name.strip_prefix("Microsoft ").unwrap_or(&one.name), language(&one.language)));
        fill(&mut self.speakers, speech.voices.iter().map(named).collect(), &speech.options.voice);
    }

    pub fn problem(&mut self, problem: Option<String>) {
        if let Some(speech) = &mut self.speech.now {
            speech.problem = problem;
        }
    }
    pub fn live(&mut self, live: Live) {
        if let Some(speech) = &mut self.speech.now {
            speech.live = Some(live);
            self.settle();
        }
    }
    pub fn load(&mut self, load: Load) {
        if let Some(speech) = &mut self.speech.now {
            speech.loading = Some(load);
        }
    }

    fn fail(&mut self, reason: &str, desk: &mut Desk) {
        if self.failure != reason {
            super::tell(desk, Act::Note { trouble: None, failure: Some(reason.into()) });
        }
        self.failure = reason.into();
    }
    /// Człowiek już przeczytał, co się nie udało.
    pub fn forgive(&mut self) {
        self.failure.clear();
        self.wrong.clear();
    }
    /// Nikt już nie patrzy.
    pub fn rest(&mut self, desk: &mut Desk) {
        self.save_phrase(desk);
        self.voices.shut();
        self.speakers.shut();
        self.called = false;
    }

    fn save(&mut self, change: impl FnOnce(&mut Options), phrase: bool, desk: &mut Desk) {
        let Some(before) = self.speech.now.as_ref().map(|speech| speech.options.clone()) else { return };
        self.speech.change(|speech| change(&mut speech.options));
        let next = self.speech.now.as_ref().map(|speech| speech.options.clone()).unwrap_or_default();
        self.sent.push((next.clone(), before, phrase));
        self.settle();
        self.fail("", desk);
        super::tell(desk, Act::Speech(next));
    }
    pub fn save_phrase(&mut self, desk: &mut Desk) {
        if !std::mem::take(&mut self.typed) {
            return;
        }
        let words = self.phrase.text().trim().to_owned();
        if self.speech.now.as_ref().is_some_and(|speech| speech.options.phrase != words) {
            self.save(|options| options.phrase = words, true, desk);
        } else {
            self.settle();
        }
    }

    pub fn answered(&mut self, act: &Act, reason: Option<String>, desk: &mut Desk) {
        let mut phrase = false;
        match act {
            Act::Speech(options) => {
                if let Some(at) = self.sent.iter().position(|(sent, ..)| sent == options) {
                    let (_, before, words) = self.sent.remove(at);
                    phrase = words;
                    if let Some(speech) = self.speech.now.as_mut().filter(|_| reason.is_some()) {
                        speech.options = before;
                    }
                }
                if phrase {
                    self.wrong = reason.clone().unwrap_or_default();
                }
                self.settle();
                if let Some(turn) = self.speech.follow.done() {
                    super::tell(desk, Act::Ask(Ask::Speech, turn));
                }
            }
            _ => {
                self.removing = false;
                self.ask(desk);
            }
        }
        if let Some(reason) = reason.filter(|_| !phrase) {
            self.fail(&reason, desk);
        }
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        match message {
            Msg::Engine(engine) => {
                if self.speech.now.as_ref().is_some_and(|speech| speech.options.engine != engine) {
                    self.save(|options| options.engine = engine, false, desk);
                }
            }
            Msg::Wake => self.save(|options| options.wake = !options.wake, false, desk),
            Msg::Read => self.save(|options| options.read = !options.read, false, desk),
            Msg::Live(message) => {
                if let Some(voice) = self.voices.update(message, cx) {
                    self.save(|options| options.live_voice = voice, false, desk);
                }
            }
            Msg::Speaker(message) => {
                if let Some(voice) = self.speakers.update(message, cx) {
                    self.save(|options| options.voice = voice, false, desk);
                }
            }
            Msg::Download => {
                self.fail("", desk);
                self.load(Load { stage: "downloading".into(), ..Load::default() });
                super::tell(desk, Act::Download);
            }
            Msg::Cancel => {
                self.cancelling = true;
                super::tell(desk, Act::CancelDownload);
            }
            Msg::Remove => {
                self.removing = true;
                self.fail("", desk);
                super::tell(desk, Act::Remove);
            }
            Msg::Phrase(input) => match self.phrase.take(input, cx) {
                Told::Changed => {
                    self.typed = true;
                    self.wrong.clear();
                }
                Told::Enter | Told::Blurred => self.save_phrase(desk),
                _ => {}
            },
        }
    }

    pub fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        for which in [true, false] {
            let told = if which { self.voices.key(key, cx) } else { self.speakers.key(key, cx) };
            if let Some(voice) = told.picked {
                self.save(|options| if which { options.live_voice = voice } else { options.voice = voice }, false, desk);
            }
            if told.used {
                return true;
            }
        }
        // Escape porzuca to, co wpisane.
        if matches!(key, Key::Down(keys::ESCAPE, _)) && cx.focused(PHRASE) && self.typed {
            self.typed = false;
            self.settle();
            return true;
        }
        false
    }
    pub fn choices(&self) -> Vec<(Id, Msg)> {
        [Engine::OpenAi, Engine::Local].into_iter().filter(|_| self.speech.now.is_some()).map(|engine| (tile(engine), Msg::Engine(engine))).collect()
    }
    /// Miejsce, do którego trzeba przewinąć. Pojawia się dopiero z odpowiedzią, bo wcześniej grupa zmieniłaby jeszcze wysokość.
    pub fn lead(&mut self) -> Id {
        self.called = true;
        GROUP.into()
    }
    pub fn over(&mut self, cx: &mut Cx, room: Rect) -> Option<Node<Msg>> {
        match self.voices.list(cx, room, Msg::Live) {
            Some(list) => Some(list),
            None => self.speakers.list(cx, room, Msg::Speaker),
        }
    }

    /* ---- obraz ---- */

    /// Wiersz z rozpoznawaniem mowy: stan, guzik i postęp na dolnej krawędzi.
    fn files(&self, cx: &mut Cx, speech: &Speech) -> Line<Msg> {
        let part = speech.loading.as_ref().map(|load| if load.total > 0.0 { (load.done / load.total).min(1.0) as f32 } else { 0.0 });
        let state = match (&speech.loading, part) {
            (Some(load), Some(part)) => {
                let stage = match &*load.stage {
                    "verifying" => pick("Sprawdzam pliki", "Checking files"),
                    "unpacking" => pick("Rozpakowuję", "Unpacking"),
                    _ => pick("Pobieram", "Downloading"),
                };
                format!("{stage} {}%", (100.0 * part).floor())
            }
            _ if speech.installed => pick("Pobrane, działa w całości na tym komputerze", "Downloaded, runs entirely on this computer").into(),
            _ => pick("Jeszcze niepobrane", "Not downloaded yet").into(),
        };
        let mut row = line("rozpoznawanie mowy", LOAD, pick("Rozpoznawanie mowy", "Speech recognition"), state).part(part);
        if speech.loading.is_some() {
            row = row.control(bits::button(cx, CANCEL, pick("Anuluj", "Cancel"), Tone::Quiet, (!self.cancelling).then_some(Msg::Cancel)));
        }
        if speech.installed {
            row = row.control(bits::button(cx, REMOVE, pick("Usuń pliki", "Delete files"), Tone::Quiet, (!self.removing).then_some(Msg::Remove)).tip(pick("Usuń pobrane pliki", "Delete the downloaded files")));
            return row;
        }
        if speech.loading.is_none() {
            row = row.control(bits::button(cx, DOWNLOAD, pick("Pobierz i włącz", "Download and turn on"), Tone::Main, Some(Msg::Download)));
        }
        let (from, download, disk) = (&speech.package.source, megabytes(speech.package.download), megabytes(speech.package.disk));
        let about = say!(
            "Do hasła i dyktowania potrzebne jest rozpoznawanie mowy, które działa w całości na tym komputerze. Pliki pochodzą z {from}: do pobrania jest {download}, a na czas instalacji potrzeba {disk} wolnego miejsca.",
            "The wake phrase and dictation need speech recognition that runs entirely on this computer. The files come from {from}: {download} to download, and {disk} of free space is needed during installation."
        );
        row.foot(text(about).font(11.5, 400).line(16.0).lines(0).ink(theme::now().muted).role(Role::Text, ""))
    }

    fn entry(&mut self, cx: &mut Cx) -> Line<Msg> {
        let (near, theme) = (cx.focused(PHRASE), theme::now());
        let pen = Pen { look: Type { size: 12.5, ..Type::default() }, faint: theme.muted, ..Pen::default() };
        let field = row([self.phrase.node(cx, &pen, Msg::Phrase).flex().ring(Ring::Off).role(Role::Input, pick("Hasło", "Wake phrase"))]).size(170.0, 30.0).pad(Edges::css(0.0, 11.0, 0.0, 11.0)).round(10.0).fill(theme.raised)
            .when(near, |node| node.kid(blank().round(12.0).edge(2.0, theme.focus).place(Place { l: Some(-2.0), t: Some(-2.0), r: Some(-2.0), b: Some(-2.0) })));
        let row = line("wiersz z hasłem", WORDS, pick("Hasło", "Wake phrase"), pick("Tym słowem zaczynasz rozmowę", "This word starts a conversation")).control(field);
        if self.wrong.is_empty() {
            return row;
        }
        row.foot(text(self.wrong.clone()).font(11.5, 400).line(16.0).lines(0).ink(theme.danger).role(Role::Text, ""))
    }

    pub fn node(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let speech = self.speech.now.clone();
        let engine = speech.as_ref().map(|speech| speech.options.engine);
        if self.heard && std::mem::take(&mut self.called) {
            cx.focus_unseen(tile(engine.unwrap_or_default()));
        }
        let shut = speech.as_ref().and_then(|speech| speech.live.as_ref()).filter(|live| live.ready == Some(false)).map(|live| live.problem.clone().unwrap_or_default());
        let mut choose = |engine_of: Engine, name: &str, about: &str| {
            let on = engine == Some(engine_of);
            line(tile(engine_of), "", name, about).choose(cx, on, on || engine.is_none(), engine.map(|_| Msg::Engine(engine_of)))
        };
        let live = choose(Engine::OpenAi, pick("OpenAI przez Codexa", "OpenAI via Codex"), shut.as_deref().unwrap_or(pick("Naturalny głos, rozmowa na żywo na Twoim koncie ChatGPT", "Natural voice, live talk on your ChatGPT account"))).fault(shut.is_some());
        let local = choose(Engine::Local, pick("Na tym komputerze", "On this computer"), pick("Prosty głos Windows, działa bez OpenAI", "Simple Windows voice, works without OpenAI"));
        let mut lines = vec![live, local];
        let mut tips = Vec::new();
        if let Some(speech) = &speech {
            let Options { wake, read, engine, .. } = speech.options;
            // Guzik albo pole, które właśnie zniknęło, oddaje klawiaturę następnemu.
            let shown = [
                (Id::from(CANCEL), speech.loading.is_some()), (REMOVE.into(), speech.installed), (DOWNLOAD.into(), !speech.installed && speech.loading.is_none()), (Id::from(WAKE).of("switch"), speech.installed),
                (PHRASE.into(), speech.installed), (LIVE.into(), engine == Engine::OpenAi), (SPEAKER.into(), engine == Engine::Local), (Id::from(READ).of("switch"), engine == Engine::Local),
            ];
            if shown.iter().any(|(id, there)| !there && cx.focused(*id)) {
                if let Some((id, _)) = shown.iter().find(|(_, there)| *there) {
                    cx.focus(*id);
                }
            }
            lines.push(self.files(cx, speech));
            if speech.installed {
                lines.push(line(WAKE, MIC, pick("Reaguj na hasło", "Respond to the wake phrase"), pick("Z włączonym hasłem mikrofon słucha cały czas", "With the wake phrase on, the microphone listens all the time")).switch(cx, Some(wake), Msg::Wake));
                lines.push(self.entry(cx));
            }
            let name = pick("Głos asystenta", "Assistant's voice");
            if engine == Engine::OpenAi {
                let list = self.voices.button(cx, LIVE, Msg::Live);
                lines.push(line("wiersz z głosem OpenAI", VOICE, name, pick("Jeden z głosów OpenAI", "One of the OpenAI voices")).control(list));
                tips.push(pick(
                    "W czasie rozmowy dźwięk z mikrofonu i treść okien, na których pracuje asystent, trafiają do OpenAI, a rozmowa zużywa limit Twojego planu ChatGPT.",
                    "During a conversation, sound from the microphone and what is in the windows the assistant works in go to OpenAI, and the conversation uses up the limit of your ChatGPT plan.",
                ));
            } else {
                let list = self.speakers.button(cx, SPEAKER, Msg::Speaker);
                lines.push(line("wiersz z głosem Windows", VOICE, name, pick("Jeden z głosów Windows", "One of the Windows voices")).control(list));
                let aloud = pick("Czytaj na głos odpowiedzi na pisane polecenia", "Read replies aloud to typed commands");
                lines.push(line(READ, LINES, pick("Czytaj na głos", "Read aloud"), pick("Odpowiedzi na pisane polecenia", "Replies to typed commands")).aloud(aloud).switch(cx, Some(read), Msg::Read));
                tips.push(pick("Nagrania zostają na tym komputerze, a do Claude trafia tylko tekst polecenia.", "Recordings stay on this computer, and only the text of the command goes to Claude."));
            }
        }
        tips.push(pick("Hasło i dyktowanie rozpoznaje ten komputer.", "This computer recognises the wake phrase and dictation."));
        let wrong = if self.failure.is_empty() { speech.and_then(|speech| speech.problem).unwrap_or_default() } else { self.failure.clone() };
        let wrong = (!wrong.is_empty()).then(|| bits::tip(&wrong).ink(theme.danger).role(Role::Text, ""));
        let group = column([bits::group(pick("Rozmowa głosowa", "Voice conversation"), bits::panel(cx, lines))]).kids(wrong).kids(tips.into_iter().map(bits::tip));
        if self.heard { group.id(GROUP) } else { group }
    }
}
