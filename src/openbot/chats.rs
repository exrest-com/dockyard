//! Rozmowy agentów prowadzone w samym OpenBocie. Widać je tylko wtedy, gdy człowiek zaznaczył w połączeniu uprawnienie
//! „Chats”. Są wyłącznie w pamięci: nie trafiają na dysk ani do dziennika, a asystent i inne programy nie mają do nich drogi.
//!
//! OpenBot nie daje całej rozmowy, tylko wiadomości z szukanym słowem. Pytamy więc o kilka częstych liter i składamy
//! z tego jedną listę. Wiadomości bez żadnej z nich, na przykład samego „?”, nie zobaczymy.

use super::{is_open, notice, seconds, talks, OpenBot, REPLY};
use crate::Reply;
use ::openbot::{
    server::{self, By, Line, Link, No, Page},
    Agent, Status, Trouble,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

const LETTERS: [&str; 5] = ["a", "e", "i", "o", "r"];
const PAGE: u32 = 20;
/// Dalej w przeszłość sięga się już w OpenBocie.
const MOST: usize = 1000;
/// O tylu agentów pytamy, żeby na liście było widać ostatnie słowa.
const SHOWN: usize = 20;
/// Co tyle odświeżamy otwartą rozmowę z agentem, który pracuje, i próbujemy jeszcze raz po kłopocie.
const LIVE: Duration = Duration::from_secs(25);
/// To samo, gdy agent jest wolny: ktoś mógł do niego napisać w OpenBocie, a on odpowiedzieć między dwoma pytaniami o listę.
const CALM: Duration = Duration::from_secs(60);
/// Rozmowa otwarta po takiej przerwie jest pobierana od nowa.
const FRESH: Duration = Duration::from_secs(20);
/// Starsza wiadomość nie jest odpowiedzią na to, co agent właśnie skończył.
const NEW: u64 = 15 * 60;
/// Tyle sekund po wysłaniu wiadomości pytamy o odpowiedź często.
const SOON: u64 = 2 * 60;
/// Tyle razy z rzędu sięgamy dalej w przeszłość, gdy przyszły same znane wiadomości.
const REACHES: usize = 5;

#[derive(Default)]
pub struct Chats {
    /// Czy klucz pozwala na rozmowy. `None`: jeszcze nie wiadomo.
    allowed: Mutex<Option<bool>>,
    /// O uprawnienie pyta naraz jeden wątek.
    asking: Mutex<()>,
    all: Mutex<BTreeMap<String, Chat>>,
    /// Jedną rozmowę pobiera naraz jeden wątek.
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Kto właśnie skończył pracę, a my jeszcze nie sprawdziliśmy, co powiedział.
    ended: Mutex<BTreeSet<String>>,
    /// Praca po nowej liście agentów. Druga nie czeka na pierwszą, tylko ją sobie odpuszcza.
    working: Mutex<()>,
}

#[derive(Default)]
struct Chat {
    /// Od najstarszej.
    lines: Vec<Line>,
    parts: [Part; LETTERS.len()],
    asked: Option<Instant>,
    /// Od ostatniego pytania agent zaczął albo skończył pracę.
    stale: bool,
    /// Co robił, kiedy ostatnio było to wiadomo. Przerwa w sieci to jeszcze nie zmiana.
    status: Option<Status>,
    /// Kiedy ostatnio sprawdzaliśmy, czy odpowiedział.
    heard: Option<Instant>,
    trouble: Option<String>,
}

/// Dokąd sięgają wiadomości z jedną literą. `next` to miejsce, od którego są starsze.
#[derive(Clone, Default)]
struct Part {
    next: Option<String>,
    oldest: Option<String>,
}

/// To, co widzi widok rozmowy.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    lines: Vec<Line>,
    more: bool,
    /// Jeszcze nie było odpowiedzi na pierwsze pytanie.
    loading: bool,
    trouble: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Last {
    by: By,
    text: String,
    at: u64,
}

/// Dla listy agentów i Centrum: czy rozmowy są dostępne i kto co ostatnio powiedział.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Overview {
    allowed: Option<bool>,
    lasts: BTreeMap<String, Last>,
}

impl Part {
    fn of(page: &Page) -> Self {
        Self { next: page.next.clone(), oldest: page.lines.iter().map(|line| &line.stamp).min().cloned() }
    }
}

