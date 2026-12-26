//! OpenBot: osobny program z zespołem agentów AI. Pytamy go tylko jego oficjalnym poleceniem (`openbot-cli.mjs`)
//! i tylko o listy: `list` i `routine list`. Niczego nie uruchamiamy, nie zmieniamy ani nie usuwamy.
//!
//! Polecenie działa, gdy człowiek sam włączył w OpenBocie „Local scripts”. Powstaje wtedy folder z hasłem do OpenBota.
//! Dockyard do niego nie zagląda: sprawdza tylko, czy jest.

mod install;
mod process;

pub use install::{find, scripts_allowed, version, FILE};

use process::run;
use serde::Serialize;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Tyle razem mają na odpowiedź wszystkie pytania.
pub const LIMIT: Duration = Duration::from_secs(10);
/// O terminy pytamy osobno dla każdego agenta, więc nie wszystkich.
const ASKED: usize = 20;
const MOST: usize = 100;
/// Dłuższa nazwa i tak się nie zmieści.
const LONGEST: usize = 80;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Agent {
    pub id: String,
    pub name: Option<String>,
    pub routines: Vec<Routine>,
    /// Ma działające zadania, ale nie udało się dowiedzieć, kiedy ruszą.
    pub unsure: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Routine {
    pub name: Option<String>,
    /// Wstrzymana nie rusza sama.
    pub active: bool,
    /// Najbliższe uruchomienie, w sekundach od 1970 roku.
    pub next: Option<u64>,
}

/// Dlaczego nie ma listy. Te słowa czyta ui/openbot.js.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// Brak Node.js, a bez niego polecenie nie działa.
    NoNode,
    /// OpenBot nie przyjmuje pytań: dopiero wstaje, kończy pracę albo właśnie wyłączono w nim „Local scripts”.
    Closed,
    /// Żaden agent nie pozwala na „Local scripts”.
    NotAllowed,
    /// Nie odpowiedział na czas albo nie dał się uruchomić.
    Silent,
    /// Odpowiedź, której nie rozumiemy.
    Unclear,
}

/// Agenci, którzy na to pozwalają, i ich zadania.
pub fn agents(limit: Duration) -> Result<Vec<Agent>, Trouble> {
    if !scripts_allowed() {
        return Err(Trouble::NotAllowed);
    }
    let cli = find().map(|exe| exe.with_file_name("resources").join(r"cli\openbot-cli.mjs")).filter(|cli| cli.is_file()).ok_or(Trouble::Unclear)?;
    ask(&find_node().ok_or(Trouble::NoNode)?, &cli, limit)
}

/// `node.exe` z PATH. Wpis względny wskazywałby na folder, w którym akurat działamy, więc go pomijamy.
fn find_node() -> Option<PathBuf> {
    node_in(&std::env::var_os("PATH")?)
}

fn node_in(path: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).filter(|dir| dir.is_absolute()).map(|dir| dir.join("node.exe")).find(|exe| exe.is_file())
}

/// To samo z podanymi plikami.
pub fn ask(node: &Path, cli: &Path, limit: Duration) -> Result<Vec<Agent>, Trouble> {
    let until = Instant::now() + limit;
    let answer = run(node, cli, &["list"], until)?;
    let mut agents: Vec<_> = answer["agents"].as_array().ok_or(Trouble::Unclear)?.iter().filter_map(agent).take(MOST).collect();
    if agents.is_empty() {
        return Err(Trouble::NotAllowed);
    }
    let waiting = |agent: &&mut Agent| agent.routines.iter().any(|routine| routine.active) && is_plain(&agent.id);
    for agent in agents.iter_mut() {
        agent.unsure = agent.routines.iter().any(|routine| routine.active);
    }
    for agent in agents.iter_mut().filter(waiting).take(ASKED) {
        // Bez terminów lista nadal jest prawdziwa, więc jeden kłopot jej nie zabiera.
        match run(node, cli, &["routine", "list", &agent.id], until) {
            Ok(answer) if answer["routines"].is_array() => (agent.routines, agent.unsure) = (routines(&answer["routines"]), false),
            Err(Trouble::Silent) => break, // skończył się czas
            _ => {}
        }
    }
    Ok(agents)
}

fn agent(from: &Value) -> Option<Agent> {
    Some(Agent { id: from["id"].as_str()?.to_owned(), name: label(&from["name"]), routines: routines(&from["routines"]), unsure: false })
}

