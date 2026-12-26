//! Głośność, wyciszenie i wybór urządzeń, a także głośność programów, które właśnie grają.
//!
//! Obiekty Core Audio żyją w jednym wątku. Powiadomienia z Windows tylko go budzą, bo z ich
//! wnętrza nie wolno wyrejestrowywać nasłuchu ani zwalniać obiektów.

use crate::{explain, percent, policy, program, program::Program, Com, Reply};
use serde::Serialize;
use std::{
    iter,
    sync::mpsc::{
        channel, sync_channel, Receiver,
        RecvTimeoutError::{Disconnected, Timeout},
        Sender, SyncSender,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{implement, Interface, Ref, Result, BOOL, GUID, PCWSTR, PWSTR},
    Win32::{
        Foundation::{ERROR_NOT_FOUND, PROPERTYKEY, S_OK},
        Media::Audio::{
            eCapture, eCommunications, eConsole, eMultimedia, eRender,
            Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl},
            AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateActive, AudioSessionStateExpired,
            EDataFlow, ERole, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents,
            IAudioSessionEvents_Impl, IAudioSessionManager2, IAudioSessionNotification,
            IAudioSessionNotification_Impl, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
            IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA,
            DEVICE_STATE, DEVICE_STATE_ACTIVE,
        },
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ},
    },
};

const DEVICE_NAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
const ADAPTER_NAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };

/// Powiadomienia przychodzą seriami; tyle czekamy na resztę, zanim odczytamy stan.
const SETTLE: Duration = Duration::from_millis(15);
const AUDIO_ENGINE: &str = r"\system32\audiodg.exe";
/// Co ile ponawiać nieudane podłączenie i ile razy rzadziej, gdy długo się nie udaje.
const RETRY: Duration = Duration::from_secs(3);
const PATIENCE: u32 = 10;
const SYSTEM_SOUNDS: &str = "system";
fn lost() -> &'static str {
    words::pick(
        "Nie udało się zmienić głośności. Urządzenie mogło zostać odłączone.",
        "Could not change the volume. The device may have been disconnected.",
    )
}
fn fell_silent() -> &'static str {
    words::pick(
        "Ten program przestał już odtwarzać dźwięk.",
        "This program is no longer playing sound.",
    )
}
fn not_switched() -> &'static str {
    words::pick(
        "Nie udało się przełączyć urządzenia. Mogło zostać odłączone.",
        "Could not switch the device. It may have been disconnected.",
    )
}

