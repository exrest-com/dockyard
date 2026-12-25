//! Droga od próbek do zdarzeń, bez sprzętu: [`Ears`] tnie dźwięk na wypowiedzi w wątku
//! mikrofonu, [`understand`] przepisuje je w wątku rozpoznawania i decyduje, co z tego zgłosić.

use crate::{
    engine::{Detector, Recognizer, RATE, WINDOW},
    events::Events,
    level::{loudness, PER_SECOND},
    segment::{Segmenter, Step, ONSET},
    wake::{fold, Wake},
};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc, Mutex, MutexGuard,
};

/// Po tylu próbkach nowej mowy prosimy o kolejny tekst częściowy.
const PARTIAL_EVERY: usize = RATE as usize / 2;
/// Co tyle próbek zgłaszamy głośność.
const LEVEL_EVERY: usize = (RATE / PER_SECOND) as usize;
/// Wypowiedź zaczęta tak szybko po samym haśle powstała, zanim ktokolwiek zdążył zmienić tryb.
const FOLLOW: u64 = RATE as u64 * 3;
/// Po takiej ciszy przepisujemy z wyprzedzeniem, żeby po końcu wypowiedzi tekst już był.
const DRAFT: usize = RATE as usize / 4;
/// Tekst częściowy w rozmowie obejmuje tylko koniec: widać i tak ostatnie słowa, a przepisywanie
/// całej długiej wypowiedzi wstrzymywałoby wynik.
const PARTIAL_TAIL: usize = RATE as usize * 8;
/// Echo milknie chwilę po wstrzymaniu głosu. Tyle okien mowy po jej zgłoszeniu to już nie ono.
const OUTLAST: usize = 12;
/// Cichy mikrofon gubi wypowiedzi w wykrywaniu mowy, więc ono dostaje dźwięk wzmocniony
/// (najwyżej tyle razy). Rozpoznawanie radzi sobie z cichym i dostaje go bez zmian.
const GAIN: f32 = 20.0;
const PEAK: f32 = 0.3;
/// Zanik zapamiętanego szczytu na okno.
const DECAY: f32 = 0.995;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Mikrofon zamknięty; rozpoznawanie kończy to, co już nagrano.
    Off,
    /// Tylko wypowiedzi zaczynające się od hasła.
    Wake,
    /// Rozmowa: każda wypowiedź.
    Talk,
    /// Jak `Talk`, z tekstem częściowym w trakcie mówienia.
    Dictate,
    /// Asystent mówi: tylko hasło i „stop”, żeby nie słuchał sam siebie.
    Guard,
    /// Mówi w trakcie rozmowy i da się mu wejść w słowo: każda wypowiedź, z jej początkiem
    /// od razu. Czy to nie on sam, rozstrzyga odbiorca.
    Barge,
}

impl Mode {
    fn open(self) -> bool {
        matches!(self, Mode::Talk | Mode::Dictate | Mode::Barge)
    }

    fn end_ms(self) -> usize {
        match self {
            Mode::Guard => 400,
            _ => 700,
        }
    }