/// Od tej chwili mamy wiadomości ze wszystkimi literami. Wcześniej dla którejś mogłyby być dziury. `None`: mamy wszystko.
fn floor(parts: &[Part]) -> Option<String> {
    parts.iter().filter(|part| part.next.is_some()).filter_map(|part| part.oldest.clone()).max()
}

impl Chat {
    /// Najnowsze wiadomości. To, co starsze, zostaje, o ile między jednym a drugim nic nie brakuje.
    fn renew(&mut self, pages: Vec<Page>) {
        let mut parts: [Part; LETTERS.len()] = Default::default();
        parts.iter_mut().zip(&pages).for_each(|(part, page)| *part = Part::of(page));
        let floor = floor(&parts);
        let joins = floor.as_ref().is_some_and(|floor| self.lines.last().is_some_and(|last| last.stamp >= *floor));
        if joins {
            self.lines.retain(|line| Some(&line.stamp) < floor.as_ref()); // nowsze przyszły właśnie jeszcze raz, bez usuniętych
        } else {
            self.lines.clear();
            self.parts = parts;
        }
        self.add(pages);
    }

    fn add(&mut self, pages: Vec<Page>) {
        let fresh: BTreeMap<String, Line> = pages.into_iter().flat_map(|page| page.lines).map(|line| (line.id.clone(), line)).collect();
        self.lines.retain(|line| !fresh.contains_key(&line.id));
        self.lines.extend(fresh.into_values());
        self.lines.sort_by(|a, b| (&a.stamp, &a.id).cmp(&(&b.stamp, &b.id)));
    }

    /// Starsze wiadomości, dla każdej litery osobno.
    fn extend(&mut self, pages: Vec<(usize, Page)>) {
        for (i, page) in &pages {
            let part = &mut self.parts[*i];
            let reached = Part::of(page);
            (part.next, part.oldest) = (reached.next, reached.oldest.into_iter().chain(part.oldest.take()).min());
        }
        self.add(pages.into_iter().map(|(_, page)| page).collect());
    }

    fn seen(&self) -> &[Line] {
        let floor = floor(&self.parts);
        &self.lines[self.lines.partition_point(|line| Some(&line.stamp) < floor.as_ref())..]
    }

    fn view(&self) -> View {
        let more = self.parts.iter().any(|part| part.next.is_some()) && self.lines.len() < MOST;
        View { lines: self.seen().to_vec(), more, loading: self.asked.is_none(), trouble: self.trouble.clone() }
    }

    /// Czy pora zapytać, skoro ktoś patrzy.
    fn is_due(&self, gap: Option<Duration>) -> bool {
        self.stale || self.asked.is_none_or(|at| gap.is_some_and(|gap| at.elapsed() > gap))
    }

    /// Ostatnia wiadomość od kogoś, a nie od samego OpenBota.
    fn last(&self) -> Option<&Line> {
        self.seen().iter().rev().find(|line| line.by != By::System)
    }

    fn learn(&mut self, before: Option<Status>, now: Option<Status>) {
        if let Some(now) = now {
            self.stale |= self.status.or(before).is_some_and(|was| was != now);
            self.status = Some(now);
        }
    }
}

/// Co ile sprawdzać, czy wolny agent już odpowiedział. Każde pytanie zostaje w OpenBocie na liście „Recent activity”.
fn gap(age: u64) -> Duration {
    Duration::from_secs(match age {
        3600.. => 60 * 60,
        600.. => 10 * 60,
        SOON.. => 2 * 60,
        _ => 0, // przy każdej liście agentów
    })
}

fn chats(app: &AppHandle) -> &Chats {
    &app.state::<OpenBot>().inner().chats
}

pub fn known(app: &AppHandle) -> Option<bool> {
    *chats(app).allowed.lock().unwrap()
}

