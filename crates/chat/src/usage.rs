//! Ile zostało z limitów Claude. Mówi o tym sam Claude Code, na koncie, na którym jest zalogowany: nie widzimy przy tym
//! żadnego tokenu, a do modelu nic nie idzie.
//!
//! Pytanie `get_usage` nie jest opisane i może się zmienić z każdą wersją, więc w odpowiedzi nic nie jest pewne. Czego nie
//! rozumiemy, to jest nieznane, a nie zerowe. Sprawdzone z wersją 2.1.346.

use crate::{
    process::{command, Children, Job},
    protocol::{self, Signal},
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Stdio},
    sync::mpsc::{channel, Receiver},
    thread,
    time::{Duration, Instant},
};

/// Najdłużej tyle czekamy na odpowiedź.
pub const LIMIT: Duration = Duration::from_secs(20);
/// Tyle ma program na spokojne zakończenie, zanim go zabijemy, także ten, który nie odpowiada. Mógłby właśnie zapisywać
/// odnowione logowanie.
const FAREWELL: Duration = Duration::from_secs(2);
const ID: &str = "limity";
/// Więcej osobnych limitów i tak nie zmieści się w okienku.
const MOST: usize = 6;

/// Czysta sesja, bez ustawień, wtyczek i serwerów użytkownika. Nic po niej nie zostaje.
const ARGUMENTS: [&str; 10] = [
    "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--setting-sources", "", "--strict-mcp-config",
];

/// Jeden limit. Braki to `None`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Window {
    /// Ile procent już poszło.
    pub used: Option<f64>,
    /// Kiedy się odnowi, w sekundach od 1970 roku.
    pub resets: Option<u64>,
}

/// Osobny tygodniowy limit jednego modelu.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Scoped {
    pub name: String,
    #[serde(flatten)]
    pub window: Window,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Usage {
    /// Nazwa planu, o ile ją znamy.
    pub plan: Option<String>,
    /// Ile trwają oba okna. U Claude zawsze tyle samo, u innych zależy od planu.
    pub hours: u64,
    pub days: u64,
    /// Okno pięciu godzin.
    pub session: Option<Window>,
    pub week: Option<Window>,
    pub models: Vec<Scoped>,
    /// Od tylu procent Claude Code ostrzega i od tylu uważa limit za prawie wyczerpany.
    pub warning: f64,
    pub critical: f64,
}

impl Usage {
    /// Najbliższe odnowienie po chwili `now`.
    pub fn next_reset(&self, now: u64) -> Option<u64> {
        let all = self.session.iter().chain(&self.week).chain(self.models.iter().map(|model| &model.window));
        all.filter_map(|window| window.resets).filter(|at| *at > now).min()
    }
}

/// Dlaczego nie ma liczb.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// Nie ma programu Claude Code.
    Missing,
    SignedOut,
    /// Konto bez planu, na przykład z kluczem API.
    NoLimits,
    Offline,
    /// Program nie odpowiedział na czas albo nie dał się uruchomić.
    Silent,
    /// Odpowiedź, której nie rozumiemy.
    Unclear,
}

/// Odpowiedź i to, czyja jest. Konto podaje ten sam program w tej samej chwili, więc podpis nie może być cudzy.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub usage: Result<Usage, Trouble>,
    pub who: Option<String>,
}

impl From<Trouble> for Answer {
    fn from(trouble: Trouble) -> Self {
        Answer { usage: Err(trouble), who: None }
    }
}

/// Uruchamia Claude Code, pyta i kończy go. `account` to katalog osobnego konta, a `dir` pusty katalog roboczy.
pub fn read(claude: Option<&Path>, account: Option<&Path>, dir: &Path, limit: Duration) -> Answer {
    let mut who = None;
    let usage = ask(claude, account, dir, limit, &mut who);
    Answer { usage, who }
}

