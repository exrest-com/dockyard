//! Co gra w systemie: utwór, okładka, czas i sterowanie programami, które zgłaszają się do Windows.
//!
//! Obiekty Windows żyją w jednym wątku. Powiadomienia tylko go budzą, więc nic nie jest odpytywane.

use crate::{explain, Com, Reply};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    iter,
    sync::{
        mpsc::{
            channel, sync_channel, Receiver,
            RecvTimeoutError::{Disconnected, Timeout},
            Sender, SyncSender,
        },
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{Error, Interface, Result, RuntimeType, HSTRING},
    Foundation::TypedEventHandler,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    },
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Remote,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    },
    Media::MediaPlaybackAutoRepeatMode as RepeatMode,
    Storage::Streams::{DataReader, IRandomAccessStream, IRandomAccessStreamReference, InMemoryRandomAccessStream},
    Win32::Foundation::{ERROR_INVALID_DATA, ERROR_TIMEOUT},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

/// Powiadomienia przychodzą seriami; tyle czekamy na resztę, zanim odczytamy stan.
const SETTLE: Duration = Duration::from_millis(40);
/// Tyle dajemy programowi na odpowiedź. Zawieszony nie może zatrzymać reszty.
const PATIENCE: Duration = Duration::from_secs(2);
/// Co ile ponawiać, gdy Windows jeszcze nie udostępnia odtwarzaczy.
const RETRY: Duration = Duration::from_secs(5);
/// Okładka bywa spóźniona. Do tego czasu zostaje poprzednia, żeby obrazek nie mignął pustką.
const LATE: Duration = Duration::from_millis(1500);
/// Mniejszej różnicy w czasie utworu nie widać, bo strona liczy go sama.
const DRIFT: u64 = 1200;
const COVER_SIDE: u32 = 480;
const COVER_LIMIT: u64 = 12 * 1024 * 1024;
/// Od początku kalendarza Windows (rok 1601) do uniksowego, w setkach nanosekund.
const EPOCH: i64 = 116_444_736_000_000_000;
fn refused() -> &'static str {
    words::pick(
        "Odtwarzacz nie przyjął polecenia. Spróbuj jeszcze raz.",
        "The player did not accept the command. Try again.",
    )
}
fn gone() -> &'static str {
    words::pick(
        "Ten odtwarzacz został już zamknięty.",
        "This player has already been closed.",
    )
}

/// Jeden odtwarzacz zgłoszony w Windows.
#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    /// AppUserModelID programu albo nazwa jego pliku exe.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<Cover>,
    pub playing: bool,
    /// Długość w milisekundach; zero, gdy nieznana.
    pub duration: u64,
    pub rate: f64,
    pub can: Can,
    pub modes: Modes,
    /// Im większa liczba, tym później coś się tu zmieniło.
    pub changed: u64,
    /// Miejsce w utworze w chwili `read`; bieżące podaje `position()`.
    pub position: u64,
    pub read: Instant,
}

impl Session {
    /// Miejsce w utworze w tej chwili, w milisekundach.
    pub fn position(&self) -> u64 {
        self.position_at(Instant::now())
    }

    fn position_at(&self, now: Instant) -> u64 {
        let passed = if self.playing { now.saturating_duration_since(self.read).as_secs_f64() * self.rate } else { 0.0 };
        let position = self.position + (passed.max(0.0) * 1000.0) as u64;
        if self.duration > 0 { position.min(self.duration) } else { position }
    }

    /// Różnica, którą warto pokazać; sam upływ czasu nią nie jest.
    fn differs(&self, other: &Session) -> bool {
        let key = |s: &Session| (s.id.clone(), s.title.clone(), s.artist.clone(), s.album.clone(), s.duration);
        key(self) != key(other)
            || (self.playing, self.can, self.modes, self.rate) != (other.playing, other.can, other.modes, other.rate)
            || self.cover != other.cover
            || self.position_at(other.read).abs_diff(other.position) > DRIFT
    }
}

