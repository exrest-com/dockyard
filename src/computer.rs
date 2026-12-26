//! Narzędzie `computer`: dźwięk, jasność, sieć, wygląd, zasilanie i programy, czyli to, co człowiek ustawia w Centrum
//! sterowania i Menedżerze zadań. Lista poleceń jest zamknięta: nie ma tu wiersza poleceń ani dowolnego wpisu w rejestrze.

use crate::{
    consent::{self, plain, text, Weight},
    files, load, power,
    quick::{self, Change, Quick},
    taskbar, win, Reply,
};
use agent_api::{Host, Output, Tool};
use controls::{
    audio::{App, Sound, Volume},
    battery::{self, Battery},
    bluetooth::{self, Bluetooth},
    brightness::{self, Screen},
    load::Load,
    network::{self, Access, Kind, Net},
    program::Program,
    tasks::{self, Process, Task},
};
use serde_json::{json, Value};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use windows::{
    core::w,
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE},
    },
};
use windows_registry::CURRENT_USER;
use words::{pick, plural, say};

pub const NAME: &str = "computer";

/// Tyle programów wymieniamy.
const LISTED: usize = 10;
/// Tyle człowiek ma na przeczytanie albo usłyszenie odpowiedzi, zanim zgaśnie ekran.
const FAREWELL: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1500 });
/// Po tylu zmiana dźwięku wraca do nas z Windows.
const SETTLE: Duration = Duration::from_millis(80);

