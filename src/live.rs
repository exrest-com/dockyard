//! Rozmowa na żywo z OpenAI: przebieg jednej rozmowy, proces Codexa, okno `aura` i jego mikrofon.
//!
//! [`Session`] to czysta logika bez sprzętu: mówi, co zrobić ([`Do`]). Wykonuje to [`Link`] w wątku
//! głosu (patrz `voice.rs`). Dźwięk płynie wprost między stroną a OpenAI.

use crate::{
    agent::Agent,
    center,
    music::wish,
    voice::{tagged, Voice},
};
use codex::{Event, Live, Setup};
use serde::Serialize;
use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use webview2_com::{
    take_pwstr, Microsoft::Web::WebView2::Win32::*, PermissionRequestedEventHandler,
};
use webview2_core::{Interface, PWSTR};

/// Jedyne okno, które rozmawia: trzyma mikrofon i głośnik.
pub const WINDOW: &str = "aura";
/// Adres stron wbudowanych w program; tylko one dostają mikrofon.
const OURS: &str = "http://tauri.localhost";
/// Tyle czekamy na ofertę ze strony, a potem na połączenie (zimny Codex potrzebuje chwili).
const OFFER: Duration = Duration::from_secs(10);
const CONNECT: Duration = Duration::from_secs(30);
/// Po takiej ciszy z obu stron, bez pracy, rozmowa się kończy, a po tylu minutach w każdym razie.
const QUIET: Duration = Duration::from_secs(45);
const WHOLE: Duration = Duration::from_secs(30 * 60);
/// Tyle ponad zwykły limit dostaje ten, kto właśnie mówi. Ciągły szum to nie mowa bez końca.
const SPEECH: Duration = Duration::from_secs(20);
/// Tyle po skończonej pracy czekamy, aż asystent o niej opowie.
const TAIL: Duration = Duration::from_secs(5);
/// Tyle czekamy na odpowiedź bez pracy (np. na zdanie z telewizora model nie odpowiada).
const ANSWER: Duration = Duration::from_secs(8);
/// Żeby telewizor nie trzymał mikrofonu: tyle wypowiedzi z rzędu, na które asystent nic nie
/// odpowiedział, i tyle czasu bez kliknięcia i pracy.
const TURNS: u32 = 6;
const IDLE: Duration = Duration::from_secs(10 * 60);
/// Zapisy, które przychodzą tyle po „Stop”, to jeszcze to sprzed niego.
const STOPPED: Duration = Duration::from_secs(2);
/// „Stop” powiedziane w mowę asystenta przepisuje się, gdy on już zamilkł.
const OVER: Duration = Duration::from_secs(3);
/// Cisza po pożegnaniu, zanim się rozłączymy.
const GOODBYE: Duration = Duration::from_secs(2);
/// Tyle pamiętamy, czy da się rozmawiać.
const KNOWN: Duration = Duration::from_secs(5 * 60);
/// Teksty dla człowieka zależą od języka, więc są funkcjami, nie stałymi.
fn no_window() -> &'static str {
    words::pick("Okno rozmowy nie jest jeszcze gotowe. Spróbuj za chwilę.", "The conversation window is not ready yet. Try again in a moment.")
}

fn silent_page() -> &'static str {
    words::pick("Okno rozmowy nie odpowiada. Spróbuj jeszcze raz.", "The conversation window is not responding. Try again.")
}

fn no_link() -> &'static str {
    words::pick("Nie udało się połączyć z rozmową. Spróbuj jeszcze raz.", "Could not connect to the conversation. Try again.")
}

fn sign_in() -> &'static str {
    words::pick("Zaloguj się w programie Codex kontem ChatGPT.", "Sign in to Codex with your ChatGPT account.")
}

/// Czy trwa rozmowa zaczęta przez człowieka; tylko wtedy strona dostaje mikrofon.
static TALKING: AtomicBool = AtomicBool::new(false);
/// Numer tej rozmowy.
static CALL: AtomicU32 = AtomicU32::new(0);

/// Co zrobić z Codexem, oknem i rozmową pisaną. Liczba przy zdarzeniach strony to numer rozmowy.
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    /// Strona ma wziąć mikrofon (wyciszony) i złożyć ofertę.
    Open(u32),
    Offer(String),
    Answer(u32, String),
    /// Mikrofon strony: włączony albo wyciszony.
    Mic(bool),
    /// Ucisz głos asystenta do następnej odpowiedzi i cofnięcie tego.
    Hush,
    Unhush,
    /// Polecenie podane tekstem: napisane albo powiedziane, zanim OpenAI zaczęło słuchać.
    Write(String),
    Hint(String),
    /// Zadanie, które Dockyard wykonuje sam, z numerem rozmowy: argumenty narzędzia `dockyard`.
    Own(u32, String),
    Interrupt,
    HangUp,
    /// Strona ma zwolnić mikrofon i połączenie.
    Close,
    /// Człowiek zaczął nową wypowiedź, więc po „Stop” narzędzia znowu mogą działać.
    Listen,
    User(String),
    /// Wypowiedź przepisana dopiero po rozpoczęciu odpowiedzi: jej miejsce jest przed nią.
    Late(String),
    Caption(&'static str, String),
    /// Ciąg dalszy słów asystenta; `first`, gdy to ich początek, `fresh`, gdy to nowa odpowiedź.
    Said { delta: String, first: bool, fresh: bool },
    /// Przepisane słowa zmieniły się wstecz.
    Fix { old: String, new: String },
    Done(u64),
}

