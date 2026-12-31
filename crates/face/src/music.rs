//! Muzyka na pasku: okładka, tytuł, słupki, przyciski i głośność pod kółkiem myszy. Okienko jest w `card`.

pub mod card;

use crate::{
    album::{self, Key},
    rail::Rail,
    theme,
    touch::{grown, isle, lit, pose, Pose, REST},
    wheel::Wheel,
};
use canvas::{
    curve::{over, EASE, OUT, PLAIN},
    geom::{pt, Edges, Mat, Point},
    gfx::{pen, Cmd, Picture, Shape},
    node::{blank, column, draw, icon, picture, row, spring, text, Id, Len, Node, Place, Role, Side},
    stage::Cx,
    svg::{Path, Seg},
    text::Align,
};
use serde::Deserialize;
use std::rc::Rc;
use words::pick;

pub const NOTE: &str = r#"<svg viewBox="0 0 20 20"><path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9" fill="currentColor"/><circle cx="12.7" cy="12.6" r="1.9" fill="currentColor"/></svg>"#;
pub const NEXT: &str = r#"<svg viewBox="0 0 20 20"><path d="M5 5.2v9.6l7.4-4.8Z" fill="currentColor"/><path d="M14.8 5v10"/></svg>"#;
pub const PREVIOUS: &str = r#"<svg viewBox="0 0 20 20"><path d="M15 5.2v9.6L7.6 10Z" fill="currentColor"/><path d="M5.2 5v10"/></svg>"#;
pub const SPEAKER: &str = r#"<svg viewBox="0 0 20 20"><path d="M3 8v4h2.8L9.5 15V5L5.8 8Z"/><path class="low" d="M12.2 7.8a3.2 3.2 0 0 1 0 4.4"/><path class="high" d="M14.5 5.6a6.2 6.2 0 0 1 0 8.8"/><path class="mute" d="m12.6 8 4 4m0-4-4 4"/></svg>"#;

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub track: Option<Track>,
    /// Własny odtwarzacz jest uruchomiony, choćby schowany.
    pub player: bool,
    pub starting: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// `own`, `aeri`, `youtube`, `spotify` albo `other`.
    pub source: String,
    pub cover: Option<String>,
    pub playing: bool,
    /// Milisekundy; program podaje miejsce tylko przy zmianach.
    pub position: f64,
    pub duration: f64,
    pub rate: f64,
    pub can: Can,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Can {
    pub play: bool,
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
}

/// Głośność samego odtwarzacza.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Loudness {
    pub player: String,
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Previous,
    Toggle,
    Next,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Open,
    Press(Button),
    Roll(f32),
    Settle,
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Okienko muzyki.
    Open,
    /// Włączenie muzyki, gdy nic nie gra.
    Start,
    Press { id: String, press: &'static str },
    /// Zmiana głośności odtwarzacza; po niej program woła `turned`.
    Turn { id: String, by: i32 },
}

/// Tak długo okładka wchodzi na poprzednią i tak długo znika, gdy nowej nie ma.
const FADE: (f32, f32) = (260.0, 200.0);

/// Okładka, na którą wchodzi następna. Stara czeka pod spodem, aż nowa nadejdzie, więc nic nie miga.
#[derive(Default)]
pub struct Sleeve {
    cover: Option<(String, Picture)>,
    before: Option<Picture>,
    changes: usize,
}

impl Sleeve {
    pub fn turn(&mut self, wanted: Option<&String>) {
        if wanted == self.cover.as_ref().map(|cover| &cover.0) {
            return;
        }
        let next = match wanted.map(|id| (id, album::find(&Key::Cover(id.clone())))) {
            Some((_, album::Found::Soon)) => return,
            Some((id, album::Found::Here(picture))) => Some((id.clone(), picture)),
            _ => None,
        };
        if next.is_some() || self.cover.is_some() {
            self.changes += 1;
            self.before = std::mem::replace(&mut self.cover, next).map(|cover| cover.1);
        }
    }

    /// Obrazki jeden na drugim, na całe pole.
    pub fn sheets<M>(&mut self, cx: &mut Cx, id: Id, side: f32, round: f32) -> Vec<Node<M>> {
        let ms = if self.cover.is_some() { FADE.0 } else { FADE.1 };
        let part = cx.play(id, self.changes, ms).map(|t| if self.cover.is_some() { OUT.at(t) } else { PLAIN.at(t) });
        if part.is_none() {
            self.before = None;
        }
        let part = part.unwrap_or(1.0);
        let sheet = |one: &Picture, opacity: f32| picture(one.clone(), side, side).cover().round(round).opacity(opacity).over();
        let old = self.before.as_ref().map(|old| sheet(old, if self.cover.is_some() { 1.0 } else { 1.0 - part }));
        old.into_iter().chain(self.cover.as_ref().map(|(_, new)| sheet(new, part))).collect()
    }
}