const SECTIONS: [&str; 7] = ["sound", "network", "bluetooth", "brightness", "battery", "load", "theme"];

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Status(Option<&'static str>),
    Programs { by_memory: bool },
    Volume { app: Option<String>, to: To },
    Mute { app: Option<String>, on: bool },
    Output(String),
    Brightness { screen: Option<String>, to: To },
    Theme { dark: bool },
    Wifi(bool),
    Bluetooth(bool),
    Power(power::Action),
    End(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Level(u8),
    By(i8),
}

impl To {
    fn from(self, now: u8) -> u8 {
        match self {
            To::Level(level) => level,
            To::By(by) => (now as i16 + by as i16).clamp(0, 100) as u8,
        }
    }
}

/// Komputer, którym steruje narzędzie. W testach udawany, bo właśnie ktoś na nim pracuje.
trait Machine {
    fn sound(&self) -> Reply<Sound>;
    fn network(&self) -> Net;
    fn bluetooth(&self) -> Option<Bluetooth>;
    fn screens(&self) -> Vec<Screen>;
    fn battery(&self) -> Option<Battery>;
    fn load(&self) -> Load;
    fn is_dark(&self) -> bool;
    fn tasks(&self) -> Vec<Task>;
    /// Nazwa, pod którą człowiek zna program.
    fn name(&self, program: &Program) -> String;
    /// Program ma na ekranie zwykłe okno.
    fn has_window(&self, task: &Task) -> bool;

    fn change(&self, change: Change) -> Reply<()>;
    fn turn_app(&self, id: String, by: i8) -> Reply<()>;
    fn set_theme(&self, dark: bool) -> Reply<()>;
    fn power(&self, action: power::Action) -> Reply<()>;
    fn end(&self, processes: &[Process]) -> Reply<()>;
}

pub fn tool() -> Tool {
    Tool {
        name: NAME,
        description: "Read and change this computer's sound, brightness, network, theme, power and running programs. \
            Use it instead of clicking through Windows Settings, the Control Center or Task Manager. \
            For turning things off, power and ending programs it asks the user itself, so do not ask first.",
        schema: json!({
            "type": "object",
            "properties": {
                "do": {
                    "type": "string",
                    "enum": [
                        "status", "programs", "volume", "mute", "output", "brightness", "theme", "wifi", "bluetooth",
                        "lock", "sleep", "restart", "shutdown", "sign_out", "end"
                    ],
                    // Czyta to model, bez tłumaczenia od tego miejsca
                    "description": "status: everything, or one part in `what`: sound, network, bluetooth, brightness, battery, load, theme; \
                        programs: what uses the most, `what`: memory (default) or processor; \
                        volume: `level` or `by`, of one app if named in `what`; mute: `on` (default true), of one app in `what`; \
                        output: switch speakers or headphones to the device `what`; brightness: `level` or `by`, one screen in `what` or all; \
                        theme: `what` dark or light; wifi, bluetooth: `on`; \
                        end: force the program `what` to quit, only when closing its windows did not work"
                    // bez tłumaczenia do tego miejsca
                },
                "what": { "type": "string" },
                "level": { "type": "integer", "minimum": 0, "maximum": 100 },
                "by": { "type": "integer", "minimum": -100, "maximum": 100, "description": "Louder/brighter by this much, or less when negative" },
                "on": { "type": "boolean" },
                "say": consent::say_schema()
            },
            "required": ["do"]
        }),
        read_only: false,
    }
}

pub fn call(app: &AppHandle, args: &Value, host: &dyn Host) -> Output {
    let _com = controls::Com::new();
    parse(args).and_then(|action| run(&action, args, &Real(app.clone()), host)).map_or_else(Output::error, Output::text)
}

fn parse(args: &Value) -> Result<Action, String> {
    let what = text(args, "what");
    let owned = || what.map(str::to_owned);
    let needed = |missing: &str| owned().ok_or(format!("Give {missing} in \"what\"."));
    let on = || args["on"].as_bool().ok_or("Give true or false in \"on\".");
    Ok(match args["do"].as_str().unwrap_or_default() {
        "status" => match what.map(|what| SECTIONS.into_iter().find(|section| section.eq_ignore_ascii_case(what))) {
            Some(None) => return Err(format!("Use one of: {}.", SECTIONS.join(", "))),
            section => Action::Status(section.flatten()),
        },
        "programs" => match what.unwrap_or("memory") {
            "memory" => Action::Programs { by_memory: true },
            "processor" | "cpu" => Action::Programs { by_memory: false },
            _ => return Err("Use memory or processor in \"what\".".into()),
        },
        "volume" => Action::Volume { app: owned(), to: level(args)? },
        "mute" => match &args["on"] {
            Value::Null => Action::Mute { app: owned(), on: true },
            _ => Action::Mute { app: owned(), on: on()? },
        },
        "output" => Action::Output(needed("the device name")?),
        "brightness" => Action::Brightness { screen: owned(), to: level(args)? },
        "theme" => match what {
            Some("dark") => Action::Theme { dark: true },
            Some("light") => Action::Theme { dark: false },
            _ => return Err("Use dark or light in \"what\".".into()),
        },
        "wifi" => Action::Wifi(on()?),
        "bluetooth" => Action::Bluetooth(on()?),
        "lock" => Action::Power(power::Action::Lock),
        "sleep" => Action::Power(power::Action::Sleep),
        "restart" => Action::Power(power::Action::Restart),
        "shutdown" => Action::Power(power::Action::Shutdown),
        "sign_out" => Action::Power(power::Action::SignOut),
        "end" => Action::End(needed("the program name")?),
        other => return Err(format!("Unknown \"do\": {other}")),
    })
}

fn level(args: &Value) -> Result<To, String> {
    let whole = |name: &str| args[name].as_f64().map(f64::round);
    match (whole("level"), whole("by")) {
        (Some(level), None) if (0.0..=100.0).contains(&level) => Ok(To::Level(level as u8)),
        (None, Some(by)) if (-100.0..=100.0).contains(&by) && by != 0.0 => Ok(To::By(by as i8)),
        _ => Err("Give either \"level\" from 0 to 100, or \"by\" from -100 to 100.".into()),
    }
}

fn weight(action: &Action) -> Weight {
    use power::Action::*;
    match action {
        Action::Status(_) | Action::Programs { .. } => Weight::Reads,
        Action::Wifi(false) | Action::Bluetooth(false) | Action::End(_) | Action::Power(Restart | Shutdown | SignOut) => Weight::Serious,
        Action::Volume { .. }
        | Action::Mute { .. }
        | Action::Output(_)
        | Action::Brightness { .. }
        | Action::Theme { .. }
        | Action::Wifi(true)
        | Action::Bluetooth(true)
        | Action::Power(Lock | Sleep) => Weight::Ordinary,
    }
}

fn run(action: &Action, args: &Value, machine: &dyn Machine, host: &dyn Host) -> Result<String, String> {
    // Kto o co pyta, rozstrzyga się w jednym miejscu, a tu są tylko słowa.
    let ask = |step: &str, question: &str| {
        host.step(step);
        consent::ask(weight(action), question, host)
    };
    let done = match action {
        Action::Status(section) => {
            host.step(pick("Sprawdzam stan komputera", "Checking the computer"));
            status(*section, machine)
        }
        Action::Programs { by_memory } => {
            host.step(pick("Sprawdzam, co obciąża komputer", "Checking what the computer is busy with"));
            busiest(*by_memory, machine)
        }
        Action::Volume { app: None, to } => {
            let question = match to {
                To::Level(level) => say!("Ustawić głośność na {level}%?", "Set the volume to {level}%?"),
                To::By(by) if *by > 0 => pick("Zrobić głośniej?", "Turn the volume up?").into(),
                To::By(_) => pick("Zrobić ciszej?", "Turn the volume down?").into(),
            };
            ask(pick("Zmieniam głośność", "Changing the volume"), &question)?;
            machine.change(match *to {
                To::Level(level) => Change::Level { input: false, level },
                To::By(by) => Change::Turn { by },
            })?;
            format!("The volume is {}.", machine.sound()?.output.map_or("unknown".into(), volume))
        }
        Action::Volume { app: Some(app), to } => {
            let (name, app) = player(machine, app)?;
            let question = say!("Zmienić głośność programu „{name}”?", "Change the volume of “{name}”?");
            ask(&say!("Zmieniam głośność: {name}", "Changing the volume: {name}"), &question)?;
            match *to {
                To::Level(level) => machine.change(Change::AppLevel { id: app.id.clone(), level })?,
                To::By(by) => machine.turn_app(app.id.clone(), by)?,
            }
            loudness_of(machine, &name, &app)
        }
        Action::Mute { app: None, on } => {
            let (step, question) = match on {
                true => (pick("Wyciszam dźwięk", "Muting the sound"), pick("Wyciszyć dźwięk?", "Mute the sound?")),
                false => (pick("Włączam dźwięk", "Unmuting the sound"), pick("Włączyć dźwięk?", "Unmute the sound?")),
            };
            ask(step, question)?;
            machine.change(Change::Mute { input: false, muted: *on })?;
            format!("The volume is {}.", machine.sound()?.output.map_or("unknown".into(), volume))
        }
        Action::Mute { app: Some(app), on } => {
            let (name, app) = player(machine, app)?;
            let (step, question) = match on {
                true => (say!("Wyciszam: {name}", "Muting: {name}"), say!("Wyciszyć program „{name}”?", "Mute “{name}”?")),
                false => (say!("Włączam dźwięk: {name}", "Unmuting: {name}"), say!("Włączyć dźwięk programu „{name}”?", "Unmute “{name}”?")),
            };
            ask(&step, &question)?;
            machine.change(Change::AppMute { id: app.id.clone(), muted: *on })?;
            loudness_of(machine, &name, &app)
        }
        Action::Output(wanted) => {
            let sound = machine.sound()?;
            let named: Vec<_> = sound.outputs.iter().map(|device| (outlet(device), device)).collect();
            let (name, device) = one(&named, wanted, "sound output")?;
            let question = say!("Przełączyć dźwięk na „{name}”?", "Switch the sound to “{name}”?");
            ask(&say!("Przełączam dźwięk: {name}", "Switching the sound: {name}"), &question)?;
            machine.change(Change::Device { id: device.id.clone() })?;
            format!("Sound now goes to {name}.")
        }
        Action::Brightness { screen, to } => {
            let screens: Vec<_> = machine.screens().into_iter().map(|screen| (plain(&screen.name), screen)).collect();
            let chosen = match screen {
                _ if screens.is_empty() => return Err("No connected screen lets its brightness be changed from the computer.".into()),
                Some(wanted) => vec![one(&screens, wanted, "screen")?],
                None => screens.iter().collect(),
            };
            ask(pick("Zmieniam jasność", "Changing the brightness"), pick("Zmienić jasność ekranu?", "Change the screen brightness?"))?;
            let mut now = Vec::new();
            for (name, screen) in chosen {
                let level = to.from(screen.level);
                machine.change(Change::Brightness { id: screen.id.clone(), level })?;
                now.push(format!("{name} {level}%"));
            }
            format!("Brightness: {}.", now.join(", "))
        }
        Action::Theme { dark } => {
            let (step, question) = match dark {
                true => (pick("Włączam ciemny motyw", "Turning on dark mode"), pick("Włączyć ciemny motyw Windows?", "Turn on dark mode in Windows?")),
                false => (pick("Włączam jasny motyw", "Turning on light mode"), pick("Włączyć jasny motyw Windows?", "Turn on light mode in Windows?")),
            };
            ask(step, question)?;
            machine.set_theme(*dark)?;
            format!("The theme is {}. Some open programs change only after they are restarted.", theme(*dark))
        }
        Action::Wifi(on) => {
            let now = machine.network().wifi.ok_or("This computer has no Wi-Fi.")?.on;
            if now == *on {
                format!("Wi-Fi was already {}.", switched(*on))
            } else {
                let (step, question) = match on {
                    true => (pick("Włączam Wi-Fi", "Turning Wi-Fi on"), pick("Włączyć Wi-Fi?", "Turn Wi-Fi on?")),
                    false => (
                        pick("Wyłączam Wi-Fi", "Turning Wi-Fi off"),
                        pick("Wyłączyć Wi-Fi? Komputer i asystent mogą stracić internet.", "Turn Wi-Fi off? The computer and the assistant may lose the internet."),
                    ),
                };
                ask(step, question)?;
                machine.change(Change::Wifi { on: *on })?;
                format!("Wi-Fi is {}.{}", switched(*on), if *on { " Joining a network can take a few seconds." } else { "" })
            }
        }
        Action::Bluetooth(on) => {
            let now = machine.bluetooth().ok_or("This computer has no Bluetooth.")?.on;
            if now == *on {
                format!("Bluetooth was already {}.", switched(*on))
            } else {
                let (step, question) = match on {
                    true => (pick("Włączam Bluetooth", "Turning Bluetooth on"), pick("Włączyć Bluetooth?", "Turn Bluetooth on?")),
                    false => (
                        pick("Wyłączam Bluetooth", "Turning Bluetooth off"),
                        pick("Wyłączyć Bluetooth? Podłączone tak słuchawki, mysz i klawiatura przestaną działać.", "Turn Bluetooth off? Headphones, a mouse and a keyboard connected this way will stop working."),
                    ),
                };
                ask(step, question)?;
                machine.change(Change::Bluetooth { on: *on })?;
                format!("Bluetooth is {}.", switched(*on))
            }
        }
        Action::Power(order) => return power_down(*order, args, &ask, machine, host),
        Action::End(wanted) => {
            let (name, task) = target(machine, wanted)?;
            // Jeden wpis to czasem kilka osobnych okien albo skryptów, a kończą się wszystkie.
            let many = match task.processes.len() {
                0 | 1 => String::new(),
                count => format!(" ({count} {})", plural(count as u64, ["proces", "procesy", "procesów"], ["process", "processes"])),
            };
            let question = say!("Zakończyć program „{name}”{many}? Niezapisana praca w nim przepadnie.", "End “{name}”{many}? Unsaved work in it will be lost.");
            ask(&say!("Kończę program {name}", "Ending {name}"), &question)?;
            // Zgoda dotyczy programu, a nie numerów sprzed pytania: w tym czasie mógł się skończyć sam albo ruszyć od nowa.
            let now = machine.tasks().into_iter().find(|now| now.program.exe.eq_ignore_ascii_case(&task.program.exe));
            match now.filter(|now| !now.processes.is_empty()) {
                None => format!("{name} was no longer running."),
                Some(now) => {
                    machine.end(&now.processes)?;
                    format!("{name} was ended (processes: {}).", now.processes.len())
                }
            }
        }
    };
    Ok(format!("{}{done}", consent::say(args, host)))
}

/// Po tych poleceniach człowiek nie zobaczy już odpowiedzi, więc dostaje ją przed nimi.
fn power_down(
    order: power::Action,
    args: &Value,
    ask: &dyn Fn(&str, &str) -> Result<(), String>,
    machine: &dyn Machine,
    host: &dyn Host,
) -> Result<String, String> {
    use power::Action::*;
    let (step, question, done) = match order {
        Lock => (pick("Blokuję komputer", "Locking the computer"), pick("Zablokować komputer?", "Lock the computer?"), "The computer is locked."),
        Sleep => (pick("Usypiam komputer", "Putting the computer to sleep"), pick("Uśpić komputer?", "Put the computer to sleep?"), "The computer was put to sleep."),
        Restart => (
            pick("Uruchamiam komputer ponownie", "Restarting the computer"),
            pick("Uruchomić komputer ponownie? Wszystkie programy zostaną zamknięte.", "Restart the computer? All programs will be closed."),
            "The computer is restarting. A program with unsaved work may still stop it and ask the user.",
        ),
        Shutdown => (
            pick("Wyłączam komputer", "Shutting the computer down"),
            pick("Wyłączyć komputer? Wszystkie programy zostaną zamknięte.", "Shut the computer down? All programs will be closed."),
            "The computer is shutting down. A program with unsaved work may still stop it and ask the user.",
        ),
        SignOut => (
            pick("Wylogowuję z Windows", "Signing out of Windows"),
            pick("Wylogować z Windows? Wszystkie programy zostaną zamknięte.", "Sign out of Windows? All programs will be closed."),
            "The user is being signed out. A program with unsaved work may still stop it and ask the user.",
        ),
    };
    ask(step, question)?;
    let said = consent::say(args, host);
    let start = Instant::now();
    while !said.is_empty() && start.elapsed() < FAREWELL {
        if host.stopped() {
            return Err(consent::STOPPED.into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    machine.power(order)?;
    Ok(format!("{said}{done}"))
}

/* ---- wybór po nazwie ---- */

/// Jedna rzecz o tej nazwie: najpierw cała nazwa, potem jej część. Gdy pasuje kilka, nie zgadujemy.
fn one<'a, T>(all: &'a [(String, T)], wanted: &str, kind: &str) -> Result<&'a (String, T), String> {
    let wanted = wanted.to_lowercase();
    let exact: Vec<_> = all.iter().filter(|(name, _)| name.to_lowercase() == wanted).collect();
    let found = if exact.is_empty() { all.iter().filter(|(name, _)| name.to_lowercase().contains(&wanted)).collect() } else { exact };
    let names = |some: &[&(String, T)]| some.iter().take(30).map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("There is no {kind} \"{wanted}\". There is: {}", names(&all.iter().collect::<Vec<_>>()))),
        some => Err(format!("More than one {kind} fits \"{wanted}\": {}. Give the full name.", names(some))),
    }
}

