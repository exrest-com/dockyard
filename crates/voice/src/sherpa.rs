//! Silnik na sherpa-onnx: silero VAD i Parakeet TDT 0.6b v3 (int8), na procesorze.
//!
//! Bibliotekę wczytujemy dopiero w trakcie działania, z folderu z modelami, więc program
//! buduje się i uruchamia bez niej.

use crate::{
    engine::{Detector, Engine, Recognizer, RATE, WINDOW},
    ffi::{Api, Handle, RecognizerConfig, Silero, VadConfig, VERSION},
};
use std::{
    ffi::{c_void, CStr, CString},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use windows::{
    core::{PCSTR, PCWSTR},
    Win32::{
        Foundation::{ERROR_BAD_EXE_FORMAT, ERROR_MOD_NOT_FOUND, HMODULE},
        System::{
            Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, THREAD_ERROR_MODE},
            LibraryLoader::{
                GetModuleFileNameW, GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            },
        },
    },
};

/// Więcej wątków nie skraca już wyraźnie krótkich wypowiedzi, a zabiera procesor reszcie.
const THREADS: i32 = 4;

fn broken() -> &'static str {
    words::pick("Nie udało się wczytać rozpoznawania mowy. Usuń jego pliki i pobierz je jeszcze raz.", "Could not load speech recognition. Delete its files and download them again.")
}

/// Raz wczytana biblioteka zostaje do końca programu: zwalnianie onnxruntime grozi wywrotką.
static LOADED: Mutex<Option<(PathBuf, Arc<Api>)>> = Mutex::new(None);

pub(crate) fn load(dir: &Path) -> Result<Engine, String> {
    if !crate::models::installed(dir) {
        return Err(words::pick("Brakuje plików rozpoznawania mowy. Pobierz je w ustawieniach.", "Speech recognition files are missing. Download them in the settings.").into());
    }
    let dir = std::path::absolute(dir).map_err(|_| broken())?;
    let mut loaded = LOADED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let api = match loaded.as_ref() {
        Some((from, api)) if *from == dir => api.clone(),
        _ => {
            let api = Arc::new(open(&dir)?);
            *loaded = Some((dir.clone(), api.clone()));
            api
        }
    };
    engine(api, &dir)
}

fn open(dir: &Path) -> Result<Api, String> {
    // Windows ma w System32 własny, starszy onnxruntime. Nasz wczytujemy pierwszy i po pełnej
    // ścieżce, a jeśli jakiś inny już siedzi w programie, to z nim by się powiązało sherpa.
    let runtime = dir.join("onnxruntime.dll");
    let foreign = || loaded_elsewhere("onnxruntime.dll", &runtime);
    let conflict = |other: PathBuf| words::say!("W programie działa już inny onnxruntime ({}). Uruchom Dockyard ponownie.", "Another onnxruntime is already running in the program ({}). Restart Dockyard.", other.display());
    if let Some(other) = foreign() {
        return Err(conflict(other));
    }
    library(&runtime)?;
    if let Some(other) = foreign() {
        return Err(conflict(other));
    }
    let sherpa = library(&dir.join("sherpa-onnx-c-api.dll"))?;
    // SAFETY: wersję sprawdzamy w `engine`, zanim wywołamy cokolwiek poza jej odczytaniem.
    unsafe { Api::resolve(&|name| symbol(sherpa, name)) }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn library(path: &Path) -> Result<HMODULE, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let wide = wide(path);
    let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
    let mut before = THREAD_ERROR_MODE(0);
    let loaded = unsafe {
        // Przy uszkodzonym pliku Windows potrafi sam wyskoczyć z okienkiem; wolimy swój komunikat.
        let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut before));
        let loaded = LoadLibraryExW(PCWSTR(wide.as_ptr()), None, flags);
        let _ = SetThreadErrorMode(before, None);
        loaded
    };
    loaded.map_err(|error| {
        if !path.is_file() {
            words::say!("Brakuje pliku {name}. Pobierz rozpoznawanie mowy jeszcze raz.", "The file {name} is missing. Download speech recognition again.")
        } else if error.code() == ERROR_BAD_EXE_FORMAT.to_hresult() {
            words::say!("Plik {name} jest uszkodzony. Usuń rozpoznawanie mowy i pobierz je jeszcze raz.", "The file {name} is damaged. Delete speech recognition and download it again.")
        } else if error.code() == ERROR_MOD_NOT_FOUND.to_hresult() {
            words::say!("Nie da się wczytać {name}, bo brakuje biblioteki systemowej. Zainstaluj „Microsoft Visual C++ Redistributable (x64)” i spróbuj ponownie.", "{name} cannot be loaded because a system library is missing. Install “Microsoft Visual C++ Redistributable (x64)” and try again.")
        } else {
            words::say!("Nie da się wczytać {name} (kod 0x{:08X}).", "{name} cannot be loaded (code 0x{:08X}).", error.code().0)
        }
    })
}

