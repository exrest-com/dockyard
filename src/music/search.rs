//! „Puść Queen”: otwiera wyniki YouTube w przeglądarce człowieka, klika pierwszy film i sprawdza
//! w Windows, że naprawdę gra. Aeri nie ma opisanego sposobu na otwarcie utworu z zewnątrz, więc szukamy
//! zawsze w przeglądarce.

use super::{choice, is_sign_in, Music, Shared};
use crate::{browsers, Reply};
use agent_api::{Host, Output, Toolbox};
use controls::media::{Action, Media, Session};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, Url};

const RESULTS: &str = "https://www.youtube.com/results";
/// Dłuższe zapytanie to już nie tytuł, tylko pomyłka.
const LONGEST: usize = 100;
/// Tyle strona ma na pokazanie wyników, a po pierwszej części tego czasu szukamy też poza ekranem.
const LISTING: Duration = Duration::from_secs(8);
const NEARBY: Duration = Duration::from_secs(3);
/// Tyle film ma na start.
const STARTING: Duration = Duration::from_secs(10);
/// Tyle czekamy na właściwy tytuł, gdy przeglądarka gra już coś nowego, np. reklamę przed filmem.
const NAMING: Duration = Duration::from_secs(3);
/// Po takim czasie naciskamy odtwarzanie, jeśli film sam nie ruszył.
const NUDGE: Duration = Duration::from_millis(2500);
const PAUSING: Duration = Duration::from_secs(1);
const STEP: Duration = Duration::from_millis(100);
/// Ile kolejnych filmów próbujemy kliknąć.
const TRIES: usize = 3;
/// Tyle znaków widoku dostaje model, gdy coś się nie udało.
const EXCERPT: usize = 3000;
const STOPPED: &str = "Stopped by the user.";
/// Numer ostatniej prośby o utwór.
static LATEST: AtomicU64 = AtomicU64::new(0);

/// Znajduje film i zaczyna go odtwarzać. Mówi, co naprawdę gra.
pub fn play(app: &AppHandle, desktop: &dyn Toolbox, query: &str, with: Option<&str>, host: &dyn Host) -> Reply<String> {
    let (shared, media) = (app.state::<Music>().shared.clone(), app.state::<Music>().media.clone());
    let query = shorten(query);
    let number = LATEST.fetch_add(1, Relaxed) + 1;
    host.step(&words::say!("Szukam „{query}”", "Looking for “{query}”"));
    // „Na YouTube” to nie przeglądarka, a przeglądarkę wybraną do muzyki człowiek już raz wskazał.
    let named = with.map(str::trim).filter(|name| !name.is_empty() && !name.to_lowercase().contains("youtube"));
    let with = named.or_else(|| browsers::find(choice(app)).map(|browser| browser.name));
    let screen = Screen { desktop, host: &Quiet(host) };
    let page = screen.search(&query, with)?;

    // Przeglądarka ma w Windows jeden odtwarzacz na wszystkie karty, więc gdy zagra nowa, starej nie da się
    // już wstrzymać. Muzyka z innych programów gra, dopóki nie zacznie się film.
    let silenced = shared.hush(&media, &page.program, host);
    let before = shared.sessions();
    let done = screen.click(&page).and_then(|film| {
        let session = shared.confirm(&media, &before, &page.program, film, host).map_err(|e| {
            if host.stopped() {
                shared.catch(&media, number, before.clone(), page.program.clone(), film.clone());
            }
            screen.explain(&page, e)
        })?;
        Ok(report(&session, film) + &shared.pause_others(&media, &session.id))
    });
    match done {
        Ok(text) => Ok(text),
        Err(e) => {
            // Po „Stop” ma być cicho.
            if let Some(old) = silenced.filter(|_| !host.stopped()) {
                let same = shared.sessions().iter().any(|now| now.id == old.id && now.title == old.title && !now.playing);
                let _ = same.then(|| media.order(&old.id, Action::Play));
            }
            Err(e)
        }
    }
}

