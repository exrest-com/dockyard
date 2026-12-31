//! Ikona asystenta: nasze rysunki, ikony asystentów zainstalowanych na tym komputerze i własny obrazek.
//! Cudzych znaków nie ma w projekcie: obrazki daje program, a tu stają tylko na kole.

use super::{Act, Ask};
use crate::{
    album::{self, Key, Found as Shot},
    center::{
        bits::{self, Tone},
        desk::Desk,
        follow::Follow,
    },
    cutout,
    openbot::faces::unpack,
    sign::{AgentMark, Orb},
    theme,
};
use canvas::{
    curve::{over, PLAIN, SPRING},
    geom::{rect, Edges, Mat, Size},
    gfx::{Cmd, Gfx, Picture, Shape},
    color::rgb,
    node::{column, icon, row, text, Id, Node, Ring, Role, Side},
    stage::Cx,
    text::Align,
};
use serde::Deserialize;
use std::f32::consts::PI;
use words::pick;

/// Ikona ma najwyżej 24 px, więc wystarcza też na duże powiększenie ekranu.
const SIDE: f32 = 96.0;
const WORK: f32 = 256.0;
const MOST: usize = 20 << 20;
const SIGN: f32 = 24.0;
const ADD: &str = "wybierz obrazek asystenta";

/// Program z tego komputera (`agent_apps`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct App {
    pub name: String,
    pub target: String,
    /// Ikona jako adres `data:`.
    pub icon: String,
}

/// Program z ikoną ułożoną już na kole.
struct Found {
    name: String,
    target: String,
    picture: Picture,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Sign(AgentMark),
    App(String),
    Pick,
    Drop,
}

#[derive(Default)]
pub struct Marks {
    follow: Follow,
    /// `None`, dopóki nie wiadomo.
    found: Option<Vec<Found>>,
    /// Znak, który naprawdę widać, i jego obrazek. Dopóki album szuka obrazka, zostaje poprzedni.
    shown: Option<(AgentMark, Option<Picture>)>,
    own: Option<Picture>,
    /// Okno wyboru jest otwarte.
    asking: bool,
}

/* ---- koło ---- */

/// Tło dla znaku, który zniknąłby na ciemnym albo na jasnym szkle: jest prawie cały biały albo prawie cały czarny.
fn backing(data: &[u8]) -> Option<u32> {
    let (mut light, mut dark, mut all) = (0usize, 0usize, 0usize);
    for p in data.chunks_exact(4).filter(|p| p[3] >= 128) {
        let bare = |c: u8| c as f32 * 255.0 / p[3] as f32; // `Picture` trzyma kolory przemnożone przez przezroczystość
        all += 1;
        light += usize::from(bare(p[0].min(p[1]).min(p[2])) > 205.0);
        dark += usize::from(bare(p[0].max(p[1]).max(p[2])) < 60.0);
    }
    let most = all as f32 * 0.9;
    if light as f32 > most { Some(0x26282c) } else if dark as f32 > most { Some(0xf3f3f4) } else { None }
}

fn unread() -> String {
    pick("Nie udało się odczytać tego obrazka. Wybierz plik PNG, SVG, JPG albo ICO.", "The picture could not be read. Choose a PNG, SVG, JPG or ICO file.").into()
}

/// Układa obrazek na kole. Pełny wypełnia je aż po brzeg, a sam znak bez tła mieści się w nim cały.
pub fn rounded(from: &Picture, gfx: &Gfx) -> Result<Picture, String> {
    let k = WORK / from.w.max(from.h).max(1) as f32;
    let (w, h) = ((from.w as f32 * k).round().max(1.0), (from.h as f32 * k).round().max(1.0));
    let put = |picture: Picture, x: f32, y: f32, w: f32, h: f32| Cmd::Picture { picture, to: rect(x, y, w, h), round: 0.0, opacity: 1.0, cover: false };
    let work = gfx.picture(Size { w, h }, 1.0, &[put(from.clone(), 0.0, 0.0, w, h)], None).map_err(|_| unread())?;
    let wide = work.w as usize;
    let seen: Vec<(f32, f32)> = work.data.chunks_exact(4).enumerate().filter(|(_, p)| p[3] >= 40).map(|(i, _)| ((i % wide) as f32, (i / wide) as f32)).collect();
    if seen.is_empty() {
        return Err(pick("Ten obrazek jest pusty.", "This picture is empty.").into());
    }
    let (mut left, mut top, mut right, mut low) = (w, h, 0.0f32, 0.0f32);
    for (x, y) in &seen {
        (left, top, right, low) = (left.min(*x), top.min(*y), right.max(x + 1.0), low.max(y + 1.0));
    }
    let (x, y) = ((left + right) / 2.0, (top + low) / 2.0);
    let (across, tall) = (right - left, low - top);
    let short = across.min(tall);
    let away: Vec<f32> = seen.iter().map(|(px, py)| (px + 0.5 - x).hypot(py + 0.5 - y)).collect();
    // Koło zajmuje 78% kwadratu. Postać z czułkiem albo uszami zajmuje mniej i nie może ich stracić.
    let full = seen.len() as f32 > across * tall * 0.77 && away.iter().filter(|far| **far <= short / 2.0).count() as f32 > PI * (short / 2.0).powi(2) * 0.94;
    let size = if full { short } else { 2.0 * away.iter().copied().fold(1.0, f32::max) };
    let back = backing(&work.data).filter(|_| !full);
    let grow = SIDE / size * if back.is_some() { 0.72 } else { 1.0 };
    let half = SIDE / 2.0;
    let mut all: Vec<Cmd> = back.map(|color| Cmd::Fill(Shape::Box(rect(0.0, 0.0, SIDE, SIDE), [half; 4]), rgb(color).into())).into_iter().collect();
    all.push(put(work, half - x * grow, half - y * grow, w * grow, h * grow));
    gfx.picture(Size { w: SIDE, h: SIDE }, 1.0, &all, None).map_err(|_| unread())
}