/// Czy połączenie ma uprawnienie „Chats”. Pyta raz, bo w OpenBocie nie da się go potem zmienić.
pub fn allowed(app: &AppHandle, link: &Link) -> Result<bool, Trouble> {
    let _one = chats(app).asking.lock().unwrap_or_else(|broken| broken.into_inner());
    if let Some(known) = known(app) {
        return Ok(known);
    }
    let found = server::has_chats(link, REPLY)?;
    let ours = {
        let mut known = chats(app).allowed.lock().unwrap();
        // Dopiero pod blokadą, bo `forget` po zmianie połączenia czeka na nią i skasuje odpowiedź starego.
        let ours = talks::link(app).as_ref() == Some(link);
        if ours {
            *known = Some(found);
        }
        ours
    };
    if ours {
        tell(app);
        let _ = app.emit("openbot-talk", "");
    }
    Ok(found)
}

/// Inny serwer to inne rozmowy.
pub fn forget(app: &AppHandle) {
    let state = chats(app);
    *state.allowed.lock().unwrap() = None;
    state.all.lock().unwrap().clear();
    state.ended.lock().unwrap().clear();
    tell(app);
}

fn overview(app: &AppHandle) -> Overview {
    let last = |chat: &Chat| chat.last().map(|line| Last { by: line.by, text: notice::short(&line.text), at: line.at });
    let lasts = chats(app).all.lock().unwrap().iter().filter_map(|(id, chat)| Some((id.clone(), last(chat)?))).collect();
    Overview { allowed: known(app), lasts }
}

fn tell(app: &AppHandle) {
    let _ = app.emit("openbot-chats", overview(app));
}

pub fn view(app: &AppHandle, agent: &str) -> View {
    chats(app).all.lock().unwrap().get(agent).map_or_else(|| Chat::default().view(), Chat::view)
}

fn last(app: &AppHandle, agent: &str) -> Option<Line> {
    chats(app).all.lock().unwrap().get(agent)?.last().cloned()
}

/// Czas najnowszej znanej wiadomości, taki, jaki podał serwer.
pub fn newest(app: &AppHandle, agent: &str) -> Option<String> {
    chats(app).all.lock().unwrap().get(agent)?.lines.last().map(|line| line.stamp.clone())
}

/// Ktoś przed chwilą coś napisał i czeka na odpowiedź.
pub fn is_soon(app: &AppHandle) -> bool {
    talks::waiting(app).iter().any(|(_, age)| *age < SOON)
}

/// Pyta o wszystkie litery naraz, żeby człowiek nie czekał na nie po kolei.
fn ask(link: &Link, agent: &str, from: &[(usize, Option<String>)]) -> Result<Vec<(usize, Page)>, No> {
    thread::scope(|scope| {
        let asked: Vec<_> = from.iter().map(|(i, from)| (*i, scope.spawn(move || server::chat(link, agent, LETTERS[*i], from.as_deref(), PAGE, REPLY)))).collect();
        asked.into_iter().map(|(i, one)| Ok((i, one.join().unwrap_or(Err(No::Trouble(Trouble::Unclear)))?))).collect()
    })
}

fn turn(app: &AppHandle, agent: &str) -> Arc<Mutex<()>> {
    chats(app).turns.lock().unwrap().entry(agent.to_owned()).or_default().clone()
}

/// Pobiera najnowsze wiadomości, o ile `due` nadal tego chce, gdy przyjdzie nasza kolej.
fn refresh(app: &AppHandle, link: &Link, agent: &str, due: impl Fn(&Chat) -> bool) {
    let turn = turn(app, agent);
    let _turn = turn.lock().unwrap_or_else(|broken| broken.into_inner());
    {
        let mut all = chats(app).all.lock().unwrap();
        let chat = all.entry(agent.to_owned()).or_default();
        if !due(chat) {
            return;
        }
        chat.stale = false;
    }
    let from: Vec<_> = (0..LETTERS.len()).map(|i| (i, None)).collect();
    let pages = ask(link, agent, &from);
    let lines = {
        let mut all = chats(app).all.lock().unwrap();
        if talks::link(app).as_ref() != Some(link) {
            return;
        }
        let chat = all.entry(agent.to_owned()).or_default();
        chat.asked = Some(Instant::now());
        chat.trouble = pages.as_ref().err().map(talks::why);
        if let Ok(pages) = pages {
            chat.renew(pages.into_iter().map(|(_, page)| page).collect());
            Some(chat.lines.clone())
        } else {
            None
        }
    };
    if let Some(lines) = lines {
        talks::settle(app, agent, &lines);
    }
    let _ = app.emit("openbot-talk", agent);
    tell(app);
}

