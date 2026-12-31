//! OpenBot słowami, wspólnie dla paska, okienka i Centrum: znak i to, co o nim wiadomo. Chwile to sekundy od 1970 roku.

use super::{Agent, Bot, Status, Trouble};
use words::{pick, plural, say};

/// Własny rysunek: głowa robota z antenką.
pub const SIGN: &str = r#"<svg viewBox="0 0 20 20"><path class="mast" d="M10 6.3V4.4"/><circle class="mast" cx="10" cy="3.2" r="1.2"/><rect x="3.9" y="6.3" width="12.2" height="9.7" rx="3.4"/><path d="M1.9 10v2.4M18.1 10v2.4"/><path class="eyes" d="M7.7 10.1v1.9M12.3 10.1v1.9"/></svg>"#;

/* ---- czas ---- */

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |gone| gone.as_secs() as i64)
}

/// Chwila na zegarze tego komputera.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Clock {
    /// Numer dnia; tylko do liczenia, ile ich dzieli dwie chwile.
    day: i64,
    /// 0 to niedziela.
    weekday: usize,
    month: usize,
    date: u16,
    hour: u16,
    minute: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn FileTimeToSystemTime(file: *const u64, moment: *mut [u16; 8]) -> i32;
    fn SystemTimeToFileTime(moment: *const [u16; 8], file: *mut u64) -> i32;
    fn SystemTimeToTzSpecificLocalTime(zone: *const std::ffi::c_void, moment: *const [u16; 8], local: *mut [u16; 8]) -> i32;
}

/// Z czasem letnim z tamtego dnia, a nie z dzisiaj.
fn local(seconds: i64) -> Clock {
    const TICKS: i64 = 10_000_000;
    let since_1601 = (seconds.saturating_add(11_644_473_600)).max(0).saturating_mul(TICKS) as u64;
    // Pola idą po kolei: rok, miesiąc, dzień tygodnia, dzień, godzina, minuta, sekunda, ułamek.
    let (mut moment, mut here, mut file) = ([0u16; 8], [0u16; 8], 0u64);
    let known = unsafe { FileTimeToSystemTime(&since_1601, &mut moment) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &moment, &mut here) != 0 && SystemTimeToFileTime(&here, &mut file) != 0 };
    if !known {
        return Clock::default();
    }
    Clock { day: file as i64 / TICKS / 86_400, weekday: here[2] as usize % 7, month: (here[1] as usize).saturating_sub(1) % 12, date: here[3], hour: here[4], minute: here[5] }
}

impl Clock {
    fn time(&self) -> String {
        format!("{}:{:02}", self.hour, self.minute)
    }
    /// „09:05”.
    fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
    fn weekday(&self) -> &'static str {
        pick(["niedz.", "pon.", "wt.", "śr.", "czw.", "pt.", "sob."], ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"])[self.weekday]
    }
    fn short_date(&self) -> String {
        const PL: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
        const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];
        format!("{} {}", self.date, pick(PL, EN)[self.month])
    }
    fn long_date(&self) -> String {
        const PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
        const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        format!("{} {}", self.date, pick(PL, EN)[self.month])
    }
}

/// Termin na pasek: „9:00”, „pon. 9:00” albo „3 sty 9:00”.
pub fn brief(seconds: i64, now: i64) -> String {
    let (when, today) = (local(seconds), local(now));
    match when.day - today.day {
        0 => when.time(),
        days if days < 7 => format!("{} {}", when.weekday(), when.time()),
        _ => format!("{} {}", when.short_date(), when.time()),
    }
}

