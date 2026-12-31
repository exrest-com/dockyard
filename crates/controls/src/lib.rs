//! Dźwięk, sieć, Bluetooth, jasność i bateria: odczyt, zmiana i powiadomienia, bez interfejsu.
//!
//! Wywołania bywają powolne (sterowniki, usługi, magistrala monitora), więc nie nadają się
//! do wątku głównego. Poza baterią wszystko wymaga `Com` na bieżącym wątku.

pub mod audio;
pub mod battery;
pub mod bluetooth;
pub mod brightness;
pub mod load;
pub mod media;
pub mod network;
mod policy;
pub mod port;
pub mod program;
mod radio;
pub mod tasks;
pub mod wifi;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub type Reply<T> = Result<T, String>;

/// Inicjuje COM na bieżącym wątku i sprząta po wyjściu z zakresu.
/// Wątki tego programu nie odbierają komunikatów okien, stąd tryb wielowątkowy.
pub struct Com(bool);

impl Com {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Człowiek dostaje zdanie w języku programu, a szczegóły systemowe trafiają do dziennika.
fn explain(message: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| {
        eprintln!("{message} {e:?}");
        message.to_owned()
    }
}

/// Tekst z bufora zakończonego zerem.
fn text(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

/// Jaka to część całości, w pełnych procentach.
fn percent(value: f32) -> u8 {
    (value * 100.0).round().clamp(0.0, 100.0) as u8
}