#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Sound {
    /// Puste, gdy nie ma żadnego głośnika albo mikrofonu.
    pub output: Option<Volume>,
    pub input: Option<Volume>,
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    /// Programy, które teraz słychać.
    #[serde(skip)]
    pub apps: Vec<App>,
    /// Także te, które umilkły, ale dźwięk mają nadal otwarty, np. odtwarzacz na pauzie.
    #[serde(skip)]
    pub known: Vec<App>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Device {
    pub id: String,
    /// Rodzaj urządzenia, np. „Głośniki”, a osobno sprzęt, do którego należy.
    pub name: String,
    pub adapter: String,
    pub current: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct App {
    pub id: String,
    /// Puste dla dźwięków systemowych.
    pub program: Option<Program>,
    pub volume: Volume,
}

pub enum Order {
    Level { input: bool, level: u8 },
    /// Głośniej albo ciszej o tyle, licząc od tego, co jest teraz.
    Turn(i8),
    Mute { input: bool, muted: bool },
    Device(String),
    AppLevel { id: String, level: u8 },
    AppTurn { id: String, by: i8 },
    AppMute { id: String, muted: bool },
}

enum Event {
    /// Inna głośność, wyciszenie albo program zaczął lub skończył grać.
    Changed,
    /// Inne urządzenia albo nowy program, więc nasłuch trzeba założyć od nowa.
    Rewired,
    Do(Order, SyncSender<Reply<()>>),
}

pub struct Audio(Sender<Event>);

impl Audio {
    /// `publish` dostaje stan zaraz po starcie i po każdej zmianie, także zrobionej z klawiatury.
    pub fn start(publish: impl FnMut(Sound) + Send + 'static) -> Self {
        let (sender, events) = channel();
        let audio = Audio(sender.clone());
        thread::spawn(move || {
            let _com = Com::new();
            run(events, || Board::connect(&sender), RETRY, publish);
        });
        audio
    }

    /// Podłącza się od nowa, na wypadek gdyby jakieś powiadomienie nie dotarło.
    pub fn refresh(&self) {
        let _ = self.0.send(Event::Rewired);
    }

    /// Wraca, gdy Windows przyjmie zmianę.
    pub fn order(&self, order: Order) -> Reply<()> {
        let (answer, reply) = sync_channel(1);
        let _ = self.0.send(Event::Do(order, answer));
        reply.recv().unwrap_or_else(|_| Err(words::pick("Sterowanie dźwiękiem przestało działać.", "Sound control has stopped working.").into()))
    }
}

/// Podłączenie do dźwięku systemu. W testach zastępuje je udawane.
trait Desk {
    /// Stan i to, czy wszystko odpowiada. Jeśli nie, trzeba się podłączyć od nowa.
    fn read(&mut self) -> (Sound, bool);
    fn carry_out(&self, order: &Order) -> Reply<()>;
}

fn run<D: Desk>(events: Receiver<Event>, mut connect: impl FnMut() -> D, retry: Duration, mut publish: impl FnMut(Sound)) {
    let mut desk = connect();
    let (mut last, mut intact) = desk.read();
    publish(last.clone());
    let mut wait = retry;

    loop {
        // Usługa dźwięku mogła jeszcze nie wstać albo właśnie się restartuje i nie zawoła nas sama.
        let first = match if intact { events.recv().map_err(|_| Disconnected) } else { events.recv_timeout(wait) } {
            Ok(event) => Some(event),
            Err(Timeout) => None,
            Err(Disconnected) => return,
        };
        let mut rewire = first.is_none();
        // Urządzenie, które stale odmawia, nie może nas budzić w kółko.
        wait = if rewire { (wait * 2).min(retry * PATIENCE) } else { retry };

        let until = Instant::now() + if rewire { Duration::ZERO } else { SETTLE };
        let rest = iter::from_fn(|| events.recv_timeout(until.saturating_duration_since(Instant::now())).ok());
        for event in first.into_iter().chain(rest) {
            match event {
                Event::Changed => {}
                Event::Rewired => rewire = true,
                Event::Do(order, answer) => {
                    let done = desk.carry_out(&order);
                    rewire |= done.is_err();
                    let _ = answer.send(done);
                }
            }
        }
        if rewire {
            desk = connect();
        }
        let now;
        (now, intact) = desk.read();
        if now != last {
            last = now.clone();
            publish(now);
        }
    }
}

/// Wszystko, na czym w tej chwili nasłuchujemy.
#[derive(Default)]
struct Board {
    output: Option<Endpoint>,
    /// Zwykły mikrofon i ten do rozmów bywają różne, a wyciszenie ma dotyczyć obu.
    input: Vec<Endpoint>,
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    sessions: Vec<Session>,
    _managers: Vec<Manager>,
    _watch: Option<DeviceWatch>,
    /// Nic, co powinno działać, nie odmówiło przy podłączaniu.
    intact: bool,
}

impl Board {
    fn connect(sender: &Sender<Event>) -> Self {
        let Ok(devices) = devices() else { return Board::default() };
        // Najpierw nasłuch, żeby nie przegapić zmiany w trakcie czytania.
        let watch = DeviceWatch::new(&devices, sender).ok();
        let output = default(&devices, eRender, eMultimedia).map(|device| Endpoint::new(&device, sender));
        let mut board = Board {
            outputs: list(&devices, eRender),
            inputs: list(&devices, eCapture),
            // Bez usługi dźwięku Windows potrafi po prostu nie pokazać żadnych głośników.
            intact: watch.is_some() && matches!(output, Some(Ok(_))),
            output: output.and_then(|output| output.ok()),
            _watch: watch,
            ..Board::default()
        };
        let mics = [eMultimedia, eCommunications].map(|role| default(&devices, eCapture, role));
        let mut ids = Vec::new();
        for mic in mics.into_iter().flatten() {
            let id = id_of(&mic).unwrap_or_default();
            if !ids.contains(&id) {
                match Endpoint::new(&mic, sender) {
                    Ok(mic) => board.input.push(mic),
                    Err(_) => board.intact = false,
                }
                ids.push(id);
            }
        }
        for device in active(&devices, eRender) {
            match Manager::new(&device, sender) {
                Ok((manager, sessions)) => {
                    board._managers.push(manager);
                    board.sessions.extend(sessions);
                }
                Err(_) => board.intact = false,
            }
        }
        board
    }

    fn speakers(&self) -> Reply<&Endpoint> {
        self.output.as_ref().ok_or_else(|| words::pick("Nie ma podłączonych głośników ani słuchawek.", "No speakers or headphones are connected.").into())
    }

    /// Jeden program miewa kilka strumieni dźwięku, a dla człowieka ma jedną głośność.
    fn each(&self, id: &str, change: impl Fn(&Session) -> Result<()>) -> Reply<()> {
        let mut found = self.sessions.iter().filter(|session| session.id == id).peekable();
        if found.peek().is_none() {
            return Err(fell_silent().into());
        }
        found.try_for_each(change).map_err(explain(words::pick("Nie udało się zmienić głośności tego programu.", "Could not change the volume of this program.")))
    }
}

impl Desk for Board {
    fn read(&mut self) -> (Sound, bool) {
        self.sessions.retain(|session| session.state() != AudioSessionStateExpired);
        let playing = self.sessions.iter().filter(|session| session.state() == AudioSessionStateActive);
        let input: Vec<Volume> = self.input.iter().filter_map(|mic| mic.read().ok()).collect();
        let output = self.output.as_ref().and_then(|output| output.read().ok());
        let intact = self.intact && output.is_some() && input.len() == self.input.len();
        let sound = Sound {
            output,
            input: input.first().map(|first| Volume { muted: input.iter().all(|mic| mic.muted), ..*first }),
            outputs: self.outputs.clone(),
            inputs: self.inputs.clone(),
            apps: group(playing.filter_map(|session| session.read().ok())),
            known: group(self.sessions.iter().filter_map(|session| session.read().ok())),
        };
        (sound, intact)
    }

    fn carry_out(&self, order: &Order) -> Reply<()> {
        match order {
            Order::Level { input: false, level } => self.speakers()?.raise(*level).map_err(explain(lost())),
            // Wyciszony mikrofon zostaje wyciszony: samo ruszenie suwaka nie może zacząć nadawać.
            Order::Level { input: true, level } => {
                let mic = self.input.first().ok_or_else(|| words::pick("Nie ma podłączonego mikrofonu.", "No microphone is connected."))?;
                mic.set_level(*level).map_err(explain(words::pick("Nie udało się zmienić głośności mikrofonu.", "Could not change the microphone volume.")))
            }
            Order::Turn(by) => {
                let speakers = self.speakers()?;
                let now = speakers.read().map_err(explain(lost()))?;
                turned(now, *by).map_or(Ok(()), |level| speakers.raise(level)).map_err(explain(lost()))
            }
            Order::Mute { input: false, muted } => self.speakers()?.mute(*muted).map_err(explain(lost())),
            Order::Mute { input: true, muted } => {
                let result = self.input.iter().try_for_each(|mic| mic.mute(*muted));
                result.map_err(explain(words::pick("Nie udało się zmienić wyciszenia mikrofonu.", "Could not mute or unmute the microphone.")))
            }
            Order::Device(id) => switch(id).map_err(explain(not_switched())),
            Order::AppLevel { id, level } => self.each(id, |session| session.set_level(*level)),
            Order::AppTurn { id, by } => {
                let parts = self.sessions.iter().filter(|session| session.id == *id);
                let now = group(parts.filter_map(|session| session.read().ok())).pop().ok_or_else(fell_silent)?.volume;
                turned(now, *by).map_or(Ok(()), |level| self.each(id, |session| session.set_level(level)))
            }
            Order::AppMute { id, muted } => self.each(id, |session| session.mute(*muted)),
        }
    }
}

/// Łączy strumienie tego samego programu. Kolejność według nazwy pliku, żeby lista nie skakała.
fn group(sessions: impl Iterator<Item = App>) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for app in sessions {
        match apps.iter_mut().find(|known| known.id == app.id) {
            Some(known) => {
                known.volume.level = known.volume.level.max(app.volume.level);
                known.volume.muted &= app.volume.muted;
            }
            None => apps.push(app),
        }
    }
    apps.sort_by_cached_key(|app| (app.program.is_none(), app.id.rsplit('\\').next().map(str::to_owned)));
    apps
}