/// Zmniejszona, kwadratowa okładka w JPEG. `id` zależy tylko od obrazka.
#[derive(Clone, Debug)]
pub struct Cover {
    pub id: String,
    pub jpeg: Arc<[u8]>,
}

impl PartialEq for Cover {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Które przyciski mają sens.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize)]
pub struct Can {
    pub play: bool,
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    /// Stronom mówi o tym osobno `music_modes`, bo nie każdy odtwarzacz ma to w Windows.
    #[serde(skip)]
    pub shuffle: bool,
    #[serde(skip)]
    pub repeat: bool,
}

/// Losowa kolejność i powtarzanie. Puste pole: odtwarzacz tego nie mówi.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize)]
pub struct Modes {
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Off,
    /// Cała lista od nowa.
    All,
    /// Ciągle ten sam utwór.
    One,
}

impl Repeat {
    /// Kolejne naciśnięcia jednego przycisku.
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    fn of(mode: RepeatMode) -> Option<Self> {
        match mode {
            RepeatMode::None => Some(Repeat::Off),
            RepeatMode::List => Some(Repeat::All),
            RepeatMode::Track => Some(Repeat::One),
            _ => None,
        }
    }

    fn mode(self) -> RepeatMode {
        match self {
            Repeat::Off => RepeatMode::None,
            Repeat::All => RepeatMode::List,
            Repeat::One => RepeatMode::Track,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Play,
    Pause,
    Next,
    Previous,
    /// Miejsce w milisekundach.
    Seek(u64),
    Shuffle(bool),
    Repeat(Repeat),
}

enum Event {
    /// Przybył albo zniknął odtwarzacz.
    Rewired,
    /// Inny utwór albo doszła jego okładka.
    Track(String),
    /// Gra, pauza, przewinięcie.
    Changed,
    Do(String, Action, SyncSender<Reply<()>>),
}

#[derive(Clone)]
pub struct Media(Sender<Event>);

impl Media {
    /// `publish` dostaje wszystkie odtwarzacze zaraz po starcie i po każdej zmianie.
    pub fn start(publish: impl FnMut(Vec<Session>) + Send + 'static) -> Self {
        let (sender, events) = channel();
        let media = Media(sender.clone());
        thread::spawn(move || {
            let _com = Com::new();
            run(&sender, &events, publish);
        });
        media
    }

    /// Wraca, gdy program przyjmie polecenie.
    pub fn order(&self, id: &str, action: Action) -> Reply<()> {
        let (answer, reply) = sync_channel(1);
        let _ = self.0.send(Event::Do(id.to_owned(), action, answer));
        reply.recv().unwrap_or_else(|_| Err(words::pick("Sterowanie muzyką przestało działać. Uruchom Dockyard ponownie.", "Music control has stopped working. Restart Dockyard.").into()))
    }
}

fn run(sender: &Sender<Event>, events: &Receiver<Event>, mut publish: impl FnMut(Vec<Session>)) {
    let mut board: Option<Board> = None;
    let mut last: Vec<Session> = Vec::new();
    let mut rewired = true;
    let mut tell = |now: Vec<Session>| {
        if now.len() != last.len() || now.iter().zip(&last).any(|(a, b)| b.differs(a)) {
            last.clone_from(&now);
            publish(now);
        }
    };

    loop {
        if rewired {
            board = board.or_else(|| Board::open(sender).ok());
            if board.as_mut().is_some_and(|board| board.gather(sender).is_err()) {
                board = None;
            }
        }
        match &mut board {
            Some(board) => {
                // Najpierw napisy, bo okładka potrafi się chwilę wczytywać.
                board.read_tracks();
                tell(board.sessions());
                if board.read_covers() {
                    tell(board.sessions());
                }
            }
            None => tell(Vec::new()),
        }

        let wait = if board.is_none() { Some(RETRY) } else { board.as_ref().and_then(Board::due) };
        let first = match wait.map_or_else(|| events.recv().map_err(|_| Disconnected), |wait| events.recv_timeout(wait)) {
            Ok(event) => Some(event),
            Err(Timeout) => None,
            Err(Disconnected) => return,
        };
        rewired = board.is_none();
        let until = Instant::now() + if first.is_some() { SETTLE } else { Duration::ZERO };
        let rest = iter::from_fn(|| events.recv_timeout(until.saturating_duration_since(Instant::now())).ok());
        for event in first.into_iter().chain(rest) {
            match event {
                Event::Rewired => rewired = true,
                Event::Changed => {}
                Event::Track(id) => board.iter_mut().for_each(|board| board.touch(&id)),
                Event::Do(id, action, answer) => {
                    let done = board.as_ref().map_or_else(|| Err(gone().into()), |board| board.carry_out(&id, action));
                    rewired |= done.is_err();
                    let _ = answer.send(done);
                }
            }
        }
    }
}

/* ---- odtwarzacze ---- */

struct Board {
    manager: Manager,
    token: i64,
    players: Vec<Player>,
    counter: u64,
}

impl Board {
    fn open(sender: &Sender<Event>) -> Result<Self> {
        let manager = wait(&Manager::RequestAsync()?)?;
        let sender = sender.clone();
        let token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Event::Rewired);
            Ok(())
        }))?;
        Ok(Board { manager, token, players: Vec::new(), counter: 0 })
    }

    /// Windows za każdym razem daje nowe obiekty, więc to, co już wiemy, przenosimy na nie sami.
    fn gather(&mut self, sender: &Sender<Event>) -> Result<()> {
        let mut known = std::mem::take(&mut self.players);
        let mut ids: Vec<String> = Vec::new();
        for remote in self.manager.GetSessions()? {
            let Ok(app) = remote.SourceAppUserModelId() else { continue };
            let app = app.to_string();
            let id = unique(&app, &ids);
            ids.push(id.clone());
            let Ok(mut player) = Player::new(remote, id, app, sender) else { continue };
            if let Some(old) = known.iter_mut().find(|old| old.id == player.id) {
                player.track = std::mem::take(&mut old.track);
                player.cover = old.cover.take();
                player.state = old.state.take();
                player.changed = old.changed;
            }
            self.players.push(player);
        }
        Ok(())
    }

    fn touch(&mut self, id: &str) {
        self.players.iter_mut().filter(|player| player.id == id).for_each(|player| player.fresh = false);
    }

    fn read_tracks(&mut self) {
        for player in &mut self.players {
            let before = (player.track.clone(), player.playing());
            player.state = player.read_state().ok();
            if !player.fresh {
                player.read_track();
            }
            if before != (player.track.clone(), player.playing()) {
                self.counter += 1;
                player.changed = self.counter;
            }
        }
    }

    /// Mówi, czy zmieniła się jakaś okładka.
    fn read_covers(&mut self) -> bool {
        self.players.iter_mut().fold(false, |changed, player| player.read_cover() | changed)
    }

    /// Kiedy skończy się czekanie na spóźnioną okładkę.
    fn due(&self) -> Option<Duration> {
        let next = self.players.iter().filter_map(|player| player.late).min()?;
        Some(next.saturating_duration_since(Instant::now()))
    }

    fn sessions(&self) -> Vec<Session> {
        self.players.iter().filter_map(Player::session).collect()
    }

    fn carry_out(&self, id: &str, action: Action) -> Reply<()> {
        let player = self.players.iter().find(|player| player.id == id).ok_or_else(gone)?;
        let order = || {
            let remote = &player.remote;
            wait(&match action {
                Action::Play => remote.TryPlayAsync(),
                Action::Pause => remote.TryPauseAsync(),
                Action::Next => remote.TrySkipNextAsync(),
                Action::Previous => remote.TrySkipPreviousAsync(),
                Action::Seek(at) => remote.TryChangePlaybackPositionAsync(i64::try_from(at).unwrap_or(0).saturating_mul(10_000)),
                Action::Shuffle(on) => remote.TryChangeShuffleActiveAsync(on),
                Action::Repeat(repeat) => remote.TryChangeAutoRepeatModeAsync(repeat.mode()),
            }?)
        };
        match order().map_err(explain(refused()))? {
            true => Ok(()),
            false => Err(refused().into()),
        }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        let _ = self.manager.RemoveSessionsChanged(self.token);
    }
}

