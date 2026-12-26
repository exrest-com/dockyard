//! Zamknięcie Codexa: w tym wątku ma wyłącznie narzędzia Dockyard, bo tylko one pytają człowieka
//! o zgodę. Ustawienia użytkownika w `~/.codex` zostają nietknięte, przykrywamy je tylko u siebie.

use crate::{prompts, protocol::text, Setup};
use serde_json::{json, Map, Value};
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const KEY: &str = "DOCKYARD_AGENT_KEY";
/// Głos, gdy człowiek żadnego nie wybrał.
pub const VOICE: &str = "cove";
/// Dokładniejszy od `gpt-6.1-terra` i kończy zadanie szybciej (średnio 4,7 s zamiast 5,7 s);
/// pierwsze słowa i tak mówi model głosowy.
const MODEL: &str = "gpt-6.1-sol";
const EFFORT: &str = "low";

/// Jedyne funkcje, które zostają włączone; każda inna, także dodana w przyszłej wersji, jest wyłączana.
const KEEP: [&str; 11] = [
    "realtime_conversation",
    // Bez niego narzędzia nie działają. Uruchamia kod modelu bez plików, sieci i innych programów.
    "code_mode_host",
    "code_mode_interrupt",
    "instant_interrupt",
    "secret_auth_storage",
    "system_proxy_fallback",
    "unbounded_connection_retries",
    "enable_request_compression",
    "content_item_kinds",
    "api_key_model_discovery",
    "api_key_cyber_access_programs",
];

/// Funkcje działające poza wątkami, więc wyłączane już przy starcie. Nieznaną nazwę podaną przez
/// `-c` Codex pomija, a podaną przez `--disable` uznaje za błąd.
const OFF: [&str; 12] = [
    "plugins",
    "remote_plugin",
    "apps",
    "hooks",
    "shell_tool",
    "unified_exec",
    "multi_agent",
    "computer_use",
    "browser_use",
    "image_generation",
    "goals",
    "daemon_auto_start",
];

pub fn arguments() -> Vec<String> {
    let mut args = vec!["app-server".to_owned()];
    let off = OFF.map(|name| format!("features.{name}=false"));
    // Porzucony wątek trzymałby swój serwer MCP jeszcze przez pół godziny.
    for setting in off.into_iter().chain(["thread_unload_delay_secs=1".into()]) {
        args.extend(["-c".into(), setting]);
    }
    args
}

/// Włączone funkcje, których nie chcemy, z odpowiedzi `experimentalFeature/list`.
pub fn unwanted(list: &Value) -> Vec<String> {
    let all = list["data"].as_array().map(Vec::as_slice).unwrap_or_default();
    all.iter()
        .filter(|feature| feature["enabled"] == true && feature["stage"] != "removed")
        .map(|feature| text(&feature["name"]).to_owned())
        .filter(|name| !KEEP.contains(&name.as_str()))
        .collect()
}

/// Serwery MCP użytkownika z odpowiedzi `config/read`.
pub fn servers(config: &Value) -> Vec<String> {
    config["config"]["mcp_servers"].as_object().map(|all| all.keys().cloned().collect()).unwrap_or_default()
}

/// Nazwa naszego serwera: `dockyard`, chyba że użytkownik sam dodał taki do Codexa. Codex połączyłby
/// wtedy oba opisy w jeden.
pub fn our_name(servers: &[String]) -> String {
    let taken = |name: &String| servers.contains(name);
    let mut name = "dockyard".to_owned();
    while taken(&name) {
        name += "_live";
    }
    name
}

