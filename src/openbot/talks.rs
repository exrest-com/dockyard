//! Rozmowy z agentami OpenBota na serwerze: polecenia, które człowiek wpisał w okienku, i odpowiedzi na nie.
//! OpenBot pokazuje temu połączeniu tylko zadania zaczęte przez nie, więc treść trzymamy u siebie, w jednym pliku
//! obok ustawień. Rozłączenie serwera ten plik kasuje.

use super::{notice, seconds, OpenBot, REPLY};
use crate::{
    config::{read_patiently, Store},
    Reply,
};
use ::openbot::{
    server::{self, Link, No, Stage, To},
    Trouble,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};

/// Tyle wymian pamiętamy na agenta i tyle znaków jednej odpowiedzi. Całość jest zawsze w OpenBocie.
const KEPT: usize = 40;
const LONGEST: usize = 20_000;
/// Dłuższego polecenia nie da się tu wpisać. To samo wie ui/openbot-talk.js.
const ORDER: usize = 8_000;
/// Tak długo serwer sam czeka z nami na odpowiedź. Potem pytamy rzadko, bo każde pytanie zostaje na liście „Recent activity”.
const EAGER: u64 = 10 * 60;
const SELDOM: Duration = Duration::from_secs(60);
const RARELY: Duration = Duration::from_secs(5 * 60);
const HOURLY: Duration = Duration::from_secs(60 * 60);
/// Po tylu kłopotach z rzędu pytamy rzadziej.
const QUICK: u32 = 3;
/// Tyle czekamy, aż OpenBot przyjmie polecenie. Sam daje sobie na to do 45 sekund.
const TAKING: Duration = Duration::from_secs(50);
/// Serwer, który odpowiada od razu zamiast czekać, nie może być pytany bez przerwy.
const BREATH: Duration = Duration::from_secs(5);
const DAY: u64 = 24 * 60 * 60;
/// Dłużej nikt już nie czeka. Raz zapytamy jeszcze po każdym uruchomieniu programu.
const WEEK: u64 = 7 * DAY;
/// Tyle po odpowiedzi agent uchodzi jeszcze za zajętego naszym poleceniem.
const JUST: u64 = 150;

