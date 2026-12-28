//! Logowanie: człowiek zgadza się w swojej przeglądarce, a ta wraca z kodem na adres na tym komputerze.
//! Kod bez `verifier`, który zostaje tutaj, jest bezużyteczny (PKCE, RFC 7636).

use super::{access, call, door::Door, is_token, query, refused, Account, Ask, Client, Listed, Pass, Servers, EVENTS, LIST};
use crate::Trouble;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::{Duration, Instant},
};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

/// Tyle czekamy na każdą odpowiedź Google po powrocie z przeglądarki.
const CALL: Duration = Duration::from_secs(30);

/// Dlaczego nikt się nie zalogował.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum No {
    Cancelled,
    /// W przeglądarce nic się nie stało przez cały czas, który był na to.
    Late,
    /// Człowiek nie zgodził się w Google.
    Denied,
    /// Człowiek odznaczył jedną ze zgód. `true` stoi przy tej, której brakuje.
    Partly { list: bool, events: bool },
    Trouble(Trouble),
}

pub struct SignIn {
    client: Client,
    servers: Servers,
    door: Door,
    state: String,
    verifier: String,
}

impl SignIn {
    /// Otwiera drzwi na tym komputerze. Adres strony Google jest w [`Self::page`].
    pub fn begin(client: Client) -> io::Result<Self> {
        Self::at(Servers::default(), client)
    }

    pub(super) fn at(servers: Servers, client: Client) -> io::Result<Self> {
        Ok(Self { client, servers, door: Door::open()?, state: random()?, verifier: random()? })
    }

    /// Strona Google, na której człowiek wybiera konto i zgadza się.
    pub fn page(&self) -> String {
        let scope = format!("{LIST} {EVENTS}");
        let asked = query(&[
            ("client_id", &self.client.id),
            ("redirect_uri", &self.door.address()),
            ("response_type", "code"),
            ("scope", &scope),
            ("code_challenge", &digest(&self.verifier)),
            ("code_challenge_method", "S256"),
            ("state", &self.state),
            // Stała przepustka, i to także wtedy, gdy zgoda była już kiedyś.
            ("access_type", "offline"),
            ("prompt", "consent"),
        ]);
        format!("{}?{asked}", self.servers.sign_in)
    }

    /// Czeka na człowieka najwyżej `limit`, a potem bierze przepustkę i listę kalendarzy. `answered` woła, gdy Google już odpowiedział.
    pub fn finish(self, limit: Duration, stop: &AtomicBool, answered: impl FnOnce()) -> Result<(Account, Vec<Listed>), No> {
        let back = self.door.address();
        let code = self.door.wait(&self.state, Instant::now() + limit, stop)?;
        answered();
        let mut form = vec![("client_id", self.client.id.as_str()), ("code", &code), ("code_verifier", &self.verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)];
        form.extend(self.client.secret.as_deref().map(|secret| ("client_secret", secret)));
        let (status, answer) = call(&self.servers.token, Ask::Form(query(&form)), Instant::now() + CALL).map_err(No::Trouble)?;
        if status != 200 {
            // `invalid_grant` znaczy tu, że kod już nie działa, a nie że ktoś kogoś wylogował.
            return Err(No::Trouble(match refused(status, &answer) {
                Trouble::SignedOut => Trouble::Unclear,
                other => other,
            }));
        }
        let refresh = answer["refresh_token"].as_str().filter(|token| is_token(token));
        let (Some(refresh), Some(access)) = (refresh, access(&answer)) else { return Err(No::Trouble(Trouble::Unclear)) };
        let mut account = Account::at(self.servers, Pass { refresh: refresh.into(), whose: String::new() }, Some(access));
        // Po kłopocie przepustka po prostu przepada. Cofnięcie zgody wylogowałoby też Dockyard na innym komputerze i logowanie zaczęte zaraz po „Anuluj”.
        let found = look_around(&mut account, &self.client, answer["scope"].as_str(), stop)?;
        Ok((account, found))
    }
}

fn look_around(account: &mut Account, client: &Client, scope: Option<&str>, stop: &AtomicBool) -> Result<Vec<Listed>, No> {
    missing(scope)?;
    let found = account.calendars(client, CALL).map_err(No::Trouble)?;
    account.pass.whose = found.iter().find(|one| one.place.main).map(|one| digest(&one.place.id)).unwrap_or_default();
    if stop.load(SeqCst) {
        return Err(No::Cancelled);
    }
    Ok(found)
}

