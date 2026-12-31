//! Okienko pod ikonami głośnika i sieci: dźwięk, mikrofon, Wi-Fi, Bluetooth, jasność i bateria.
//!
//! Stan czeka gotowy w pamięci, więc okienko otwiera się od razu z ostatnimi znanymi wartościami,
//! a powolne odczyty dosyłają poprawki zdarzeniami.

use crate::{config::Item, dock::Dock, music::loudness, shell, Popup, Reply};
use controls::{
    audio::{App, Audio, Order, Sound, Volume},
    battery::{self, Battery},
    bluetooth::{self, Bluetooth},
    brightness::{self, Screen},
    network::{self, Net},
    program::Program,
    Com,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Powiadomienia przychodzą seriami; tyle czekamy na resztę.
const SETTLE: Duration = Duration::from_millis(80);
/// Tyle po ruchu suwaka nie pytamy monitora, żeby go nie zatkać i nie dostać starej wartości.
const CALM: Duration = Duration::from_millis(500);
/// Stąd bierzemy ikonę dźwięków systemowych, które nie mają swojego programu.
const MIXER: &str = r"C:\Windows\System32\SndVol.exe";

pub struct Quick {
    audio: Audio,
    sound: Arc<Mutex<Option<SoundView>>>,
    network: Live<Net>,
    bluetooth: Live<Option<Bluetooth>>,
    screens: Live<Vec<Screen>>,
}

/// To, co okienko rysuje. Puste pole oznacza, że pierwszy odczyt jeszcze trwa.
#[derive(Serialize)]
pub struct State {
    sound: Option<SoundView>,
    network: Option<Net>,
    bluetooth: Option<Option<Bluetooth>>,
    screens: Option<Vec<Screen>>,
    battery: Option<Battery>,
}

#[derive(Clone, Serialize)]
struct SoundView {
    #[serde(flatten)]
    sound: Sound,
    apps: Vec<AppView>,
}

#[derive(Clone, Serialize)]
struct AppView {
    id: String,
    #[serde(flatten)]
    item: Item,
    #[serde(flatten)]
    volume: Volume,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Change {
    Level {
        #[serde(default)]
        input: bool,
        level: u8,
    },
    /// Kółko myszy nad ikonami sieci i dźwięku na pasku.
    Turn { by: i8 },
    Mute { input: bool, muted: bool },
    Device { id: String },
    AppLevel { id: String, level: u8 },
    AppMute { id: String, muted: bool },
    Wifi { on: bool },
    Join { name: String },
    Bluetooth { on: bool },
    Brightness { id: String, level: u8 },
}

pub fn start(app: &AppHandle) {
    let sound = Arc::new(Mutex::new(None));
    let audio = {
        let (app, sound) = (app.clone(), sound.clone());
        let mut names = HashMap::new();
        let mut heard = None;
        Audio::start(move |now| {
            // Pasek pokazuje głośność od razu, a nie dopiero przy swoim następnym odczycie.
            if heard != Some(now.output) {
                heard = Some(now.output);
                let _ = app.emit("volume", now.output);
            }
            let view = SoundView::new(now, &mut names);
            *sound.lock().unwrap() = Some(view.clone());
            let _ = app.emit("sound", view);
            loudness::changed(&app);
        })
    };
    app.manage(Quick {
        audio,
        sound,
        network: Live::start(app, "network", |changed| network::watch(move || changed()), network::read),
        bluetooth: Live::start(app, "bluetooth", |changed| bluetooth::watch(move || changed()), bluetooth::read),
        screens: Live::start(app, "screens", drop, brightness::read),
    });
}

impl SoundView {
    /// `names` pamięta programy między zmianami, bo ich nazwy trzeba czytać z dysku.
    fn new(sound: Sound, names: &mut HashMap<String, Item>) -> Self {
        let view = |app: &App| {
            let item = names.entry(app.id.clone()).or_insert_with(|| player(app)).clone();
            AppView { id: app.id.clone(), item, volume: app.volume }
        };
        SoundView { apps: sound.apps.iter().map(view).collect(), sound }
    }
}

/// Program, z którego płynie dźwięk, pod nazwą znaną człowiekowi.
pub fn player(app: &App) -> Item {
    match &app.program {
        None => Item { name: words::pick("Dźwięki systemowe", "System sounds").into(), target: MIXER.into() },
        Some(program) => named(program),
    }
}

pub fn named(program: &Program) -> Item {
    let packaged = program.app_id.as_deref().and_then(shell::app_by_id);
    packaged.unwrap_or_else(|| shell::app_by_exe(&program.exe))
}

impl Quick {
    /// Dźwięk teraz, bez czekania na okienko: ta część stanu jest świeża przez cały czas. Puste tuż po starcie programu.
    pub fn heard(&self) -> Option<Sound> {
        self.sound.lock().unwrap().as_ref().map(|view| view.sound.clone())
    }

    /// Programy z otwartym dźwiękiem, także te na pauzie.
    pub fn known(&self) -> Vec<App> {
        self.sound.lock().unwrap().as_ref().map(|view| view.sound.known.clone()).unwrap_or_default()
    }

    /// Głośniej albo ciszej, ale tylko w jednym programie.
    pub fn turn_app(&self, id: String, by: i8) -> Reply<()> {
        self.audio.order(Order::AppTurn { id, by })
    }

    /// Dokładna głośność jednego programu.
    pub fn set_app(&self, id: String, level: u8) -> Reply<()> {
        self.audio.order(Order::AppLevel { id, level })
    }

    pub fn mute_app(&self, id: String, muted: bool) -> Reply<()> {
        self.audio.order(Order::AppMute { id, muted })
    }
}

/// Ostatni znany stan jednej sekcji. Każda zmiana od razu idzie do okienka, w tej samej kolejności.
struct Memory<T> {
    last: Mutex<Last<T>>,
    tell: Box<dyn Fn(T) + Send + Sync>,
}

struct Last<T> {
    value: Option<T>,
    /// Kiedy zmieniliśmy coś sami, bez odczytu.
    edited: Option<Instant>,
}

impl<T: Clone + PartialEq> Memory<T> {
    fn new(tell: impl Fn(T) + Send + Sync + 'static) -> Self {
        Memory { last: Mutex::new(Last { value: None, edited: None }), tell: Box::new(tell) }
    }

    fn get(&self) -> Option<T> {
        self.last.lock().unwrap().value.clone()
    }

    fn set(&self, last: &mut Last<T>, now: T) {
        if last.value.as_ref() != Some(&now) {
            last.value = Some(now.clone());
            (self.tell)(now);
        }
    }

    fn edit(&self, change: impl FnOnce(&mut T)) {
        let mut last = self.last.lock().unwrap();
        last.edited = Some(Instant::now());
        if let Some(mut now) = last.value.clone() {
            change(&mut now);
            self.set(&mut last, now);
        }
    }

    /// Odczyt, w trakcie którego sami coś zmieniliśmy, może nieść starą wartość, więc go powtarzamy.
    fn refresh(&self, read: impl Fn() -> T) {
        loop {
            while let Some(wait) = self.unrest() {
                thread::sleep(wait);
            }
            let started = Instant::now();
            let now = read();
            let mut last = self.last.lock().unwrap();
            if last.edited.is_none_or(|edited| edited < started) {
                return self.set(&mut last, now);
            }
        }
    }

    /// Ile jeszcze czekać, aż ręka zejdzie z suwaka.
    fn unrest(&self) -> Option<Duration> {
        let edited = self.last.lock().unwrap().edited?;
        CALM.checked_sub(edited.elapsed()).filter(|wait| !wait.is_zero())
    }
}

/// Stan jednej sekcji i wątek, który go odświeża.
struct Live<T> {
    memory: Arc<Memory<T>>,
    ask: Sender<Ask>,
}

#[derive(PartialEq)]
enum Ask {
    /// Okienko się otwiera.
    Opened,
    /// Coś się zmieniło; przy zamkniętym okienku nie ma dla kogo tego czytać.
    Changed,
}

impl<T: Clone + PartialEq + Serialize + Send + 'static> Live<T> {
    /// `watch` zakłada nasłuch, który działa, dopóki żyje zwrócona wartość.
    fn start<W>(
        app: &AppHandle,
        event: &'static str,
        watch: impl Fn(Notify) -> W + Send + 'static,
        read: impl Fn() -> T + Send + 'static,
    ) -> Self {
        let (ask, asked) = channel();
        let window = app.clone();
        let memory = Arc::new(Memory::new(move |now| drop(window.emit(event, now))));
        let live = Live { memory: memory.clone(), ask: ask.clone() };
        let app = app.clone();
        thread::spawn(move || {
            let _com = Com::new();
            let notify: Notify = Arc::new(move || drop(ask.send(Ask::Changed)));
            let mut _watch = None;
            while let Ok(first) = asked.recv() {
                if first == Ask::Changed {
                    thread::sleep(SETTLE);
                }
                let opened = asked.try_iter().any(|ask| ask == Ask::Opened) || first == Ask::Opened;
                if opened {
                    // Kartę można było włożyć później, a stary nasłuch o niej nie wie.
                    _watch = Some(watch(notify.clone()));
                } else if !is_open(&app) {
                    continue;
                }
                memory.refresh(&read);
            }
        });
        live
    }

    fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask);
    }
}