#[derive(Default)]
pub struct Talks {
    /// `None`: pliku nie udało się jeszcze odczytać, więc nie wolno go nadpisać.
    all: Mutex<Option<BTreeMap<String, Talk>>>,
    /// Polecenia, na których odpowiedź ktoś już czeka.
    followed: Mutex<HashSet<String>>,
    /// Do jednego agenta idzie naraz jedno polecenie, żeby drugie trafiło do tego samego zadania i po pierwszym.
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Kto mówi stronom o zmianie. Bez tego starsza lista mogłaby dotrzeć po nowszej.
    telling: Mutex<()>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    /// Zadanie w OpenBocie, do którego idzie dalszy ciąg.
    task: Option<String>,
    said: Vec<Said>,
    /// Jest odpowiedź, której nikt nie widział.
    unread: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Said {
    request: String,
    text: String,
    at: u64,
    /// Dokąd poszło za pierwszym razem. Powtórka musi iść tam samo, bo inaczej OpenBot nie pozna, że to powtórka.
    #[serde(default)]
    target: Option<Target>,
    /// Od kiedy czekamy na odpowiedź.
    #[serde(default)]
    since: u64,
    #[serde(default)]
    receipt: Option<String>,
    state: State,
    #[serde(default)]
    answer: Option<String>,
    #[serde(default)]
    ended: Option<u64>,
    /// Powód kłopotu, jednym słowem. Na zdanie zamienia go strona.
    #[serde(default)]
    why: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Target {
    NewTask,
    Task(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum State {
    Sending,
    /// Nie dotarło albo nie wiadomo, czy dotarło. Można wysłać jeszcze raz.
    Unsent,
    Going,
    NeedsPerson,
    Done,
    Failed,
}

impl Talk {
    fn find(&mut self, request: &str) -> Option<&mut Said> {
        self.said.iter_mut().find(|said| said.request == request)
    }

    fn add(&mut self, request: String, text: String, at: u64) {
        self.said.push(Said { request, text, at, target: None, since: at, receipt: None, state: State::Sending, answer: None, ended: None, why: None });
        let extra = self.said.len().saturating_sub(KEPT);
        self.said.drain(..extra);
    }

    /// Najstarsze polecenie, które czeka na wysłanie, i dokąd ma iść.
    fn next(&mut self) -> Option<(String, String, Target)> {
        let usual = self.task.clone().map_or(Target::NewTask, Target::Task);
        let said = self.said.iter_mut().find(|said| said.state == State::Sending)?;
        Some((said.request.clone(), said.text.clone(), said.target.get_or_insert(usual).clone()))
    }

    /// Serwer przyjął polecenie.
    fn sent(&mut self, request: &str, target: Target, receipt: String, now: u64) {
        let Some(said) = self.find(request) else { return };
        (said.state, said.since, said.receipt, said.target) = (State::Going, now, Some(receipt.clone()), Some(target.clone()));
        if target == Target::NewTask {
            self.task.get_or_insert(receipt);
        }
    }

    /// Co wynika z pytania o odpowiedź. `true`: jest o czym powiedzieć człowiekowi.
    fn hear(&mut self, request: &str, stage: Stage, now: u64) -> bool {
        let Some(said) = self.find(request) else { return false };
        let before = said.state;
        said.why = None;
        said.state = match stage {
            Stage::Going => State::Going,
            Stage::NeedsPerson => State::NeedsPerson,
            Stage::Failed => State::Failed,
            Stage::Done(answer) => {
                said.answer = answer.map(|text| if text.chars().count() > LONGEST { text.chars().take(LONGEST).chain(['…']).collect() } else { text });
                State::Done
            }
        };
        let news = said.state != before && said.state != State::Going;
        if matches!(said.state, State::Done | State::Failed) {
            said.ended = Some(now);
        }
        self.unread |= news;
        news
    }

    /// Po ponownym uruchomieniu nikt już tego nie wysyła.
    fn wake(&mut self) {
        for said in &mut self.said {
            if said.state == State::Sending {
                (said.state, said.why) = (State::Unsent, Some("away".into()));
            }
        }
    }

    /// Następne polecenie będzie osobnym zadaniem. To, na co jeszcze czekamy, zostaje, żeby odpowiedź miała gdzie dojść.
    fn fresh(&mut self) {
        self.said.retain(|said| matches!(said.state, State::Sending | State::Going | State::NeedsPerson));
        (self.task, self.unread) = (None, false);
    }

    fn is_ours(&self, now: u64) -> bool {
        self.said.iter().any(|said| matches!(said.state, State::Sending | State::Going | State::NeedsPerson) || said.ended.is_some_and(|at| at + JUST > now))
    }
}

fn file(app: &AppHandle) -> PathBuf {
    app.state::<Store>().folder().join("openbot-talks.json")
}

fn parse(text: &[u8]) -> BTreeMap<String, Talk> {
    let all: BTreeMap<String, serde_json::Value> = serde_json::from_slice(text).unwrap_or_default();
    // Zepsuta rozmowa nie zabiera ze sobą pozostałych.
    let mut talks: BTreeMap<String, Talk> = all.into_iter().filter_map(|(id, talk)| Some((id, serde_json::from_value(talk).ok()?))).collect();
    talks.values_mut().for_each(Talk::wake);
    talks
}

fn all(app: &AppHandle) -> MutexGuard<'_, Option<BTreeMap<String, Talk>>> {
    let mut all = app.state::<OpenBot>().inner().talks.all.lock().unwrap();
    if all.is_none() {
        match read_patiently(&file(app)) {
            Ok(text) => *all = Some(text.map(|text| parse(&text)).unwrap_or_default()),
            Err(e) => eprintln!("rozmowy z OpenBotem: {e}"),
        }
    }
    all
}

/// Zmienia rozmowę z jednym agentem, zapisuje i mówi o tym stronom.
fn change<T>(app: &AppHandle, agent: &str, act: impl FnOnce(&mut Talk) -> T) -> T {
    let result = {
        let mut all = all(app);
        let Some(all) = all.as_mut() else { return act(&mut Talk::default()) };
        let talk = all.entry(agent.to_owned()).or_default();
        let before = talk.clone();
        let result = act(talk);
        if *talk == before {
            return result;
        }
        if *talk == Talk::default() {
            all.remove(agent);
        }
        let (to, text) = (file(app), serde_json::to_vec(all).unwrap_or_default());
        let draft = to.with_extension("tmp");
        if let Err(e) = fs::create_dir_all(app.state::<Store>().folder()).and_then(|()| fs::write(&draft, text)).and_then(|()| fs::rename(&draft, &to)) {
            eprintln!("rozmowy z OpenBotem: {e}");
        }
        result
    };
    let _ = app.emit("openbot-talk", agent);
    tell_unread(app);
    result
}

fn tell_unread(app: &AppHandle) {
    let state = app.state::<OpenBot>();
    let _one = state.talks.telling.lock().unwrap();
    let now = all(app).as_ref().map(unread).unwrap_or_default();
    let _ = app.emit("openbot-unread", now);
}

fn unread(all: &BTreeMap<String, Talk>) -> Vec<String> {
    all.iter().filter(|(_, talk)| talk.unread).map(|(id, _)| id.clone()).collect()
}

/// Inny serwer to inni agenci i inne zadania.
pub fn forget(app: &AppHandle) {
    *all(app) = Some(BTreeMap::new());
    let _ = fs::remove_file(file(app));
    let _ = app.emit("openbot-talk", "");
    tell_unread(app);
}

/// Czy agent pracuje albo przed chwilą pracował nad tym, co dostał stąd. O tym mówi już sama odpowiedź.
pub fn is_ours(app: &AppHandle, agent: &str) -> bool {
    all(app).as_ref().and_then(|all| all.get(agent)).is_some_and(|talk| talk.is_ours(seconds()))
}

/// Po starcie programu: wraca do czekania na odpowiedzi.
pub fn resume(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        // Plik może przez chwilę trzymać antywirus albo kopia zapasowa.
        while all(&app).is_none() {
            thread::sleep(SELDOM);
        }
        let going: Vec<_> = all(&app).iter().flatten().flat_map(|(id, talk)| talk.said.iter().filter(|said| matches!(said.state, State::Going | State::NeedsPerson)).map(|said| (id.clone(), said.request.clone()))).collect();
        for (agent, request) in going {
            follow(&app, agent, request);
        }
    });
}

fn link(app: &AppHandle) -> Option<Link> {
    app.state::<OpenBot>().link.lock().unwrap().clone()
}

/// Nikt nie powtórzy tego numeru, a powtórka tego samego polecenia ma mieć ten sam.
fn number() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("dockyard-{nanos:x}-{:x}-{:x}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn why(no: &No) -> String {
    match no {
        No::Trouble(Trouble::Refused) => "refused".into(),
        No::Trouble(Trouble::Away) => "away".into(),
        No::Trouble(_) => "unclear".into(),
        No::Code(code) => code.clone(),
    }
}

/// Wysyła najstarsze polecenie czekające u tego agenta i zaczyna czekać na odpowiedź. Każde zapisane polecenie woła to raz.
fn deliver(app: &AppHandle, link: &Link, agent: &str) {
    let turn = app.state::<OpenBot>().talks.turns.lock().unwrap().entry(agent.to_owned()).or_default().clone();
    let _turn = turn.lock().unwrap_or_else(|broken| broken.into_inner());
    if self::link(app).as_ref() != Some(link) {
        return;
    }
    let Some((request, text, mut target)) = change(app, agent, Talk::next) else { return };
    let send = |target: &Target| {
        let to = match target {
            Target::NewTask => To::Agent(agent),
            Target::Task(task) => To::Task(task),
        };
        server::send(link, to, &text, &request, TAKING)
    };
    let mut sent = send(&target);
    if target != Target::NewTask && sent == Err(No::Code("not_found".into())) {
        // Tamto zadanie ktoś usunął w OpenBocie, więc zaczynamy nowe.
        target = Target::NewTask;
        change(app, agent, |talk| {
            talk.task = None;
            if let Some(said) = talk.find(&request) {
                said.target = Some(Target::NewTask);
            }
        });
        sent = send(&target);
    }
    if self::link(app).as_ref() != Some(link) {
        return;
    }
    match sent {
        Ok(sent) => {
            change(app, agent, |talk| talk.sent(&request, target, sent.receipt, seconds()));
            follow(app, agent.to_owned(), request);
            super::wake(app, true); // twarz agenta ma od razu pokazać, że pracuje
        }
        Err(no) => change(app, agent, |talk| {
            if let Some(said) = talk.find(&request) {
                (said.state, said.why) = (State::Unsent, Some(why(&no)));
            }
        }),
    }
}

/// Ile poczekać z następnym pytaniem. `None`: już nie pytamy.
fn pause(age: u64, failures: u32) -> Option<Duration> {
    let usual = match age {
        WEEK.. => return None,
        DAY.. => HOURLY,
        3600.. => RARELY,
        _ => SELDOM,
    };
    Some(if failures > QUICK { usual.max(RARELY) } else { usual })
}

fn follow(app: &AppHandle, agent: String, request: String) {
    if !app.state::<OpenBot>().talks.followed.lock().unwrap().insert(request.clone()) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        watch(&app, &agent, &request);
        app.state::<OpenBot>().talks.followed.lock().unwrap().remove(&request);
    });
}