    /// Dłuższą wypowiedź tniemy. Ucięte polecenie znaczyłoby co innego, więc na nie czekamy najdłużej.
    fn max_ms(self) -> usize {
        match self {
            Mode::Talk | Mode::Barge => 60_000,
            _ => 20_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    /// Model wczytany; to, co powiedziano wcześniej, też zostanie przepisane.
    Ready,
    /// Mikrofon naprawdę otwarty albo zamknięty. `problem` mówi, dlaczego się nie otwiera;
    /// próby trwają dalej, a udana zgłasza się bez niego.
    Mic { open: bool, problem: Option<String> },
    /// Od 0 do 1, ok. 25 razy na sekundę, tylko w `Talk` i `Dictate`.
    Level { level: f32 },
    /// Początek i koniec mowy, tylko w `Talk`, `Dictate` i `Barge`.
    Speech { active: bool },
    /// W `Talk` i `Dictate`, w trakcie mówienia. Niczego nie uruchamia.
    Partial { text: String },
    /// `mode` to tryb, w którym wypowiedź się zaczęła. `wake` = zaczynała się od hasła: w `Wake`
    /// i `Talk` jest już odcięte, w `Dictate` i `Guard` tekst zostaje w całości.
    Text { text: String, wake: bool, mode: Mode },
    /// „Stop” powiedziane, gdy asystent mówił; `text` to cała wypowiedź.
    Stop { text: String },
    /// Wypowiedź zaczęta w `Barge`, także pusta. `rest` to reszta po haśle, jeśli od niego się
    /// zaczynała, a `long`: trwała na tyle po zgłoszeniu, że nie jest ogonem echa.
    Barge { text: String, rest: Option<String>, long: bool },
    /// Wszystko, co nagrano przed `flush`, jest już przepisane.
    Flushed,
    /// Rozpoznawanie nie działa i samo nie wróci.
    Error { message: String },
}

/// To, co zmienia się z zewnątrz w trakcie słuchania.
pub(crate) struct Control {
    pub mode: Mode,
    pub wake: Wake,
    /// Rośnie przy każdej zmianie.
    pub version: u64,
    /// Prośby o zakończenie trwającej wypowiedzi, z trybem, który wtedy obowiązywał.
    pub flush: Vec<Mode>,
}

pub(crate) type Shared = Arc<Mutex<Control>>;

pub(crate) fn lock(control: &Shared) -> MutexGuard<'_, Control> {
    control.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) enum Task {
    Job(Job),
    Flushed,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Whole,
    Partial,
    /// Całość przepisana z wyprzedzeniem, w trakcie ciszy.
    Draft,
}

pub(crate) struct Job {
    audio: Vec<f32>,
    /// Numer próbki, na której wypowiedź się skończyła.
    end: u64,
    mode: Mode,
    wake: Wake,
    kind: Kind,
    version: u64,
    /// Numer próbki z końcem mowy: ten sam w szkicu i w całości znaczy te same słowa.
    voiced: u64,
    long: bool,
    /// Zaczęta, gdy mówiliśmy, a skończona już w rozmowie: to może być odpowiedź człowieka.
    answered: bool,
}

impl Task {
    pub fn is_partial(&self) -> bool {
        matches!(self, Task::Job(job) if job.kind != Kind::Whole)
    }
}

pub(crate) struct Ears {
    detector: Box<dyn Detector>,
    segmenter: Segmenter,
    control: Shared,
    jobs: Sender<Task>,
    events: Events<Event>,
    /// Jeden tekst częściowy w kolejce naraz, żeby wolny model nie zostawał w tyle.
    partial_busy: Arc<AtomicBool>,
    mode: Mode,
    /// Tryb, w którym zaczęła się trwająca wypowiedź.
    begun: Mode,
    /// Czy zgłosiliśmy początek trwającej wypowiedzi.
    announced: bool,
    version: u64,
    /// Ile próbek już przeszło.
    clock: u64,
    pending: Vec<f32>,
    since_partial: usize,
    voiced: u64,
    /// Czy w tej ciszy poszedł już szkic.
    drafted: bool,
    /// Ostatni szczyt głośności, z zanikiem.
    peak: f32,
    energy: f32,
    measured: usize,
}

impl Ears {
    pub fn new(detector: Box<dyn Detector>, control: Shared, jobs: Sender<Task>, events: Events<Event>, partial_busy: Arc<AtomicBool>) -> Self {
        let (mode, version) = {
            let control = lock(&control);
            (control.mode, control.version)
        };
        Ears {
            detector,
            segmenter: Segmenter::default(),
            control,
            jobs,
            events,
            partial_busy,
            mode,
            begun: mode,
            announced: false,
            version,
            clock: 0,
            pending: Vec::new(),
            since_partial: 0,
            voiced: 0,
            drafted: false,
            peak: 0.0,
            energy: 0.0,
            measured: 0,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Przyjmuje zmiany z zewnątrz. Trwająca wypowiedź zostaje w całości i należy do trybu,
    /// w którym się zaczęła: jej ucięty kawałek mógłby znaczyć coś odwrotnego.
    pub fn sync(&mut self) {
        let (flush, mode, version, wake) = {
            let mut control = lock(&self.control);
            (std::mem::take(&mut control.flush), control.mode, control.version, control.wake.clone())
        };
        for flushed in flush {
            if flushed == self.begun {
                if let Some(audio) = self.segmenter.flush() {
                    self.finish(audio, wake.clone());
                }
            }
            let _ = self.jobs.send(Task::Flushed);
        }
        if version == self.version {
            return;
        }
        self.version = version;
        if mode != self.mode {
            // Nasz głos ucichł: skoro właśnie jest cisza, to, co dalej, nie może się skleić z jego echem.
            if (self.mode, mode, self.begun) == (Mode::Barge, Mode::Talk, Mode::Barge) && self.segmenter.silent() >= DRAFT {
                if let Some(audio) = self.segmenter.flush() {
                    self.finish(audio, wake);
                }
            }
            // Do pola nie może trafić nic sprzed kliknięcia, a bez mikrofonu zdania nikt nie dokończy.
            if matches!(mode, Mode::Dictate | Mode::Off) {
                self.abandon();
            }
            self.mode = mode;
            self.announce();
        }
    }

    fn announce(&mut self) {
        // Zdanie zaczęte, zanim mogliśmy wejść w słowo, nie wstrzymuje głosu: nie ma czym go rozstrzygnąć.
        let ours = self.mode != Mode::Barge || self.begun == Mode::Barge;
        if self.mode.open() && ours && !self.announced && self.segmenter.current().is_some() {
            self.announced = true;
            self.events.send(Event::Speech { active: true });
        }
    }

    fn denounce(&mut self) {
        if std::mem::take(&mut self.announced) {
            self.events.send(Event::Speech { active: false });
        }
    }

    /// Po przerwie w dźwięku (np. inny mikrofon) stary początek wypowiedzi nic nie znaczy.
    pub fn abandon(&mut self) {
        self.denounce();
        self.clock += FOLLOW + 1;
        self.segmenter.reset();
        self.detector.reset();
        self.pending.clear();
        self.since_partial = 0;
        self.peak = 0.0;
    }

    pub fn feed(&mut self, samples: &[f32]) {
        self.sync();
        if matches!(self.mode, Mode::Talk | Mode::Dictate) {
            self.measure(samples);
        }
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() / WINDOW * WINDOW;
        let mut pending = std::mem::take(&mut self.pending);
        for window in pending[..whole].as_chunks::<WINDOW>().0 {
            self.window(window);
        }
        pending.drain(..whole);
        self.pending = pending;
    }

    fn window(&mut self, window: &[f32]) {
        let loudest = window.iter().fold(0.0f32, |loudest, sample| loudest.max(sample.abs()));
        self.peak = loudest.max(self.peak * DECAY);
        let gain = (PEAK / self.peak.max(1e-6)).clamp(1.0, GAIN);
        let mut boosted = [0.0; WINDOW];
        boosted.iter_mut().zip(window).for_each(|(to, from)| *to = from * gain);
        let speech = self.detector.speech(&boosted);
        self.clock += WINDOW as u64;
        if speech {
            self.voiced = self.clock;
            self.drafted = false;
        }
        if self.segmenter.current().is_none() {
            self.begun = self.mode;
        }
        match self.segmenter.push(window, speech, self.begun.end_ms(), self.begun.max_ms()) {
            Step::Started => {
                self.since_partial = 0;
                self.drafted = false;
                self.announce();
            }
            Step::Ended(audio) => {
                let wake = lock(&self.control).wake.clone();
                self.finish(audio, wake);
            }
            Step::Nothing => {
                self.draft();
                self.partial();
            }
        }
    }

    fn finish(&mut self, audio: Vec<f32>, wake: Wake) {
        self.denounce();
        // Pustą w `Barge` też oddajemy: ktoś czeka, czy ma mówić dalej.
        if !audio.is_empty() || self.begun == Mode::Barge {
            self.job(audio, wake, Kind::Whole);
        }
    }

    fn draft(&mut self) {
        let silent = self.segmenter.silent();
        if !matches!(self.begun, Mode::Talk | Mode::Barge) || self.drafted || silent < DRAFT {
            return;
        }
        let Some(current) = self.segmenter.current() else { return };
        if self.partial_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        self.drafted = true;
        // Dopełniony ciszą do długości, jaką będzie miała całość.
        let mut audio = current.to_vec();
        audio.resize(audio.len() + (self.begun.end_ms() * RATE as usize / 1000).saturating_sub(silent), 0.0);
        let wake = lock(&self.control).wake.clone();
        self.job(audio, wake, Kind::Draft);
    }

    fn partial(&mut self) {
        // W rozmowie w ciszy nic nowego nie przybywa, a kolejka ma być wolna dla szkicu.
        let wanted = self.begun == Mode::Dictate || self.begun == Mode::Talk && self.segmenter.silent() == 0;
        if !wanted || self.segmenter.current().is_none() {
            return;
        }
        self.since_partial += WINDOW;
        if self.since_partial < PARTIAL_EVERY || self.partial_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        self.since_partial = 0;
        let audio = self.segmenter.current().unwrap_or_default();
        let tail = if self.begun == Mode::Talk { audio.len().saturating_sub(PARTIAL_TAIL) } else { 0 };
        let audio = audio[tail..].to_vec();
        let wake = lock(&self.control).wake.clone();
        self.job(audio, wake, Kind::Partial);
    }

    fn job(&self, audio: Vec<f32>, wake: Wake, kind: Kind) {
        let answered = self.begun == Mode::Guard && self.mode == Mode::Talk;
        let long = kind == Kind::Whole && self.segmenter.spoken() >= ONSET + OUTLAST;
        let job = Job { audio, end: self.clock, mode: self.begun, wake, kind, version: self.version, voiced: self.voiced, long, answered };
        let _ = self.jobs.send(Task::Job(job));
    }

    fn measure(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.energy += sample * sample;
            self.measured += 1;
            if self.measured == LEVEL_EVERY {
                self.events.send(Event::Level { level: loudness(self.energy, LEVEL_EVERY) });
                self.energy = 0.0;
                self.measured = 0;
            }
        }
    }
}

/// Wątek rozpoznawania: co z wypowiedzi zgłosić.
#[derive(Default)]
pub(crate) struct Understanding {
    /// Koniec samego hasła albo tego, co padło zaraz po nim.
    called: Option<u64>,
    /// Tekst przepisany z wyprzedzeniem i której wypowiedzi.
    draft: Option<(u64, String)>,
}

impl Understanding {
    pub fn take(&mut self, recognizer: &mut dyn Recognizer, task: Task, control: &Shared) -> Option<Event> {
        let Task::Job(Job { audio, end, mode, wake, kind, version, voiced, long, answered }) = task else {
            return Some(Event::Flushed);
        };
        if kind == Kind::Draft {
            self.draft = Some((voiced, recognizer.transcribe(&audio)));
            return None;
        }
        if kind == Kind::Partial {
            // Spóźniony tekst częściowy po zmianie trybu tylko by przeszkadzał.
            let current = || lock(control).version == version;
            if !current() {
                return None;
            }
            let mut text = recognizer.transcribe(&audio).trim().to_string();
            if mode == Mode::Talk {
                if let Some(found) = wake.find(&text) {
                    text = found.rest.into();
                }
            }
            return (!text.is_empty() && current()).then_some(Event::Partial { text });
        }
        let draft = self.draft.take().filter(|(of, _)| *of == voiced && !audio.is_empty()).map(|(_, text)| text);
        if mode == Mode::Barge {
            let text = draft.unwrap_or_else(|| if audio.is_empty() { String::new() } else { recognizer.transcribe(&audio) });
            let text = text.trim().to_string();
            let rest = wake.find(&text).map(|found| found.rest.to_string());
            return Some(match stops(rest.as_deref().unwrap_or(&text)) {
                true => Event::Stop { text },
                false => Event::Barge { text, rest, long },
            });
        }
        // Po „hej pizza” człowiek mówi dalej, zanim je przepiszemy, a więc jeszcze w trybie `Wake`.
        let since = self.called.take().filter(|_| mode == Mode::Wake);
        let follows = since.is_some_and(|called| end.saturating_sub(audio.len() as u64) <= called + FOLLOW);
        // Pół sekundy więcej, bo przed mową jest jeszcze zapas z segmentacji.
        let peek = ((wake.seconds() + 0.5) * RATE as f32) as usize;
        if !mode.open() && !follows && !answered && audio.len() > peek + peek / 3 {
            // Cudze rozmowy i telewizor kończą się na przepisaniu samego początku.
            wake.find(&recognizer.transcribe(&audio[..peek]))?;
        }
        let text = draft.unwrap_or_else(|| recognizer.transcribe(&audio));
        let event = interpret(mode, &wake, text.trim());
        // Kto odpowiada od razu po naszym ostatnim słowie, zaczyna jeszcze w trybie `Guard`.
        // Czy to nie nasz własny głos, sprawdza odbiorca po treści.
        if event.is_none() && answered && !text.trim().is_empty() {
            return Some(Event::Text { text: text.trim().into(), wake: false, mode });
        }
        if event.is_none() && follows && !text.trim().is_empty() {
            self.called = Some(end);
            return Some(Event::Text { text: text.trim().into(), wake: false, mode: Mode::Talk });
        }
        if matches!(&event, Some(Event::Text { text, wake: true, mode: Mode::Wake }) if text.is_empty()) {
            self.called = Some(end);
        }
        event
    }
}

fn interpret(mode: Mode, wake: &Wake, text: &str) -> Option<Event> {
    if text.is_empty() {
        return None;
    }
    let found = wake.find(text);
    let whole = |wake| Event::Text { text: text.into(), wake, mode };
    match mode {
        Mode::Off | Mode::Barge => None,
        Mode::Dictate => Some(whole(found.is_some())),
        Mode::Talk | Mode::Wake => match found {
            Some(found) => Some(Event::Text { text: found.rest.into(), wake: true, mode }),
            None => (mode == Mode::Talk).then(|| whole(false)),
        },
        Mode::Guard => match found {
            Some(found) if stops(found.rest) => Some(Event::Stop { text: text.into() }),
            Some(_) => Some(whole(true)),
            None => stops(text).then(|| Event::Stop { text: text.into() }),
        },
    }
}

/// Sama prośba o ciszę, ewentualnie powtórzona; zdanie z takim słowem to nie to.
fn stops(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| fold(word).into_iter().collect())
        .collect();
    !words.is_empty() && words.len() <= 3 && words.iter().all(|word| ["stop", "ciho", "przestan"].contains(&word.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::mpsc::{channel, Receiver},
        time::Duration,
    };

    /// Mowa = próbki różne od zera.
    struct Loud;

    impl Detector for Loud {
        fn speech(&mut self, window: &[f32]) -> bool {
            window[0] != 0.0
        }
        fn reset(&mut self) {}
    }

    struct Script(Vec<&'static str>, Vec<usize>);

    impl Recognizer for Script {
        fn transcribe(&mut self, samples: &[f32]) -> String {
            self.1.push(samples.len());
            if self.0.is_empty() { String::new() } else { self.0.remove(0).into() }
        }
    }

    struct Bench {
        ears: Ears,
        control: Shared,
        jobs: Receiver<Task>,
        understanding: Understanding,
        events: Receiver<Event>,
        busy: Arc<AtomicBool>,
    }

    fn bench(mode: Mode) -> Bench {
        let wake = Wake::new("hej pizza").unwrap();
        let control = Arc::new(Mutex::new(Control { mode, wake, version: 0, flush: Vec::new() }));
        let (jobs_tx, jobs) = channel();
        let (events_tx, events) = channel();
        let events_tx = Mutex::new(events_tx);
        let sink = Events::new(Box::new(move |event| {
            let _ = events_tx.lock().unwrap().send(event);
        }));
        let busy = Arc::new(AtomicBool::new(false));
        let ears = Ears::new(Box::new(Loud), control.clone(), jobs_tx, sink, busy.clone());
        Bench { ears, control, jobs, understanding: Default::default(), events, busy }
    }

    impl Bench {
        fn say(&mut self, seconds: f32) {
            self.ears.feed(&vec![0.5; (seconds * RATE as f32) as usize]);
        }
        fn hush(&mut self) {
            self.ears.feed(&vec![0.0; RATE as usize]);
        }
        fn mode(&mut self, mode: Mode) {
            let mut control = lock(&self.control);
            control.mode = mode;
            control.version += 1;
        }
        /// Ile całych wypowiedzi czeka na przepisanie.
        fn finished(&self) -> usize {
            self.jobs.try_iter().filter(|task| !task.is_partial()).count()
        }
        fn events(&self) -> Vec<Event> {
            std::iter::from_fn(|| self.events.recv_timeout(Duration::from_millis(100)).ok()).collect()
        }
        fn understood(&mut self, script: &[&'static str]) -> (Vec<Event>, Vec<usize>) {
            let mut recognizer = Script(script.to_vec(), Vec::new());
            let Bench { jobs, understanding, control, .. } = self;
            let found = jobs.try_iter().filter_map(|task| understanding.take(&mut recognizer, task, control)).collect();
            (found, recognizer.1)
        }
    }

    fn text(text: &str, wake: bool, mode: Mode) -> Event {
        Event::Text { text: text.into(), wake, mode }
    }

    fn stop(text: &str) -> Event {
        Event::Stop { text: text.into() }
    }

    #[test]
    fn waiting_for_the_phrase_stays_silent() {
        let mut bench = bench(Mode::Wake);
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["Zamówmy pizzę."]).0, []);
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["Hej pizza, włącz muzykę"]).0, [text("włącz muzykę", true, Mode::Wake)]);
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["Hej pizza."]).0, [text("", true, Mode::Wake)]);
        assert_eq!(bench.events(), [], "bez poziomu i bez początku mowy");
    }

    #[test]
    fn long_speech_without_the_phrase_is_only_peeked() {
        let mut bench = bench(Mode::Wake);
        bench.say(10.0);
        bench.hush();
        let (found, heard) = bench.understood(&["a w wiadomościach mówili"]);
        assert_eq!((found, heard), (vec![], vec![RATE as usize * 5 / 2]));
        bench.say(10.0);
        bench.hush();
        let (found, heard) = bench.understood(&["Hej pizza, znajdź", "Hej pizza, znajdź lot do Rzymu"]);
        assert_eq!((found, heard.len()), (vec![text("znajdź lot do Rzymu", true, Mode::Wake)], 2));
    }

    #[test]
    fn conversation_reports_speech_and_every_utterance() {
        let mut bench = bench(Mode::Talk);
        bench.say(1.0);
        bench.hush();
        let events = bench.events();
        assert!(events.contains(&Event::Speech { active: true }));
        assert!(events.contains(&Event::Speech { active: false }));
        let levels = events.iter().filter(|event| matches!(event, Event::Level { .. })).count();
        assert_eq!(levels, 50);
        let heard = [Event::Partial { text: "Która".into() }, text("Która godzina?", false, Mode::Talk)];
        assert_eq!(bench.understood(&["Która", "Która godzina?"]).0, heard);
    }

    #[test]
    fn guard_hears_only_the_phrase_and_stop() {
        let mut bench = bench(Mode::Guard);
        for _ in 0..5 {
            bench.say(1.0);
            bench.hush();
        }
        let (found, _) = bench.understood(&["Oto twoja prognoza, nie przestanie padać.", "Stop!", "Cicho, cicho.", "Hej pizza, przestań", "Hej pizza, a jutro?"]);
        let whole = text("Hej pizza, a jutro?", true, Mode::Guard);
        assert_eq!(found, [stop("Stop!"), stop("Cicho, cicho."), stop("Hej pizza, przestań"), whole]);
    }

    #[test]
    fn answer_begun_over_our_last_words_is_not_lost() {
        let mut bench = bench(Mode::Guard);
        bench.say(3.0); // dłuższe niż samo hasło
        bench.mode(Mode::Talk);
        bench.say(0.5);
        bench.hush();
        assert_eq!(bench.understood(&["Tak, poproszę."]).0, [text("Tak, poproszę.", false, Mode::Guard)]);
    }

    #[test]
    fn dictation_gives_partials_one_at_a_time() {
        let mut bench = bench(Mode::Dictate);
        bench.say(2.0);
        assert_eq!(bench.understood(&["Hej pizza to"]).0, [Event::Partial { text: "Hej pizza to".into() }]);
        bench.say(2.0);
        assert_eq!(bench.jobs.try_iter().count(), 0, "poprzedni jeszcze nieodebrany");
        bench.busy.store(false, Ordering::SeqCst);
        bench.say(0.1);
        bench.hush();
        let (found, _) = bench.understood(&["Hej pizza to całe", "Hej pizza to całe zdanie."]);
        assert_eq!(found, [Event::Partial { text: "Hej pizza to całe".into() }, text("Hej pizza to całe zdanie.", true, Mode::Dictate)]);
    }

    #[test]
    fn flush_delivers_everything_and_then_says_so() {
        let mut bench = bench(Mode::Dictate);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(1.0);
        lock(&bench.control).flush.push(Mode::Dictate);
        bench.mode(Mode::Off);
        bench.ears.sync();
        assert_eq!(bench.understood(&["notatka"]).0, [text("notatka", false, Mode::Dictate), Event::Flushed]);

        // Bez trwającej wypowiedzi i tak trzeba wiedzieć, że to już wszystko.
        lock(&bench.control).flush.extend([Mode::Dictate, Mode::Dictate]);
        bench.ears.sync();
        assert_eq!(bench.understood(&[]).0, [Event::Flushed, Event::Flushed]);
    }

    #[test]
    fn sentence_said_right_after_the_phrase_stays_whole() {
        let mut bench = bench(Mode::Wake);
        bench.say(1.0);
        bench.hush();
        bench.say(0.5); // „nie wy…”, a hasło dopiero się przepisuje
        assert_eq!(bench.understood(&["Hej pizza."]).0, [text("", true, Mode::Wake)]);
        bench.mode(Mode::Talk);
        bench.say(0.5);
        bench.hush();
        let (found, heard) = bench.understood(&["Nie wysyłaj tego."]);
        assert_eq!(found, [text("Nie wysyłaj tego.", false, Mode::Talk)]);
        assert!(heard[0] >= RATE as usize, "razem z początkiem");
        let speech = bench.events().into_iter().filter(|event| matches!(event, Event::Speech { .. })).collect::<Vec<_>>();
        assert_eq!(speech, [Event::Speech { active: true }, Event::Speech { active: false }]);
    }

    #[test]
    fn old_phrase_does_not_open_later_talks() {
        let mut bench = bench(Mode::Wake);
        bench.say(1.0);
        bench.hush();
        for _ in 0..4 {
            bench.hush();
        }
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["Hej pizza.", "A wiesz, co u Ani?"]).0, [text("", true, Mode::Wake)]);
    }

    #[test]
    fn other_mode_changes_judge_the_sentence_by_its_beginning() {
        // Kliknięcie w kulę w środku cudzego zdania nie robi z niego polecenia.
        let mut clicked = bench(Mode::Wake);
        clicked.say(1.0);
        clicked.mode(Mode::Talk);
        clicked.say(1.0);
        clicked.hush();
        assert_eq!(clicked.understood(&["wysyłaj tego"]).0, []);

        let mut talk = bench(Mode::Talk);
        talk.say(1.0);
        talk.mode(Mode::Wake);
        talk.say(1.0);
        talk.hush();
        assert_eq!(talk.understood(&["Nie wysyłaj tego"]).0, [text("Nie wysyłaj tego", false, Mode::Talk)]);

        for (from, to) in [(Mode::Talk, Mode::Dictate), (Mode::Wake, Mode::Dictate), (Mode::Talk, Mode::Off)] {
            let mut cut = bench(from);
            cut.say(1.0);
            cut.mode(to);
            cut.hush();
            assert_eq!(cut.finished(), 0, "ucięte przepada");
        }
    }

    #[test]
    fn long_command_is_not_cut() {
        let mut bench = bench(Mode::Talk);
        bench.say(40.0);
        assert_eq!(bench.finished(), 0);
        bench.hush();
        assert_eq!(bench.finished(), 1);
    }

    #[test]
    fn talk_shows_words_as_they_come() {
        let mut bench = bench(Mode::Talk);
        bench.say(1.0);
        let (found, _) = bench.understood(&["Hej pizza, jaka"]);
        assert_eq!(found, [Event::Partial { text: "jaka".into() }]);
        bench.say(2.0);
        assert_eq!(bench.jobs.try_iter().count(), 0, "nic się nie kolejkuje");
        bench.say(20.0);
        bench.busy.store(false, Ordering::SeqCst);
        bench.say(0.1);
        let (_, heard) = bench.understood(&["dalej"]);
        assert_eq!(heard, [PARTIAL_TAIL], "z długiej wypowiedzi tylko koniec");
    }

    #[test]
    fn text_is_ready_before_the_silence_is_over() {
        let mut bench = bench(Mode::Talk);
        bench.busy.store(true, Ordering::SeqCst); // bez tekstów częściowych
        bench.say(1.024); // równe 32 okna
        bench.busy.store(false, Ordering::SeqCst);
        bench.ears.feed(&vec![0.0; RATE as usize / 2]);
        let (found, heard) = bench.understood(&["Otwórz"]);
        assert_eq!((found, heard.len()), (vec![], 1), "szkic niczego nie zgłasza");
        bench.busy.store(false, Ordering::SeqCst);
        bench.hush();
        let (found, heard) = bench.understood(&[]);
        assert_eq!((found, heard), (vec![text("Otwórz", false, Mode::Talk)], vec![]));

        // Kto po pauzie mówi dalej, jest przepisywany w całości.
        let mut bench = self::bench(Mode::Talk);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(1.024); // równe 32 okna
        bench.busy.store(false, Ordering::SeqCst);
        bench.ears.feed(&vec![0.0; RATE as usize / 2]);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(1.0);
        bench.hush();
        let (found, heard) = bench.understood(&["Otwórz", "Otwórz pocztę"]);
        assert_eq!((found, heard.len()), (vec![text("Otwórz pocztę", false, Mode::Talk)], 2));
    }

    #[test]
    fn speaking_over_us_is_reported_from_the_first_word() {
        let barge = |text: &str, long| Event::Barge { text: text.into(), rest: None, long };
        let mut bench = bench(Mode::Barge);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(0.2);
        assert_eq!(bench.events(), [Event::Speech { active: true }], "od razu i bez poziomu");
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["A jutro?"]).0, [barge("A jutro?", true)]);

        // Krótkie, puste i sama prośba o ciszę: odbiorca zawsze dostaje odpowiedź.
        bench.say(0.3);
        bench.hush();
        assert_eq!(bench.understood(&["Tak."]).0, [barge("Tak.", false)]);
        bench.say(0.1);
        bench.hush();
        assert_eq!(bench.understood(&["nic"]), (vec![barge("", false)], vec![]));
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.understood(&["Stop!"]).0, [stop("Stop!")]);
        bench.say(1.0);
        bench.hush();
        let whole = Event::Barge { text: "Hej pizza, a jutro?".into(), rest: Some("a jutro?".into()), long: true };
        assert_eq!(bench.understood(&["Hej pizza, a jutro?"]).0, [whole]);
    }

    #[test]
    fn tail_of_our_voice_is_cut_off_from_the_reply() {
        let mut bench = bench(Mode::Barge);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(1.0);
        bench.ears.feed(&vec![0.0; RATE as usize * 2 / 5]);
        bench.mode(Mode::Talk);
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.finished(), 2);

        // Kto mówi w chwili przejścia, zostaje w całości.
        let mut bench = self::bench(Mode::Barge);
        bench.busy.store(true, Ordering::SeqCst);
        bench.say(1.0);
        bench.mode(Mode::Talk);
        bench.say(1.0);
        bench.hush();
        assert_eq!(bench.finished(), 1);
    }

    #[test]
    fn quiet_microphone_is_still_heard() {
        /// Jak prawdziwy wykrywacz: cichego nie słyszy.
        struct Deaf;
        impl Detector for Deaf {
            fn speech(&mut self, window: &[f32]) -> bool {
                window[0] > 0.05
            }
            fn reset(&mut self) {}
        }
        let mut bench = bench(Mode::Talk);
        bench.ears.detector = Box::new(Deaf);
        bench.busy.store(true, Ordering::SeqCst);
        bench.ears.feed(&vec![0.005; RATE as usize]);
        bench.hush();
        assert_eq!(bench.finished(), 1);
    }
}
