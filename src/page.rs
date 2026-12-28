//! Nasze strony w oknach. Przeglądarka domyślnie daje każdemu oknu osobny proces, a okien mamy kilkanaście,
//! prawie zawsze schowanych. Wszystkie pokazują tę samą, naszą witrynę, więc wystarcza im jeden.

use crate::{language, live, voice::Voice};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Manager, Webview, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry,
};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    },
    ProcessFailedEventHandler,
};
use webview2_core::Interface;

/// Początek to domyślne ustawienia wry, które przy własnych trzeba powtórzyć. Okna o różnych ustawieniach
/// nie mogą dzielić przeglądarki, więc każde nasze powstaje przez `window`.
const SETTINGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
    --autoplay-policy=no-user-gesture-required --process-per-site";

/// Strona, która pada raz za razem, nie może wczytywać się bez końca.
const TRIES: usize = 4;
const WITHIN: Duration = Duration::from_secs(60);

pub fn window<'a>(app: &'a AppHandle, label: &str, file: &str) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    let page = WebviewWindowBuilder::new(app, label, WebviewUrl::App(file.into())).additional_browser_args(SETTINGS).initialization_script(language::script());
    page.browser_accelerator_keys(false) // F5, Ctrl+F i Ctrl+P należą do przeglądarki, a to jest program
}

/// Strona wczytuje się, wiedząc, że nikt jej nie widzi. Inaczej uznałaby na przykład nowości za przeczytane.
pub fn cover(window: &WebviewWindow) {
    let webview: &Webview = window.as_ref();
    let _ = webview.hide();
}

/// Schowana strona nie rysuje i oddaje pamięć, z której nie korzysta. Samo schowanie okna by tego nie zrobiło.
pub fn sleep(window: &WebviewWindow, on: bool) {
    let webview: &Webview = window.as_ref();
    let _ = if on { webview.hide() } else { webview.show() };
    let _ = window.with_webview(move |webview| {
        let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        let set = unsafe { webview.controller().CoreWebView2() }
            .and_then(|core| core.cast::<ICoreWebView2_19>())
            .and_then(|core| unsafe { core.SetMemoryUsageTargetLevel(level) });
        if let Err(e) = set {
            eprintln!("pamięć strony: {e}");
        }
    });
}

/// Wspólny proces to też wspólna awaria, więc każda strona wczytuje się po niej sama.
pub fn revive() -> TauriPlugin<Wry> {
    Builder::new("strony").on_webview_ready(|webview| {
        if webview.label() == crate::music::PLAYER {
            return; // ma własną przeglądarkę
        }
        let (label, app) = (webview.label().to_owned(), webview.app_handle().clone());
        let _ = webview.with_webview(move |webview| {
            let falls = Mutex::new(VecDeque::new());
            let failed = ProcessFailedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                unsafe { args.ProcessFailedKind(&mut kind)? };
                eprintln!("strona {label}: awaria {}", kind.0);
                if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    return Ok(());
                }
                if let Some(voice) = app.try_state::<Voice>().filter(|_| label == live::WINDOW) {
                    voice.page_lost();
                }
                if again(&mut falls.lock().unwrap(), Instant::now()) {
                    unsafe { core.Reload()? };
                }
                Ok(())
            }));
            let added = unsafe { webview.controller().CoreWebView2().and_then(|core| core.add_ProcessFailed(&failed, &mut 0)) };
            if let Err(e) = added {
                eprintln!("pilnowanie strony: {e}");
            }
        });
    }).build()
}

/// Czy po tej awarii próbować jeszcze raz.
fn again(falls: &mut VecDeque<Instant>, now: Instant) -> bool {
    while falls.front().is_some_and(|at| now.duration_since(*at) > WITHIN) {
        falls.pop_front();
    }
    falls.push_back(now);
    falls.len() <= TRIES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_that_keeps_falling_is_left_alone_for_a_while() {
        let (mut falls, start) = (VecDeque::new(), Instant::now());
        let tries: Vec<bool> = (0..6).map(|i| again(&mut falls, start + Duration::from_secs(i))).collect();
        assert_eq!(tries, [true, true, true, true, false, false]);
        assert!(again(&mut falls, start + Duration::from_secs(120)));
    }
}
