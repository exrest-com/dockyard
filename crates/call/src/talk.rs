//! Wątek rozmowy: czyta mikrofon, gra głos asystenta i pilnuje, kogo słychać.

use crate::{
    flow::{Flow, BEAT},
    gain::{level, Gain},
    jitter::{Jitter, Next},
    link::{self, Out},
    sound::{Devices, Ear, Mouth, EAR, MOUTH},
    Event,
};
use opus_pure::{Application, OpusDecoder, OpusEncoder, MAX_PACKET_BYTES};
use std::{
    sync::mpsc::{Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// Paczka z mikrofonu i do głośnika (20 ms).
const SAID: usize = EAR as usize / 50;
const PLAYED: usize = MOUTH as usize / 50;
/// Tyle dźwięku czeka w głośniku: mniej by się rwało, więcej to opóźnienie.
const AHEAD: usize = PLAYED * 3;
/// Najdłuższa paczka, jaką zna Opus (120 ms).
const LONGEST: usize = PLAYED * 6;
const LOST: Duration = Duration::from_secs(5);
/// Tak często sprawdzamy, czy człowiek nie przełączył głośników.
const CHECK: Duration = Duration::from_secs(1);

pub enum Order {
    Offer(String),
    Answer(String),
    Connected(bool),
    /// Połączenie padło; powód tylko do dziennika.
    Broken(Option<String>),
    /// Paczka głosu asystenta z jej numerem.
    Heard(u16, Vec<u8>),
    Mic(bool),
    Hush(bool),
    End,
}

fn broken() -> String {
    words::pick("Połączenie z OpenAI zostało przerwane. Sprawdź internet i spróbuj jeszcze raz.", "The connection to OpenAI was lost. Check your internet and try again.").into()
}

fn unplugged() -> String {
    words::pick("Nie znalazłem mikrofonu. Podłącz go i spróbuj jeszcze raz.", "No microphone found. Connect one and try again.").into()
}

pub(crate) fn run(devices: Box<dyn FnOnce() -> Result<Box<dyn Devices>, String> + Send>, orders: Receiver<Order>, own: Sender<Order>, tell: &(dyn Fn(Event) + Send)) {
    let ended = devices().and_then(|mut devices| {
        let ear = devices.ear()?;
        let mouth = devices.mouth()?;
        Talk::new(devices, ear, mouth, own)?.live(&orders, tell)
    });
    if let Err(message) = ended {
        tell(Event::Failed(message));
    }
}

struct Talk {
    // Mikrofon i głośnik giną przed tym, co je zrobiło.
    ear: Box<dyn Ear>,
    mouth: Box<dyn Mouth>,
    devices: Box<dyn Devices>,
    out: UnboundedSender<Out>,
    encoder: OpusEncoder,
    decoder: OpusDecoder,
    jitter: Jitter,
    flow: Flow,
    gain: Gain,
    /// Głośność, z którą zagrała ostatnia próbka.
    volume: f32,
    began: Instant,
    mic: bool,
    heard: Vec<f32>,
    ours: f32,
    theirs: f32,
}

impl Talk {
    fn new(devices: Box<dyn Devices>, ear: Box<dyn Ear>, mouth: Box<dyn Mouth>, own: Sender<Order>) -> Result<Self, String> {
        let (out, inner) = unbounded_channel();
        thread::Builder::new().name("rozmowa-siec".into()).spawn(move || {
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                runtime.block_on(link::run(own, inner));
                runtime.shutdown_timeout(Duration::from_millis(500));
            }
        }).map_err(|_| broken())?;
        let mut encoder = OpusEncoder::new(EAR as i32, 1, Application::Voip).map_err(|_| broken())?;
        (encoder.bitrate_bps, encoder.use_inband_fec, encoder.packet_loss_perc) = (32_000, true, 5);
        let decoder = OpusDecoder::new(MOUTH as i32, 1).map_err(|_| broken())?;
        Ok(Talk { ear, mouth, devices, out, encoder, decoder, jitter: Jitter::default(), flow: Flow::new(), gain: Gain::new(), volume: 1.0, began: Instant::now(), mic: false, heard: Vec::new(), ours: 0.0, theirs: 0.0 })
    }

    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }

    /// Trwa do [`Order::End`] albo do kłopotu.
    fn live(mut self, orders: &Receiver<Order>, tell: &(dyn Fn(Event) + Send)) -> Result<(), String> {
        let (mut connected, mut lost, mut beat, mut checked) = (false, None::<Instant>, 0.0, Instant::now());
        loop {
            loop {
                match orders.try_recv() {
                    Ok(Order::Offer(sdp)) => tell(Event::Offer(sdp)),
                    Ok(Order::Answer(sdp)) => drop(self.out.send(Out::Answer(sdp))),
                    Ok(Order::Connected(on)) => {
                        lost = (!on).then(Instant::now);
                        if on && !std::mem::replace(&mut connected, true) {
                            beat = self.now();
                            tell(Event::Ready);
                        }
                    }
                    Ok(Order::Broken(why)) => {
                        why.inspect(|why| eprintln!("rozmowa: {why}"));
                        return Err(broken());
                    }
                    Ok(Order::Heard(number, sound)) => self.jitter.push(number, sound),
                    Ok(Order::Mic(on)) => {
                        self.mic = on;
                        self.flow.mic(on);
                        if !on {
                            tell(Event::Level(0.0));
                        }
                    }
                    Ok(Order::Hush(on)) => self.flow.hush(self.now(), on),
                    Err(TryRecvError::Empty) => break,
                    Ok(Order::End) | Err(TryRecvError::Disconnected) => return Ok(()),
                }
            }
            if lost.is_some_and(|at| at.elapsed() > LOST) {
                return Err(broken());
            }
            self.listen(connected)?;
            self.play()?;
            if connected && self.now() - beat >= BEAT {
                beat += BEAT * ((self.now() - beat) / BEAT).floor();
                let (theirs, ours) = (std::mem::take(&mut self.theirs), std::mem::take(&mut self.ours));
                let told = self.flow.beat(self.now(), theirs, ours);
                if let Some((speaking, hearing)) = told.sound {
                    tell(Event::Sound { speaking, hearing });
                }
                told.level.into_iter().for_each(|level| tell(Event::Level(level)));
            }
            if checked.elapsed() >= CHECK {
                checked = Instant::now();
                if self.devices.moved() {
                    self.mouth = self.devices.mouth()?;
                }
            }
            self.devices.wait();
        }
    }

    /// Mikrofon do OpenAI. Wyciszony wysyła ciszę, więc połączenie żyje, a nikt nic nie słyszy.
    fn listen(&mut self, connected: bool) -> Result<(), String> {
        self.ear.read(&mut self.heard).or_else(|_| {
            self.ear = self.devices.ear().map_err(|_| unplugged())?; // odłączony albo zmieniony w trakcie
            Ok::<_, String>(())
        })?;
        let mut frames = std::mem::take(&mut self.heard);
        let whole = frames.len() / SAID * SAID;
        self.heard = frames.split_off(whole);
        for frame in frames.chunks_exact_mut(SAID) {
            // Bez usuwania echa asystent słyszałby sam siebie i sam sobie przerywał.
            let deaf = !self.mic || (!self.ear.is_echo_free() && self.flow.plays(self.now()));
            if deaf { frame.fill(0.0) } else { self.gain.apply(frame) }
            self.ours = self.ours.max(level(frame));
            let mut packet = [0; MAX_PACKET_BYTES];
            if let (true, Ok(size)) = (connected, self.encoder.encode(frame, SAID, &mut packet)) {
                let _ = self.out.send(Out::Sound(packet[..size].to_vec()));
            }
        }
        Ok(())
    }

    /// Dokłada głośnikowi tyle, żeby nie umilkł do następnego razu.
    fn play(&mut self) -> Result<(), String> {
        let mut waiting = self.mouth.waiting()?;
        while waiting < AHEAD {
            let mut sound = [0.0; LONGEST];
            let quiet = !self.flow.plays(self.now());
            let count = match self.jitter.next(quiet) {
                Next::Packet(data) => self.decoder.decode(&data, LONGEST, &mut sound),
                Next::Lost(Some(next)) => self.decoder.decode_fec(&next, PLAYED, &mut sound),
                Next::Lost(None) => self.decoder.decode(&[], PLAYED, &mut sound),
                Next::Empty => Ok(PLAYED),
            }.unwrap_or(PLAYED);
            let sound = &mut sound[..count];
            self.theirs = self.theirs.max(level(sound));
            // Ściszenie skokiem by trzasnęło.
            let (from, to) = (self.volume, self.flow.gain());
            self.volume = to;
            let samples: Vec<i16> = sound.iter().enumerate().map(|(at, v)| (v * (from + (to - from) * at as f32 / count as f32)).clamp(-1.0, 1.0)).map(|v| (v * 32767.0) as i16).collect();
            self.mouth.write(&samples)?;
            waiting += count;
        }
        Ok(())
    }
}
