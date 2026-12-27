//! Adres kalendarza i pobranie spod niego pliku. Kto zna taki adres, widzi cały kalendarz, więc jest tajny jak hasło.

use std::{
    fmt, thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Result as WinResult, HSTRING},
    Foundation::Uri,
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior},
        HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage,
    },
};
use windows_future::AsyncStatus;

/// Kilkanaście lat bardzo zajętego człowieka mieści się w kilkunastu megabajtach.
const LARGEST: usize = 32 << 20;
const PIECE: u32 = 256 * 1024;
/// Dłuższy nie zmieściłby się w Menedżerze poświadczeń.
const LONGEST: usize = 2000;
/// Tyle razy serwer może odesłać gdzie indziej.
const HOPS: usize = 3;

/// Dlaczego nie ma kalendarza.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Brak połączenia albo serwer nie działa.
    Away,
    /// Pod tym adresem nie ma już kalendarza: adres zmieniono, wyłączono albo jest z błędem.
    Gone,
    /// Odpowiedź to nie plik kalendarza.
    Unclear,
    TooBig,
}

/// Adres. Nie da się go wypisać przez pomyłkę: widać tylko komputer.
#[derive(Clone, PartialEq)]
pub struct Link {
    pub(crate) address: String,
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Link({})", self.host())
    }
}

impl Link {
    /// `webcal://` to zwykła strona z dopiskiem dla programów z kalendarzem. Bez szyfrowania adres zobaczyłby każdy po drodze.
    pub fn new(address: &str) -> Option<Self> {
        let address = address.trim();
        let address = match address.split_at_checked("webcal://".len()) {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal://") => format!("https://{rest}"),
            _ => address.to_owned(),
        };
        if address.len() > LONGEST || address.contains(|letter: char| letter.is_whitespace() || letter.is_control()) {
            return None;
        }
        let uri = Uri::CreateUri(&HSTRING::from(&address)).ok()?;
        let part = |text: WinResult<HSTRING>| text.map(|text| text.to_string()).unwrap_or_default();
        let named = part(uri.UserName()).is_empty() && part(uri.Password()).is_empty() && !part(uri.Host()).is_empty();
        (part(uri.SchemeName()) == "https" && named).then_some(Self { address })
    }

    /// Sam komputer, bez reszty adresu.
    pub fn host(&self) -> String {
        Uri::CreateUri(&HSTRING::from(&self.address)).and_then(|uri| uri.Host()).map(|host| host.to_string()).unwrap_or_default()
    }

    /// Plik spod adresu.
    pub fn fetch(&self, limit: Duration) -> Result<Vec<u8>, Trouble> {
        fetch(&self.address, Instant::now() + limit, |address| Self::new(address).map(|link| link.address))
    }
}

/// Czeka na operację Windows nie dłużej niż do `until`.
macro_rules! wait {
    ($operation:expr, $until:expr) => {{
        let operation = $operation.map_err(away)?;
        let mut nap = Duration::from_millis(1);
        while operation.Status().map_err(away)? == AsyncStatus::Started {
            if Instant::now() >= $until {
                let _ = operation.Cancel();
                return Err(Trouble::Away);
            }
            thread::sleep(nap);
            nap = (nap * 3 / 2).min(Duration::from_millis(100));
        }
        operation.GetResults().map_err(away)?
    }};
}

fn away(_: windows::core::Error) -> Trouble {
    Trouble::Away
}

enum Answer {
    File(Vec<u8>),
    Elsewhere(String),
}

/// `safe` sprawdza każdy adres, pod który odsyła serwer, tak jak wklejony.
fn fetch(address: &str, until: Instant, safe: impl Fn(&str) -> Option<String>) -> Result<Vec<u8>, Trouble> {
    let mut address = address.to_owned();
    for _ in 0..=HOPS {
        match get(&address, until)? {
            Answer::File(file) => return Ok(file),
            Answer::Elsewhere(next) => address = safe(&next).ok_or(Trouble::Unclear)?,
        }
    }
    Err(Trouble::Unclear)
}