/* ---- urządzenia ---- */

fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn default(devices: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Option<IMMDevice> {
    unsafe { devices.GetDefaultAudioEndpoint(flow, role) }.ok()
}

fn active(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<IMMDevice> {
    unsafe {
        let Ok(found) = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return Vec::new() };
        (0..found.GetCount().unwrap_or(0)).filter_map(|i| found.Item(i).ok()).collect()
    }
}

fn id_of(device: &IMMDevice) -> Result<String> {
    unsafe {
        let raw: PWSTR = device.GetId()?;
        let id = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as _));
        Ok(id)
    }
}

fn list(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<Device> {
    let current = default(devices, flow, eMultimedia).and_then(|device| id_of(&device).ok());
    let describe = |device: &IMMDevice| -> Result<Device> {
        let id = id_of(device)?;
        let store = unsafe { device.OpenPropertyStore(STGM_READ) }?;
        let read = |key: &PROPERTYKEY| unsafe { store.GetValue(key) }.map(|v| v.to_string()).unwrap_or_default();
        let (name, adapter) = (read(&DEVICE_NAME), read(&ADAPTER_NAME));
        let name = if name.is_empty() { words::pick("Urządzenie bez nazwy", "Unnamed device").into() } else { name };
        Ok(Device { current: current.as_ref() == Some(&id), id, name, adapter })
    };
    active(devices, flow).iter().filter_map(|device| describe(device).ok()).collect()
}

fn switch(id: &str) -> Result<()> {
    let devices = devices()?;
    let flow = [eRender, eCapture]
        .into_iter()
        .find(|flow| active(&devices, *flow).iter().any(|d| id_of(d).is_ok_and(|known| known == id)))
        .ok_or(ERROR_NOT_FOUND)?;
    let id_for = |role| default(&devices, flow, role).and_then(|device| id_of(&device).ok());
    // Kto ma osobne urządzenie do rozmów, ustawił je celowo.
    let follows = id_for(eCommunications) == id_for(eMultimedia);
    let roles = [eConsole, eMultimedia, eCommunications];
    policy::set_default(id, if follows { &roles } else { &roles[..2] })
}

/* ---- głośność urządzenia ---- */

/// Nowa głośność po obrocie kółka. Ściszanie wyciszonego nic nie zmienia, bo ustawienie głośności włącza dźwięk.
fn turned(now: Volume, by: i8) -> Option<u8> {
    let level = (i16::from(now.level) + i16::from(by)).clamp(0, 100) as u8;
    (!now.muted || by > 0).then_some(level)
}

struct Endpoint {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Endpoint {
    fn new(device: &IMMDevice, sender: &Sender<Event>) -> Result<Self> {
        unsafe {
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback = Ear(sender.clone()).into();
            volume.RegisterControlChangeNotify(&callback)?;
            Ok(Endpoint { volume, callback })
        }
    }

    fn read(&self) -> Result<Volume> {
        unsafe {
            let level = percent(self.volume.GetMasterVolumeLevelScalar()?);
            Ok(Volume { level, muted: self.volume.GetMute()?.as_bool() })
        }
    }

    fn set_level(&self, level: u8) -> Result<()> {
        unsafe { self.volume.SetMasterVolumeLevelScalar(scalar(level), std::ptr::null()) }
    }

    /// Ruszenie suwaka głośników zdejmuje wyciszenie, tak jak w Windows.
    fn raise(&self, level: u8) -> Result<()> {
        self.set_level(level)?;
        if level > 0 { self.mute(false) } else { Ok(()) }
    }

    fn mute(&self, muted: bool) -> Result<()> {
        unsafe { self.volume.SetMute(muted, std::ptr::null()) }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.callback) };
    }
}