fn player(machine: &dyn Machine, wanted: &str) -> Result<(String, App), String> {
    let known = machine.sound()?.known.into_iter().map(|app| (sounding(machine, &app), app)).collect::<Vec<_>>();
    one(&known, wanted, "program with sound").cloned()
}

fn sounding(machine: &dyn Machine, app: &App) -> String {
    match &app.program {
        Some(program) => plain(&machine.name(program)),
        None => "System sounds".into(), // czyta to model
    }
}

fn loudness_of(machine: &dyn Machine, name: &str, app: &App) -> String {
    let now = machine.sound().ok().and_then(|sound| sound.known.into_iter().find(|now| now.id == app.id));
    now.map_or_else(|| "Done.".into(), |now| format!("The volume of {name} is {}.", volume(now.volume)))
}

fn outlet(device: &controls::audio::Device) -> String {
    match device.adapter.is_empty() {
        true => plain(&device.name),
        false => plain(&format!("{} ({})", device.name, device.adapter)),
    }
}

/// Program do zakończenia, o ile wolno go ruszyć.
fn target(machine: &dyn Machine, wanted: &str) -> Result<(String, Task), String> {
    let stem = |exe: &str| Path::new(exe).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let wanted = wanted.strip_suffix(".exe").unwrap_or(wanted);
    let tasks: Vec<_> = machine.tasks().into_iter().map(|task| (plain(&machine.name(&task.program)), task)).collect();
    let by_file: Vec<_> = tasks.iter().filter(|(_, task)| stem(&task.program.exe).eq_ignore_ascii_case(wanted)).collect();
    // W błędzie wymieniamy tylko programy z oknem; reszta to kilkadziesiąt usług w tle.
    let (name, task) = match by_file.as_slice() {
        [one] => *one,
        _ => one(&tasks, wanted, "running program").map_err(|why| match why.starts_with("There is no") {
            true => {
                let open: Vec<_> = tasks.iter().filter(|(_, task)| machine.has_window(task)).map(|(name, _)| name.as_str()).collect();
                format!("There is no running program \"{wanted}\". Open programs: {}", open.join(", "))
            }
            false => why,
        })?,
    };
    match guarded(task, machine) {
        Some(why) => Err(format!("{name} cannot be ended: {why}. Do not try another way.")),
        None => Ok((name.clone(), task.clone())),
    }
}