/// Co przyniósł upływ czasu.
#[derive(PartialEq, Debug)]
pub enum Expired {
    No,
    Turn(Vec<Do>),
    /// Zwykły koniec rozmowy.
    End,
    /// Koniec z powodu kłopotu.
    Dead(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    /// Czekamy na ofertę strony.
    Opening,
    Connecting,
    Ready,
}

/// Jedna rozmowa.
pub struct Session {
    number: u32,
    stage: Stage,
    began: Instant,
    offered: Instant,
    quiet: Instant,
    /// Słychać asystenta.
    pub speaking: bool,
    /// Trwa zadanie: Codexa (`helping`) albo nasze własne (tyle ich jest w `own`).
    pub working: bool,
    helping: bool,
    own: u32,
    /// OpenAI już słucha; wcześniej słucha ten komputer.
    pub remote: bool,
    /// Był już sygnał „słucham”.
    pub cued: bool,
    /// Pożegnanie w trakcie pracy: kończymy po jej podsumowaniu.
    parting: bool,
    pending: Option<String>,
    /// Wpisane, zanim OpenAI zaczęło słuchać: bez przejęcia idzie zwykłą drogą.
    typed: Vec<String>,
    /// Napisane przez nas; gdyby Codex to powtórzył, nie pokazujemy drugi raz.
    written: Option<String>,
    /// Trwa wypowiedź człowieka.
    hearing: bool,
    /// Mikrofon strony słyszy mowę.
    loud: bool,
    /// Człowieka było słychać, a zapisu jeszcze nie ma.
    unwritten: bool,
    /// Odpowiedź ruszyła przed zapisem tego, na co odpowiada.
    ahead: bool,
    /// Ta wypowiedź zdjęła już „Stop” albo nigdy go nie zdejmie, bo zaczęła się przed nim.
    heeded: bool,
    stale: bool,
    stopped: Option<Instant>,
    hushed: bool,
    /// Kiedy ostatnio mówił albo pracował.
    active: Option<Instant>,
    /// Wypowiedzi z rzędu bez odpowiedzi i od kiedy nie było kliknięcia ani pracy.
    turns: u32,
    anchor: Instant,
    /// Pokazana już część trwającej wypowiedzi asystenta.
    said: Option<String>,
    /// Od kiedy trwa praca nad ostatnią wypowiedzią człowieka, i kiedy ją domknąć, jeśli nic nie przyjdzie.
    turn: Option<Instant>,
    close_at: Option<Instant>,
    /// Praca się skończyła, a asystent jeszcze o niej nie opowiedział.
    summary: bool,
}

impl Session {
    pub fn new(now: Instant, command: Option<String>, number: u32) -> Self {
        Session {
            number,
            stage: Stage::Opening,
            began: now,
            offered: now,
            quiet: now,
            speaking: false,
            working: false,
            helping: false,
            own: 0,
            remote: false,
            cued: false,
            parting: false,
            pending: command,
            typed: Vec::new(),
            written: None,
            hearing: false,
            loud: false,
            unwritten: false,
            ahead: false,
            heeded: false,
            stale: false,
            stopped: None,
            hushed: false,
            active: None,
            turns: 0,
            anchor: now,
            said: None,
            turn: None,
            close_at: None,
            summary: false,
        }
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    /// Czy Codex dostał już ofertę, więc trzeba się rozłączyć.
    pub fn connected(&self) -> bool {
        self.stage != Stage::Opening
    }

    pub fn offer(&mut self, now: Instant, sdp: String) -> Vec<Do> {
        if self.stage != Stage::Opening {
            return vec![];
        }
        (self.stage, self.offered) = (Stage::Connecting, now);
        vec![Do::Offer(sdp)]
    }

    pub fn answer(&self, sdp: String) -> Vec<Do> {
        if self.stage == Stage::Opening {
            return vec![];
        }
        vec![Do::Answer(self.number, sdp)]
    }

    /// `false`, gdy to spóźnione albo powtórzone „połączono”. Mikrofon włącza dopiero [`Session::take_over`].
    pub fn ready(&mut self, now: Instant) -> bool {
        if self.stage != Stage::Connecting {
            return false;
        }
        (self.stage, self.quiet, self.anchor) = (Stage::Ready, now, now);
        true
    }

    /// OpenAI zaczyna słuchać i dostaje to, co padło wcześniej.
    pub fn take_over(&mut self, now: Instant) -> Vec<Do> {
        if self.stage != Stage::Ready || std::mem::replace(&mut self.remote, true) {
            return vec![];
        }
        self.quiet = now;
        let mut acts = vec![Do::Mic(true)];
        if let Some(text) = self.pending.take() {
            acts.extend(self.write(now, text));
        }
        acts
    }

    /// Odkłada polecenie, póki OpenAI nie słucha.
    pub fn queue(&mut self, text: String) -> Vec<Do> {
        let all = self.pending.take().map_or(text.clone(), |before| format!("{before} {text}"));
        self.pending = Some(all.clone());
        vec![Do::Caption("user", all)]
    }

    /// Czy czeka polecenie, którego OpenAI jeszcze nie dostało.
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Tekst wpisany w okno.
    pub fn type_in(&mut self, now: Instant, text: String) -> Vec<Do> {
        if !self.remote {
            self.typed.push(text.clone());
        }
        self.write(now, text)
    }

    /// Wpisane, które nigdy nie dotarło do OpenAI.
    pub fn take_typed(&mut self) -> Vec<String> {
        let typed = std::mem::take(&mut self.typed);
        if self.remote {
            return vec![];
        }
        typed
    }

    /// Polecenie od człowieka podane tekstem.
    pub fn write(&mut self, now: Instant, text: String) -> Vec<Do> {
        if !self.remote {
            return self.queue(text);
        }
        (self.written, self.turn, self.close_at) = (Some(text.clone()), Some(now), Some(now + ANSWER));
        (self.quiet, self.anchor, self.turns, self.unwritten, self.ahead) = (now, now, 0, false, false);
        vec![Do::Write(text)]
    }

    /// `hearing` to mowa w mikrofonie strony, `speaking` w głosie asystenta.
    pub fn sound(&mut self, now: Instant, speaking: bool, hearing: bool) {
        if self.speaking || speaking || self.working {
            self.active = Some(now);
        }
        if hearing && !self.loud {
            self.unwritten = true;
            // Słowa po odpowiedzi to już następna wypowiedź; w jej trakcie może to być tylko echo.
            self.ahead &= speaking || self.speaking;
        }
        (self.speaking, self.loud, self.quiet) = (speaking, hearing, now);
    }

    /// Czy „Stop” powiedziane teraz przerywa mówienie albo pracę, a nie kończy rozmowę.
    pub fn cuts_in(&self, now: Instant) -> bool {
        self.speaking || self.working || self.active.is_some_and(|at| now < at + OVER)
    }

    /// Czy jest praca, o której jeszcze trzeba opowiedzieć.
    pub fn pending_work(&self) -> bool {
        self.working || self.summary
    }

    pub fn parting(&self) -> bool {
        self.parting
    }

    /// Pożegnanie w trakcie pracy: mikrofon milknie, a rozmowa czeka na wynik.
    pub fn part(&mut self) -> Vec<Do> {
        self.parting = true;
        vec![Do::Mic(false)]
    }

    /// Kliknięcie: człowiek jest przy komputerze i chce dalej rozmawiać.
    pub fn nudge(&mut self, now: Instant) -> Vec<Do> {
        (self.turns, self.anchor, self.quiet) = (0, now, now);
        std::mem::take(&mut self.parting).then_some(Do::Mic(true)).into_iter().collect()
    }

    /// Zwraca też skończoną wypowiedź człowieka, żeby można było sprawdzić, co znaczy.
    pub fn heard(&mut self, now: Instant, text: String, done: bool) -> (Vec<Do>, Option<String>) {
        if text.trim().is_empty() {
            self.hearing &= !done;
            return (vec![], None);
        }
        self.quiet = now;
        if done && self.written.as_deref().is_some_and(|written| written.trim() == text.trim()) {
            (self.written, self.hearing) = (None, false);
            return (vec![], None);
        }
        if !self.hearing {
            (self.heeded, self.stale) = (false, false);
        }
        let mut acts = vec![];
        if !self.heeded && !self.stale && self.stopped.is_none_or(|at| now >= at + STOPPED) {
            self.heeded = true;
            acts.push(Do::Listen);
        }
        self.hearing = !done;
        self.unwritten = !done;
        if !done {
            acts.push(Do::Caption("user", text));
            return (acts, None);
        }
        if std::mem::take(&mut self.ahead) {
            acts.push(Do::Late(text.clone()));
        } else {
            (self.turn, self.summary) = (Some(now), false);
            self.close_at = (!self.working).then(|| now + ANSWER);
            self.turns += 1;
            acts.push(Do::User(text.clone()));
        }
        if self.heeded && !self.stale && std::mem::take(&mut self.hushed) {
            acts.push(Do::Unhush);
        }
        (acts, Some(text))
    }

    pub fn said(&mut self, now: Instant, text: String, done: bool) -> Vec<Do> {
        (self.quiet, self.summary, self.turns) = (now, false, 0);
        let first = self.said.is_none();
        let mut fresh = false;
        if first && self.turn.is_none() && (self.unwritten || self.hearing) {
            (self.turn, self.ahead, fresh) = (Some(now), true, true);
        }
        self.close_at = (!done && !self.working).then(|| now + ANSWER);
        // Po całej odpowiedzi dawny szum bez zapisu nic już nie zapowiada.
        self.unwritten &= !done;
        let mut shown = self.said.take().unwrap_or_default();
        let mut acts = vec![];
        match text.strip_prefix(shown.as_str()) {
            Some("") => {}
            Some(delta) => {
                acts.push(Do::Said { delta: delta.into(), first, fresh });
                shown.clone_from(&text);
            }
            // Poprawki w środku zdania czekają na jego koniec.
            None if done => acts.push(Do::Fix { old: shown.clone(), new: text.clone() }),
            None => {}
        }
        if !done {
            self.said = Some(shown);
            acts.push(Do::Caption("assistant", text));
        } else if !self.working {
            acts.extend(self.close(now));
        }
        acts
    }

    /// Codex zaczął albo skończył zadanie.
    pub fn work(&mut self, now: Instant, on: bool) {
        self.helping = on;
        self.toil(now);
    }

    /// Zadanie, które wykonujemy sami.
    pub fn own(&mut self, now: Instant, task: String) -> Vec<Do> {
        self.own += 1;
        self.toil(now);
        vec![Do::Own(self.number, task)]
    }

    /// Koniec własnego zadania; `told` to wynik dla asystenta, o ile nikt go nie zatrzymał.
    pub fn owned(&mut self, now: Instant, told: Option<String>) -> Vec<Do> {
        self.own = self.own.saturating_sub(1);
        self.toil(now);
        told.map(Do::Hint).into_iter().collect()
    }

    fn toil(&mut self, now: Instant) {
        let on = self.helping || self.own > 0;
        (self.working, self.quiet, self.anchor, self.active) = (on, now, now, Some(now));
        if on {
            (self.turns, self.close_at, self.summary) = (0, None, false);
        } else if self.turn.is_some() {
            (self.close_at, self.summary) = (Some(now + TAIL), true);
        }
    }

    fn close(&mut self, now: Instant) -> Option<Do> {
        (self.close_at, self.summary) = (None, false);
        let since = self.turn.take()?;
        Some(Do::Done(now.saturating_duration_since(since).as_millis() as u64))
    }

    /// Zatrzymuje zadanie i ucisza głos, rozmowa trwa. `spoken`: „stop” powiedziane głosem, więc
    /// jego zapis już mamy. Na spóźnione zapisy czekamy tylko, gdy coś było w drodze; inaczej
    /// polecenie powiedziane zaraz po kliknięciu by przepadło.
    pub fn interrupt(&mut self, now: Instant, spoken: bool) -> Vec<Do> {
        let flying = !spoken && (self.hearing || self.unwritten || self.loud);
        (self.quiet, self.stale, self.stopped, self.hushed) = (now, flying && self.hearing, flying.then_some(now), true);
        [Some(Do::Interrupt), Some(Do::Hush), self.close(now)].into_iter().flatten().collect()
    }

    /// „Nowa rozmowa”: starej nie ma już czego domykać.
    pub fn forget(&mut self) {
        self.turn = None;
    }

    pub fn end(mut self, now: Instant) -> Vec<Do> {
        let hang = self.connected().then_some(Do::HangUp);
        [self.close(now), hang, Some(Do::Close)].into_iter().flatten().collect()
    }

    fn limit(&self) -> Instant {
        let whole = self.began + WHOLE;
        match self.stage {
            Stage::Opening => self.began + OFFER,
            Stage::Connecting => self.offered + CONNECT,
            // Pół godziny jest nieprzekraczalne.
            Stage::Ready if self.working => whole,
            // W pół słowa nie kończymy, ale z ograniczonym zapasem.
            Stage::Ready if self.speaking || self.loud => (self.silent_limit() + SPEECH).min(whole),
            // Zapis w toku bez nowych słów liczy się tylko do zwykłej ciszy.
            Stage::Ready if self.hearing => (self.quiet + QUIET).min(whole),
            Stage::Ready => self.silent_limit().min(whole),
        }
    }

    /// Kiedy skończyć, gdyby nikt nie mówił.
    fn silent_limit(&self) -> Instant {
        if self.parting && self.turn.is_none() {
            return self.quiet + GOODBYE;
        }
        if self.turns >= TURNS && self.turn.is_none() {
            return self.quiet;
        }
        let grace = if self.turn.is_some() || self.unwritten { ANSWER } else { Duration::ZERO };
        (self.quiet + QUIET).min(self.anchor + IDLE + grace)
    }

    fn closing(&self) -> Option<Instant> {
        self.close_at.filter(|_| !self.speaking && !self.working)
    }

    pub fn deadline(&self) -> Instant {
        self.closing().map_or_else(|| self.limit(), |at| self.limit().min(at))
    }

    pub fn expire(&mut self, now: Instant) -> Expired {
        if self.limit() <= now {
            return match self.stage {
                Stage::Opening => Expired::Dead(silent_page()),
                Stage::Connecting => Expired::Dead(no_link()),
                Stage::Ready => Expired::End,
            };
        }
        if self.closing().is_some_and(|at| at <= now) {
            return Expired::Turn(self.close(now).into_iter().collect());
        }
        Expired::No
    }
}

/* ---- Codex i okno ---- */

/// Dlaczego Codex nie wystartował.
pub enum Start {
    /// Program jeszcze się uruchamia; warto spróbować za chwilę.
    NotYet(String),
    Failed(String),
}

/// Rozgrzany proces Codexa. Numer odróżnia obecny od już zwolnionego.
#[derive(Default)]
pub struct Link {
    process: Option<Live>,
    number: u64,
    /// Skrót poprzedniej rozmowy dla następnej, patrz `voice::Memory`.
    pub memory: String,
}

impl Link {
    pub fn running(&self) -> bool {
        self.process.is_some()
    }