/// Kilka odtwarzaczy tego samego programu dostaje kolejne numery.
fn unique(app: &str, taken: &[String]) -> String {
    let same = |id: &String| id.split_once('\n').map_or(id.as_str(), |(app, _)| app) == app;
    match taken.iter().filter(|id| same(id)).count() {
        0 => app.to_owned(),
        n => format!("{app}\n{}", n + 1),
    }
}

#[derive(Clone, Default, PartialEq)]
struct Track {
    title: String,
    artist: String,
    album: String,
}

struct State {
    playing: bool,
    can: Can,
    modes: Modes,
    rate: f64,
    position: u64,
    duration: u64,
    read: Instant,
}

/// Odtwarzacz, którego zmian nasłuchujemy.
struct Player {
    id: String,
    app: String,
    remote: Remote,
    tokens: [i64; 3],
    track: Track,
    cover: Option<Cover>,
    state: Option<State>,
    changed: u64,
    /// Czy napisy są aktualne; okładkę czytamy tylko razem z nimi.
    fresh: bool,
    thumbnail: Option<Option<IRandomAccessStreamReference>>,
    late: Option<Instant>,
}

impl Player {
    fn new(remote: Remote, id: String, app: String, sender: &Sender<Event>) -> Result<Self> {
        let tokens = [
            remote.MediaPropertiesChanged(&relay(sender, { let id = id.clone(); move || Event::Track(id.clone()) }))?,
            remote.PlaybackInfoChanged(&relay(sender, || Event::Changed))?,
            remote.TimelinePropertiesChanged(&relay(sender, || Event::Changed))?,
        ];
        Ok(Player {
            id,
            app,
            remote,
            tokens,
            track: Track::default(),
            cover: None,
            state: None,
            changed: 0,
            fresh: false,
            thumbnail: None,
            late: None,
        })
    }

