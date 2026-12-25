//! Rozmowa z konsoli z pomiarem czasu. Narzędzia są atrapą: niczego nie klikają.
//!
//!     cargo run -p chat --example talk -- haiku low
//!
//! Polecenia: `/stop`, `/nowa`, `/model sonnet low`. Zmienna `DOCKYARD_CLAUDE` wskazuje inny program niż `claude`.

use chat::{Chat, Event, Setup};
use serde_json::{json, Value};
use std::{
    env,
    io::{stdin, stdout, Write},
    sync::{Arc, Mutex},
    time::Instant,
};

/// Pomiar bieżącego polecenia: początek i czas pierwszej reakcji.
#[derive(Default)]
struct Watch {
    since: Option<Instant>,
    first: Option<u128>,
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--mcp") {
        serve();
        return Ok(());
    }
    let argument = |at: usize, or: &str| args.get(at).cloned().unwrap_or(or.into());
    let setup = Setup {
        claude: env::var_os("DOCKYARD_CLAUDE").map(Into::into),
        account: None,
        exe: env::current_exe().map_err(|e| e.to_string())?,
        mcp_args: vec!["--mcp".into()],
        key: "atrapa".into(),
        dir: env::temp_dir().join("dockyard-chat"),
        model: argument(0, "haiku"),
        effort: argument(1, "low"),
    };

    let watch = Arc::new(Mutex::new(Watch::default()));
    let shared = watch.clone();
    let started = Instant::now();
    let chat = Chat::start(
        setup,
        Box::new(move |event| {
            let mut watch = shared.lock().unwrap();
            let since = watch.since.unwrap_or(started).elapsed().as_millis();
            match event {
                Event::Ready => println!("[gotowy po {} ms]", started.elapsed().as_millis()),
                Event::Text { delta } => {
                    watch.first.get_or_insert(since);
                    print!("{delta}");
                    let _ = stdout().flush();
                }
                Event::Tool { name, input } => {
                    watch.first.get_or_insert(since);
                    println!("\n[{since} ms] {name} {input}");
                }
                Event::Done { ms } => println!("\n[pierwsza reakcja {} ms, całość {ms} ms]", watch.first.unwrap_or(0)),
                Event::Error { message, login } => println!("\n[błąd, logowanie: {login}] {message}"),
                Event::Exit => println!("[proces zakończony]"),
            }
            let _ = stdout().flush();
        }),
    )?;

    for line in stdin().lines().map_while(Result::ok) {
        match line.split_whitespace().collect::<Vec<_>>()[..] {
            [] => {}
            ["/stop"] => chat.stop(),
            ["/nowa"] => chat.reset(),
            ["/model", model, effort] => chat.configure(model, effort),
            _ => {
                *watch.lock().unwrap() = Watch { since: Some(Instant::now()), first: None };
                chat.send(&line)?;
            }
        }
    }
    Ok(())
}

/// Atrapa serwera MCP z narzędziami `look` i `act`.
fn serve() {
    let schema = |properties: Value| json!({ "type": "object", "properties": properties });
    let steps = json!({ "steps": { "type": "array", "items": { "type": "object" } } });
    let tools = json!([
        { "name": "look", "description": "Lists numbered elements of the active window.", "inputSchema": schema(json!({})) },
        {
            "name": "act",
            "description": "Runs steps in order and returns the window afterwards. \
                Steps: {open: app}, {click: element}, {type: text}, {keys: 'ctrl+s'}.",
            "inputSchema": schema(steps),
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
            Some("tools/call") if request["params"]["name"] == "look" => reply("Pulpit. [1] Start, [2] Szukaj"),
            Some("tools/call") => reply("OK. Kalkulator. Wyświetlacz: 333,5"),
            _ => json!({}),
        };
        if !request["id"].is_null() {
            println!("{}", json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }));
        }
    }
}

fn reply(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }] })
}
