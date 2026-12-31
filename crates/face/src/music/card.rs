//! Okienko muzyki: duża okładka, miejsce w utworze, przyciski, losowo i w kółko oraz głośność samego odtwarzacza.
//! W wyspie okładka przylatuje z pigułki i staje z lewej.

use super::{spinner_of, toggle_sign, Data, Loudness, Sleeve, NEXT, NOTE, PREVIOUS};
use crate::{
    album::{self, Key as Page},
    keys,
    level::{self, speaker, At, Hand, Level, Order},
    popup::{gear, Frame, Mark, Popup, ROOM},
    theme,
    touch::{grown, pose, Pose, REST},
    wheel::Wheel,
    Tell,
};
use canvas::{
    color::{black, white},
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat, Point},
    layout::measure,
    node::{blank, column, icon, part, row, spring, stack, text, Id, Len, Node, Pack, Place, Role, Side},
    stage::{Cx, Key, View},
    text::{Align, Type},
};
use serde::{Deserialize, Serialize};
use words::pick;

const SHUFFLE: &str = r#"<svg viewBox="0 0 20 20"><path class="up" d="M2.8 14h1.9c1.7 0 2.7-.8 3.6-2.2l2.4-3.6C11.6 6.8 12.6 6 14.3 6H17M14.8 3.8 17 6l-2.2 2.2"/><path class="down" d="M2.8 6h1.9c1.7 0 2.7.8 3.6 2.2M10.7 11.8c.9 1.4 1.9 2.2 3.6 2.2H17M14.8 11.8 17 14l-2.2 2.2"/></svg>"#;
/// Jedynka w środku znaczy, że w kółko leci ten sam utwór.
const REPEAT: &str = r#"<svg viewBox="0 0 20 20"><g class="loop"><path d="M2.8 9.4V8a3.2 3.2 0 0 1 3.2-3.2h10.6M14.4 2.6l2.2 2.2-2.2 2.2"/><path d="M17.2 10.6V12a3.2 3.2 0 0 1-3.2 3.2H3.4M5.6 17.4l-2.2-2.2L5.6 13"/></g><path class="once" d="m9.2 8.9 1.3-1v4.4"/></svg>"#;
const CROSS: &str = r#"<svg viewBox="0 0 20 20"><path d="m6 6 8 8m0-8-8 8"/></svg>"#;

/// Co się powtarza.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Again {
    Off,
    All,
    One,
}

/// Losowa kolejność i powtarzanie, ze zdarzenia `music-modes`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Modes {
    /// Odtwarzacz, którego to dotyczy: ten sam co w `track.id`.
    pub id: Option<String>,
    pub can: CanMode,
    pub shuffle: Option<bool>,
    pub repeat: Option<Again>,
    /// Tylko przy Aeri: `ready`, `off`, `waiting` albo `strange`.
    pub remote: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CanMode {
    pub shuffle: bool,
    pub repeat: bool,
}

/// Do czego prowadzi kliknięcie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Want {
    Shuffle(bool),
    Repeat(Again),
}