fn symbol(library: HMODULE, name: &CStr) -> Option<*const c_void> {
    let found = unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) };
    found.map(|function| function as *const c_void)
}

/// Ścieżka wczytanej już biblioteki o tej nazwie, jeśli to nie jest nasz plik.
fn loaded_elsewhere(name: &str, ours: &Path) -> Option<PathBuf> {
    let name = wide(Path::new(name));
    let module = unsafe { GetModuleHandleW(PCWSTR(name.as_ptr())) }.ok()?;
    let mut buffer = [0; 1024];
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    let other = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
    let real = |path: &Path| path.canonicalize().ok();
    (real(&other).is_none() || real(&other) != real(ours)).then_some(other)
}

fn engine(api: Arc<Api>, dir: &Path) -> Result<Engine, String> {
    let version = api.version();
    if version.trim_start_matches('v') != VERSION {
        return Err(words::say!(
            "Biblioteka rozpoznawania mowy jest w wersji {version}, a potrzebna jest {VERSION}. Usuń ją i pobierz jeszcze raz.",
            "The speech recognition library is version {version}, but {VERSION} is needed. Delete it and download it again."
        ));
    }
    let path = |name: &str| {
        let path = dir.join(name);
        let text = path.to_str().ok_or(words::pick("Ścieżka do plików rozpoznawania ma nieobsługiwane znaki.", "The path to the speech recognition files has characters that are not supported."))?;
        CString::new(text).map_err(|_| broken())
    };
    let vad_model = path("silero_vad.onnx")?;
    let config = VadConfig {
        silero_vad: Silero {
            model: vad_model.as_ptr(),
            threshold: 0.5,
            // Ciszę kończącą wypowiedź liczymy sami, bo zależy od trybu.
            min_silence_duration: 0.1,
            min_speech_duration: 0.1,
            window_size: WINDOW as i32,
            max_speech_duration: 30.0,
        },
        sample_rate: RATE as i32,
        num_threads: 1,
        ..Default::default()
    };
    // SAFETY: konfiguracja i napisy żyją przez całe wywołanie, biblioteka robi sobie kopie.
    let vad = unsafe { (api.create_vad)(&config, 60.0) };
    if vad.is_null() {
        return Err(broken().into());
    }
    let detector = Box::new(Vad { api: api.clone(), vad });

    let files = [
        path("encoder.int8.onnx")?,
        path("decoder.int8.onnx")?,
        path("joiner.int8.onnx")?,
        path("tokens.txt")?,
    ];
    Ok(Engine { detector, recognizer: Box::new(move || Parakeet::create(api, &files)) })
}

struct Vad {
    api: Arc<Api>,
    vad: Handle,
}

// SAFETY: obiekt biblioteki ma jednego właściciela i nie jest związany z wątkiem.
unsafe impl Send for Vad {}

impl Detector for Vad {
    fn speech(&mut self, window: &[f32]) -> bool {
        unsafe {
            (self.api.vad_accept)(self.vad, window.as_ptr(), window.len() as i32);
            // Gotowych kawałków nie używamy, a nieodebrane zostałyby w pamięci.
            (self.api.vad_clear)(self.vad);
            (self.api.vad_detected)(self.vad) != 0
        }
    }

