//! Deklaracje C API sherpa-onnx w wersji [`VERSION`], tylko to, czego używamy.
//!
//! Struktury przepisane z crate'a `sherpa-onnx-sys` 2.0.4 (projekt k2-fsa/sherpa-onnx,
//! licencja Apache-2.0, https://www.apache.org/licenses/LICENSE-2.0). Kolejność i typy pól muszą
//! zgadzać się z biblioteką co do bajtu, dlatego przy zmianie wersji trzeba je sprawdzić od nowa.

use std::ffi::{c_char, c_void, CStr};

pub(crate) const VERSION: &str = "2.0.4";

type Str = *const c_char;

/// Pusta konfiguracja to same zera: biblioteka bierze wtedy wartości domyślne.
macro_rules! config {
    ($($name:ident { $($field:ident: $kind:ty),+ })+) => {$(
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub(crate) struct $name { $(pub $field: $kind),+ }
    )+};
}

config! {
    Transducer { encoder: Str, decoder: Str, joiner: Str }
    One { model: Str }
    Whisper { encoder: Str, decoder: Str, language: Str, task: Str, tail_paddings: i32, token_timestamps: i32, segment_timestamps: i32 }
    Canary { encoder: Str, decoder: Str, src_lang: Str, tgt_lang: Str, use_pnc: i32 }
    FireRed { encoder: Str, decoder: Str }
    Moonshine { preprocessor: Str, encoder: Str, uncached_decoder: Str, cached_decoder: Str, merged_decoder: Str }
    Lm { model: Str, scale: f32 }
    SenseVoice { model: Str, language: Str, use_itn: i32 }
    FunAsr { encoder_adaptor: Str, llm: Str, embedding: Str, tokenizer: Str, system_prompt: Str, user_prompt: Str, max_new_tokens: i32, temperature: f32, top_p: f32, seed: i32, language: Str, itn: i32, hotwords: Str }
    Qwen3 { conv_frontend: Str, encoder: Str, decoder: Str, tokenizer: Str, max_total_len: i32, max_new_tokens: i32, temperature: f32, top_p: f32, seed: i32, hotwords: Str }
    Cohere { encoder: Str, decoder: Str, language: Str, use_punct: i32, use_itn: i32 }
    Model { transducer: Transducer, paraformer: One, nemo_ctc: One, whisper: Whisper, tdnn: One, tokens: Str, num_threads: i32, debug: i32, provider: Str, model_type: Str, modeling_unit: Str, bpe_vocab: Str, telespeech_ctc: Str, sense_voice: SenseVoice, moonshine: Moonshine, fire_red_asr: FireRed, dolphin: One, zipformer_ctc: One, canary: Canary, wenet_ctc: One, omnilingual: One, medasr: One, funasr_nano: FunAsr, fire_red_asr_ctc: One, qwen3_asr: Qwen3, cohere_transcribe: Cohere, w2v_bert_ctc: One, kaldi_model_dir: Str }
    Features { sample_rate: i32, feature_dim: i32 }
    Homophones { dict_dir: Str, lexicon: Str, rule_fsts: Str }
    CtcFst { graph: Str, max_active: i32 }
    RecognizerConfig { feat_config: Features, model_config: Model, lm_config: Lm, decoding_method: Str, max_active_paths: i32, hotwords_file: Str, hotwords_score: f32, rule_fsts: Str, rule_fars: Str, blank_penalty: f32, hr: Homophones, ctc_fst_decoder_config: CtcFst }
    Silero { model: Str, threshold: f32, min_silence_duration: f32, min_speech_duration: f32, window_size: i32, max_speech_duration: f32 }
    VadConfig { silero_vad: Silero, sample_rate: i32, num_threads: i32, provider: Str, debug: i32, ten_vad: Silero }
}

impl Default for RecognizerConfig {
    fn default() -> Self {
        // SAFETY: same liczby i wskaźniki, dla których zero to poprawna wartość.
        unsafe { std::mem::zeroed() }
    }
}

impl Default for VadConfig {
    fn default() -> Self {
        // SAFETY: jak wyżej.
        unsafe { std::mem::zeroed() }
    }
}

/// Uchwyt obiektu biblioteki.
pub(crate) type Handle = *const c_void;

