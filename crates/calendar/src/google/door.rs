//! Tu przeglądarka wraca z Google. Drzwi stoją tylko na tym komputerze, na przypadkowym porcie, i tylko na czas jednego logowania.
//!
//! Zapukać może każdy program i każda otwarta strona, więc liczy się wyłącznie ten, kto zna `state`. Pozostali
//! dostają odmowę, a drzwi czekają dalej: inaczej obcy mógłby przerwać czyjeś logowanie.

use super::{is_token, No};
use std::{
    io::{ErrorKind, Read, Result, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread,
    time::{Duration, Instant},
};
use words::pick;

const NAP: Duration = Duration::from_millis(40);
/// Przeglądarka otwiera czasem połączenia na zapas i nic nimi nie mówi, więc słuchamy kilku naraz i niezbyt długo.
const GUESTS: usize = 16;
const PATIENCE: Duration = Duration::from_secs(10);
/// Przeglądarka dokłada tu ciasteczka wszystkich serwerów z tego komputera, niezależnie od portu.
const LONGEST: usize = 64 * 1024;

pub struct Door {
    listener: TcpListener,
    port: u16,
}

struct Guest {
    stream: TcpStream,
    heard: Vec<u8>,
    since: Instant,
}

enum Heard {
    /// Jeszcze nie skończył mówić.
    Waits,
    Left,
    /// Pierwszy wiersz pytania.
    Asked(String),
}

/// Kto zapukał.
#[derive(Debug, PartialEq)]
enum Knock {
    /// Google z kodem.
    Code(String),
    /// Google bez zgody człowieka.
    Denied,
    /// Ktoś, kto nie zna `state`.
    Stranger,
    /// Pytanie o coś innego, na przykład o ikonę strony.
    Other,
}

impl Door {
    pub fn open() -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(Self { listener, port })
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// Czeka na kod do `until` albo do `stop`. Potem drzwi znikają.
    pub fn wait(self, state: &str, until: Instant, stop: &AtomicBool) -> std::result::Result<String, No> {
        let mut guests: Vec<Guest> = Vec::new();
        loop {
            if stop.load(SeqCst) {
                return Err(No::Cancelled);
            }
            if Instant::now() >= until {
                return Err(No::Late);
            }
            while guests.len() < GUESTS {
                let Ok((stream, _)) = self.listener.accept() else { break };
                if stream.set_nonblocking(true).is_ok() {
                    guests.push(Guest { stream, heard: Vec::new(), since: Instant::now() });
                }
            }
            let mut at = 0;
            while let Some(guest) = guests.get_mut(at) {
                match guest.listen() {
                    Heard::Waits => at += 1,
                    Heard::Left => drop(guests.swap_remove(at)),
                    Heard::Asked(line) => {
                        let knock = judge(&line, state);
                        guests.swap_remove(at).answer(&knock);
                        match knock {
                            Knock::Code(code) => return Ok(code),
                            Knock::Denied => return Err(No::Denied),
                            Knock::Stranger | Knock::Other => {}
                        }
                    }
                }
            }
            thread::sleep(NAP);
        }
    }
}

impl Guest {
    fn listen(&mut self) -> Heard {
        let mut piece = [0; 2048];
        loop {
            match self.stream.read(&mut piece) {
                Ok(0) => return Heard::Left,
                Ok(length) => self.heard.extend_from_slice(&piece[..length]),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == ErrorKind::WouldBlock && self.since.elapsed() < PATIENCE => return Heard::Waits,
                Err(_) => return Heard::Left,
            }
            if self.heard.windows(4).any(|end| end == b"\r\n\r\n") {
                let line = self.heard.split(|byte| *byte == b'\r').next().unwrap_or_default();
                return Heard::Asked(String::from_utf8_lossy(line).into_owned());
            }
            if self.heard.len() > LONGEST {
                return Heard::Left;
            }
        }
    }

    /// Przeglądarka mogła się już rozłączyć. Kod i tak mamy.
    fn answer(mut self, knock: &Knock) {
        let _ = self.stream.set_nonblocking(false);
        let _ = self.stream.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = self.stream.write_all(page(knock).as_bytes());
        let _ = self.stream.shutdown(Shutdown::Write);
    }
}

fn judge(line: &str, state: &str) -> Knock {
    let mut words = line.split(' ');
    let (Some("GET"), Some(target)) = (words.next(), words.next()) else { return Knock::Other };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/" {
        return Knock::Other;
    }
    let given = |name: &str| query.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')).and_then(decode);
    if state.is_empty() || given("state").as_deref() != Some(state) {
        return Knock::Stranger;
    }
    match given("code").filter(|code| is_token(code)) {
        Some(code) if given("error").is_none() => Knock::Code(code),
        _ => Knock::Denied,
    }
}

/// Wartość z adresu bez znaków `%`.
pub(super) fn decode(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'+' => b' ',
            b'%' => {
                let digits = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok().filter(|two| !two.starts_with('+'))?, 16).ok()?
            }
            other => other,
        });
    }
    String::from_utf8(out).ok()
}

