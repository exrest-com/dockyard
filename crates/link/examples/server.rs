//! Udawany Dockyard do testów: narzędzie `echo` oraz `wait`, które trwa do przerwania.
//! Wypisuje sekret, każdego klienta i koniec `wait`. Działa do zamknięcia stdin.

use agent_api::{Host, Output, Tool, Toolbox};
use serde_json::{json, Value};
use std::{io, sync::Arc, thread, time::Duration};

struct Fake;

impl Toolbox for Fake {
    fn tools(&self) -> Vec<Tool> {
        let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } } });
        let tool =
            |name| Tool { name, description: "Test", schema: schema.clone(), read_only: false };
        vec![tool("echo"), tool("wait")]
    }

    fn call(&self, name: &str, args: &Value, host: &dyn Host) -> Output {
        if name == "wait" {
            while !host.stopped() {
                thread::sleep(Duration::from_millis(1));
            }
            println!("przerwano");
        }
        Output::text(args["text"].as_str().unwrap_or_default())
    }
}

struct Nobody;

impl Host for Nobody {
    fn step(&self, _: &str) {}
    fn stopped(&self) -> bool {
        false
    }
    fn confirm(&self, _: &str) -> bool {
        false
    }
}

fn main() {
    let name = std::env::args().nth(1).expect("nazwa potoku");
    let open = |client: link::Client| -> Arc<dyn Host> {
        println!("klient {} {} {}", client.name, client.version, client.own);
        Arc::new(Nobody)
    };
    let server =
        link::serve(&name, Arc::new(Fake), Box::new(open), Box::new(|_| Ok(()))).expect("potok");
    println!("{}", server.key());
    let _ = io::read_to_string(io::stdin());
}