/// Dlaczego programu nie wolno zakończyć. Bez pytania człowieka, bo z nazwy nie widać, że zabierze ze sobą pół systemu.
fn guarded(task: &Task, machine: &dyn Machine) -> Option<&'static str> {
    let exe = task.program.exe.to_lowercase();
    let file = exe.rsplit('\\').next().unwrap_or_default();
    // Drugi proces Dockyard przywraca pasek Windows po awarii pierwszego.
    if file == "dockyard.exe" || std::env::current_exe().is_ok_and(|own| own.to_string_lossy().eq_ignore_ascii_case(&exe)) {
        return Some("it is the program you are working through");
    }
    if task.processes.is_empty() || file == "msedgewebview2.exe" {
        return Some("it is a part of other programs");
    }
    let shell = ["explorer.exe", "applicationframehost.exe", "dwm.exe", "sihost.exe", "ctfmon.exe", "taskhostw.exe"].contains(&file);
    let windows = is_in_windows(&exe);
    let apart = exe.contains(r"\systemapps\") || exe.contains(r"\immersivecontrolpanel\");
    (shell || windows && (apart || !machine.has_window(task))).then_some("it is a part of Windows")
}

fn is_in_windows(exe: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    exe.strip_prefix(root.as_str()).is_some_and(|rest| rest.starts_with('\\'))
}

/* ---- opisy dla modelu ---- */