fn watch(app: &AppHandle, agent: &str, request: &str) {
    let Some(link) = link(app) else { return };
    let mut failures = 0_u32;
    loop {
        let said = all(app).as_mut().and_then(|all| all.get_mut(agent)?.find(request).cloned());
        let Some((said, receipt)) = said.and_then(|said| Some((said.clone(), said.receipt?))) else { return };
        let age = seconds().saturating_sub(said.since);
        let patient = said.state == State::Going && age < EAGER && failures == 0;
        let since = Instant::now();
        let heard = server::answer(&link, &receipt, patient, REPLY);
        if self::link(app).as_ref() != Some(&link) {
            return;
        }
        let stage = match heard {
            Err(No::Code(code)) if code == "not_found" => Some(Stage::Failed),
            // Bez klucza nie dowiemy się niczego, a okienko dalej mówiłoby, że agent pracuje.
            Err(no @ No::Trouble(Trouble::Refused)) => {
                change(app, agent, |talk| talk.find(request).map(|said| said.why = Some(why(&no))));
                None
            }
            // Sam brak odpowiedzi nic nie mówi o zadaniu, więc niczego nie uznajemy za nieudane.
            other => other.ok(),
        };
        failures = if stage.is_some() { 0 } else { failures.saturating_add(1) };
        if let Some(stage) = &stage {
            if change(app, agent, |talk| talk.hear(request, stage.clone(), seconds())) {
                notice::answered(app, agent, stage);
            }
        }
        match stage {
            Some(Stage::Done(_) | Stage::Failed) => return,
            Some(Stage::Going) if patient => thread::sleep(BREATH.saturating_sub(since.elapsed())),
            _ => match pause(age, failures) {
                Some(wait) => thread::sleep(wait),
                None => return,
            },
        }
    }
}