/// Zaraz po wysłaniu wiadomości.
pub fn renew(app: &AppHandle, link: &Link, agent: &str) {
    refresh(app, link, agent, |_| true);
}

/// Człowiek otworzył rozmowę. Czego brakuje, przyjdzie zdarzeniem.
pub fn look(app: &AppHandle, agent: &str) {
    let Some(link) = talks::link(app) else { return };
    let due = |chat: &Chat| chat.is_due(Some(FRESH));
    if known(app) == Some(false) || known(app) == Some(true) && !chats(app).all.lock().unwrap().get(agent).is_none_or(due) {
        return;
    }
    let (app, agent) = (app.clone(), agent.to_owned());
    thread::spawn(move || {
        if allowed(&app, &link) == Ok(true) {
            refresh(&app, &link, &agent, due);
        }
    });
}

/// Agent skończył pracę. `true`: sprawdzimy, co powiedział, i sami damy o tym znać.
pub fn ends(app: &AppHandle, agent: &str) -> bool {
    known(app) == Some(true) && {
        chats(app).ended.lock().unwrap().insert(agent.to_owned());
        true
    }
}

/// Po nowej liście agentów albo otwarciu okienka. Nie zatrzymuje wątku, który pyta o listę.
pub fn follow(app: &AppHandle, link: &Link, before: &[Agent], now: &[Agent]) {
    if known(app) == Some(false) {
        return;
    }
    {
        let mut all = chats(app).all.lock().unwrap();
        for agent in now {
            if let Some(chat) = all.get_mut(&agent.id) {
                chat.learn(before.iter().find(|old| old.id == agent.id).and_then(|old| old.status), agent.status);
            }
        }
    }
    let (app, link, now) = (app.clone(), link.clone(), now.to_vec());
    thread::spawn(move || {
        let Ok(_one) = chats(&app).working.try_lock() else { return };
        if allowed(&app, &link) == Ok(true) {
            work(&app, &link, &now);
        }
    });
}

fn work(app: &AppHandle, link: &Link, now: &[Agent]) {
    let ended = std::mem::take(&mut *chats(app).ended.lock().unwrap());
    let free = |id: &str| now.iter().any(|agent| agent.id == id && agent.status != Some(Status::Working));
    let is_time = |id: &str, age| chats(app).all.lock().unwrap().get(id).and_then(|chat| chat.heard).is_none_or(|at| at.elapsed() >= gap(age));
    let waiting = talks::waiting(app).into_iter().filter(|(id, age)| free(id) && is_time(id, *age)).map(|(id, _)| id);
    for agent in ended.iter().cloned().chain(waiting).collect::<BTreeSet<_>>() {
        hear(app, link, &agent, ended.contains(&agent));
    }
    if !is_open(app) {
        return;
    }
    let about = app.state::<OpenBot>().about.lock().unwrap().clone();
    if let Some(agent) = about {
        let busy = !free(&agent);
        refresh(app, link, &agent, |chat| chat.is_due(Some(if busy || chat.trouble.is_some() { LIVE } else { CALM })));
        if !busy {
            judge(app, &agent, false, None); // człowiek widzi odpowiedź, więc później nie ma już o czym mówić
        }
        return;
    }
    for agent in now.iter().take(SHOWN) {
        if !is_open(app) || talks::link(app).as_ref() != Some(link) {
            return;
        }
        refresh(app, link, &agent.id, |chat| chat.is_due(chat.trouble.is_some().then_some(LIVE)));
    }
}

fn hear(app: &AppHandle, link: &Link, agent: &str, ended: bool) {
    let before = last(app, agent).map(|line| line.id);
    renew(app, link, agent);
    if let Some(chat) = chats(app).all.lock().unwrap().get_mut(agent) {
        chat.heard = Some(Instant::now());
    }
    judge(app, agent, ended, before.as_deref());
}

/// Co agent powiedział. Gdy skończył pracę (`ended`), a świeżych słów nie widać, zostaje sama wiadomość, że skończył.
fn judge(app: &AppHandle, agent: &str, ended: bool, before: Option<&str>) {
    let answer = last(app, agent).filter(|line| line.by == By::Agent);
    if talks::answered(app, agent, answer.as_ref(), ended) == Some(true) {
        return notice::said(app, agent, answer.map(|line| line.text));
    }
    if ended {
        match answer.filter(|line| Some(line.id.as_str()) != before && line.at + NEW > seconds()) {
            Some(line) => notice::said(app, agent, Some(line.text)),
            None => notice::finished(app, agent),
        }
    }
}