/* ---- strona ---- */

/// Człowiek widzi nasze dwa kroki zamiast adresu i nazw klikanych elementów.
struct Quiet<'a>(&'a dyn Host);

impl Host for Quiet<'_> {
    fn step(&self, _: &str) {}
    fn stopped(&self) -> bool {
        self.0.stopped()
    }
    fn confirm(&self, question: &str) -> bool {
        self.0.confirm(question)
    }
    fn confirm_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
        self.0.confirm_while(question, wanted)
    }
    fn trusts(&self) -> bool {
        self.0.trusts()
    }
    fn touch(&self, place: [i32; 4]) {
        self.0.touch(place);
    }
    fn working(&self, on: bool) {
        self.0.working(on);
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Film {
    /// Cała nazwa linku; po niej silnik znajdzie go jeszcze raz.
    label: String,
    title: String,
}

/// Otwarte wyniki.
#[derive(Debug)]
struct Page {
    window: String,
    program: String,
    films: Vec<Film>,
}

struct Screen<'a> {
    desktop: &'a dyn Toolbox,
    host: &'a Quiet<'a>,
}

impl Screen<'_> {
    fn call(&self, name: &str, args: Value) -> Output {
        self.desktop.call(name, &args, self.host)
    }

    /// Otwiera wyniki i czeka na pierwszy film.
    fn search(&self, query: &str, with: Option<&str>) -> Reply<Page> {
        let address = address(query);
        let mut view = self.call("open", match with {
            Some(with) => json!({ "what": address, "with": with }),
            None => json!({ "what": address }),
        });
        if view.failed {
            return Err(view.text);
        }
        let (window, program) = window(&view.text).ok_or("The browser was asked to open YouTube, but its window did not appear. Nothing was played.")?;
        let since = Instant::now();
        loop {
            if self.host.stopped() {
                return Err(STOPPED.into());
            }
            if let Some(wall) = wall(&view.text) {
                return Err(wall.into());
            }
            if page(&view.text).is_some_and(|url| shows(&url, query)) {
                let films = films(&view.text);
                if !films.is_empty() {
                    return Ok(Page { window, program, films });
                }
            }
            if since.elapsed() > LISTING {
                return Err(format!(
                    "Nothing was played: no video was recognized on the YouTube results page. If a fitting one is below, \
                     click it with `act`. On the screen:\n{}",
                    clip(&view.text)
                ));
            }
            thread::sleep(STEP);
            view = self.call("look", json!({ "window": window, "all": since.elapsed() > NEARBY }));
        }
    }

    /// Klika pierwszy film, który da się kliknąć. Nazwa zamiast numeru, bo wtedy silnik czeka, aż strona się
    /// ustali, i sam pomija reklamy, rozpoznając je po otoczeniu.
    fn click<'a>(&self, page: &'a Page) -> Reply<&'a Film> {
        for film in page.films.iter().take(TRIES) {
            self.host.0.step(&words::say!("Puszczam „{}”", "Playing “{}”", film.title));
            let done = self.call("act", json!({ "steps": [{ "do": "click", "on": film.label }], "look": false }));
            if !done.failed {
                return Ok(film);
            }
            if self.host.stopped() || !done.text.contains("nothing suitable is named") {
                let (why, view) = done.text.split_once('\n').unwrap_or((&done.text, ""));
                return Err(format!("Nothing was played. {why} On the screen:\n{}", clip(view)));
            }
        }
        Err("Nothing was played: the videos on the YouTube results page could not be clicked.".into())
    }

    /// Dopisuje do niepowodzenia, co jest na ekranie.
    fn explain(&self, page: &Page, why: String) -> String {
        if self.host.stopped() {
            return STOPPED.into();
        }
        let view = self.call("look", json!({ "window": page.window })).text;
        match wall(&view) {
            Some(wall) => wall.into(),
            None => format!("{why} On the screen:\n{}", clip(&view)),
        }
    }
}

