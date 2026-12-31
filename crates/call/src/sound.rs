//! Mikrofon i głośnik. Prawdziwe daje Windows, a próby podstawiają swoje.

use std::time::Duration;
use voice::{speaker_id, Mic, Output, Signal};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Próbki na sekundę z mikrofonu i do głośnika.
pub const EAR: u32 = voice::RATE;
pub const MOUTH: u32 = 48_000;

pub trait Ear {
    /// Dokłada to, co przyszło od ostatniego razu.
    fn read(&mut self, samples: &mut Vec<f32>) -> Result<(), String>;
    /// Czy nie ma w nim tego, co gra z głośników.
    fn is_echo_free(&self) -> bool;
}

pub trait Mouth {
    /// Ile próbek czeka jeszcze na zagranie.
    fn waiting(&mut self) -> Result<usize, String>;
    fn write(&mut self, samples: &[i16]) -> Result<(), String>;
}

pub trait Devices {
    fn ear(&mut self) -> Result<Box<dyn Ear>, String>;
    fn mouth(&mut self) -> Result<Box<dyn Mouth>, String>;
    /// Człowiek wybrał w Windows inny głośnik.
    fn moved(&mut self) -> bool;
    /// Czeka na dźwięk z mikrofonu, najwyżej chwilę.
    fn wait(&mut self);
}

/// Domyślne urządzenia Windows. Powstają i giną w jednym wątku.
pub struct Usual {
    signal: Signal,
    speaker: Option<String>,
    com: bool,
}

impl Usual {
    pub fn new() -> Result<Self, String> {
        Ok(Usual { signal: Signal::new()?, speaker: None, com: unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok() })
    }
}

impl Drop for Usual {
    fn drop(&mut self) {
        if self.com {
            unsafe { CoUninitialize() };
        }
    }
}

fn silent() -> String {
    words::pick("Nie udało się odtworzyć głosu asystenta. Sprawdź głośniki i spróbuj jeszcze raz.", "The assistant's voice could not be played. Check the speakers and try again.").into()
}

impl Devices for Usual {
    fn ear(&mut self) -> Result<Box<dyn Ear>, String> {
        Ok(Box::new(Mic::default(&self.signal)?))
    }

    fn mouth(&mut self) -> Result<Box<dyn Mouth>, String> {
        self.speaker = speaker_id();
        Ok(Box::new(Output::open(MOUTH).map_err(|_| silent())?))
    }

    fn moved(&mut self) -> bool {
        speaker_id() != self.speaker
    }

    fn wait(&mut self) {
        self.signal.wait(Duration::from_millis(10));
    }
}

impl Ear for Mic {
    fn read(&mut self, samples: &mut Vec<f32>) -> Result<(), String> {
        Mic::read(self, samples).map_err(|_| String::new())
    }

    fn is_echo_free(&self) -> bool {
        Mic::is_echo_free(self)
    }
}

impl Mouth for Output {
    fn waiting(&mut self) -> Result<usize, String> {
        Output::waiting(self).map(|count| count as usize).map_err(|_| silent())
    }

    fn write(&mut self, samples: &[i16]) -> Result<(), String> {
        Output::write(self, samples).map(drop).map_err(|_| silent())
    }
}