    /// Czy zdarzenie z tym numerem pochodzi z obecnego procesu.
    pub fn current(&self, number: u64) -> bool {
        self.running() && self.number == number
    }

    pub fn start(
        &mut self,
        app: &AppHandle,
        voice: &str,
        sink: impl Fn(u64, Event) + Send + Sync + 'static,
    ) -> Result<(), Start> {
        let agent = app.try_state::<Arc<Agent>>().ok_or_else(|| Start::NotYet(no_window().into()))?;
        let key = agent.key().map_err(Start::NotYet)?;
        let exe = std::env::current_exe().map_err(|e| Start::Failed(e.to_string()))?;
        let dir = app.path().app_local_data_dir().map_err(|e| Start::Failed(e.to_string()))?.join("rozmowa");
        std::fs::create_dir_all(&dir).map_err(|e| Start::Failed(words::say!("Nie udało się przygotować rozmowy: {e}", "Could not prepare the conversation: {e}")))?;
        let setup = Setup { codex: None, exe, mcp_args: vec!["--mcp".into()], key, dir, voice: voice.into(), own: Box::new(wish::claim) };
        self.number += 1;
        let number = self.number;
        self.process = Some(Live::start(setup, Box::new(move |event| sink(number, event))).map_err(Start::Failed)?);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.process = None;
    }