/// Jedna linia rozsądnej długości.
fn shorten(query: &str) -> String {
    let line = query.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(LONGEST).collect::<String>().trim_end().into()
}

fn address(query: &str) -> String {
    Url::parse_with_params(RESULTS, [("search_query", query)]).map(String::from).unwrap_or_default()
}

fn clip(text: &str) -> String {
    text.chars().take(EXCERPT).collect()
}

/// Numer okna i plik programu z nagłówka widoku: `Window 123 "Tytuł" chrome.exe [active]`.
fn window(view: &str) -> Option<(String, String)> {
    let line = view.lines().find_map(|line| line.strip_prefix("Window "))?;
    let (id, rest) = line.split_once(' ')?;
    let program = rest.rsplit_once("\" ")?.1;
    Some((id.into(), program.split(" [").next()?.trim().into()))
}

/// Linie widoku bez wcięcia i numeru.
fn elements(view: &str) -> impl Iterator<Item = &str> {
    view.lines().filter_map(|line| line.trim_start().strip_prefix('#')?.split_once(' ').map(|(_, element)| element))
}

/// Adres strony w oknie. Ramki w jej środku są dalej, a wnętrze samej przeglądarki nie ma adresu http.
fn page(view: &str) -> Option<Url> {
    elements(view).filter(|element| element.starts_with("doc ")).find_map(|element| {
        let (_, value) = element.rsplit_once("= \"")?;
        let url: Url = value.split(['"', '…']).next()?.parse().ok()?;
        matches!(url.scheme(), "https" | "http").then_some(url)
    })
}

/// Czy to wyniki dla tego zapytania, a nie strona, która była w oknie wcześniej. Długi adres jest w widoku
/// ucięty, czasem w połowie litery.
fn shows(url: &Url, query: &str) -> bool {
    let shown = url.query_pairs().find(|(key, _)| key == "search_query").map(|(_, value)| value.into_owned());
    let whole = |text: String| text.split(['%', '\u{fffd}']).next().unwrap_or_default().trim_end().to_owned();
    let is_results = url.host_str().is_some_and(super::is_youtube) && url.path() == "/results";
    is_results && shown.is_some_and(|shown| shown == query || Some(whole(shown)).is_some_and(|part| !part.is_empty() && query.starts_with(&part)))
}

/// Okno, na które musi odpowiedzieć sam człowiek.
fn wall(view: &str) -> Option<&'static str> {
    const CONSENT: &str = "Nothing is playing yet: YouTube is showing its consent window in the browser. Only the user can \
        answer it, so do not click it. Ask them to choose there and then to repeat the request.";
    const SIGN_IN: &str = "Nothing is playing yet: the page wants the user to sign in or to prove they are not a bot. Only \
        the user can do that, so do not click it. Ask them to do it and then to repeat the request.";
    let url = page(view);
    let host = url.as_ref().and_then(Url::host_str).unwrap_or_default();
    let says = |texts: &[&str]| texts.iter().any(|text| view.contains(text));
    if host.starts_with("consent.") || says(&["Zanim przejdziesz do YouTube", "Before you continue to YouTube"]) {
        Some(CONSENT)
    } else if is_sign_in(host) || says(&["że nie jesteś botem", "confirm you’re not a bot", "confirm you're not a bot"]) { // napisy YouTube, bez tłumaczenia
        Some(SIGN_IN)
    } else {
        None
    }
}

/// Filmy z wyników, w kolejności na stronie. Silnik nie podaje adresów linków, ale nazwa linku do filmu kończy
/// się czasem trwania; kanały, playlisty, miksy, transmisje i Shorts go nie mają.
fn films(view: &str) -> Vec<Film> {
    let mut films: Vec<(Film, bool)> = Vec::new();
    // Podpis reklamy stoi zaraz za jej tytułem.
    let mut last_is_film = false;
    for element in elements(view) {
        if let Some(link) = element.strip_prefix("link \"") {
            let film = film(link);
            last_is_film = film.is_some();
            films.extend(film.map(|film| (film, false)));
        } else if last_is_film && element.split(['"', '|']).any(is_ad) {
            films.last_mut().into_iter().for_each(|(_, ad)| *ad = true);
        }
    }
    films.into_iter().filter(|(_, ad)| !ad).map(|(film, _)| film).collect()
}