/// Parametry `thread/start`.
pub fn thread(setup: &Setup, name: &str, features: &[String], servers: &[String]) -> Value {
    let mut off: Map<String, Value> = features.iter().map(|name| (name.clone(), json!(false))).collect();
    off.extend(OFF.map(|name| (name.to_owned(), json!(false))));
    // Nasze narzędzia wprost, bez pisania kodu, który je woła; kod nie ma dostępu do żadnych.
    off.insert(
        "code_mode".into(),
        json!({
            "enabled": false,
            "direct_only_tool_namespaces": [format!("mcp__{name}")],
            "excluded_tool_namespaces": ["functions", "clock"],
        }),
    );

    let mut mcp: Map<String, Value> =
        servers.iter().map(|name| (name.clone(), json!({ "enabled": false }))).collect();
    mcp.insert(
        name.into(),
        json!({
            "command": setup.exe,
            "args": setup.mcp_args,
            "env_vars": [KEY], // wartość bierze ze środowiska procesu
            "default_tools_approval_mode": "approve", // o zgodę pyta sam Dockyard
            "tool_timeout_sec": 600, // i czeka przy tym na człowieka
        }),
    );

    json!({
        "ephemeral": true,
        "cwd": setup.dir,
        "model": MODEL,
        "modelProvider": "openai",
        "approvalPolicy": "never",
        "sandbox": "read-only",
        "environments": [], // żadnego komputera do dyspozycji, więc i powłoki, i plików
        "baseInstructions": prompts::helper(),
        "developerInstructions": "",
        "config": {
            "model_reasoning_effort": EFFORT,
            "web_search": "disabled",
            "features": off,
            "mcp_servers": mcp,
            "agents": { "enabled": false },
            "tools": { "experimental_request_user_input": { "enabled": false } },
            "skills": { "include_instructions": false, "bundled": { "enabled": false } },
            "memories": { "use_memories": false, "generate_memories": false },
            "notify": [],
            "project_doc_max_bytes": 0,
            "include_permissions_instructions": false,
            "include_apps_instructions": false,
            "include_environment_context": false,
            "include_collaboration_mode_instructions": false,
        },
    })
}

/// Parametry `thread/realtime/start`. Tylko wersja 3 przez WebRTC działa z kontem ChatGPT.
pub fn talk(thread: &str, voice: &str, offer: &str, memory: &str) -> Value {
    json!({
        "threadId": thread,
        "version": "v3",
        "outputModality": "audio",
        "transport": { "type": "webrtc", "sdp": offer },
        "voice": if voice.is_empty() { VOICE } else { voice },
        "prompt": prompts::voice(&now(), memory),
        "includeStartupContext": false,
        "clientManagedHandoffs": true, // wynik zadania podaje [`crate::session`], gdy już wie, że to nie odmowa
    })
}

/// Data i godzina tego komputera, np. `Thursday, 2026-12-24 08:15`.
fn now() -> String {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let time = unsafe { GetLocalTime() };
    let day = DAYS[usize::from(time.wDayOfWeek) % 7];
    let (year, month, date) = (time.wYear, time.wMonth, time.wDay);
    format!("{day}, {year}-{month:02}-{date:02} {:02}:{:02}", time.wHour, time.wMinute)
}

/// Zadanie w takiej postaci, w jakiej Codex dostaje je z rozmowy.
pub fn delegation(task: &str) -> String {
    let task = task.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<realtime_delegation>\n  <input>{task}</input>\n</realtime_delegation>")
}

/// Co wyszło z zamykania, według `mcpServerStatus/list` gotowego wątku.
#[derive(Debug, PartialEq)]
pub enum Tools {
    Ours,
    Missing,
    /// Serwer, którego miało nie być.
    Foreign(String),
}

pub fn check(status: &[Value], ours: &str) -> Tools {
    let armed = |server: &&Value| server["tools"].as_object().is_some_and(|tools| !tools.is_empty());
    let mut names = status.iter().filter(armed).map(|server| text(&server["name"]));
    let mut found = Tools::Missing;
    for name in &mut names {
        if name != ours {
            return Tools::Foreign(name.into());
        }
        found = Tools::Ours;
    }
    found
}