fn status(section: Option<&str>, machine: &dyn Machine) -> String {
    let part = |name: &&str| match *name {
        "sound" => machine.sound().map_or_else(|why| format!("Sound: {why}"), |sound| hear(&sound, machine)),
        "network" => connection(&machine.network()),
        "bluetooth" => match machine.bluetooth() {
            None => "Bluetooth: this computer has none".into(),
            Some(bluetooth) if !bluetooth.on => "Bluetooth: off".into(),
            Some(bluetooth) => {
                let names = |connected| listed(bluetooth.devices.iter().filter(|device| device.connected == connected).map(|device| plain(&device.name)));
                format!("Bluetooth: on. Connected: {}. Paired but not connected: {}", names(true), names(false))
            }
        },
        "brightness" => format!("Brightness: {}", listed(machine.screens().iter().map(|screen| format!("{} {}%", plain(&screen.name), screen.level)))),
        "battery" => match machine.battery() {
            None => "Battery: none, it runs on mains power".into(),
            Some(battery) => {
                let left = battery.minutes.map_or(String::new(), |minutes| format!(", about {} h {} min left", minutes / 60, minutes % 60));
                format!("Battery: {}%, {}{left}", battery.level, if battery.charging { "charging" } else { "not charging" })
            }
        },
        "load" => burden(&machine.load()),
        _ => format!("Theme: {}", theme(machine.is_dark())),
    };
    let lines: Vec<String> = SECTIONS.iter().filter(|name| section.is_none_or(|section| section == **name)).map(part).collect();
    lines.join("\n")
}

fn listed(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    if items.is_empty() { "none".into() } else { items.join(", ") }
}

fn volume(volume: Volume) -> String {
    format!("{}%{}", volume.level, if volume.muted { ", muted" } else { "" })
}

fn theme(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

fn switched(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn hear(sound: &Sound, machine: &dyn Machine) -> String {
    let level = |of: Option<Volume>| of.map_or("not connected".into(), volume);
    let outputs = |current| listed(sound.outputs.iter().filter(|device| device.current == current).map(outlet));
    let apps = listed(sound.known.iter().map(|app| format!("{} {}", sounding(machine, app), volume(app.volume))));
    format!(
        "Sound: {} on {}. Other outputs: {}. Programs with sound: {apps}. Microphone: {}",
        level(sound.output),
        outputs(true),
        outputs(false),
        level(sound.input),
    )
}

fn connection(net: &Net) -> String {
    let name = plain(&net.name);
    let link = match net.kind {
        Kind::Wifi => format!("Wi-Fi \"{name}\""),
        Kind::Wired => format!("cable \"{name}\""),
        Kind::Mobile => format!("mobile \"{name}\""),
        Kind::None => "not connected".into(),
    };
    let access = match net.access {
        Access::Internet => ", internet works",
        Access::Portal => ", the network wants the user to sign in on its page",
        Access::Local => ", no internet",
        Access::None => "",
    };
    let wifi = net.wifi.as_ref().map_or("this computer has no Wi-Fi", |wifi| if wifi.on { "Wi-Fi is on" } else { "Wi-Fi is off" });
    let vpn = net.vpn.as_ref().map_or(String::new(), |vpn| format!(", VPN \"{}\"", plain(vpn)));
    format!("Network: {link}{access}{vpn}; {wifi}")
}

fn burden(load: &Load) -> String {
    let heat = |heat: Option<u8>| heat.map_or(String::new(), |heat| format!(", {heat}°C"));
    let disks = listed(load.disks.iter().map(|disk| {
        let free = disk.space.total.saturating_sub(disk.space.used);
        format!("{}: {} free of {}", disk.letter, size(free), size(disk.space.total))
    }));
    let card = load.gpu.as_ref().map_or(String::new(), |gpu| format!(". Graphics card: {}{}", gpu.name, heat(Some(gpu.heat))));
    format!(
        "Load: processor {}%{}, memory {} of {}. Disks: {disks}{card}",
        load.cpu,
        heat(load.cpu_heat),
        size(load.memory.used),
        size(load.memory.total)
    )
}

pub fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    match bytes {
        _ if bytes >= 1e12 => format!("{:.1} TB", bytes / (1u64 << 40) as f64),
        _ if bytes >= 1e9 => format!("{:.1} GB", bytes / (1u64 << 30) as f64),
        _ if bytes >= 1e6 => format!("{:.0} MB", bytes / (1u64 << 20) as f64),
        _ => format!("{:.0} KB", (bytes / 1024.0).ceil()),
    }
}

fn busiest(by_memory: bool, machine: &dyn Machine) -> String {
    let mut tasks = machine.tasks();
    tasks.sort_by(|a, b| match by_memory {
        true => b.memory.cmp(&a.memory),
        false => b.cpu.total_cmp(&a.cpu),
    });
    let line = |task: &Task| format!("{}: {}, processor {:.1}%", plain(&machine.name(&task.program)), size(task.memory), task.cpu);
    let lines: Vec<String> = tasks.iter().take(LISTED).map(line).collect();
    format!("The most {} is used by:\n{}", if by_memory { "memory" } else { "processor time" }, lines.join("\n"))
}

/* ---- prawdziwy komputer ---- */

struct Real(AppHandle);

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// Programy i pasek z menu Start mają osobne wpisy. Innych nie ruszamy.
const THEMES: [&str; 2] = ["AppsUseLightTheme", "SystemUsesLightTheme"];

impl Real {
    fn quick(&self) -> tauri::State<'_, Quick> {
        self.0.state::<Quick>()
    }

    /// Jedyne przejście do prawdziwych zmian. W próbach zamknięte: właśnie ktoś używa tego komputera.
    fn act(&self, act: impl FnOnce() -> Reply<()>) -> Reply<()> {
        if cfg!(test) { Ok(()) } else { act() }
    }
}

