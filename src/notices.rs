//! Powiadomienia Windows w naszym okienku. Ich treść jest prywatna: trzymamy ją tylko w pamięci i tylko wtedy, gdy
//! widać dzwonek albo okienko. Dostaje ją wyłącznie okienko, a pasek i ustawienia znają same liczby.
//! Żadne narzędzie asystenta jej nie podaje. Wyskakujące dymki dalej pokazuje sam Windows.

mod source;

use crate::{config::{lenient, Store}, dock::Dock, hide_popup, launch_on, pane::Pane, pins, report, taskbar::{self, Taskbar}, win, Popup, Reply};
use serde::{Deserializer, Serialize};
use source::{Access, App, Apps, Signal};
use std::{
    collections::HashMap,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Programy lubią odzywać się seriami, więc chwilę zbieramy.
const GATHER: Duration = Duration::from_millis(600);
/// Nie pytamy Windows częściej niż co tyle.
const PAUSE: Duration = Duration::from_secs(3);
/// Tyle po usunięciu sprawdzamy, czy Windows naprawdę je usunął.
const CHECK: Duration = Duration::from_secs(2);
/// Tyle wpisów trafia do okienka.
const MOST: usize = 200;
const NAME: usize = 60;
const TITLE: usize = 140;
const TEXT: usize = 800;

/// To, co wiadomo o powiadomieniu z Windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    id: u32,
    /// Milisekundy od 1970 roku.
    when: i64,
    /// AppUserModelID programu.
    app: String,
    texts: Vec<String>,
}

/// Ustawienia. O samych powiadomieniach nie ma tu nic poza chwilą, w której człowiek ostatnio na nie patrzył.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Options {
    /// Dzwonek ma liczbę zamiast kropki.
    pub number: bool,
    /// Milisekundy od 1970 roku.
    pub seen: i64,
}

/// Zepsuty wpis wraca do domyślnego i nie zabiera ze sobą innych ustawień.
pub fn options_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Options, D::Error> {
    let saved: serde_json::Value = lenient(from)?.unwrap_or_default();
    Ok(Options { number: saved["number"].as_bool().unwrap_or_default(), seen: saved["seen"].as_i64().unwrap_or_default() })
}

/// Lista dla okienka.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    access: Access,
    /// Windows nie odpowiedział, więc lista może być stara albo pusta.
    trouble: bool,
    /// Ile jest wszystkich, także tych, które się nie zmieściły.
    total: usize,
    groups: Vec<Group>,
}

/// Powiadomienia jednego programu, od najnowszego.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Group {
    id: String,
    name: String,
    /// `None`: tego programu nie da się otworzyć.
    target: Option<String>,
    notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Note {
    id: u32,
    when: i64,
    title: String,
    text: String,
    /// Przyszło po poprzednim otwarciu okienka.
    fresh: bool,
}

/// To, co wie pasek i ustawienia: same liczby.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Sign {
    fresh: usize,
    total: usize,
    pub number: bool,
}

enum Order {
    /// Coś się włączyło albo wyłączyło; trzeba sprawdzić, czy ktoś jeszcze patrzy.
    Look,
    Opened,
    /// Windows zapisał, że coś przyszło.
    Changed,
    Remove(Vec<u32>),
    /// Te, które człowiek widział, i starsze od nich, które nie zmieściły się w okienku.
    Clear(Vec<u32>),
    Closed,
}

pub struct Notices {
    view: Mutex<View>,
    sign: Mutex<Sign>,
    line: Sender<Order>,
}

/// Napis bez znaków sterujących i nie dłuższy niż `most`. Te, które odwracają kierunek pisma, udają inny tekst.
fn clean(text: &str, most: usize) -> String {
    let plain = text.replace("\r\n", "\n");
    let odd = |c: &char| c.is_control() && *c != '\n' || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let plain: String = plain.trim().chars().filter(|c| !odd(c)).take(most + 1).collect();
    if plain.chars().count() <= most {
        return plain;
    }
    let short: String = plain.chars().take(most - 1).collect();
    format!("{}…", short.trim_end())
}

