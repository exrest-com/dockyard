//! Kalendarz Google po zalogowaniu: człowiek zgadza się w swojej przeglądarce ([`SignIn`]), a Dockyard dostaje przepustkę
//! tylko do odczytu listy kalendarzy i wydarzeń ([`Account`]).
//!
//! Przepustka, kod z przeglądarki i numery kalendarzy (to często adresy e-mail) nie mogą trafić do dziennika ani do błędu,
//! więc żaden z tych typów nie daje się wypisać, a kłopot to zawsze jedno ze słów z [`Trouble`].

mod door;
mod events;
#[cfg(test)]
mod fake;
mod sign_in;

pub use sign_in::{No, SignIn};
use sign_in::digest;

use crate::{line::plain, web, Calendar, Trouble};
use serde_json::Value;
use std::{
    fmt,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{Result as WinResult, HSTRING},
    Foundation::Uri,
    Storage::Streams::UnicodeEncoding,
    Web::Http::{Headers::HttpCredentialsHeaderValue, HttpMethod, HttpRequestMessage, HttpStringContent},
};

/// O tyle prosimy i o nic więcej.
const LIST: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly";
const EVENTS: &str = "https://www.googleapis.com/auth/calendar.events.readonly";

/// Strona z 2500 wydarzeniami ma około megabajta.
const LARGEST: usize = 16 << 20;
/// Tyle wystarczy, żeby odczytać powód odmowy.
const FAULT: usize = 64 << 10;
const NAME: usize = 80;
/// Tyle stron listy kalendarzy, po 250, czytamy najwyżej.
const PAGES: usize = 4;
/// Przepustkę wymieniamy na chwilę przed końcem jej ważności.
const EARLY: Duration = Duration::from_secs(60);

/// Czym Dockyard przedstawia się w Google. Sekret takiego programu nie jest prawdziwym sekretem, ale i tak go nie wypisujemy.
#[derive(Clone, PartialEq)]
pub struct Client {
    id: String,
    secret: Option<String>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Client")
    }
}

impl Client {
    fn new(id: &str, secret: Option<&str>) -> Option<Self> {
        let good = id.len() <= 200 && is_token(id) && id.strip_suffix(".apps.googleusercontent.com").is_some_and(|own| !own.is_empty());
        (good && secret.is_none_or(|secret| secret.len() <= 200 && is_token(secret))).then(|| Self { id: id.into(), secret: secret.map(Into::into) })
    }

    /// Plik, który Google Cloud daje do pobrania dla klienta typu „Desktop app”. Adresów, które w nim są, nie czytamy.
    pub fn from_file(file: &[u8]) -> Option<Self> {
        let file: Value = serde_json::from_slice(file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file)).ok()?;
        let own = &file["installed"];
        Self::new(own["client_id"].as_str()?, own["client_secret"].as_str())
    }

    /// `numer|sekret`, tak jak podaje się go przy budowaniu programu.
    pub fn from_pair(pair: &str) -> Option<Self> {
        let (id, secret) = pair.trim().split_once('|')?;
        Self::new(id, Some(secret).filter(|secret| !secret.is_empty()))
    }
}

/// Dokąd idą pytania. W testach to ten komputer.
#[derive(Clone)]
pub struct Servers {
    pub(crate) sign_in: String,
    pub(crate) token: String,
    pub(crate) revoke: String,
    pub(crate) api: String,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            sign_in: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com/calendar/v3".into(),
        }
    }
}

/// Stała przepustka z Menedżera poświadczeń i skrót z numeru konta: po nim widać, czy to dalej to samo, ale nie czyje.
#[derive(Clone, PartialEq)]
pub struct Pass {
    pub(crate) refresh: String,
    pub(crate) whose: String,
}

impl fmt::Debug for Pass {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Pass")
    }
}

impl Pass {
    pub(crate) fn write(&self) -> String {
        format!("{} {}", self.whose, self.refresh)
    }

    pub fn read(text: &str) -> Option<Self> {
        let (whose, refresh) = text.split_once(' ')?;
        is_token(refresh).then(|| Self { refresh: refresh.into(), whose: whose.into() })
    }