impl Track {
    /// Miejsce w utworze w milisekundach. `seen`: kiedy program je podał.
    pub fn at(&self, seen: f64, now: f64) -> f64 {
        let at = self.position + if self.playing { (now - seen) * self.rate } else { 0.0 };
        if self.duration > 0.0 { at.clamp(0.0, self.duration) } else { at.max(0.0) }
    }
}

#[derive(Default)]
pub struct Music {
    data: Data,
    /// Kiedy program podał miejsce w utworze.
    seen: f64,
    /// Ikona zmienia się od razu po kliknięciu, a prawdziwy stan przychodzi później.
    playing: bool,
    sleeve: Sleeve,
    loudness: Option<Loudness>,
    wheel: Wheel,
    trouble: Option<(Button, String)>,
}

impl Music {
    /// `now` to zegar okien, bo od tej chwili liczy się miejsce w utworze.
    pub fn set(&mut self, data: Data, now: f64) {
        self.playing = data.track.as_ref().is_some_and(|track| track.playing);
        if let Some(cover) = data.track.as_ref().and_then(|track| track.cover.clone()) {
            album::retry(&Key::Cover(cover));
        }
        (self.data, self.seen, self.trouble) = (data, now, None);
    }

    pub fn loudness(&mut self, now: Option<Loudness>) {
        if now.as_ref().map(|now| &now.player) != self.loudness.as_ref().map(|old| &old.player) {
            self.wheel.drop(); // ruch był dla poprzedniego
        }
        self.loudness = now;
    }

    pub fn is_idle(&self) -> bool {
        self.data.track.is_none()
    }

    pub fn is_playing(&self) -> bool {
        self.data.track.as_ref().is_some_and(|track| track.playing)
    }

    /// Odtwarzacz odmówił: przycisk wraca i mówi dlaczego.
    pub fn failed(&mut self, press: &str, reason: String) {
        self.playing = self.is_playing();
        self.trouble = Some((match press { "next" => Button::Next, "previous" => Button::Previous, _ => Button::Toggle }, reason));
    }

    /// Poprzednia zmiana głośności doszła.
    pub fn turned(&mut self) -> Option<Act> {
        let by = self.wheel.sent()?;
        self.turn(by)
    }