/// Czy to działanie poza narzędziami Dockyard. Nie powinno się zdarzyć; to ostatni bezpiecznik,
/// więc wymienia to, co wolno: rodzaj dodany w przyszłej wersji też kończy rozmowę.
pub fn forbidden(item: &Value, ours: &str) -> bool {
    match text(&item["type"]) {
        "mcpToolCall" => item["server"] != ours,
        // Same słowa i myśli modelu.
        "userMessage" | "agentMessage" | "reasoning" | "plan" | "contextCompaction" => false,
        // Bierne: wynik wywołania i czekanie. Samo `exec` nie ma narzędzi, plików ani sieci,
        // a wszystko, co coś robi, ma własny rodzaj i kończy rozmowę.
        "functionCallOutput" | "sleep" => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Setup {
        Setup {
            codex: None,
            exe: r"C:\Moje programy\Dockyard.exe".into(),
            mcp_args: vec!["--mcp".into()],
            key: "tajny-klucz".into(),
            dir: r"C:\pusty".into(),
            voice: String::new(),
            own: Box::new(|_, _| None),
        }
    }

    #[test]
    fn talk_starts_with_the_date_and_what_was_said() {
        let prompt = |memory| talk("w", "", "o", memory)["prompt"].as_str().unwrap().to_owned();
        let fresh = prompt("");
        assert!(fresh.starts_with("You are the voice") && fresh.contains("Always speak Polish,") && !fresh.contains('{') && fresh.contains("It is now "), "{fresh}");
        assert!(!fresh.contains("Earlier conversation"));
        let next = prompt("Owner: Puść Queen");
        assert!(next.contains("not new requests") && next.ends_with("Owner: Puść Queen"), "{next}");
    }

    #[test]
    fn turns_off_everything_it_does_not_know() {
        let feature = |name: &str, enabled, stage: &str| json!({ "name": name, "enabled": enabled, "stage": stage });
        let list = json!({ "data": [
            feature("shell_tool", true, "stable"),
            feature("code_mode_host", true, "stable"),
            feature("memories", false, "stable"),
            feature("steer", true, "removed"),
            feature("nowa_koparka", true, "beta"),
        ] });
        assert_eq!(unwanted(&list), ["shell_tool", "nowa_koparka"]);
        assert_eq!(unwanted(&json!({})), [""; 0]);
    }

    #[test]
    fn thread_has_only_our_server() {
        let foreign = ["node_repl".to_owned(), "openbot_github".to_owned()];
        let thread = thread(&setup(), "dockyard", &["nowa_koparka".into()], &foreign);
        let config = &thread["config"];
        for name in &foreign {
            assert_eq!(config["mcp_servers"][name], json!({ "enabled": false }));
        }
        let ours = &config["mcp_servers"]["dockyard"];
        assert_eq!(ours["command"], r"C:\Moje programy\Dockyard.exe");
        assert_eq!((&ours["args"], &ours["env_vars"]), (&json!(["--mcp"]), &json!([KEY])));
        for name in ["nowa_koparka", "shell_tool", "plugins"] {
            assert_eq!(config["features"][name], false, "{name}");
        }
        assert_eq!((&thread["sandbox"], &thread["environments"]), (&json!("read-only"), &json!([])));
        assert_eq!((&thread["approvalPolicy"], &thread["ephemeral"]), (&json!("never"), &json!(true)));
        assert!(!thread.to_string().contains("tajny-klucz"));
        assert!(!arguments().concat().contains("--disable"));
    }

    #[test]
    fn avoids_the_name_the_owner_took() {
        assert_eq!(our_name(&[]), "dockyard");
        let taken = servers(&json!({ "config": { "mcp_servers": { "dockyard": {}, "dockyard_live": {} } } }));
        assert_eq!(our_name(&taken), "dockyard_live_live");
        let name = our_name(&["dockyard".into()]);
        let thread = thread(&setup(), &name, &[], &["dockyard".into()]);
        assert_eq!(thread["config"]["mcp_servers"]["dockyard"]["enabled"], false);
        let direct = &thread["config"]["features"]["code_mode"]["direct_only_tool_namespaces"];
        assert_eq!(direct, &json!(["mcp__dockyard_live"]));
    }

    #[test]
    fn any_foreign_tool_is_noticed() {
        let server = |name: &str, tools: Value| json!({ "name": name, "tools": tools });
        let (ours, idle) = (server("dockyard", json!({ "act": {} })), server("node_repl", json!({})));
        assert_eq!(check(&[idle.clone(), ours.clone()], "dockyard"), Tools::Ours);
        assert_eq!(check(&[idle], "dockyard"), Tools::Missing);
        let armed = server("node_repl", json!({ "js": {} }));
        assert_eq!(check(&[ours, armed], "dockyard"), Tools::Foreign("node_repl".into()));

        assert!(!forbidden(&json!({ "type": "mcpToolCall", "server": "dockyard" }), "dockyard"));
        assert!(!forbidden(&json!({ "type": "agentMessage" }), "dockyard"));
        assert!(forbidden(&json!({ "type": "mcpToolCall", "server": "node_repl" }), "dockyard"));
        assert!(forbidden(&json!({ "type": "commandExecution" }), "dockyard"));
        for kind in ["userMessage", "reasoning", "plan", "contextCompaction"] {
            assert!(!forbidden(&json!({ "type": kind }), "dockyard"), "{kind}");
        }
        for unknown in [json!({ "type": "hookPrompt" }), json!({ "type": "coś nowego" }), json!({})] {
            assert!(forbidden(&unknown, "dockyard"), "{unknown}");
        }
        for passive in ["functionCallOutput", "sleep"] {
            assert!(!forbidden(&json!({ "type": passive }), "dockyard"), "{passive}");
        }
    }

    #[test]
    fn empty_voice_is_the_default_one() {
        assert_eq!(talk("w", "", "o", "")["voice"], VOICE);
        assert_eq!(talk("w", "sol", "o", "")["voice"], "sol");
    }
}
