//! Losowa kolejność i powtarzanie w Aeri. Windows o nich nie wie, ale Aeri ma własne sterowanie dla programów na tym
//! samym komputerze (WebSocket pod 127.0.0.1), które człowiek włącza w jego ustawieniach. Nie ma tam hasła, więc
//! przed pierwszym słowem sprawdzamy, czy po drugiej stronie naprawdę jest Aeri. Wysyłamy wyłącznie te dwa polecenia.
//!
//! Łączymy się tylko na czas otwartego okienka. Wątek śpi, dopóki Aeri się nie odezwie, a budzi go też rozłączenie.

use super::modes::Goal;
use crate::Reply;
use controls::{
    media::{Modes, Repeat},
    port,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    hash::{BuildHasher, Hasher, RandomState},
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream},
    sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError},
    thread,
    time::Duration,
};

/// Stały numer portu, na którym słucha Aeri.
pub const PORT: u16 = 26540;
/// Tyle Aeri ma na przyjęcie połączenia i na każdą część odpowiedzi.
const PATIENCE: Duration = Duration::from_secs(2);
/// Windows potrzebuje chwili, żeby przypisać świeże połączenie do programu.
const OWNER: (usize, Duration) = (20, Duration::from_millis(25));
/// Tyle czekamy, aż Aeri pokaże skutek polecenia.
const EFFECT: Duration = Duration::from_millis(1800);
/// Zerwane połączenie odnawiamy najwyżej tyle razy na jedno otwarcie okienka i po takiej przerwie.
const RETRIES: usize = 3;
const PAUSE: Duration = Duration::from_millis(500);
/// Stan ma w sobie do 50 następnych utworów, czyli kilkanaście kilobajtów.
const MESSAGE: usize = 256 * 1024;
const HEAD: u64 = 4096;
/// Para klucz i odpowiedź z opisu protokołu (RFC 6455, rozdział 1.3). Zmienny klucz chroni przed starą odpowiedzią
/// z pośrednika, a tu żadnego nie ma, więc stały wystarcza i nie trzeba liczyć skrótu.
const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const ACCEPT: &str = "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";

fn switched_off() -> &'static str {
    words::pick(
        "Aeri nie pozwala jeszcze sobą sterować. Włącz w Aeri: Ustawienia, Połączenia, Stream Deck.",
        "Aeri does not allow this yet. Turn on in Aeri: Settings, Connections, Stream Deck.",
    )
}
fn not_connected() -> &'static str {
    words::pick("Nie ma teraz połączenia z Aeri. Spróbuj za chwilę.", "There is no connection to Aeri right now. Try again in a moment.")
}
fn no_effect() -> &'static str {
    words::pick("Aeri nie wykonało polecenia. Spróbuj jeszcze raz.", "Aeri did not carry out the command. Try again.")
}

/// Jak stoi sprawa ze sterowaniem Aeri.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// Okienko jest zamknięte albo właśnie się łączymy.
    #[default]
    Waiting,
    Ready,
    /// Aeri nie słucha: przełącznik w jego ustawieniach jest wyłączony.
    Off,
    /// Pod tym portem jest inny program albo Aeri mówi czymś, czego nie znamy.
    Strange,
}

/// Do czego program ma być podobny, żeby z nim rozmawiać: dostaje ścieżkę jego pliku exe.
type Judge = fn(&str) -> bool;

pub struct Remote {
    port: u16,
    ours: Judge,
    link: Mutex<Link>,
    /// Aeri przysłało nowy stan albo się rozłączyło.
    news: Condvar,
    /// Polecenia idą po jednym: każde liczy od stanu po poprzednim.
    turn: Mutex<()>,
}

#[derive(Default)]
struct Link {
    wanted: bool,
    /// Numer otwarcia. Wątek z poprzedniego niczego już tu nie zmienia.
    number: u64,
    stage: Stage,
    line: Option<Arc<Line>>,
    modes: Modes,
    /// Wątek skończył bez połączenia i sam już nie spróbuje.
    over: bool,
}