    pub fn perform(&mut self, app: &AppHandle, act: Do) -> Result<(), String> {
        let agent = app.try_state::<Arc<Agent>>();
        let tell = |event| {
            let _ = app.emit_to(WINDOW, "live", event);
        };
        let process = self.process.as_ref();
        // Polecenie albo nowe słowa człowieka zdejmują „Stop”.
        let resume = || {
            agent.iter().for_each(|agent| agent.live_listen());
            process.iter().for_each(|live| live.resume());
        };
        match act {
            Do::Open(talk) => {
                // Zapisane przed utworzeniem okna, bo strona, która dopiero się wczyta, sama o to zapyta.
                CALL.store(talk, SeqCst);
                TALKING.store(true, SeqCst);
                crate::island::host_talk(app).map_err(|_| no_window())?;
                tell(json!({ "kind": "open", "talk": talk }));
            }
            Do::Close => {
                TALKING.store(false, SeqCst);
                let _ = agent.map(|agent| agent.renew());
                tell(json!({ "kind": "close" }));
            }
            Do::Answer(talk, sdp) => tell(json!({ "kind": "answer", "talk": talk, "sdp": sdp })),
            Do::Mic(on) => tell(json!({ "kind": "mic", "on": on })),
            Do::Hush => tell(json!({ "kind": "hush" })),
            Do::Unhush => tell(json!({ "kind": "unhush" })),
            Do::Offer(sdp) => process.ok_or(no_link())?.connect(&sdp, &self.memory)?,
            Do::Write(text) => {
                resume();
                agent.iter().for_each(|agent| agent.live_user(&text));
                process.ok_or(no_link())?.write(&text)?;
            }
            // Bez uwagi rozmowa toczy się dalej, więc błąd nie jest powodem, żeby ją kończyć.
            Do::Hint(text) => drop(process.map(|live| live.hint(&text))),
            // Trwa kilka sekund, a wątek głosu ma w tym czasie słuchać.
            Do::Own(talk, task) => {
                let (app, agent) = (app.clone(), agent.map(|agent| agent.inner().clone()));
                let number = agent.as_ref().map_or(0, |agent| agent.renew());
                thread::spawn(move || {
                    let told = agent.and_then(|agent| agent.own(number, &task));
                    app.state::<Voice>().owned(talk, told);
                });
            }
            Do::Interrupt => process.iter().for_each(|live| live.interrupt()),
            Do::HangUp => process.iter().for_each(|live| live.hang_up()),
            Do::Listen => resume(),
            Do::User(text) => agent.iter().for_each(|agent| agent.live_user(&text)),
            Do::Late(text) => agent.iter().for_each(|agent| agent.live_late(&text)),
            Do::Caption(who, text) => agent.iter().for_each(|agent| agent.live_caption(who, &text)),
            Do::Said { delta, first, fresh } => agent.iter().for_each(|agent| agent.live_said(&delta, first, fresh)),
            Do::Fix { old, new } => agent.iter().for_each(|agent| agent.live_fix(&old, &new)),
            Do::Done(ms) => agent.iter().for_each(|agent| agent.live_done(ms)),
        }
        Ok(())
    }
}

/* ---- mikrofon w oknie ---- */

/// Rozmowa, która zaczęła się, zanim strona zdążyła się wczytać.
#[tauri::command]
pub fn live_call() -> Option<u32> {
    talking().then(|| CALL.load(SeqCst))
}

/// Czy trwa rozmowa na żywo.
pub fn talking() -> bool {
    TALKING.load(SeqCst)
}

/// Mikrofon, tylko dla naszej strony i tylko w trakcie rozmowy.
fn permitted(microphone: bool, uri: &str, talking: bool) -> bool {
    let ours = uri.strip_prefix(OURS).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    microphone && ours && talking
}

/// Sam WebView2 pytałby okienkiem, którego w przepuszczającej kliknięcia poświacie nie widać.
/// Wołane tylko dla okna `aura`. Niczego nie zapamiętuje, więc każda prośba trafia tutaj.
pub fn guard_microphone(window: &WebviewWindow) -> tauri::Result<()> {
    window.with_webview(|webview| {
        let decide = PermissionRequestedEventHandler::create(Box::new(|_, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe {
                // Najpierw to, żeby także odmowa nie została na stałe.
                if let Ok(args) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    args.SetSavesInProfile(false)?;
                }
                let (mut kind, mut uri) = (COREWEBVIEW2_PERMISSION_KIND::default(), PWSTR::null());
                args.PermissionKind(&mut kind)?;
                args.Uri(&mut uri)?;
                let microphone = kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE;
                let allow = permitted(microphone, &take_pwstr(uri), TALKING.load(SeqCst));
                args.SetState(match allow {
                    true => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                    false => COREWEBVIEW2_PERMISSION_STATE_DENY,
                })
            }
        }));
        let mut token = 0;
        let added = unsafe { webview.controller().CoreWebView2().and_then(|core| core.add_PermissionRequested(&decide, &mut token)) };
        if let Err(e) = added {
            eprintln!("mikrofon rozmowy: {e}");
        }
    })
}