/// Przez WinRT, bo bierze ustawienia sieci i pośrednika z Windows.
fn get(address: &str, until: Instant) -> Result<Answer, Trouble> {
    let ask = || -> WinResult<_> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowAutoRedirect(false)?;
        filter.SetAllowUI(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?; // wydarzenia nie zostają na dysku
        let uri = Uri::CreateUri(&HSTRING::from(address))?;
        let request = HttpRequestMessage::Create(&HttpMethod::Get()?, &uri)?;
        request.Headers()?.TryAppendWithoutValidation(&"Accept".into(), &"text/calendar, */*;q=0.5".into())?;
        Ok((HttpClient::Create(&filter)?, request, uri))
    };
    let (client, request, uri) = ask().map_err(|_| Trouble::Unclear)?;
    let response = wait!(client.SendRequestWithOptionAsync(&request, HttpCompletionOption::ResponseHeadersRead), until);
    match response.StatusCode().map_err(away)?.0 {
        200 => {}
        301 | 302 | 303 | 307 | 308 => {
            let next = response.Headers().and_then(|headers| headers.Location()).and_then(|next| match next.AbsoluteUri() {
                Ok(whole) if !whole.is_empty() => Ok(whole),
                _ => uri.CombineUri(&next.ToString()?)?.AbsoluteUri(),
            });
            return next.map(|next| Answer::Elsewhere(next.to_string())).map_err(|_| Trouble::Unclear);
        }
        400 | 401 | 403 | 404 | 410 => return Err(Trouble::Gone),
        408 | 429 | 500..=599 => return Err(Trouble::Away),
        _ => return Err(Trouble::Unclear),
    }
    let stream = wait!(response.Content().map_err(away)?.ReadAsInputStreamAsync(), until);
    let buffer = Buffer::Create(PIECE).map_err(away)?;
    let mut file = Vec::new();
    loop {
        let piece = wait!(stream.ReadAsync(&buffer, PIECE, InputStreamOptions::None), until);
        let length = piece.Length().map_err(away)? as usize;
        if length == 0 {
            return Ok(Answer::File(file));
        }
        if file.len() + length > LARGEST {
            return Err(Trouble::TooBig);
        }
        let from = file.len();
        file.resize(from + length, 0);
        DataReader::FromBuffer(&piece).and_then(|reader| reader.ReadBytes(&mut file[from..])).map_err(away)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    const SECOND: Duration = Duration::from_secs(5);
    const GOOGLE: &str = "https://calendar.google.com/calendar/ical/ada%40example.org/private-0123abcd/basic.ics";

    #[test]
    fn takes_only_an_encrypted_address() {
        let link = Link::new(&format!("  {GOOGLE}\r\n")).unwrap();
        assert_eq!((link.address.as_str(), link.host().as_str()), (GOOGLE, "calendar.google.com"));
        for (other, wanted) in [("webcal://p01-caldav.icloud.com/published/2/abc", "https://p01-caldav.icloud.com/published/2/abc"), ("WEBCAL://example.org/a.ics?key=1", "https://example.org/a.ics?key=1")] {
            assert_eq!(Link::new(other).unwrap().address, wanted);
        }
        for wrong in ["", "calendar.google.com", "http://example.org/a.ics", "https://a:b@example.org/a.ics", "https://a@example.org/", "https://example.org/a b", "https://", "webcal://", "file:///c:/a.ics", "żółw", &format!("https://example.org/{}", "a".repeat(LONGEST))] {
            assert!(Link::new(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn the_address_is_never_written_out() {
        assert_eq!(format!("{:?}", Some(Link::new(GOOGLE).unwrap())), "Some(Link(calendar.google.com))");
    }

    /// Udawany serwer: odpowiada po kolei tym, co dostał, i oddaje pytania.
    fn server(answers: Vec<Vec<u8>>) -> (String, thread::JoinHandle<Vec<String>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let here = address.clone();
        let asked = thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut stream, _) = server.accept().unwrap();
                stream.set_read_timeout(Some(SECOND)).unwrap();
                let (mut text, mut piece) = (String::new(), [0; 4096]);
                while !text.contains("\r\n\r\n") {
                    let read = stream.read(&mut piece).unwrap();
                    assert!(read > 0, "{text}");
                    text.push_str(&String::from_utf8_lossy(&piece[..read]));
                }
                let _ = stream.write_all(String::from_utf8_lossy(&answer).replace("{here}", &here).as_bytes());
                asked.push(text.to_lowercase());
            }
            asked
        });
        (address, asked)
    }

    fn http(status: &str, more: &str, body: &str) -> Vec<u8> {
        format!("HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes()
    }

    fn any(address: &str) -> Option<String> {
        Some(address.into())
    }

    fn soon() -> Instant {
        Instant::now() + SECOND
    }

    #[test]
    fn asks_once_and_says_nothing_about_anyone() {
        let body = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Żółty\r\nEND:VCALENDAR\r\n".repeat(20_000);
        let (address, asked) = server(vec![http("200 OK", "Content-Type: text/calendar\r\nSet-Cookie: a=b\r\n", &body)]);
        assert!(fetch(&format!("{address}/private-1/basic.ics"), soon(), any) == Ok(body.into_bytes()));
        let asked = asked.join().unwrap();
        assert!(asked[0].starts_with("get /private-1/basic.ics http/1.1") && !asked[0].contains("cookie") && !asked[0].contains("authorization") && !asked[0].contains("referer"), "{}", asked[0]);
    }

    #[test]
    fn says_why_there_is_no_file() {
        for (status, trouble) in [("404 Not Found", Trouble::Gone), ("403 Forbidden", Trouble::Gone), ("503 Service Unavailable", Trouble::Away), ("429 Too Many Requests", Trouble::Away), ("204 No Content", Trouble::Unclear)] {
            let (address, asked) = server(vec![http(status, "", "")]);
            assert_eq!(fetch(&address, soon(), any), Err(trouble), "{status}");
            asked.join().unwrap();
        }
    }

    #[test]
    fn follows_only_to_a_safe_address_and_not_forever() {
        let moved = |to: &str| http("302 Found", &format!("Location: {to}\r\n"), "");
        let (address, asked) = server(vec![moved("{here}/b"), moved("/c"), http("200 OK", "", "x")]);
        assert_eq!(fetch(&format!("{address}/a"), soon(), any), Ok(b"x".to_vec()));
        let asked: Vec<_> = asked.join().unwrap().iter().map(|text| text.split(' ').nth(1).unwrap().to_owned()).collect();
        assert_eq!(asked, ["/a", "/b", "/c"]);
        let (address, asked) = server(vec![moved("{here}/b")]);
        assert_eq!(fetch(&address, soon(), |next| Link::new(next).map(|link| link.address)), Err(Trouble::Unclear));
        asked.join().unwrap();
        let (address, asked) = server((0..=HOPS).map(|_| moved("/again")).collect());
        assert_eq!(fetch(&address, soon(), any), Err(Trouble::Unclear));
        asked.join().unwrap();
    }

    #[test]
    fn does_not_wait_or_read_forever() {
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let since = Instant::now();
        assert_eq!(fetch(&format!("http://{}/", silent.local_addr().unwrap()), since + Duration::from_millis(300), any), Err(Trouble::Away));
        assert!(since.elapsed() < Duration::from_secs(3));
        let (address, asked) = server(vec![http("200 OK", "", &"a".repeat(LARGEST + 1))]);
        assert_eq!(fetch(&address, Instant::now() + 4 * SECOND, any), Err(Trouble::TooBig));
        asked.join().unwrap();
    }
}