fn ask(claude: Option<&Path>, account: Option<&Path>, dir: &Path, limit: Duration, who: &mut Option<String>) -> Result<Usage, Trouble> {
    let until = Instant::now() + limit;
    let mut command = command(claude, account).map_err(|_| Trouble::Missing)?;
    fs::create_dir_all(dir).map_err(|_| Trouble::Silent)?;
    let child = command.args(ARGUMENTS).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = Running::hold(child.map_err(|_| Trouble::Silent)?, Children::Inside)?;
    let lines = child.lines()?;

    child.say(&question())?;
    let answer = child.wait(&lines, until, |line| answer(line))?;
    let found = answer.and_then(|answer| parse(&answer));
    // Powitanie mówi, czyje to konto. Odróżnia też brak logowania od klucza API, bo w tamtej odpowiedzi wyglądają tak samo.
    let greeted = child.say(&protocol::hello(1)).and_then(|()| {
        child.wait(&lines, until, |line| {
            protocol::parse(line).into_iter().find_map(|signal| match signal {
                Signal::Hello { logged_in } => Some((logged_in, owner(line))),
                _ => None,
            })
        })
    });
    if let Ok((_, name)) = &greeted {
        who.clone_from(name);
    }
    match found {
        Err(Lack::Account) => Err(if greeted?.0 { Trouble::NoLimits } else { Trouble::SignedOut }),
        found => found.map_err(Lack::trouble), // liczby są ważniejsze od podpisu
    }
}

/// Adres konta z powitania.
fn owner(line: &str) -> Option<String> {
    let message: Value = serde_json::from_str(line).ok()?;
    label(&message["response"]["response"]["account"]["email"])
}

/// Podpis, który można pokazać.
pub(crate) fn label(value: &Value) -> Option<String> {
    let text: String = value.as_str()?.trim().chars().filter(|c| !c.is_control()).take(80).collect();
    (!text.is_empty()).then_some(text)
}

/// Działający program. Porzucony kończy się: najpierw po dobroci, a po chwili na pewno.
pub(crate) struct Running {
    pub(crate) child: Child,
    job: Option<Job>,
}

impl Running {
    pub(crate) fn hold(mut child: Child, children: Children) -> Result<Self, Trouble> {
        match Job::holding(&child, children) {
            Ok(job) => Ok(Self { child, job: Some(job) }),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(Trouble::Silent)
            }
        }
    }

    /// Wyjście czyta osobny wątek, bo na czytanie z potoku nie da się nałożyć limitu czasu. Kończy się razem z programem.
    fn lines(&mut self) -> Result<Receiver<String>, Trouble> {
        let output = self.child.stdout.take().ok_or(Trouble::Silent)?;
        let (sender, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(lines)
    }

    fn say(&mut self, line: &str) -> Result<(), Trouble> {
        let input = self.child.stdin.as_mut().ok_or(Trouble::Silent)?;
        // Program, który nie zna naszych argumentów, kończy się przed pytaniem.
        input.write_all(format!("{line}\n").as_bytes()).and_then(|()| input.flush()).map_err(|_| Trouble::Unclear)
    }

    /// Pierwszy wiersz, z którego `pick` coś odczyta.
    fn wait<T>(&mut self, lines: &Receiver<String>, until: Instant, pick: impl Fn(&str) -> Option<T>) -> Result<T, Trouble> {
        use std::sync::mpsc::RecvTimeoutError::*;
        loop {
            match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    if let Some(found) = pick(&line) {
                        return Ok(found);
                    }
                }
                Err(Timeout) => return Err(Trouble::Silent),
                Err(Disconnected) => return Err(Trouble::Unclear), // skończył się bez odpowiedzi
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let since = Instant::now();
        while since.elapsed() < FAREWELL && matches!(self.child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(20));
        }
        drop(self.job.take()); // zabija to, co jeszcze działa, także programy uruchomione przez Claude Code
        let _ = self.child.wait();
    }
}

/* ---- odpowiedź ---- */

fn question() -> String {
    json!({ "type": "control_request", "request_id": ID, "request": { "subtype": "get_usage", "skip_behaviors": true, "detached": true } }).to_string()
}

#[derive(Debug, PartialEq)]
enum Lack {
    /// Konto bez limitów, ale jeszcze nie wiadomo dlaczego.
    Account,
    Known(Trouble),
}

impl Lack {
    fn trouble(self) -> Trouble {
        match self {
            Lack::Account => Trouble::NoLimits,
            Lack::Known(trouble) => trouble,
        }
    }
}

