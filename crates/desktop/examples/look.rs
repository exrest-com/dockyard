//! Wypisuje widok okna i czas odczytu: `cargo run -p desktop --example look -- [tytuł lub id] [szukany tekst]`.
//! Bez argumentów pokazuje okno na wierzchu, a `list` — wszystkie okna.

use agent_api::{Host, Toolbox};
use desktop::Desktop;
use serde_json::{json, Value};
use std::time::Instant;

struct Silent;

impl Host for Silent {
    fn step(&self, _: &str) {}
    fn stopped(&self) -> bool {
        false
    }
    fn confirm(&self, _: &str) -> bool {
        false
    }
}

fn main() -> windows::core::Result<()> {
    let desktop = Desktop::new()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (tool, input) = match args.first().map(String::as_str) {
        Some("list") => ("windows", json!({})),
        first => ("look", json!({ "window": first, "find": args.get(1) })),
    };
    // Pierwszy odczyt bywa wolniejszy, bo program dopiero uruchamia obsługę UI Automation.
    let mut times = Vec::new();
    let mut run = |input: &Value| {
        let start = Instant::now();
        let output = desktop.call(tool, input, &Silent);
        times.push(start.elapsed().as_millis());
        output
    };
    run(&input);
    let output = run(&input);
    println!("{}", output.text);
    println!("{} linii, {} znaków, czas [ms]: {times:?}", output.text.lines().count(), output.text.chars().count());
    Ok(())
}