/// „o 11:20”, „jutro o 4:00”, „w sobotę o 4:00”, a za tydzień i dalej także z datą.
pub fn moment(seconds: i64, now: i64) -> String {
    const PL: [&str; 7] = ["w niedzielę", "w poniedziałek", "we wtorek", "w środę", "w czwartek", "w piątek", "w sobotę"];
    const EN: [&str; 7] = ["on Sunday", "on Monday", "on Tuesday", "on Wednesday", "on Thursday", "on Friday", "on Saturday"];
    let (when, today) = (local(seconds), local(now));
    let (time, weekday) = (format!("{} {}", pick("o", "at"), when.time()), pick(PL, EN)[when.weekday]);
    match when.day - today.day {
        0 => time,
        1 => format!("{} {time}", pick("jutro", "tomorrow")),
        -1 => format!("{} {time}", pick("wczoraj", "yesterday")),
        2..=6 => format!("{weekday} {time}"),
        7 => format!("{weekday}, {} {time}", when.long_date()),
        _ => format!("{} {time}", when.long_date()),
    }
}

/// Ostatnia wiadomość na liście: „12:40” dzisiaj, a potem „pon.” i „25 gru”.
pub fn ago(seconds: i64, now: i64) -> String {
    let when = local(seconds);
    match local(now).day - when.day {
        ..=0 => when.time(),
        1..=6 => when.weekday().into(),
        _ => when.short_date(),
    }
}

/// Dymek nad wiadomością: „09:05”, a z innego dnia „25 gru, 09:05”.
pub fn when(seconds: i64, now: i64) -> String {
    let when = local(seconds);
    if when.day == local(now).day { when.clock() } else { format!("{}, {}", when.short_date(), when.clock()) }
}

/// Nad wiadomościami: „Dziś, 12:40”, „Wczoraj, 09:05” albo „piątek, 25 grudnia, 09:05”.
pub fn caption(seconds: i64, now: i64) -> String {
    let when = local(seconds);
    let day = match local(now).day - when.day {
        0 => pick("Dziś", "Today").into(),
        1 => pick("Wczoraj", "Yesterday").into(),
        _ => {
            const PL: [&str; 7] = ["niedziela", "poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota"];
            const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
            format!("{}{} {}", pick(PL, EN)[when.weekday], pick(",", ""), when.long_date())
        }
    };
    format!("{day}, {}", when.clock())
}

pub fn same_day(one: i64, other: i64) -> bool {
    local(one).day == local(other).day
}

/* ---- agenci ---- */

/// Agent i jego działające zadania od najbliższego.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub status: Option<Status>,
    pub since: Option<i64>,
    pub active: Vec<(String, Option<i64>)>,
    /// Wstrzymane są tylko policzone.
    pub paused: usize,
    pub next: Option<i64>,
    pub unsure: bool,
}

pub fn named(name: Option<&str>) -> String {
    name.map_or_else(|| pick("Agent bez nazwy", "Unnamed agent").into(), str::to_owned)
}

/// Agenci od tego, którego zadanie ruszy najwcześniej. Termin, który minął, nic już nie mówi, a bez terminu idą na koniec.
pub fn plans(bot: Option<&Bot>, now: i64) -> Vec<Plan> {
    let nearest = |next: &Option<i64>| next.unwrap_or(i64::MAX);
    let mut all: Vec<Plan> = bot.map(Bot::agents).unwrap_or_default().iter().map(|agent| {
        let mut active: Vec<_> = agent.routines.iter().filter(|routine| routine.active)
            .map(|routine| (routine.name.clone().unwrap_or_else(|| pick("Zadanie bez nazwy", "Unnamed routine").into()), routine.next.filter(|next| *next > now))).collect();
        active.sort_by_key(|(_, next)| nearest(next));
        Plan {
            id: agent.id.clone(), name: named(agent.name.as_deref()), status: agent.status, since: agent.since, paused: agent.routines.len() - active.len(), next: active.first().and_then(|first| first.1), active,
            unsure: agent.unsure,
        }
    }).collect();
    all.sort_by_key(|plan| nearest(&plan.next));
    all
}

pub fn crew(count: usize) -> String {
    format!("{count} {}", plural(count as u64, ["agent", "agentów", "agentów"], ["agent", "agents"]))
}

/// Im mniej, tym pilniejszy. Kto nic nie robi, zostaje w kolejności OpenBota.
pub fn urgency(status: Option<Status>) -> usize {
    match status {
        Some(Status::NeedsPerson) => 1,
        Some(Status::Working) => 2,
        Some(Status::Queued) => 3,
        _ => 4,
    }
}