/* ---- czy da się rozmawiać ---- */

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Info {
    ready: bool,
    problem: Option<String>,
    login: bool,
    voices: Vec<String>,
}

impl Info {
    fn new(account: Result<codex::Account, String>) -> Self {
        match account {
            Ok(account) => Info {
                ready: account.signed_in,
                problem: (!account.signed_in).then(|| sign_in().into()),
                login: !account.signed_in,
                voices: account.voices,
            },
            Err(problem) => Info { ready: false, problem: Some(problem), login: false, voices: vec![] },
        }
    }
}

#[derive(Default)]
struct Known {
    info: Option<(Instant, Info)>,
    asking: bool,
}

#[derive(Default)]
pub struct Accounts(Mutex<Known>);

impl Accounts {
    fn known(&self) -> std::sync::MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Po kłopocie z logowaniem pytamy od nowa.
    pub fn forget(&self) {
        self.known().info = None;
    }
}

/// Zapamiętana odpowiedź od razu, a świeża w tle i zdarzeniem `voice-live`.
pub fn info(app: &AppHandle) -> Option<Info> {
    let accounts = app.state::<Accounts>();
    let mut known = accounts.known();
    let info = known.info.as_ref().map(|(_, info)| info.clone());
    let fresh = known.info.as_ref().is_some_and(|(at, _)| at.elapsed() < KNOWN);
    if !fresh && !std::mem::replace(&mut known.asking, true) {
        let app = app.clone();
        thread::spawn(move || {
            let info = Info::new(codex::account());
            let accounts = app.state::<Accounts>();
            *accounts.known() = Known { info: Some((Instant::now(), info.clone())), asking: false };
            center::tell(&app, tagged("voice-live", &info));
        });
    }
    info
}