/// Rozmowa z agentem. `seen`: człowiek właśnie na nią patrzy.
#[tauri::command]
pub async fn openbot_talk(app: AppHandle, agent: String, seen: bool) -> Talk {
    let read = move || {
        if seen && all(&app).as_ref().and_then(|all| all.get(&agent)).is_some_and(|talk| talk.unread) {
            change(&app, &agent, |talk| talk.unread = false);
        }
        all(&app).as_ref().and_then(|all| all.get(&agent)).cloned().unwrap_or_default()
    };
    spawn_blocking(read).await.unwrap_or_default()
}

#[tauri::command]
pub async fn openbot_unread(app: AppHandle) -> Vec<String> {
    spawn_blocking(move || all(&app).as_ref().map(unread).unwrap_or_default()).await.unwrap_or_default()
}

/// Polecenie człowieka dla agenta. Asystent i inne aplikacje nie mają do tego drogi.
#[tauri::command]
pub async fn openbot_say(app: AppHandle, agent: String, text: String) -> Reply<()> {
    let text = text.trim().to_owned();
    if text.is_empty() || text.chars().count() > ORDER {
        return Err(words::pick("Tej wiadomości nie da się wysłać: jest pusta albo za długa.", "This message cannot be sent: it is empty or too long.").into());
    }
    let link = link(&app).ok_or_else(|| words::pick("Nie ma połączenia z serwerem OpenBota.", "There is no connection with an OpenBot server.").to_string())?;
    spawn_blocking(move || {
        if all(&app).is_none() {
            return Err(words::pick("Nie udało się odczytać rozmów z dysku. Spróbuj za chwilę.", "The conversations could not be read from the disk. Try again in a moment.").to_string());
        }
        change(&app, &agent, |talk| talk.add(number(), text, seconds()));
        deliver(&app, &link, &agent);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// To samo polecenie jeszcze raz. OpenBot pozna je po numerze i nie wykona dwa razy.
#[tauri::command]
pub async fn openbot_say_again(app: AppHandle, agent: String, request: String) -> Reply<()> {
    let link = link(&app).ok_or_else(|| words::pick("Nie ma połączenia z serwerem OpenBota.", "There is no connection with an OpenBot server.").to_string())?;
    spawn_blocking(move || {
        let ready = change(&app, &agent, |talk| {
            let said = talk.find(&request).filter(|said| said.state == State::Unsent)?;
            (said.state, said.why) = (State::Sending, None);
            Some(())
        });
        if ready.is_some() {
            deliver(&app, &link, &agent);
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Zaczyna od nowa: następne polecenie będzie osobnym zadaniem. W OpenBocie poprzednie zostaje.
#[tauri::command]
pub async fn openbot_talk_end(app: AppHandle, agent: String) {
    let _ = spawn_blocking(move || change(&app, &agent, Talk::fresh)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Talk {
        let mut talk = Talk::default();
        talk.add("q".into(), "Zrób to".into(), 100);
        talk
    }

    /// „Nowa rozmowa” w trakcie pracy agenta gubiła jego odpowiedź.
    #[test]
    fn starting_afresh_keeps_what_the_agent_still_works_on() {
        let mut talk = asked();
        talk.sent("q", Target::NewTask, "r1".into(), 100);
        assert!(talk.hear("q", Stage::Done(Some("gotowe".into())), 110));
        talk.add("w".into(), "I to".into(), 120);
        talk.sent("w", Target::Task("r1".into()), "r2".into(), 121);
        talk.fresh();
        assert_eq!((talk.said.len(), talk.said[0].request.as_str(), talk.unread), (1, "w", false));
        assert!(talk.hear("w", Stage::Done(Some("też".into())), 130) && talk.unread);
        talk.add("e".into(), "Coś innego".into(), 140);
        assert_eq!(talk.next().unwrap().2, Target::NewTask);
        talk.said.retain(|said| said.request == "w");
        talk.fresh();
        assert_eq!(talk, Talk::default()); // pusta znika z pliku
    }

    #[test]
    fn only_news_is_worth_telling() {
        let mut talk = asked();
        assert!(!talk.hear("q", Stage::Going, 101) && !talk.unread && talk.is_ours(101));
        assert!(talk.hear("q", Stage::NeedsPerson, 102) && talk.unread);
        assert!(!talk.hear("q", Stage::NeedsPerson, 103));
        assert!(!talk.hear("q", Stage::Going, 104), "człowiek odpowiedział w OpenBocie");
        assert!(talk.hear("q", Stage::Done(Some("Gotowe".into())), 105));
        assert_eq!((talk.said[0].state, talk.said[0].answer.as_deref(), talk.said[0].ended), (State::Done, Some("Gotowe"), Some(105)));
        assert!(talk.is_ours(106) && !talk.is_ours(105 + JUST));
        assert!(!talk.hear("inne", Stage::Failed, 106));
    }

    #[test]
    fn orders_go_one_by_one_to_the_same_task() {
        let mut talk = asked();
        talk.add("r".into(), "I tylko grudzień".into(), 101);
        assert_eq!(talk.next().unwrap(), ("q".into(), "Zrób to".into(), Target::NewTask));
        talk.sent("q", Target::NewTask, "zadanie".into(), 102);
        let (request, _, target) = talk.next().unwrap();
        assert_eq!((request.as_str(), &target), ("r", &Target::Task("zadanie".into())));
        talk.sent("r", target, "dalej".into(), 103);
        assert!(talk.next().is_none() && talk.task.as_deref() == Some("zadanie"));
    }

    #[test]
    fn a_repeated_order_goes_where_it_went_before() {
        let mut talk = asked();
        talk.next();
        talk.find("q").unwrap().state = State::Unsent; // nie wiadomo, czy dotarło
        talk.add("r".into(), "Inne".into(), 101);
        assert_eq!(talk.next().unwrap().2, Target::NewTask);
        talk.sent("r", Target::NewTask, "drugie".into(), 102);
        talk.find("q").unwrap().state = State::Sending;
        assert_eq!(talk.next().unwrap(), ("q".into(), "Zrób to".into(), Target::NewTask));
        talk.sent("q", Target::NewTask, "pierwsze".into(), 90_000);
        assert_eq!((talk.task.as_deref(), talk.said[0].since), (Some("drugie"), 90_000));
    }

    #[test]
    fn the_longer_it_takes_the_less_we_ask() {
        assert_eq!([0, 3600, DAY, WEEK].map(|age| pause(age, 0)), [Some(SELDOM), Some(RARELY), Some(HOURLY), None]);
        assert_eq!((pause(0, QUICK), pause(0, QUICK + 1), pause(DAY, 9)), (Some(SELDOM), Some(RARELY), Some(HOURLY)));
    }

    #[test]
    fn long_talks_and_answers_are_cut() {
        let mut talk = Talk::default();
        (0..KEPT + 3).for_each(|i| talk.add(i.to_string(), "x".into(), 1));
        assert_eq!((talk.said.len(), talk.said[0].request.as_str()), (KEPT, "3"));
        talk.hear("3", Stage::Done(Some("ż".repeat(LONGEST + 5))), 2);
        assert_eq!(talk.said[0].answer.as_ref().unwrap().chars().count(), LONGEST + 1);
    }

    #[test]
    fn a_broken_talk_does_not_take_the_rest_and_nothing_stays_half_sent() {
        let mut all = BTreeMap::from([("a".to_owned(), asked())]);
        let mut file = serde_json::to_value(&all).unwrap();
        file["b"] = serde_json::json!({ "said": 7 });
        all.get_mut("a").unwrap().wake();
        assert_eq!(parse(file.to_string().as_bytes()), all);
        assert_eq!((all["a"].said[0].state, all["a"].said[0].why.as_deref()), (State::Unsent, Some("away")));
        assert!(parse(b"nie").is_empty());
    }

    #[test]
    fn every_order_has_its_own_number() {
        let numbers: HashSet<_> = (0..50).map(|_| number()).collect();
        assert!(numbers.len() == 50 && numbers.iter().all(|one| one.len() < 100));
    }

    /// Te słowa czyta ui/openbot-talk.js.
    #[test]
    fn the_page_gets_plain_names() {
        let states = [State::Sending, State::Unsent, State::Going, State::NeedsPerson, State::Done, State::Failed].map(|one| serde_json::to_value(one).unwrap());
        assert_eq!(states, ["sending", "unsent", "going", "needsPerson", "done", "failed"]);
        assert_eq!(why(&No::Trouble(Trouble::Away)), "away");
        assert_eq!(why(&No::Code("rate_limited".into())), "rate_limited");
    }
}