    /// Czy to główny kalendarz tego konta.
    pub fn owns(&self, place: &Place) -> bool {
        place.main && self.whose == digest(&place.id)
    }

    /// Czy to to samo konto. Bez skrótu nie wiadomo, więc nie.
    pub fn is_of(&self, other: &Pass) -> bool {
        !self.whose.is_empty() && self.whose == other.whose
    }
}

/// Kalendarz na koncie Google.
#[derive(Clone, PartialEq)]
pub struct Place {
    pub(crate) id: String,
    /// Ten, który ma każde konto. Nazywa się zwykle tak, jak adres e-mail.
    pub main: bool,
}

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Place")
    }
}

impl Place {
    const MAIN: &str = "google-main:";
    const OTHER: &str = "google:";

    fn new(id: &str, main: bool) -> Option<Self> {
        (!id.is_empty() && id.len() <= 1000 && !id.contains(|letter: char| letter.is_whitespace() || letter.is_control())).then(|| Self { id: id.into(), main })
    }

    pub(crate) fn write(&self) -> String {
        format!("{}{}", if self.main { Self::MAIN } else { Self::OTHER }, self.id)
    }

    pub fn read(text: &str) -> Option<Self> {
        match text.strip_prefix(Self::MAIN) {
            Some(id) => Self::new(id, true),
            None => Self::new(text.strip_prefix(Self::OTHER)?, false),
        }
    }
}

/// Kalendarz z listy konta, który warto pokazać.
#[derive(Clone, PartialEq)]
pub struct Listed {
    pub place: Place,
    pub name: Option<Box<str>>,
}

impl fmt::Debug for Listed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Listed")
    }
}

/// Zalogowane konto.
pub struct Account {
    servers: Servers,
    pub pass: Pass,
    /// Przepustka na godzinę i chwila, od której już się nie liczy. Jest tylko w pamięci.
    access: Mutex<Option<(String, Instant)>>,
    out: AtomicBool,
}

impl Account {
    pub fn new(pass: Pass) -> Self {
        Self::at(Servers::default(), pass, None)
    }

    fn at(servers: Servers, pass: Pass, access: Option<(String, Instant)>) -> Self {
        Self { servers, pass, access: Mutex::new(access), out: AtomicBool::new(false) }
    }

    /// Google unieważnił przepustkę. Dopóki człowiek nie zaloguje się jeszcze raz, o nic już nie pytamy.
    pub fn is_out(&self) -> bool {
        self.out.load(SeqCst)
    }

    /// Przepustka na teraz. `stale` to ta, której Google właśnie nie przyjął.
    fn access(&self, client: &Client, stale: Option<&str>, until: Instant) -> Result<String, Trouble> {
        // Pod tą blokadą wymienia ją tylko jeden wątek, a pozostałe kalendarze czekają na tę samą.
        let mut kept = self.access.lock().unwrap();
        if self.is_out() {
            return Err(Trouble::SignedOut);
        }
        if let Some((token, end)) = &*kept {
            if Instant::now() < *end && stale != Some(token) {
                return Ok(token.clone());
            }
        }
        let mut form = vec![("client_id", client.id.as_str()), ("grant_type", "refresh_token"), ("refresh_token", &self.pass.refresh)];
        form.extend(client.secret.as_deref().map(|secret| ("client_secret", secret)));
        let (status, answer) = call(&self.servers.token, Ask::Form(query(&form)), until)?;
        if status != 200 {
            let trouble = refused(status, &answer);
            self.out.fetch_or(trouble == Trouble::SignedOut, SeqCst);
            return Err(trouble);
        }
        let fresh = access(&answer).ok_or(Trouble::Unclear)?;
        Ok(kept.insert(fresh).0.clone())
    }

    fn get(&self, client: &Client, address: &str, until: Instant) -> Result<Value, Trouble> {
        let mut stale = None;
        loop {
            let token = self.access(client, stale.as_deref(), until)?;
            match call(address, Ask::Get(&token), until)? {
                (200, answer) if answer.is_object() => return Ok(answer),
                (401, _) if stale.is_none() => stale = Some(token), // przestała działać przed czasem; jedna wymiana i koniec
                (status, answer) => return Err(denied(status, &answer)),
            }
        }
    }