macro_rules! api {
    ($($field:ident = $symbol:literal: fn($($argument:ty),*) $(-> $result:ty)?;)+) => {
        /// Funkcje biblioteki. W testach podstawiamy własne.
        pub(crate) struct Api {
            $(pub $field: unsafe extern "C" fn($($argument),*) $(-> $result)?,)+
        }

        impl Api {
            /// `find` zwraca adres funkcji o danej nazwie.
            ///
            /// # Safety
            /// Adresy muszą wskazywać funkcje o sygnaturach z wersji [`VERSION`].
            pub unsafe fn resolve(find: &dyn Fn(&CStr) -> Option<*const c_void>) -> Result<Self, String> {
                Ok(Api {$(
                    $field: {
                        let address = find($symbol).ok_or_else(|| words::say!(
                            "Biblioteka rozpoznawania mowy jest w złej wersji: nie ma funkcji {}. Usuń ją i pobierz jeszcze raz.",
                            "The speech recognition library is the wrong version: there is no {} function. Delete it and download it again.",
                            $symbol.to_string_lossy()
                        ))?;
                        std::mem::transmute::<*const c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(address)
                    },
                )+})
            }
        }
    };
}

api! {
    version = c"SherpaOnnxGetVersionStr": fn() -> Str;
    create_recognizer = c"SherpaOnnxCreateOfflineRecognizer": fn(*const RecognizerConfig) -> Handle;
    destroy_recognizer = c"SherpaOnnxDestroyOfflineRecognizer": fn(Handle);
    create_stream = c"SherpaOnnxCreateOfflineStream": fn(Handle) -> Handle;
    destroy_stream = c"SherpaOnnxDestroyOfflineStream": fn(Handle);
    accept = c"SherpaOnnxAcceptWaveformOffline": fn(Handle, i32, *const f32, i32);
    decode = c"SherpaOnnxDecodeOfflineStream": fn(Handle, Handle);
    result = c"SherpaOnnxGetOfflineStreamResultAsJson": fn(Handle) -> Str;
    destroy_result = c"SherpaOnnxDestroyOfflineStreamResultJson": fn(Str);
    create_vad = c"SherpaOnnxCreateVoiceActivityDetector": fn(*const VadConfig, f32) -> Handle;
    destroy_vad = c"SherpaOnnxDestroyVoiceActivityDetector": fn(Handle);
    vad_accept = c"SherpaOnnxVoiceActivityDetectorAcceptWaveform": fn(Handle, *const f32, i32);
    vad_detected = c"SherpaOnnxVoiceActivityDetectorDetected": fn(Handle) -> i32;
    vad_clear = c"SherpaOnnxVoiceActivityDetectorClear": fn(Handle);
    vad_reset = c"SherpaOnnxVoiceActivityDetectorReset": fn(Handle);
}

impl Api {
    pub fn version(&self) -> String {
        // SAFETY: funkcja bez argumentów, oddaje stały napis albo nic.
        let text = unsafe { (self.version)() };
        if text.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Liczby wyliczone z deklaracji w źródłach, dla 64 bitów.
    #[test]
    fn structures_match_the_c_layout() {
        assert_eq!(size_of::<Whisper>(), 48);
        assert_eq!(size_of::<FunAsr>(), 88);
        assert_eq!(size_of::<Qwen3>(), 64);
        assert_eq!(size_of::<Model>(), 520);
        assert_eq!(size_of::<RecognizerConfig>(), 640);
        assert_eq!(size_of::<Silero>(), 32);
        assert_eq!(size_of::<VadConfig>(), 88);

        assert_eq!(offset_of!(Model, tdnn), 88);
        assert_eq!(offset_of!(Model, tokens), 96);
        assert_eq!(offset_of!(Model, num_threads), 104);
        assert_eq!(offset_of!(Model, model_type), 120);
        assert_eq!(offset_of!(Model, sense_voice), 152);
        assert_eq!(offset_of!(Model, funasr_nano), 312);
        assert_eq!(offset_of!(Model, kaldi_model_dir), 512);
        assert_eq!(offset_of!(RecognizerConfig, model_config), 8);
        assert_eq!(offset_of!(RecognizerConfig, lm_config), 528);
        assert_eq!(offset_of!(RecognizerConfig, decoding_method), 544);
        assert_eq!(offset_of!(RecognizerConfig, hr), 600);
        assert_eq!(offset_of!(RecognizerConfig, ctc_fst_decoder_config), 624);
        assert_eq!(offset_of!(Silero, window_size), 20);
        assert_eq!(offset_of!(VadConfig, sample_rate), 32);
        assert_eq!(offset_of!(VadConfig, ten_vad), 56);
    }
}