impl Remote {
    pub fn new(port: u16, ours: Judge) -> Self {
        Remote { port, ours, link: Mutex::default(), news: Condvar::new(), turn: Mutex::default() }
    }

    pub fn state(&self) -> (Stage, Modes) {
        let link = self.link.lock().unwrap();
        (link.stage, link.modes)
    }

    /// Łączy albo rozłącza, zależnie od `wanted`. Samo nie czeka na nic, więc wolno je wołać skądkolwiek.
    /// `heard` woła wątek połączenia po każdej wiadomości i zmianie, bez żadnej blokady.
    pub fn settle(self: &Arc<Self>, wanted: impl FnOnce() -> bool, heard: impl Fn() + Send + 'static) {
        let mut link = self.link.lock().unwrap();
        // Pytanie pod blokadą, żeby spóźniona odpowiedź „otwarte” nie wygrała z zamknięciem.
        let wanted = wanted();
        if link.wanted == wanted {
            return;
        }
        let fresh = Link { wanted, number: link.number + 1, ..Link::default() };
        let before = std::mem::replace(&mut *link, fresh);
        self.news.notify_all();
        if let Some(line) = before.line {
            line.hang_up();
        }
        if wanted {
            let (remote, number) = (self.clone(), link.number);
            thread::spawn(move || remote.talk(number, heard));
        }
    }

    /// Człowiek wrócił do okienka, więc mógł właśnie włączyć przełącznik w Aeri. Do odpowiedzi zostaje poprzedni stan,
    /// żeby napis nie mrugał. Działające albo dopiero powstające połączenie zostaje w spokoju.
    pub fn again(self: &Arc<Self>, heard: impl Fn() + Send + 'static) {
        let mut link = self.link.lock().unwrap();
        if link.wanted && link.over {
            link.over = false;
            let (remote, number) = (self.clone(), link.number);
            thread::spawn(move || remote.talk(number, heard));
        }
    }

    fn talk(&self, number: u64, heard: impl Fn()) {
        let mut stage = Stage::Off;
        for attempt in 0..=RETRIES {
            if attempt > 0 {
                thread::sleep(PAUSE);
            }
            match self.connect(number, &heard) {
                // Było połączenie i zniknęło: Aeri się zamknęło albo wyłączono przełącznik. Zaraz się okaże.
                Ok(()) => stage = Stage::Strange,
                Err(why) => {
                    stage = why;
                    break;
                }
            }
            if self.current(number).is_none() {
                return;
            }
        }
        if let Some(mut link) = self.current(number) {
            (link.stage, link.over) = (stage, true);
        }
        heard();
    }