/// Tytuł w jednym wierszu i reszta pod nim.
fn words_of(texts: &[String]) -> (String, String) {
    let mut lines = texts.iter().filter(|text| !text.trim().is_empty());
    let title = lines.next().map(|title| clean(&title.split_whitespace().collect::<Vec<_>>().join(" "), TITLE)).unwrap_or_default();
    (title, clean(&lines.map(|line| line.trim()).collect::<Vec<_>>().join("\n"), TEXT))
}

/// Grupy od tej, w której ostatnio coś przyszło.
fn grouped(mut toasts: Vec<&Toast>, apps: &Apps, marked: i64) -> Vec<Group> {
    toasts.sort_by_key(|toast| std::cmp::Reverse((toast.when, toast.id)));
    let mut groups: Vec<Group> = Vec::new();
    for toast in toasts.into_iter().take(MOST) {
        let (title, text) = words_of(&toast.texts);
        let note = Note { id: toast.id, when: toast.when, title, text, fresh: toast.when > marked };
        match groups.iter_mut().find(|group| group.id == toast.app) {
            Some(group) => group.notes.push(note),
            None => {
                let App { name, target } = apps.get(&toast.app).cloned().unwrap_or_default();
                groups.push(Group { id: toast.app.clone(), name: clean(&name, NAME), target, notes: vec![note] });
            }
        }
    }
    groups
}

/// Wszystko, co wątek wie o powiadomieniach.
#[derive(Default)]
struct Board {
    access: Access,
    trouble: bool,
    toasts: Vec<Toast>,
    apps: Apps,
    /// Usunięte przed chwilą. Windows potrafi oddać je jeszcze raz.
    gone: HashMap<u32, Instant>,
    /// Do kiedy człowiek wszystko widział.
    seen: i64,
    /// To samo sprzed tego otwarcia, żeby okienko mogło pokazać, co jest nowe.
    marked: i64,
    /// Widok okienka zgłosił, że jest otwarty. Wcześniej nikt jeszcze niczego nie zobaczył.
    open: bool,
    asked: Option<Instant>,
}

impl Board {
    fn left(&self) -> impl Iterator<Item = &Toast> {
        self.toasts.iter().filter(|toast| !self.gone.contains_key(&toast.id))
    }

    fn view(&self) -> View {
        View { access: self.access, trouble: self.trouble, total: self.left().count(), groups: grouped(self.left().collect(), &self.apps, self.marked) }
    }

    fn fresh(&self) -> usize {
        self.left().filter(|toast| toast.when > self.seen).count()
    }

    fn take(&mut self, access: Access, found: Option<Vec<Toast>>) {
        self.asked = Some(Instant::now());
        self.access = access;
        self.trouble = access == Access::Allowed && found.is_none();
        self.gone.retain(|_, since| since.elapsed() < CHECK);
        match found {
            Some(toasts) => self.toasts = toasts,
            None if access != Access::Allowed => self.toasts.clear(),
            None => {} // Windows milczy; to, co było, jest lepsze niż nic
        }
    }

    fn opened(&mut self) {
        if !std::mem::replace(&mut self.open, true) {
            self.marked = self.seen;
        }
    }

    /// Co znika razem z tymi, które były w okienku: starsze, o których mówiła tylko liczba. Nowsze przyszło już po kliknięciu.
    fn up_to(&self, seen: &[u32]) -> Vec<u32> {
        let at = |toast: &Toast| (toast.when, toast.id);
        let oldest = self.left().filter(|toast| seen.contains(&toast.id)).map(at).min();
        self.left().filter(|toast| seen.contains(&toast.id) || oldest.is_some_and(|oldest| at(toast) < oldest)).map(|toast| toast.id).collect()
    }