fn routines(from: &Value) -> Vec<Routine> {
    let routine = |from: &Value| {
        let active = from["active"] != false;
        Routine { name: label(&from["name"]), active, next: from["trigger"]["nextRunAt"].as_str().and_then(seconds).filter(|_| active) }
    };
    from.as_array().into_iter().flatten().filter(|one| one.is_object()).take(MOST).map(routine).collect()
}

/// Numer idzie do polecenia jako argument, więc nie może udawać opcji.
fn is_plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
}

/// Nazwa, którą można pokazać w jednym wierszu.
fn label(from: &Value) -> Option<String> {
    let text: String = from.as_str()?.split(|c: char| c.is_whitespace() || c.is_control()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    if text.chars().count() <= LONGEST {
        return Some(text).filter(|text| !text.is_empty());
    }
    Some(text.chars().take(LONGEST - 1).chain(['…']).collect())
}

/// `2026-12-26T09:00:00.000Z` w sekundach od 1970 roku. Innej strefy OpenBot nie używa.
fn seconds(text: &str) -> Option<u64> {
    let (date, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let numbers = |part: &str, by: char| part.split(by).map(|n| n.parse::<u16>().ok().map(u64::from)).collect::<Option<Vec<_>>>();
    let [year, month, day] = numbers(date, '-')?[..] else { return None };
    let [hour, minute, second] = numbers(clock.split('.').next()?, ':')?[..] else { return None };
    if !(1970..3000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Rok liczony od marca, więc dzień przestępny wypada na jego końcu.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 1;
    Some(days.checked_sub(719_468)? * 86_400 + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_time_of_the_next_run() {
        assert_eq!(seconds("2026-12-26T10:20:00.000Z"), Some(1_798_280_400));
        assert_eq!((seconds("1970-01-01T00:00:00Z"), seconds("2028-02-29T00:00:00Z")), (Some(0), Some(1_835_395_200)));
        for strange in ["", "Z", "jutro", "2026-12-26", "2026-13-26T10:20:00Z", "2026-12-26T10:20Z", "2026-12-26T10:20:00+01:00", "-2026-12-26T10:20:00Z", "2026-12-26T99:20:00Z"] {
            assert_eq!(seconds(strange), None, "{strange}");
        }
    }

    #[test]
    fn a_missing_field_does_not_take_the_rest() {
        let read = agent(&json!({ "id": "a", "routines": [{}, 7, { "name": 5, "active": false, "trigger": { "nextRunAt": "2026-12-26T10:20:00.000Z" } }, { "name": "Raport", "active": true, "trigger": { "nextRunAt": 3 } }] })).unwrap();
        assert_eq!(read.name, None);
        let routine = |name: Option<&str>, active| Routine { name: name.map(str::to_owned), active, next: None };
        assert_eq!(read.routines, [routine(None, true), routine(None, false), routine(Some("Raport"), true)]);
        assert_eq!(agent(&json!({ "id": "a", "name": "Ola" })).unwrap().routines, []);
        for strange in [json!({ "name": "Ola" }), json!(null), json!("a"), json!({ "id": 7 })] {
            assert_eq!(agent(&strange), None, "{strange}");
        }
    }

    #[test]
    fn names_fit_in_one_line() {
        assert_eq!(label(&json!("  Ola\n\u{7}  z  biura ")).as_deref(), Some("Ola z biura"));
        assert_eq!((label(&json!("  ")), label(&json!(null))), (None, None));
        let long = label(&json!("ż".repeat(500))).unwrap();
        assert!(long.chars().count() == LONGEST && long.ends_with('…'));
    }

    #[test]
    fn a_number_cannot_become_an_option() {
        assert!(is_plain("agent-1") && is_plain("0b7c:a.b_c"));
        for strange in ["", "--json", "-h", "a b", "a\"b", "ż", "a\\b", &"a".repeat(201)] {
            assert!(!is_plain(strange), "{strange}");
        }
    }

    #[test]
    fn node_comes_only_from_full_paths() {
        let dir = std::env::temp_dir().join(format!("dockyard-openbot-node-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("node.exe"), "").unwrap();
        let path = std::env::join_paths([Path::new("."), Path::new("bin"), &dir]).unwrap();
        assert_eq!(node_in(&path), Some(dir.join("node.exe")));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(node_in(&path), None);
    }
}
