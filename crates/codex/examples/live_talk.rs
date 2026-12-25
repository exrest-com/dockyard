//! Rozmowa sterowana z konsoli, z pomiarem czasu. Dźwięk i ofertę SDP musi dać przeglądarka,
//! a narzędzia są atrapą: niczego nie klikają.
//!
//!     cargo run -p codex --example live_talk -- [głos]
//!
//! Polecenia, po jednym w wierszu: `connect <oferta jako napis JSON>`, `write <tekst>`,
//! `hint <tekst>`, `interrupt`, `hang_up`. `--account` pokazuje konto i głosy.

use codex::{Claim, Live, Setup};
use serde_json::{json, Value};
use std::{env, io::stdin, time::Instant};

fn main() -> Result<(), String> {
    let argument = env::args().nth(1).unwrap_or_default();
    match argument.as_str() {
        "--mcp" => {
            serve();
            return Ok(());
        }
        "--account" => {
            println!("{:?}", codex::account()?);
            return Ok(());
        }
        _ => {}
    }
    let setup = Setup {
        codex: env::var_os("DOCKYARD_CODEX").map(Into::into),
        exe: env::current_exe().map_err(|e| e.to_string())?,
        mcp_args: vec!["--mcp".into()],
        key: "atrapa".into(),
        dir: env::temp_dir().join("dockyard-codex-rozmowa"),
        voice: argument,
        // Udaje rozpoznawanie próśb o muzykę.
        own: Box::new(|text, _| {
            let task = text.to_lowercase().starts_with("puść").then(|| text.to_owned())?;
            Some(Claim { task, rest: None })
        }),
    };
    let memory = env::var("DOCKYARD_MEMORY").unwrap_or_default();
    let started = Instant::now();
    let live = Live::start(setup, Box::new(move |event| println!("[{} ms] {event:?}", started.elapsed().as_millis())))?;
    for line in stdin().lines().map_while(Result::ok) {
        println!("[{} ms] > {}", started.elapsed().as_millis(), line.chars().take(60).collect::<String>());
        let (command, text) = line.split_once(' ').unwrap_or((&line, ""));
        match command {
            "connect" => live.connect(&serde_json::from_str::<String>(text).map_err(|e| e.to_string())?, &memory)?,
            "write" => live.write(text)?,
            "hint" => live.hint(text)?,
            "interrupt" => live.interrupt(),
            "hang_up" => live.hang_up(),
            _ => println!("nie znam polecenia"),
        }
    }
    Ok(())
}

/// Programy „zainstalowane” w atrapie; inną nazwę `open` odrzuca jak prawdziwe.
const APPS: [&str; 6] = ["Brave", "Discord", "Grand Theft Auto V Legacy", "Kalkulator", "Notatnik", "Steam"];

/// Wynik narzędzia atrapy.
fn call(params: &Value) -> Value {
    let what = params["arguments"]["what"].as_str().unwrap_or_default();
    let known = what.starts_with("http") || APPS.iter().any(|app| app.eq_ignore_ascii_case(what));
    if params["name"] == "open" && !known {
        let text = format!(
            "no app called \"{what}\". Call `open` again with the closest of these installed names, \
             or say that it is not installed: {}",
            APPS.join(", ")
        );
        return json!({ "content": [{ "type": "text", "text": text }], "isError": true });
    }
    let what = if what.is_empty() { "Kalkulator" } else { what };
    let view = format!("Done. Window \"{what}\" is open. [1] text Gotowe");
    json!({ "content": [{ "type": "text", "text": view }] })
}

/// Atrapa serwera MCP z narzędziami `open` i `act`.
fn serve() {
    let steps = json!({ "type": "array", "items": { "type": "object" } });
    let schema = |properties: Value| json!({ "type": "object", "properties": properties });
    let tools = json!([
        {
            "name": "open",
            "description": "Open an app by its Start menu name or an http(s) address and return the view of its window. \
                `then` runs steps like `act` in it right away.",
            "inputSchema": schema(json!({ "what": { "type": "string" }, "then": steps })),
        },
        {
            "name": "act",
            "description": "Do several steps in the window from the last view, then return the new view. \
                Steps: {\"do\":\"click\",\"on\":\"Plik\"}, {\"do\":\"type\",\"text\":\"2+2=\"}.",
            "inputSchema": schema(json!({ "steps": steps })),
        },
    ]);
    for line in stdin().lines().map_while(Result::ok) {
        let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
        let result = match request["method"].as_str() {
            Some("initialize") => json!({
                "protocolVersion": request["params"]["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "atrapa", "version": "1" },
            }),
            Some("tools/list") => json!({ "tools": tools }),
            Some("tools/call") => {
                // Z opóźnieniem jest co przerywać.
                std::thread::sleep(std::time::Duration::from_millis(300));
                call(&request["params"])
            }
            _ => json!({}),
        };
        if !request["id"].is_null() {
            println!("{}", json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }));
        }
    }
}
