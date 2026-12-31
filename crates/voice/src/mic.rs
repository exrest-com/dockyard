//! Domyślny mikrofon przez WASAPI: tryb wspólny, kategoria komunikacyjna (Windows włącza wtedy
//! tłumienie echa, jeśli sterownik je ma), od razu w formacie dla rozpoznawania.

use crate::{
    engine::RATE,
    events::Events,
    hearing::{Ears, Event, Mode},
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, HRESULT},
    Win32::{
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE},
        Media::{Audio::*, KernelStreaming::AUDIO_EFFECT_TYPE_ACOUSTIC_ECHO_CANCELLATION},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
            Threading::{CreateEventW, SetEvent, WaitForSingleObject},
        },
    },
};

const RETRY: Duration = Duration::from_secs(2);
/// Tak często sprawdzamy, czy domyślny mikrofon nadal jest ten sam.
const CHECK: Duration = Duration::from_secs(1);
/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`: nie ma żadnego urządzenia.
const NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);
const FLOAT: u16 = 3;

/// Zdarzenie Windows: budzi wątek, gdy jest dźwięk albo coś się zmieniło.
pub struct Signal(HANDLE);

// SAFETY: uchwyt zdarzenia można ustawiać i czekać na niego z dowolnego wątku.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Signal {
    pub fn new() -> Result<Self, String> {
        let handle = unsafe { CreateEventW(None, false, false, None) };
        handle.map(Signal).map_err(|error| words::say!("Nie udało się uruchomić słuchania: {}", "Could not start listening: {}", error.message()))
    }

    pub fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    pub fn wait(&self, limit: Duration) {
        unsafe { WaitForSingleObject(self.0, limit.as_millis() as u32) };
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(crate) fn run(ears: &mut Ears, events: &Events<Event>, stop: &AtomicBool, signal: &Signal) {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    capture(ears, events, stop, signal);
    if com {
        unsafe { CoUninitialize() };
    }
}

/// Wszystkie obiekty COM muszą zginąć przed `CoUninitialize`, stąd osobna funkcja.
fn capture(ears: &mut Ears, events: &Events<Event>, stop: &AtomicBool, signal: &Signal) {
    let devices: IMMDeviceEnumerator = match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
        Ok(devices) => devices,
        Err(error) => return events.send(Event::Error { message: explain(error.code()) }),
    };
    let mut mic: Option<Mic> = None;
    let mut reported = None;
    let mut samples = Vec::new();
    let mut checked = Instant::now();
    let closed = |problem| events.send(Event::Mic { open: false, problem });
    while !stop.load(Ordering::SeqCst) {
        ears.sync();
        if ears.mode() == Mode::Off {
            if let Some(open) = mic.take() {
                drop(open);
                closed(None);
            }
            reported = None;
            signal.wait(CHECK);
            continue;
        }
        let Some(open) = &mic else {
            match Mic::open(&devices, signal) {
                Ok(open) => {
                    mic = Some(open);
                    reported = None;
                    events.send(Event::Mic { open: true, problem: None });
                }
                Err(error) => {
                    // Ten sam problem zgłaszamy raz, a potem po cichu próbujemy dalej.
                    if reported.replace(error.code()) != Some(error.code()) {
                        closed(Some(explain(error.code())));
                    }
                    signal.wait(RETRY);
                }
            }
            continue;
        };
        signal.wait(Duration::from_millis(100));
        samples.clear();
        let mut lost = open.read(&mut samples).is_err();
        ears.feed(&samples);
        if checked.elapsed() >= CHECK {
            checked = Instant::now();
            lost |= default_id(&devices).ok().as_ref() != Some(&open.id);
        }
        if lost {
            mic = None;
            closed(None);
            ears.abandon();
        }
    }
}

/// Otwarty mikrofon. Wątek musi mieć zainicjowany COM.
pub struct Mic {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    id: String,
}

fn default_device(devices: &IMMDeviceEnumerator) -> windows::core::Result<IMMDevice> {
    // Rola zwykła, nie komunikacyjna: przy tej drugiej Windows ściszałby muzykę i filmy.
    unsafe { devices.GetDefaultAudioEndpoint(eCapture, eConsole) }
}

fn id_of(device: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const _));
        Ok(id)
    }
}

fn default_id(devices: &IMMDeviceEnumerator) -> windows::core::Result<String> {
    id_of(&default_device(devices)?)
}

impl Mic {
    /// Domyślny mikrofon. Powód kłopotu jest od razu dla człowieka.
    pub fn default(signal: &Signal) -> Result<Self, String> {
        let open = || Self::open(&unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }?, signal);
        open().map_err(|error| explain(error.code()))
    }

    /// Czy to nadal domyślny mikrofon.
    pub fn is_default(&self) -> bool {
        let id = || default_id(&unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }?);
        id().is_ok_and(|id| id == self.id)
    }

    /// Czy Windows usuwa z tego mikrofonu to, co gra z głośników.
    pub fn is_echo_free(&self) -> bool {
        let effects = || unsafe {
            let (mut list, mut count) = (std::ptr::null_mut::<AUDIO_EFFECT>(), 0);
            self.client.GetService::<IAudioEffectsManager>()?.GetAudioEffects(&mut list, &mut count)?;
            let found = !list.is_null() && std::slice::from_raw_parts(list, count as usize).iter().any(|effect| effect.id == AUDIO_EFFECT_TYPE_ACOUSTIC_ECHO_CANCELLATION && effect.state == AUDIO_EFFECT_STATE_ON);
            CoTaskMemFree(Some(list as *const _));
            windows::core::Result::Ok(found)
        };
        effects().unwrap_or(false)
    }

    fn open(devices: &IMMDeviceEnumerator, signal: &Signal) -> windows::core::Result<Self> {
        let device = default_device(devices)?;
        let id = id_of(&device)?;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // Brak tłumienia echa to nie powód, żeby w ogóle nie słuchać.
            if let Ok(client) = client.cast::<IAudioClient2>() {
                let properties = AudioClientProperties {
                    cbSize: size_of::<AudioClientProperties>() as u32,
                    eCategory: AudioCategory_Communications,
                    ..Default::default()
                };
                let _ = client.SetClientProperties(&properties);
            }
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            // Pół sekundy bufora (w jednostkach 100 ns), żeby nic nie zginęło przy obciążonym komputerze.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 5_000_000, 0, &format, None)?;
            client.SetEventHandle(signal.0)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Mic { client, capture, id })
        }
    }

    pub fn read(&self, samples: &mut Vec<f32>) -> windows::core::Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    samples.resize(samples.len() + count, 0.0);
                } else {
                    let bytes = std::slice::from_raw_parts(data, count * 4);
                    samples.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

fn explain(code: HRESULT) -> String {
    if code == E_ACCESSDENIED {
        words::pick("Windows nie pozwala Dockyard korzystać z mikrofonu. Otwórz Ustawienia > Prywatność i zabezpieczenia > Mikrofon i włącz dostęp, także dla aplikacji klasycznych.", "Windows does not let Dockyard use the microphone. Open Settings > Privacy & security > Microphone and turn on access, also for desktop apps.").into()
    } else if code == NOT_FOUND {
        words::pick("Nie widzę żadnego mikrofonu. Podłącz mikrofon albo włącz go w ustawieniach dźwięku.", "I cannot see any microphone. Connect a microphone or turn it on in the sound settings.").into()
    } else if code == AUDCLNT_E_DEVICE_IN_USE || code == AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED {
        words::pick("Mikrofon zajął na wyłączność inny program. Zamknij go, a zacznę słuchać sama.", "Another program has taken the microphone for itself. Close it, and I will start listening by myself.").into()
    } else {
        words::say!("Nie udało się włączyć mikrofonu (kod 0x{:08X}). Spróbuję jeszcze raz.", "Could not turn on the microphone (code 0x{:08X}). I will try again.", code.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_readable() {
        assert!(explain(E_ACCESSDENIED).contains("Prywatność"));
        assert!(explain(NOT_FOUND).contains("Nie widzę"));
        assert!(explain(AUDCLNT_E_DEVICE_IN_USE).contains("inny program"));
    }
}
