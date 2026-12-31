//! Głos Dockyard: słuchanie (hasło, rozmowa, dyktowanie) i mówienie.
//!
//! Wszystko dzieje się na tym komputerze. Dźwięku ani przepisanych słów nigdzie nie zapisujemy
//! i nie logujemy; to, co nie było do nas, znika razem z buforem.
//!
//! [`Listener`] słucha mikrofonu, [`Speaker`] mówi, [`models`] pobiera pliki rozpoznawania.

mod clean;
mod echo;
mod engine;
mod events;
mod ffi;
mod hearing;
mod level;
mod listen;
mod mic;
pub mod models;
mod output;
mod segment;
mod sherpa;
mod speak;
mod tone;
mod wake;

pub use clean::clean;
pub use echo::echoes;
pub use engine::{Detector, Engine, Recognizer, RATE, WINDOW};
pub use hearing::{Event, Mode};
/// Surowy mikrofon i głośnik dla rozmowy na żywo (`crates/call`).
pub use mic::{Mic, Signal};
pub use output::{default_id as speaker_id, Output};
pub use listen::{Listener, Options, Sink};
pub use speak::{synthesize, voices, Pcm, SpeakOptions, Speaker, SpeakerEvent, Voice};
pub use tone::Cue;
pub use wake::{Match, Wake};