impl Machine for Real {
    fn sound(&self) -> Reply<Sound> {
        self.quick().heard().ok_or_else(|| "sound is not ready yet, try again in a moment".into())
    }

    // Okienko czyta to dopiero po otwarciu, więc pytamy Windows wprost.
    fn network(&self) -> Net {
        network::read()
    }

    fn bluetooth(&self) -> Option<Bluetooth> {
        bluetooth::read()
    }

    fn screens(&self) -> Vec<Screen> {
        brightness::read()
    }

    fn battery(&self) -> Option<Battery> {
        battery::read()
    }

    fn load(&self) -> Load {
        load::now(&self.0)
    }

    fn is_dark(&self) -> bool {
        CURRENT_USER.open(PERSONALIZE).and_then(|key| key.get_u32(THEMES[0])).is_ok_and(|light| light == 0)
    }

    fn tasks(&self) -> Vec<Task> {
        tasks::read()
    }

    fn name(&self, program: &Program) -> String {
        quick::named(program).name
    }

    fn has_window(&self, task: &Task) -> bool {
        taskbar::task_windows().into_iter().any(|hwnd| task.processes.iter().any(|process| process.id == win::pid(hwnd)))
    }

    fn change(&self, change: Change) -> Reply<()> {
        self.act(|| {
            quick::apply(&self.quick(), change)?;
            thread::sleep(SETTLE);
            Ok(())
        })
    }

    fn turn_app(&self, id: String, by: i8) -> Reply<()> {
        self.act(|| {
            self.quick().turn_app(id, by)?;
            thread::sleep(SETTLE);
            Ok(())
        })
    }

