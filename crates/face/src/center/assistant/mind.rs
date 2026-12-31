//! Model asystenta i to, kiedy ma pytać o zgodę. Program zapisuje wszystko naraz, więc każda zmiana idzie w całości.

use super::{Act, Ask};
use crate::center::{
    bits::{self, line, Line},
    desk::Desk,
    follow::Known,
};
use canvas::{
    node::{Id, Node},
    stage::Cx,
};
use serde::{Deserialize, Serialize};
use words::pick;

const POINTER: &str = r#"<path d="m5 3.8 10.5 4.5-4.4 1.8-1.8 4.5Z"/>"#;

/// `options` z `agent_state`. O koncie program mówi osobno i `agent_set` go nie zmienia.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// `haiku`, `sonnet` albo `opus`.
    pub model: String,
    pub ask_first: bool,
    /// Nie pytaj o zwykłe rzeczy, które łatwo cofnąć.
    pub trust_basic: bool,
    /// Inne aplikacje podłączone przez MCP mogą sterować komputerem.
    pub allow_others: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    Model(&'static str),
    Consent(Consent),
    Others,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Consent {
    All,
    Serious,
    Never,
}

pub const GROUPS: [[Msg; 3]; 2] = [[Msg::Model("haiku"), Msg::Model("sonnet"), Msg::Model("opus")], [Msg::Consent(Consent::All), Msg::Consent(Consent::Serious), Msg::Consent(Consent::Never)]];

#[derive(Default)]
pub struct Mind {
    options: Known<Options>,
    /// To, co wysłaliśmy, i to, co było przedtem: po odmowie wraca.
    sent: Vec<(Options, Options)>,
}

impl Options {
    fn consent(&self) -> Consent {
        match (self.ask_first, self.trust_basic) {
            (false, _) => Consent::Never,
            (_, true) => Consent::Serious,
            _ => Consent::All,
        }
    }
    fn has(&self, what: Msg) -> bool {
        match what {
            Msg::Model(model) => self.model == model,
            Msg::Consent(consent) => self.consent() == consent,
            Msg::Others => self.allow_others,
        }
    }
}

fn tile(what: Msg) -> Id {
    match what {
        Msg::Model(model) => Id::from("model asystenta").of(model),
        Msg::Consent(consent) => Id::from("zgoda asystenta").of(consent as usize),
        Msg::Others => "zgoda dla innych aplikacji".into(),
    }
}

pub fn choices(all: &[Msg; 3]) -> Vec<(Id, Msg)> {
    all.iter().map(|one| (tile(*one), *one)).collect()
}

fn words(what: Msg) -> (&'static str, &'static str) {
    match what {
        Msg::Model("haiku") => (pick("Najszybszy", "Fastest"), pick("Do prostych poleceń", "For simple commands")),
        Msg::Model("sonnet") => (pick("Zrównoważony", "Balanced"), pick("Szybki, a radzi sobie z dłuższymi zadaniami", "Quick, and copes with longer tasks")),
        Msg::Model(_) => (pick("Najmądrzejszy", "Smartest"), pick("Do trudnych zadań, odpowiada wolniej", "For hard tasks, slower to reply")),
        Msg::Consent(Consent::All) => (
            pick("Częściej", "More often"),
            pick("Także przy otwarciu nieznanego pliku i wyrzuceniu do Kosza. Dźwięk, jasność i okna zmienia od razu", "Also when opening an unknown file and putting something in the Recycle Bin. Sound, brightness and windows change at once"),
        ),
        Msg::Consent(Consent::Serious) => (
            pick("Tylko przy poważnych rzeczach", "Only for serious things"),
            pick("Administrator, polecenia, instalowanie, hasła, zakupy, wysyłanie do ludzi i trwałe usuwanie", "Administrator, commands, installing, passwords, purchases, sending to people and permanent deletion"),
        ),
        Msg::Consent(Consent::Never) => (
            pick("Nigdy", "Never"),
            pick(
                "Bez pytania także wyśle, kupi i usunie na trwałe. O wyłączenie komputera, sieci albo programu i o pliki poza Twoimi folderami zapyta, ale nie wtedy, gdy klika i pisze w innych programach",
                "Without asking, it will also send, buy and delete permanently. It still asks about turning off the computer, the network or a program and about files outside your folders, but not when it clicks and types in other programs",
            ),
        ),
        Msg::Others => (pick("Pozwól innym aplikacjom Claude sterować komputerem", "Let other Claude apps control the computer"), pick("Bez tej zgody podłączone aplikacje nic tu nie zrobią", "Without this, connected apps cannot do anything here")),
    }
}

impl Mind {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.options.follow.ask() {
            super::tell(desk, Act::Ask(Ask::Options, turn));
        }
    }
    pub fn hear(&mut self, turn: u32, options: Option<Options>) {
        if options.is_some() {
            self.options.hear(turn, options); // bez odpowiedzi zostaje to, co było
        }
    }
    pub fn answered(&mut self, options: &Options, good: bool, desk: &mut Desk) {
        if let Some(at) = self.sent.iter().position(|(sent, _)| sent == options) {
            let (_, before) = self.sent.remove(at);
            if !good {
                self.options.now = Some(before); // przełącznik ma pokazywać to, co naprawdę obowiązuje
            }
        }
        if let Some(turn) = self.options.follow.done() {
            super::tell(desk, Act::Ask(Ask::Options, turn));
        }
    }

    pub fn update(&mut self, message: Msg) -> Option<Act> {
        let Some(before) = self.options.now.clone() else {
            return self.options.follow.ask().map(|turn| Act::Ask(Ask::Options, turn));
        };
        let mut next = before.clone();
        match message {
            Msg::Model(model) => next.model = model.into(),
            Msg::Consent(consent) => (next.ask_first, next.trust_basic) = (consent != Consent::Never, consent == Consent::Serious),
            Msg::Others => next.allow_others = !next.allow_others,
        }
        if before.has(message) && message != Msg::Others {
            return None;
        }
        self.options.change(|now| now.clone_from(&next));
        self.sent.push((next.clone(), before));
        Some(Act::Set(next))
    }

    pub fn node(&self, cx: &mut Cx) -> [Node<Msg>; 2] {
        let now = self.options.now.clone();
        let mut group = |title: &str, all: [Msg; 3]| {
            let known = now.as_ref().is_some_and(|now| all.iter().any(|one| now.has(*one)));
            let lines = all.iter().map(|one| {
                let ((name, about), on) = (words(*one), now.as_ref().is_some_and(|now| now.has(*one)));
                line(tile(*one), "", name, about).choose(cx, on, on || !known, Some(*one))
            }).collect();
            bits::group(title, bits::panel(cx, lines))
        };
        [group("Model", GROUPS[0]), group(pick("Kiedy asystent ma pytać o zgodę", "When the assistant should ask for permission"), GROUPS[1])]
    }
    /// Wiersz ze zgodą dla innych aplikacji; stoi w ich grupie.
    pub fn allow(&self, cx: &mut Cx) -> Line<super::Msg> {
        let (name, about) = words(Msg::Others);
        line(tile(Msg::Others), POINTER, name, about).switch(cx, self.options.now.as_ref().map(|now| now.allow_others), super::Msg::Mind(Msg::Others))
    }
}