/// Link do filmu z reszty linii: `Tytuł 5 minut i 59 sekund" | 5:59 [focused]`. Tytuł też może mieć cudzysłów.
fn film(link: &str) -> Option<Film> {
    let ends = |rest: &str| rest.is_empty() || rest.starts_with(" | ") || rest.starts_with(" [");
    link.match_indices('"').filter(|(at, _)| ends(&link[at + 1..])).find_map(|(at, _)| {
        let label = &link[..at];
        Some(Film { label: label.into(), title: untimed(label)?.into() })
    })
}

/// Nazwa bez czasu trwania na końcu; puste, gdy go nie ma.
fn untimed(label: &str) -> Option<&str> {
    const UNITS: [&str; 15] = [
        "godzina", "godziny", "godzin", "minuta", "minuty", "minut", "sekunda", "sekundy", "sekund",
        "hour", "hours", "minute", "minutes", "second", "seconds",
    ];
    let part = |text: &'_ str| -> Option<usize> {
        let (before, unit) = text.rsplit_once(' ')?;
        let (title, number) = before.rsplit_once(' ')?;
        let fits = UNITS.contains(&unit) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        fits.then_some(title.len())
    };
    let mut title = &label[..part(label)?];
    loop {
        let joined = [" i", " and", ","].iter().find_map(|word| title.strip_suffix(word)).unwrap_or(title);
        match part(joined.trim_end_matches(',')) {
            Some(end) => title = &title[..end],
            None => break,
        }
    }
    Some(title.trim_end()).filter(|title| !title.is_empty())
}

fn is_ad(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let after = |word: &str| text.strip_prefix(word).map(str::trim_start);
    // Za „Sponsorowane” bywa doklejona nazwa kanału; „Reklama” i „Ad” zaczynają też zwykłe opisy.
    ["sponsorowane", "sponsored"].iter().any(|word| text.split(' ').next() == Some(word))
        || ["reklama", "ad"].iter().any(|word| after(word).is_some_and(|rest| rest.is_empty() || rest.starts_with(['·', '•'])))
}

/* ---- odtwarzacz ---- */

/// Czy odtwarzacz `app` to program z pliku `program`: `chrome.exe` zgłasza się jako „Chrome”, a Firefox
/// szesnastoma cyframi.
fn belongs(app: &str, program: &str) -> bool {
    let (app, program) = (app.to_lowercase(), program.to_lowercase());
    let name = program.strip_suffix(".exe").unwrap_or(&program);
    let hash = name == "firefox" && app.len() == 16 && app.bytes().all(|b| b.is_ascii_hexdigit());
    hash || (!name.is_empty() && app.strip_prefix(name).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric)))
}

/// To, co zaczęło grać w tym programie od chwili `before`.
fn fresh<'a>(before: &[Session], now: &'a [Session], program: &str) -> Option<&'a Session> {
    let same = |session: &Session| before.iter().any(|old| old.id == session.id && old.playing && old.title == session.title);
    now.iter().find(|session| session.playing && belongs(&session.app, program) && !same(session))
}