    fn turn(&mut self, by: i32) -> Option<Act> {
        match &self.loudness {
            Some(now) => Some(Act::Turn { id: now.player.clone(), by }),
            None => {
                self.wheel.drop();
                self.wheel.sent();
                None
            }
        }
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<Act> {
        match message {
            Msg::Open => Some(Act::Open),
            Msg::Roll(notches) => {
                let by = self.wheel.roll(notches, cx.now)?;
                self.turn(by)
            }
            Msg::Settle => {
                self.wheel.settle();
                None
            }
            Msg::Press(button) => {
                let Some(track) = &self.data.track else { return Some(Act::Start) };
                let press = match button {
                    Button::Previous => "previous",
                    Button::Next => "next",
                    Button::Toggle if track.playing => "pause",
                    Button::Toggle => "play",
                };
                if button == Button::Toggle {
                    self.playing = !track.playing;
                }
                self.trouble = None;
                Some(Act::Press { id: track.id.clone(), press })
            }
            Msg::Nothing => None,
        }
    }

    /// Miejsce w utworze, od zera do jednego.
    fn at(&self, now: f64) -> f32 {
        let Some(track) = self.data.track.as_ref().filter(|track| track.duration > 0.0) else { return 0.0 };
        (track.at(self.seen, now) / track.duration) as f32
    }

    pub fn node(&mut self, cx: &mut Cx, rail: &Rail, id: Id, width: f32, small: bool) -> Node<Msg> {
        self.sleeve.turn(self.data.track.as_ref().and_then(|track| track.cover.as_ref()));
        let theme = theme::now();
        let (starting, idle) = (self.data.starting, self.is_idle());
        let cover = self.cover(cx, rail, id, starting, idle);
        let track = self.data.track.as_ref();
        let turning = self.wheel.turning(cx);
        let hovered = cx.hovered(id);
        // Pod kursorem widać przyciski, a to, co by zasłoniły, ustępuje miejsca.
        let near = hovered && !idle && !small;
        let shown = !small && !turning;

        let inside = row([cover]).w(Len::Part(1.0));
        let inside = if small { inside } else {
            let part = cx.on(id.of("words"), !turning, over(200.0, PLAIN));
            let edge = cx.ease(id.of("room"), if idle { 38.0 } else if hovered { 94.0 } else { 34.0 }, over(280.0, EASE));
            let title = track.map_or_else(|| pick("Muzyka", "Music").to_owned(), |track| track.title.clone());
            let artist = track.map_or_else(|| if starting { pick("Włączam…", "Starting…") } else { pick("Nic nie gra", "Nothing playing") }.to_owned(), |track| track.artist.clone());
            let title = text(title).font(13.0, 600).line(18.0);
            // W pigułce liczy się każdy piksel, więc wykonawcę mówi dymek.
            let artist = (!artist.is_empty() && !rail.island).then(|| text(artist).font(11.5, 400).ink(theme.muted));
            let names = if rail.low {
                row([title]).kids(artist.map(|artist| artist.line(18.0).w(0.0).grow(1.0).margin(Edges::css(0.6, 0.0, -0.6, 0.0)))).gap(6.0).margin(Edges::css(0.0, edge, 0.0, 9.0))
            } else {
                column([title.margin(Edges::css(0.0, 0.0, -1.0, 0.0))]).kids(artist.map(|artist| artist.line(15.0))).margin(Edges::css(0.0, edge, 2.0, 9.0))
            };
            let mut inside = inside.kid(names.flex().opacity(part));
            if let Some(waves) = self.waves(cx, id, shown && !near) {
                inside = inside.kid(waves);
            }
            if let Some(line) = self.line(cx, rail, id, shown) {
                inside = inside.kid(line);
            }
            inside.kid(self.keys(cx, rail, id, shown && (idle && !starting || near)))
        };
        let inside = match self.volume(cx, rail, id, turning, small) {
            Some(volume) => inside.kid(volume),
            None => inside,
        };

        let about = [
            Some(track.map_or(pick("Muzyka", "Music"), |track| &track.title)),
            track.map(|track| track.artist.as_str()).filter(|artist| !artist.is_empty()),
            Some(pick("Kółko myszy zmienia głośność", "The mouse wheel changes the volume")),
        ];
        let name = track.map_or_else(|| pick("Muzyka", "Music").to_owned(), |track| format!("{}: {}", pick("Muzyka", "Music"), track.title));
        isle(cx, rail, inside, id, false, 120.0)
            .w(width)
            .role(Role::Button, name)
            .wheel(Msg::Roll)
            // Kto klika w głośność, chce już przycisków; dymek z tytułem też by ją zasłonił.
            .click(if turning { Msg::Settle } else { Msg::Open })
            .when(!turning, |node| node.tip(about.into_iter().flatten().collect::<Vec<_>>().join("\n")))
    }

    fn cover(&mut self, cx: &mut Cx, rail: &Rail, id: Id, starting: bool, idle: bool) -> Node<Msg> {
        let theme = theme::now();
        let side = rail.picture;
        let round = if rail.island { 7.0 } else { (side * 0.25).min(8.0) };
        let keys = [Button::Previous, Button::Toggle, Button::Next].iter().any(|button| cx.hovered(id.of(*button as usize)));
        let (hovered, pressed) = (cx.hovered(id) && !keys, cx.pressed(id));
        let whole = pose(cx, id.of("cover"), hovered && !idle, false, grown(1.06), REST);
        let note = pose(cx, id.of("note"), hovered && idle, pressed && idle, Pose { y: -1.0, turn: -8.0, size: 1.2, ..REST }, grown(0.84));
        let sheets = self.sleeve.sheets(cx, id.of("fade"), side, round);
        let mut cover = blank().id(id.of("cover")).size(side, side).margin(Edges::css(0.0, 0.0, 0.0, 4.0)).round(round).fill(theme.raised).layer().mat(whole);
        if !starting {
            cover = cover.kid(icon(NOTE, if rail.low { rail.sign } else { 18.0 }).mat(note).place(Place::default()));
        }
        cover = cover.kids(sheets);
        if starting {
            cover = cover.kid(spinner(cx, side - 6.0, theme.accent).place(Place::default()));
        }
        cover
    }

    /// Słupki tańczą same z siebie, według zegara. Dźwięku nikt nie słucha.
    fn waves(&self, cx: &mut Cx, id: Id, shown: bool) -> Option<Node<Msg>> {
        let part = cx.on(id.of("waves"), shown && self.playing, over(200.0, PLAIN));
        if part <= 0.0 {
            return None;
        }
        let still = cx.still;
        if !still && self.is_playing() {
            cx.later(CALM);
        }
        let t = (cx.now / 1000.0) as f32;
        let muted = theme::now().muted;
        let bar = |i: usize| {
            let k = i as f32;
            let high = if still { [0.5, 0.9, 0.65][i] } else { 0.58 + 0.2 * ((t * (5.1 + k * 1.7) + k * 2.0).sin() + (t * (8.3 - k * 1.3) + k).sin()) };
            blank().size(3.0, 16.0).round(1.5).fill(muted).id(id.of(("wave", i))).layer().mat(Mat::scale(1.0, high))
        };
        Some(row((0..3).map(bar)).gap(2.5).opacity(part).off().place(Place { r: Some(12.0), ..Place::default() }))
    }

    fn line(&self, cx: &mut Cx, rail: &Rail, id: Id, shown: bool) -> Option<Node<Msg>> {
        let theme = theme::now();
        let timed = self.data.track.as_ref().is_some_and(|track| track.duration > 0.0);
        let part = cx.on(id.of("line"), shown && timed, over(200.0, PLAIN));
        if rail.low || part <= 0.0 {
            return None;
        }
        if self.is_playing() {
            cx.later(1000.0);
        }
        let done = blank().h(2.0).w(Len::Part(1.0)).round(1.0).fill(theme.muted).id(id.of("done")).layer().pivot(0.0, 0.5).mat(Mat::scale(self.at(cx.now), 1.0));
        let bottom = (rail.widget() - 2.0 - 34.0) / 2.0;
        Some(row([done]).h(2.0).round(1.0).fill(theme.line).opacity(part).place(Place { l: Some(45.0), r: Some(12.0), b: Some(bottom), t: None }))
    }

    fn keys(&self, cx: &mut Cx, rail: &Rail, id: Id, shown: bool) -> Node<Msg> {
        let part = cx.on(id.of("keys"), shown, over(180.0, PLAIN));
        let slide = 6.0 * (1.0 - cx.on(id.of("slide"), shown, over(280.0, EASE)));
        let morph = cx.on(id.of("morph"), self.playing, over(280.0, EASE));
        let track = self.data.track.as_ref();
        let toggle = match track {
            None => pick("Puść muzykę", "Play music"),
            Some(track) if track.playing => pick("Pauza", "Pause"),
            Some(_) => pick("Graj", "Play"),
        };
        let can = |yes: fn(&Can) -> bool| track.is_some_and(|track| yes(&track.can));
        let mut key = |button: Button, name: &str, able: bool| {
            let own = id.of(button as usize);
            let (hovered, pressed) = (able && cx.hovered(own), able && cx.pressed(own));
            let (sign, over, down) = match button {
                Button::Toggle => (toggle_sign(morph, rail.sign), grown(1.15), grown(0.84)),
                Button::Next => (icon(NEXT, rail.sign), Pose { x: 2.0, size: 1.1, ..REST }, Pose { x: 5.0, size: 0.9, ..REST }),
                Button::Previous => (icon(PREVIOUS, rail.sign), Pose { x: -2.0, size: 1.1, ..REST }, Pose { x: -5.0, size: 0.9, ..REST }),
            };
            let sign = sign.mat(pose(cx, own.of("sign"), hovered, pressed, over, down)).place(Place::default());
            let words = self.trouble.as_ref().filter(|trouble| trouble.0 == button).map_or(name, |trouble| &trouble.1);
            let (w, h) = if rail.low { (26.0, rail.picture) } else { (28.0, 32.0) };
            let node = blank().size(w, h).round(theme::now().small).kid(sign).id(own).tip(words).role(Role::Button, name);
            lit(cx, node, own, hovered).opacity(if able { 1.0 } else { 0.3 }).click(if able { Msg::Press(button) } else { Msg::Nothing })
        };
        let middle = key(Button::Toggle, toggle, track.is_none_or(|track| if track.playing { track.can.pause } else { track.can.play }));
        let keys = if track.is_none() { vec![middle] } else {
            vec![key(Button::Previous, pick("Poprzedni", "Previous"), can(|can| can.previous)), middle, key(Button::Next, pick("Następny", "Next"), can(|can| can.next))]
        };
        row(keys).opacity(part).mat(Mat::shift(slide, 0.0)).when(!shown, Node::off).place(Place { r: Some(5.0), ..Place::default() })
    }

    fn volume(&self, cx: &mut Cx, rail: &Rail, id: Id, turning: bool, small: bool) -> Option<Node<Msg>> {
        let part = cx.on(id.of("volume"), turning, over(180.0, PLAIN));
        if part <= 0.0 {
            return None;
        }
        let theme = theme::now();
        let level = self.loudness.as_ref().map(|now| if now.muted { 0 } else { now.level });
        let number = text(level.map_or("–".to_owned(), |level| level.to_string())).font(13.0, 600).tabular();
        let node = if small {
            // Leży nad okładką, więc musi być warstwą, tak jak ona.
            row([spring(), number, spring()]).round(8.0).fill(theme.solid).id(id.of("number")).layer().place(Place { l: Some(4.0), t: Some(4.0), r: Some(4.0), b: Some(4.0) })
        } else {
            let done = level.unwrap_or(0) as f32 / 100.0;
            let speaker = icon(SPEAKER, if rail.low { rail.sign } else { 18.0 }).part(canvas::node::part("mute").opacity(0.0));
            let bar = row([blank().w(Len::Part(done)).h(Len::Part(1.0)).fill(theme.accent)]).align(Side::Stretch).h(6.0).round(3.0).clip().fill(theme.edge).flex();
            row([speaker, bar, number.w(24.0).text_align(Align::End)]).gap(9.0).place(Place { l: Some(if rail.low { rail.picture + 14.0 } else { 46.0 }), r: Some(12.0), t: Some(0.0), b: Some(0.0) })
        };
        Some(node.opacity(part).off())
    }
}

/// Odstęp między klatkami ruchu, który trwa cały czas i nikomu nie służy za wskaźnik.
pub const CALM: f64 = 120.0;

/// Kreska biegnąca w kółko: coś się właśnie zaczyna.
pub fn spinner<M: 'static>(cx: &mut Cx, side: f32, color: canvas::color::Color) -> Node<M> {
    spinner_of(cx, side, 2.0, color)
}