    fn reset(&mut self) {
        unsafe { (self.api.vad_reset)(self.vad) }
    }
}

impl Drop for Vad {
    fn drop(&mut self) {
        unsafe { (self.api.destroy_vad)(self.vad) }
    }
}

struct Parakeet {
    api: Arc<Api>,
    model: Handle,
}

// SAFETY: jak wyżej.
unsafe impl Send for Parakeet {}

impl Parakeet {
    fn create(api: Arc<Api>, [encoder, decoder, joiner, tokens]: &[CString; 4]) -> Result<Box<dyn Recognizer>, String> {
        let mut config = RecognizerConfig::default();
        config.feat_config.sample_rate = RATE as i32;
        config.feat_config.feature_dim = 80;
        config.max_active_paths = 4;
        let model = &mut config.model_config;
        model.transducer.encoder = encoder.as_ptr();
        model.transducer.decoder = decoder.as_ptr();
        model.transducer.joiner = joiner.as_ptr();
        model.tokens = tokens.as_ptr();
        model.model_type = c"nemo_transducer".as_ptr();
        model.provider = c"cpu".as_ptr();
        model.num_threads = THREADS;
        // SAFETY: konfiguracja i napisy żyją przez całe wywołanie.
        let model = unsafe { (api.create_recognizer)(&config) };
        if model.is_null() {
            return Err(broken().into());
        }
        Ok(Box::new(Parakeet { api, model }))
    }
}

impl Recognizer for Parakeet {
    fn transcribe(&mut self, samples: &[f32]) -> String {
        #[derive(serde::Deserialize)]
        struct Heard {
            text: String,
        }
        let api = &self.api;
        unsafe {
            let stream = (api.create_stream)(self.model);
            if stream.is_null() {
                return String::new();
            }
            (api.accept)(stream, RATE as i32, samples.as_ptr(), samples.len() as i32);
            (api.decode)(self.model, stream);
            let json = (api.result)(stream);
            let mut text = String::new();
            if !json.is_null() {
                if let Ok(heard) = serde_json::from_slice::<Heard>(CStr::from_ptr(json).to_bytes()) {
                    text = heard.text;
                }
                (api.destroy_result)(json);
            }
            (api.destroy_stream)(stream);
            text
        }
    }
}