/// Czy odtwarzacz gra kliknięty film. W nazwie linku za tytułem bywa jeszcze kanał i liczba wyświetleń.
fn is_film(session: &Session, title: &str) -> bool {
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let own = plain(&session.title);
    !own.is_empty() && plain(title).strip_prefix(&own).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

fn report(session: &Session, film: &Film) -> String {
    let by = if session.artist.is_empty() { String::new() } else { format!(" by {}", session.artist) };
    let note = if is_film(session, &film.title) { "" } else { " The player shows another title than the clicked video; it may be an advert before it." };
    format!("Playing: \"{}\"{by}.{note}", session.title)
}

impl Shared {
    fn sessions(&self) -> Vec<Session> {
        self.board.lock().unwrap().sessions.clone()
    }

    /// Wstrzymuje to, co gra w tym programie, i czeka na skutek.
    fn hush(&self, media: &Media, program: &str, host: &dyn Host) -> Option<Session> {
        let old = self.sessions().into_iter().find(|session| session.playing && belongs(&session.app, program))?;
        media.order(&old.id, Action::Pause).ok()?;
        let since = Instant::now();
        while since.elapsed() < PAUSING && !host.stopped() && self.sessions().iter().any(|now| now.id == old.id && now.playing) {
            thread::sleep(STEP);
        }
        Some(old)
    }

    /// Czeka, aż Windows zgłosi, że kliknięty film gra.
    fn confirm(&self, media: &Media, before: &[Session], program: &str, film: &Film, host: &dyn Host) -> Reply<Session> {
        let since = Instant::now();
        let mut other: Option<Instant> = None;
        let mut nudged = false;
        while since.elapsed() < STARTING {
            if host.stopped() {
                return Err(STOPPED.into());
            }
            let now = self.sessions();
            if let Some(session) = fresh(before, &now, program) {
                let first = *other.get_or_insert_with(Instant::now);
                if is_film(session, &film.title) || first.elapsed() > NAMING {
                    self.board.lock().unwrap().asked = Some(session.id.clone());
                    return Ok(session.clone());
                }
            }
            let quiet = |session: &&Session| !session.playing && session.can.play && belongs(&session.app, program);
            if let Some(session) = now.iter().find(quiet).filter(|session| !nudged && is_film(session, &film.title)) {
                if since.elapsed() > NUDGE {
                    nudged = true;
                    let _ = media.order(&session.id, Action::Play);
                }
            }
            thread::sleep(STEP);
        }
        Err(format!("Clicked \"{}\", but Windows does not report that it is playing, so do not say that it is.", film.title))
    }

    /// Film kliknięty tuż przed „Stop” zacznie grać dopiero, gdy strona się wczyta. Wstrzymuje go wtedy.
    /// Następna prośba sama ucisza to, co gra, i może dotyczyć tego samego filmu.
    fn catch(self: &Arc<Self>, media: &Media, number: u64, before: Vec<Session>, program: String, film: Film) {
        let (shared, media) = (self.clone(), media.clone());
        thread::spawn(move || {
            let since = Instant::now();
            while since.elapsed() < STARTING && LATEST.load(Relaxed) == number {
                let now = shared.sessions();
                if let Some(session) = fresh(&before, &now, &program) {
                    // Inny tytuł to zwykle reklama przed filmem.
                    shared.board.lock().unwrap().asked = Some(session.id.clone());
                    if is_film(session, &film.title) {
                        return drop(media.order(&session.id, Action::Pause));
                    }
                }
                thread::sleep(STEP);
            }
        });
    }

    /// Dwie rzeczy nie mogą grać naraz. Zwraca dopisek o tym, co ucichło.
    fn pause_others(&self, media: &Media, new: &str) -> String {
        let old: Vec<Session> = self.sessions().into_iter().filter(|session| session.playing && session.id != new).collect();
        let tell = |session: &Session| match media.order(&session.id, Action::Pause) {
            Ok(()) => format!(" Paused what was playing before: \"{}\".", session.title),
            Err(_) => format!(" \"{}\" from another program is still playing and could not be paused.", session.title),
        };
        old.iter().map(tell).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::session, *};
    use agent_api::Tool;
    use std::sync::Mutex;

    const QUERY: &str = "Queen Bohemian Rhapsody";
    const HEAD: &str = "Window 77 \"Queen Bohemian Rhapsody - YouTube - Google Chrome\" chrome.exe [active]\n";
    const DOC: &str = "#5 doc \"Queen - YouTube\" = \"https://www.youtube.com/results?search_query=Queen+Bohemian+Rhapsody\"\n";

    fn titles(view: &str) -> Vec<String> {
        films(view).into_iter().map(|film| film.title).collect()
    }

    #[test]
    fn query_is_encoded_and_limited() {
        let after = |query: &str| address(&shorten(query)).strip_prefix("https://www.youtube.com/results?search_query=").unwrap().to_owned();
        assert_eq!(after("  Queen \n Bohemian  Rhapsody "), "Queen+Bohemian+Rhapsody");
        assert_eq!(after("Żółć & sól #1 100% a+b=c?"), "%C5%BB%C3%B3%C5%82%C4%87+%26+s%C3%B3l+%231+100%25+a%2Bb%3Dc%3F");
        assert_eq!(after("\" --x"), "%22+--x");
        assert_eq!(shorten(&"ż".repeat(500)).chars().count(), LONGEST);
        assert_eq!(shorten("  "), "");
    }

    #[test]
    fn only_these_results_count() {
        let on = |url: &str, query: &str| shows(&url.parse().unwrap(), query);
        for query in [QUERY, "Żółć & sól #1 100%", "50% x"] {
            assert!(on(&address(query), query), "{query}");
            assert!(!on(&address("Abba"), query), "{query}");
        }
        // Widok ucina adres po 160 znakach.
        let long = shorten(&"żółta łódź ".repeat(20));
        for end in 100..160 {
            assert!(on(&address(&long)[..end], &long), "{end}");
        }
        assert!(!on("https://www.youtube.com/watch?v=abc", QUERY));
        assert!(!on("https://example.com/results?search_query=Queen+Bohemian+Rhapsody", QUERY));
    }

    #[test]
    fn window_and_page_come_from_the_view() {
        let note = "Chrome profile used: \"Dom\". Available profiles: \"Dom\", \"Praca\".\n";
        assert_eq!(window(&format!("{note}{HEAD}{DOC}")), Some(("77".into(), "chrome.exe".into())));
        assert_eq!(window("Window 5 \"a\" b\" msedge.exe\n"), Some(("5".into(), "msedge.exe".into())));
        assert_eq!(window("Opened, but no new window appeared within 5 s. Open windows:\n77 \"x\" chrome.exe"), None);
        let view = format!("{HEAD}#1 doc \"Vivaldi\" = \"chrome-extension://x/window.html\"\n {DOC}  #9 doc = \"https://accounts.google.com/x\"\n");
        assert_eq!(page(&view).unwrap().path(), "/results");
        assert_eq!(page(HEAD), None);
    }

    #[test]
    fn duration_tells_a_film() {
        for (label, title) in [
            ("Queen – Bohemian Rhapsody 5 minut i 59 sekund", "Queen – Bohemian Rhapsody"),
            ("Queen – Bohemian Rhapsody 5 minutes, 59 seconds", "Queen – Bohemian Rhapsody"),
            ("Koncert 1 godzina, 2 minuty i 3 sekundy", "Koncert"),
            ("Koncert 1 hour, 2 minutes and 3 seconds", "Koncert"),
            ("Ja i 45 sekund", "Ja i"),
            ("Raz, dwa 1 minuta", "Raz, dwa"),
        ] {
            assert_eq!(untimed(label), Some(title), "{label}");
        }
        for other in [
            "Queen Official",
            "Mix – Queen",
            "Queen: największe przeboje",
            "Queen na żywo, 1,2 mln wyświetleń – odtwórz film Short",
            "Queen live, 12 million views - play Short",
            "5 minut",
            "5:59",
            "minut",
            "",
        ] {
            assert_eq!(untimed(other), None, "{other}");
        }
    }

    #[test]
    fn first_real_film_is_chosen() {
        let view = format!(
            "{HEAD}#1 tab \"Queen 5 minut\"\n{DOC}\
             #6 link \"Tani sklep\"\n#7 \"Sponsorowane · sklep.example\"\n\
             #8 link \"Bilety Queen 30 sekund\"\n#9 \"Sponsorowane Bileteria\"\n#10 link \"Bileteria\"\n\
             #11 link \"Queen Official\"\n#12 link \"Mix – Queen\"\n\
             #13 link \"Queen na scenie, 3 mln wyświetleń – odtwórz film Short\"\n\
             #14 link \"\"Bohemian Rhapsody\" | Queen 5 minut i 59 sekund\" | 5:59 [focused]\n#15 link \"Queen Official\"\n\
             #16 link \"Inny sklep\"\n#17 \"Sponsored\"\n#18 link \"Queen Live 1 godzina\"\n"
        );
        assert_eq!(titles(&view), ["\"Bohemian Rhapsody\" | Queen", "Queen Live"]);
        assert_eq!(films(&view)[0].label, "\"Bohemian Rhapsody\" | Queen 5 minut i 59 sekund");
        assert!(is_ad("Reklama") && is_ad("Ad · Shop") && !is_ad("Reklama Apart 2025") && !is_ad("Adam") && !is_ad(""));
    }

    #[test]
    fn walls_are_left_to_the_user() {
        let doc = |url: &str| format!("{HEAD}#1 doc \"YouTube\" = \"{url}\"\n");
        assert!(wall(&doc("https://consent.youtube.com/m?continue=x")).unwrap().contains("consent"));
        assert!(wall(&doc("https://accounts.google.com/v3/signin")).unwrap().contains("sign in"));
        assert!(wall(&format!("{HEAD}{DOC}#6 window \"Zanim przejdziesz do YouTube\"\n")).unwrap().contains("consent"));
        // Strona ma w środku schowaną ramkę logowania.
        assert_eq!(wall(&format!("{HEAD}{DOC} #6 doc = \"https://accounts.google.com/RotateCookiesPage\"\n")), None);
    }

    #[test]
    fn new_music_is_told_apart_from_the_old() {
        let old = [session("Chrome", "Stary", true, 1), session("Spotify.exe", "Inny", true, 2)];
        let title = |now: &[Session]| fresh(&old, now, "chrome.exe").map(|session| session.title.clone());
        assert_eq!(title(&old), None, "gra to samo co przedtem");
        assert_eq!(title(&[session("Chrome", "Nowy", true, 3)]).as_deref(), Some("Nowy"));
        assert_eq!(title(&[session("Chrome", "Nowy", false, 3)]), None, "jeszcze nie gra");
        assert_eq!(title(&[session("Spotify.exe", "Nowy", true, 3)]), None, "inny program");
        let paused = [session("Chrome", "Stary", false, 1)];
        assert!(fresh(&paused, &old, "chrome.exe").is_some(), "ten sam utwór ruszył na nowo");
        assert!(fresh(&[], &old, "chrome.exe").is_some());
    }

    #[test]
    fn players_are_matched_with_their_program() {
        for (app, program) in [
            ("Chrome", "chrome.exe"),
            ("Chrome.Profile1", "chrome.exe"),
            ("Brave.HHP3I3UA7ZRLD35D3DJUZQRU54", "brave.exe"),
            ("MSEdge", "msedge.exe"),
            ("308046B0AF4A39CB", "firefox.exe"),
        ] {
            assert!(belongs(app, program), "{app}");
        }
        for (app, program) in [("msedgewebview2.exe", "msedge.exe"), ("Spotify.exe", "chrome.exe"), ("Chrome", ""), ("", "chrome.exe")] {
            assert!(!belongs(app, program), "{app}");
        }
    }

    #[test]
    fn the_report_does_not_hide_another_title() {
        let clicked = Film { label: String::new(), title: "Queen – Bohemian Rhapsody by Queen Official".into() };
        let mut playing = session("Chrome", "Queen – Bohemian Rhapsody", true, 1);
        playing.artist = "Queen Official".into();
        assert_eq!(report(&playing, &clicked), "Playing: \"Queen – Bohemian Rhapsody\" by Queen Official.");
        assert!(report(&session("Chrome", "Queen – Bohem", true, 1), &clicked).contains("another title"));
        assert!(report(&session("Chrome", "", true, 1), &clicked).contains("another title"));
    }

    /// Silnik, który oddaje przygotowane odpowiedzi i zapisuje wywołania.
    struct Fake(Mutex<Vec<Output>>, Mutex<Vec<(String, Value)>>);

    impl Toolbox for Fake {
        fn tools(&self) -> Vec<Tool> {
            Vec::new()
        }
        fn call(&self, name: &str, args: &Value, _: &dyn Host) -> Output {
            self.1.lock().unwrap().push((name.into(), args.clone()));
            self.0.lock().unwrap().remove(0)
        }
    }

    struct Person(bool, Mutex<Vec<String>>);

    impl Host for Person {
        fn step(&self, text: &str) {
            self.1.lock().unwrap().push(text.into());
        }
        fn stopped(&self) -> bool {
            self.0
        }
        fn confirm(&self, _: &str) -> bool {
            false
        }
    }

    fn fake(answers: Vec<Output>) -> Fake {
        Fake(Mutex::new(answers), Mutex::default())
    }

    #[test]
    fn waits_for_the_results_and_clicks_by_name() {
        // Najpierw widać jeszcze poprzednią stronę, też z filmami, a zamiast pierwszego wyniku reklamę.
        let old = format!("{HEAD}#1 doc \"x\" = \"https://www.youtube.com/watch?v=abc\"\n#2 link \"Stary film 3 minuty\"\n");
        let ready = format!("{HEAD}{DOC}#6 link \"Pierwszy 3 minuty\"\n#7 link \"Drugi 4 minuty\"\n");
        let missed = Output::error("Step 1 of 1 failed: nothing suitable is named \"Pierwszy 3 minuty\".");
        let desktop = fake(vec![Output::text(old), Output::text(ready), missed, Output::text("Done: 1 of 1 steps.")]);
        let person = Person(false, Mutex::default());
        let screen = Screen { desktop: &desktop, host: &Quiet(&person) };
        let page = screen.search(QUERY, Some("Brave")).unwrap();
        assert_eq!((page.window.as_str(), page.program.as_str()), ("77", "chrome.exe"));
        assert_eq!(screen.click(&page).unwrap().title, "Drugi");
        let calls = desktop.1.lock().unwrap();
        assert_eq!(calls[0], ("open".into(), json!({ "what": address(QUERY), "with": "Brave" })));
        assert_eq!(calls[1], ("look".into(), json!({ "window": "77", "all": false })));
        assert_eq!(calls[3], ("act".into(), json!({ "steps": [{ "do": "click", "on": "Drugi 4 minuty" }], "look": false })));
        assert_eq!(*person.1.lock().unwrap(), ["Puszczam „Pierwszy”", "Puszczam „Drugi”"]);
    }

    #[test]
    fn stops_and_failures_are_told_plainly() {
        let search = |answer: Output, stopped| {
            let (desktop, person) = (fake(vec![answer]), Person(stopped, Mutex::default()));
            let screen = Screen { desktop: &desktop, host: &Quiet(&person) };
            screen.search(QUERY, None).unwrap_err()
        };
        assert_eq!(search(Output::text(HEAD), true), STOPPED);
        assert_eq!(search(Output::error("Brave is not installed"), false), "Brave is not installed");
        assert!(search(Output::text("Opened, but no new window appeared"), false).contains("did not appear"));
        let page = Page { window: "77".into(), program: "chrome.exe".into(), films: vec![film("Film 1 minuta\"").unwrap(); 2] };
        let (desktop, person) = (fake(vec![Output::error("the user declined")]), Person(false, Mutex::default()));
        let screen = Screen { desktop: &desktop, host: &Quiet(&person) };
        assert!(screen.click(&page).unwrap_err().contains("declined"), "po odmowie nie próbujemy dalej");
    }
}
