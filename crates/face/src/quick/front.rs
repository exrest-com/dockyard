//! Pierwszy widok: kafelki, dźwięk i jasność. Kółko w kafelku włącza i wyłącza, a reszta kafelka otwiera jego stronę.

use super::*;
use canvas::{
    curve::{keys, BOTH, OUT, TOUCH},
    node::{blank, row, spring, Pack, Side},
    text::Align,
};

const WIRED: &str = r#"<svg viewBox="0 0 20 20"><g class="net"><rect x="3" y="4" width="14" height="9.5" rx="1.6"/><path d="M10 13.5v3M7 16.5h6"/></g></svg>"#;
const MOBILE: &str = r#"<svg viewBox="0 0 20 20"><g class="net"><path d="M4 16v-2.5M8 16v-5.5M12 16V7.5M16 16V4"/></g></svg>"#;
const NOTHING: &str = r#"<svg viewBox="0 0 20 20"><g class="net"><circle cx="10" cy="10" r="6.6"/><path d="m5.4 5.4 9.2 9.2"/></g></svg>"#;
const SLIDERS: &str = r#"<svg viewBox="0 0 20 20"><path d="M5 3.5v13M10 3.5v13M15 3.5v13"/><g class="one"><circle class="fill" fill="red" stroke="none" cx="5" cy="11.5" r="2"/><circle cx="5" cy="11.5" r="2"/></g><g class="two"><circle class="fill" fill="red" stroke="none" cx="10" cy="7" r="2"/><circle cx="10" cy="7" r="2"/></g><g class="three"><circle class="fill" fill="red" stroke="none" cx="15" cy="12.5" r="2"/><circle cx="15" cy="12.5" r="2"/></g></svg>"#;
const PANES: &str = r#"<svg viewBox="0 0 20 20"><rect class="one" x="3.6" y="3.6" width="5.4" height="5.4" rx="1.4"/><rect class="two" x="11" y="3.6" width="5.4" height="5.4" rx="1.4"/><rect class="three" x="3.6" y="11" width="5.4" height="5.4" rx="1.4"/><rect class="four" x="11" y="11" width="5.4" height="5.4" rx="1.4"/></svg>"#;
const BOX: &str = r#"<svg viewBox="0 0 20 20"><rect x="5" y="2.8" width="10" height="14.4" rx="2.2"/><circle class="cone" cx="10" cy="12" r="2.5"/><path d="M10 6.2v.01"/></svg>"#;
const CHEVRON: &str = r#"<svg viewBox="-1 -1 7 7"><path stroke-linecap="butt" d="M1.97-.505 4.975 2.5 1.97 5.505"/></svg>"#;

/// Jak stoi kafelek: ikona obok napisów albo, tylko w macOS, mała nad nimi.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    Row,
    Small,
}

struct Tile<'a> {
    id: &'static str,
    form: Form,
    on: bool,
    sign: Node<Msg>,
    /// Który przełącznik jest w kółku; bez niego kółko to tylko znak.
    turn: Option<usize>,
    /// Klika się cały kafelek, a nie tylko napisy.
    whole: bool,
    name: &'a str,
    small: &'a str,
    tip: &'a str,
    press: Msg,
}

/// Powiększenie wokół punktu rysunku.
fn about(x: f32, y: f32, mat: Mat) -> Mat {
    mat.around(Point { x, y })
}

fn joined(parts: impl IntoIterator<Item = Option<String>>, between: &str) -> String {
    parts.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(between)
}

fn no_access(access: Access) -> Option<String> {
    Some(match access {
        Access::Internet => return None,
        Access::None | Access::Local => pick("Brak internetu", "No internet"),
        Access::Portal => pick("Zaloguj się na stronie tej sieci", "Sign in on this network’s page"),
    }.to_owned())
}

/// Sprzęt, do którego należy urządzenie. Sterowniki wirtualnych kart powtarzają tu jego nazwę.
pub(super) fn adapter(device: &Device) -> &str {
    let name = device.name.split(" - ").next().unwrap_or("");
    if device.adapter.starts_with(name) { "" } else { &device.adapter }
}

impl Quick {
    /// Sieć, z którą łączy Wi-Fi, razem z kłopotem i VPN-em.
    pub(super) fn current(&self) -> Option<String> {
        let network = self.state.network.as_ref().filter(|network| network.kind == Kind::Wifi)?;
        Some(joined([network.name.clone(), no_access(network.access), network.vpn.as_ref().map(|vpn| format!("VPN: {vpn}"))], ", "))
    }