pub fn by_urgency(mut list: Vec<Plan>) -> Vec<Plan> {
    list.sort_by_key(|plan| urgency(plan.status));
    list
}

/// Co robi agent. O wolnym nie ma czego pisać. Po polsku pasuje też do „2 agentów”.
pub fn doing(status: Option<Status>, since: Option<i64>, now: i64) -> String {
    match status {
        Some(Status::NeedsPerson) => pick("czeka na Ciebie", "needs you").into(),
        Some(Status::Working) => {
            let minutes = since.filter(|since| *since > 0).map_or(0, |since| (now - since).div_euclid(60));
            let long = if minutes < 60 { format!("{minutes} min") } else { format!("{} {}", minutes / 60, pick("godz.", "h")) };
            if minutes > 0 { say!("pracuje od {long}", "working for {long}") } else { pick("pracuje", "working").into() }
        }
        Some(Status::Queued) => pick("ma coś w kolejce", "has work queued").into(),
        _ => String::new(),
    }
}

/// To samo, gdy widać całego agenta z serwera: o wolnym też wiadomo, że jest wolny.
pub fn state(status: Option<Status>, since: Option<i64>, now: i64) -> String {
    if status == Some(Status::Ready) { pick("wolny", "free").into() } else { doing(status, since, now) }
}

/// Dymek nad twarzą.
pub fn whole(agent: &Agent, unread: bool, now: i64) -> String {
    let news = if unread { pick("nowa odpowiedź", "new answer") } else { "" };
    [named(agent.name.as_deref()), doing(agent.status, agent.since, now), news.into()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
}

/* ---- cały OpenBot ---- */

/// Czy jest kogo pokazywać: działa tutaj albo odpowiada serwer.
pub fn alive(bot: Option<&Bot>) -> bool {
    bot.is_some_and(|bot| if bot.server { bot.agents.is_some() && bot.trouble.is_none() } else { bot.running })
}

/// Jedno słowo: czy jest i czy działa.
pub fn status(bot: Option<&Bot>) -> &'static str {
    let Some(bot) = bot else { return "" };
    if !bot.server {
        return if !bot.installed { pick("Nie zainstalowany", "Not installed") } else if bot.running { pick("Działa", "Running") } else { pick("Wyłączony", "Closed") };
    }
    match bot.trouble {
        Some(Trouble::Refused | Trouble::NotAllowed) => pick("Brak dostępu", "No access"),
        Some(Trouble::Away) => pick("Serwer nie odpowiada", "The server does not answer"),
        Some(_) => pick("Niezrozumiała odpowiedź serwera", "The server's answer is not clear"),
        None if bot.agents.is_some() => pick("Połączony z serwerem", "Connected to the server"),
        None => pick("Łączę z serwerem…", "Connecting to the server…"),
    }
}

/// Bez godzin choćby jednego agenta nie wiadomo, które zadanie jest następne.
pub fn is_sure(list: &[Plan]) -> bool {
    !list.iter().any(|plan| plan.unsure)
}

/// Ilu jest agentów i kiedy ruszy najbliższe zadanie, a bez agentów sam stan.
pub fn line(bot: Option<&Bot>, now: i64) -> String {
    let list = plans(bot, now);
    if list.is_empty() || bot.is_some_and(|bot| bot.server && bot.trouble.is_some()) {
        return status(bot).into();
    }
    let next = list[0].next.filter(|_| is_sure(&list)).map(|next| format!(", {} {}", pick("następne", "next"), brief(next, now)));
    format!("{}{}", crew(list.len()), next.unwrap_or_default())
}