fn scalar(level: u8) -> f32 {
    f32::from(level.min(100)) / 100.0
}

/* ---- programy ---- */

struct Manager {
    manager: IAudioSessionManager2,
    callback: IAudioSessionNotification,
}

impl Manager {
    fn new(device: &IMMDevice, sender: &Sender<Event>) -> Result<(Self, Vec<Session>)> {
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioSessionNotification = Ear(sender.clone()).into();
            manager.RegisterSessionNotification(&callback)?;
            // Dopiero to wywołanie włącza powiadomienia o nowych programach.
            let found = manager.GetSessionEnumerator()?;
            let sessions = (0..found.GetCount()?).filter_map(|i| Session::new(&found.GetSession(i).ok()?, sender).ok());
            let sessions = sessions.collect();
            Ok((Manager { manager, callback }, sessions))
        }
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.callback) };
    }
}

struct Session {
    id: String,
    program: Option<Program>,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    events: IAudioSessionEvents,
}

impl Session {
    fn new(control: &IAudioSessionControl, sender: &Sender<Event>) -> Result<Self> {
        unsafe {
            let control: IAudioSessionControl2 = control.cast()?;
            let program = match control.IsSystemSoundsSession() {
                S_OK => None,
                _ => Some(program::of(control.GetProcessId()?).ok_or(ERROR_NOT_FOUND)?),
            };
            // Wewnętrzny strumień samego Windows, z którym człowiek nie ma co zrobić.
            if program.as_ref().is_some_and(|program| program.exe.to_lowercase().ends_with(AUDIO_ENGINE)) {
                return Err(ERROR_NOT_FOUND.into());
            }
            let id = program.as_ref().map_or_else(|| SYSTEM_SOUNDS.to_owned(), |p| p.exe.to_lowercase());
            let events: IAudioSessionEvents = Ear(sender.clone()).into();
            let volume = control.cast()?;
            control.RegisterAudioSessionNotification(&events)?;
            Ok(Session { id, program, control, volume, events })
        }
    }

