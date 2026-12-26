//! Głośność samego odtwarzacza. Windows osobno prowadzi odtwarzacze, a osobno głośność programów, i różnie je
//! nazywa, więc trzeba je ze sobą powiązać. Przeglądarka ma jedną głośność na wszystkie karty.

use super::{is_view, pick, Music, Shared};
use crate::{aeri, browsers, quick::Quick, Reply};
use controls::{
    audio::{App, Volume},
    media::Session,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Loudness {
    /// Numer programu w sterowaniu dźwiękiem.
    #[serde(skip)]
    id: String,
    #[serde(flatten)]
    volume: Volume,
}

/// Program, z którego słychać ten odtwarzacz. `ours` to nasz własny plik exe: w nim gra okno YouTube Music.
fn find<'a>(session: &Session, own: Option<&str>, apps: &'a [App], ours: &str) -> Option<&'a App> {
    let mine = own == Some(session.id.as_str());
    if is_view(session) && !mine {
        return None; // pod tą nazwą gra każdy program z wbudowaną przeglądarką
    }
    let browser = browsers::exe_of(&session.app);
    apps.iter().find(|app| {
        let Some(program) = &app.program else { return false };
        let file = program.exe.rsplit('\\').next().unwrap_or_default();
        if mine && is_view(session) {
            return program.exe.eq_ignore_ascii_case(ours);
        }
        program.app_id.as_deref().is_some_and(|id| id.eq_ignore_ascii_case(&session.app))
            || same_file(file, &session.app)
            || browser.is_some_and(|exe| file.eq_ignore_ascii_case(exe))
            || (aeri::is_session(&session.app) && aeri::is_session(file))
    })
}

/// Zwykły program przedstawia się nazwą albo ścieżką pliku, a z instalatora Electrona identyfikatorem,
/// którego ostatni człon to jego nazwa: „com.github.th-ch.youtube-music” gra w „YouTube Music.exe”.
fn same_file(file: &str, app: &str) -> bool {
    let plain = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let stem = plain(file.rsplit_once('.').map_or(file, |(stem, _)| stem));
    let last = app.rsplit(['\\', '/']).next().unwrap_or(app);
    let ending = last.rsplit('.').next().unwrap_or(last);
    last.eq_ignore_ascii_case(file) || (!stem.is_empty() && [last, ending].iter().any(|name| plain(name) == stem))
}

impl Shared {
    fn loudness(&self) -> Option<Loudness> {
        let apps = self.app.try_state::<Quick>()?.known();
        let ours = std::env::current_exe().unwrap_or_default();
        let others = self.others();
        let board = self.board.lock().unwrap();
        let own = board.own.as_deref();
        let session = pick(&board.sessions, own, others)?;
        let app = find(session, own, &apps, &ours.to_string_lossy())?;
        Some(Loudness { id: app.id.clone(), volume: app.volume })
    }

    /// Mówi paskom, gdy zmieniła się głośność albo sam odtwarzacz.
    pub(super) fn tell_loudness(&self) {
        let mut loud = self.loud.lock().unwrap();
        let now = self.loudness();
        if *loud != now {
            *loud = now.clone();
            let _ = self.app.emit("music-volume", now);
        }
    }
}

/// Wołane po każdej zmianie głośności w Windows.
pub fn changed(app: &AppHandle) {
    if let Some(music) = app.try_state::<Music>() {
        music.shared.tell_loudness();
    }
}

#[tauri::command]
pub async fn music_volume(app: AppHandle) -> Option<Loudness> {
    app.state::<Music>().shared.loudness()
}

/// Kółko myszy nad widgetem muzyki: ciszej gra tylko odtwarzacz, reszta komputera bez zmian.
#[tauri::command]
pub async fn music_turn(app: AppHandle, by: i8) -> Reply<()> {
    super::off_thread(move || {
        let id = app.state::<Music>().shared.loudness().ok_or_else(|| words::pick("Ten odtwarzacz nie otworzył jeszcze dźwięku.", "This player has not opened its sound yet."))?.id;
        app.state::<Quick>().turn_app(id, by)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{super::tests::session, *};
    use controls::program::Program;

    fn apps(list: &[(&str, Option<&str>)]) -> Vec<App> {
        let app = |(exe, app_id): &(&str, Option<&str>)| {
            let program = Program { exe: (*exe).into(), app_id: app_id.map(Into::into) };
            App { id: exe.to_lowercase(), program: Some(program), volume: Volume { level: 50, muted: false } }
        };
        let system = App { id: "system".into(), program: None, volume: Volume { level: 100, muted: false } };
        [system].into_iter().chain(list.iter().map(app)).collect()
    }

    #[test]
    fn player_is_matched_with_the_program_that_makes_the_sound() {
        const OURS: &str = r"D:\Dockyard.exe";
        let apps = apps(&[
            (r"C:\Discord\Discord.exe", None),
            (r"C:\Programs\ytm-rs\ytm-rs.exe", None),
            (r"C:\Brave\brave.exe", None),
            (r"C:\Chrome\chrome.exe", None),
            (r"C:\Apps\Spotify.exe", Some("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")),
            (r"C:\Apps\YouTube Music.exe", None),
            (r"D:\dockyard.exe", None),
        ]);
        let found = |id: &str, own| find(&session(id, "Utwór", true, 1), own, &apps, OURS).map(|app| app.id.rsplit('\\').next().unwrap());
        assert_eq!(found("ytm-rs.exe", None), Some("ytm-rs.exe"));
        assert_eq!(found("Aeri", None), Some("ytm-rs.exe"));
        assert_eq!(found("Brave", None), Some("brave.exe"));
        assert_eq!(found("Chrome.UserData.Profile1", Some("Chrome.UserData.Profile1")), Some("chrome.exe"));
        assert_eq!(found("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", None), Some("spotify.exe"));
        assert_eq!(found("Spotify.exe", None), Some("spotify.exe"));
        assert_eq!(found("com.github.th-ch.youtube-music", None), Some("youtube music.exe"));
        assert_eq!(found(super::super::WEBVIEW, Some(super::super::WEBVIEW)), Some("dockyard.exe"));
        // Cudzego programu nie ruszamy, a gdy nie wiadomo którego, to żadnego.
        assert_eq!(found(super::super::WEBVIEW, None), None);
        assert_eq!(found("vlc.exe", None), None);
        assert_eq!(found("MSEdge", None), None);
    }
}