/// Cały dymek nad widgetem.
pub fn about(bot: Option<&Bot>, now: i64) -> String {
    let list = plans(bot, now);
    let version = bot.filter(|bot| !bot.server).and_then(|bot| bot.version.as_deref()).filter(|version| !version.is_empty());
    let mut lines = vec![version.map_or_else(|| "OpenBot".into(), |version| format!("OpenBot {version}")), status(bot).into()];
    let plan: Vec<String> = list.iter().filter_map(|plan| Some(format!("{}: {}, {}", plan.name, plan.active.first()?.0, moment(plan.next?, now)))).take(4).collect();
    let busy = by_urgency(list).into_iter().map(|plan| (doing(plan.status, plan.since, now), plan.name)).filter(|(what, _)| !what.is_empty());
    lines.extend(busy.take(4).map(|(what, name)| format!("{name} {what}")));
    lines.extend(plan);
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

/// Nazwy ustawień są takie jak w OpenBocie; on też ma polską wersję.
pub fn how() -> &'static str {
    pick(
        "Jeśli chcesz widzieć tu agentów i ich zadania, otwórz w OpenBocie ustawienia agenta, dział „Dostęp”, i włącz „Lokalne skrypty”. Po angielsku to „Permissions” i „Local scripts”.",
        "If you want to see agents and their routines here, open the agent's settings in OpenBot, go to Permissions and turn on Local scripts.",
    )
}