    fn playing(&self) -> bool {
        self.state.as_ref().is_some_and(|state| state.playing)
    }

    fn read_state(&self) -> Result<State> {
        let info = self.remote.GetPlaybackInfo()?;
        let line = self.remote.GetTimelineProperties()?;
        let buttons = info.Controls()?;
        let playing = info.PlaybackStatus()? == PlaybackStatus::Playing;
        let rate = info.PlaybackRate().and_then(|rate| rate.Value()).ok().filter(|rate| rate.is_finite() && *rate > 0.0);
        let rate = rate.unwrap_or(1.0);
        let start = line.StartTime()?.Duration;
        let duration = millis(line.EndTime()?.Duration - start);
        let position = millis(line.Position()?.Duration - start);
        let age = if playing { age(line.LastUpdatedTime()?.UniversalTime, now()) } else { 0 };
        let position = position + (age as f64 * rate) as u64;
        Ok(State {
            playing,
            can: Can {
                play: buttons.IsPlayEnabled()?,
                pause: buttons.IsPauseEnabled()?,
                next: buttons.IsNextEnabled()?,
                previous: buttons.IsPreviousEnabled()?,
                seek: buttons.IsPlaybackPositionEnabled()? && duration > 0,
                shuffle: buttons.IsShuffleEnabled().unwrap_or(false),
                repeat: buttons.IsRepeatEnabled().unwrap_or(false),
            },
            modes: Modes {
                shuffle: info.IsShuffleActive().and_then(|on| on.Value()).ok(),
                repeat: info.AutoRepeatMode().and_then(|mode| mode.Value()).ok().and_then(Repeat::of),
            },
            rate,
            position: if duration > 0 { position.min(duration) } else { position },
            duration,
            read: Instant::now(),
        })
    }

