//! Pytanie o agentów: czy uruchamiamy tylko listy i czy program kończy się po odpowiedzi, po ciszy i razem ze swoimi
//! programami. Ten sam plik uruchomiony z poleceniem OpenBota udaje `node`, a sposób zachowania podaje zmienna.

use openbot::{ask, Agent, Routine, Status, Trouble};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{exit, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const ROLE: &str = "DOCKYARD_FAKE_OPENBOT";
const LOG: &str = "DOCKYARD_FAKE_LOG";
const CLI: &str = "openbot-cli.mjs";

fn main() {
    if env::args().nth(1).is_some_and(|arg| arg.ends_with(CLI)) {
        return fake(&env::var(ROLE).unwrap());
    }
    let tests: [(&str, fn()); 9] = [
        ("lists_agents_with_the_next_run", lists_agents_with_the_next_run),
        ("known_times_are_not_asked_for_again", known_times_are_not_asked_for_again),
        ("asks_for_times_of_a_few_agents_only", asks_for_times_of_a_few_agents_only),
        ("a_failed_question_about_times_keeps_the_list", a_failed_question_about_times_keeps_the_list),
        ("tells_a_closed_program_from_a_strange_one", tells_a_closed_program_from_a_strange_one),
        ("ends_a_silent_program_with_its_children", ends_a_silent_program_with_its_children),
        ("all_questions_share_one_limit", all_questions_share_one_limit),
        ("a_long_answer_is_not_kept", a_long_answer_is_not_kept),
        ("a_program_that_does_not_start_is_silent", a_program_that_does_not_start_is_silent),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

/* ---- udawany node z poleceniem OpenBota ---- */

fn fake(role: &str) {
    let args: Vec<_> = env::args().skip(2).collect();
    let mut pids = vec![std::process::id()];
    if role == "silent" {
        pids.push(Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap().id());
    }
    let pids = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
    let foreign = env::var_os("OPENBOT_AUTOMATION_DIR").or(env::var_os("NODE_OPTIONS")).is_some();
    writeln!(fs::OpenOptions::new().create(true).append(true).open(env::var(LOG).unwrap()).unwrap(), "{pids}|{}|{foreign}", args.join(" ")).unwrap();
    eprintln!("(node:1) Warning: to nie należy do odpowiedzi");
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (code, mut answer) = match (role, &args[..]) {
        ("silent", _) => return sleep(Duration::from_secs(60)),
        ("closed", _) => (5, json!({ "error": "OpenBot is not running" })),
        ("refusing", _) => (1, json!({ "error": "HTTP 500" })),
        ("strange", _) => return println!("SyntaxError"),
        ("nobody", _) => (0, json!({ "agents": [] })),
        ("changed", _) => (0, json!({ "team": [] })),
        ("long", ["list", _]) => return println!("{}", "a".repeat(9 << 20)),
        ("next", ["list", "--json"]) => {
            // Pierwszy ma już oba zadania z `routine list`, tylko w innej kolejności, a czwarty zmienił nazwę swojego.
            let mut agents = agents(role);
            agents[0]["routines"] = json!([{ "name": "Porządki", "active": false }, { "name": "Raport", "active": true }]);
            agents[0]["status"] = "needs-person".into();
            agents[3]["routines"][0]["name"] = "Nowe".into();
            (0, json!({ "agents": agents }))
        }
        (_, ["list", "--json"]) => (0, json!({ "agents": agents(role) })),
        ("slow", ["routine", ..]) => return sleep(Duration::from_secs(60)),
        ("half", ["routine", "list", "agent-1", _]) => (1, json!({ "error": "HTTP 404" })),
        (_, ["routine", "list", id, "--json"]) => {
            let next = |hour: u8| json!({ "schedule": { "kind": "daily" }, "nextRunAt": format!("2026-12-27T{hour:02}:00:00.000Z") });
            let routines = json!([
                { "id": "r1", "agentId": id, "name": "Raport", "instruction": "…", "active": true, "timezone": "Europe/Warsaw", "trigger": next(8) },
                { "id": "r2", "agentId": id, "name": "Porządki", "active": false, "trigger": next(9) },
            ]);
            (0, json!({ "agent": { "id": id, "name": "Ada" }, "routines": routines }))
        }
        _ => panic!("niedozwolone polecenie: {args:?}"),
    };
    answer["ok"] = (code == 0).into();
    answer["exitCode"] = code.into();
    println!("{answer}");
    exit(code);
}

fn agents(role: &str) -> Value {
    let agent = |n: usize, active: bool| json!({ "id": format!("agent-{n}"), "name": format!("Agent {n}"), "status": if n == 1 { "working" } else { "ready" }, "routines": [{ "id": "r1", "name": "Raport", "active": active }] });
    if role == "many" {
        return (1..=22).map(|n| agent(n, true)).collect();
    }
    json!([agent(1, true), agent(2, false), { "id": "--json", "name": "Udaje opcję", "routines": [{ "name": "Raport", "active": true }] }, agent(4, true)])
}

/* ---- testy ---- */

struct Tried {
    found: Result<Vec<Agent>, Trouble>,
    took: Duration,
    /// Polecenia bez `--json`.
    asked: Vec<String>,
}

fn attempt(role: &str, limit: Duration) -> Tried {
    attempt_knowing(role, &[], limit)
}

fn attempt_knowing(role: &str, known: &[Agent], limit: Duration) -> Tried {
    let dir = env::temp_dir().join(format!("dockyard-openbot-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let log: PathBuf = dir.join("polecenia");
    for (name, value) in [(ROLE, role), ("OPENBOT_AUTOMATION_DIR", "C:\\obcy"), ("NODE_OPTIONS", "--inspect")] {
        env::set_var(name, value);
    }
    env::set_var(LOG, &log);
    let since = Instant::now();
    let found = ask(&env::current_exe().unwrap(), &dir.join(CLI), known, limit);
    let took = since.elapsed();
    sleep(Duration::from_millis(200));
    let mut asked = Vec::new();
    for line in fs::read_to_string(&log).unwrap().lines() {
        let [pids, args, foreign] = line.split('|').collect::<Vec<_>>()[..] else { panic!("{line}") };
        assert_eq!(foreign, "false", "obce zmienne nie przechodzą");
        for pid in pids.split(' ') {
            assert!(!works(pid), "{role}: {args} działa dalej");
        }
        asked.push(args.strip_suffix(" --json").unwrap().to_owned());
    }
    let _ = fs::remove_dir_all(&dir);
    Tried { found, took, asked }
}

fn works(pid: &str) -> bool {
    let list = Command::new("tasklist").args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")]).output().unwrap();
    String::from_utf8_lossy(&list.stdout).contains(&format!("\"{pid}\""))
}

const LONG: Duration = Duration::from_secs(20);
const EIGHT: u64 = 1_798_358_400; // 27 grudnia 2026, 8:00 UTC

fn routine(name: &str, active: bool, next: Option<u64>) -> Routine {
    Routine { name: Some(name.into()), active, next }
}

fn lists_agents_with_the_next_run() {
    assert!(works(&std::process::id().to_string())); // samo sprawdzanie też działa
    let Tried { found, asked, .. } = attempt("whole", LONG);
    let agents = found.unwrap();
    assert_eq!(agents.iter().map(|agent| agent.name.as_deref().unwrap()).collect::<Vec<_>>(), ["Agent 1", "Agent 2", "Udaje opcję", "Agent 4"]);
    assert_eq!(agents[0].routines, [routine("Raport", true, Some(EIGHT)), routine("Porządki", false, None)]);
    assert_eq!(agents[1].routines, [routine("Raport", false, None)]);
    assert_eq!(agents.iter().map(|agent| agent.unsure).collect::<Vec<_>>(), [false, false, true, false], "udającego opcję nie pytamy, więc nie zna godzin");
    assert_eq!(asked, ["list", "routine list agent-1", "routine list agent-4"], "bez wstrzymanych i bez udającego opcję");
}

fn known_times_are_not_asked_for_again() {
    let known = attempt("whole", LONG).found.unwrap();
    assert_eq!(known.iter().map(|agent| agent.status).collect::<Vec<_>>(), [Some(Status::Working), Some(Status::Ready), None, Some(Status::Ready)]);
    let Tried { found, asked, .. } = attempt_knowing("next", &known, LONG);
    let agents = found.unwrap();
    assert_eq!(asked, ["list", "routine list agent-4"]);
    assert_eq!((agents[0].status, &agents[0].routines), (Some(Status::NeedsPerson), &known[0].routines));
    assert_eq!(agents[2].unsure, known[2].unsure);
}

fn asks_for_times_of_a_few_agents_only() {
    let Tried { found, asked, .. } = attempt("many", LONG);
    let agents = found.unwrap();
    assert_eq!((agents.len(), asked.len()), (22, 21));
    assert!(agents[19].routines[0].next.is_some() && !agents[19].unsure);
    assert!(agents[20].routines[0].next.is_none() && agents[20].unsure);
}

fn a_failed_question_about_times_keeps_the_list() {
    let agents = attempt("half", LONG).found.unwrap();
    assert_eq!((agents.len(), agents[0].routines[0].next, agents[3].routines[0].next), (4, None, Some(EIGHT)));
    assert!(agents[0].unsure && !agents[3].unsure);
}

fn tells_a_closed_program_from_a_strange_one() {
    for (role, trouble) in [("closed", Trouble::Closed), ("nobody", Trouble::NotAllowed), ("refusing", Trouble::Unclear), ("strange", Trouble::Unclear), ("changed", Trouble::Unclear)] {
        assert_eq!(attempt(role, LONG).found, Err(trouble), "{role}");
    }
}

fn ends_a_silent_program_with_its_children() {
    let Tried { found, took, .. } = attempt("silent", Duration::from_secs(3));
    assert_eq!(found, Err(Trouble::Silent));
    assert!(took < Duration::from_secs(8), "{took:?}");
}

fn all_questions_share_one_limit() {
    let Tried { found, took, asked } = attempt("slow", Duration::from_secs(3));
    assert_eq!((found.unwrap().len(), asked.len()), (4, 2));
    assert!(took < Duration::from_secs(8), "{took:?}");
}

fn a_long_answer_is_not_kept() {
    assert_eq!(attempt("long", LONG).found, Err(Trouble::Unclear));
}

fn a_program_that_does_not_start_is_silent() {
    assert_eq!(ask(Path::new(r"C:\nie-ma\node.exe"), Path::new(CLI), &[], LONG), Err(Trouble::Silent));
}