    /// Główny kalendarz i te, które człowiek ma w Google zaznaczone. Główny jest pierwszy.
    pub fn calendars(&self, client: &Client, limit: Duration) -> Result<Vec<Listed>, Trouble> {
        let until = Instant::now() + limit;
        let (mut found, mut page) = (Vec::new(), String::new());
        for _ in 0..PAGES {
            let mut asked = vec![("maxResults", "250"), ("fields", "nextPageToken,items(id,summary,summaryOverride,primary,selected,deleted)")];
            asked.extend((!page.is_empty()).then_some(("pageToken", page.as_str())));
            let answer = self.get(client, &format!("{}/users/me/calendarList?{}", self.servers.api, query(&asked)), until)?;
            found.extend(answer["items"].as_array().into_iter().flatten().filter_map(listed));
            match answer["nextPageToken"].as_str() {
                Some(next) if next != page => page = next.to_owned(),
                _ => break,
            }
        }
        found.sort_by_key(|one: &Listed| !one.place.main);
        Ok(found)
    }

    /// Wydarzenia z kalendarza, od pół roku wstecz do półtora roku naprzód. `now` to sekundy od 1970 roku.
    pub fn events(&self, client: &Client, place: &Place, now: i64, limit: Duration) -> Result<Calendar, Trouble> {
        let until = Instant::now() + limit;
        events::load(now, |asked| self.get(client, &format!("{}/calendars/{}/events?{}", self.servers.api, encode(&place.id), query(asked)), until))
    }

    /// Cofa zgodę w Google. `false`: nie wiadomo, czy się udało.
    pub fn revoke(&self, limit: Duration) -> bool {
        let answer = call(&self.servers.revoke, Ask::Form(query(&[("token", &self.pass.refresh)])), Instant::now() + limit);
        matches!(answer, Ok((200 | 400, _))) // 400: tej przepustki Google już nie zna
    }
}

fn listed(one: &Value) -> Option<Listed> {
    let main = one["primary"] == true;
    let wanted = one["deleted"] != true && (main || one["selected"] == true);
    let place = Place::new(one["id"].as_str().filter(|_| wanted)?, main)?;
    // Własną nazwę człowiek nadał temu kalendarzowi u siebie.
    let name = ["summaryOverride", "summary"].iter().find_map(|field| plain(one[*field].as_str()?, " ", NAME));
    Some(Listed { place, name })
}

/// Przepustka na godzinę z odpowiedzi Google.
fn access(answer: &Value) -> Option<(String, Instant)> {
    let token = answer["access_token"].as_str().filter(|token| is_token(token))?;
    let lasts = Duration::from_secs(answer["expires_in"].as_u64().unwrap_or(3600).min(24 * 3600));
    Some((token.into(), Instant::now() + lasts.saturating_sub(EARLY)))
}

/// Dlaczego Google nie wymienił przepustki.
fn refused(status: i32, answer: &Value) -> Trouble {
    match (status, answer["error"].as_str()) {
        (408 | 429 | 500..=599, _) => Trouble::Away,
        (_, Some("invalid_grant" | "unauthorized_client" | "access_denied" | "admin_policy_enforced")) => Trouble::SignedOut,
        (_, Some("invalid_client" | "deleted_client" | "disabled_client")) => Trouble::Stranger,
        _ => Trouble::Unclear,
    }
}

/// Dlaczego Google nie dał kalendarza. Przy 403 rozstrzyga dopiero powód.
fn denied(status: i32, answer: &Value) -> Trouble {
    // Powód bywa na starej liście albo na nowej, pod innym słowem.
    let is = |test: &dyn Fn(&str) -> bool| ["errors", "details"].iter().filter_map(|list| answer["error"][*list].as_array()).flatten().any(|one| one["reason"].as_str().is_some_and(test));
    match status {
        403 if is(&|reason| reason.ends_with("LimitExceeded") || reason == "quotaExceeded") => Trouble::Away,
        403 if is(&|reason| ["accessNotConfigured", "SERVICE_DISABLED"].contains(&reason)) => Trouble::TurnedOff,
        401 | 408 | 429 | 500..=599 => Trouble::Away,
        403 | 404 | 410 => Trouble::Gone,
        _ => Trouble::Unclear,
    }
}