    fn read_track(&mut self) {
        // Odtwarzacz, który nie odpowiada, zostaje przy starych napisach do następnego powiadomienia.
        self.fresh = true;
        let Ok(info) = self.remote.TryGetMediaPropertiesAsync().and_then(|info| wait(&info)) else { return };
        let text = |value: Result<HSTRING>| value.map(|value| value.to_string().trim().to_owned()).unwrap_or_default();
        let artist = text(info.Artist());
        self.track = Track {
            title: text(info.Title()),
            artist: if artist.is_empty() { text(info.AlbumArtist()) } else { artist },
            album: text(info.AlbumTitle()),
        };
        self.thumbnail = Some(info.Thumbnail().ok());
    }

    fn read_cover(&mut self) -> bool {
        let before = self.cover.clone();
        let known = before.as_ref().map(|cover| cover.id.as_str());
        match self.thumbnail.take() {
            Some(Some(source)) => match cover(&source, known) {
                // Ten sam obrazek: nic nie przeliczamy.
                Ok(None) => self.late = None,
                Ok(new) => (self.cover, self.late) = (new, None),
                Err(_) => self.late = self.cover.is_some().then(|| Instant::now() + LATE),
            },
            Some(None) => self.late = self.cover.is_some().then(|| Instant::now() + LATE),
            None if self.late.is_some_and(|late| late <= Instant::now()) => (self.cover, self.late) = (None, None),
            None => {}
        }
        self.cover != before
    }

    /// Program bez tytułu, który nic nie gra, nie ma czego pokazać.
    fn session(&self) -> Option<Session> {
        let state = self.state.as_ref().filter(|state| state.playing || !self.track.title.is_empty())?;
        let Track { title, artist, album } = self.track.clone();
        Some(Session {
            id: self.id.clone(),
            app: self.app.clone(),
            title,
            artist,
            album,
            cover: self.cover.clone(),
            playing: state.playing,
            duration: state.duration,
            rate: state.rate,
            can: state.can,
            modes: state.modes,
            changed: self.changed,
            position: state.position,
            read: state.read,
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let [track, playback, timeline] = self.tokens;
        let _ = self.remote.RemoveMediaPropertiesChanged(track);
        let _ = self.remote.RemovePlaybackInfoChanged(playback);
        let _ = self.remote.RemoveTimelinePropertiesChanged(timeline);
    }
}

fn relay<T: RuntimeType + 'static>(sender: &Sender<Event>, event: impl Fn() -> Event + Send + 'static) -> TypedEventHandler<Remote, T> {
    let sender = sender.clone();
    TypedEventHandler::new(move |_, _| {
        let _ = sender.send(event());
        Ok(())
    })
}

/// Jak `get()`, ale nie czeka bez końca.
fn wait<T: RuntimeType + 'static>(operation: &IAsyncOperation<T>) -> Result<T> {
    let (done, finished) = sync_channel(1);
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = done.try_send(());
        Ok(())
    }))?;
    if finished.recv_timeout(PATIENCE).is_err() {
        let _ = operation.Cancel();
        return Err(Error::from(ERROR_TIMEOUT));
    }
    operation.GetResults()
}

/* ---- czas ---- */

fn millis(ticks: i64) -> u64 {
    u64::try_from(ticks / 10_000).unwrap_or(0)
}

/// Zegar Windows, w setkach nanosekund.
fn now() -> i64 {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() / 100;
    i64::try_from(unix).unwrap_or(0).saturating_add(EPOCH)
}