/// Klucz do ustawiania według nazw: polskie litery stoją na swoich miejscach, a obce znaki i wielkość liter nic nie zmieniają.
pub(crate) fn order(name: &str) -> Vec<(char, u8)> {
    name.chars().flat_map(char::to_lowercase).map(|letter| match letter {
        'ą' => ('a', 9), 'ć' => ('c', 9), 'ę' => ('e', 9), 'ł' => ('l', 9), 'ń' => ('n', 9), 'ó' => ('o', 9), 'ś' => ('s', 9), 'ź' => ('z', 8), 'ż' => ('z', 9),
        'á' | 'à' | 'â' | 'ä' | 'å' | 'ã' => ('a', 0), 'č' | 'ç' => ('c', 0), 'é' | 'è' | 'ê' | 'ë' | 'ě' => ('e', 0), 'í' | 'ì' | 'î' | 'ï' => ('i', 0),
        'ö' | 'ô' | 'ò' | 'õ' | 'ø' => ('o', 0), 'š' => ('s', 0), 'ü' | 'ú' | 'ù' | 'û' | 'ů' => ('u', 0), 'ý' => ('y', 0), 'ž' => ('z', 0), 'ñ' | 'ň' => ('n', 0),
        other => (other, 0),
    }).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::openbot::Routine;

    /// Środa, 23 grudnia 2026, kwadrans po dziewiątej, w strefie tego komputera.
    pub(crate) fn wednesday() -> i64 {
        let noon = 1_798_027_200;
        let clock = local(noon);
        noon - (clock.hour as i64 * 60 + clock.minute as i64) * 60 + (9 * 60 + 15) * 60
    }
    fn at(day: i64, hour: i64, minute: i64) -> i64 {
        wednesday() + (day - 23) * 86_400 + ((hour - 9) * 60 + minute - 15) * 60
    }
    fn agent(name: &str, status: Option<Status>, routines: &[(&str, Option<i64>)]) -> Agent {
        let routines = routines.iter().map(|(name, next)| Routine { name: Some(name.to_string()), active: next.is_some(), next: *next }).collect();
        Agent { id: format!("id-{name}"), name: Some(name.into()), status, routines, ..Agent::default() }
    }

    #[test]
    fn times_are_said_like_people_do() {
        let now = wednesday();
        let said = |day, hour, minute| (brief(at(day, hour, minute), now), moment(at(day, hour, minute), now));
        assert_eq!(said(23, 11, 20), ("11:20".into(), "o 11:20".into()));
        assert_eq!(said(24, 4, 0), ("czw. 4:00".into(), "jutro o 4:00".into()));
        assert_eq!(said(26, 16, 5), ("sob. 16:05".into(), "w sobotę o 16:05".into()));
        assert_eq!(said(30, 9, 0), ("30 gru 9:00".into(), "w środę, 30 grudnia o 9:00".into()));
        assert_eq!(said(34, 0, 0), ("3 sty 0:00".into(), "3 stycznia o 0:00".into()));
        assert_eq!(moment(at(22, 23, 0), now), "wczoraj o 23:00");
    }

    #[test]
    fn messages_say_when_they_were_written() {
        let now = wednesday();
        let said = |day, hour, minute| { let at = at(day, hour, minute); [ago(at, now), when(at, now), caption(at, now)] };
        assert_eq!(said(23, 9, 5), ["9:05", "09:05", "Dziś, 09:05"]);
        assert_eq!(said(22, 12, 40), ["wt.", "22 gru, 12:40", "Wczoraj, 12:40"]);
        assert_eq!(said(16, 0, 1), ["16 gru", "16 gru, 00:01", "środa, 16 grudnia, 00:01"]);
        assert!(same_day(at(23, 0, 0), now) && !same_day(at(22, 23, 59), now));
    }

    #[test]
    fn the_nearest_plan_comes_first_and_the_busy_ones_are_named() {
        let now = wednesday();
        let ada = agent("Ada", Some(Status::Ready), &[("Późniejsze", Some(at(23, 14, 0))), ("Raport", Some(at(23, 11, 20))), ("Kopia", None), ("Minęło", Some(at(23, 8, 0)))]);
        let bruno = Agent { since: Some(now - 65 * 60), ..agent("Bruno", Some(Status::Working), &[]) };
        let celina = agent("Celina", Some(Status::NeedsPerson), &[("Tydzień", Some(at(26, 16, 0)))]);
        let bot = Bot { installed: true, running: true, version: Some("0.96.6".into()), agents: Some(vec![bruno, celina, ada]), ..Bot::default() };
        let list = plans(Some(&bot), now);
        assert_eq!(list.iter().map(|plan| plan.name.as_str()).collect::<Vec<_>>(), ["Ada", "Celina", "Bruno"]);
        assert_eq!((list[0].active.len(), list[0].paused, list[0].active[2].1), (3, 1, None));
        assert_eq!(line(Some(&bot), now), "3 agentów, następne 11:20");
        assert_eq!(about(Some(&bot), now), "OpenBot 0.96.6\nDziała\nCelina czeka na Ciebie\nBruno pracuje od 1 godz.\nAda: Raport, o 11:20\nCelina: Tydzień, w sobotę o 16:00");
        assert_eq!(whole(&bot.agents()[1], true, now), "Celina, czeka na Ciebie, nowa odpowiedź");
    }

    #[test]
    fn a_server_says_what_is_wrong() {
        let far = |agents: Option<Vec<Agent>>, trouble| Bot { server: true, agents, trouble, ..Bot::default() };
        let said = [far(None, None), far(Some(vec![]), None), far(None, Some(Trouble::Refused)), far(Some(vec![Agent::default()]), Some(Trouble::Away)), far(None, Some(Trouble::Unclear))];
        assert_eq!(said.each_ref().map(|bot| status(Some(bot))), ["Łączę z serwerem…", "Połączony z serwerem", "Brak dostępu", "Serwer nie odpowiada", "Niezrozumiała odpowiedź serwera"]);
        assert_eq!(said.each_ref().map(|bot| alive(Some(bot))), [false, true, false, false, false]);
        assert_eq!((line(Some(&said[3]), 0), status(None)), ("Serwer nie odpowiada".into(), ""));
        assert_eq!((status(Some(&Bot::default())), status(Some(&Bot { installed: true, ..Bot::default() }))), ("Nie zainstalowany", "Wyłączony"));
    }

    #[test]
    fn names_stand_in_the_polish_order() {
        let mut names = ["Zed", "Żaba", "ąb", "az", "Ala", "ćma", "cz", "10", "a b", "ez", "Éa"];
        names.sort_by_key(|name| order(name));
        assert_eq!(names, ["10", "a b", "Ala", "az", "ąb", "cz", "ćma", "Éa", "ez", "Zed", "Żaba"]);
    }
}