enum Ask<'a> {
    /// Z przepustką na godzinę.
    Get(&'a str),
    Form(String),
}

/// Odpowiedź razem z jej numerem. Treść, która nie jest JSON-em, to `null`.
fn call(address: &str, ask: Ask, until: Instant) -> Result<(i32, Value), Trouble> {
    let build = || -> WinResult<_> {
        let method = if matches!(ask, Ask::Get(_)) { HttpMethod::Get()? } else { HttpMethod::Post()? };
        let request = HttpRequestMessage::Create(&method, &Uri::CreateUri(&HSTRING::from(address))?)?;
        request.Headers()?.TryAppendWithoutValidation(&"Accept".into(), &"application/json".into())?;
        match &ask {
            Ask::Get(token) => request.Headers()?.SetAuthorization(&HttpCredentialsHeaderValue::CreateFromSchemeWithToken(&"Bearer".into(), &HSTRING::from(*token))?)?,
            Ask::Form(form) => request.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(form), UnicodeEncoding::Utf8, &"application/x-www-form-urlencoded".into())?)?,
        }
        Ok(request)
    };
    let reply = web::send(&build().map_err(|_| Trouble::Unclear)?, until)?;
    match reply.status()? {
        200 => Ok((200, serde_json::from_slice(&reply.read(LARGEST, until)?).unwrap_or_default())),
        // Odmowa liczy się także wtedy, gdy nie da się przeczytać jej powodu.
        status => Ok((status, reply.read(FAULT, until).ok().and_then(|body| serde_json::from_slice(&body).ok()).unwrap_or_default())),
    }
}

/// Czy to jedno słowo ze zwykłych znaków, czyli coś, co może być przepustką, kodem albo numerem klienta.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.len() <= 2048 && text.bytes().all(|byte| byte.is_ascii_graphic())
}

