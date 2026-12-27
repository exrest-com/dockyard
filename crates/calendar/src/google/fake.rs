//! Udawany Google na tym komputerze.

use super::{door::decode, Servers};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug)]
pub struct Asked {
    pub method: String,
    /// Bez parametrów.
    pub path: String,
    query: String,
    headers: String,
    body: String,
}

impl Asked {
    /// Parametr z adresu, a przy formularzu z treści.
    pub fn param(&self, name: &str) -> Option<String> {
        let from = if self.method == "POST" { &self.body } else { &self.query };
        from.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('=')).and_then(decode)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.lines().find_map(|line| line.split_once(':').filter(|(known, _)| known.eq_ignore_ascii_case(name))).map(|(_, value)| value.trim())
    }
}

pub struct Fake {
    pub servers: Servers,
    asked: Arc<Mutex<Vec<Asked>>>,
    stop: Arc<AtomicBool>,
}

impl Fake {
    /// `answer` mówi, jaki numer i jaką treść ma odpowiedź. Każde pytanie idzie po kolei.
    pub fn new(answer: impl Fn(&Asked) -> (u16, Value) + Send + 'static) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let here = format!("http://{}", server.local_addr().unwrap());
        server.set_nonblocking(true).unwrap();
        let (asked, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        thread::spawn({
            let (asked, stop) = (asked.clone(), stop.clone());
            move || {
                while !stop.load(SeqCst) {
                    let Ok((stream, _)) = server.accept() else {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    // Windows otwiera czasem połączenie na zapas i niczego nim nie pyta.
                    if let Some((one, mut stream)) = read(stream) {
                        let (status, body) = answer(&one);
                        asked.lock().unwrap().push(one);
                        let body = if body.is_null() { String::new() } else { body.to_string() };
                        let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nSet-Cookie: a=b\r\nLocation: /dalej\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                    }
                }
            }
        });
        let at = |path: &str| format!("{here}{path}");
        Self { servers: Servers { sign_in: at("/auth"), token: at("/token"), revoke: at("/revoke"), api: at("/api") }, asked, stop }
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

fn read(mut stream: TcpStream) -> Option<(Asked, TcpStream)> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let (mut text, mut piece) = (String::new(), [0; 4096]);
    loop {
        let length = stream.read(&mut piece).ok().filter(|length| *length > 0)?;
        text.push_str(&String::from_utf8_lossy(&piece[..length]));
        let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
        let (first, headers) = head.split_once("\r\n").unwrap_or((head, ""));
        let mut words = first.split(' ');
        let (method, target) = (words.next()?, words.next()?);
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let asked = Asked { method: method.into(), path: path.into(), query: query.into(), headers: headers.into(), body: body.into() };
        if body.len() >= asked.header("content-length").and_then(|length| length.parse().ok()).unwrap_or(0) {
            return Some((asked, stream));
        }
    }
}

/// Tak Google opisuje kłopot.
pub fn fault(reason: &str) -> Value {
    json!({ "error": { "errors": [{ "domain": "x", "reason": reason, "message": "Tajna treść" }], "code": 400, "message": "Tajna treść" } })
}
