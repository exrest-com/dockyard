//! Strony kafelków: sieci, urządzenia Bluetooth, głośniki, mikrofony i głośność każdego programu osobno.

use super::{front::adapter, *};
use crate::{
    album::{self, Found},
    popup::switch,
};
use canvas::{
    curve::OUT,
    node::{blank, picture, row, Ring, Side},
    text::Run,
};

const BACK: &str = r#"<svg viewBox="0 0 20 20"><path class="nudge" d="m12 5-5 5 5 5"/></svg>"#;
const BOX: &str = r#"<svg viewBox="0 0 20 20"><rect x="5" y="2.8" width="10" height="14.4" rx="2.2"/><circle cx="10" cy="12" r="2.5"/><path d="M10 6.2v.01"/></svg>"#;

/// Wiersz listy: ikona w kółku, nazwa i dopisek.
struct Item<'a> {
    id: Id,
    sign: Node<Msg>,
    name: &'a str,
    detail: &'a str,
    tip: String,
    current: bool,
    /// Bez polecenia to zwykły wiersz, a nie przycisk.
    press: Option<Msg>,
    asleep: bool,
}

impl Quick {
    fn item(&mut self, cx: &mut Cx, skin: &Skin, item: Item) -> Node<Msg> {
        let (id, theme) = (item.id, theme::now());
        let lit = cx.on(id.of("lit"), item.current, over(200.0, PLAIN));
        let (side, round, bend, pad, least) = if skin.mac { (26.0, 13.0, 9.0, 4.0, 38.0) } else { (32.0, 11.0, 12.0, 5.0, 44.0) };
        let chip = stack([item.sign]).size(side, side).round(round).fill(skin.knob.mix(skin.lit, lit)).ink(theme.text.mix(skin.on, lit));
        let mut words = column([text(item.name).font(13.0, if item.current { 600 } else { 500 })]).flex();
        if !item.detail.is_empty() {
            words = words.kid(skin.detail(item.detail));
        }
        let node = row([chip, words]).gap(11.0).pad(Edges::sides(pad, 8.0)).min_h(least).round(bend).tip(item.tip);
        let Some(press) = item.press.filter(|_| !item.asleep) else { return node.id(id).role(Role::Item(item.current), item.name).value(item.detail) };
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(120.0, PLAIN));
        node.id(id).click(press).fill(theme.raised.fade(near)).ring(Ring::Inside(theme.focus)).role(Role::Item(item.current), item.name).value(item.detail)
    }

    pub(super) fn sheet(&mut self, cx: &mut Cx, skin: &Skin) -> Node<Msg> {
        let theme = theme::now();
        let (title, toggle, target, more) = match self.page {
            Page::Wifi => ("Wi-Fi", Some(WIFI), "ms-settings:network-wifi", pick("Ustawienia Wi-Fi…", "Wi-Fi settings…")),
            Page::Bluetooth => ("Bluetooth", Some(BLUETOOTH), "ms-settings:bluetooth", pick("Ustawienia Bluetooth…", "Bluetooth settings…")),
            Page::Talk => (pick("Mikrofon", "Microphone"), Some(TALK), "ms-settings:sound-defaultinputproperties", pick("Ustawienia mikrofonu…", "Microphone settings…")),
            Page::Mixer => (pick("Głośność programów", "App volume"), None, "ms-settings:apps-volume", pick("Mikser Windows…", "Windows volume mixer…")),
            _ => (pick("Dźwięk", "Sound"), None, "ms-settings:sound", pick("Ustawienia dźwięku…", "Sound settings…")),
        };

        let id = Id::from("back");
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
        let nudge = -2.0 * cx.on(id.of("nudge"), hovered, SPRING);
        let (side, back) = (if skin.mac { 28.0 } else { 32.0 }, pick("Wróć", "Back"));
        let node = stack([icon(BACK, 20.0).part(part("nudge").mat(Mat::shift(nudge, 0.0)))]).size(side, side).round(side / 2.0).fill(theme.raised.fade(near)).tip(back).role(Role::Button, back).id(id).click(Msg::Go(Page::Front, None));
        let mut header = row([node, text(title).font(if skin.mac { 13.0 } else { 15.0 }, 600).flex()]).gap(6.0).pad(if skin.mac { Edges::css(11.0, 14.0, 6.0, 8.0) } else { Edges::css(12.0, 16.0, 8.0, 10.0) });
        if let Some(which) = toggle {
            header = header.kid(switch(cx, "toggle", title, self.is_on(which), Msg::Turn(which)));
        }

        let inside = match self.page {
            Page::Wifi => self.networks(cx, skin),
            Page::Bluetooth => self.gadgets(cx, skin),
            Page::Talk => self.microphones(cx, skin),
            Page::Mixer => self.mixer(cx, skin),
            _ => self.speakers(cx, skin),
        };
        let scroll = self.reel.node(cx, "scroll".into(), column(inside).pad(Edges::css(0.0, 10.0, 8.0, 10.0)), Msg::Roll);
        let trouble = self.trouble().map(|trouble| trouble.margin(Edges::css(0.0, 12.0, 10.0, 12.0)));

        let id = Id::from("link");
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(120.0, PLAIN));
        let node = row([text(more)]).pad(Edges::sides(6.0, if skin.mac { 8.0 } else { 10.0 })).round(8.0).fill(theme.raised.fade(near)).role(Role::Link, more);
        let link = node.id(id).click(Msg::Act(Act::Settings(target)));
        let line = blank().h(1.0).fill(theme.line);
        let footer = if skin.mac {
            column([line, link.margin(Edges::css(5.0, -8.0, 7.0, -8.0))]).margin(Edges::sides(0.0, 14.0))
        } else {
            column([line, link.own(Side::Start).margin(Edges::css(5.0, 10.0, 6.0, 10.0))])
        };
        column([header, scroll]).kids(trouble).kid(footer)
    }

    fn head(&self, skin: &Skin, words: &str) -> Node<Msg> {
        let size = if skin.mac { 11.0 } else { 12.0 };
        text(words).font(size, 600).line(size * 1.35).ink(theme::now().muted).pad(Edges::css(8.0, 8.0, 4.0, 8.0))
    }

    fn note(&self, words: &str) -> Node<Msg> {
        text(words).font(12.0, 400).line(17.4).lines(0).ink(theme::now().muted).pad(Edges::css(6.0, 8.0, 8.0, 8.0))
    }

    fn networks(&mut self, cx: &mut Cx, skin: &Skin) -> Vec<Node<Msg>> {
        let Some(wifi) = self.wifi().cloned() else { return Vec::new() };
        let mut all = Vec::new();
        // Brak internetu i VPN mieszczą się na kafelku tylko w kawałku.
        if let Some(current) = self.current().filter(|current| wifi.on && current.contains(", ")) {
            all.push(text(current).font(12.0, 400).line(16.2).lines(0).ink(theme::now().muted).pad(Edges::css(0.0, 8.0, 6.0, 8.0)));
        }
        let rows: Vec<_> = self.shown.clone().iter().map(|near| {
            let joining = self.joining.as_ref() == Some(&near.name);
            let detail = match near {
                _ if joining => pick("Łączę…", "Connecting…"),
                Near { gone: true, .. } => pick("Poza zasięgiem", "Out of range"),
                Near { connected: true, .. } => pick("Połączono", "Connected"),
                Near { known: true, .. } => pick("Zapisana", "Saved"),
                Near { secured: true, .. } => pick("Wymaga hasła", "Password needed"),
                _ => pick("Otwarta", "Open"),
            };
            let tip = if near.known || near.connected { format!("{} {}%", pick("Siła sygnału:", "Signal strength:"), near.signal) } else { pick("Nowa sieć: połączysz się z nią w ustawieniach Windows", "New network: you will connect to it in the Windows settings").to_owned() };
            let bar = |shown: bool| if shown { 1.0 } else { 0.3 };
            let sign = icon(WAVES, if skin.mac { 14.0 } else { 17.0 }).part(part("far").opacity(bar(near.signal > 66))).part(part("near").opacity(bar(near.signal > 33)));
            let asleep = self.joining.is_some() || near.gone;
            self.item(cx, skin, Item { id: ("net", &*near.name).into(), sign, name: &near.name, detail, tip, current: near.connected, press: Some(Msg::Join(near.name.clone())), asleep })
        }).collect();
        let empty = rows.is_empty();
        all.push(column(rows).gap(1.0));
        if !wifi.on {
            all.push(self.note(pick("Wi-Fi jest wyłączone.", "Wi-Fi is off.")));
        } else if wifi.blocked {
            all.push(self.blocked(cx));
        } else if empty {
            all.push(self.note(pick("Szukam sieci…", "Looking for networks…")));
        }
        all
    }

    /// Zdanie z odnośnikiem w środku. Odnośnik się nie łamie, a klika się dokładnie tam, gdzie stoi.
    fn blocked(&mut self, cx: &mut Cx) -> Node<Msg> {
        let (id, theme) = (Id::from("allow"), theme::now());
        let words = pick("Windows pokazuje listę sieci dopiero po włączeniu lokalizacji. ", "Windows shows the list of networks only after location is turned on. ");
        let link = pick("Otwórz ustawienia lokalizacji", "Open location settings");
        let count = |words: &str| words.encode_utf16().count();
        let (from, len) = (count(words), count(link));
        // Kolor kawałka jest tak przezroczysty jak całe zdanie, więc to szary napis jest kawałkiem, a nie odnośnik.
        let runs = vec![Run { len: from as u32, color: Some(theme.muted), ..Run::default() }, Run { from: from as u32, len: len as u32, underline: cx.hovered(id), ..Run::default() }];
        let whole = text(format!("{words}{}", link.replace(' ', "\u{a0}"))).font(12.0, 400).line(17.4).lines(0).ink(theme.accent).runs(runs);
        let canvas::node::Kind::Text(line) = &whole.kind else { return whole };
        let block = cx.words().block(line, Some(cx.size.w - 2.0 * ROOM.0 - 2.0 - 36.0));
        let spot = block.range(from, from + len).into_iter().reduce(|a, b| a.union(&b)).unwrap_or_default();
        let press = Msg::Act(Act::Settings("ms-settings:privacy-location"));
        let hit = blank().size(spot.w, spot.h).at(spot.x, spot.y).round(4.0).role(Role::Link, link).id(id).click(press);
        column([whole]).kid(hit).margin(Edges::css(6.0, 8.0, 8.0, 8.0))
    }

    fn gadgets(&mut self, cx: &mut Cx, skin: &Skin) -> Vec<Node<Msg>> {
        let Some(bluetooth) = self.state.bluetooth.clone() else { return Vec::new() };
        if !bluetooth.on {
            return vec![self.note(pick("Bluetooth jest wyłączony.", "Bluetooth is off."))];
        }
        if bluetooth.devices.is_empty() {
            return vec![self.note(pick("Brak sparowanych urządzeń.", "No paired devices."))];
        }
        let rows: Vec<_> = bluetooth.devices.iter().enumerate().map(|(index, one)| {
            let detail = if one.connected { pick("Połączono", "Connected") } else { pick("Nie połączono", "Not connected") };
            let sign = icon(RUNE, if skin.mac { 14.0 } else { 17.0 });
            self.item(cx, skin, Item { id: Id::from("gadget").of(index), sign, name: &one.name, detail, tip: one.name.clone(), current: one.connected, press: None, asleep: false })
        }).collect();
        vec![column(rows).gap(1.0)]
    }

    fn devices(&mut self, cx: &mut Cx, skin: &Skin, list: &[Device], talk: bool) -> Node<Msg> {
        let rows: Vec<_> = list.iter().map(|device| {
            let id = Id::from(("device", &*device.id));
            let size = if skin.mac { 14.0 } else { 17.0 };
            let sign = if talk { icon(MICROPHONE, size).part(part("slash").opacity(0.0)) } else { icon(BOX, size) };
            self.item(cx, skin, Item { id, sign, name: &device.name, detail: adapter(device), tip: format!("{}\n{}", device.name, device.adapter), current: device.current, press: Some(Msg::Device(device.id.clone())), asleep: false })
        }).collect();
        column(rows).gap(1.0)
    }

    fn speakers(&mut self, cx: &mut Cx, skin: &Skin) -> Vec<Node<Msg>> {
        let Some(sound) = self.state.sound.clone() else { return Vec::new() };
        let mut all = Vec::new();
        if sound.output.is_some() {
            all.push(column([self.volume_strip(cx, skin, "volume-too")]).pad(Edges::css(2.0, 6.0, 6.0, 6.0)));
        }
        all.push(self.head(skin, pick("Graj przez", "Play through")));
        all.push(self.devices(cx, skin, &sound.outputs, false));
        all
    }

    fn microphones(&mut self, cx: &mut Cx, skin: &Skin) -> Vec<Node<Msg>> {
        let Some(sound) = self.state.sound.clone() else { return Vec::new() };
        let (id, muted) = (Id::from("talk-level"), sound.input.is_some_and(|input| input.muted));
        let hovered = cx.hovered(id.of("strip"));
        let sign = microphone(cx, id.of("sign"), skin.sign, muted, hovered);
        let name = pick("Wycisz mikrofon", "Mute microphone");
        // Wyciszony mikrofon włącza tylko przycisk, żeby nikt nie zaczął nadawać przez przypadek.
        let lead = self.lead(cx, skin, sign, Some((id.of("lead"), name, if muted { pick("Włącz mikrofon", "Unmute microphone") } else { name }, muted, Msg::Turn(TALK))));
        let strip = self.strip(cx, skin, id, Slot::Talk, pick("Głośność mikrofonu", "Microphone volume"), Some(lead));
        vec![column([strip]).pad(Edges::css(2.0, 6.0, 6.0, 6.0)), self.head(skin, pick("Mów przez", "Talk through")), self.devices(cx, skin, &sound.inputs, true)]
    }

    fn mixer(&mut self, cx: &mut Cx, skin: &Skin) -> Vec<Node<Msg>> {
        let apps = self.state.sound.as_ref().map(|sound| sound.apps.clone()).unwrap_or_default();
        if apps.is_empty() {
            return vec![self.note(pick("Żaden program nie używa teraz dźwięku.", "No app is playing sound now."))];
        }
        let theme = theme::now();
        let rows: Vec<_> = apps.iter().map(|app| {
            let id = Id::from(("app", &*app.id));
            let glyph = id.of("glyph");
            let hovered = cx.hovered(glyph);
            let near = cx.on(glyph.of("near"), hovered, over(140.0, PLAIN));
            let size = 1.0 + 0.12 * cx.on(glyph.of("size"), hovered, SPRING);
            let seen = cx.ease(glyph.of("seen"), if app.muted { 0.35 } else { 1.0 }, over(200.0, OUT));
            let image = image(cx, glyph, &app.target, &app.name).mat(Mat::scale(size, size)).opacity(seen);
            let [mute, sound] = [format!("{} {}", pick("Wycisz:", "Mute:"), app.name), format!("{} {}", pick("Włącz dźwięk:", "Unmute sound:"), app.name)];
            let node = stack([image]).size(36.0, 36.0).round(11.0).fill(theme.raised.fade(near)).tip(if app.muted { &sound } else { &mute }).role(Role::Switch(app.muted), &mute);
            let node = node.id(glyph).click(Msg::AppMute(app.id.clone()));
            let strip = self.strip(cx, skin, id, Slot::App(app.id.clone()), &format!("{} {}", pick("Głośność:", "Volume:"), app.name), None);
            row([node, column([skin.detail(&app.name).tip(&app.name).margin(Edges::css(0.0, 0.0, 3.0, 0.0)), strip]).flex()]).gap(10.0).pad(Edges::css(6.0, 8.0, 8.0, 8.0))
        }).collect();
        vec![column(rows).gap(1.0)]
    }
}

/// Ikona programu. Dopóki jej nie ma, zastępuje ją litera, żeby miejsce nigdy nie było puste.
fn image(cx: &mut Cx, id: Id, target: &str, name: &str) -> Node<Msg> {
    let found = album::find(&album::Key::Icon(target.to_owned()));
    if let Found::Here(image) = found {
        return picture(image, 24.0, 24.0);
    }
    let age = cx.age(id.of("letter"));
    if matches!(found, Found::Soon) && age < 250.0 {
        cx.later(250.0 - age);
        return blank().size(24.0, 24.0);
    }
    let letter: String = name.trim().chars().take(1).flat_map(char::to_uppercase).collect();
    stack([text(letter).font(13.0, 600)]).size(24.0, 24.0).round(6.0).fill(theme::now().raised)
}