/// Google pozwala odznaczyć każdą zgodę z osobna. Bez listy zgód w odpowiedzi są wszystkie, o które prosiliśmy (RFC 6749, 5.1).
fn missing(scope: Option<&str>) -> Result<(), No> {
    let lacks = |wanted: &str| scope.is_some_and(|scope| scope.split_whitespace().all(|one| one != wanted));
    match (lacks(LIST), lacks(EVENTS)) {
        (false, false) => Ok(()),
        (list, events) => Err(No::Partly { list, events }),
    }
}

/// 256 bitów z Windows, zapisanych 43 zwykłymi znakami.
fn random() -> io::Result<String> {
    let mut bytes = [0; 32];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(super) fn digest(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(text))
}

#[cfg(test)]
mod tests {
    use super::{super::{door::decode, fake::{fault, Asked, Fake}, tests::client}, *};
    use serde_json::{json, Value};
    use std::{io::{Read, Write}, net::TcpStream, sync::Arc, thread};

    const SECOND: Duration = Duration::from_secs(5);

    /// Google, który na wszystko się zgadza, chyba że `change` powie inaczej.
    fn google(change: impl Fn(&Asked) -> Option<(u16, Value)> + Send + 'static) -> Fake {
        Fake::new(move |asked| change(asked).unwrap_or_else(|| match asked.path.as_str() {
            "/token" => (200, json!({ "access_token": "na-godzine", "expires_in": 3599, "refresh_token": "1//na-stale", "scope": format!("{EVENTS} {LIST}"), "token_type": "Bearer" })),
            "/api/users/me/calendarList" => (200, json!({ "items": [{ "id": "praca", "summary": "Praca", "selected": true }, { "id": "ada@example.org", "summary": "ada@example.org", "primary": true }] })),
            _ => (200, json!({})),
        }))
    }

    fn given(page: &str, name: &str) -> String {
        page.split_once('?').unwrap().1.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')).and_then(decode).unwrap_or_else(|| panic!("{name}"))
    }