/// Ile milisekund temu program podał swoje miejsce w utworze. Niektóre nie mówią kiedy.
fn age(updated: i64, now: i64) -> u64 {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    if updated <= EPOCH { 0 } else { Some(millis(now.saturating_sub(updated))).filter(|age| *age < DAY).unwrap_or(0) }
}

/* ---- okładka ---- */

/// `None`, gdy to ten sam obrazek co `known`.
fn cover(source: &IRandomAccessStreamReference, known: Option<&str>) -> Result<Option<Cover>> {
    let stream = wait(&source.OpenReadAsync()?)?;
    let size = stream.Size()?;
    if size == 0 || size > COVER_LIMIT {
        return Err(Error::from(ERROR_INVALID_DATA));
    }
    let bytes = read(&stream.cast()?, size)?;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let id = format!("{:016x}", hasher.finish());
    if known == Some(&id) {
        return Ok(None);
    }
    Ok(Some(Cover { id, jpeg: shrink(&stream.cast()?)?.into() }))
}

fn read(stream: &IRandomAccessStream, size: u64) -> Result<Vec<u8>> {
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let wanted = u32::try_from(size).unwrap_or(0);
    let loaded = wait(&reader.LoadAsync(wanted)?.cast::<IAsyncOperation<u32>>()?)?;
    let mut bytes = vec![0; loaded.min(wanted) as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn shrink(stream: &IRandomAccessStream) -> Result<Vec<u8>> {
    stream.Seek(0)?;
    let picture = wait(&BitmapDecoder::CreateAsync(stream)?)?;
    let (width, height, crop) = square(picture.PixelWidth()?, picture.PixelHeight()?);
    let change = BitmapTransform::new()?;
    change.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    change.SetScaledWidth(width)?;
    change.SetScaledHeight(height)?;
    change.SetBounds(crop)?;
    let pixels = wait(&picture.GetPixelDataTransformedAsync(
        BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Premultiplied,
        &change,
        ExifOrientationMode::IgnoreExifOrientation,
        ColorManagementMode::DoNotColorManage,
    )?)?
    .DetachPixelData()?;

    let out = InMemoryRandomAccessStream::new()?;
    let encoder = wait(&BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &out)?)?;
    encoder.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, crop.Width, crop.Height, 96.0, 96.0, &pixels)?;
    encoder.FlushAsync()?.get()?; // w pamięci, bez udziału innego programu
    let size = out.Size()?;
    read(&out.cast()?, size)
}