/* ---- pytania i kliknięcia ---- */

fn tile(name: &str) -> Id {
    Id::from("ikona asystenta").of(name)
}
fn program(target: &str) -> Id {
    Id::from("ikona z programu").of(target)
}
fn stamp(look: &crate::look::Look) -> String {
    look.agent_picture.get("stamp").map(|stamp| stamp.to_string()).unwrap_or_default()
}

/// Obrazek z pliku. Czytanie potrwa, a cudzy rysunek SVG potrafi być zawiły, więc nie na wątku okien.
pub fn read(bytes: &[u8]) -> Result<Picture, String> {
    let picture = Some(bytes).filter(|bytes| !bytes.is_empty() && bytes.len() <= MOST).and_then(|bytes| Picture::decode(bytes, 2 * WORK as u32).or_else(|| Gfx::new().ok()?.vector(bytes, WORK as u32)));
    picture.filter(|picture| picture.w > 0 && picture.h > 0).ok_or_else(unread)
}

impl Marks {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.follow.ask() {
            super::tell(desk, Act::Ask(Ask::Apps, turn));
        }
    }
    pub fn apps(&mut self, turn: u32, apps: Vec<App>, cx: &Cx) {
        if self.follow.takes(turn) {
            // Program bez ikony nie ma tu czego szukać.
            self.found = Some(apps.into_iter().filter_map(|app| {
                let icon = Picture::decode(&unpack(app.icon.split_once(";base64,")?.1)?, 2 * WORK as u32)?;
                Some(Found { picture: rounded(&icon, &cx.gfx).ok()?, name: app.name, target: app.target })
            }).collect());
        }
    }

    pub fn picked(&mut self, answer: Result<Option<Picture>, String>, _: &mut Desk, cx: &Cx) -> Result<Option<Act>, String> {
        self.asking = false;
        answer?.map_or(Ok(None), |picture| Self::own(&picture, cx))
    }
    pub fn pasted(&mut self, picture: Option<Picture>, _: &mut Desk, cx: &Cx) -> Result<Option<Act>, String> {
        let picture = picture.ok_or_else(|| pick("W schowku nie ma obrazka.", "There is no picture in the clipboard."))?;
        Self::own(&cutout::cut(&picture), cx)
    }
    fn own(picture: &Picture, cx: &Cx) -> Result<Option<Act>, String> {
        Ok(Some(Act::Own { image: Some(cutout::address(&rounded(picture, &cx.gfx)?)), source: None }))
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<Act> {
        Some(match message {
            Msg::Sign(mark) => Act::Sign(mark),
            Msg::App(target) => {
                let app = self.found.iter().flatten().find(|app| app.target == target)?;
                Act::Own { image: Some(cutout::address(&app.picture)), source: Some(target) }
            }
            Msg::Pick if self.asking => return None,
            Msg::Pick => {
                self.asking = true;
                Act::Pick
            }
            Msg::Drop => {
                cx.focus(ADD);
                Act::Own { image: None, source: None }
            }
        })
    }

    /* ---- obraz ---- */

    /// Zagląda do albumu. Znak zmienia się dopiero z gotowym obrazkiem.
    fn look(&mut self) {
        let look = theme::look();
        let stamp = stamp(&look);
        let find = |name: &str| album::find(&Key::Own(format!("agent {name} {stamp}")));
        match find("own") {
            Shot::Here(picture) => self.own = Some(picture),
            Shot::Missing => self.own = None,
            Shot::Soon => {}
        }
        let name = look.agent.as_str().unwrap_or_default();
        let mark = AgentMark::read(name);
        self.shown = match mark {
            AgentMark::Own | AgentMark::App => match find(name) {
                Shot::Here(picture) => Some((mark, Some(picture))),
                Shot::Missing => Some((AgentMark::Buddy, None)),
                Shot::Soon => self.shown.take(),
            },
            mark => Some((mark, None)),
        };
    }

    pub fn node(&mut self, cx: &mut Cx, wide: f32) -> Node<Msg> {
        self.look();
        let theme = theme::now();
        let room = wide - 16.0;
        let count = ((room + 4.0) / 74.0).floor().max(1.0);
        let one = (room - 4.0 * (count - 1.0)) / count;
        let app = theme::look().agent_picture.get("app").and_then(|app| app.as_str()).unwrap_or_default().to_owned();
        let shown = self.shown.as_ref().map(|(mark, _)| *mark);

        let drawn = AgentMark::drawn().iter().map(|mark| choice(cx, tile(mark.name()), mark.title(), shown == Some(*mark), &Orb::of(*mark, SIGN), Msg::Sign(*mark))).collect();
        let of = |mark: AgentMark, picture: Option<Picture>| Orb { picture, ..Orb::of(mark, SIGN) };
        let mut apps: Vec<_> = self.found.iter().flatten().map(|one| {
            choice(cx, program(&one.target), &one.name, shown == Some(AgentMark::App) && one.target == app, &of(AgentMark::App, Some(one.picture.clone())), Msg::App(one.target.clone()))
        }).collect();
        // Program mógł zniknąć z komputera, a jego ikona dalej stoi na pasku.
        if let (Some(found), Some((AgentMark::App, picture))) = (&self.found, &self.shown) {
            if !found.iter().any(|one| one.target == app) {
                apps.push(choice(cx, program(""), AgentMark::App.title(), true, &of(AgentMark::App, picture.clone()), Msg::Sign(AgentMark::App)));
            }
        }

        let mut own = Vec::new();
        if let Some(picture) = &self.own {
            own.push(choice(cx, tile("own"), pick("Obrazek", "Picture"), shown == Some(AgentMark::Own), &of(AgentMark::Own, Some(picture.clone())), Msg::Sign(AgentMark::Own)).w(one));
        }
        let hot = cx.hovered(ADD);
        let far = cx.on(Id::from(ADD).of("plus"), hot, SPRING);
        let plus = icon(r#"<path d="M10 4.5v11M4.5 10h11"/>"#, SIGN).stroke(1.5).mat(Mat::turn(90.0 * far).then(&Mat::scale(1.0 + 0.1 * far, 1.0 + 0.1 * far)));
        own.push(face(cx, ADD.into(), pick("Wybierz plik", "Choose a file"), false, plus).click(Msg::Pick).role(Role::Button, pick("Wybierz plik", "Choose a file")).w(one));
        if self.own.is_some() {
            own.push(bits::button(cx, "usuń obrazek asystenta", pick("Usuń obrazek", "Remove the picture"), Tone::Quiet, Some(Msg::Drop)).margin(Edges::css(0.0, 0.0, 0.0, 6.0)).own(Side::Center));
        }

        let title = |words: &str| text(words).font(12.0, 500).ink(theme.muted).margin(Edges::css(4.0, 14.0, 0.0, 14.0)).role(Role::Heading, words);
        let pad = Edges::all(8.0);
        let mut all = vec![bits::grid(room, 70.0, 4.0, false, false, drawn).pad(pad).role(Role::None, pick("Ikona asystenta", "Assistant icon"))];
        if !apps.is_empty() {
            let words = pick("Z programów na tym komputerze", "From programs on this computer");
            all.extend([title(words), bits::grid(room, 70.0, 4.0, false, false, apps).pad(pad).role(Role::None, words)]);
        }
        let words = pick("Własny obrazek", "Own picture");
        all.extend([title(words), row(own).gap(4.0).align(Side::Start).pad(pad).role(Role::None, words)]);
        all.push(text(pick(
            "Obrazek można też wkleić: zrób zrzut (Win+Shift+S) i naciśnij tu Ctrl+V. Jednolite tło zrzutu zniknie samo.",
            "You can also paste a picture: take a screenshot (Win+Shift+S) and press Ctrl+V here. A plain background of a screenshot goes away by itself.",
        )).font(11.5, 400).line(16.0).lines(0).ink(theme.muted).margin(Edges::css(0.0, 14.0, 11.0, 14.0)).role(Role::Text, ""));
        bits::group(pick("Ikona asystenta", "Assistant icon"), bits::sheet(vec![column(all)]))
    }
}

/// Znak i jego nazwa pod nim.
fn face(cx: &mut Cx, id: Id, name: &str, on: bool, sign: Node<Msg>) -> Node<Msg> {
    let theme = theme::now();
    let near = on || cx.hovered(id);
    let fill = cx.tint(id.of("tło"), if near { theme.raised } else { theme.raised.alpha(0.0) }, over(150.0, PLAIN));
    let ink = cx.tint(id.of("napis"), if on { theme.text } else { theme.muted }, over(150.0, PLAIN));
    let edge = cx.on(id.of("wybrany"), on, over(150.0, PLAIN));
    column([sign, text(name).font(11.5, 400).line(14.0).lines(0).text_align(Align::Center)]).align(Side::Center).gap(7.0).pad(Edges::css(11.0, 2.0, 8.0, 2.0)).round(11.0).fill(fill).ink(ink)
        .when(edge > 0.0, |node| node.edge(2.0, theme.accent.fade(edge))).id(id).ring(Ring::Inside(theme.focus))
}

fn choice(cx: &mut Cx, id: Id, name: &str, on: bool, orb: &Orb, click: Msg) -> Node<Msg> {
    let sign = orb.node_in(cx, id);
    face(cx, id, name, on, sign).click(click).role(Role::Item(on), name)
}