    /// Stan, o ile to nadal to samo otwarcie okienka.
    fn current(&self, number: u64) -> Option<MutexGuard<'_, Link>> {
        Some(self.link.lock().unwrap()).filter(|link| link.number == number)
    }

    /// Jedno połączenie od początku do końca. `Err`, gdy w ogóle nie doszło do rozmowy.
    fn connect(&self, number: u64, heard: &impl Fn()) -> Result<(), Stage> {
        let (line, mut input) = open(self.port, self.ours)?;
        let line = Arc::new(line);
        match self.current(number) {
            Some(mut link) => link.line = Some(line.clone()),
            None => {
                line.hang_up();
                return Ok(());
            }
        }
        let mut known = None;
        let failed = loop {
            let modes = match next(&mut input, &line, known.is_none()) {
                Ok(text) => read(&text),
                Err(e) => break e,
            };
            // Nieznana wiadomość niczego nie psuje, ale za pierwszym razem ma przyjść stan.
            let Some(modes) = modes.or(known) else { break ErrorKind::InvalidData.into() };
            if known != Some(modes) {
                known = Some(modes);
                let Some(mut link) = self.current(number) else { return Ok(()) };
                (link.stage, link.modes) = (Stage::Ready, modes);
                self.news.notify_all();
            }
            heard();
        };
        line.hang_up();
        if let Some(mut link) = self.current(number) {
            (link.stage, link.modes, link.line) = (Stage::Waiting, Modes::default(), None);
            self.news.notify_all();
            if known.is_none() || failed.kind() == ErrorKind::InvalidData {
                eprintln!("Aeri: {failed}");
                return Err(Stage::Strange);
            }
        }
        heard();
        Ok(())
    }

    /// Wysyła jedno polecenie i czeka, aż Aeri pokaże jego skutek. `aim` dostaje stan w tej chwili.
    pub fn order(&self, aim: impl FnOnce(Modes) -> Option<Goal>) -> Reply<()> {
        let _turn = self.turn.lock().unwrap();
        let (line, number, now) = {
            let link = self.link.lock().unwrap();
            match (link.stage, &link.line) {
                (Stage::Ready, Some(line)) => (line.clone(), link.number, link.modes),
                (Stage::Off, _) => return Err(switched_off().into()),
                _ => return Err(not_connected().into()),
            }
        };
        let goal = aim(now).ok_or(no_effect())?;
        let Some(text) = command(goal, now) else {
            return if goal.is_met(now) { Ok(()) } else { Err(no_effect().into()) };
        };
        line.send(TEXT, text.as_bytes()).map_err(|e| {
            eprintln!("Aeri: {e}");
            not_connected()
        })?;
        let link = self.link.lock().unwrap();
        let unsettled = |link: &mut Link| link.number == number && link.stage == Stage::Ready && !goal.is_met(link.modes);
        let (link, _) = self.news.wait_timeout_while(link, EFFECT, unsettled).unwrap();
        if goal.is_met(link.modes) { Ok(()) } else { Err(no_effect().into()) }
    }
}

/// Polecenie, które prowadzi do celu; puste, gdy już tak jest. Losową kolejność Aeri tylko przełącza,
/// więc bez pewności, jaka jest teraz, nie wysyłamy niczego.
fn command(goal: Goal, now: Modes) -> Option<String> {
    if goal.is_met(now) {
        return None;
    }
    match goal {
        Goal::Shuffle(_) => now.shuffle.map(|_| serde_json::json!({ "cmd": "shuffle" }).to_string()),
        Goal::Repeat(repeat) => Some(serde_json::json!({ "cmd": "repeat", "value": repeat }).to_string()),
    }
}

/// To, co nas obchodzi w stanie Aeri. Reszta pól, także przyszłych, nie ma znaczenia, a zepsute pole
/// nie zabiera drugiego.
fn read(text: &str) -> Option<Modes> {
    #[derive(Deserialize)]
    struct Snapshot {
        #[serde(default)]
        shuffle: Value,
        #[serde(default)]
        repeat: Value,
    }
    let Snapshot { shuffle, repeat } = serde_json::from_str(text).ok()?;
    let modes = Modes { shuffle: shuffle.as_bool(), repeat: Repeat::deserialize(repeat).ok() };
    (modes != Modes::default()).then_some(modes)
}

/* ---- połączenie ---- */

const TEXT: u8 = 1;
const CONTINUATION: u8 = 0;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// Nasza strona połączenia: wysyłanie i rozłączanie z dowolnego wątku.
struct Line {
    stream: TcpStream,
    turn: Mutex<()>,
}

impl Line {
    fn send(&self, kind: u8, content: &[u8]) -> io::Result<()> {
        let _turn = self.turn.lock().unwrap();
        self.write(kind, content)
    }

    fn write(&self, kind: u8, content: &[u8]) -> io::Result<()> {
        (&self.stream).write_all(&framed(kind, content, mask()))
    }