type Notify = Arc<dyn Fn() + Send + Sync>;

fn is_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Quick)
}

/// Oddaje to, co już wiadomo, a świeże odczyty przyjdą zdarzeniami.
pub async fn quick_state(app: AppHandle) -> Reply<State> {
    let quick = app.state::<Quick>();
    quick.audio.refresh();
    quick.network.ask(Ask::Opened);
    quick.bluetooth.ask(Ask::Opened);
    quick.screens.ask(Ask::Opened);
    let state = State {
        sound: quick.sound.lock().unwrap().clone(),
        network: quick.network.memory.get(),
        bluetooth: quick.bluetooth.memory.get(),
        screens: quick.screens.memory.get(),
        battery: battery::read(),
    };
    spawn_blocking(network::scan);
    Ok(state)
}

pub async fn quick_set(app: AppHandle, change: Change) -> Reply<()> {
    spawn_blocking(move || {
        let _com = Com::new();
        apply(&app.state::<Quick>(), change)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn apply(quick: &Quick, change: Change) -> Reply<()> {
    match change {
        Change::Level { input, level } => quick.audio.order(Order::Level { input, level }),
        Change::Turn { by } => quick.audio.order(Order::Turn(by)),
        Change::Mute { input, muted } => quick.audio.order(Order::Mute { input, muted }),
        Change::Device { id } => quick.audio.order(Order::Device(id)),
        Change::AppLevel { id, level } => quick.audio.order(Order::AppLevel { id, level }),
        Change::AppMute { id, muted } => quick.audio.order(Order::AppMute { id, muted }),
        Change::Wifi { on } => {
            let done = network::switch(on);
            quick.network.ask(Ask::Changed);
            done
        }
        Change::Join { name } => {
            let done = network::join(&name);
            quick.network.ask(Ask::Changed);
            done
        }
        Change::Bluetooth { on } => {
            let done = bluetooth::switch(on);
            quick.bluetooth.ask(Ask::Changed);
            done
        }
        Change::Brightness { id, level } => {
            brightness::set(&id, level)?;
            quick.screens.memory.edit(|screens| {
                screens.iter_mut().filter(|screen| screen.id == id).for_each(|screen| screen.level = level);
            });
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn late_read_does_not_undo_a_change() {
        let (sender, told) = channel();
        let memory = Memory::new(move |level| sender.send(level).unwrap());
        memory.refresh(|| 80);
        let reads = Cell::new(0);
        memory.refresh(|| {
            reads.set(reads.get() + 1);
            if reads.get() > 1 {
                return 30;
            }
            memory.edit(|level| *level = 30); // suwak ruszył, gdy monitor jeszcze odpowiadał
            80
        });
        assert_eq!((memory.get(), reads.get()), (Some(30), 2));
        assert_eq!(told.try_iter().collect::<Vec<_>>(), [80, 30]);
    }

    /// Okienko czyta te dane po swojemu, a tu widać od razu, gdy któreś pole nazywa się inaczej.
    #[test]
    fn the_popup_reads_the_state_and_we_read_its_changes() {
        use crate::bars::to;
        use controls::{audio::Device, network::{Access, Kind}, wifi::{Network, Wifi}};
        use face::quick as view;
        let volume = Volume { level: 40, muted: true };
        let device = Device { id: "g".into(), name: "Głośniki".into(), adapter: "Karta".into(), current: true };
        let sound = SoundView {
            sound: Sound { output: Some(volume), input: None, outputs: vec![device], ..Default::default() },
            apps: vec![AppView { id: "a".into(), item: Item { name: "Muzyka".into(), target: "m.exe".into() }, volume }],
        };
        let mut near = Network::default();
        (near.name, near.signal, near.connected, near.known) = ("Dom".into(), 80, true, true);
        let state = State {
            sound: Some(sound),
            network: Some(Net { kind: Kind::Wifi, name: "Dom".into(), access: Access::Portal, vpn: Some("Praca".into()), wifi: Some(Wifi { on: true, blocked: false, networks: vec![near] }) }),
            bluetooth: Some(Some(Bluetooth { on: true, devices: vec![bluetooth::Device { name: "Słuchawki".into(), connected: true }] })),
            screens: Some(vec![Screen { id: "e".into(), name: "Ekran".into(), level: 70 }]),
            battery: Some(Battery { level: 55, charging: true, minutes: Some(90) }),
        };
        let read: view::State = to(&state).unwrap();
        let (sound, network) = (read.sound.unwrap(), read.network.unwrap());
        assert!(sound.output == Some(view::Volume { level: 40, muted: true }) && sound.input.is_none() && sound.outputs[0].current && sound.apps[0].target == "m.exe" && sound.apps[0].level == 40);
        assert!(network.kind == view::Kind::Wifi && network.access == view::Access::Portal && network.vpn.as_deref() == Some("Praca"));
        assert!(network.wifi.unwrap().networks[0].known && read.bluetooth.unwrap().devices[0].connected && read.screens.unwrap()[0].level == 70 && read.battery.unwrap().minutes == Some(90));
        assert!(to::<view::State>(&State { sound: None, network: None, bluetooth: Some(None), screens: None, battery: None }).unwrap() == view::State::default());

        let id = || "x".to_string();
        for (asked, heard) in [
            (view::Change::Level { input: true, level: 3 }, Change::Level { input: true, level: 3 }),
            (view::Change::Mute { input: false, muted: true }, Change::Mute { input: false, muted: true }),
            (view::Change::Device { id: id() }, Change::Device { id: id() }),
            (view::Change::AppLevel { id: id(), level: 3 }, Change::AppLevel { id: id(), level: 3 }),
            (view::Change::AppMute { id: id(), muted: true }, Change::AppMute { id: id(), muted: true }),
            (view::Change::Wifi { on: true }, Change::Wifi { on: true }),
            (view::Change::Join { name: id() }, Change::Join { name: id() }),
            (view::Change::Bluetooth { on: false }, Change::Bluetooth { on: false }),
            (view::Change::Brightness { id: id(), level: 3 }, Change::Brightness { id: id(), level: 3 }),
        ] {
            assert_eq!(to::<Change>(&asked), Some(heard));
        }
    }
}