    fn tile(&mut self, cx: &mut Cx, skin: &Skin, tile: Tile) -> Node<Msg> {
        let (id, theme) = (Id::from(tile.id), theme::now());
        let Tile { form, on, turn, whole, .. } = tile;
        let small = form == Form::Small;
        let hovered = cx.hovered(id);

        // Kółko.
        let (side, round) = if !skin.mac { (40.0, 13.0) } else if small { (24.0, 12.0) } else { (30.0, 15.0) };
        let key = id.of("knob");
        let lit = cx.on(key.of("lit"), on, over(200.0, PLAIN));
        let (mut fill, mut ink) = (if small { CLEAR } else { skin.knob.mix(skin.lit, lit) }, theme.text.mix(skin.on, lit));
        let mut knob = stack([]);
        if let Some(which) = turn {
            if !skin.mac && cx.hovered(key) {
                let bright = |color: Color| Color { r: (color.r * 1.12).min(1.0), g: (color.g * 1.12).min(1.0), b: (color.b * 1.12).min(1.0), ..color };
                (fill, ink) = (bright(fill), bright(ink));
            }
            let pressed = cx.pressed(key);
            let size = cx.ease(key.of("size"), if pressed { 0.9 } else { 1.0 }, TOUCH);
            // Zmiana, która trwa dłużej, pulsuje.
            let busy = self.toggles[which].busy;
            let since = cx.since(key.of("busy"), usize::from(busy)).unwrap_or(0.0) as f32 - 150.0;
            let mut seen = 1.0;
            if busy && !cx.still {
                cx.soon();
                let t = (since.max(0.0) / 700.0) % 2.0;
                seen = 1.0 - 0.5 * BOTH.at(if t > 1.0 { 2.0 - t } else { t });
            }
            let name = tile.name;
            knob = knob.id(key).click(Msg::Turn(which)).role(Role::Switch(on), name).mat(Mat::scale(size, size)).opacity(seen);
            if busy || size != 1.0 {
                knob = knob.layer();
            }
        }
        let knob = knob.kid(tile.sign).size(side, side).round(round).fill(fill).ink(ink);

        // Napisy.
        let (size, line, weight) = if small { (11.0, 13.75, 500) } else { (13.0, if skin.mac { 16.25 } else { 17.55 }, 600) };
        let align = if small { Align::Center } else { Align::Start };
        let mut words = column([text(tile.name).font(size, weight).line(line).text_align(align)]).pack(Pack::Center);
        if !tile.small.is_empty() && !small {
            words = words.kid(text(tile.small).font(skin.small, 400).line(skin.small * if skin.mac { 1.25 } else { 1.35 }).ink(theme.muted));
        }
        if !small {
            words = words.flex().pad(if skin.mac { Edges::sides(3.0, if whole { 0.0 } else { 4.0 }) } else { Edges::css(0.0, 4.0, 0.0, 10.0) });
        }
        let mut all = if small { column([]).align(Side::Center).pack(Pack::Center).gap(3.0).pad(Edges::all(4.0)) } else { row([]).gap(if skin.mac { 9.0 } else { 0.0 }) };
        if !whole {
            let (open, bend) = (id.of("open"), if skin.mac { 8.0 } else { 10.0 });
            let words = if skin.mac { words } else { words.h(58.0) };
            let words = words.id(open).round(bend).click(tile.press).tip(tile.tip).role(Role::Button, tile.name).value(tile.small);
            return self.dress(cx, skin, all.kids([knob, words]).id(id), id, hovered, on);
        }
        if skin.mac && small {
            let down = cx.pressed(id);
            let size = if down { 0.97 } else { 1.0 };
            all = all.mat(Mat::scale(size, size)).when(down, |node| node.layer());
        }
        let node = all.kids([knob, words]).id(id).round(skin.curve).click(tile.press).tip(tile.tip).role(Role::Button, tile.name);
        self.dress(cx, skin, node, id, hovered, on)
    }