/// Tekst jako część adresu albo formularza.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte.into()),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(name, value)| format!("{name}={}", encode(value))).collect::<Vec<_>>().join("&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::{fault, Fake};
    use serde_json::json;

    const SECOND: Duration = Duration::from_secs(5);
    const NOW: i64 = 1_798_329_600; // 27 grudnia 2026

    pub fn client() -> Client {
        Client::from_pair("12-ab.apps.googleusercontent.com|tajne").unwrap()
    }

    fn pass() -> Pass {
        Pass { refresh: "1//stala-przepustka".into(), whose: "ada".into() }
    }

    /// Konto, które ma już przepustkę na godzinę.
    fn account(google: &Fake) -> Account {
        Account::at(google.servers.clone(), pass(), Some(("dobra".into(), Instant::now() + SECOND * 10)))
    }

    fn place() -> Place {
        Place::new("ada@example.org", true).unwrap()
    }

    #[test]
    fn the_client_is_read_from_the_file_of_google_cloud() {
        let file = br#"{"installed":{"client_id":"12-ab.apps.googleusercontent.com","project_id":"dok","auth_uri":"https://evil.example.org/","token_uri":"https://evil.example.org/","client_secret":"tajne","redirect_uris":["http://localhost"]}}"#;
        assert!(Client::from_file(file) == Some(client()));
        assert!(Client::from_file(&[b"\xef\xbb\xbf".as_slice(), file].concat()) == Some(client()), "Notatnik dopisuje na początku swój znak");
        assert_eq!(Client::from_file(br#"{"installed":{"client_id":"12-ab.apps.googleusercontent.com"}}"#).unwrap().secret, None);
        for wrong in ["", "{}", "[]", r#"{"web":{"client_id":"12-ab.apps.googleusercontent.com","client_secret":"x"}}"#, r#"{"installed":{"client_id":"example.org","client_secret":"x"}}"#, r#"{"installed":{"client_id":".apps.googleusercontent.com"}}"#, r#"{"installed":{"client_id":"1&b.apps.googleusercontent.com ","client_secret":"x"}}"#, r#"{"installed":{"client_id":"1.apps.googleusercontent.com","client_secret":"a b"}}"#] {
            assert!(Client::from_file(wrong.as_bytes()).is_none(), "{wrong}");
        }
        assert_eq!(Client::from_pair("12-ab.apps.googleusercontent.com|").unwrap().secret, None);
        assert!(Client::from_pair("12-ab.apps.googleusercontent.com").is_none() && Client::from_pair("|x").is_none());
    }

    #[test]
    fn nothing_secret_is_ever_written_out() {
        let all = format!("{:?} {:?} {:?} {:?}", client(), pass(), place(), Listed { place: place(), name: Some("ada@example.org".into()) });
        assert_eq!(all, "Client Pass Place Listed");
    }

    #[test]
    fn what_windows_keeps_comes_back() {
        for main in [true, false] {
            let place = Place { main, ..place() };
            assert!(Place::read(&place.write()) == Some(place));
        }
        assert!(Place::read(&pass().write()).is_none() && Place::read("google:").is_none() && Place::read("google:a b").is_none() && Place::read("https://example.org/").is_none());
        assert!(Pass::read(&pass().write()) == Some(pass()) && Pass::read("sama").is_none() && Pass::read("ada a b").is_none() && Pass::read("ada ").is_none());
        let other = |whose: &str| Pass { refresh: "1//inna".into(), whose: whose.into() };
        assert!(pass().is_of(&other("ada")) && !pass().is_of(&other("ola")) && !other("").is_of(&other("")));
    }

    #[test]
    fn asks_for_the_calendars_that_are_shown_in_google() {
        let google = Fake::new(|asked| match asked.param("pageToken").as_deref() {
            None => (200, json!({ "nextPageToken": "p/2", "items": [
                { "id": "praca@group.calendar.google.com", "summary": "Praca", "summaryOverride": "Moja\npraca", "selected": true },
                { "id": "ukryty", "summary": "Ukryty" }, { "id": "usuniety", "selected": true, "deleted": true }, { "summary": "bez numeru", "selected": true }, 7,
            ] })),
            Some("p/2") => (200, json!({ "items": [{ "id": "ada@example.org", "summary": "ada@example.org", "primary": true }] })),
            other => panic!("{other:?}"),
        });
        let found = account(&google).calendars(&client(), SECOND).unwrap();
        let short: Vec<_> = found.iter().map(|one| (one.place.id.as_str(), one.place.main, one.name.as_deref())).collect();
        assert_eq!(short, [("ada@example.org", true, Some("ada@example.org")), ("praca@group.calendar.google.com", false, Some("Moja praca"))]);
        let asked = google.asked();
        assert_eq!((asked[0].method.as_str(), asked[0].path.as_str(), asked[0].header("authorization")), ("GET", "/api/users/me/calendarList", Some("Bearer dobra")));
        assert!(asked[0].header("cookie").is_none() && asked[0].header("referer").is_none());
    }

    #[test]
    fn an_old_pass_is_exchanged_once() {
        let google = Fake::new(|asked| match asked.path.as_str() {
            "/token" => (200, json!({ "access_token": "nowa", "expires_in": 3599, "scope": "x", "token_type": "Bearer" })),
            _ if asked.header("authorization") == Some("Bearer nowa") => (200, json!({ "items": [] })),
            _ => (401, fault("authError")),
        });
        let account = account(&google);
        for _ in 0..2 {
            account.events(&client(), &place(), NOW, SECOND).unwrap();
        }
        let asked = google.asked();
        assert_eq!(asked.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["/api/calendars/ada%40example.org/events", "/token", "/api/calendars/ada%40example.org/events", "/api/calendars/ada%40example.org/events"]);
        let form = |name: &str| asked[1].param(name).unwrap();
        assert_eq!((asked[1].method.as_str(), form("grant_type"), form("refresh_token"), form("client_id"), form("client_secret")), ("POST", "refresh_token".into(), "1//stala-przepustka".into(), "12-ab.apps.googleusercontent.com".into(), "tajne".into()));
        assert_eq!(asked[1].header("content-type").unwrap().split(';').next(), Some("application/x-www-form-urlencoded"));
    }

    #[test]
    fn a_new_pass_that_does_not_work_is_not_exchanged_forever() {
        let google = Fake::new(|asked| if asked.path == "/token" { (200, json!({ "access_token": "nowa" })) } else { (401, fault("authError")) });
        assert_eq!(account(&google).events(&client(), &place(), NOW, SECOND).unwrap_err(), Trouble::Away);
        assert_eq!(google.asked().len(), 3);
    }

    #[test]
    fn after_google_signs_us_out_nothing_more_is_asked() {
        let google = Fake::new(|asked| if asked.path == "/token" { (400, json!({ "error": "invalid_grant", "error_description": "Token has been expired or revoked." })) } else { (401, fault("authError")) });
        let account = account(&google);
        for _ in 0..3 {
            assert_eq!(account.events(&client(), &place(), NOW, SECOND).unwrap_err(), Trouble::SignedOut);
        }
        assert!(account.is_out() && google.asked().len() == 2);
    }

    #[test]
    fn says_why_there_are_no_events() {
        for (status, body, trouble) in [
            (403, fault("rateLimitExceeded"), Trouble::Away), (403, fault("userRateLimitExceeded"), Trouble::Away), (403, fault("quotaExceeded"), Trouble::Away), (429, Value::Null, Trouble::Away), (503, Value::Null, Trouble::Away),
            (403, fault("accessNotConfigured"), Trouble::TurnedOff), (403, json!({ "error": { "details": [{ "reason": "SERVICE_DISABLED" }] } }), Trouble::TurnedOff), (403, fault("forbidden"), Trouble::Gone), (404, fault("notFound"), Trouble::Gone),
            (400, fault("badRequest"), Trouble::Unclear), (302, Value::Null, Trouble::Unclear), (200, json!([1]), Trouble::Unclear),
        ] {
            let google = Fake::new(move |_| (status, body.clone()));
            let account = account(&google);
            assert_eq!(account.events(&client(), &place(), NOW, SECOND).unwrap_err(), trouble, "{status}");
            assert!(!account.is_out() && google.asked().len() == 1);
        }
        for (status, error, trouble) in [(401, "invalid_client", Trouble::Stranger), (400, "unauthorized_client", Trouble::SignedOut), (400, "invalid_request", Trouble::Unclear), (500, "invalid_grant", Trouble::Away)] {
            assert_eq!(refused(status, &json!({ "error": error })), trouble, "{error}");
        }
    }

    #[test]
    fn does_not_read_without_end() {
        let google = Fake::new(|_| (200, json!({ "items": [], "x": "a".repeat(LARGEST) })));
        assert_eq!(account(&google).events(&client(), &place(), NOW, SECOND * 4).unwrap_err(), Trouble::TooBig);
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let since = Instant::now();
        assert_eq!(call(&format!("http://{}/", silent.local_addr().unwrap()), Ask::Get("x"), since + Duration::from_millis(300)), Err(Trouble::Away));
        assert!(since.elapsed() < SECOND);
    }

    #[test]
    fn signing_out_takes_the_consent_back() {
        for (status, good) in [(200, true), (400, true), (503, false)] {
            let google = Fake::new(move |_| (status, Value::Null));
            assert_eq!(account(&google).revoke(SECOND), good, "{status}");
            let asked = google.asked();
            assert_eq!((asked[0].method.as_str(), asked[0].path.as_str(), asked[0].param("token").as_deref()), ("POST", "/revoke", Some("1//stala-przepustka")));
        }
    }

    #[test]
    fn everything_unusual_is_encoded() {
        assert_eq!(query(&[("a", "ż/ &=+"), ("b", "Az09-._~")]), "a=%C5%BC%2F%20%26%3D%2B&b=Az09-._~");
    }

    /// Adresy są stałe. Gdyby ktoś je zmienił, przepustki trafiłyby gdzie indziej.
    #[test]
    fn only_google_is_asked() {
        let Servers { sign_in, token, revoke, api } = Servers::default();
        assert_eq!([sign_in, token, revoke, api], ["https://accounts.google.com/o/oauth2/v2/auth", "https://oauth2.googleapis.com/token", "https://oauth2.googleapis.com/revoke", "https://www.googleapis.com/calendar/v3"]);
    }
}