/* ---- komendy strony ---- */

/// Co mówi strona okna `aura`.
#[derive(Debug)]
pub enum Page {
    Offer(String),
    Ready,
    Sound { speaking: bool, hearing: bool },
    Failed(String),
}

/// `talk` to numer rozmowy: spóźnione wieści z poprzedniej przepadają.
fn page(window: &WebviewWindow, talk: u32, page: Page) -> crate::Reply<()> {
    if window.label() != WINDOW {
        return Err(words::pick("To polecenie jest tylko dla okna rozmowy na żywo.", "This command is only for the live conversation window.").into());
    }
    window.state::<Voice>().page(talk, page);
    Ok(())
}

#[tauri::command]
pub fn live_offer(window: WebviewWindow, talk: u32, sdp: String) -> crate::Reply<()> {
    page(&window, talk, Page::Offer(sdp))
}

#[tauri::command]
pub fn live_ready(window: WebviewWindow, talk: u32) -> crate::Reply<()> {
    page(&window, talk, Page::Ready)
}

#[tauri::command]
pub fn live_sound(window: WebviewWindow, talk: u32, speaking: bool, hearing: bool) -> crate::Reply<()> {
    page(&window, talk, Page::Sound { speaking, hearing })
}

#[tauri::command]
pub fn live_failed(window: WebviewWindow, talk: u32, message: String) -> crate::Reply<()> {
    page(&window, talk, Page::Failed(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(command: Option<&str>) -> (Session, Instant) {
        let now = Instant::now();
        let mut session = Session::new(now, command.map(Into::into), 1);
        session.offer(now, "oferta".into());
        session.ready(now);
        session.take_over(now);
        (session, now)
    }

    fn after(now: Instant, seconds: u64) -> Instant {
        now + Duration::from_secs(seconds)
    }

    fn part(delta: &str, first: bool) -> Do {
        Do::Said { delta: delta.into(), first, fresh: false }
    }

    fn caption(text: &str) -> Do {
        Do::Caption("assistant", text.into())
    }

    #[test]
    fn connecting_goes_in_order_and_has_limits() {
        let now = Instant::now();
        let mut session = Session::new(now, Some("włącz muzykę".into()), 7);
        assert!(!session.ready(now), "bez oferty nie ma połączenia");
        assert_eq!(session.answer("o".into()), []);
        assert_eq!(session.expire(after(now, 9)), Expired::No);
        assert_eq!(session.expire(after(now, 10)), Expired::Dead(silent_page()));
        assert_eq!(session.offer(now, "oferta".into()), [Do::Offer("oferta".into())]);
        assert_eq!(session.offer(now, "druga".into()), []);
        assert_eq!(session.answer("o".into()), [Do::Answer(7, "o".into())]);
        assert_eq!(session.expire(after(now, 30)), Expired::Dead(no_link()));
        assert!(session.take_over(now).is_empty(), "jeszcze nie ma połączenia");
        assert!(session.ready(now));
        assert_eq!(session.queue("głośniej".into()), [Do::Caption("user", "włącz muzykę głośniej".into())]);
        assert_eq!(session.take_over(now), [Do::Mic(true), Do::Write("włącz muzykę głośniej".into())]);
        assert!(!session.ready(now) && session.take_over(now).is_empty());
        // Powtórzone przez Codexa nie pojawia się drugi raz.
        assert_eq!(session.heard(now, "włącz muzykę głośniej ".into(), true), (vec![], None));
    }

    #[test]
    fn silence_counts_only_without_speech_and_work() {
        let (mut session, now) = ready(None);
        assert_eq!(session.expire(after(now, 44)), Expired::No);
        assert_eq!(session.expire(after(now, 45)), Expired::End);
        session.sound(now, true, false);
        assert_eq!(session.expire(after(now, 64)), Expired::No);
        assert_eq!(session.expire(after(now, 65)), Expired::End, "dźwięk bez słów ma ograniczony zapas");
        session.sound(after(now, 100), false, false);
        session.work(after(now, 100), true);
        assert_eq!(session.expire(after(now, 500)), Expired::No);
        assert_eq!(session.expire(after(now, 30 * 60)), Expired::End, "pół godziny w każdym razie");
    }

    #[test]
    fn long_sentence_is_not_cut() {
        let (mut session, now) = ready(None);
        session.sound(now, false, true);
        // Zapis przychodzi po kawałku i przesuwa limit, więc długie zdanie nie urywa się.
        for seconds in (10..=100).step_by(10) {
            session.heard(after(now, seconds), "a potem jeszcze".into(), false);
            assert_eq!(session.expire(after(now, seconds)), Expired::No, "człowiek wciąż mówi");
        }
        session.sound(after(now, 100), false, false);
        assert_eq!(session.expire(after(now, 144)), Expired::No);
        assert_eq!(session.expire(after(now, 145)), Expired::End);

        // Sam dźwięk bez ani jednego słowa (szum) nie trzyma mikrofonu pół godziny.
        let (mut session, now) = ready(None);
        session.sound(now, false, true);
        assert_eq!(session.expire(after(now, 64)), Expired::No);
        assert_eq!(session.expire(after(now, 65)), Expired::End);

        // Zapis, który utknął w pół słowa, też nie.
        let (mut session, now) = ready(None);
        session.heard(now, "no i".into(), false);
        assert_eq!(session.expire(after(now, 44)), Expired::No);
        assert_eq!(session.expire(after(now, 45)), Expired::End);
    }

    #[test]
    fn television_does_not_keep_the_talk_open() {
        // Wypowiedzi, na które asystent nic nie odpowiada.
        let (mut session, now) = ready(None);
        for _ in 0..TURNS - 1 {
            session.heard(now, "a w Rzymie pada".into(), true);
            session.expire(after(now, 8));
        }
        assert_eq!(session.expire(after(now, 8)), Expired::No);
        session.nudge(now); // kliknięcie zeruje liczenie
        for _ in 0..TURNS {
            assert_eq!(session.expire(now), Expired::No);
            session.heard(now, "a w Rzymie pada".into(), true);
            session.expire(after(now, 8));
        }
        assert_eq!(session.expire(after(now, 8)), Expired::End);

        // Rozmowa, w której asystent odpowiada, to nie telewizor.
        let (mut session, now) = ready(None);
        for seconds in (0..570).step_by(30) {
            session.heard(after(now, seconds), "a w Rzymie?".into(), true);
            session.said(after(now, seconds), "Pada.".into(), true);
            assert_eq!(session.expire(after(now, seconds)), Expired::No, "{seconds}");
        }
        // Po dziesięciu minutach bez kliknięcia i pracy koniec, ale dopiero w ciszy.
        session.sound(after(now, 599), false, true);
        assert_eq!(session.expire(after(now, 620)), Expired::No, "ktoś mówi");
        session.sound(after(now, 620), false, false);
        session.heard(after(now, 620), "a jutro?".into(), false);
        assert_eq!(session.expire(after(now, 620)), Expired::No, "zapis w drodze");
        session.heard(after(now, 620), "a jutro?".into(), true);
        session.said(after(now, 621), "Też.".into(), true);
        assert_eq!(session.expire(after(now, 660)), Expired::End);

        let (mut session, now) = ready(None);
        session.work(after(now, 590), true);
        session.work(after(now, 595), false);
        session.sound(after(now, 595), false, false);
        assert_eq!(session.expire(after(now, 610)), Expired::No, "praca zaczyna liczyć od nowa");
    }

    #[test]
    fn click_then_a_short_command_is_not_lost() {
        let (mut session, now) = ready(None);
        session.sound(now, true, false);
        session.interrupt(now, false); // nic od człowieka nie było w drodze
        let (acts, _) = session.heard(after(now, 1), "włącz radio".into(), false);
        assert!(acts.contains(&Do::Listen), "{acts:?}");

        // Po „stop” powiedzianym głosem tak samo, choć mikrofon jeszcze je słyszy.
        let (mut session, now) = ready(None);
        session.sound(now, false, true);
        session.heard(now, "stop".into(), true);
        session.interrupt(now, true);
        let (acts, _) = session.heard(after(now, 1), "włącz radio".into(), true);
        assert!(acts.contains(&Do::Listen) && acts.contains(&Do::Unhush), "{acts:?}");

        // Kliknięcie, gdy człowiek mówi: to jeszcze sprzed niego.
        let (mut session, now) = ready(None);
        session.sound(now, false, true);
        session.interrupt(now, false);
        let (acts, _) = session.heard(after(now, 1), "i telewizor".into(), true);
        assert!(!acts.contains(&Do::Listen), "{acts:?}");
    }

    #[test]
    fn words_grow_and_the_turn_ends_once() {
        let (mut session, now) = ready(None);
        let (acts, last) = session.heard(now, "Która".into(), false);
        assert_eq!((acts, last), (vec![Do::Listen, Do::Caption("user", "Która".into())], None));
        let (acts, last) = session.heard(now, "Która godzina?".into(), true);
        assert_eq!(acts, [Do::User("Która godzina?".into())], "ta sama wypowiedź");
        assert_eq!(last.as_deref(), Some("Która godzina?"));

        assert_eq!(session.said(now, "Ósma".into(), false), [part("Ósma", true), caption("Ósma")]);
        assert_eq!(session.said(now, "Ósma rano.".into(), true), [part(" rano.", false), Do::Done(0)]);
        assert_eq!(session.said(now, "Coś jeszcze?".into(), true), [part("Coś jeszcze?", true)]);

        session.said(now, "Dzsiaj".into(), false);
        let fix = Do::Fix { old: "Dzsiaj".into(), new: "Dzisiaj pada.".into() };
        assert_eq!(session.said(now, "Dzisiaj pada.".into(), true), [fix]);
    }

    #[test]
    fn own_task_counts_as_work_until_it_is_done() {
        let (mut session, now) = ready(None);
        session.heard(now, "puść Abbę i otwórz Notatnik".into(), true);
        assert_eq!(session.own(now, "abba".into()), [Do::Own(session.number(), "abba".into())]);
        session.work(now, true);
        session.work(after(now, 1), false);
        assert!(session.working, "muzyka jeszcze się szuka");
        assert_eq!(session.owned(after(now, 2), Some("Playing: Abba".into())), [Do::Hint("Playing: Abba".into())]);
        assert!(!session.working && session.pending_work());
        // Zatrzymanego nikt nie opowiada.
        session.own(after(now, 3), "abba".into());
        assert_eq!(session.owned(after(now, 4), None), []);
        assert!(!session.working);
    }

    #[test]
    fn work_keeps_the_turn_open_until_it_is_told() {
        let (mut session, now) = ready(None);
        session.heard(now, "Znajdź lot".into(), true);
        session.work(now, true);
        assert!(!session.said(now, "Szukam.".into(), true).contains(&Do::Done(0)));
        session.work(now, false);
        assert_eq!(session.expire(after(now, 4)), Expired::No);
        assert_eq!(session.deadline(), after(now, 5));
        assert_eq!(session.expire(after(now, 5)), Expired::Turn(vec![Do::Done(5000)]));

        session.heard(now, "Jeszcze raz".into(), true);
        assert_eq!(session.interrupt(now, false), [Do::Interrupt, Do::Hush, Do::Done(0)]);
        assert_eq!(session.end(now), [Do::HangUp, Do::Close]);
        assert_eq!(Session::new(now, None, 1).end(now), [Do::Close], "nie ma się z czego rozłączać");
    }

    #[test]
    fn turn_without_an_answer_does_not_hang() {
        let (mut session, now) = ready(None);
        session.heard(now, "a w Rzymie pada".into(), true);
        assert_eq!(session.expire(after(now, 7)), Expired::No);
        assert_eq!(session.deadline(), after(now, 8));
        assert_eq!(session.expire(after(now, 8)), Expired::Turn(vec![Do::Done(8000)]));
    }

    #[test]
    fn late_words_go_before_the_answer_and_open_nothing() {
        let (mut session, now) = ready(None);
        session.sound(now, false, true);
        session.sound(now, false, false);
        let answer = Do::Said { delta: "Ósma.".into(), first: true, fresh: true };
        assert_eq!(session.said(now, "Ósma.".into(), true), [answer, Do::Done(0)]);
        let (acts, last) = session.heard(now, "Która godzina?".into(), true);
        assert_eq!(acts, [Do::Listen, Do::Late("Która godzina?".into())]);
        assert_eq!(last.as_deref(), Some("Która godzina?"));
        assert_eq!(session.expire(after(now, 9)), Expired::No);
        assert!(session.turn.is_none());

        // Następne zdanie, powiedziane po tamtej odpowiedzi, jest zwykłe.
        session.sound(now, false, true);
        let (acts, _) = session.heard(now, "A jutro?".into(), true);
        assert!(acts.contains(&Do::User("A jutro?".into())), "{acts:?}");
    }

    #[test]
    fn stop_is_not_undone_by_what_was_said_before_it() {
        let (mut session, now) = ready(None);
        session.heard(now, "Znajdź".into(), false);
        session.interrupt(now, false);
        let (acts, _) = session.heard(after(now, 5), "Znajdź lot".into(), true);
        assert!(!acts.contains(&Do::Listen) && !acts.contains(&Do::Unhush), "zaczęte przed Stop: {acts:?}");

        session.sound(after(now, 10), false, true); // coś właśnie leci do zapisu
        session.interrupt(after(now, 10), false);
        let (acts, _) = session.heard(after(now, 11), "i telewizor".into(), true);
        assert!(!acts.contains(&Do::Listen), "tuż po Stop: {acts:?}");
        let (acts, _) = session.heard(after(now, 13), "jednak szukaj".into(), true);
        assert_eq!(acts, [Do::Listen, Do::User("jednak szukaj".into()), Do::Unhush]);
    }

    #[test]
    fn stop_cuts_in_also_right_after_the_voice_fell_silent() {
        let (mut session, now) = ready(None);
        assert!(!session.cuts_in(now));
        session.sound(now, true, false);
        assert!(session.cuts_in(now));
        session.sound(after(now, 1), false, true);
        assert!(session.cuts_in(after(now, 2)), "przerwał jej w pół słowa");
        assert!(!session.cuts_in(after(now, 4)));
    }

    #[test]
    fn goodbye_during_work_waits_for_the_summary() {
        let (mut session, now) = ready(None);
        session.heard(now, "Znajdź lot".into(), true);
        session.work(now, true);
        session.heard(now, "Dziękuję.".into(), true);
        assert_eq!(session.part(), [Do::Mic(false)]);
        assert_eq!(session.expire(after(now, 200)), Expired::No);
        session.work(after(now, 200), false);
        assert_eq!(session.expire(after(now, 203)), Expired::No, "czeka na podsumowanie");
        session.sound(after(now, 203), true, false);
        session.said(after(now, 204), "Jest o ósmej.".into(), true);
        session.sound(after(now, 206), false, false);
        assert_eq!(session.expire(after(now, 207)), Expired::No);
        assert_eq!(session.expire(after(now, 208)), Expired::End);
        assert_eq!(session.nudge(now), [Do::Mic(true)]);
    }

    #[test]
    fn microphone_only_for_our_page_during_a_talk() {
        assert!(permitted(true, "http://tauri.localhost/", true));
        assert!(permitted(true, "http://tauri.localhost", true));
        assert!(!permitted(true, "http://tauri.localhost/", false));
        assert!(!permitted(false, "http://tauri.localhost/", true));
        for other in ["https://example.com/", "http://tauri.localhost.example.com/", ""] {
            assert!(!permitted(true, other, true), "{other}");
        }
    }

    #[test]
    fn page_gets_agreed_names() {
        let info = Info::new(Ok(codex::Account { signed_in: false, voices: vec!["marin".into()] }));
        assert_eq!(
            tagged("voice-live", &info),
            json!({ "kind": "voice-live", "ready": false, "problem": sign_in(), "login": true, "voices": ["marin"] })
        );
    }
}