    /// W stylu Dockyard każdy kafelek ma własne pole. W macOS dostaje je dopiero ten, kto stawia kafelki.
    fn dress(&self, cx: &mut Cx, skin: &Skin, node: Node<Msg>, id: Id, hovered: bool, on: bool) -> Node<Msg> {
        if skin.mac {
            return node;
        }
        let theme = theme::now();
        let fill = match (on, hovered) {
            (true, false) => skin.back.mix(theme.accent, 0.15),
            (true, true) => skin.back.mix(theme.accent, 0.22),
            (false, true) => theme.raised,
            _ => skin.back,
        };
        let fill = cx.tint(id.of("fill"), fill, over(200.0, PLAIN));
        skin.field(node.h(58.0).pad(Edges::css(0.0, 8.0, 0.0, 9.0))).fill(fill)
    }

    fn network_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32) -> Option<Node<Msg>> {
        let network = self.state.network.as_ref().filter(|network| network.kind != Kind::Wifi)?;
        let vpn = network.vpn.as_ref().map(|vpn| format!("VPN: {vpn}"));
        let (sign, carrier) = match network.kind {
            Kind::Wired => (WIRED, pick("Przez kabel", "Wired")),
            Kind::Mobile => (MOBILE, pick("Sieć komórkowa", "Mobile network")),
            _ => (NOTHING, ""),
        };
        let on = network.kind != Kind::None;
        let (name, small) = if on {
            (network.name.clone().unwrap_or_default(), joined([no_access(network.access).or(Some(carrier.into())), vpn], ", "))
        } else {
            (pick("Brak sieci", "No network").into(), pick("Nic nie jest podłączone", "Nothing is connected").into())
        };
        let hovered = cx.hovered("network");
        let hop = cx.since("network-hop", usize::from(hovered)).filter(|since| hovered && *since < 500.0 && !cx.still);
        let hop = hop.map_or(0.0, |since| {
            cx.soon();
            keys(since as f32 / 500.0, &[(0.4, 1.0)], OUT, 0.0)
        });
        let mat = about(10.0, 16.5, Mat::scale(1.0 + 0.06 * hop, 1.0 + 0.06 * hop)).then(&Mat::shift(0.0, -2.0 * hop));
        let sign = icon(sign, size).part(part("net").mat(mat));
        let tip = joined([Some(name.clone()), Some(small.clone())], "\n");
        Some(self.tile(cx, skin, Tile { id: "network", form: Form::Row, on, sign, turn: None, whole: false, name: &name, small: &small, tip: &tip, press: Msg::Act(Act::Settings("ms-settings:network-status")) }))
    }

    fn wifi_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32) -> Option<Node<Msg>> {
        let wifi = self.wifi()?;
        let small = if !wifi.on {
            pick("Wyłączone", "Off").to_owned()
        } else {
            self.current().unwrap_or_else(|| if !wifi.networks.is_empty() || wifi.blocked { pick("Nie połączono", "Not connected") } else { pick("Szukam sieci…", "Looking for networks…") }.to_owned())
        };
        let hovered = cx.hovered("wifi");
        let far = ripple(cx, "wifi-far".into(), hovered, 600.0, 0.0);
        let near = ripple(cx, "wifi-near".into(), hovered, 600.0, -120.0);
        let sign = icon(WAVES, size).part(part("far").opacity(far)).part(part("near").opacity(near));
        Some(self.page_tile(cx, skin, "wifi", WIFI, sign, "Wi-Fi", &small, Page::Wifi))
    }

    fn bluetooth_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32) -> Option<Node<Msg>> {
        let bluetooth = self.state.bluetooth.as_ref()?;
        let small = if bluetooth.on {
            let connected = joined(bluetooth.devices.iter().filter(|device| device.connected).map(|device| Some(device.name.clone())), ", ");
            if connected.is_empty() { pick("Nic nie połączono", "Nothing connected").to_owned() } else { connected }
        } else {
            pick("Wyłączony", "Off").to_owned()
        };
        let hovered = cx.hovered("bluetooth");
        let tilt = cx.on("bluetooth-tilt", hovered, SPRING);
        let sign = icon(RUNE, size).mat(Mat::scale(1.0 + 0.14 * tilt, 1.0 + 0.14 * tilt).then(&Mat::turn(-8.0 * tilt)));
        Some(self.page_tile(cx, skin, "bluetooth", BLUETOOTH, sign, "Bluetooth", &small, Page::Bluetooth))
    }

    fn talk_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32) -> Option<Node<Msg>> {
        let input = self.input()?;
        let used = self.state.sound.as_ref().and_then(|sound| sound.inputs.iter().find(|device| device.current));
        // Windows nazywa jedyny mikrofon po swojemu, w każdym języku, więc wtedy mówi o nim nazwa sprzętu.
        let used = used.map_or("", |device| if ["Mikrofon", "Microphone"].contains(&&*device.name) { adapter(device) } else { &device.name }); // bez tłumaczenia
        let small = if input.muted {
            pick("Wyciszony", "Muted").to_owned()
        } else if used.is_empty() {
            pick("Włączony", "On").to_owned()
        } else {
            used.to_owned()
        };
        let (hovered, muted) = (cx.hovered("talk"), !self.is_on(TALK));
        let sign = microphone(cx, "talk-sign".into(), size, muted, hovered);
        Some(self.page_tile(cx, skin, "talk", TALK, sign, pick("Mikrofon", "Microphone"), &small, Page::Talk))
    }

    #[allow(clippy::too_many_arguments)]
    fn page_tile(&mut self, cx: &mut Cx, skin: &Skin, id: &'static str, which: usize, sign: Node<Msg>, name: &str, small: &str, page: Page) -> Node<Msg> {
        let press = Msg::Go(page, Some(Id::from(id).of("open")));
        self.tile(cx, skin, Tile { id, form: Form::Row, on: self.is_on(which), sign, turn: Some(which), whole: false, name, small, tip: small, press })
    }

    fn mixer_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32, form: Form) -> Option<Node<Msg>> {
        let apps = &self.state.sound.as_ref().filter(|sound| !sound.apps.is_empty())?.apps;
        let tip = joined(apps.iter().map(|app| Some(app.name.clone())), ", ");
        let hovered = cx.hovered("mixer");
        let far = cx.on("mixer-far", hovered, SPRING);
        let light = theme::now().light;
        let back = if skin.mac { rgb(if light { 0xececee } else { 0x6b6b70 }) } else { skin.back };
        let sign = icon(SLIDERS, size).part(part("fill").ink(back)).part(part("one").mat(Mat::shift(0.0, -5.0 * far))).part(part("two").mat(Mat::shift(0.0, 5.0 * far))).part(part("three").mat(Mat::shift(0.0, -4.0 * far)));
        let press = Msg::Go(Page::Mixer, Some("mixer".into()));
        Some(self.tile(cx, skin, Tile { id: "mixer", form, on: false, sign, turn: None, whole: true, name: pick("Programy", "Apps"), small: pick("Głośność osobno", "Separate volume"), tip: &tip, press }))
    }

    fn more_tile(&mut self, cx: &mut Cx, skin: &Skin, size: f32, form: Form) -> Node<Msg> {
        let hovered = cx.hovered("windows");
        let far = cx.on("windows-far", hovered, SPRING);
        let turned = about(13.7, 6.3, Mat::turn(90.0 * far)).then(&Mat::shift(far, -far));
        let sign = icon(PANES, size).part(part("one").mat(Mat::shift(-far, -far))).part(part("two").mat(turned)).part(part("three").mat(Mat::shift(-far, far))).part(part("four").mat(Mat::shift(far, far)));
        let tip = pick("Szybkie ustawienia Windows: tryb nocny, samolotowy, „Nie przeszkadzać” i reszta", "Windows quick settings: night light, airplane mode, Do not disturb and the rest");
        self.tile(cx, skin, Tile { id: "windows", form, on: false, sign, turn: None, whole: true, name: pick("Więcej", "More"), small: pick("W Windows", "In Windows"), tip, press: Msg::Act(Act::Windows) })
    }

    /// Nagłówek pola: nazwa i to, co obok niej.
    fn cap(&self, skin: &Skin, name: &str, side: Option<Node<Msg>>) -> Node<Msg> {
        let side = side.unwrap_or(blank());
        row([text(name).font(13.0, 600).shrink(0.0), row([side.shrink(1.0)]).pack(Pack::End).flex()]).gap(12.0).align(Side::End).margin(Edges::css(0.0, 0.0, if skin.mac { 7.0 } else { 0.0 }, 0.0))
    }

    fn sound_card(&mut self, cx: &mut Cx, skin: &Skin) -> Option<Node<Msg>> {
        let sound = self.state.sound.as_ref().filter(|_| self.has(Page::Sound))?;
        let through = sound.outputs.iter().find(|device| device.current).map_or(pick("Wybierz głośniki", "Choose speakers").to_owned(), |device| device.name.clone());
        let (output, tip, theme) = (sound.output, format!("{} {through}", pick("Dźwięk idzie przez:", "Sound goes through:")), theme::now());
        // W macOS do głośników prowadzi kółko przy suwaku. Bez działających głośników nie ma suwaka, więc wtedy też napis.
        let to = (!skin.mac || output.is_none()).then(|| {
            let id = Id::from("to");
            let hovered = cx.hovered(id);
            let ink = theme.muted.mix(theme.text, cx.on(id.of("ink"), hovered, over(140.0, PLAIN)));
            let far = 2.0 * cx.on(id.of("far"), hovered, over(200.0, EASE));
            let chevron = icon(CHEVRON, 7.0).stroke(1.5).margin(Edges::css(0.0, 1.0, 1.0, 1.0)).mat(Mat::shift(far, 0.0));
            let node = row([text(&through).font(12.0, 400).line(16.2).shrink(1.0), blank().w(3.0), chevron]).ink(ink).margin(Edges::css(0.0, 0.0, 0.3, 0.0));
            node.id(id).round(6.0).click(Msg::Go(Page::Sound, Some(id))).tip(&tip).role(Role::Button, &through)
        });
        let mut card = column([self.cap(skin, pick("Dźwięk", "Sound"), to)]);
        if output.is_some() {
            let strip = self.volume_strip(cx, skin, "volume").flex();
            let mut line = row([strip]).gap(8.0);
            if skin.mac {
                let id = Id::from("round");
                let hovered = cx.hovered(id);
                let strong = if theme.light { black(0.15) } else { white(0.24) };
                let fill = skin.knob.mix(strong, cx.on(id.of("fill"), hovered, over(140.0, PLAIN)));
                let cone = 1.0 + 0.3 * cx.on(id.of("cone"), hovered, SPRING);
                let sign = icon(BOX, 14.0).stroke(1.8).part(part("cone").mat(about(10.0, 12.0, Mat::scale(cone, cone))));
                let name = pick("Wybierz głośniki", "Choose speakers");
                line = line.kid(stack([sign]).size(26.0, 26.0).round(13.0).fill(fill).id(id).click(Msg::Go(Page::Sound, Some(id))).tip(&tip).role(Role::Button, name));
            }
            card = card.kid(line);
        }
        Some(self.card(skin, card))
    }

    fn card(&self, skin: &Skin, inside: Node<Msg>) -> Node<Msg> {
        let inside = if skin.mac { inside.pad(Edges::css(9.0, 12.0, 12.0, 12.0)) } else { inside.gap(9.0).pad(Edges::css(11.0, 12.0, 12.0, 12.0)) };
        skin.field(inside)
    }

    fn screens_card(&mut self, cx: &mut Cx, skin: &Skin) -> Option<Node<Msg>> {
        let screens = self.state.screens.clone().filter(|screens| !screens.is_empty())?;
        let many = screens.len() > 1; // przy jednym monitorze jego nazwa stoi w nagłówku
        let lamps: Vec<_> = screens.iter().map(|screen| {
            let id = Id::from(("screen", &*screen.id));
            let hovered = cx.hovered(id.of("strip"));
            let turn = 45.0 * cx.on(id.of("turn"), hovered, SPRING);
            let lead = self.lead(cx, skin, icon(SUN, skin.sign).mat(Mat::turn(turn)), None);
            let strip = self.strip(cx, skin, id, Slot::Screen(screen.id.clone()), &format!("{} {}", pick("Jasność:", "Brightness:"), screen.name), Some(lead));
            let name = many.then(|| skin.detail(&screen.name).tip(&screen.name).margin(Edges::css(0.0, 0.0, 4.0, if skin.mac { 2.0 } else { 0.0 })));
            column([]).kids(name).kid(strip)
        }).collect();
        let side = (!many).then(|| skin.detail(&screens[0].name).margin(Edges::css(0.0, 0.0, if skin.mac { -0.4 } else { 0.3 }, 0.0)));
        Some(self.card(skin, column([self.cap(skin, pick("Jasność", "Brightness"), side), column(lamps).gap(10.0)])))
    }

    fn battery_line(&self) -> Option<Node<Msg>> {
        let Battery { level, charging, minutes } = self.state.battery?;
        let minutes = minutes.unwrap_or(0);
        let left = joined([(minutes >= 60).then(|| format!("{} {}", minutes / 60, pick("godz.", "h"))), (!minutes.is_multiple_of(60)).then(|| format!("{} min", minutes % 60))], " ");
        let more = if charging { pick(" · ładuje się", " · charging").to_owned() } else if left.is_empty() { String::new() } else { format!(" · {left}") };
        let line = text(format!("{} {level}%{more}", pick("Bateria", "Battery"))).font(12.0, 400).line(16.2).ink(theme::now().muted);
        let tip = if left.is_empty() || charging { String::new() } else { pick(format!("Zostało {left} pracy na baterii"), format!("About {left} of battery left")) };
        Some(line.tip(tip))
    }

    pub(super) fn front(&mut self, cx: &mut Cx, skin: &Skin) -> Node<Msg> {
        let theme = theme::now();
        let battery = self.battery_line();
        // Tytułu w macOS nie ma, więc nagłówek zostaje tylko dla baterii.
        let header = if skin.mac {
            battery.map(|battery| row([battery]).pad(Edges::css(11.0, 16.0, 0.0, 16.0)))
        } else {
            let title = text(pick("Centrum sterowania", "Control center")).font(16.0, 600).shrink(0.0).role(Role::Heading, "");
            Some(row([title, row([battery.unwrap_or(blank()).shrink(1.0).margin(Edges::css(0.0, 0.0, 1.0, 0.0))]).pack(Pack::End).flex()]).gap(12.0).align(Side::End).pad(Edges::css(14.0, 18.0, 11.0, 18.0)))
        };

        let sign = if skin.mac { 17.0 } else { 20.0 };
        let links: Vec<_> = [self.network_tile(cx, skin, sign), self.wifi_tile(cx, skin, sign), self.bluetooth_tile(cx, skin, sign)].into_iter().flatten().collect();
        let talk = self.talk_tile(cx, skin, sign);
        let waits = links.is_empty() && !self.has(Page::Sound) && self.state.screens.as_ref().is_none_or(Vec::is_empty);
        let mut all = Vec::new();
        if waits {
            // Tylko przy pierwszym otwarciu tuż po starcie programu.
            all.push(text(pick("Odczytuję ustawienia…", "Reading the settings…")).text_align(Align::Center).ink(theme.muted).pad(Edges::sides(14.0, 6.0)));
        }
        if skin.mac {
            let mixer = self.mixer_tile(cx, skin, sign, Form::Small);
            // Samo „Więcej” ma miejsce na zwykły wiersz.
            let single = Edges::css(0.0, 6.0, 0.0, 10.0);
            let small = if mixer.is_some() { self.more_tile(cx, skin, sign, Form::Small) } else { self.more_tile(cx, skin, sign, Form::Row).pad(single) };
            let small = row(mixer.into_iter().chain([small]).map(|tile| skin.field(tile).w(0.0).grow(1.0))).gap(10.0).align(Side::Stretch).min_h(61.0).grow(1.0);
            let talk = talk.map(|talk| skin.field(talk.pad(single)).min_h(61.0).grow(1.0));
            let side = column([]).kids(talk).kid(small).gap(10.0).w(0.0).grow(1.0);
            if links.is_empty() {
                all.push(row([side]).align(Side::Stretch));
            } else {
                let links = links.into_iter().fold(column([spring()]), |all, tile| all.kid(tile.min_h(38.0)).kid(spring()));
                all.push(row([skin.field(links.pad(Edges::css(7.0, 4.0, 7.0, 10.0))).w(0.0).grow(1.0), side]).gap(10.0).align(Side::Stretch));
            }
        } else {
            let mut tiles: Vec<_> = links.into_iter().chain(talk).collect();
            tiles.extend(self.mixer_tile(cx, skin, sign, Form::Row));
            tiles.push(self.more_tile(cx, skin, sign, Form::Row));
            // Kafelek nieparzysty zostałby sam w wierszu, więc ostatni zajmuje wtedy cały.
            let mut tiles = tiles.into_iter().map(|tile| tile.w(0.0).grow(1.0)).peekable();
            while let Some(tile) = tiles.next() {
                all.push(row([tile]).kids(tiles.next()).gap(8.0));
            }
        }
        all.extend(self.trouble());
        let sound = self.sound_card(cx, skin);
        let screens = self.screens_card(cx, skin);
        all.extend(if skin.mac { [screens, sound] } else { [sound, screens] }.into_iter().flatten());
        let main = if skin.mac { column(all).gap(10.0).pad(Edges::all(10.0)) } else { column(all).gap(8.0).pad(Edges::css(0.0, 12.0, 12.0, 12.0)) };
        column([]).kids(header).kid(self.reel.node(cx, "scroll".into(), main, Msg::Roll))
    }
}