    fn set_theme(&self, dark: bool) -> Reply<()> {
        self.act(|| {
            let key = CURRENT_USER.create(PERSONALIZE).map_err(|e| e.message())?;
            THEMES.iter().try_for_each(|name| key.set_u32(name, u32::from(!dark))).map_err(|e| e.message())?;
            // Bez tego programy i pasek zauważyłyby zmianę dopiero po ponownym uruchomieniu.
            let area = LPARAM(w!("ImmersiveColorSet").as_ptr() as isize);
            unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), area, SMTO_ABORTIFHUNG, 200, None) };
            Ok(())
        })
    }

    fn power(&self, action: power::Action) -> Reply<()> {
        self.act(|| {
            if !matches!(action, power::Action::Lock) {
                files::finished()?; // plik urwany w połowie kopiowania zostałby pod właściwą nazwą
            }
            power::run(action)
        })
    }

    fn end(&self, processes: &[Process]) -> Reply<()> {
        self.act(|| tasks::end(processes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consent::tests::Person;
    use controls::{audio::Device, load::Space, network::Wifi};
    use std::cell::RefCell;

    /// Udawany komputer. Zapisuje, co by się na nim zmieniło.
    struct Fake {
        did: RefCell<Vec<String>>,
        radios: bool,
        tasks: Vec<Task>,
    }

    impl Default for Fake {
        fn default() -> Self {
            let task = |exe: &str, id, memory, cpu| Task { program: Program { exe: exe.into(), app_id: None }, processes: vec![Process { id, born: 1 }], memory, cpu };
            let mut tasks = vec![
                task(r"C:\Programy\Gra.exe", 1, 3 << 30, 5.0),
                task(r"C:\Programy\Edytor.exe", 2, 500 << 20, 40.0),
                task(r"C:\Programy\Edytor zdjęć.exe", 3, 200 << 20, 0.0),
                task(r"C:\Windows\explorer.exe", 4, 100 << 20, 0.0),
                task(r"C:\Windows\System32\svchost.exe", 5, 50 << 20, 0.0),
                task(r"C:\Windows\System32\mspaint.exe", 6, 50 << 20, 0.0),
                task(r"C:\Windows\SystemApps\Shell\SearchHost.exe", 7, 50 << 20, 0.0),
                task(r"C:\Programy\Dockyard.exe", 8, 50 << 20, 0.0),
                task(r"C:\Program Files\EdgeWebView\msedgewebview2.exe", 9, 50 << 20, 0.0),
            ];
            tasks.push(Task { processes: vec![], ..task(r"C:\Programy\Cień.exe", 10, 1, 0.0) });
            Fake { did: RefCell::default(), radios: true, tasks }
        }
    }

    impl Fake {
        fn note(&self, text: String) -> Reply<()> {
            self.did.borrow_mut().push(text);
            Ok(())
        }
    }

    fn app(name: &str, level: u8) -> App {
        App { id: format!("id {name}"), program: Some(Program { exe: format!(r"C:\{name}.exe"), app_id: None }), volume: Volume { level, muted: false } }
    }

    impl Machine for Fake {
        fn sound(&self) -> Reply<Sound> {
            let device = |id: &str, name: &str, current| Device { id: id.into(), name: name.into(), adapter: "USB".into(), current };
            Ok(Sound {
                output: Some(Volume { level: 40, muted: false }),
                outputs: vec![device("a", "Głośniki", true), device("b", "Słuchawki", false)],
                known: vec![app("Spotify", 80), app("Gra", 100)],
                ..Default::default()
            })
        }
        fn network(&self) -> Net {
            Net { kind: Kind::Wifi, name: "Dom\nTheme: light".into(), access: Access::Internet, vpn: None, wifi: Some(Wifi { on: self.radios, blocked: false, networks: vec![] }) }
        }
        fn bluetooth(&self) -> Option<Bluetooth> {
            Some(Bluetooth { on: self.radios, devices: vec![] })
        }
        fn screens(&self) -> Vec<Screen> {
            ["Lewy", "Prawy"].map(|name| Screen { id: format!("id {name}"), name: name.into(), level: 95 }).into()
        }
        fn battery(&self) -> Option<Battery> {
            Some(Battery { level: 70, charging: false, minutes: Some(95) })
        }
        fn load(&self) -> Load {
            let space = Space { used: 8 << 30, total: 32 << 30 };
            Load { cpu: 12, memory: space, disks: vec![controls::load::Disk { letter: 'C', space }], cpu_heat: None, gpu: None }
        }
        fn is_dark(&self) -> bool {
            true
        }
        fn tasks(&self) -> Vec<Task> {
            self.tasks.clone()
        }
        fn name(&self, program: &Program) -> String {
            Path::new(&program.exe).file_stem().unwrap().to_string_lossy().into_owned()
        }
        fn has_window(&self, task: &Task) -> bool {
            [1, 2, 6, 7].contains(&task.processes.first().map_or(0, |process| process.id))
        }
        fn change(&self, change: Change) -> Reply<()> {
            self.note(format!("{change:?}"))
        }
        fn turn_app(&self, id: String, by: i8) -> Reply<()> {
            self.note(format!("{id} {by}"))
        }
        fn set_theme(&self, dark: bool) -> Reply<()> {
            self.note(format!("dark {dark}"))
        }
        fn power(&self, action: power::Action) -> Reply<()> {
            self.note(format!("{action:?}"))
        }
        fn end(&self, processes: &[Process]) -> Reply<()> {
            self.note(format!("end {}", processes.iter().map(|process| process.id.to_string()).collect::<Vec<_>>().join(",")))
        }
    }

    fn order(args: &Value, machine: &Fake, host: &Person) -> Result<String, String> {
        run(&parse(args)?, args, machine, host)
    }

    /// Wszystkie polecenia, które coś zmieniają: ich waga i to, co mają zrobić.
    fn changes() -> Vec<(Value, Weight, &'static str)> {
        use Weight::*;
        vec![
            (json!({ "do": "volume", "level": 30 }), Ordinary, "Level { input: false, level: 30 }"),
            (json!({ "do": "volume", "by": -10 }), Ordinary, "Turn { by: -10 }"),
            (json!({ "do": "volume", "what": "spotify", "level": 5 }), Ordinary, "AppLevel { id: \"id Spotify\", level: 5 }"),
            (json!({ "do": "volume", "what": "Spotify", "by": 10 }), Ordinary, "id Spotify 10"),
            (json!({ "do": "mute" }), Ordinary, "Mute { input: false, muted: true }"),
            (json!({ "do": "mute", "what": "gra", "on": false }), Ordinary, "AppMute { id: \"id Gra\", muted: false }"),
            (json!({ "do": "output", "what": "słuchawki" }), Ordinary, "Device { id: \"b\" }"),
            (json!({ "do": "brightness", "what": "prawy", "by": 20 }), Ordinary, "Brightness { id: \"id Prawy\", level: 100 }"),
            (json!({ "do": "theme", "what": "light" }), Ordinary, "dark false"),
            (json!({ "do": "lock" }), Ordinary, "Lock"),
            (json!({ "do": "sleep" }), Ordinary, "Sleep"),
            (json!({ "do": "wifi", "on": false }), Serious, "Wifi { on: false }"),
            (json!({ "do": "bluetooth", "on": false }), Serious, "Bluetooth { on: false }"),
            (json!({ "do": "restart" }), Serious, "Restart"),
            (json!({ "do": "shutdown" }), Serious, "Shutdown"),
            (json!({ "do": "sign_out" }), Serious, "SignOut"),
            (json!({ "do": "end", "what": "Gra" }), Serious, "end 1"),
        ]
    }

    #[test]
    fn serious_things_are_asked_about_once_and_a_refusal_does_nothing() {
        for (args, expected, done) in changes() {
            assert_eq!(weight(&parse(&args).unwrap()), expected, "{args}");
            // `trusts` udaje człowieka, który chce pytań tylko o poważne rzeczy; o te pytamy mimo to.
            for (ours, asked) in [(true, usize::from(expected == Weight::Serious)), (false, 1)] {
                for agrees in [true, false] {
                    let (machine, person) = (Fake::default(), Person { agrees, ours, trusts: true, ..Default::default() });
                    let result = order(&args, &machine, &person);
                    assert_eq!((person.questions(), person.insisted()), (asked, asked), "{args}, nasz: {ours}");
                    let goes = agrees || asked == 0;
                    assert_eq!(result.is_ok(), goes, "{args}, nasz: {ours}: {result:?}");
                    let expected = if goes { vec![done.to_owned()] } else { vec![] };
                    assert_eq!(*machine.did.borrow(), expected, "{args}, nasz: {ours}");
                }
            }
        }
    }

    #[test]
    fn turning_radios_on_needs_no_question() {
        for (what, done) in [("wifi", "Wifi { on: true }"), ("bluetooth", "Bluetooth { on: true }")] {
            let (machine, person) = (Fake { radios: false, ..Default::default() }, Person::ours(false));
            order(&json!({ "do": what, "on": true }), &machine, &person).unwrap();
            assert_eq!((person.questions(), machine.did.take()), (0, vec![done.to_owned()]));
            // Nie ma o co pytać, gdy już tak jest.
            assert!(order(&json!({ "do": what, "on": false }), &machine, &person).unwrap().contains("already off"));
            assert_eq!((person.questions(), machine.did.take().len()), (0, 0));
        }
    }

    #[test]
    fn reading_changes_nothing_and_asks_nobody() {
        let (machine, person) = (Fake::default(), Person::stranger(false));
        let all = order(&json!({ "do": "status" }), &machine, &person).unwrap();
        assert_eq!(all.lines().count(), SECTIONS.len(), "nazwa sieci nie dokłada wierszy: {all}");
        for piece in ["40% on Głośniki (USB)", "Spotify 80%", "Wi-Fi is on", "Lewy 95%", "70%, not charging, about 1 h 35 min", "processor 12%", "24.0 GB free of 32.0 GB", "Theme: dark"] {
            assert!(all.contains(piece), "{piece}: {all}");
        }
        assert_eq!(order(&json!({ "do": "status", "what": "Theme" }), &machine, &person).unwrap(), "Theme: dark");
        let top = |what: &str| order(&json!({ "do": "programs", "what": what }), &machine, &person).unwrap();
        assert!(top("memory").lines().nth(1).unwrap().starts_with("Gra: 3.0 GB"));
        assert!(top("processor").lines().nth(1).unwrap().starts_with("Edytor: 500 MB, processor 40.0%"));
        assert_eq!((person.questions(), machine.did.borrow().len()), (0, 0));
    }

    #[test]
    fn brightness_of_all_screens() {
        let machine = Fake::default();
        let done = order(&json!({ "do": "brightness", "by": -30 }), &machine, &Person::ours(false)).unwrap();
        assert_eq!(done, "Brightness: Lewy 65%, Prawy 65%.");
        assert_eq!(machine.did.borrow().len(), 2);
    }

    #[test]
    fn some_programs_are_never_ended() {
        for (name, ends) in [
            ("Gra", true),
            ("gra.exe", true),
            ("Edytor", true), // cała nazwa wygrywa z „Edytor zdjęć”
            ("mspaint", true),
            ("explorer", false),
            ("svchost", false),
            ("SearchHost", false),
            ("Dockyard", false),
            ("msedgewebview2", false),
            ("Cień", false),
            ("Edy", false), // pasują dwa
            ("Nie ma", false),
        ] {
            let (machine, person) = (Fake::default(), Person::ours(true));
            let result = order(&json!({ "do": "end", "what": name }), &machine, &person);
            assert_eq!((result.is_ok(), person.questions(), machine.did.borrow().len()), (ends, usize::from(ends), usize::from(ends)), "{name}: {result:?}");
        }
        // Lista w błędzie to tylko programy z oknem.
        let why = order(&json!({ "do": "end", "what": "Nie ma" }), &Fake::default(), &Person::ours(true)).unwrap_err();
        assert!(why.contains("Gra, Edytor") && !why.contains("svchost"), "{why}");
    }

    #[test]
    fn question_says_how_many_processes_end() {
        let asked = |count: u32| {
            let mut machine = Fake::default();
            let first = machine.tasks[0].processes[0];
            machine.tasks[0].processes = (0..count).map(|i| Process { id: 100 + i, ..first }).collect();
            let person = Person::ours(true);
            order(&json!({ "do": "end", "what": "Gra" }), &machine, &person).unwrap();
            let asked = person.asked.lock().unwrap();
            asked[0].1.clone()
        };
        assert_eq!(asked(1), "Zakończyć program „Gra”? Niezapisana praca w nim przepadnie.");
        assert!(asked(3).starts_with("Zakończyć program „Gra” (3 procesy)?"));
        assert!(asked(12).starts_with("Zakończyć program „Gra” (12 procesów)?"));
    }

    #[test]
    fn answer_comes_before_the_screen_goes_dark() {
        let (machine, person) = (Fake::default(), Person::ours(true));
        let done = order(&json!({ "do": "shutdown", "say": "Do zobaczenia." }), &machine, &person).unwrap();
        assert!(done.contains("already seen"));
        assert_eq!(*person.said.lock().unwrap(), ["Do zobaczenia."]);
        // Bez zgody nie żegnamy się z człowiekiem.
        let person = Person::ours(false);
        assert!(order(&json!({ "do": "shutdown", "say": "Do zobaczenia." }), &machine, &person).is_err());
        assert!(person.said.lock().unwrap().is_empty());
    }

    #[test]
    fn stopping_during_the_question_does_nothing() {
        let (machine, person) = (Fake::default(), Person { stops: true, ..Person::ours(true) });
        assert_eq!(order(&json!({ "do": "restart" }), &machine, &person), Err(consent::STOPPED.into()));
        assert!(machine.did.borrow().is_empty());
    }

    #[test]
    fn wrong_orders_are_refused_before_anything_happens() {
        for args in [
            json!({}),
            json!({ "do": "shell", "what": "format c:" }),
            json!({ "do": "volume" }),
            json!({ "do": "volume", "level": 130 }),
            json!({ "do": "volume", "level": 30, "by": 5 }),
            json!({ "do": "volume", "by": 0 }),
            json!({ "do": "wifi" }),
            json!({ "do": "wifi", "on": "false" }),
            json!({ "do": "mute", "on": "yes" }),
            json!({ "do": "theme", "what": "blue" }),
            json!({ "do": "status", "what": "registry" }),
            json!({ "do": "end" }),
            json!({ "do": "output", "what": "" }),
            json!({ "do": "output", "what": "usb" }), // pasują dwa urządzenia
        ] {
            let (machine, person) = (Fake::default(), Person::ours(true));
            assert!(order(&args, &machine, &person).is_err(), "{args}");
            assert_eq!((person.questions(), machine.did.borrow().len()), (0, 0), "{args}");
        }
    }

    /// Każde polecenie ze schematu jest znane, a żadne poważne nie wypadło z tabeli wyżej.
    #[test]
    fn schema_and_orders_agree() {
        let schema = tool().schema;
        let orders: Vec<&str> = schema["properties"]["do"]["enum"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        let tried: Vec<String> = changes().iter().map(|(args, ..)| args["do"].as_str().unwrap().to_owned()).collect();
        for order in &orders {
            let known = parse(&json!({ "do": order, "what": "dark", "level": 1, "on": false }));
            let known = known.or_else(|_| parse(&json!({ "do": order })));
            let action = known.unwrap_or_else(|why| panic!("{order}: {why}"));
            assert!(weight(&action) == Weight::Reads || tried.iter().any(|one| one == order), "{order}");
        }
    }
}