    /// Żegna się i rozłącza. Budzi też wątek, który czeka na wiadomość.
    fn hang_up(&self) {
        match self.turn.try_lock() {
            Ok(_) | Err(TryLockError::Poisoned(_)) => drop(self.write(CLOSE, &1000u16.to_be_bytes())),
            Err(TryLockError::WouldBlock) => {} // ktoś właśnie pisze, a tu nie wolno czekać
        }
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

fn open(port: u16, ours: Judge) -> Result<(Line, BufReader<TcpStream>), Stage> {
    // Najpierw spis portów: na zamkniętym porcie samo łączenie trwa w Windows około dwóch sekund.
    let owners = port::listening(port);
    if owners.is_empty() {
        return Err(Stage::Off);
    }
    if !owners.iter().any(|exe| ours(exe)) {
        return Err(Stage::Strange);
    }
    let join = || -> io::Result<_> {
        let stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), PATIENCE)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.set_nodelay(true)?;
        let near = stream.local_addr()?.port();
        // Na jednym porcie mogą słuchać dwa programy, więc liczy się ten, kto odebrał.
        let (tries, step) = OWNER;
        let owner = (0..tries).find_map(|_| port::answering(port, near).or_else(|| {
            thread::sleep(step);
            None
        }));
        if !owner.is_some_and(|exe| ours(&exe)) {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "odpowiada inny program")); // bez tłumaczenia, tylko do dziennika
        }
        let mut input = BufReader::new(stream.try_clone()?);
        greet(&stream, &mut input, port)?;
        Ok((Line { stream, turn: Mutex::default() }, input))
    };
    join().map_err(|e| {
        eprintln!("Aeri: {e}");
        if e.kind() == ErrorKind::ConnectionRefused { Stage::Off } else { Stage::Strange }
    })
}

/// Przejście z HTTP na WebSocket. Nagłówka Origin nie podajemy: ma go tylko strona w przeglądarce.
fn greet(mut stream: &TcpStream, input: &mut impl BufRead, port: u16) -> io::Result<()> {
    let head = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    if agrees(input)? { Ok(()) } else { Err(ErrorKind::InvalidData.into()) }
}

fn agrees(input: &mut impl BufRead) -> io::Result<bool> {
    let mut head = input.take(HEAD);
    let mut line = String::new();
    head.read_line(&mut line)?;
    let switched = line.split(' ').nth(1) == Some("101");
    let mut accepted = false;
    loop {
        line.clear();
        if head.read_line(&mut line)? == 0 {
            return Err(ErrorKind::UnexpectedEof.into()); // urwane albo za długie
        }
        match line.trim_end().split_once(':') {
            Some((name, value)) => accepted |= name.eq_ignore_ascii_case("sec-websocket-accept") && value.trim() == ACCEPT,
            None if line.trim_end().is_empty() => return Ok(switched && accepted),
            None => return Err(ErrorKind::InvalidData.into()),
        }
    }
}