/// Odpowiedź na nasze pytanie; innych wierszy nie dotyczy.
fn answer(line: &str) -> Option<Result<Value, Lack>> {
    let message: Value = serde_json::from_str(line).ok()?;
    let response = &message["response"];
    if message["type"] != "control_response" || response["request_id"] != ID {
        return None;
    }
    if response["subtype"] == "success" {
        return Some(Ok(response["response"].clone()));
    }
    let reason = response["error"].as_str().unwrap_or_default().to_lowercase();
    let offline = ["connect", "internet", "network", "timed out", "timeout", "fetch failed", "enotfound"].iter().any(|sign| reason.contains(sign));
    Some(Err(Lack::Known(if offline { Trouble::Offline } else { Trouble::Unclear })))
}

fn parse(answer: &Value) -> Result<Usage, Lack> {
    let plan = answer["subscription_type"].as_str();
    let limits = &answer["rate_limits"];
    if !limits.is_object() {
        return Err(match answer["rate_limits_available"].as_bool() {
            Some(false) if plan.is_some() => Lack::Known(Trouble::NoLimits),
            Some(false) => Lack::Account,
            Some(true) => Lack::Known(Trouble::Offline), // konto je ma, tylko nie dało się ich pobrać
            None => Lack::Known(Trouble::Unclear),
        });
    }
    let list = limits["limits"].as_array().map(Vec::as_slice).unwrap_or_default();
    // To samo jest w odpowiedzi dwa razy: pod nazwą okna i na liście. Bierzemy to, co się zachowało.
    let find = |name: &str, kind: &str| {
        let listed = || list.iter().find(|one| one["kind"] == kind).and_then(window);
        window(&limits[name]).filter(|window| window.used.is_some()).or_else(listed)
    };
    let usage = Usage {
        plan: plan.and_then(named),
        session: find("five_hour", "session"),
        week: find("seven_day", "weekly_all"),
        models: models(limits, list),
        hours: 5,
        days: 7,
        warning: 75.0,
        critical: 90.0,
    };
    if usage.models.is_empty() && [&usage.session, &usage.week].into_iter().flatten().all(|window| window.used.is_none()) {
        return Err(Lack::Known(Trouble::Unclear));
    }
    let level = |name: &str| limits["meter"][name].as_f64();
    Ok(match (level("warning"), level("critical")) {
        (Some(warning), Some(critical)) if 0.0 < warning && warning <= critical && critical <= 100.0 => Usage { warning, critical, ..usage },
        _ => usage,
    })
}

/// Osobne limity modeli z listy, a w starszych wersjach spod ich nazw.
fn models(limits: &Value, list: &[Value]) -> Vec<Scoped> {
    let listed = list.iter().filter(|one| one["group"] == "weekly").filter_map(|one| Some((one["scope"]["model"]["display_name"].as_str()?, one)));
    let older = [("Opus", &limits["seven_day_opus"]), ("Sonnet", &limits["seven_day_sonnet"])];
    let mut models: Vec<Scoped> = Vec::new();
    for (name, one) in listed.chain(older) {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        let Some(window) = window(one).filter(|window| window.used.is_some()) else { continue };
        if !name.is_empty() && models.len() < MOST && models.iter().all(|model| model.name != name) {
            models.push(Scoped { name, window });
        }
    }
    models
}

fn window(from: &Value) -> Option<Window> {
    let percent = |value: &Value| value.as_f64().filter(|used| (0.0..1000.0).contains(used)).map(|used| used.min(100.0));
    let used = percent(&from["utilization"]).or_else(|| percent(&from["percent"]));
    from.is_object().then(|| Window { used, resets: from["resets_at"].as_str().and_then(seconds) })
}

fn named(plan: &str) -> Option<String> {
    let name = match plan {
        "pro" => "Pro",
        "max" => "Max",
        "team" => "Team",
        "enterprise" => "Enterprise",
        _ => return None,
    };
    Some(name.into())
}