    fn state(&self) -> AudioSessionState {
        unsafe { self.control.GetState() }.unwrap_or(AudioSessionStateExpired)
    }

    fn read(&self) -> Result<App> {
        let volume = unsafe {
            Volume { level: percent(self.volume.GetMasterVolume()?), muted: self.volume.GetMute()?.as_bool() }
        };
        Ok(App { id: self.id.clone(), program: self.program.clone(), volume })
    }

    fn set_level(&self, level: u8) -> Result<()> {
        unsafe { self.volume.SetMasterVolume(scalar(level), std::ptr::null())? };
        if level > 0 { self.mute(false) } else { Ok(()) }
    }

    fn mute(&self, muted: bool) -> Result<()> {
        unsafe { self.volume.SetMute(muted, std::ptr::null()) }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = unsafe { self.control.UnregisterAudioSessionNotification(&self.events) };
    }
}

/* ---- powiadomienia ---- */

struct DeviceWatch(IMMDeviceEnumerator, IMMNotificationClient);

impl DeviceWatch {
    fn new(devices: &IMMDeviceEnumerator, sender: &Sender<Event>) -> Result<Self> {
        let client = Ear(sender.clone()).into();
        unsafe { devices.RegisterEndpointNotificationCallback(&client)? };
        Ok(DeviceWatch(devices.clone(), client))
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        let _ = unsafe { self.0.UnregisterEndpointNotificationCallback(&self.1) };
    }
}

/// Budzi wątek dźwięku i nic więcej.
#[implement(IAudioEndpointVolumeCallback, IAudioSessionNotification, IAudioSessionEvents, IMMNotificationClient)]
struct Ear(Sender<Event>);

impl Ear {
    fn tell(&self, event: Event) -> Result<()> {
        let _ = self.0.send(event);
        Ok(())
    }
}

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.tell(Event::Changed)
    }
}

impl IAudioSessionNotification_Impl for Ear_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.tell(Event::Rewired)
    }
}

impl IAudioSessionEvents_Impl for Ear_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        self.tell(Event::Changed)
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.tell(Event::Changed)
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.tell(Event::Rewired)
    }
}

impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell(Event::Rewired)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.tell(Event::Rewired)
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.tell(Event::Rewired)
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.tell(Event::Rewired)
    }
    /// Sypie się bez przerwy i nie dotyczy niczego, co pokazujemy.
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    };

    fn app(id: &str, level: u8, muted: bool) -> App {
        let program = (id != SYSTEM_SOUNDS).then(|| Program { exe: id.into(), app_id: None });
        App { id: id.into(), program, volume: Volume { level, muted } }
    }

    #[test]
    fn joins_streams_of_one_program() {
        let sessions = [app(r"c:\z\b.exe", 40, true), app(SYSTEM_SOUNDS, 100, false), app(r"c:\a.exe", 5, true), app(r"c:\z\b.exe", 70, false)];
        let apps = group(sessions.into_iter());
        assert_eq!(apps, [app(r"c:\a.exe", 5, true), app(r"c:\z\b.exe", 70, false), app(SYSTEM_SOUNDS, 100, false)]);
    }

    #[test]
    fn levels_survive_round_trip() {
        assert!((0..=100).all(|level| percent(scalar(level)) == level));
        assert_eq!(scalar(250), 1.0);
    }

    #[test]
    fn wheel_stays_in_range_and_never_unmutes_by_turning_down() {
        let at = |level, muted| Volume { level, muted };
        assert_eq!(turned(at(40, false), -2), Some(38));
        assert_eq!((turned(at(99, false), 6), turned(at(1, false), -6)), (Some(100), Some(0)));
        assert_eq!((turned(at(40, true), 2), turned(at(40, true), -2)), (Some(42), None));
    }

    /// Bez żadnego urządzenia każde polecenie ma dać zrozumiały powód, a nie awarię.
    #[test]
    fn explains_missing_devices() {
        let mut board = Board::default();
        assert_eq!(board.read(), (Sound::default(), false));
        for order in [Order::Level { input: false, level: 10 }, Order::Turn(2)] {
            assert!(board.carry_out(&order).unwrap_err().contains("głośników"));
        }
        assert!(board.carry_out(&Order::Level { input: true, level: 10 }).unwrap_err().contains("mikrofonu"));
        for order in [Order::AppLevel { id: "x".into(), level: 1 }, Order::AppTurn { id: "x".into(), by: 1 }] {
            assert!(board.carry_out(&order).unwrap_err().contains("program"));
        }
    }

    /// Podłączenie, które działa dopiero wtedy, gdy zewnętrzna usługa.
    struct Fake(Arc<AtomicBool>, bool);

    impl Desk for Fake {
        fn read(&mut self) -> (Sound, bool) {
            let works = self.works();
            let output = works.then_some(Volume { level: 40, muted: false });
            (Sound { output, ..Default::default() }, works)
        }
        fn carry_out(&self, _: &Order) -> Reply<()> {
            if self.works() { Ok(()) } else { Err("nie działa".into()) }
        }
    }

    impl Fake {
        fn works(&self) -> bool {
            self.1 && self.0.load(Relaxed)
        }
    }

    fn fake() -> (Arc<AtomicBool>, Audio, Receiver<Sound>) {
        let service = Arc::new(AtomicBool::new(false));
        let (sender, events) = channel();
        let (publish, states) = channel();
        let up = service.clone();
        // Podłączenie zrobione przy martwej usłudze samo nie ożyje, tak jak w Windows.
        let connect = move || Fake(up.clone(), up.load(Relaxed));
        thread::spawn(move || run(events, connect, Duration::from_millis(20), |sound| drop(publish.send(sound))));
        (service, Audio(sender), states)
    }

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn connects_once_service_starts() {
        let (service, _audio, states) = fake();
        assert_eq!(states.recv_timeout(SOON).unwrap().output, None);
        service.store(true, Relaxed);
        assert!(states.recv_timeout(SOON).unwrap().output.is_some());
    }

    /// Restart usługi bez żadnego powiadomienia: wystarczy jedno nieudane polecenie albo otwarcie okienka.
    #[test]
    fn recovers_from_service_restart() {
        let (service, audio, states) = fake();
        service.store(true, Relaxed);
        while states.recv_timeout(SOON).unwrap().output.is_none() {}
        service.store(false, Relaxed);
        assert!(audio.order(Order::Turn(1)).is_err());
        assert_eq!(states.recv_timeout(SOON).unwrap().output, None);
        service.store(true, Relaxed);
        assert!(states.recv_timeout(SOON).unwrap().output.is_some());
        audio.refresh();
        assert!(audio.order(Order::Turn(1)).is_ok());
    }

    /// Czyta prawdziwe urządzenia tego komputera: `cargo test -p controls -- --ignored`.
    #[test]
    #[ignore]
    fn reads_live_state() {
        let (sender, states) = channel();
        let _audio = Audio::start(move |sound| drop(sender.send(sound)));
        let sound = states.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(sound.output.is_some(), sound.outputs.iter().any(|d| d.current));
        assert!(sound.outputs.iter().chain(&sound.inputs).all(|d| !d.id.is_empty() && !d.name.is_empty()));
    }
}
