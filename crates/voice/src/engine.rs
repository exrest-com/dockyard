//! To, czego potrzebujemy od silnika rozpoznawania. Osobne traity pozwalają zbudować i sprawdzić
//! resztę bez biblioteki i modeli.

/// Próbki na sekundę dźwięku wchodzącego do rozpoznawania (mono, od -1 do 1).
pub const RATE: u32 = 16_000;
/// Tyle próbek naraz dostaje [`Detector`] (32 ms).
pub const WINDOW: usize = 512;

pub trait Detector: Send {
    /// Czy w tym oknie ktoś mówi.
    fn speech(&mut self, window: &[f32]) -> bool;
    /// Zapomnij o poprzednim dźwięku.
    fn reset(&mut self);
}

pub trait Recognizer: Send {
    /// Pusty tekst = nic nie zrozumiano.
    fn transcribe(&mut self, samples: &[f32]) -> String;
}

type Load = Box<dyn FnOnce() -> Result<Box<dyn Recognizer>, String> + Send>;

pub struct Engine {
    pub detector: Box<dyn Detector>,
    /// Wczytanie modelu trwa sekundy, więc dzieje się już w wątku rozpoznawania.
    pub recognizer: Load,
}