/// Czy widać rozmowy z OpenBota i kto co ostatnio powiedział.
pub async fn openbot_chats(app: AppHandle) -> Overview {
    if let Some(link) = talks::link(&app).filter(|_| known(&app).is_none()) {
        let app = app.clone();
        thread::spawn(move || allowed(&app, &link)); // odpowiedź przyjdzie zdarzeniem
    }
    spawn_blocking(move || overview(&app)).await.unwrap_or_default()
}

/// Wcześniejsze wiadomości z otwartej rozmowy.
pub async fn openbot_older(app: AppHandle, agent: String) -> Reply<()> {
    let work = move || {
        let Some(link) = talks::link(&app) else { return Ok(()) };
        let turn = turn(&app, &agent);
        let _turn = turn.lock().unwrap_or_else(|broken| broken.into_inner());
        // Miejsce liczy się od najnowszej wiadomości, więc gdy przybyło nowych, najpierw przychodzą te, które już mamy.
        for _ in 0..REACHES {
            let (from, reached) = {
                let all = chats(&app).all.lock().unwrap();
                let Some(chat) = all.get(&agent) else { return Ok(()) };
                let from: Vec<_> = chat.parts.iter().enumerate().filter(|(_, part)| part.next.is_some()).map(|(i, part)| (i, part.next.clone())).collect();
                (from, floor(&chat.parts))
            };
            let pages = ask(&link, &agent, &from).map_err(|_| words::pick("Nie udało się pobrać wcześniejszych wiadomości. Spróbuj za chwilę.", "The earlier messages could not be fetched. Try again in a moment."))?;
            let mut all = chats(&app).all.lock().unwrap();
            let Some(chat) = all.get_mut(&agent).filter(|_| talks::link(&app).as_ref() == Some(&link)) else { return Ok(()) };
            chat.extend(pages);
            if floor(&chat.parts) != reached || reached.is_none() {
                break;
            }
        }
        let _ = app.emit("openbot-talk", &agent);
        Ok(())
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(number: u32, by: By) -> Line {
        Line { id: format!("m{number:03}"), by, text: format!("tekst {number}"), at: number.into(), stamp: format!("{number:03}") }
    }

    /// Strona dla jednej litery: podane wiadomości, od najnowszej, i czy są starsze.
    fn page(numbers: impl DoubleEndedIterator<Item = u32>, more: bool) -> Page {
        Page { lines: numbers.rev().map(|number| line(number, By::Agent)).collect(), next: more.then(|| "dalej".into()) }
    }

    fn numbers(chat: &Chat) -> Vec<u64> {
        chat.seen().iter().map(|line| line.at).collect()
    }

    fn pages(one: Page, other: Page) -> Vec<Page> {
        let mut pages = vec![one, other];
        pages.resize(LETTERS.len(), Page::default());
        pages
    }

    #[test]
    fn the_popup_reads_every_word_about_conversations() {
        let lines = [By::Person, By::Agent, By::Other, By::System].map(|by| line(7, by)).to_vec();
        let view = View { lines, more: true, loading: false, trouble: Some("away".into()) };
        let read = crate::bars::to::<face::openbot::talk::Chat>(&view).unwrap();
        assert!(read.lines.len() == 4 && read.lines[0].at == 7 && read.lines[1].by == face::openbot::talk::By::Agent && read.more && read.trouble.as_deref() == Some("away"));
        let last = Last { by: By::Other, text: "Gotowe".into(), at: 9 };
        let read = crate::bars::to::<face::openbot::card::Chats>(&Overview { allowed: Some(true), lasts: [("a".into(), last)].into() }).unwrap();
        assert!(read.allowed == Some(true) && read.lasts["a"].text == "Gotowe" && read.lasts["a"].at == 9);
    }

    #[test]
    fn letters_make_one_conversation_without_holes() {
        let mut chat = Chat::default();
        assert!(chat.view().loading && chat.is_due(None));
        // Litera „a” sięga do 10, a „e” tylko do 14: między 10 a 14 mogłoby czegoś brakować.
        chat.renew(pages(page([10, 12, 15, 17].into_iter(), true), page([14, 16, 17].into_iter(), true)));
        assert_eq!(numbers(&chat), [14, 15, 16, 17]);
        assert!(chat.view().more);
        chat.extend(vec![(0, page([3, 7].into_iter(), false)), (1, page([5, 11].into_iter(), true))]);
        assert_eq!(numbers(&chat), [5, 7, 10, 11, 12, 14, 15, 16, 17]);
        chat.extend(vec![(1, page([1].into_iter(), false))]);
        assert_eq!((numbers(&chat).len(), chat.view().more), (11, false));
    }

    #[test]
    fn news_joins_what_is_known_and_removed_messages_leave() {
        let mut chat = Chat::default();
        chat.renew(pages(page([1, 2, 3, 4].into_iter(), false), Page::default()));
        chat.renew(pages(page([3, 5].into_iter(), true), Page::default()));
        assert_eq!(numbers(&chat), [1, 2, 3, 5], "czwartą ktoś usunął w OpenBocie");
        // Między 5 a 20 przybyło więcej, niż mieści jedno pytanie, więc starsze trzeba pobrać od nowa.
        chat.renew(pages(page([20, 21].into_iter(), true), Page::default()));
        assert_eq!((numbers(&chat), chat.view().more), (vec![20, 21], true));
        chat.renew(pages(page([7].into_iter(), false), Page::default()));
        assert_eq!((numbers(&chat), chat.view().more), (vec![7], false), "ktoś zaczął rozmowę od nowa");
    }

    #[test]
    fn a_changed_message_replaces_the_old_one() {
        let mut chat = Chat::default();
        chat.renew(pages(page([1, 2].into_iter(), true), Page::default()));
        let mut longer = page([1, 2].into_iter(), true);
        longer.lines[0].text = "tekst dopisany".into();
        chat.renew(pages(longer, Page::default()));
        assert_eq!(chat.seen().iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["tekst 1", "tekst dopisany"]);
    }

    #[test]
    fn asks_again_only_when_there_is_a_reason() {
        let mut chat = Chat { asked: Some(Instant::now()), ..Chat::default() };
        assert!(!chat.is_due(None) && !chat.is_due(Some(FRESH)) && chat.is_due(Some(Duration::ZERO)));
        // Nieudane pytanie o listę niczego nie zmienia, a koniec pracy widać także przez nie.
        chat.learn(None, Some(Status::Working));
        chat.learn(Some(Status::Working), None);
        chat.learn(None, Some(Status::Working));
        assert!(!chat.is_due(None));
        chat.learn(None, Some(Status::Ready));
        assert!(chat.is_due(None));
        let mut chat = Chat { asked: Some(Instant::now()), ..Chat::default() };
        chat.learn(Some(Status::Working), Some(Status::Ready));
        assert!(chat.is_due(None));
    }

    /// Lista „Recent activity” w OpenBocie mieści 200 wpisów, a jedno sprawdzenie to pięć pytań.
    #[test]
    fn waiting_for_an_answer_does_not_flood_the_server() {
        let checks = |from: u64, to: u64| (from..to).step_by(15).fold((0, None), |(count, last): (u64, Option<u64>), age| if last.is_none_or(|last| age - last >= gap(age).as_secs()) { (count + 1, Some(age)) } else { (count, last) }).0;
        assert!(checks(0, 3600) * LETTERS.len() as u64 <= 100, "{}", checks(0, 3600));
        assert_eq!(checks(3601, 24 * 3600), 23);
    }

    /// Te słowa czyta `face::openbot`.
    #[test]
    fn the_page_gets_plain_names() {
        let mut chat = Chat::default();
        chat.renew(pages(Page { lines: vec![line(1, By::Person)], next: None }, Page::default()));
        let view = serde_json::to_value(chat.view()).unwrap();
        assert_eq!(view["lines"][0], serde_json::json!({ "id": "m001", "by": "person", "text": "tekst 1", "at": 1 }));
        assert_eq!([By::Agent, By::Other, By::System].map(|by| serde_json::to_value(by).unwrap()), ["agent", "other", "system"]);
    }
}