/// `2026-12-26T10:20:00.5+01:00` w sekundach od 1970 roku.
pub(crate) fn seconds(text: &str) -> Option<u64> {
    let (date, time) = text.split_once('T')?;
    let numbers = |part: &str, by: char| part.split(by).map(|n| n.parse::<u32>().ok().map(i64::from)).collect::<Option<Vec<_>>>();
    let [year, month, day] = numbers(date, '-')?[..] else { return None };
    let at = time.find(['Z', '+', '-'])?;
    let (clock, zone) = time.split_at(at);
    let [hour, minute, second] = numbers(clock.split('.').next()?, ':')?[..] else { return None };
    let ahead = match zone {
        "Z" => 0,
        _ => {
            let [hours, minutes] = numbers(&zone[1..], ':')?[..] else { return None };
            (hours * 60 + minutes) * if zone.starts_with('-') { -60 } else { 60 }
        }
    };
    if !(1970..3000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Rok liczony od marca, więc dzień przestępny wypada na jego końcu.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 1 - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second - ahead).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> Value {
        let window = |used: f64, resets: &str| json!({ "utilization": used.ceil(), "utilization_precise": used, "resets_at": resets, "limit_dollars": null });
        let listed = |kind: &str, group: &str, percent: u32, scope: Value| json!({ "kind": kind, "group": group, "percent": percent, "severity": "normal", "resets_at": "2027-01-02T03:00:00+00:00", "scope": scope });
        json!({
            "session": { "total_cost_usd": 0 },
            "subscription_type": "team",
            "rate_limits_available": true,
            "rate_limits": {
                "five_hour": window(3.9, "2026-12-26T10:20:00+00:00"),
                "seven_day": window(8.9, "2027-01-02T03:00:00.123+00:00"),
                "seven_day_opus": null,
                "tangelo": null,
                "limits": [
                    listed("session", "session", 4, Value::Null),
                    listed("weekly_all", "weekly", 9, Value::Null),
                    listed("weekly_scoped", "weekly", 0, json!({ "model": { "id": null, "display_name": "Fable" }, "surface": null })),
                ],
                "meter": { "show_from": 70, "warning": 80, "critical": 95 },
            },
        })
    }

    fn changed(change: impl FnOnce(&mut Value)) -> Result<Usage, Lack> {
        let mut answer = whole();
        change(&mut answer);
        parse(&answer)
    }

    const SOON: u64 = 1_798_280_400;
    const LATER: u64 = 1_798_858_800;

    #[test]
    fn reads_a_whole_answer() {
        let usage = parse(&whole()).unwrap();
        assert_eq!(usage.plan.as_deref(), Some("Team"));
        assert_eq!(usage.session, Some(Window { used: Some(4.0), resets: Some(SOON) }));
        assert_eq!(usage.week, Some(Window { used: Some(9.0), resets: Some(LATER) }));
        assert_eq!(usage.models, [Scoped { name: "Fable".into(), window: Window { used: Some(0.0), resets: Some(LATER) } }]);
        assert_eq!((usage.warning, usage.critical), (80.0, 95.0));
        assert_eq!(usage.next_reset(SOON - 1), Some(SOON));
        assert_eq!((usage.next_reset(SOON), usage.next_reset(LATER)), (Some(LATER), None));
    }

    #[test]
    fn what_is_missing_stays_unknown() {
        // Bez okna pod nazwą liczba przychodzi z listy, a bez obu jest nieznana.
        let usage = changed(|a| a["rate_limits"]["five_hour"] = Value::Null).unwrap();
        assert_eq!(usage.session.unwrap().used, Some(4.0));
        let usage = changed(|a| {
            a["rate_limits"]["five_hour"] = json!({ "utilization": null, "resets_at": 7 });
            a["rate_limits"]["limits"] = json!([null, 3, { "kind": "lunar", "group": "weekly", "percent": 50, "scope": "x" }]);
            a["rate_limits"]["meter"] = json!({ "warning": 200, "critical": "dużo" });
            a["subscription_type"] = json!("galaxy");
        })
        .unwrap();
        assert_eq!((usage.session, usage.models.len(), usage.plan), (None, 0, None));
        assert_eq!((usage.week.unwrap().used, usage.warning, usage.critical), (Some(9.0), 75.0, 90.0));
        for strange in [json!(-1), json!("4"), json!(1e9), json!(true)] {
            let usage = changed(|a| {
                a["rate_limits"]["limits"] = json!([]);
                a["rate_limits"]["seven_day"]["utilization"] = strange;
            });
            assert_eq!(usage.unwrap().week, None);
        }
        assert_eq!(changed(|a| a["rate_limits"]["seven_day"]["utilization"] = json!(103)).unwrap().week.unwrap().used, Some(100.0));
    }

    #[test]
    fn models_come_from_the_list_and_from_older_names() {
        let usage = changed(|a| {
            a["rate_limits"]["seven_day_opus"] = json!({ "utilization": 41, "resets_at": null });
            a["rate_limits"]["limits"].as_array_mut().unwrap().push(json!({ "group": "weekly", "percent": 9, "scope": { "model": { "display_name": "Fable" } } }));
        })
        .unwrap();
        assert_eq!(usage.models.iter().map(|model| (model.name.as_str(), model.window.used)).collect::<Vec<_>>(), [("Fable", Some(0.0)), ("Opus", Some(41.0))]);
    }

    #[test]
    fn says_why_there_are_no_numbers() {
        let lack = |answer: Value| parse(&answer).unwrap_err();
        assert_eq!(lack(json!({ "subscription_type": null, "rate_limits_available": false, "rate_limits": null })), Lack::Account);
        assert_eq!(lack(json!({ "subscription_type": "enterprise", "rate_limits_available": false })), Lack::Known(Trouble::NoLimits));
        assert_eq!(lack(json!({ "subscription_type": "pro", "rate_limits_available": true, "rate_limits": null })), Lack::Known(Trouble::Offline));
        for strange in [json!({}), Value::Null, json!([1]), json!({ "rate_limits": {} }), json!({ "rate_limits": { "limits": 5 } })] {
            assert_eq!(lack(strange), Lack::Known(Trouble::Unclear));
        }
    }

    #[test]
    fn only_an_answer_to_our_question_counts() {
        let reply = |response: Value| json!({ "type": "control_response", "response": response }).to_string();
        for line in ["", "nie json", "[]", "{}", "7", r#"{"type":"system"}"#, &reply(json!({ "subtype": "success", "request_id": "inne" }))] {
            assert_eq!(answer(line), None, "{line}");
        }
        assert_eq!(answer(&reply(json!({ "subtype": "success", "request_id": ID, "response": { "a": 1 } }))), Some(Ok(json!({ "a": 1 }))));
        let failed = |error: Value| answer(&reply(json!({ "subtype": "error", "request_id": ID, "error": error })));
        assert_eq!(failed(json!("Unsupported control request subtype: get_usage")), Some(Err(Lack::Known(Trouble::Unclear))));
        assert_eq!(failed(json!("Unable to connect to API (ECONNREFUSED)")), Some(Err(Lack::Known(Trouble::Offline))));
        assert_eq!(failed(Value::Null), Some(Err(Lack::Known(Trouble::Unclear))));
    }

    #[test]
    fn the_greeting_says_whose_it_is() {
        let hello = |account: Value| owner(&json!({ "type": "control_response", "response": { "response": { "account": account } } }).to_string());
        assert_eq!(hello(json!({ "email": " ania@example.com\n" })).as_deref(), Some("ania@example.com"));
        assert_eq!((hello(json!({ "email": "" })), hello(json!({})), hello(Value::Null)), (None, None, None));
    }

    #[test]
    fn understands_dates_only_when_they_are_whole() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T12:00:00+00:00"), Some(1_709_208_000));
        assert_eq!(seconds("2026-12-26T12:20:00.5+02:00"), Some(SOON));
        assert_eq!(seconds("2026-12-26T05:20:00-05:00"), Some(SOON));
        for strange in ["", "jutro", "2026-12-26", "2026-12-26T10:20:00", "2026-13-26T10:20:00Z", "2026-12-26T10:20Z", "2026-12-26T10:20:00+", "1969-12-31T00:00:00Z", "T+", "2026-12-26T10:20:00ż"] {
            assert_eq!(seconds(strange), None, "{strange}");
        }
    }

    /// Prawdziwy program na koncie, na którym jest zalogowany. Wypisuje tylko liczby.
    #[test]
    #[ignore = "wymaga Claude Code"]
    fn asks_the_real_one() {
        let since = Instant::now();
        let Answer { usage, who } = read(None, None, &std::env::temp_dir().join("dockyard-limity"), LIMIT);
        println!("{usage:?}, podpis: {}, {:?}", who.is_some(), since.elapsed());
        assert!(!matches!(usage, Err(Trouble::Unclear | Trouble::Silent)));
    }
}