impl Drop for Parakeet {
    fn drop(&mut self) {
        unsafe { (self.api.destroy_recognizer)(self.model) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        events::Events,
        hearing::{Control, Ears, Event, Mode, Understanding},
        segment::{Segmenter, Step},
        speak::{synthesize, SpeakOptions},
        wake::Wake,
    };
    use std::{
        ffi::c_char,
        sync::{atomic::AtomicBool, mpsc::channel},
        time::Instant,
    };

    /// Zastępcza biblioteka: mową są próbki różne od zera, a tekst zależy od ich głośności.
    mod fake {
        use super::*;

        pub unsafe extern "C" fn version() -> *const c_char {
            c"2.0.4".as_ptr()
        }
        pub unsafe extern "C" fn create_recognizer(config: *const RecognizerConfig) -> Handle {
            let model = &(*config).model_config;
            let ends = |text: *const c_char, end: &str| CStr::from_ptr(text).to_string_lossy().ends_with(end);
            let good = ends(model.model_type, "nemo_transducer")
                && ends(model.tokens, "tokens.txt")
                && ends(model.transducer.encoder, "encoder.int8.onnx")
                && ends(model.transducer.joiner, "joiner.int8.onnx")
                && (*config).feat_config.sample_rate == 16_000;
            if good { std::ptr::dangling() } else { std::ptr::null() }
        }
        pub unsafe extern "C" fn destroy(_: Handle) {}
        pub unsafe extern "C" fn create_stream(_: Handle) -> Handle {
            Box::into_raw(Box::new(0.0f32)).cast_const().cast()
        }
        pub unsafe extern "C" fn destroy_stream(stream: Handle) {
            drop(Box::from_raw(stream.cast_mut().cast::<f32>()));
        }
        pub unsafe extern "C" fn accept(stream: Handle, _: i32, samples: *const f32, count: i32) {
            let samples = std::slice::from_raw_parts(samples, count as usize);
            *stream.cast_mut().cast::<f32>() = samples.iter().fold(0.0, |loudest, s| loudest.max(*s));
        }
        pub unsafe extern "C" fn decode(_: Handle, _: Handle) {}
        pub unsafe extern "C" fn result(stream: Handle) -> *const c_char {
            if *stream.cast::<f32>() > 0.4 {
                c"{\"text\":\"Hej pizza, w\\u0142\\u0105cz muzyk\\u0119.\"}".as_ptr()
            } else {
                c"{\"text\":\"Pizza jest gotowa.\"}".as_ptr()
            }
        }
        pub unsafe extern "C" fn destroy_result(_: *const c_char) {}
        pub unsafe extern "C" fn create_vad(config: *const VadConfig, _: f32) -> Handle {
            assert_eq!(((*config).silero_vad.window_size, (*config).sample_rate), (512, 16_000));
            Box::into_raw(Box::new(false)).cast_const().cast()
        }
        pub unsafe extern "C" fn destroy_vad(vad: Handle) {
            drop(Box::from_raw(vad.cast_mut().cast::<bool>()));
        }
        pub unsafe extern "C" fn vad_accept(vad: Handle, samples: *const f32, _: i32) {
            *vad.cast_mut().cast::<bool>() = *samples != 0.0;
        }
        pub unsafe extern "C" fn vad_detected(vad: Handle) -> i32 {
            i32::from(*vad.cast::<bool>())
        }

        pub fn api() -> Api {
            Api {
                version,
                create_recognizer,
                destroy_recognizer: destroy,
                create_stream,
                destroy_stream,
                accept,
                decode,
                result,
                destroy_result,
                create_vad,
                destroy_vad,
                vad_accept,
                vad_detected,
                vad_clear: destroy,
                vad_reset: destroy,
            }
        }
    }

    #[test]
    fn audio_goes_through_vad_text_and_wake_phrase() {
        let engine = engine(Arc::new(fake::api()), Path::new("C:\\modele")).unwrap();
        let mut recognizer = (engine.recognizer)().unwrap();
        let wake = Wake::new("hej pizza").unwrap();
        let control = Arc::new(Mutex::new(Control { mode: Mode::Wake, wake, version: 0, flush: Vec::new() }));
        let (jobs, queue) = channel();
        let mut ears = Ears::new(engine.detector, control.clone(), jobs, Events::new(Box::new(|_: Event| {})), Arc::new(AtomicBool::new(false)));
        for loudness in [0.5, 0.25] {
            ears.feed(&vec![loudness; RATE as usize]);
            ears.feed(&vec![0.0; RATE as usize]);
        }
        let mut understanding = Understanding::default();
        let found: Vec<Event> =
            queue.try_iter().filter_map(|task| understanding.take(recognizer.as_mut(), task, &control)).collect();
        assert_eq!(found, [Event::Text { text: "włącz muzykę.".into(), wake: true, mode: Mode::Wake }]);
    }

    #[test]
    fn wrong_version_is_explained() {
        unsafe extern "C" fn old() -> *const c_char {
            c"1.0.0".as_ptr()
        }
        let api = Api { version: old, ..fake::api() };
        let message = engine(Arc::new(api), Path::new("C:\\modele")).err().unwrap();
        assert!(message.contains("w wersji 1.0.0"), "{message}");
    }

    #[test]
    fn bad_libraries_give_messages_not_panics() {
        let dir = std::env::temp_dir().join(format!("dockyard-voice-dll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(open(&dir).err().unwrap().contains("Brakuje pliku onnxruntime.dll"));
        std::fs::write(dir.join("onnxruntime.dll"), "to nie jest biblioteka").unwrap();
        assert!(open(&dir).err().unwrap().contains("uszkodzony"));
        std::fs::remove_dir_all(&dir).unwrap();

        // Prawdziwa biblioteka bez naszych funkcji.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let other = library(&system.join("kernel32.dll")).unwrap();
        let message = unsafe { Api::resolve(&|name| symbol(other, name)) }.err().unwrap();
        assert!(message.contains("SherpaOnnxGetVersionStr"), "{message}");
        assert!(loaded_elsewhere("kernel32.dll", Path::new("C:\\nasz\\kernel32.dll")).is_some());
        assert!(loaded_elsewhere("kernel32.dll", &system.join("kernel32.dll")).is_none());
        assert!(loaded_elsewhere("nie-ma-takiej.dll", &system).is_none());
    }

    /// Sprawdzian na prawdziwych modelach, bez głośników i mikrofonu: mowę robi synteza Windows.
    /// Niczego nie pobiera. Uruchom po pobraniu plików w aplikacji:
    /// `DOCKYARD_VOICE_MODELS=<folder> cargo test -p voice --release -- --ignored real_models --nocapture`
    #[test]
    #[ignore = "wymaga pobranych modeli (zmienna DOCKYARD_VOICE_MODELS) i polskich głosów Windows"]
    fn real_models() {
        let Some(dir) = std::env::var_os("DOCKYARD_VOICE_MODELS").map(PathBuf::from) else {
            return println!("pomijam: brak zmiennej DOCKYARD_VOICE_MODELS");
        };
        if !crate::models::installed(&dir) {
            return println!("pomijam: w {} nie ma kompletu plików", dir.display());
        }
        let started = Instant::now();
        let mut engine = load(&dir).unwrap();
        let mut recognizer = (engine.recognizer)().unwrap();
        println!("wczytanie: {:?}", started.elapsed());

        let wake = Wake::new("hej pizza").unwrap();
        let mut hear = |voice: &str, text: &str| {
            let pcm = synthesize(text, &SpeakOptions { voice: Some(voice.into()), rate: 1.0 }).unwrap();
            assert_eq!(pcm.rate, RATE);
            let mut samples: Vec<f32> = pcm.samples.iter().map(|&s| f32::from(s) / 32768.0).collect();
            samples.resize(samples.len() + RATE as usize, 0.0);
            engine.detector.reset();
            let mut segmenter = Segmenter::default();
            let utterance = samples
                .as_chunks::<WINDOW>()
                .0
                .iter()
                .find_map(|window| match segmenter.push(window, engine.detector.speech(window), 700, 20_000) {
                    Step::Ended(audio) => Some(audio),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("VAD nie znalazł wypowiedzi: {text}"));
            let started = Instant::now();
            let heard = recognizer.transcribe(&utterance);
            println!("{voice}: {:?} na {:.2} s dźwięku: {heard}", started.elapsed(), utterance.len() as f32 / RATE as f32);
            heard
        };
        for voice in ["Paulina", "Adam"] {
            let heard = hear(voice, "Hej pizza, włącz muzykę.");
            let found = wake.find(&heard).unwrap_or_else(|| panic!("hasło nierozpoznane: {heard}"));
            assert!(found.rest.to_lowercase().contains("muzyk"), "{heard}");
            for text in [
                "Pizza jest już gotowa.",
                "Zamów mi pizzę na kolację.",
                "Ta pizza była naprawdę dobra.",
                "Hej, ta pizza jest zimna.",
                "Hej, co słychać u ciebie?",
                "Jutro będzie padać deszcz.",
                "Włącz światło w kuchni.",
                "Hej, piwa się napijesz?",
                "Spotkanie zaczyna się o dziesiątej.",
                "Czy możesz mi pomóc z tym zadaniem?",
            ] {
                let heard = hear(voice, text);
                assert_eq!(wake.find(&heard), None, "fałszywe wybudzenie: {heard}");
            }
        }
    }
}