/// Cała odpowiedź. Na stronie są tylko nasze zdania, nic z pytania i żadnych skryptów.
fn page(knock: &Knock) -> String {
    let (status, title, text) = match knock {
        Knock::Code(_) => ("200 OK", pick("Wróć do Dockyard", "Go back to Dockyard"), pick("Google już odpowiedział, resztę zrobi Dockyard. Tę kartę możesz zamknąć.", "Google has answered and Dockyard does the rest. You can close this tab.")),
        Knock::Denied => ("200 OK", pick("Bez zgody", "No consent"), pick("Dockyard nie dostał dostępu do kalendarza. Tę kartę możesz zamknąć.", "Dockyard got no access to the calendar. You can close this tab.")),
        Knock::Stranger => ("400 Bad Request", pick("To nie to logowanie", "Not this sign-in"), pick("Dockyard czeka na inną odpowiedź. Zaloguj się jeszcze raz z Centrum Dockyard. Tę kartę możesz zamknąć.", "Dockyard is waiting for a different answer. Sign in again from Dockyard Center. You can close this tab.")),
        Knock::Other => ("404 Not Found", pick("Nic tu nie ma", "Nothing here"), ""),
    };
    let body = format!(
        "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><title>Dockyard</title><style>:root{{color-scheme:dark light}}body{{display:grid;place-content:center;min-height:90vh;margin:0 24px;font:16px/1.5 \"Segoe UI\",sans-serif;text-align:center}}h1{{margin:0 0 8px;font-size:26px;font-weight:600}}p{{max-width:420px;margin:0}}</style><h1>{title}</h1><p>{text}</p></html>",
        words::code()
    );
    // `no-referrer` i brak dostępu do czegokolwiek z zewnątrz, bo w adresie tej strony jest kod.
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const STATE: &str = "Ab-1_z";

    #[test]
    fn only_the_right_state_opens() {
        let judged = |target: &str| judge(&format!("GET {target} HTTP/1.1"), STATE);
        assert_eq!(judged("/?state=Ab-1_z&iss=https://accounts.google.com&code=4%2F0Ab&scope=a%20b"), Knock::Code("4/0Ab".into()));
        for denied in ["/?error=access_denied&state=Ab-1_z", "/?state=Ab-1_z", "/?state=Ab-1_z&code=", "/?state=Ab-1_z&code=a%20b", "/?state=Ab-1_z&code=x&error=y"] {
            assert_eq!(judged(denied), Knock::Denied, "{denied}");
        }
        for stranger in ["/", "/?code=x", "/?state=&code=x", "/?state=ab-1_z&code=x", "/?state=Ab-1_z%20&code=x", "/?state=Ab-1&code=x", "/?xstate=Ab-1_z&code=x", "/?state=%zz&code=x", "/?error=access_denied", "/?state=Ab-1_z2&code=x"] {
            assert_eq!(judged(stranger), Knock::Stranger, "{stranger}");
        }
        for other in ["/favicon.ico", "/favicon.ico?state=Ab-1_z&code=x", "//?state=Ab-1_z&code=x", "http://127.0.0.1/?state=Ab-1_z&code=x"] {
            assert_eq!(judged(other), Knock::Other, "{other}");
        }
        for line in ["", "GET", "POST /?state=Ab-1_z&code=x HTTP/1.1", "get /?state=Ab-1_z&code=x HTTP/1.1"] {
            assert_eq!(judge(line, STATE), Knock::Other, "{line}");
        }
        assert_eq!(judge("GET /?state=&code=x HTTP/1.1", ""), Knock::Stranger);
    }

    #[test]
    fn the_page_says_nothing_that_came_from_outside() {
        for knock in [Knock::Code("4/tajny-kod".into()), Knock::Denied, Knock::Stranger, Knock::Other] {
            let page = page(&knock);
            assert!(!page.contains("tajny-kod") && !page.to_lowercase().contains("<script") && page.contains("default-src 'none'"), "{page}");
            let (head, body) = page.split_once("\r\n\r\n").unwrap();
            assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        }
    }

    #[test]
    fn values_from_an_address_are_decoded() {
        assert_eq!((decode("4%2F0+a%C5%BC").as_deref(), decode("")), (Some("4/0 aż"), Some(String::new())));
        for wrong in ["%", "%2", "%zz", "%+1", "%ff"] {
            assert_eq!(decode(wrong), None, "{wrong}");
        }
    }

    /// Pyta tak jak przeglądarka i oddaje całą odpowiedź.
    fn knock(address: &str, target: &str) -> String {
        let mut stream = TcpStream::connect(address.strip_prefix("http://").unwrap().trim_end_matches('/')).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text
    }

    #[test]
    fn waits_through_strangers_and_silent_guests() {
        let door = Door::open().unwrap();
        let address = door.address();
        let waiting = thread::spawn(move || door.wait(STATE, Instant::now() + PATIENCE, &AtomicBool::new(false)));
        let silent = TcpStream::connect(address.strip_prefix("http://").unwrap().trim_end_matches('/')).unwrap();
        assert!(knock(&address, "/favicon.ico").starts_with("HTTP/1.1 404 "));
        assert!(knock(&address, "/?state=zgaduje&code=podstawiony").starts_with("HTTP/1.1 400 "));
        assert!(knock(&address, "/?state=Ab-1_z&code=prawdziwy").starts_with("HTTP/1.1 200 "));
        assert!(matches!(waiting.join().unwrap(), Ok(code) if code == "prawdziwy"));
        drop(silent);
        assert!(TcpStream::connect(address.strip_prefix("http://").unwrap().trim_end_matches('/')).is_err(), "po logowaniu nikt już nie otwiera");
    }

    #[test]
    fn gives_up_when_told_and_when_it_takes_too_long() {
        let since = Instant::now();
        assert!(matches!(Door::open().unwrap().wait(STATE, since + Duration::from_millis(150), &AtomicBool::new(false)), Err(No::Late)));
        let stop = Arc::new(AtomicBool::new(false));
        let waiting = thread::spawn({
            let stop = stop.clone();
            move || Door::open().unwrap().wait(STATE, Instant::now() + 2 * PATIENCE, &stop)
        });
        stop.store(true, SeqCst);
        assert!(matches!(waiting.join().unwrap(), Err(No::Cancelled)) && since.elapsed() < PATIENCE);
    }
}