/// O co człowiek prosi. Po każdym z poleceń dla odtwarzacza program woła [`Card::answered`].
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Stan od nowa: `music_state`, `music_volume` i `music_modes`.
    Ask,
    /// Samo `music_modes`: przełącznik w Aeri można było włączyć przed chwilą.
    AskModes,
    /// `play`, `pause`, `next` albo `previous` (`music_press`).
    Press { id: String, press: &'static str },
    /// `music_press` z `press: "seek"` i miejscem w milisekundach.
    Seek { id: String, at: f64 },
    /// `music_press` z `press: "shuffle"` i `on` albo `press: "repeat"` i `mode`.
    Mode { id: String, want: Want },
    /// Głośność samego odtwarzacza (`music_level`).
    Level { id: String, level: u8 },
    /// `music_mute`.
    Mute { id: String, muted: bool },
    /// Kółko nad okładką (`music_turn`).
    Turn { id: String, by: i32 },
    /// Puść muzykę (`music_play`).
    Play,
    /// Pokaż odtwarzacz (`music_open`).
    Open(Option<String>),
    /// `music_quit`.
    Quit,
    /// Człowiek nie chce więcej czytać o przełączniku w Aeri; program zapamiętuje to i oddaje przez [`Card::dismiss`].
    Dismiss,
    /// `widget_settings` z nazwą `music`.
    Settings,
    /// `close_popup`.
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Toggle,
    Skip(&'static str),
    Seek(Hand),
    Mode(usize),
    Level(Hand),
    Mute,
    /// Kółko; `true` nad okładką, na której widać wtedy głośność.
    Roll(f32, bool),
    Enough,
    Act(Act),
}

/// Kłopot na ekranie. Drobny, od kółka i suwaka, nie zabiera miejsca poważniejszemu.
struct Trouble {
    words: String,
    minor: bool,
    /// Nie dało się otworzyć odtwarzacza, więc pomóc może wybór innego.
    opening: bool,
}

/// Kliknięte, ale jeszcze niepotwierdzone. Od razu widać skutek.
#[derive(Clone, PartialEq)]
struct Asked {
    id: String,
    want: Want,
    /// Co już poszło do odtwarzacza.
    sent: Want,
}

/// Ręka na suwaku utworu. Bez utworu: zaczął się już inny, więc to, co robi, nie jest dla niego.
struct Pull {
    song: Option<String>,
    at: f64,
}

pub struct Card {
    frame: Frame,
    tell: Tell<Act>,
    data: Data,
    /// Kiedy program podał miejsce w utworze.
    seen: f64,
    /// Przycisk reaguje od razu, a prawdziwy stan przychodzi później.
    playing: bool,
    sleeve: Sleeve,
    pull: Option<Pull>,
    modes: Option<Modes>,
    asked: [Option<Asked>; 2],
    dismissed: bool,
    loud: Option<Loudness>,
    volume: Level,
    wheel: Wheel,
    /// Kółko kręci się nad okładką, a nie nad suwakiem.
    covered: bool,
    trouble: Option<Trouble>,
}

fn song(data: &Data) -> Option<String> {
    data.track.as_ref().map(|track| [&*track.id, &*track.title, &*track.artist].join("\n"))
}

fn clock(ms: f64) -> String {
    let seconds = (ms / 1000.0).max(0.0) as u64;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

impl Card {
    pub fn new(tell: Tell<Act>) -> Self {
        Card {
            frame: Frame::hugging(), tell, data: Data::default(), seen: 0.0, playing: false, sleeve: Sleeve::default(), pull: None, modes: None, asked: [None, None],
            dismissed: false, loud: None, volume: Level::default(), wheel: Wheel::default(), covered: false, trouble: None,
        }
    }

    /// `music_state` i zdarzenie `music`. `now` to zegar okien, bo od tej chwili liczy się miejsce w utworze.
    pub fn set(&mut self, data: Data, now: f64) {
        match &mut self.pull {
            Some(_) if data.track.is_none() => self.pull = None, // suwaka już nie ma
            Some(pull) if pull.song != song(&data) => pull.song = None,
            _ => {}
        }
        if let Some(cover) = data.track.as_ref().and_then(|track| track.cover.clone()) {
            album::retry(&Page::Cover(cover));
        }
        self.playing = data.track.as_ref().is_some_and(|track| track.playing);
        (self.data, self.seen) = (data, now);
        self.forget_strangers();
    }

    /// `music_volume` i zdarzenie `music-volume`; puste, gdy odtwarzacz nie otworzył jeszcze dźwięku.
    pub fn loudness(&mut self, loud: Option<Loudness>, now: f64) {
        let at = loud.as_ref().map(|loud| At { level: loud.level, muted: loud.muted });
        if self.loud.as_ref().map(|loud| &loud.player) != loud.as_ref().map(|loud| &loud.player) {
            self.volume.replace(at);
            self.wheel.drop();
        }
        self.loud = loud;
        if let Some(at) = at {
            self.volume.show(at, now);
        }
    }

    /// `music_modes` i zdarzenie `music-modes`.
    pub fn modes(&mut self, modes: Option<Modes>) {
        self.modes = modes;
    }

    /// Człowiek odesłał kiedyś zdanie o przełączniku w Aeri (dotąd `music-aeri-switch` w pamięci strony).
    pub fn dismiss(&mut self, dismissed: bool) {
        self.dismissed = dismissed;
    }

    /// Polecenie się skończyło. `false` znaczy, że odtwarzacz nie pokazał zmiany.
    pub fn answered(&mut self, act: &Act, answer: Result<bool, String>, now: f64) {
        match act {
            Act::Level { id, .. } | Act::Mute { id, .. } | Act::Turn { id, .. } => {
                let mine = self.loud.as_ref().is_some_and(|loud| loud.player == *id);
                if let (Err(words), true) = (&answer, mine) {
                    let at = self.loud.as_ref().map(|loud| At { level: loud.level, muted: loud.muted }).unwrap_or_default();
                    self.volume.show(at, now); // wraca to, co jest naprawdę
                    self.trouble = Some(Trouble { words: words.clone(), minor: !matches!(act, Act::Mute { .. }), opening: false });
                }
                if matches!(act, Act::Turn { .. }) {
                    if let Some(by) = self.wheel.sent() {
                        self.turn(by);
                    }
                } else if let Some(order) = self.volume.answered(now) {
                    self.order(order);
                }
            }
            Act::Mode { id, want } => self.mode_answered(id, *want, answer),
            Act::Press { .. } | Act::Seek { .. } | Act::Play | Act::Open(_) | Act::Quit => {
                if let Err(words) = answer {
                    self.playing = self.data.track.as_ref().is_some_and(|track| track.playing);
                    self.trouble = Some(Trouble { words, minor: false, opening: matches!(act, Act::Play | Act::Open(_)) });
                }
            }
            _ => {}
        }
    }

    fn act(&self, act: Act) {
        (self.tell)(act);
    }

    /// Nowe polecenie zabiera z ekranu poprzedni kłopot, a drobne tylko drobny.
    fn clear(&mut self, minor: bool) {
        if !minor || self.trouble.as_ref().is_some_and(|trouble| trouble.minor) {
            self.trouble = None;
        }
    }

    fn id(&self) -> Option<String> {
        self.data.track.as_ref().map(|track| track.id.clone())
    }

    /* ---- głośność ---- */

    /// Każde polecenie mówi, czyją głośność było widać. Gdy gra już kto inny, program je pominie.
    fn order(&mut self, order: Order) {
        let Some(id) = self.loud.as_ref().map(|loud| loud.player.clone()) else { return };
        self.clear(matches!(order, Order::Level(_)));
        self.act(match order {
            Order::Level(level) => Act::Level { id, level },
            Order::Mute(muted) => Act::Mute { id, muted },
        });
    }

    fn turn(&mut self, by: i32) {
        match self.loud.as_ref().map(|loud| loud.player.clone()) {
            Some(id) => {
                self.clear(true);
                self.act(Act::Turn { id, by });
            }
            None => {
                self.wheel.drop();
                self.wheel.sent();
            }
        }
    }

    /* ---- losowo i w kółko ---- */

    /// Gra już kto inny, więc reszta kliknięć przepada.
    fn forget_strangers(&mut self) {
        let id = self.id();
        for asked in &mut self.asked {
            if asked.as_ref().is_some_and(|asked| Some(&asked.id) != id.as_ref()) {
                *asked = None;
            }
        }
    }

    /// Wiadomość o poprzednim odtwarzaczu się nie liczy.
    fn current(&self) -> Option<&Modes> {
        self.modes.as_ref().filter(|modes| modes.id.is_some() && modes.id == self.id())
    }

    fn known(&self, kind: usize) -> Option<Want> {
        let now = self.current()?;
        if kind == 0 { now.shuffle.map(Want::Shuffle) } else { now.repeat.map(Want::Repeat) }
    }

    fn shown(&self, kind: usize) -> Option<Want> {
        self.asked[kind].as_ref().map(|asked| asked.want).or_else(|| self.known(kind))
    }

    /// W drodze jest najwyżej jedno polecenie na przycisk. Szybkie kliknięcia się nie gubią: liczy się ostatnie.
    fn ask(&mut self, kind: usize) {
        let want = match (kind, self.shown(kind)) {
            (0, now) => Want::Shuffle(now != Some(Want::Shuffle(true))),
            (_, Some(Want::Repeat(Again::All))) => Want::Repeat(Again::One),
            (_, Some(Want::Repeat(Again::One))) => Want::Repeat(Again::Off),
            _ => Want::Repeat(Again::All),
        };
        if let Some(asked) = &mut self.asked[kind] {
            asked.want = want;
            return;
        }
        let Some(id) = self.id() else { return };
        self.clear(false);
        self.asked[kind] = Some(Asked { id: id.clone(), want, sent: want });
        self.act(Act::Mode { id, want });
    }

    fn mode_answered(&mut self, id: &str, want: Want, answer: Result<bool, String>) {
        let kind = usize::from(matches!(want, Want::Repeat(_)));
        let mine = self.asked[kind].as_ref().is_some_and(|asked| asked.id == id && asked.sent == want);
        // Zdarzenie bywa później niż odpowiedź, a następne kliknięcie ma liczyć od nowej wartości.
        if let (Ok(true), Some(modes)) = (&answer, self.modes.as_mut().filter(|modes| modes.id.as_deref() == Some(id))) {
            match want {
                Want::Shuffle(on) => modes.shuffle = Some(on),
                Want::Repeat(again) => modes.repeat = Some(again),
            }
        }
        if !mine {
            return;
        }
        match (answer, &mut self.asked[kind]) {
            (Ok(_), Some(asked)) if asked.want != want => {
                asked.sent = asked.want;
                let act = Act::Mode { id: id.to_owned(), want: asked.want };
                self.act(act);
            }
            (answer, asked) => {
                *asked = None;
                if let Err(words) = answer {
                    self.trouble = Some(Trouble { words, minor: false, opening: false });
                }
            }
        }
    }

    /* ---- miejsce w utworze ---- */

    fn place(&self, now: f64) -> f64 {
        self.pull.as_ref().map(|pull| pull.at).or_else(|| Some(self.data.track.as_ref()?.at(self.seen, now))).unwrap_or(0.0)
    }

    fn seek(&mut self, hand: Hand, now: f64) {
        let Some((duration, id)) = self.data.track.as_ref().map(|track| (track.duration, track.id.clone())) else {
            self.pull = None;
            return;
        };
        let last = (duration / 1000.0).floor() * 1000.0;
        match hand {
            Hand::Grip(Some(at)) | Hand::Move(at) => {
                let at = ((at as f64 * duration / 1000.0).round() * 1000.0).min(last);
                match &mut self.pull {
                    Some(pull) => pull.at = at,
                    None => self.pull = Some(Pull { song: song(&self.data), at }),
                }
            }
            Hand::Free => {
                if let Some(pull) = self.pull.take().filter(|pull| pull.song.is_some()) {
                    self.jump(id, pull.at, now);
                }
            }
            Hand::Step(by) => {
                let far = match by.abs() {
                    1 => 1000.0,
                    10 => (duration / 10.0).max(1000.0),
                    _ => duration,
                };
                let at = (((self.place(now) + far * by.signum() as f64) / 1000.0).round() * 1000.0).clamp(0.0, last);
                self.jump(id, at, now);
            }
            Hand::To(at) => self.jump(id, ((at as f64 * duration / 1000.0).round() * 1000.0).clamp(0.0, last), now),
            Hand::Grip(None) | Hand::Turn(_) => {}
        }
    }

    fn jump(&mut self, id: String, at: f64, now: f64) {
        if let Some(track) = &mut self.data.track {
            (track.position, self.seen) = (at, now);
        }
        self.clear(false);
        self.act(Act::Seek { id, at });
    }

    /* ---- części karty ---- */

    fn open_name(&self) -> &'static str {
        match self.data.track.as_ref().map(|track| &*track.source) {
            Some("spotify") => pick("Otwórz Spotify", "Open Spotify"),
            Some("aeri") => pick("Otwórz Aeri", "Open Aeri"),
            _ => pick("Otwórz YouTube Music", "Open YouTube Music"),
        }
    }

    fn open(&self) -> Msg {
        Msg::Act(Act::Open(self.id()))
    }

    fn cover(&mut self, cx: &mut Cx, side: f32, isle: bool) -> Node<Msg> {
        let (id, theme) = (Id::from("cover"), theme::now());
        let round = if isle { 16.0 } else { 14.0 };
        let turning = self.wheel.turning(cx) && self.covered && self.loud.is_some();
        let sheets = self.sleeve.sheets(cx, id.of("fade"), side, round);
        let note = icon(NOTE, if isle { 40.0 } else { 72.0 }).stroke(1.0).opacity(0.5);
        let mut cover = stack([note]).size(side, side).round(round).fill(theme.shade).shadow(0.0, 2.0, 10.0, black(0.26)).kids(sheets);
        // Przyciemnienie sprawia, że głośność widać także na białej okładce.
        let shown = cx.on(id.of("loud"), turning, over(if turning { 120.0 } else { 300.0 }, PLAIN));
        if let Some(loud) = self.loud.as_ref().filter(|_| shown > 0.0) {
            let heard = if loud.muted { 0 } else { loud.level };
            let bar = row([blank().w(Len::Part(heard as f32 / 100.0)).fill(white(1.0))]).align(Side::Stretch).w(Len::Part(0.56)).h(5.0).round(3.0).clip().fill(white(0.3)).own(Side::Center);
            let size = if isle { 28.0 } else { 46.0 };
            let number = text(format!("{heard}%")).font(size, 600).line(size).tabular().text_align(Align::Center);
            cover = cover.kid(column([number, bar]).pack(Pack::Center).gap(if isle { 8.0 } else { 12.0 }).round(round).fill(black(0.54)).ink(white(1.0)).opacity(shown).off().over().layer());
        }
        let wheel = self.loud.is_some().then(|| pick("Kółko myszy zmienia głośność", "The mouse wheel changes the volume"));
        let tip = if turning { String::new() } else { [Some(self.open_name()), wheel].into_iter().flatten().collect::<Vec<_>>().join("\n") };
        cover.id(id).click(self.open()).wheel(|by| Msg::Roll(by, true)).tip(tip).role(Role::Button, pick("Pokaż odtwarzacz", "Show the player"))
    }

    fn names(&self, cx: &Cx, isle: bool) -> Node<Msg> {
        let theme = theme::now();
        let Some(track) = &self.data.track else { return blank() };
        let album = (track.album != track.title).then_some(&track.album);
        let artist = [Some(&track.artist), album].into_iter().flatten().filter(|part| !part.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
        // Ucięty napis zaczyna się od brzegu, bo środek nie ma wtedy czego wyśrodkować.
        let side = |words: &str, size: f32, weight: u16| {
            let fits = cx.words().width(words, Type { size, weight, ..Type::default() }) <= cx.size.w - 2.0 * ROOM.0 - 34.0;
            if isle || !fits { Align::Start } else { Align::Center }
        };
        let (size, line, pad) = if isle { (18.0, 24.0, Edges::css(4.0, 26.0, 0.0, 0.0)) } else { (16.0, 21.6, Edges::css(13.0, 4.0, 0.0, 4.0)) };
        let title = text(&track.title).font(size, 600).line(line).text_align(side(&track.title, size, 600)).tip(&track.title);
        let artist = text(&artist).line(17.55).text_align(side(&artist, 13.0, 400)).ink(theme.muted).min_h(18.0).margin(Edges::css(1.0, 0.0, 0.0, 0.0)).tip(artist);
        column([title, artist]).pad(pad)
    }

    fn line(&mut self, cx: &mut Cx, isle: bool) -> Option<Node<Msg>> {
        let track = self.data.track.as_ref().filter(|track| track.duration > 0.0)?;
        let (duration, seek) = (track.duration, track.can.seek);
        let at = self.place(cx.now);
        if track.playing && self.pull.is_none() && self.frame.is_open() {
            cx.later(1005.0 - at % 1000.0);
        }
        let id = Id::from("seek");
        let slider = level::thin(cx, id, (at / duration) as f32, seek.then_some(Msg::Seek as fn(Hand) -> Msg));
        let slider = slider.role(Role::Slider, pick("Miejsce w utworze", "Position in the track")).value(clock(at)).range(at as f32, 0.0, duration as f32);
        let slider = slider.when(seek, |node| node.slide(move |to| Msg::Seek(Hand::To(to / duration as f32))));
        let small = |words: String| text(words).font(11.5, 400).tabular().ink(theme::now().muted);
        let times = row([small(clock(at)), spring(), small(clock(duration))]).margin(Edges::css(-2.0, 0.0, 0.0, 0.0));
        Some(column([slider, times]).pad(if isle { Edges::css(12.0, 0.0, 8.0, 0.0) } else { Edges::css(6.0, 4.0, 0.0, 4.0) }))
    }

    fn keys(&mut self, cx: &mut Cx, isle: bool) -> Node<Msg> {
        let theme = theme::now();
        let can = self.data.track.as_ref().map(|track| track.can.clone()).unwrap_or_default();
        let playing = self.data.track.as_ref().is_some_and(|track| track.playing);
        let modes = self.current().map(|modes| modes.can).unwrap_or_default();
        let any = modes.shuffle || modes.repeat;
        let round = if isle { 40.0 } else { 44.0 };

        let mut keys = Vec::new();
        if modes.shuffle {
            keys.push(self.mode(cx, 0, isle));
        }
        for (name, sign, words, able) in [("previous", PREVIOUS, pick("Poprzedni", "Previous"), can.previous), ("toggle", "", if playing { pick("Pauza", "Pause") } else { pick("Graj", "Play") }, if playing { can.pause } else { can.play }), ("next", NEXT, pick("Następny", "Next"), can.next)] {
            let id = Id::from(name);
            let (hovered, pressed) = (able && cx.hovered(id), able && cx.pressed(id));
            let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
            let (side, sign, up, down) = match name {
                "toggle" => (if isle { 48.0 } else { 56.0 }, toggle_sign(cx.on(id.of("morph"), self.playing, over(280.0, EASE)), 28.0), grown(1.15), grown(0.84)),
                "next" => (round, icon(sign, 24.0), Pose { x: 2.0, size: 1.1, ..REST }, Pose { x: 5.0, size: 0.9, ..REST }),
                _ => (round, icon(sign, 24.0), Pose { x: -2.0, size: 1.1, ..REST }, Pose { x: -5.0, size: 0.9, ..REST }),
            };
            let sign = sign.mat(pose(cx, id.of("sign"), hovered, pressed, up, down));
            let node = stack([sign]).size(side, side).round(side / 2.0);
            let node = if name == "toggle" { node.fill(theme.primary).ink(theme.on_primary).mat(Mat::scale(1.0 + 0.05 * near, 1.0 + 0.05 * near)) } else { node.fill(theme.raised.fade(near)) };
            let node = node.id(id).opacity(if able { 1.0 } else { 0.35 }).layer().tip(words).role(Role::Button, words);
            keys.push(if able { node.click(if name == "toggle" { Msg::Toggle } else { Msg::Skip(name) }) } else { node });
        }
        if modes.repeat {
            keys.push(self.mode(cx, 1, isle));
        }
        let keys = row(keys);
        if isle {
            keys.gap(6.0).margin(Edges::css(0.0, 0.0, 0.0, -8.0))
        } else {
            keys.gap(if any { 7.0 } else { 14.0 }).pack(Pack::Center).pad(Edges::css(2.0, 0.0, 12.0, 0.0))
        }
    }

    fn mode(&mut self, cx: &mut Cx, kind: usize, isle: bool) -> Node<Msg> {
        let (id, theme) = (Id::from(["shuffle", "repeat"][kind]), theme::now());
        let now = self.shown(kind);
        let on = !matches!(now, None | Some(Want::Shuffle(false) | Want::Repeat(Again::Off)));
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
        let ink = cx.tint(id.of("ink"), if on { theme.accent } else if hovered { theme.text } else { theme.muted }, over(140.0, PLAIN));
        let sign = if kind == 0 {
            let far = cx.on(id.of("far"), hovered, canvas::curve::SPRING);
            icon(SHUFFLE, 21.0).part(part("up").mat(Mat::shift(far, -far))).part(part("down").mat(Mat::shift(far, far)))
        } else {
            let turn = 180.0 * cx.on(id.of("turn"), hovered, canvas::curve::SPRING);
            let one = now == Some(Want::Repeat(Again::One));
            let (seen, size) = (cx.on(id.of("one"), one, over(160.0, PLAIN)), 0.4 + 0.6 * cx.on(id.of("size"), one, over(220.0, EASE)));
            icon(REPEAT, 21.0).part(part("loop").mat(Mat::turn(turn).around(Point { x: 10.0, y: 10.0 }))).part(part("once").opacity(seen).mat(Mat::scale(size, size).around(Point { x: 9.85, y: 10.1 })))
        };
        let dot = cx.on(id.of("dot"), on, over(220.0, EASE));
        let dot = blank().size(4.0, 4.0).round(2.0).fill(ink).mat(Mat::scale(dot, dot)).place(Place { b: Some(4.0), ..Place::default() });
        let side = if isle { 34.0 } else { 44.0 };
        // Co jest teraz i co zrobi kliknięcie.
        let tip = match now {
            Some(Want::Shuffle(true)) => pick("Losowa kolejność jest włączona. Kliknij, żeby grać po kolei.", "Shuffle is on. Click to play in order."),
            Some(Want::Shuffle(false)) => pick("Utwory grają po kolei. Kliknij, żeby grać losowo.", "Playing in order. Click to shuffle."),
            Some(Want::Repeat(Again::Off)) => pick("Powtarzanie jest wyłączone. Kliknij, żeby powtarzać całą listę.", "Repeat is off. Click to repeat the whole queue."),
            Some(Want::Repeat(Again::All)) => pick("Powtarza się cała lista. Kliknij, żeby powtarzać ten utwór.", "The whole queue repeats. Click to repeat this track."),
            Some(Want::Repeat(Again::One)) => pick("Powtarza się ten utwór. Kliknij, żeby wyłączyć powtarzanie.", "This track repeats. Click to turn repeat off."),
            None if kind == 0 => pick("Kliknij, żeby grać losowo.", "Click to shuffle."),
            None => pick("Kliknij, żeby powtarzać całą listę.", "Click to repeat the whole queue."),
        };
        let name = match now {
            Some(Want::Repeat(again)) => format!("{}: {}", pick("Powtarzanie", "Repeat"), match again {
                Again::Off => pick("wyłączone", "off"),
                Again::All => pick("cała lista", "whole queue"),
                Again::One => pick("ten utwór", "this track"),
            }),
            _ if kind == 1 => pick("Powtarzanie", "Repeat").to_owned(),
            _ => pick("Losowa kolejność", "Shuffle").to_owned(),
        };
        let node = stack([sign, dot]).size(side, side).round(side / 2.0).fill(theme.raised.fade(near)).ink(ink).layer();
        node.id(id).click(Msg::Mode(kind)).tip(tip).role(if now.is_some() { Role::Switch(on) } else { Role::Button }, name)
    }

    fn volume(&mut self, cx: &mut Cx, isle: bool) -> Option<Node<Msg>> {
        self.loud.as_ref()?;
        let (id, theme, at) = (Id::from("mute"), theme::now(), self.volume.at());
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
        let size = if cx.pressed(id) { 0.86 } else { 1.0 };
        let sign = speaker(cx, id.of("sign"), at, 20.0, hovered).mat(Mat::scale(size, size));
        let mute = stack([sign]).size(30.0, 30.0).round(15.0).margin(Edges::sides(-3.0, 0.0)).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).layer();
        let name = pick("Wycisz odtwarzacz", "Mute the player");
        let mute = mute.id(id).click(Msg::Mute).tip(if at.muted { pick("Włącz dźwięk odtwarzacza", "Unmute the player") } else { name }).role(Role::Switch(at.muted), name);

        let id = Id::from("level");
        let slider = level::thin(cx, id, at.level as f32 / 100.0, Some(Msg::Level)).range(at.level as f32, 0.0, 100.0).slide(|to| Msg::Level(Hand::To(to / 100.0)));
        let slider = slider.role(Role::Slider, pick("Głośność odtwarzacza", "Player volume")).value(format!("{}%{}", at.level, if at.muted { pick(", wyciszone", ", muted") } else { "" }));
        let heard = if at.muted { 0 } else { at.level };
        let percent = text(format!("{heard}%")).font(11.5, 400).tabular().ink(theme.muted).w(36.0).text_align(Align::End);
        let pad = if isle { Edges::css(0.0, 0.0, 12.0, 0.0) } else { Edges::css(0.0, 4.0, 12.0, 0.0) };
        Some(row([mute, slider.flex().opacity(if at.muted { 0.45 } else { 1.0 }), percent]).gap(8.0).pad(pad).id("volume").wheel(|by| Msg::Roll(by, false)))
    }

    /// Aeri mówi o losowej kolejności i powtarzaniu tylko wtedy, gdy człowiek na to pozwoli.
    fn switch(&mut self, cx: &mut Cx) -> Option<Node<Msg>> {
        let theme = theme::now();
        let remote = self.current()?.remote.clone()?;
        let off = remote == "off" && !self.dismissed;
        if !off && remote != "strange" {
            return None;
        }
        let words = if off {
            pick("Losowanie i powtarzanie włączysz w Aeri: Ustawienia › Połączenia › Stream Deck. Sterować nim mogą wtedy też inne programy.",
                "Shuffle and repeat need a switch in Aeri: Settings › Connections › Stream Deck. Other programs can then control the player too.")
        } else {
            pick("Aeri nie odpowiada na polecenia Dockyard, więc losową kolejność i powtarzanie zmienisz tylko w nim.", "Aeri does not answer Dockyard, so shuffle and repeat can be changed only there.")
        };
        let words = text(words).font(11.5, 400).line(16.1).lines(0).flex();
        let mut all = row([words]).gap(6.0).align(Side::Start).pad(Edges::css(0.0, 0.0, 12.0, 4.0)).ink(theme.muted);
        if off {
            let id = Id::from("enough");
            let hovered = cx.hovered(id);
            let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
            let name = pick("Nie pokazuj więcej", "Do not show again");
            let cross = stack([icon(CROSS, 15.0)]).size(23.0, 23.0).round(11.5).margin(Edges::css(-3.0, 0.0, 0.0, 0.0)).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near));
            all = all.kid(cross.id(id).click(Msg::Enough).tip(name).role(Role::Button, name));
        }
        Some(all)
    }

    fn play(&mut self, cx: &mut Cx, isle: bool) -> Node<Msg> {
        let (id, theme, starting) = (Id::from("play"), theme::now(), self.data.starting);
        let (hovered, pressed) = (cx.hovered(id), !starting && cx.pressed(id));
        let size = pose(cx, id.of("disc"), hovered, pressed, grown(1.07), grown(0.94));
        let (ink, fill) = if starting { (theme.text, theme.raised) } else { (theme.on_primary, theme.primary) };
        let mut disc = stack([toggle_sign(0.0, 32.0)]).size(68.0, 68.0).round(34.0).fill(fill).ink(ink).own(Side::Center).layer().mat(size);
        if starting {
            disc = disc.kid(spinner_of(cx, 76.0, 2.5, theme.accent).place(Place { l: Some(-4.0), t: Some(-4.0), ..Place::default() }));
        }
        let words = if starting { pick("Uruchamiam…", "Starting…") } else { pick("Puść muzykę", "Play music") };
        let node = column([disc, text(words).font(15.0, 600).text_align(Align::Center)]).gap(12.0).pad(Edges::css(14.0, 12.0, 20.0, 12.0)).margin(if isle { Edges::css(14.0, 8.0, 0.0, 8.0) } else { Edges::sides(0.0, 8.0) }).round(16.0);
        node.id(id).role(Role::Button, words).when(!starting, |node| node.click(Msg::Act(Act::Play)))
    }

    /// Szary przycisk z napisem; `small` to ten w kłopocie.
    fn plain(&mut self, cx: &mut Cx, name: &str, words: &str, small: bool, message: Msg) -> Node<Msg> {
        let (size, weight, pad, round) = if small { (12.0, 600, Edges::sides(5.0, 12.0), 13.0) } else { (13.0, 400, Edges::sides(9.0, 12.0), 12.0) };
        let (id, theme) = (Id::from(name), theme::now());
        let hovered = cx.hovered(id);
        let fill = cx.tint(id.of("fill"), if hovered { theme.edge } else { theme.raised }, over(140.0, PLAIN));
        let node = row([text(words).font(size, weight).text_align(Align::Center).grow(1.0)]).pad(pad).round(round).fill(fill);
        node.id(id).click(message).role(Role::Button, words)
    }

    fn windows(&mut self, cx: &mut Cx, isle: bool) -> Node<Msg> {
        let quits = self.data.player && self.data.track.as_ref().is_none_or(|track| matches!(&*track.source, "own" | "aeri"));
        let (name, open) = (self.open_name(), self.open());
        let mut all = vec![self.plain(cx, "open", name, false, open).grow(1.0)];
        if quits {
            all.push(self.plain(cx, "quit", pick("Zakończ", "Quit"), false, Msg::Act(Act::Quit)).grow(1.0));
        }
        row(all).gap(8.0).pad(if isle { Edges::css(0.0, 18.0, 16.0, 18.0) } else { Edges::css(0.0, 12.0, 12.0, 12.0) })
    }

    fn fault(&mut self, cx: &mut Cx) -> Option<Node<Msg>> {
        let theme = theme::now();
        let (words, opening) = self.trouble.as_ref().map(|trouble| (trouble.words.clone(), trouble.opening))?;
        let mut all = column([text(words).font(12.0, 400).line(16.8).lines(0).ink(theme.danger)]).margin(Edges::css(0.0, 12.0, 12.0, 12.0)).pad(Edges::css(9.0, 12.0, 10.0, 12.0)).round(12.0).fill(theme.danger_soft);
        if opening {
            let change = self.plain(cx, "change", pick("Wybierz, gdzie otwierać muzykę", "Choose where the music opens"), true, Msg::Act(Act::Settings));
            all = all.kid(change.own(Side::Start).margin(Edges::css(7.0, 0.0, 0.0, 0.0)));
        }
        Some(all)
    }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, _: &mut Cx) {
        (self.pull, self.trouble) = (None, None);
        // O zamknięciu cichego okna przeglądarki nikt nie dał znać.
        self.act(Act::Ask);
    }
    fn closed(&mut self, _: &mut Cx) {
        self.volume.release();
        self.pull = None;
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        cx.ink = theme::now().text;
        self.volume.tick(cx);
        self.sleeve.turn(self.data.track.as_ref().and_then(|track| track.cover.as_ref()));
        let isle = theme::look().style.bar.island;
        let name = pick("Ustawienia widgetu", "Widget settings");
        let setup = gear(cx, "setup", name, Msg::Act(Act::Settings));
        let header = if isle {
            row([setup]).place(Place { t: Some(13.0), r: Some(15.0), ..Place::default() }).layer()
        } else {
            row([text(pick("Muzyka", "Music")).font(15.0, 600).grow(1.0), setup]).gap(9.0).pad(Edges::css(14.0, 16.0, 4.0, 16.0))
        };

        let playing = self.data.track.is_some();
        let main = match (playing, isle) {
            (false, _) => self.play(cx, isle),
            (true, true) => {
                let side = column([self.names(cx, true), spring(), self.keys(cx, true)]).h(104.0).grow(1.0).w(0.0);
                let rest = column([]).kids(self.line(cx, true)).kids(self.volume(cx, true)).kids(self.switch(cx));
                let (side, rest) = (self.frame.beside(cx, side), self.frame.beside(cx, rest));
                let cover = self.cover(cx, 104.0, true);
                let cover = self.frame.fly(cx, Mark::Cover, "flight", cover);
                column([row([cover, side]).gap(16.0).align(Side::Start), rest]).pad(Edges::css(18.0, 18.0, 0.0, 18.0))
            }
            (true, false) => column([self.names(cx, false)]).kids(self.line(cx, false)).kid(self.keys(cx, false)).kids(self.volume(cx, false)).kids(self.switch(cx)),
        };
        let windows = self.windows(cx, isle);
        let fault = self.fault(cx);
        let main = if playing && !isle {
            // Gdy brakuje miejsca, na przykład na niskim ekranie, zmniejsza się okładka, a nie przyciski.
            let wide = cx.size.w - 2.0 * ROOM.0 - 2.0;
            let high = |node: &Node<Msg>, wide: f32| measure(node, Some(wide - node.lay.margin.across()), cx.words()).h + node.lay.margin.down();
            let taken = 8.0 + high(&header, wide) + high(&main, wide - 24.0) + high(&windows, wide) + fault.as_ref().map_or(0.0, |fault| high(fault, wide));
            let side = (cx.size.h - 2.0 * ROOM.1 - 2.0 - taken).floor().min(wide - 24.0).max(120.0);
            let cover = self.cover(cx, side, false);
            column([row([cover]).pack(Pack::Center), main]).pad(Edges::css(8.0, 12.0, 0.0, 12.0))
        } else {
            main
        };
        let main = if playing && isle { main } else { self.frame.enter(cx, main) };
        let mut all = vec![self.frame.enter(cx, header), main];
        all.extend([Some(windows), fault].into_iter().flatten().map(|kid| self.frame.enter(cx, kid)));
        self.frame.node(cx, all)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let now = cx.now;
        match message {
            Msg::Toggle => {
                let Some(track) = &self.data.track else { return };
                let (id, press) = (track.id.clone(), if track.playing { "pause" } else { "play" });
                self.playing = !track.playing;
                self.clear(false);
                self.act(Act::Press { id, press });
            }
            Msg::Skip(press) => {
                let Some(id) = self.id() else { return };
                self.clear(false);
                self.act(Act::Press { id, press });
            }
            Msg::Seek(hand) => self.seek(hand, now),
            Msg::Mode(kind) => self.ask(kind),
            Msg::Level(hand) => {
                if let Some(order) = self.volume.hand(hand, now) {
                    self.order(order);
                }
            }
            Msg::Mute => {
                if let Some(order) = self.volume.mute(now) {
                    self.order(order);
                }
            }
            Msg::Roll(notches, covered) => {
                self.covered = covered;
                if let Some(by) = self.wheel.roll(notches, now) {
                    self.turn(by);
                }
            }
            Msg::Enough => {
                self.dismissed = true;
                self.act(Act::Dismiss);
                // Klawiatura zostaje obok, a nie na początku karty.
                if cx.focused("enough") {
                    cx.focus(if self.loud.is_some() { "mute" } else { "toggle" });
                }
            }
            Msg::Act(act) => {
                if matches!(act, Act::Play | Act::Open(_) | Act::Quit) {
                    self.wheel.settle();
                    self.clear(false);
                }
                self.act(act);
            }
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let Key::Down(code, _) = key else { return false };
        if code == keys::ESCAPE {
            self.act(Act::Close);
            return true;
        }
        let Some(by) = level::step(code) else { return false };
        if cx.focused("level") {
            self.update(Msg::Level(Hand::Step(by)), cx);
        } else if cx.focused("seek") {
            self.update(Msg::Seek(Hand::Step(by)), cx);
        } else {
            return false;
        }
        true
    }

    fn focus(&mut self, has: bool, _: &mut Cx) {
        if has {
            self.act(Act::AskModes);
        } else {
            self.volume.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, Size}, gfx::Gfx, stage::{Button, Deed, Mods, Pointer, Stage}};
    use serde_json::{json, Value};
    use std::{cell::RefCell, rc::Rc};

    const AERI: &str = "ytm-rs.exe";
    const SPOTIFY: &str = "Spotify.exe";

    /// Okienko na scenie i wszystko, o co poprosiło.
    struct Play {
        stage: Stage<Card>,
        acts: Rc<RefCell<Vec<Act>>>,
        now: f64,
    }

    fn track(id: &str, title: &str, position: u32) -> Value {
        json!({ "player": true, "track": { "id": id, "title": title, "artist": "Ktoś", "album": "Płyta", "source": if id == AERI { "aeri" } else { "spotify" }, "playing": true, "position": position, "duration": 215000, "rate": 1,
            "can": { "play": true, "pause": true, "next": true, "previous": true, "seek": true } } })
    }

    impl Play {
        fn open() -> Play {
            let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
            let heard = acts.clone();
            let card = Card::new(Rc::new(move |act| heard.borrow_mut().push(act)));
            let mut play = Play { stage: Stage::new(card, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 336.0, h: 660.0 }, 1.0)), acts, now: 0.0 };
            play.stage.view.frame().open(None, &mut play.stage.cx);
            play.stage.view.opened(&mut play.stage.cx);
            play.music(track(AERI, "Przykładowy utwór", 61000));
            play.loud(AERI, 40, false);
            play.modes(AERI, json!(false), json!("off"), json!("ready"), true);
            play.wait(500.0);
            assert_eq!(play.sent(), [Act::Ask]);
            play
        }
        fn wait(&mut self, ms: f64) {
            self.stage.cx.redraw();
            let end = self.now + ms;
            while self.stage.due().is_some_and(|due| due <= end) {
                self.now = self.stage.due().unwrap().max(self.now + 1.0).min(end);
                self.stage.frame(self.now);
                if self.now >= end {
                    break;
                }
            }
            self.now = end;
        }
        fn sent(&self) -> Vec<Act> {
            self.acts.borrow_mut().drain(..).collect()
        }
        fn music(&mut self, data: Value) {
            self.stage.view.set(serde_json::from_value(data).unwrap(), self.now);
        }
        fn loud(&mut self, player: &str, level: u8, muted: bool) {
            self.stage.view.loudness(Some(Loudness { player: player.into(), level, muted }), self.now);
        }
        fn modes(&mut self, id: &str, shuffle: Value, repeat: Value, remote: Value, can: bool) {
            let modes = json!({ "id": id, "can": { "shuffle": can, "repeat": can }, "shuffle": shuffle, "repeat": repeat, "remote": remote });
            self.stage.view.modes(serde_json::from_value(modes).unwrap());
        }
        fn press(&mut self, id: &str) {
            assert!(self.stage.press(id, self.now), "nie ma przycisku {id}");
        }
        fn answer(&mut self, act: &Act, answer: Result<bool, &str>) {
            self.stage.view.answered(act, answer.map_err(str::to_owned), self.now);
            self.stage.cx.redraw();
        }
        fn says(&mut self, words: &str) -> bool {
            self.wait(1.0);
            self.stage.said().any(|said| said.contains(words))
        }
        fn spot(&self, id: &str, part: f32) -> Point {
            let r = self.stage.cx.place(id).unwrap();
            pt(r.x + 6.0 + (r.w - 12.0) * part, r.y + r.h / 2.0)
        }
        fn mouse(&mut self, what: fn(Button, Point) -> Pointer, id: &str, part: f32) {
            let spot = self.spot(id, part);
            self.stage.pointer(what(Button::Left, spot), self.now);
        }
        fn level(&self) -> At {
            self.stage.view.volume.at()
        }
        fn trouble(&self) -> &str {
            self.stage.view.trouble.as_ref().map_or("", |trouble| &trouble.words)
        }
        fn mode(&self, kind: usize) -> Option<Want> {
            self.stage.view.shown(kind)
        }
    }

    fn slide(_: Button, to: Point) -> Pointer {
        Pointer::Move(to)
    }
    fn again(id: &str, again: Again) -> Act {
        Act::Mode { id: id.into(), want: Want::Repeat(again) }
    }
    fn mix(id: &str, on: bool) -> Act {
        Act::Mode { id: id.into(), want: Want::Shuffle(on) }
    }
    fn level(id: &str, level: u8) -> Act {
        Act::Level { id: id.into(), level }
    }

    #[test]
    fn a_playing_card_wakes_once_a_second_and_a_paused_one_sleeps() {
        let mut play = Play::open();
        play.wait(3000.0);
        assert!(play.stage.due().is_some_and(|due| due - play.now > 100.0 && due - play.now < 1005.0));
        assert!(play.says("1:04"));
        let mut paused = track(AERI, "Przykładowy utwór", 61000);
        paused["track"]["playing"] = json!(false);
        play.music(paused);
        play.wait(1000.0);
        assert_eq!(play.stage.due(), None);
        assert!(play.says("1:01") && play.says("3:35") && play.says("Ktoś · Płyta") && play.says("Otwórz Aeri"));
    }

    #[test]
    fn a_low_window_makes_the_cover_smaller() {
        let mut play = Play::open();
        let side = |play: &Play| play.stage.cx.place("cover").unwrap();
        assert_eq!((side(&play).w, side(&play).h), (294.0, 294.0));
        play.modes(AERI, Value::Null, Value::Null, json!("off"), false);
        play.stage.cx.size.h = 520.0;
        play.wait(1.0);
        let (cover, card) = (side(&play), play.stage.cx.place("card").unwrap());
        assert!(cover.w == cover.h && cover.w > 120.0 && cover.w < 200.0 && card.h <= 500.0, "{cover:?} {card:?}");
        assert!(play.stage.cx.place("quit").unwrap().bottom() <= card.bottom() - 12.0);
    }

    /// Szybkie kliknięcia: jedno polecenie naraz, a liczy się ostatnie.
    #[test]
    fn of_quick_clicks_the_last_one_counts() {
        let mut play = Play::open();
        for id in ["repeat", "repeat", "shuffle"] {
            play.press(id);
        }
        assert_eq!((play.mode(1), play.mode(0)), (Some(Want::Repeat(Again::One)), Some(Want::Shuffle(true))));
        assert_eq!(play.sent(), [again(AERI, Again::All), mix(AERI, true)]);
        play.answer(&again(AERI, Again::All), Ok(true));
        play.answer(&mix(AERI, true), Ok(true));
        assert_eq!(play.sent(), [again(AERI, Again::One)]);
        play.answer(&again(AERI, Again::One), Ok(true));
        assert_eq!((play.mode(1), play.mode(0), play.sent().len()), (Some(Want::Repeat(Again::One)), Some(Want::Shuffle(true)), 0));
        play.press("shuffle");
        play.answer(&mix(AERI, false), Err("Aeri nie odpowiada."));
        assert_eq!((play.mode(0), play.trouble()), (Some(Want::Shuffle(true)), "Aeri nie odpowiada."));
        play.press("repeat");
        assert_eq!(play.mode(1), Some(Want::Repeat(Again::Off)), "po jednym utworze powtarzanie się wyłącza");
        play.answer(&again(AERI, Again::Off), Ok(false));
        assert_eq!(play.mode(1), Some(Want::Repeat(Again::One)), "odtwarzaczowi, który nie pokazał zmiany, się nie wierzy");
    }

    #[test]
    fn quick_clicks_end_with_their_player() {
        for answer in [Ok(true), Err("Nie.")] {
            let mut play = Play::open();
            play.press("repeat");
            play.press("repeat");
            play.music(track(SPOTIFY, "Inny utwór", 0));
            play.modes(SPOTIFY, json!(false), json!("off"), Value::Null, true);
            assert_eq!(play.mode(1), Some(Want::Repeat(Again::Off)));
            play.answer(&again(AERI, Again::All), answer);
            assert_eq!((play.mode(1), play.trouble(), play.sent()), (Some(Want::Repeat(Again::Off)), "", vec![again(AERI, Again::All)]));
        }
    }

    #[test]
    fn what_a_player_cannot_do_is_not_there() {
        let mut play = Play::open();
        assert!(play.stage.cx.place("shuffle").is_some());
        play.modes(AERI, Value::Null, Value::Null, Value::Null, false);
        play.stage.view.loudness(None, play.now);
        play.wait(1.0);
        assert!(["shuffle", "repeat", "mute", "level", "enough"].iter().all(|id| play.stage.cx.place(*id).is_none()));
        play.stage.pointer(Pointer::Wheel(1.0, play.spot("cover", 0.5)), play.now);
        assert!(play.sent().is_empty() && play.trouble().is_empty());
        play.modes(SPOTIFY, json!(true), json!("one"), Value::Null, true);
        play.wait(1.0);
        assert!(play.stage.cx.place("shuffle").is_none(), "wiadomość o innym odtwarzaczu");
        play.modes(AERI, Value::Null, Value::Null, json!("waiting"), false);
        assert!(!play.says("Aeri nie") && !play.says("Stream Deck"));
        play.modes(AERI, Value::Null, Value::Null, json!("strange"), false);
        assert!(play.says("Aeri nie odpowiada") && play.stage.cx.place("enough").is_none());
    }

    #[test]
    fn the_words_about_the_switch_go_away_for_good() {
        let mut play = Play::open();
        play.modes(AERI, Value::Null, Value::Null, json!("off"), false);
        assert!(play.says("Stream Deck"));
        play.stage.cx.focus("enough");
        play.wait(1.0);
        play.stage.key(Key::Down(keys::ENTER, Mods::default()), play.now);
        play.wait(1.0);
        assert_eq!((play.sent(), play.stage.cx.focus_id()), (vec![Act::Dismiss], Some("mute".into())));
        assert!(!play.says("Stream Deck"));
        play.stage.view.focus(true, &mut play.stage.cx);
        assert_eq!(play.sent(), [Act::AskModes], "powrót do okna pyta Aeri od nowa");
    }

    /// Przeciąganie suwaka, w trakcie którego przychodzą spóźnione wiadomości.
    #[test]
    fn dragging_with_late_news() {
        let mut play = Play::open();
        play.mouse(Pointer::Down, "level", 0.5);
        for part in [0.6, 0.7, 0.8] {
            play.mouse(slide, "level", part);
            play.loud(AERI, 45, false);
            assert_eq!(play.level().level, (part * 100.0) as u8);
        }
        assert_eq!(play.sent(), [level(AERI, 50)]);
        play.answer(&level(AERI, 50), Ok(true));
        assert_eq!(play.sent(), [level(AERI, 80)]);
        play.answer(&level(AERI, 80), Ok(true));
        play.mouse(Pointer::Up, "level", 0.8);
        play.loud(AERI, 80, false);
        play.wait(600.0);
        assert_eq!(play.level().level, 80);
        play.mouse(Pointer::Down, "level", 0.1);
        play.mouse(Pointer::Up, "level", 0.1);
        play.answer(&level(AERI, 10), Err("Ten odtwarzacz nie otworzył jeszcze dźwięku."));
        play.wait(600.0);
        assert!(play.level().level == 80 && play.trouble().starts_with("Ten odtwarzacz"));
    }

    #[test]
    fn a_drag_and_the_wheel_end_with_their_player() {
        let mut play = Play::open();
        play.mouse(Pointer::Down, "level", 0.5);
        play.mouse(slide, "level", 0.6);
        play.music(track(SPOTIFY, "Inny utwór", 0));
        play.loud(SPOTIFY, 15, false);
        play.mouse(slide, "level", 0.8);
        play.answer(&level(AERI, 50), Ok(true));
        play.mouse(Pointer::Up, "level", 0.8);
        assert_eq!((play.level().level, play.sent()), (15, vec![level(AERI, 50)]));
        play.mouse(Pointer::Down, "level", 0.5);
        play.mouse(Pointer::Up, "level", 0.5);
        assert_eq!(play.sent(), [level(SPOTIFY, 50)], "następne przeciąganie jest już dla nowego");
        let spot = play.spot("cover", 0.5);
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        play.loud(AERI, 40, false);
        play.answer(&Act::Turn { id: SPOTIFY.into(), by: 2 }, Ok(true));
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        assert_eq!(play.sent(), [Act::Turn { id: SPOTIFY.into(), by: 2 }, Act::Turn { id: AERI.into(), by: 2 }]);
    }

    #[test]
    fn the_wheel_shows_the_volume_on_the_cover_for_a_while() {
        let mut play = Play::open();
        let spot = play.spot("cover", 0.5);
        for _ in 0..4 {
            play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        }
        play.answer(&Act::Turn { id: AERI.into(), by: 2 }, Ok(true));
        assert_eq!(play.sent(), [Act::Turn { id: AERI.into(), by: 2 }, Act::Turn { id: AERI.into(), by: 6 }]);
        play.loud(AERI, 48, false);
        play.wait(200.0);
        let numbers = |play: &Play| play.stage.said().filter(|said| *said == "48%").count();
        assert_eq!((numbers(&play), play.level().level), (2, 48), "na okładce i przy suwaku");
        play.wait(1600.0);
        assert_eq!(numbers(&play), 1);
    }

    #[test]
    fn the_speaker_mutes_only_the_player() {
        let mut play = Play::open();
        play.press("mute");
        play.press("mute");
        let mute = |muted| Act::Mute { id: AERI.into(), muted };
        assert_eq!((play.level().muted, play.sent()), (false, vec![mute(true)]));
        play.answer(&mute(true), Ok(true));
        assert_eq!(play.sent(), [mute(false)]);
        play.answer(&mute(false), Ok(true));
        play.press("mute");
        assert!(play.level() == At { level: 40, muted: true } && play.says("0%"));
        play.answer(&mute(true), Err("Nie da się."));
        play.wait(500.0);
        assert_eq!((play.level().muted, play.trouble()), (false, "Nie da się."));
    }

    #[test]
    fn small_troubles_take_away_only_themselves() {
        let mut play = Play::open();
        let spot = play.spot("cover", 0.5);
        let turn = Act::Turn { id: AERI.into(), by: 2 };
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        play.answer(&turn, Err("Kółko."));
        assert_eq!(play.trouble(), "Kółko.");
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        assert_eq!(play.trouble(), "");
        play.answer(&turn, Ok(true));
        play.press("next");
        play.answer(&Act::Press { id: AERI.into(), press: "next" }, Err("Guzik."));
        play.stage.pointer(Pointer::Wheel(1.0, spot), play.now);
        assert_eq!(play.trouble(), "Guzik.");
        play.press("toggle");
        assert!(play.trouble().is_empty() && !play.stage.view.playing);
        play.answer(&Act::Press { id: AERI.into(), press: "pause" }, Err("Nie."));
        assert!(play.stage.view.playing, "przycisk wraca");
    }

    /// Przewijanie należy do utworu, w którym się zaczęło.
    #[test]
    fn seeking_belongs_to_the_track_it_started_in() {
        for (next, counts) in [(track(SPOTIFY, "Inny utwór", 0), 0), (track(AERI, "Następny", 0), 0), (track(AERI, "Przykładowy utwór", 62000), 1), (json!({ "player": true, "track": null }), 0)] {
            let mut play = Play::open();
            let end = play.spot("seek", 0.6);
            play.mouse(Pointer::Down, "seek", 0.3);
            play.stage.pointer(Pointer::Move(end), play.now);
            play.wait(1.0);
            assert!(play.says("2:09"), "czas idzie za ręką");
            play.music(next);
            play.wait(1.0);
            play.stage.pointer(Pointer::Up(Button::Left, end), play.now);
            let sent = play.sent();
            assert_eq!(sent.len(), counts, "{sent:?}");
            if counts > 0 {
                assert_eq!(sent, [Act::Seek { id: AERI.into(), at: 129000.0 }]);
            }
            assert!(play.stage.view.pull.is_none());
        }
    }

    #[test]
    fn the_keyboard_reaches_everything() {
        let mut play = Play::open();
        let down = |play: &mut Play, code| play.stage.key(Key::Down(code, Mods::default()), play.now);
        let mut order = Vec::new();
        for _ in 0..12 {
            down(&mut play, keys::TAB);
            play.wait(1.0);
            order.push(play.stage.cx.focus_id().unwrap());
        }
        assert_eq!(order, ["setup", "cover", "seek", "shuffle", "previous", "toggle", "next", "repeat", "mute", "level", "open", "quit"].map(Id::from));
        for (id, code) in [("level", keys::UP), ("seek", keys::HOME), ("next", keys::ENTER), ("next", keys::ESCAPE)] {
            play.stage.cx.focus(id);
            down(&mut play, code);
        }
        assert_eq!(play.sent(), [level(AERI, 41), Act::Seek { id: AERI.into(), at: 0.0 }, Act::Press { id: AERI.into(), press: "next" }, Act::Close]);
    }

    #[test]
    fn a_reader_sets_the_sliders_and_does_not_reach_what_is_off() {
        let mut play = Play::open();
        let mut state = track(AERI, "Przykładowy utwór", 62000);
        state["track"]["can"]["next"] = json!(false);
        play.music(state);
        play.wait(1.0);
        let items = play.stage.items();
        let find = |name: &str| items.iter().find(|item| item.name == name).unwrap();
        let (seek, loud) = (find("Miejsce w utworze"), find("Głośność odtwarzacza"));
        assert!(find("Poprzedni").reach && !find("Następny").reach && seek.slide);
        let range = seek.range.unwrap();
        assert_eq!((range.min, range.max, loud.range.unwrap().now), (0.0, 215000.0, 40.0));
        for (item, to) in [(seek, 129000.0), (loud, 55.0)] {
            assert!(play.stage.act(item.key, Deed::Slide(to), play.now));
        }
        assert_eq!(play.sent(), [Act::Seek { id: AERI.into(), at: 129000.0 }, level(AERI, 55)]);
    }

    #[test]
    fn without_music_it_offers_to_play_and_a_failed_opening_offers_a_choice() {
        let mut play = Play::open();
        play.music(json!({ "player": false, "track": null }));
        play.wait(1.0);
        assert!(play.stage.cx.place("quit").is_none() && play.says("Puść muzykę") && play.says("Otwórz YouTube Music"));
        play.press("play");
        play.press("open");
        assert_eq!(play.sent(), [Act::Play, Act::Open(None)]);
        play.answer(&Act::Play, Err("Nie udało się otworzyć."));
        play.wait(1.0);
        play.press("change");
        assert_eq!(play.sent(), [Act::Settings]);
        play.music(json!({ "starting": true, "track": null }));
        assert!(play.says("Uruchamiam…") && !play.stage.press("play", play.now));
    }

    #[test]
    fn long_times_have_hours() {
        assert_eq!([61000.0, 3_725_000.0, 0.0].map(clock), ["1:01", "1:02:05", "0:00"]);
    }
}
