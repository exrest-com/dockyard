//! Mówienie głosami Windows. Jeden wątek zamienia tekst na dźwięk zdanie po zdaniu, drugi go
//! odtwarza, więc pierwsze słowa słychać, zanim reszta będzie gotowa.

use crate::{
    clean::{clean, sentences},
    events::Events,
    level::Meter,
    output::Output,
    tone::Cue,
};
use windows_future::AsyncStatus;
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    core::HSTRING,
    Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation},
    Storage::Streams::DataReader,
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Voice {
    /// Np. „Microsoft Paulina”.
    pub name: String,
    /// Np. „pl-PL”.
    pub language: String,
}

#[derive(Clone, Debug)]
pub struct SpeakOptions {
    /// Nazwa głosu albo jej część; `None` = pierwszy w języku programu.
    pub voice: Option<String>,
    /// 1.0 to zwykłe tempo, od 0.5 do 6.0.
    pub rate: f64,
}

impl Default for SpeakOptions {
    fn default() -> Self {
        SpeakOptions { voice: None, rate: 1.0 }
    }
}

/// Dźwięk mono 16-bitowy.
pub struct Pcm {
    pub rate: u32,
    pub samples: Vec<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SpeakerEvent {
    /// Zaczął mówić.
    Start,
    /// Głośność właśnie słyszanej mowy, w skali jak dla mikrofonu, ok. 25 razy na sekundę.
    Level { level: f32 },
    /// Ucichł: skończył albo go przerwano.
    End,
    Error { message: String },
}

pub fn voices() -> Result<Vec<Voice>, String> {
    let all = SpeechSynthesizer::AllVoices().map_err(failed)?;
    all.into_iter().map(|voice| describe(&voice).map_err(failed)).collect()
}

/// Sam dźwięk, bez odtwarzania.
pub fn synthesize(text: &str, options: &SpeakOptions) -> Result<Pcm, String> {
    let synthesizer = synthesizer(options)?;
    let mut whole = Pcm { rate: 16_000, samples: Vec::new() };
    for sentence in sentences(&clean(text)) {
        if let Some(part) = render(&synthesizer, sentence, &|| false)? {
            whole.rate = part.rate;
            whole.samples.extend(part.samples);
        }
    }
    Ok(whole)
}

fn failed(error: windows::core::Error) -> String {
    words::say!("Nie udało się przygotować głosu: {}", "Could not prepare the voice: {}", error.message().trim_end())
}

fn describe(voice: &VoiceInformation) -> windows::core::Result<Voice> {
    Ok(Voice { name: voice.DisplayName()?.to_string(), language: voice.Language()?.to_string() })
}

fn synthesizer(options: &SpeakOptions) -> Result<SpeechSynthesizer, String> {
    let synthesizer = SpeechSynthesizer::new().map_err(failed)?;
    apply(&synthesizer, options)?;
    Ok(synthesizer)
}

fn apply(synthesizer: &SpeechSynthesizer, options: &SpeakOptions) -> Result<(), String> {
    let all = SpeechSynthesizer::AllVoices().map_err(failed)?;
    let wanted = options.voice.as_deref().map(str::to_lowercase);
    let found = all.into_iter().find(|voice| {
        describe(voice).is_ok_and(|voice| match &wanted {
            Some(wanted) => voice.name.to_lowercase().contains(wanted),
            None => voice.language.starts_with(words::code()),
        })
    });
    // Głos, który zniknął z systemu, nie może odebrać mowy: zostaje domyślny.
    if let Some(voice) = found {
        synthesizer.SetVoice(&voice).map_err(failed)?;
    }
    synthesizer.Options().and_then(|o| o.SetSpeakingRate(options.rate.clamp(0.5, 6.0))).map_err(failed)
}

/// `None`, gdy w trakcie przestało być potrzebne.
fn render(synthesizer: &SpeechSynthesizer, text: &str, cancelled: &dyn Fn() -> bool) -> Result<Option<Pcm>, String> {
    let operation = synthesizer.SynthesizeTextToStreamAsync(&HSTRING::from(text)).map_err(failed)?;
    while operation.Status().map_err(failed)? == AsyncStatus::Started {
        if cancelled() {
            let _ = operation.Cancel();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(2));
    }
    let read = || -> windows::core::Result<Vec<u8>> {
        let stream = operation.GetResults()?;
        let size = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.get()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    let wave = read().map_err(failed)?;
    parse_wave(&wave).map(Some).ok_or_else(|| words::pick("Nie udało się przygotować głosu: nieznany format dźwięku.", "Could not prepare the voice: unknown audio format.").into())
}

/// Windows oddaje WAV. Ciszę z początku obcinamy, żeby głos odezwał się od razu.
fn parse_wave(bytes: &[u8]) -> Option<Pcm> {
    let number = |at: usize, len: usize| -> Option<u32> {
        Some(bytes.get(at..at + len)?.iter().rev().fold(0, |all, &byte| all << 8 | u32::from(byte)))
    };
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let mut rate = None;
    loop {
        let name = bytes.get(at..at + 4)?;
        let size = number(at + 4, 4)? as usize;
        if name == b"fmt " {
            let (format, channels, bits) = (number(at + 8, 2)?, number(at + 10, 2)?, number(at + 22, 2)?);
            if (format, channels, bits) != (1, 1, 16) {
                return None;
            }
            rate = Some(number(at + 12, 4)?);
        } else if name == b"data" {
            let data = bytes.get(at + 8..bytes.len().min(at + 8 + size))?;
            let rate = rate?;
            let mut samples: Vec<i16> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
            let sound = samples.iter().position(|s| s.unsigned_abs() > 100).unwrap_or(samples.len());
            samples.drain(..sound.saturating_sub(rate as usize / 100));
            return Some(Pcm { rate, samples });
        }
        at += 8 + size + size % 2;
    }
}

enum Request {
    Say(String),
    Cue(Cue),
}

struct Job {
    generation: u64,
    request: Request,
}

enum Sound {
    Part { generation: u64, pcm: Pcm, speech: bool },
    Quit,
}

struct Shared {
    /// Rośnie przy `stop`: wszystko starsze jest do wyrzucenia.
    generation: AtomicU64,
    /// Polecenia, z których dźwięk jeszcze powstaje.
    pending: AtomicUsize,
    speaking: AtomicBool,
    paused: AtomicBool,
    alive: AtomicBool,
    options: Mutex<Option<SpeakOptions>>,
}

pub struct Speaker {
    shared: Arc<Shared>,
    jobs: Sender<Job>,
    sounds: Sender<Sound>,
    events: Events<SpeakerEvent>,
    player: Option<JoinHandle<()>>,
}

impl Speaker {
    pub fn new(options: SpeakOptions, sink: Box<dyn Fn(SpeakerEvent) + Send + Sync>) -> Result<Self, String> {
        let synthesizer = synthesizer(&options)?;
        let shared = Arc::new(Shared {
            generation: AtomicU64::new(0),
            pending: AtomicUsize::new(0),
            speaking: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            options: Mutex::new(None),
        });
        let events = Events::new(sink);
        let (jobs, queue) = channel();
        let (sounds, ready) = channel();
        let (state, out, parts) = (shared.clone(), events.clone(), sounds.clone());
        thread::spawn(move || produce(synthesizer, queue, parts, &state, &out));
        let (state, out) = (shared.clone(), events.clone());
        let player = thread::Builder::new()
            .name("głos".into()) // nazwa wątku, bez tłumaczenia
            .spawn(move || play(ready, &state, &out))
            .map_err(|error| words::say!("Nie udało się uruchomić głosu: {error}", "Could not start the voice: {error}"))?;
        Ok(Speaker { shared, jobs, sounds, events, player: Some(player) })
    }

    /// Dopisuje do kolejki i od razu wraca.
    pub fn say(&self, text: &str) {
        self.request(Request::Say(text.into()));
    }

    /// Sygnał w tej samej kolejce, bez zdarzeń `Start` i `End`.
    pub fn cue(&self, cue: Cue) {
        self.request(Request::Cue(cue));
    }

    /// Ucisza i czyści kolejkę.
    pub fn stop(&self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.paused.store(false, Ordering::SeqCst);
    }

    /// Wstrzymuje w pół słowa; `false` wznawia od tego samego miejsca. `stop` też to cofa.
    pub fn pause(&self, on: bool) {
        self.shared.paused.store(on, Ordering::SeqCst);
    }

    pub fn speaking(&self) -> bool {
        self.shared.speaking.load(Ordering::SeqCst)
    }

    /// Nowy głos i tempo od następnego zdania.
    pub fn set_options(&self, options: SpeakOptions) {
        *self.shared.options.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(options);
    }

    fn request(&self, request: Request) {
        let generation = self.shared.generation.load(Ordering::SeqCst);
        self.shared.pending.fetch_add(1, Ordering::SeqCst);
        if self.jobs.send(Job { generation, request }).is_err() {
            self.shared.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.events.close();
        self.shared.alive.store(false, Ordering::SeqCst);
        self.stop();
        let _ = self.sounds.send(Sound::Quit);
        if let Some(player) = self.player.take() {
            let _ = player.join();
        }
    }
}

fn produce(
    synthesizer: SpeechSynthesizer,
    jobs: Receiver<Job>,
    sounds: Sender<Sound>,
    shared: &Shared,
    events: &Events<SpeakerEvent>,
) {
    // Pierwsza synteza wczytuje głos i trwa najdłużej, więc robimy ją na zapas.
    let _ = render(&synthesizer, "a", &|| false);
    for Job { generation, request } in jobs {
        let stale = || shared.generation.load(Ordering::SeqCst) != generation || !shared.alive.load(Ordering::SeqCst);
        if let Some(changed) = shared.options.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            if let Err(message) = apply(&synthesizer, &changed) {
                events.send(SpeakerEvent::Error { message });
            }
        }
        match request {
            Request::Cue(cue) => {
                let _ = sounds.send(Sound::Part { generation, pcm: cue.pcm(), speech: false });
            }
            Request::Say(text) => {
                for sentence in sentences(&clean(&text)) {
                    if stale() {
                        break;
                    }
                    match render(&synthesizer, sentence, &stale) {
                        Ok(Some(pcm)) => {
                            let _ = sounds.send(Sound::Part { generation, pcm, speech: true });
                        }
                        Ok(None) => break,
                        Err(message) => {
                            events.send(SpeakerEvent::Error { message });
                            break;
                        }
                    }
                }
            }
        }
        // Dopiero po wysłaniu dźwięku, żeby odtwarzanie nie uznało, że to już koniec.
        shared.pending.fetch_sub(1, Ordering::SeqCst);
    }
}

fn play(sounds: Receiver<Sound>, shared: &Shared, events: &Events<SpeakerEvent>) {
    // Bez COM głośnik się nie otworzy i zgłosimy to przy pierwszej próbie.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut queue: VecDeque<(u64, Pcm, bool)> = VecDeque::new();
    let mut output: Option<Output> = None;
    let mut at = 0;
    let mut heard = 0;
    let mut paused = false;
    let mut meter = Meter::default();
    let quiet = |output: &mut Option<Output>| {
        *output = None;
        if shared.speaking.swap(false, Ordering::SeqCst) {
            events.send(SpeakerEvent::End);
        }
    };
    loop {
        // W bezczynności śpimy bez budzenia; w trakcie odtwarzania zaglądamy co 5 ms.
        let next = if queue.is_empty() && output.is_none() {
            sounds.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            sounds.recv_timeout(Duration::from_millis(5))
        };
        let mut next = match next {
            Ok(sound) => Some(sound),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Some(sound) = next {
            match sound {
                Sound::Part { generation, pcm, speech } => queue.push_back((generation, pcm, speech)),
                Sound::Quit => return,
            }
            next = sounds.try_recv().ok();
        }
        let generation = shared.generation.load(Ordering::SeqCst);
        if heard != generation {
            heard = generation;
            queue.retain(|part| part.0 == generation);
            at = 0;
            quiet(&mut output);
        }
        queue.retain(|part| part.0 == generation);

        if paused != shared.paused.load(Ordering::SeqCst) {
            paused = !paused;
            // Głośnik, który nie chce wrócić, zamykamy; następny kawałek otworzy nowy.
            if output.as_ref().is_some_and(|open| open.pause(paused).is_err()) {
                output = None;
                // Bez kolejki nic nas już nie obudzi, więc koniec trzeba ogłosić teraz.
                if queue.is_empty() {
                    quiet(&mut output);
                }
            }
        }
        if paused {
            continue;
        }

        if let Some(level) = output.as_ref().and_then(|open| meter.heard(open.waiting().ok()?)) {
            events.send(SpeakerEvent::Level { level });
        }

        let Some((_, pcm, speech)) = queue.front() else {
            let drained = output.as_ref().is_none_or(|open| open.waiting().map_or(true, |left| left == 0));
            if drained && shared.pending.load(Ordering::SeqCst) == 0 {
                // Ostatni kawałek mógł dotrzeć tuż przed wyzerowaniem licznika.
                match sounds.try_recv() {
                    Ok(Sound::Part { generation, pcm, speech }) => queue.push_back((generation, pcm, speech)),
                    Ok(Sound::Quit) => return,
                    Err(_) => quiet(&mut output),
                }
            }
            continue;
        };
        if let Some(open) = &output {
            // Inne próbkowanie wymaga nowego strumienia, ale dopiero gdy stary dograł.
            if open.rate != pcm.rate {
                if open.waiting().map_or(true, |left| left == 0) {
                    output = None;
                }
                continue;
            }
        }
        let written = match &output {
            Some(open) => open.write(&pcm.samples[at..]),
            None => {
                meter = Meter::default();
                Output::open(pcm.rate).and_then(|open| output.insert(open).write(&pcm.samples[at..]))
            }
        };
        match written {
            Ok(written) => {
                if *speech && !shared.speaking.swap(true, Ordering::SeqCst) {
                    events.send(SpeakerEvent::Start);
                }
                match speech {
                    true => meter.add(&pcm.samples[at..at + written], pcm.rate),
                    false => meter.skip(written),
                }
                at += written;
                if at >= pcm.samples.len() {
                    queue.pop_front();
                    at = 0;
                }
            }
            Err(error) => {
                queue.clear();
                at = 0;
                quiet(&mut output);
                let message = words::say!("Nie udało się odtworzyć głosu: {}", "Could not play the voice: {}", error.message().trim_end());
                events.send(SpeakerEvent::Error { message });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn reads_wave_and_trims_leading_silence() {
        let mut wave = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data".to_vec();
        let samples: Vec<i16> = [0; 1000].into_iter().chain([500, -500]).collect();
        wave.extend((samples.len() as u32 * 2).to_le_bytes());
        wave.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        let pcm = parse_wave(&wave).unwrap();
        assert_eq!((pcm.rate, pcm.samples.len()), (16_000, 162));
        assert!(parse_wave(b"RIFF").is_none());
    }

    /// Synteza do pamięci, nic nie słychać.
    #[test]
    #[ignore = "wymaga głosów Windows"]
    fn synthesizes_polish_into_memory() {
        let names = voices().unwrap();
        println!("{names:?}");
        let options = SpeakOptions::default();
        let started = Instant::now();
        let synthesizer = synthesizer(&options).unwrap();
        println!("utworzenie głosu: {:?}", started.elapsed());
        for text in ["a", "Jasne, już włączam muzykę.", "Jutro w Warszawie będzie padać, więc weź ze sobą parasol i cieplejszą kurtkę."] {
            let started = Instant::now();
            let pcm = render(&synthesizer, text, &|| false).unwrap().unwrap();
            let seconds = pcm.samples.len() as f32 / pcm.rate as f32;
            println!("{:?} na {seconds:.2} s dźwięku {} Hz: {text}", started.elapsed(), pcm.rate);
            assert!(seconds > 0.1);
        }
        for voice in ["Paulina", "Adam"] {
            let pcm = synthesize("Dzień dobry. Jak się masz?", &SpeakOptions { voice: Some(voice.into()), rate: 1.3 }).unwrap();
            assert!(pcm.samples.len() > pcm.rate as usize / 2, "{voice}");
        }
    }
}