    /// Człowiek patrzy, więc od teraz nic nie jest nowe. `true`: coś było.
    fn look_at_all(&mut self, now: i64) -> bool {
        let some = self.open && self.fresh() > 0;
        if some {
            // Zegar mógł się cofnąć, a powiadomienie z przyszłości nie może być nowe w nieskończoność.
            self.seen = self.toasts.iter().map(|toast| toast.when).fold(now, i64::max);
        }
        some
    }

    fn remove(&mut self, ids: &[u32]) {
        self.gone.extend(ids.iter().map(|id| (*id, Instant::now())));
        self.toasts.retain(|toast| !ids.contains(&toast.id));
    }

    /// Kiedy zapytać Windows po tym, jak dał znać.
    fn soon(&self) -> Instant {
        let next = Instant::now() + GATHER;
        self.asked.map_or(next, |asked| next.max(asked + PAUSE))
    }
}

pub fn start(app: &AppHandle) {
    let (line, orders) = channel();
    let options = app.state::<Store>().peek(|config| config.notices);
    let sign = Sign { number: options.number, ..Sign::default() };
    app.manage(Notices { view: Mutex::default(), sign: Mutex::new(sign), line: line.clone() });
    let app = app.clone();
    thread::spawn(move || {
        let _apartment = source::Apartment::new();
        let mut board = Board { seen: options.seen, ..Board::default() };
        let mut watch: Option<Option<Signal>> = None; // `Some(None)`: Windows nie ma czym dać znać
        let mut due: Option<Instant> = None;
        loop {
            if !is_wanted(&app) {
                // Nikt nie patrzy, więc treść znika z pamięci, a dzwonek zostaje, jaki był.
                if watch.take().is_some() {
                    board = Board { seen: board.seen, ..Board::default() };
                    *app.state::<Notices>().view.lock().unwrap() = View::default();
                }
                due = None;
            } else if watch.is_none() {
                let line = line.clone();
                watch = Some(Signal::new(move || drop(line.send(Order::Changed))));
                due = Some(Instant::now());
            }
            if due.is_some_and(|at| at <= Instant::now()) {
                due = None;
                let access = source::access();
                let found = if access == Access::Allowed { source::read(&mut board.apps).ok() } else { None };
                board.take(access, found);
                show(&app, &mut board);
            }
            let order = match due {
                Some(at) => orders.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let order = order.map(|order| match order {
                // Po numerach, a nie jednym poleceniem Windows, bo ono zabrałoby też to, co przyszło przed ułamkiem sekundy.
                Order::Clear(seen) => Order::Remove(board.up_to(&seen)),
                other => other,
            });
            match order {
                Ok(Order::Look | Order::Clear(_)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Order::Closed) => board.open = false,
                Ok(Order::Opened) => {
                    board.opened();
                    if board.asked.is_some() {
                        show(&app, &mut board); // od razu to, co wiadomo, a zaraz potem to, co mówi Windows
                    }
                    due = Some(Instant::now());
                }
                Ok(Order::Changed) => due = Some(due.map_or(board.soon(), |at| at.min(board.soon()))),
                Ok(Order::Remove(ids)) => {
                    board.remove(&ids);
                    show(&app, &mut board);
                    source::remove(&ids);
                    due = Some(Instant::now() + CHECK);
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

/// Bez okienka i bez dzwonka na widocznym pasku nikt na to nie patrzy i nic nie działa.
fn is_wanted(app: &AppHandle) -> bool {
    is_open(app) || app.state::<Store>().peek(|config| config.replace_taskbar && config.parts.notices) && !app.state::<Taskbar>().shown.lock().unwrap().is_empty()
}

fn is_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Notices)
}

/// Okienko dostaje listę, a pasek liczby, i tylko wtedy, gdy coś się zmieniło.
fn show(app: &AppHandle, board: &mut Board) {
    if is_open(app) && board.look_at_all(now()) {
        let seen = board.seen;
        if let Err(message) = app.state::<Store>().update(|config| config.notices.seen = seen) {
            eprintln!("powiadomienia: {message}");
        }
    }
    let state = app.state::<Notices>();
    let view = board.view();
    let changed = {
        let mut known = state.view.lock().unwrap();
        *known != view && { known.clone_from(&view); true }
    };
    if changed {
        let _ = app.emit("notices", view);
    }
    let (fresh, total) = (board.fresh(), board.left().count());
    tell(app, |sign| Sign { fresh, total, ..sign });
}

fn tell(app: &AppHandle, change: impl FnOnce(Sign) -> Sign) {
    let sign = {
        let state = app.state::<Notices>();
        let mut known = state.sign.lock().unwrap();
        let next = change(*known);
        if *known == next {
            return;
        }
        *known = next;
        next
    };
    let _ = app.emit("notices-sign", sign);
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn send(app: &AppHandle, order: Order) {
    if let Some(state) = app.try_state::<Notices>() {
        let _ = state.line.send(order);
    }
}

/// Pasek się pokazał albo schował, dzwonek włączono lub wyłączono.
pub fn look(app: &AppHandle) {
    send(app, Order::Look);
}

/// Okienko się zamknęło, a bez dzwonka na pasku nikt już na powiadomienia nie patrzy.
pub fn closed(app: &AppHandle) {
    send(app, Order::Closed);
}

/// To, co już wiadomo. Tylko dla okienka z powiadomieniami.
pub fn known(app: &AppHandle) -> View {
    app.state::<Notices>().view.lock().unwrap().clone()
}

pub fn remove(app: &AppHandle, ids: Vec<u32>) {
    send(app, Order::Remove(ids));
}

pub fn clear(app: &AppHandle, ids: Vec<u32>) {
    send(app, Order::Clear(ids));
}

pub fn notices_sign(app: AppHandle) -> Sign {
    *app.state::<Notices>().sign.lock().unwrap()
}

/// Okienko się otworzyło.
pub fn notices_check(app: AppHandle) {
    send(&app, Order::Opened);
}

/// Windows zapyta człowieka o zgodę. Czekanie na nią nie może zatrzymać niczego innego.
pub async fn notices_allow(app: AppHandle) -> Reply<()> {
    let (sender, asked) = channel();
    app.run_on_main_thread(move || drop(sender.send(source::ask()))).map_err(|e| e.to_string())?;
    spawn_blocking(move || {
        let _apartment = source::Apartment::new();
        let Ok(asked) = asked.recv() else { return };
        if source::answer(asked) == Access::Unasked {
            report(&app, words::pick("Windows nie dał zgody. Włącz „Dostęp do powiadomień” w ustawieniach prywatności Windows.", "Windows did not give permission. Turn on “Notification access” in the privacy settings of Windows.").into());
        }
        send(&app, Order::Opened);
    })
    .await
    .map_err(|e| e.to_string())
}

/// Liczba zamiast kropki na dzwonku.
pub async fn notices_number(app: AppHandle, on: bool) -> Reply<()> {
    app.state::<Store>().update(|config| config.notices.number = on)?;
    tell(&app, |sign| Sign { number: on, ..sign });
    Ok(())
}

/// Otwiera program, od którego jest powiadomienie. Samego powiadomienia nie da się „kliknąć” z zewnątrz, więc nie wiadomo,
/// co program pokaże. Działający wychodzi na wierzch, zamiast uruchamiać się drugi raz.
pub async fn launch(pane: Pane, group: String) {
    let app = pane.app();
    let target = app.state::<Notices>().view.lock().unwrap().groups.iter().find(|one| one.id == group).and_then(|one| one.target.clone());
    let Some(target) = target else { return };
    let screen = pane.screen();
    hide_popup(app);
    let running = spawn_blocking({
        let (app, target) = (app.clone(), target.clone());
        move || pins::running(&app, &target)
    });
    if let Ok(Some(running)) = running.await {
        return win::activate(taskbar::front_most(&running));
    }
    if let Err(message) = launch_on(app, target, screen).await {
        report(app, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    fn toast(id: u32, when: i64, app: &str) -> Toast {
        Toast { id, when, app: app.into(), texts: vec![format!("tytuł {id}"), "treść".into()] }
    }

    fn board(toasts: &[Toast]) -> Board {
        let mut board = Board { apps: Apps::from([("a".into(), App { name: "Ada".into(), target: Some("shell:a".into()) })]), ..Board::default() };
        board.take(Access::Allowed, Some(toasts.to_vec()));
        board
    }

    fn shape(view: &View) -> Vec<(&str, Vec<u32>)> {
        view.groups.iter().map(|group| (group.id.as_str(), group.notes.iter().map(|note| note.id).collect())).collect()
    }

    #[test]
    fn groups_go_from_the_newest_and_so_do_their_notes() {
        let view = board(&[toast(1, 10, "a"), toast(2, 30, "b"), toast(3, 20, "a"), toast(4, 40, "a"), toast(5, 40, "a")]).view();
        assert_eq!(shape(&view), [("a", vec![5, 4, 3, 1]), ("b", vec![2])]);
        assert_eq!((view.groups[0].name.as_str(), view.groups[0].target.as_deref()), ("Ada", Some("shell:a")));
        assert_eq!((view.groups[1].name.as_str(), &view.groups[1].target), ("", &None), "o programie nic nie wiadomo");
        assert_eq!(view.total, 5);
    }

    #[test]
    fn a_page_gets_only_so_many_but_knows_about_all() {
        let many: Vec<_> = (0..MOST as u32 + 30).map(|i| toast(i, i64::from(i), "a")).collect();
        let view = board(&many).view();
        assert_eq!((view.groups[0].notes.len(), view.total), (MOST, MOST + 30));
        assert_eq!(view.groups[0].notes[0].id, MOST as u32 + 29);
    }

    #[test]
    fn words_are_short_and_plain() {
        let texts = |all: &[&str]| words_of(&all.iter().map(|text| text.to_string()).collect::<Vec<_>>());
        assert_eq!(texts(&["  Nowa\nwiadomość ", "", "Cześć\r\ntam", " Ola "]), ("Nowa wiadomość".into(), "Cześć\ntam\nOla".into()));
        assert_eq!(texts(&[]), (String::new(), String::new()));
        assert_eq!(texts(&["\u{202e}abc\u{7}"]).0, "abc");
        let (title, text) = texts(&[&"ż".repeat(500), &"a".repeat(5000)]);
        assert_eq!((title.chars().count(), text.chars().count()), (TITLE, TEXT));
        assert!(title.ends_with('…') && text.ends_with('…'));
    }

    #[test]
    fn new_means_since_the_last_look() {
        let mut board = board(&[toast(1, 10, "a"), toast(2, 30, "a")]);
        board.seen = 20;
        assert_eq!(board.fresh(), 1);
        assert!(!board.look_at_all(50) && board.fresh() == 1, "okienko dopiero się wczytuje, więc nikt tego nie widział");
        board.opened();
        assert!(board.look_at_all(100) && board.seen == 100 && board.fresh() == 0);
        let marks = |board: &Board| board.view().groups[0].notes.iter().map(|note| note.fresh).collect::<Vec<_>>();
        assert_eq!(marks(&board), [true, false], "otwarte okienko dalej pokazuje, co przyszło");
        assert!(!board.look_at_all(200) && board.seen == 100, "nic nowego, więc nie ma czego zapisywać");
        board.opened();
        assert_eq!(marks(&board), [true, false], "„Spróbuj ponownie” to nie nowe otwarcie");
        board.open = false;
        board.opened();
        assert_eq!(marks(&board), [false, false]);
    }

    /// Po cofnięciu zegara powiadomienie jest z przyszłości, a dzwonek i tak ma ucichnąć.
    #[test]
    fn a_note_from_the_future_is_not_new_forever() {
        let mut board = board(&[toast(1, 5000, "a")]);
        board.opened();
        assert!(board.look_at_all(100));
        assert_eq!((board.fresh(), board.seen), (0, 5000));
    }

    #[test]
    fn clearing_takes_only_what_was_seen_and_older() {
        let all: Vec<_> = (1..=MOST as u32 + 5).map(|i| toast(i, i64::from(i), "a")).collect();
        let mut board = board(&all);
        let seen: Vec<u32> = board.view().groups[0].notes.iter().map(|note| note.id).collect();
        let late = MOST as u32 + 6;
        board.take(Access::Allowed, Some(all.into_iter().chain([toast(late, i64::from(late), "a")]).collect())); // przyszło, zanim doszło kliknięcie
        board.remove(&board.up_to(&seen));
        assert_eq!(shape(&board.view()), [("a", vec![late])]);
        assert!(board.up_to(&[]).is_empty() && board.up_to(&[1]).is_empty());
    }

    #[test]
    fn removed_ones_do_not_flash_back() {
        let all = [toast(1, 10, "a"), toast(2, 30, "b")];
        let mut board = board(&all);
        board.remove(&[2]);
        assert_eq!((shape(&board.view()), board.view().total, board.fresh()), (vec![("a", vec![1])], 1, 1));
        board.take(Access::Allowed, Some(all.to_vec())); // odpowiedź sprzed usunięcia
        assert_eq!(shape(&board.view()), [("a", vec![1])]);
        board.gone.insert(2, Instant::now() - CHECK * 2);
        board.take(Access::Allowed, Some(all.to_vec())); // Windows go jednak nie usunął, więc nie udajemy
        assert_eq!(board.view().total, 2);
    }

    #[test]
    fn silence_keeps_the_list_and_a_refusal_drops_it() {
        let mut board = board(&[toast(1, 10, "a")]);
        board.take(Access::Allowed, None);
        assert_eq!((board.view().trouble, board.view().total), (true, 1));
        board.take(Access::Denied, None);
        assert_eq!((board.view().trouble, board.view().total, board.view().access), (false, 0, Access::Denied));
    }

    #[test]
    fn a_series_is_one_question() {
        let mut board = Board::default();
        assert!(board.soon() <= Instant::now() + GATHER);
        board.take(Access::Allowed, Some(Vec::new()));
        let wait = board.soon() - Instant::now();
        assert!(wait > PAUSE / 2 && wait <= PAUSE, "{wait:?}");
    }

    #[test]
    fn a_broken_entry_takes_nothing_with_it() {
        #[derive(Deserialize)]
        struct File(#[serde(deserialize_with = "options_from_file")] Options);
        let read = |text: &str| serde_json::from_str::<File>(text).unwrap().0;
        assert_eq!(read(r#"{ "number": true, "seen": 7 }"#), Options { number: true, seen: 7 });
        assert_eq!(read(r#"{ "number": "tak", "seen": 7 }"#), Options { number: false, seen: 7 });
        assert_eq!(read("5"), Options::default());
        assert_eq!(serde_json::to_value(Options { number: true, seen: 7 }).unwrap(), serde_json::json!({ "number": true, "seen": 7 }), "w pliku nie ma nic więcej");
    }

    #[test]
    fn the_popup_reads_the_list() {
        for (access, read) in [(Access::Unknown, face::notices::Access::Unknown), (Access::Allowed, face::notices::Access::Allowed), (Access::Denied, face::notices::Access::Denied), (Access::Unasked, face::notices::Access::Unasked)] {
            let note = Note { id: 7, when: 1_700_000_000_000, title: "tytuł".into(), text: "treść".into(), fresh: true };
            let group = Group { id: "a".into(), name: "Ada".into(), target: None, notes: vec![note] };
            let news = crate::bars::to::<face::notices::News>(&View { access, trouble: true, total: 9, groups: vec![group] }).unwrap();
            let one = &news.groups[0].notes[0];
            assert!(news.access == read && news.trouble && news.total == 9 && news.groups[0].name == "Ada" && news.groups[0].target.is_none());
            assert!(one.id == 7 && one.when == 1_700_000_000_000 && one.fresh && one.title == "tytuł" && one.text == "treść");
        }
    }
}