/// Następna wiadomość tekstowa. Na jej początek czeka bez końca, chyba że ma przyjść od razu (`soon`),
/// a na resztę już zaczętej tylko `PATIENCE`.
fn next(input: &mut BufReader<TcpStream>, line: &Line, soon: bool) -> io::Result<String> {
    let mut whole = Vec::new();
    let mut started = false;
    loop {
        if input.buffer().is_empty() {
            line.stream.set_read_timeout((soon || started).then_some(PATIENCE))?;
            if input.fill_buf()?.is_empty() {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            line.stream.set_read_timeout(Some(PATIENCE))?;
        }
        let Frame { last, kind, content } = frame(input, MESSAGE - whole.len())?;
        match kind {
            TEXT | BINARY if started => return Err(ErrorKind::InvalidData.into()),
            CONTINUATION if !started => return Err(ErrorKind::InvalidData.into()),
            TEXT | CONTINUATION => {
                whole.extend(content);
                started = !last;
                if last {
                    return String::from_utf8(whole).map_err(|_| ErrorKind::InvalidData.into());
                }
            }
            PING => line.send(PONG, &content)?,
            PONG => {}
            CLOSE => return Err(ErrorKind::ConnectionAborted.into()),
            _ => return Err(ErrorKind::InvalidData.into()), // Aeri mówi tylko tekstem
        }
    }
}

#[derive(PartialEq, Debug)]
struct Frame {
    last: bool,
    kind: u8,
    content: Vec<u8>,
}

/// Jedna ramka od serwera, najwyżej `room` bajtów treści.
fn frame(input: &mut impl Read, room: usize) -> io::Result<Frame> {
    let mut head = [0; 2];
    input.read_exact(&mut head)?;
    let [first, second] = head;
    let (last, kind) = (first & 0x80 != 0, first & 0x0f);
    // Rozszerzeń nie uzgadnialiśmy, a serwer niczego nie maskuje.
    if first & 0x70 != 0 || second & 0x80 != 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    let size = match second {
        126 => {
            let mut size = [0; 2];
            input.read_exact(&mut size)?;
            u64::from(u16::from_be_bytes(size))
        }
        127 => {
            let mut size = [0; 8];
            input.read_exact(&mut size)?;
            u64::from_be_bytes(size)
        }
        size => u64::from(size),
    };
    let control = kind >= CLOSE;
    if control && (!last || size > 125) || size > room as u64 && !control {
        return Err(io::Error::new(ErrorKind::InvalidData, "za długa wiadomość")); // bez tłumaczenia, tylko do dziennika
    }
    let mut content = vec![0; size as usize];
    input.read_exact(&mut content)?;
    Ok(Frame { last, kind, content })
}

/// Ramka od nas. Klient musi zamaskować treść; polecenia są krótkie, więc dłuższych nie obsługujemy.
fn framed(kind: u8, content: &[u8], mask: [u8; 4]) -> Vec<u8> {
    debug_assert!(content.len() <= 125);
    let hidden = content.iter().zip(mask.iter().cycle()).map(|(byte, mask)| byte ^ mask);
    [0x80 | kind, 0x80 | content.len() as u8].into_iter().chain(mask).chain(hidden).collect()
}

fn mask() -> [u8; 4] {
    let [a, b, c, d, ..] = RandomState::new().build_hasher().finish().to_ne_bytes();
    [a, b, c, d]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        sync::mpsc::{channel, Receiver, Sender},
        time::Instant,
    };

    const SOON: Duration = Duration::from_secs(5);

    fn modes(shuffle: impl Into<Option<bool>>, repeat: impl Into<Option<Repeat>>) -> Modes {
        Modes { shuffle: shuffle.into(), repeat: repeat.into() }
    }

    /// Udawane Aeri: gdy trzeba, naprawdę zmienia stan po poleceniu.
    struct Fake {
        port: u16,
        listener: Arc<TcpListener>,
        /// Co przyszło: najpierw nagłówki, potem polecenia, a na końcu pusty napis.
        said: Receiver<String>,
        tell: Sender<Vec<u8>>,
    }

    fn text(content: &str) -> Vec<u8> {
        let size = content.len() as u16;
        [&[0x81, 126], &size.to_be_bytes()[..], content.as_bytes()].concat()
    }

    fn snapshot(shuffle: bool, repeat: &str) -> Vec<u8> {
        let next: Vec<_> = (0..50).map(|index| serde_json::json!({ "index": index, "title": "Następny utwór" })).collect();
        text(&serde_json::json!({ "id": null, "title": "Utwór", "volume": 0.4, "up_next": next, "shuffle": shuffle, "repeat": repeat, "nowe": {} }).to_string())
    }

    fn unmasked(input: &mut impl Read) -> Option<(u8, String)> {
        let mut head = [0; 6];
        input.read_exact(&mut head).ok()?;
        assert_eq!(head[1] & 0x80, 0x80, "klient maskuje");
        let mut content = vec![0; usize::from(head[1] & 0x7f)];
        input.read_exact(&mut content).ok()?;
        content.iter_mut().zip(head[2..].iter().cycle()).for_each(|(byte, mask)| *byte ^= mask);
        Some((head[0] & 0x0f, String::from_utf8_lossy(&content).into_owned()))
    }

    impl Fake {
        /// `first` idzie zaraz po powitaniu. `obeys`: polecenia zmieniają stan.
        fn start(first: Vec<u8>, obeys: bool) -> Self {
            let listener = Arc::new(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap());
            let port = listener.local_addr().unwrap().port();
            let (say, said) = channel();
            let (tell, told) = channel::<Vec<u8>>();
            let door = listener.clone();
            thread::spawn(move || {
                let Ok((stream, _)) = door.accept() else { return };
                drop(door);
                let mut input = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    if input.read_line(&mut head).unwrap_or(0) == 0 {
                        return drop(say.send(String::new()));
                    }
                }
                let _ = say.send(head);
                let hello = format!("HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {ACCEPT}\r\n\r\n");
                let mut output = stream.try_clone().unwrap();
                let _ = output.write_all(&[hello.into_bytes(), first].concat());
                thread::spawn(move || {
                    for part in told {
                        if part.is_empty() {
                            let _ = stream.shutdown(Shutdown::Both); // Aeri zniknęło bez pożegnania
                        }
                        let _ = (&stream).write_all(&part);
                    }
                });
                let (mut shuffle, mut repeat) = (false, "off".to_owned());
                while let Some((kind, order)) = unmasked(&mut input) {
                    if kind == TEXT && obeys {
                        let order: Value = serde_json::from_str(&order).unwrap();
                        match order["cmd"].as_str() {
                            Some("shuffle") => shuffle = !shuffle,
                            Some("repeat") => repeat = order["value"].as_str().unwrap().into(),
                            _ => panic!("nieznane polecenie"),
                        }
                        let _ = output.write_all(&snapshot(shuffle, &repeat));
                    }
                    let _ = say.send(format!("{kind} {order}"));
                }
                let _ = say.send(String::new());
            });
            Fake { port, listener, said, tell }
        }

        fn said(&self) -> String {
            self.said.recv_timeout(SOON).expect("Aeri nic nie usłyszało")
        }
    }

    fn anyone(_: &str) -> bool {
        true
    }

    /// Ten sam plik exe co próba, czyli ten, w którym gra udawane Aeri.
    fn itself(exe: &str) -> bool {
        std::env::current_exe().is_ok_and(|own| own.to_string_lossy().eq_ignore_ascii_case(exe))
    }

    fn opened(port: u16, ours: Judge) -> Arc<Remote> {
        let remote = Arc::new(Remote::new(port, ours));
        remote.settle(|| true, || {});
        remote
    }

    fn wait_for(remote: &Remote, stage: Stage) -> Modes {
        let since = Instant::now();
        loop {
            let (now, modes) = remote.state();
            if now == stage {
                return modes;
            }
            assert!(since.elapsed() < SOON, "jest {now:?}, a miało być {stage:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn orders_reach_aeri_and_their_effect_comes_back() {
        let fake = Fake::start(snapshot(false, "off"), true);
        let remote = opened(fake.port, itself);
        assert_eq!(wait_for(&remote, Stage::Ready), modes(false, Repeat::Off));
        let head = fake.said().to_lowercase();
        assert!(head.starts_with("get / http/1.1\r\n") && !head.contains("origin"), "{head}");

        remote.order(|_| Some(Goal::Shuffle(true))).unwrap();
        assert_eq!(fake.said(), r#"1 {"cmd":"shuffle"}"#);
        assert_eq!(remote.state().1, modes(true, Repeat::Off));
        // Jest już włączona, więc drugie przełączenie tylko by ją wyłączyło.
        remote.order(|_| Some(Goal::Shuffle(true))).unwrap();
        remote.order(|now| Some(Goal::Repeat(now.repeat?.next()))).unwrap();
        assert_eq!(fake.said(), r#"1 {"cmd":"repeat","value":"all"}"#);
        remote.order(|now| Some(Goal::Repeat(now.repeat?.next()))).unwrap();
        assert_eq!(fake.said(), r#"1 {"cmd":"repeat","value":"one"}"#);
        assert_eq!(remote.state().1, modes(true, Repeat::One));

        remote.settle(|| false, || {});
        assert!(fake.said().starts_with("8 "), "zamknięte okienko żegna się");
        assert_eq!(fake.said(), "", "i rozłącza");
        assert_eq!(remote.state(), (Stage::Waiting, Modes::default()));
        assert!(remote.order(|_| Some(Goal::Shuffle(true))).is_err());
    }

    #[test]
    fn a_stranger_on_the_port_hears_nothing() {
        let fake = Fake::start(snapshot(false, "off"), true);
        let remote = opened(fake.port, |_| false);
        wait_for(&remote, Stage::Strange);
        assert!(fake.said.recv_timeout(Duration::from_millis(200)).is_err(), "nie doszło nawet do połączenia");
        assert!(remote.order(|_| Some(Goal::Shuffle(true))).is_err());
    }

    #[test]
    fn a_closed_port_means_the_switch_is_off() {
        // Port zajęty przez zwykłe połączenie: nikt na nim nie słucha i nie weźmie go inna próba.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let taken = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let port = taken.local_addr().unwrap().port();
        let since = Instant::now();
        let remote = opened(port, anyone);
        wait_for(&remote, Stage::Off);
        assert!(since.elapsed() < Duration::from_secs(1), "bez czekania na odmowę Windows");
        assert_eq!(remote.order(|_| Some(Goal::Shuffle(true))).unwrap_err(), switched_off());
    }

    #[test]
    fn coming_back_tries_again_only_after_a_failure() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let taken = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let remote = opened(taken.local_addr().unwrap().port(), anyone);
        let (say, told) = channel();
        let again = || {
            let say = say.clone();
            remote.again(move || {
                let _ = say.send(());
            });
        };
        wait_for(&remote, Stage::Off);
        again();
        assert_eq!(remote.state().0, Stage::Off, "napis nie mruga");
        told.recv_timeout(SOON).expect("druga próba");
        remote.settle(|| false, || {});
        again();
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err(), "zamknięte okienko o nic nie pyta");

        let fake = Fake::start(snapshot(false, "off"), true);
        let remote = opened(fake.port, itself);
        wait_for(&remote, Stage::Ready);
        remote.again(|| {});
        assert_eq!(remote.state().0, Stage::Ready);
        assert!(remote.order(|_| Some(Goal::Shuffle(true))).is_ok(), "to samo połączenie działa dalej");
    }

    #[test]
    fn a_dropped_connection_ends_without_hanging() {
        let fake = Fake::start(snapshot(true, "one"), true);
        let remote = opened(fake.port, itself);
        assert_eq!(wait_for(&remote, Stage::Ready), modes(true, Repeat::One));
        let Fake { listener, tell, .. } = fake;
        drop(listener); // wyłączono przełącznik
        tell.send(Vec::new()).unwrap();
        wait_for(&remote, Stage::Off);
        assert_eq!(remote.state().1, Modes::default(), "stare wartości nie zostają");
    }

    #[test]
    fn an_order_without_effect_is_not_a_success() {
        let fake = Fake::start(snapshot(false, "off"), false);
        let remote = opened(fake.port, itself);
        wait_for(&remote, Stage::Ready);
        let since = Instant::now();
        assert_eq!(remote.order(|_| Some(Goal::Shuffle(true))).unwrap_err(), no_effect());
        assert!(since.elapsed() >= EFFECT);
        // Zamknięcie okienka kończy czekanie od razu.
        let closing = remote.clone();
        let since = Instant::now();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            closing.settle(|| false, || {});
        });
        assert!(remote.order(|_| Some(Goal::Repeat(Repeat::One))).is_err());
        assert!(since.elapsed() < EFFECT);
    }

    #[test]
    fn too_much_or_nonsense_is_refused() {
        let huge = [&[0x81, 127], &(MESSAGE as u64 + 1).to_be_bytes()[..]].concat();
        for bad in [huge, text("to nie stan"), text("{}"), vec![0x82, 0], vec![0xc1, 0], vec![0x80, 0], vec![0x81, 0x80, 0, 0, 0, 0]] {
            let fake = Fake::start(bad.clone(), true);
            let remote = opened(fake.port, itself);
            wait_for(&remote, Stage::Strange);
            fake.said(); // nagłówki
            assert!(fake.said().starts_with("8 "), "{bad:?}");
        }
    }

    #[test]
    fn a_message_may_come_in_parts_with_a_ping_between() {
        let whole = br#"{"shuffle":true,"repeat":"all"}"#;
        let (one, two) = whole.split_at(10);
        let part = |head: u8, content: &[u8]| [&[head, content.len() as u8], content].concat();
        let fake = Fake::start([part(0x01, one), part(0x89, b"hej"), part(0x80, two)].concat(), true);
        let remote = opened(fake.port, itself);
        assert_eq!(wait_for(&remote, Stage::Ready), modes(true, Repeat::All));
        fake.said();
        assert_eq!(fake.said(), "10 hej");
        // Późniejsza wiadomość, której nie znamy, niczego nie zmienia.
        fake.tell.send(text(r#"{"event":"hello"}"#)).unwrap();
        fake.tell.send(text(r#"{"shuffle":false,"repeat":"all"}"#)).unwrap();
        let since = Instant::now();
        while remote.state().1.shuffle != Some(false) {
            assert!(since.elapsed() < SOON);
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(remote.state().0, Stage::Ready);
    }

    #[test]
    fn broken_fields_do_not_take_the_others_down() {
        assert_eq!(read(r#"{"shuffle":true,"repeat":"smart","volume":"x"}"#), Some(modes(true, None)));
        assert_eq!(read(r#"{"repeat":"one","shuffle":3}"#), Some(modes(None, Repeat::One)));
        assert_eq!(read(r#"{"title":"Utwór"}"#), None);
        assert_eq!(read("[]"), None);
        assert_eq!(read("nic"), None);
    }

    #[test]
    fn shuffle_is_switched_only_when_it_differs() {
        assert_eq!(command(Goal::Shuffle(true), modes(true, None)), None);
        assert_eq!(command(Goal::Shuffle(true), modes(None, None)), None, "nie wiadomo, od czego zacząć");
        assert_eq!(command(Goal::Shuffle(false), modes(true, None)).as_deref(), Some(r#"{"cmd":"shuffle"}"#));
        assert_eq!(command(Goal::Repeat(Repeat::Off), modes(None, Repeat::Off)), None);
        assert_eq!(command(Goal::Repeat(Repeat::Off), modes(None, None)).as_deref(), Some(r#"{"cmd":"repeat","value":"off"}"#));
    }

    #[test]
    fn a_long_greeting_is_refused() {
        let agreed = |head: &str| agrees(&mut head.as_bytes()).ok();
        assert_eq!(agreed(&format!("HTTP/1.1 101 OK\r\nsec-websocket-accept:{ACCEPT}\r\n\r\n")), Some(true));
        assert_eq!(agreed(&format!("HTTP/1.1 403 Forbidden\r\nSec-WebSocket-Accept: {ACCEPT}\r\n\r\n")), Some(false));
        assert_eq!(agreed("HTTP/1.1 101 OK\r\nSec-WebSocket-Accept: inne\r\n\r\n"), Some(false));
        assert_eq!(agreed(&format!("HTTP/1.1 101 OK\r\nA: {}\r\n\r\n", "x".repeat(HEAD as usize))), None);
        assert_eq!(agreed("HTTP/1.1 101 OK\r\n"), None);
    }
}