    /// Przeglądarka, w której człowiek od razu się zgadza: wraca na podany adres z `answer`.
    fn browser(page: &str, answer: &str) -> thread::JoinHandle<String> {
        let (back, state) = (given(page, "redirect_uri"), given(page, "state"));
        let target = format!("/?{}", answer.replace("{state}", &state));
        thread::spawn(move || {
            let mut stream = TcpStream::connect(back.strip_prefix("http://").unwrap().trim_end_matches('/')).unwrap();
            stream.set_read_timeout(Some(SECOND)).unwrap();
            write!(stream, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
            let mut text = String::new();
            stream.read_to_string(&mut text).unwrap();
            text
        })
    }

    fn sign_in(google: &Fake, answer: &str) -> Result<(Account, Vec<Listed>), No> {
        let course = SignIn::at(google.servers.clone(), client()).unwrap();
        let browser = browser(&course.page(), answer);
        let found = course.finish(SECOND, &AtomicBool::new(false), || {});
        browser.join().unwrap();
        found
    }

    fn paths(google: &Fake) -> Vec<String> {
        google.asked().into_iter().map(|one| one.path).collect()
    }

    /// Przykład z RFC 7636, dodatek B.
    #[test]
    fn the_challenge_is_the_one_from_the_standard() {
        assert_eq!(digest("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let (one, other) = (random().unwrap(), random().unwrap());
        assert!(one != other && one.len() == 43 && one.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)));
    }

    #[test]
    fn the_page_asks_for_reading_only() {
        let course = SignIn::at(Servers::default(), client()).unwrap();
        let page = course.page();
        assert!(page.starts_with("https://accounts.google.com/o/oauth2/v2/auth?client_id=12-ab.apps.googleusercontent.com&") && !page.contains(' '), "{page}");
        assert_eq!(given(&page, "scope"), "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events.readonly");
        for (name, value) in [("response_type", "code"), ("code_challenge_method", "S256"), ("access_type", "offline"), ("prompt", "consent"), ("state", &course.state), ("code_challenge", &digest(&course.verifier))] {
            assert_eq!(given(&page, name), value);
        }
        let back = given(&page, "redirect_uri");
        assert!(back.starts_with("http://127.0.0.1:") && back.ends_with('/'));
        assert!(!page.contains(&course.verifier) && !page.contains("tajne"), "to zostaje w programie");
    }

    #[test]
    fn the_whole_way_from_a_click_to_the_calendars() {
        let google = google(|_| None);
        let course = SignIn::at(google.servers.clone(), client()).unwrap();
        let (page, verifier) = (course.page(), course.verifier.clone());
        let browser = browser(&page, "state={state}&code=4%2F0Ab-c&scope=x");
        let mut answered = false;
        let (account, found) = course.finish(SECOND, &AtomicBool::new(false), || answered = true).unwrap();
        assert!(answered && browser.join().unwrap().starts_with("HTTP/1.1 200 "));
        assert_eq!(found.iter().map(|one| (one.place.id.as_str(), one.place.main)).collect::<Vec<_>>(), [("ada@example.org", true), ("praca", false)]);
        assert_eq!((account.pass.refresh.as_str(), account.pass.whose.as_str()), ("1//na-stale", digest("ada@example.org").as_str()));
        assert!(!account.pass.write().contains("ada@"), "obok przepustki nie stoi, czyja jest");
        let asked = google.asked();
        assert_eq!(asked.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["/token", "/api/users/me/calendarList"]);
        for (name, value) in [("grant_type", "authorization_code"), ("code", "4/0Ab-c"), ("code_verifier", &verifier), ("redirect_uri", &given(&page, "redirect_uri")), ("client_secret", "tajne")] {
            assert_eq!(asked[0].param(name).as_deref(), Some(value));
        }
        assert_eq!(asked[1].header("authorization"), Some("Bearer na-godzine"));
    }

    #[test]
    fn without_consent_google_is_not_asked() {
        let google = google(|_| None);
        assert_eq!(sign_in(&google, "error=access_denied&state={state}").err(), Some(No::Denied));
        assert!(google.asked().is_empty());
    }

    #[test]
    fn a_wrong_state_changes_nothing() {
        let google = google(|_| None);
        let course = SignIn::at(google.servers.clone(), client()).unwrap();
        let browser = browser(&course.page(), "state=zgaduje&code=podstawiony");
        assert_eq!(course.finish(Duration::from_millis(700), &AtomicBool::new(false), || panic!("to nie Google")).err(), Some(No::Late));
        assert!(browser.join().unwrap().starts_with("HTTP/1.1 400 ") && google.asked().is_empty());
    }

    #[test]
    fn one_missing_consent_is_named() {
        for (scope, no) in [(LIST, No::Partly { list: false, events: true }), (EVENTS, No::Partly { list: true, events: false }), ("openid", No::Partly { list: true, events: true })] {
            let google = google(move |asked| (asked.path == "/token").then(|| (200, json!({ "access_token": "a", "refresh_token": "1//b", "scope": scope }))));
            assert_eq!(sign_in(&google, "state={state}&code=x").err(), Some(no));
            assert_eq!(paths(&google), ["/token"], "zgoda mogła być wcześniejsza i z innego komputera, więc jej nie cofamy");
        }
        assert_eq!((missing(None), missing(Some(&format!("{LIST}  {EVENTS} openid")))), (Ok(()), Ok(())));
    }

    #[test]
    fn a_failure_on_the_way_leaves_nothing_behind() {
        let turned_off = google(|asked| asked.path.starts_with("/api/").then(|| (403, fault("accessNotConfigured"))));
        assert_eq!(sign_in(&turned_off, "state={state}&code=x").err(), Some(No::Trouble(Trouble::TurnedOff)));
        assert_eq!(paths(&turned_off), ["/token", "/api/users/me/calendarList"]);
        for (status, body, trouble) in [
            (401, json!({ "error": "invalid_client" }), Trouble::Stranger), (400, json!({ "error": "invalid_grant" }), Trouble::Unclear), (503, Value::Null, Trouble::Away),
            (200, json!({ "access_token": "a" }), Trouble::Unclear), (200, json!({ "refresh_token": "b" }), Trouble::Unclear), (200, Value::Null, Trouble::Unclear),
        ] {
            let google = google(move |_| Some((status, body.clone())));
            assert_eq!(sign_in(&google, "state={state}&code=x").err(), Some(No::Trouble(trouble)), "{status}");
            assert_eq!(paths(&google), ["/token"]);
        }
    }

    #[test]
    fn calling_it_off_works_until_the_very_end() {
        let stop = Arc::new(AtomicBool::new(false));
        let late = stop.clone();
        // Człowiek rezygnuje, gdy lista kalendarzy już przychodzi.
        let google = google(move |asked| {
            late.fetch_or(asked.path.starts_with("/api/"), SeqCst);
            None
        });
        let course = SignIn::at(google.servers.clone(), client()).unwrap();
        let browser = browser(&course.page(), "state={state}&code=x");
        assert_eq!(course.finish(SECOND, &stop, || {}).err(), Some(No::Cancelled));
        browser.join().unwrap();
        assert_eq!(paths(&google).last().map(String::as_str), Some("/api/users/me/calendarList"));
    }
}