/// Wymiary po zmniejszeniu i wycinek ze środka: okładki z teledysków bywają szerokie.
fn square(width: u32, height: u32) -> (u32, u32, BitmapBounds) {
    let short = width.min(height).max(1);
    let side = short.min(COVER_SIDE);
    let scale = |v: u32| ((u64::from(v) * u64::from(side)).div_ceil(u64::from(short)) as u32).max(side);
    let (width, height) = (scale(width), scale(height));
    (width, height, BitmapBounds { X: (width - side) / 2, Y: (height - side) / 2, Width: side, Height: side })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session {
            id: "a".into(),
            app: "a".into(),
            title: "Utwór".into(),
            artist: String::new(),
            album: String::new(),
            cover: None,
            playing: true,
            duration: 200_000,
            rate: 1.0,
            can: Can::default(),
            modes: Modes::default(),
            changed: 1,
            position: 10_000,
            read: Instant::now(),
        }
    }

    #[test]
    fn time_flows_only_while_playing() {
        let one = session();
        let later = one.read + Duration::from_secs(5);
        assert_eq!(one.position_at(later), 15_000);
        assert_eq!(one.position_at(one.read + Duration::from_secs(900)), 200_000, "nie dalej niż do końca");
        assert_eq!(Session { playing: false, ..one.clone() }.position_at(later), 10_000);
        assert_eq!(Session { rate: 2.0, ..one }.position_at(later), 20_000);
    }

    #[test]
    fn passing_time_is_not_a_change() {
        let one = session();
        let read = one.read + Duration::from_secs(30);
        let same = Session { position: 40_300, read, changed: 9, ..one.clone() };
        assert!(!one.differs(&same));
        assert!(one.differs(&Session { position: 90_000, ..same.clone() }), "przewinięcie");
        assert!(one.differs(&Session { playing: false, ..same.clone() }));
        let modes = Modes { shuffle: Some(true), repeat: None };
        assert!(one.differs(&Session { modes, ..same.clone() }), "włączono losową kolejność");
        let cover = Some(Cover { id: "x".into(), jpeg: Vec::new().into() });
        assert!(one.differs(&Session { cover, ..same }));
    }

    #[test]
    fn one_button_goes_through_all_kinds_of_repeat() {
        let pressed = |times| (0..times).fold(Repeat::Off, |now, _| now.next());
        assert_eq!([1, 2, 3].map(pressed), [Repeat::All, Repeat::One, Repeat::Off]);
        for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
            assert_eq!(Repeat::of(repeat.mode()), Some(repeat));
        }
        assert_eq!(Repeat::of(RepeatMode(7)), None, "czego nie znamy, tego nie udajemy");
    }

    #[test]
    fn age_ignores_nonsense() {
        let now = EPOCH + 50_000_000;
        assert_eq!(age(EPOCH + 20_000_000, now), 3000);
        assert_eq!(age(0, now), 0, "program nie podał czasu");
        assert_eq!(age(now + 10_000_000, now), 0, "zegar w przyszłości");
        assert_eq!(age(EPOCH + 1, EPOCH + 864_000_000_000 * 3), 0, "sprzed paru dni");
        assert_eq!(millis(-5), 0);
    }

    #[test]
    fn players_of_one_program_have_separate_names() {
        let mut ids = Vec::new();
        for app in ["Brave", "Spotify.exe", "Brave", "Brave"] {
            ids.push(unique(app, &ids));
        }
        assert_eq!(ids, ["Brave", "Spotify.exe", "Brave\n2", "Brave\n3"]);
    }

    #[test]
    fn covers_become_squares() {
        let wide = square(1280, 720);
        assert_eq!((wide.0, wide.1, wide.2.X, wide.2.Y, wide.2.Width), (854, 480, 187, 0, 480));
        let small = square(120, 120);
        assert_eq!((small.0, small.1, small.2.X, small.2.Width), (120, 120, 0, 120));
        for (width, height) in [(1, 1), (0, 0), (1, 4000), (3000, 2999), (640, 641)] {
            let (w, h, crop) = square(width, height);
            assert!(crop.Width > 0 && crop.X + crop.Width <= w && crop.Y + crop.Height <= h, "{width}x{height}");
        }
    }

    /// Tylko czyta to, co akurat jest w systemie; niczym nie steruje.
    #[test]
    fn reads_the_system_without_touching_it() {
        let (sender, seen) = channel();
        let _media = Media::start(move |now| drop(sender.send(now)));
        for one in seen.recv_timeout(Duration::from_secs(3)).unwrap_or_default() {
            assert!(!one.app.is_empty() && one.duration.checked_add(one.position()).is_some());
        }
    }

    /// Obrazek przechodzi całą drogę: odczyt, zmniejszenie, JPEG.
    #[test]
    fn cover_is_shrunk_to_jpeg() {
        let _com = Com::new();
        let make = || -> Result<IRandomAccessStream> {
            let stream = InMemoryRandomAccessStream::new()?;
            let encoder = wait(&BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId()?, &stream)?)?;
            let pixels = vec![200; 960 * 540 * 4];
            encoder.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, 960, 540, 96.0, 96.0, &pixels)?;
            encoder.FlushAsync()?.get()?;
            stream.cast()
        };
        let jpeg = shrink(&make().unwrap()).unwrap();
        assert_eq!(jpeg[..3], [0xff, 0xd8, 0xff]);
        assert!(jpeg.len() < 40_000);
    }
}