pub fn spinner_of<M: 'static>(cx: &mut Cx, side: f32, width: f32, color: canvas::color::Color) -> Node<M> {
    let turn = cx.round(900.0, 0.0);
    draw(side, side, move |r, _| vec![Cmd::Line(Shape::Path(Rc::new(Path::arc(r.center(), (r.w - width) / 2.0, -135.0, 90.0)), Mat::ID), color.into(), canvas::gfx::Pen { square: true, ..pen(width) })])
        .id("spinner")
        .layer()
        .mat(Mat::turn(turn * 360.0))
}

type Quad = [Point; 4];
/// Trójkąt to dwie połówki, które rozchodzą się w dwie kreski pauzy.
const PLAY: [Quad; 2] = [[pt(6.6, 4.6), pt(10.8, 7.2), pt(10.8, 12.8), pt(6.6, 15.4)], [pt(10.6, 7.1), pt(15.2, 10.0), pt(15.2, 10.0), pt(10.6, 12.9)]];
const PAUSE: [Quad; 2] = [[pt(5.9, 4.9), pt(7.9, 4.9), pt(7.9, 15.1), pt(5.9, 15.1)], [pt(12.1, 4.9), pt(14.1, 4.9), pt(14.1, 15.1), pt(12.1, 15.1)]];

/// `playing` od zera (graj) do jednego (pauza).
pub fn toggle_sign<M: 'static>(playing: f32, side: f32) -> Node<M> {
    draw(side, side, move |r, ink| {
        let place = Mat::scale(r.w / 20.0, r.h / 20.0).then(&Mat::shift(r.x, r.y));
        (0..2).flat_map(|half| {
            let at = |i: usize| {
                let (a, b) = (PLAY[half][i], PAUSE[half][i]);
                pt(a.x + (b.x - a.x) * playing, a.y + (b.y - a.y) * playing)
            };
            let shape = Shape::Path(Rc::new(Path::new(vec![Seg::Move(at(0)), Seg::Line(at(1)), Seg::Line(at(2)), Seg::Line(at(3)), Seg::Close])), place);
            [Cmd::Fill(shape.clone(), ink.into()), Cmd::Line(shape, ink.into(), pen(1.4 * r.w / 20.0))]
        }).collect()
    })
}
