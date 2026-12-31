//! Widok ogólny: temperatury, dwa przełączniki, a pod każdym jego wentylatory.

use super::{
    curve::{thumb, Look},
    device,
    page::{AGAIN, DRIVER, REMOVE, RENEW},
    state::{asks, degrees, holder, least, number, stranger, within, Board, Busy, Kind, Now, One, Status, What, Who, CPU},
    Msg, Order, Page,
};
use crate::{
    center::{
        bits::{self, button, line, sign, Tone},
        desk::Desk,
    },
    theme,
};
use canvas::{
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat},
    node::{column, icon, row, text, Id, Node, Pack, Ring, Role, Side},
    stage::Cx,
    text::Face,
};
use words::{pick, say};

pub const FAN: &str = r#"<circle cx="10" cy="10" r="1.6"/><path d="M10 8.4C9 5.6 10 3 12.2 3.2c2 .3 1.7 3.4-.9 5.6M11.6 10c2.8-1 5.4 0 5.2 2.2-.3 2-3.4 1.7-5.6-.9M10 11.6c1 2.8 0 5.4-2.2 5.2-2-.3-1.7-3.4.9-5.6M8.4 10c-2.8 1-5.4 0-5.2-2.2.3-2 3.4-1.7 5.6.9"/>"#;
const CARD: &str = r#"<rect x="2.5" y="5" width="15" height="9.5" rx="2"/><circle cx="7" cy="9.75" r="2.2"/><circle cx="13" cy="9.75" r="2.2"/><path d="M5.5 14.5v2M9 14.5v2"/>"#;
const BOARD: &str = r#"<rect x="5" y="5" width="10" height="10" rx="2"/><rect x="8" y="8" width="4" height="4" rx=".8"/><path d="M8 5V2.8M12 5V2.8M8 17.2V15M12 17.2V15M5 8H2.8M5 12H2.8M17.2 8H15M17.2 12H15"/>"#;

pub fn tile(id: &str) -> Id {
    Id::from("kafelek wentylatora").of(id)
}
fn rack_line(what: &What) -> Id {
    Id::from(if *what == What::Card { "wentylatory karty" } else { "płyta główna i procesor" })
}
pub fn switch(what: What) -> Id {
    rack_line(&what).of("switch")
}

/// Liczba z podpisami nad nią i pod nią.
pub fn reading(name: &str, value: &str, about: &str, faint: bool) -> Node<Msg> {
    let theme = theme::now();
    let small = |words: &str| text(words).font(12.0, 400).line(16.0).lines(0).ink(theme.muted);
    column([small(name), text(value).font(25.0, 600).face(Face::Display).tabular().line(31.0).when(faint, |node| node.ink(theme.muted)), small(about)])
        .gap(1.0).min_h(86.0).pad(Edges::css(11.0, 16.0, 10.0, 16.0)).round(16.0).fill(theme.shade).edge(1.0, theme.line).role(Role::Text, format!("{name}: {value}, {about}"))
}

/// Akapit pod przełącznikiem albo pod wykresem (`.about`).
pub fn about(words: &str) -> Node<Msg> {
    text(words).font(13.0, 400).line(19.5).lines(0).ink(theme::now().muted).margin(Edges::css(2.0, 6.0, 2.0, 6.0)).role(Role::Text, "")
}

pub fn none(words: &str) -> Node<Msg> {
    let theme = theme::now();
    row([text(words).font(13.0, 400).line(19.5).lines(0).text_align(canvas::text::Align::Center).shrink(1.0)]).pack(Pack::Center).pad(Edges::css(34.0, 24.0, 34.0, 24.0)).round(16.0).fill(theme.shade).edge(1.0, theme.line).role(Role::Text, "")
}

/// Znak wiersza. Wyłączony blednie sam, bo podpis obok mówi, co się stanie po włączeniu.
pub fn mark(cx: &mut Cx, id: Id, svg: &str, on: bool) -> Node<Msg> {
    column([sign(cx, id, svg, 20.0).opacity(if on { 1.0 } else { 0.62 })])
}

fn flowing(room: f32, gap: f32, all: Vec<(f32, f32, Node<Msg>)>) -> Node<Msg> {
    let mut lines: Vec<Vec<(f32, f32, Node<Msg>)>> = Vec::new();
    for one in all {
        let full = lines.last().is_none_or(|line| line.iter().map(|(least, ..)| least + gap).sum::<f32>() + one.0 > room);
        if full {
            lines.push(Vec::new());
        }
        lines.last_mut().expect("jest wiersz").push(one);
    }
    column(lines.into_iter().map(|line| {
        let spare = room - line.iter().map(|(least, ..)| least + gap).sum::<f32>() + gap;
        let share: f32 = line.iter().map(|(_, grow, _)| grow).sum();
        row(line.into_iter().map(|(least, grow, node)| node.w((least + spare * grow / share).min(room)))).gap(gap).align(Side::Stretch)
    })).gap(gap)
}

/* ---- co mówią przełączniki ---- */

fn starts(now: &Now) -> &'static str {
    if now.installed && !now.outdated { pick("Włączam…", "Switching on…") } else { pick("Czekam na zgodę administratora w oknie Windows…", "Waiting for administrator permission in the Windows window…") }
}
fn older() -> String {
    pick("Pomocnik jest ze starszej wersji Dockyarda", "The helper is from an older version of Dockyard").into()
}

/// Kto rządzi wentylatorami karty. To samo zdanie stoi na stronie jej wentylatora.
pub fn card_status(now: &Now, sure: bool) -> String {
    if let Some(busy) = now.busy.as_ref().filter(|busy| busy.what == What::Card) {
        return busy.about.unwrap_or_default().into();
    }
    let held: Vec<Who> = now.fans.iter().map(|fan| holder(fan, now).0).collect();
    let has = |who: Who| held.contains(&who);
    if now.old {
        if now.lost { pick("Nie udało się sprawdzić karty", "The card could not be checked") } else { pick("Sprawdzam kartę…", "Checking the card…") }
    } else if sure {
        pick("Kliknij jeszcze raz, żeby usunąć pomocnika", "Click once more to remove the helper")
    } else if let Some(support) = &now.support {
        // Bez wentylatorów karty i gniazd powód jest niżej.
        return if now.sockets().next().is_some() { support.clone() } else { pick("Tą kartą nie da się sterować", "This card cannot be controlled").into() };
    } else if let Some(trouble) = &now.trouble {
        return trouble.clone();
    } else if !now.on && has(Who::Other) {
        pick("Wentylatorami karty steruje inny program", "Another program controls the card's fans")
    } else if !now.on && now.installed {
        pick("Karta steruje sobą sama", "The card controls itself")
    } else if !now.on {
        pick("Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora", "The card controls itself. Windows will ask for administrator permission when you turn this on")
    } else if now.outdated {
        return older();
    } else if now.status == Status::Trouble {
        pick("Sterowanie nie działa", "Control does not work")
    } else if now.status != Status::Works {
        pick("Uruchamiam sterowanie…", "Starting the control…")
    } else if has(Who::Full) {
        pick("Pełne obroty: jest za gorąco, zniknął odczyt albo wentylator stanął", "Full speed: it is too hot, the reading has gone, or the fan stopped")
    } else if has(Who::Other) {
        pick("Steruje inny program, więc Dockyard się nie wtrąca", "Another program controls it, so Dockyard stays out")
    } else if has(Who::Own) && !has(Who::Us) {
        pick("Działa. Jest chłodno, więc karta decyduje sama", "It works. It is cool, so the card decides itself")
    } else if has(Who::Wait) {
        pick("Przejmuję wentylatory karty…", "Taking over the card's fans…")
    } else {
        pick("Działa według krzywej", "It works by the curve")
    }.into()
}

fn board_status(now: &Now) -> String {
    if let Some(busy) = now.busy.as_ref().filter(|busy| busy.what == What::Board) {
        return busy.about.unwrap_or_default().into();
    }
    let Some(board) = now.machine.as_ref().filter(|_| !now.old) else {
        return if now.lost { pick("Nie udało się sprawdzić", "Could not check") } else { pick("Sprawdzam…", "Checking…") }.into();
    };
    if !board.on {
        let asks = if now.installed { "" } else { pick(". Przy włączeniu Windows zapyta o zgodę administratora", ". Windows will ask for administrator permission when you turn this on") };
        return board.trouble.clone().or(board.missing.clone()).unwrap_or_else(|| format!("{}{asks}", pick("Temperatury, obroty i sterowanie gniazdami płyty", "Temperatures, speeds and control of the board's headers")));
    }
    if let Some(game) = &board.game {
        return board.trouble.clone().unwrap_or_else(|| say!("Odłączone na czas gry: {game}. Gniazdami steruje BIOS", "Disconnected for the game: {game}. The BIOS controls the headers"));
    }
    if let Some(trouble) = &board.trouble {
        return trouble.clone();
    }
    if now.outdated {
        return older();
    }
    if board.status != Status::Works {
        return pick("Uruchamiam odczyt…", "Starting the reading…").into();
    }
    let foreign = |one: &One| holder(one, now).0 == Who::Other;
    let ours: Vec<&str> = now.sockets().filter(|one| one.runs && !foreign(one)).map(|one| one.name.as_str()).collect();
    match ours.len() {
        0 if now.sockets().any(foreign) => say!("Działa. Częścią gniazd steruje {}", "It works. {} controls some of the headers", stranger(now)),
        0 => pick("Działa. Gniazdami steruje BIOS", "It works. The BIOS controls the headers").into(),
        1 | 2 => say!("Działa. Dockyard steruje: {}", "It works. Dockyard controls: {}", ours.join(", ")),
        count => say!("Działa. Dockyard steruje {count} gniazdami", "It works. Dockyard controls {count} headers"),
    }
}

/// Czemu nie widać gniazd.
pub fn why(now: &Now) -> String {
    if now.machine.as_ref().is_some_and(|board| board.on) { board_status(now) } else { pick("Odczyt płyty głównej jest wyłączony", "Reading the motherboard is off").into() }
}

/* ---- temperatury ---- */

type Heat = (String, Option<f32>, String);

fn processor(now: &Now) -> Heat {
    let name = pick("Procesor", "Processor").to_string();
    let board = now.machine.as_ref();
    if let Some(heat) = board.and_then(|board| board.sensors.iter().find(|sensor| sensor.id == CPU)).and_then(|sensor| sensor.heat) {
        return (name, Some(heat), pick("czujnik w procesorze", "sensor in the processor").into());
    }
    // Bez naszego odczytu temperaturę zna czasem MSI Afterburner. Tę samą pokazuje pasek.
    if now.cpu.is_some() {
        return (name, now.cpu, pick("według MSI Afterburnera", "by MSI Afterburner").into());
    }
    let why = match board {
        None => "",
        _ if now.old => "",
        Some(Board { on: false, missing: Some(_), .. }) => pick("potrzebny sterownik PawnIO", "needs the PawnIO driver"),
        Some(Board { on: false, .. }) => pick("odczyt jest wyłączony", "reading is off"),
        Some(Board { game: Some(_), .. }) => pick("odłączony na czas gry", "disconnected for the game"),
        Some(board) if board.trouble.is_some() || now.outdated => pick("odczyt nie działa", "reading does not work"),
        Some(board) if board.status != Status::Works => pick("uruchamiam odczyt…", "starting the reading…"),
        _ => pick("nie podaje temperatury", "does not report a temperature"),
    };
    (name, None, why.into())
}

/// Sterowanie karty może być wyłączone i nic nie mierzyć. Wtedy tę samą kartę zna też Windows.
fn cards(now: &Now) -> Vec<Heat> {
    let unknown = || pick("nie podaje temperatury", "does not report a temperature").to_string();
    if now.sensors.is_empty() {
        let about = now.gpu.as_ref().map_or_else(|| if now.loaded { unknown() } else { String::new() }, |gpu| gpu.name.clone());
        return vec![(pick("Karta graficzna", "Graphics card").into(), now.gpu.as_ref().and_then(|gpu| gpu.heat), about)];
    }
    now.sensors.iter().map(|sensor| {
        let device = device(sensor, now);
        let heat = sensor.heat.or_else(|| now.gpu.as_ref().filter(|gpu| !now.on && gpu.name == device).and_then(|gpu| gpu.heat));
        (sensor.name.clone(), heat, if heat.is_some() { device.into() } else if now.old { String::new() } else { unknown() })
    }).collect()
}

fn heats(now: &Now, room: f32) -> Node<Msg> {
    let theme = theme::now();
    let late = || if now.lost { pick("brak świeżego odczytu", "no fresh reading") } else { pick("sprawdzam…", "checking…") }.to_string();
    let mut all: Vec<_> = [processor(now)].into_iter().chain(cards(now)).map(|(name, heat, about)| (168.0, 1.0, reading(&name, &degrees(heat), &if about.is_empty() { late() } else { about }, heat.is_none()))).collect();
    let rest: Vec<_> = now.machine.iter().flat_map(|board| &board.sensors).filter(|sensor| sensor.id != CPU).collect();
    if !rest.is_empty() {
        // Szerokość pola zależy od tego, ile zostało obok liczb, więc kolumny same dzielą ją między siebie.
        let count = all.len() as f32;
        let beside = room >= (168.0 + 8.0) * count + 370.0;
        let wide = if beside { 370.0 + 2.6 / (count + 2.6) * (room - (168.0 + 8.0) * count - 370.0) } else { room } - 32.0;
        let spots = rest.iter().map(|sensor| {
            let value = degrees(sensor.heat);
            let said = format!("{}: {value}", sensor.name);
            row([text(sensor.name.clone()).font(12.0, 400).ink(theme.muted).flex(), text(value).font(12.0, 600).tabular()]).gap(8.0).h(22.0).role(Role::Text, said)
        }).collect::<Vec<_>>();
        let columns = (((wide + 28.0) / 198.0).floor() as usize).clamp(1, spots.len());
        let each = (wide - 28.0 * (columns - 1) as f32) / columns as f32;
        let mut spots = spots.into_iter().map(|spot| spot.w(each)).peekable();
        let mut lines = Vec::new();
        while spots.peek().is_some() {
            lines.push(row(spots.by_ref().take(columns).collect::<Vec<_>>()).gap(28.0));
        }
        all.push((370.0, 2.6, column(lines).pack(Pack::Center).pad(Edges::css(8.0, 16.0, 8.0, 16.0)).round(16.0).fill(theme.shade).edge(1.0, theme.line)));
    }
    flowing(room, 8.0, all).role(Role::None, pick("Temperatury", "Temperatures"))
}

/* ---- kafelki ---- */

/// Kafelek wentylatora. Czego nie da się zmienić, nie udaje przycisku.
fn fan(cx: &mut Cx, one: &One, now: &Now, wide: f32) -> Node<Msg> {
    let (id, theme, opens) = (tile(&one.id), theme::now(), one.kind != Kind::Gauge);
    let (who, whose) = holder(one, now);
    let near = opens && (cx.hovered(id) || cx.ringed(id));
    let mute = one.plug && one.rpm == Some(0); // to nie znaczy, że stoi
    let set = one.speed.map(|speed| format!("{speed}%"));
    let (big, small) = match one.rpm {
        Some(0) if mute => (String::new(), if one.quieted { pick("sygnał zniknął", "signal gone") } else { pick("bez sygnału", "no signal") }),
        Some(0) => (pick("Stoi", "Stopped").into(), ""),
        Some(rpm) => (number(rpm), pick("obr./min", "rpm")),
        None if one.kind == Kind::Card => (set.clone().unwrap_or("–".into()), ""),
        None => ("–".into(), ""),
    };
    // Nazwę „Wentylator” podaje usługa po polsku; po angielsku też, gdy tak przyjdzie: bez tłumaczenia od tego miejsca
    let name = if one.kind == Kind::Card && ["Wentylator", "Fan"].contains(&&*one.name) { pick("Wentylator karty", "Card fan").to_string() } else { one.name.clone() };
    // bez tłumaczenia do tego miejsca
    let how = set.filter(|set| *set != big).into_iter().chain([whose]).collect::<Vec<_>>().join(" · ");
    let said = [format!("{big} {small}").trim().to_string(), how.clone()].join(", ");

    let strong = text(big.clone()).font(21.0, 600).face(Face::Display).tabular().line(30.0);
    let unit = text(small).font(11.5, 400).line(16.0).ink(theme.muted);
    let left = match (big.is_empty(), small.is_empty()) {
        (true, _) => row([unit]),
        (false, true) => row([strong]),
        // Wspólna linia pisma: mniejszy napis stoi niżej.
        _ => row([strong, unit.margin(Edges::css(5.0, 0.0, 0.0, 4.0))]),
    };
    let mut value = row([left]).h(if one.silent { 24.0 } else { 30.0 });
    if opens {
        let used = canvas::layout::measure(&value, None, cx.words()).w;
        let most = if one.silent { 44.0 } else { 58.0 };
        let glow = cx.on(id.of("krzywa"), near, over(150.0, PLAIN));
        let look = Look { wide: (wide - 26.0 - used - 8.0).clamp(0.0, most), ours: who == Who::Us, near: glow, faint: one.silent };
        value = row([value.flex(), thumb(&within(&one.curve, least(one), one.max), asks(one, now).heat, look)]);
    }
    let turn = cx.on(id.of("śmigło"), near, over(900.0, EASE));
    let color = if matches!(who, Who::Us | Who::Trial) { theme.accent } else if who == Who::Full { theme.danger } else { theme.muted };
    let blades = icon(FAN, 15.0).stroke(1.5).ink(color).mat(Mat::turn(180.0 * turn)).layer();
    let how = row([blades, text(how).font(11.5, 400).tabular().line(16.0).lines(0).flex().ink(if who == Who::Full { theme.danger } else { theme.muted })]).gap(6.0).align(Side::Start);
    let rest = if one.silent { theme.shade.alpha(0.0) } else { theme.raised };
    let hot = cx.hovered(id);
    let fill = cx.tint(id.of("fill"), if hot { theme.edge } else { rest }, over(150.0, PLAIN));
    let node = column([text(name.clone()).font(13.0, if one.silent { 400 } else { 600 }).line(17.0).lines(0), value, how])
        .gap(if one.silent { 0.0 } else { 1.0 }).pack(Pack::Between).pad(Edges::css(10.0, 13.0, 9.0, 13.0)).round(13.0).id(id);
    let node = if one.silent || !opens { node.edge(1.0, theme.line) } else { node };
    if !opens {
        return node.role(Role::Text, format!("{name}: {said}"));
    }
    let tip = if one.silent { pick("Płyta nie dostaje stąd sygnału obrotów. To nie znaczy, że wentylator stoi", "The board gets no speed signal from here. That does not mean the fan is stopped") } else { pick("Otwórz krzywą", "Open the curve") };
    node.fill(fill).ring(Ring::Usual).click(Msg::Open(one.id.clone())).tip(tip).role(Role::Button, name).value(said)
}

fn tiles(cx: &mut Cx, all: Vec<&One>, now: &Now, name: &str, room: f32) -> Option<Node<Msg>> {
    if all.is_empty() {
        return None;
    }
    let least = (room * 0.17).max(164.0);
    let count = ((room + 8.0) / (least + 8.0)).floor().max(1.0);
    let wide = (room - 8.0 * (count - 1.0)) / count;
    let all = all.into_iter().map(|one| fan(cx, one, now, wide)).collect();
    Some(bits::grid(room, least, 8.0, false, true, all).role(Role::None, name))
}

fn rack(all: Vec<Node<Msg>>) -> Node<Msg> {
    let theme = theme::now();
    let bare = all.len() < 2;
    let mut all = all.into_iter();
    let first = all.next();
    let rest = column(all).gap(8.0).pad(Edges::all(8.0));
    column(first).kids((!bare).then_some(rest)).round(18.0).fill(theme.shade).edge(1.0, theme.line)
}

impl Page {
    pub(super) fn overview(&mut self, cx: &mut Cx, now: &Now, room: f32) -> Node<Msg> {
        let inside = room - 16.0;
        let mut all = vec![heats(now, room)];

        let card = [Some(self.card(cx, now)), tiles(cx, now.cards.iter().collect(), now, pick("Wentylatory karty", "Card fans"), inside)];
        all.push(rack(card.into_iter().flatten().collect()));

        let on = match &now.busy {
            Some(busy) if busy.what == What::Board => busy.on,
            _ => now.machine.as_ref().is_some_and(|board| board.on),
        };
        let games = (now.machine.is_some() && !on).then(|| about(pick(
            "Odczyt płyty i procesora korzysta ze sterownika PawnIO. Niektóre gry z ochroną przed oszustami, np. Battlefield 6, mogą się przez to wyłączać. Na czas znanych gier Dockyard się odłącza, a przełącznik wyłączysz w każdej chwili.",
            "Reading the board and the processor uses the PawnIO driver. Some games with anti-cheat protection, for example Battlefield 6, may shut down because of it. For the games known to do this, Dockyard disconnects, and you can turn the switch off at any time.",
        )).margin(Edges::css(0.0, 8.0, 4.0, 8.0)));
        let ours = |silent: bool| now.plugs.iter().filter(|one| one.silent == silent).collect::<Vec<_>>();
        let board = [
            Some(self.board(cx, now, on)), games, tiles(cx, ours(false), now, pick("Wentylatory płyty głównej", "Board fans"), inside),
            tiles(cx, ours(true), now, pick("Gniazda bez sygnału obrotów", "Headers without a speed signal"), inside),
        ];
        all.push(rack(board.into_iter().flatten().collect()));

        if now.known && now.fans.is_empty() && now.sockets().next().is_none() {
            all.push(none(now.support.as_deref().unwrap_or(pick("Nie znaleziono wentylatora, którym można sterować", "No fan that can be controlled was found"))));
        }
        column(all).gap(8.0)
    }

    fn card(&mut self, cx: &mut Cx, now: &Now) -> Node<Msg> {
        let id = rack_line(&What::Card);
        let on = now.busy.as_ref().filter(|busy| busy.what == What::Card).map_or(now.on, |busy| busy.on);
        let free = now.busy.is_none();
        let locked = !free || !now.known || now.support.is_some() && !on; // wyłączyć da się zawsze
        let sign = mark(cx, id, CARD, on);
        let mut card = line(id, CARD, pick("Karta graficzna", "Graphics card"), card_status(now, self.sure.asks())).picture(sign).fault(free && now.trouble.is_some() && now.support.is_none());
        if free && self.renews(now, on) {
            card = card.control(button(cx, RENEW, pick("Odśwież", "Refresh"), Tone::Quiet, Some(Msg::Renew)));
        }
        if free && now.installed && !on && !now.machine.as_ref().is_some_and(|board| board.on) {
            let words = if self.sure.asks() { pick("Na pewno?", "Are you sure?") } else { pick("Usuń pomocnika", "Remove the helper") };
            let tip = pick("Odinstalowuje z Windows część Dockyarda, która czyta temperatury i steruje wentylatorami", "Uninstalls from Windows the part of Dockyard that reads temperatures and controls the fans");
            card = card.control(button(cx, REMOVE, words, Tone::Quiet, Some(Msg::Remove)).tip(tip).leave(Msg::Unsure));
        } else {
            self.sure.away();
        }
        card.stuck(locked).switch(cx, Some(on), Msg::Card).loose(cx, [18.0; 4], 62.0, Edges::css(6.0, 16.0, 6.0, 16.0))
    }
    fn renews(&self, now: &Now, on: bool) -> bool {
        now.outdated && on && now.support.is_none()
    }

    fn board(&mut self, cx: &mut Cx, now: &Now, on: bool) -> Node<Msg> {
        let id = rack_line(&What::Board);
        let (free, board) = (now.busy.is_none(), now.machine.clone().unwrap_or_default());
        let locked = !free || now.machine.is_none() || board.missing.is_some() && !on;
        let sign = mark(cx, id, BOARD, on);
        let mut card = line(id, BOARD, pick("Płyta główna i procesor", "Motherboard and processor"), board_status(now)).picture(sign).fault(free && !now.old && board.on && board.game.is_none() && board.trouble.is_some());
        // Jeden guzik wystarczy dla obu.
        if free && now.outdated && on && !self.renews(now, now.on) {
            card = card.control(button(cx, AGAIN, pick("Odśwież", "Refresh"), Tone::Quiet, Some(Msg::Again)));
        }
        if free && board.missing.is_some() {
            card = card.control(button(cx, DRIVER, pick("Pobierz PawnIO", "Download PawnIO"), Tone::Quiet, Some(Msg::Driver)).tip(pick("Otwiera pawnio.eu w przeglądarce", "Opens pawnio.eu in the browser")));
        }
        card.stuck(locked).switch(cx, Some(on), Msg::Board).loose(cx, [18.0; 4], 62.0, Edges::css(6.0, 16.0, 6.0, 16.0))
    }

    /// Kliknięty przełącznik albo guzik, który rusza sprzęt.
    pub(super) fn flip(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        let now = self.snapshot(cx.now);
        if now.busy.is_some() {
            return;
        }
        let first = self.chosen(&now).into_iter().next();
        let card = |on: bool| (Busy { what: What::Card, on, about: Some(if on { starts(&now) } else { pick("Oddaję wentylatory karcie…", "Handing the fans back to the card…") }) }, Order::Switch(on));
        let board = |on: bool| (Busy { what: What::Board, on, about: Some(if on { starts(&now) } else { pick("Zamykam odczyt…", "Closing the reading…") }) }, Order::Machine(on));
        let plug = Id::from(super::page::PLUG).of("switch");
        let (home, (busy, order)) = match (message, first) {
            (Msg::Card, _) => (switch(What::Card), card(!now.on)),
            (Msg::Renew, _) => (switch(What::Card), card(true)),
            (Msg::Board, _) => (switch(What::Board), board(!now.machine.as_ref().is_some_and(|board| board.on))),
            (Msg::Again, _) => (switch(What::Board), board(true)),
            (Msg::Plug, Some(one)) if one.kind == Kind::Card => (plug, card(!now.on)),
            (message, Some(one)) if one.kind == Kind::Socket => {
                let (fan, what) = (one.id.clone(), What::Socket(one.id.clone()));
                (plug, match message {
                    Msg::Plug => (Busy { what, on: !one.on, about: Some(pick("Przełączam…", "Switching…")) }, Order::Socket { fan, on: !one.on }),
                    Msg::Pump => (Busy { what, on: false, about: None }, Order::Pump { fan, on: !one.marked }),
                    Msg::Spin if !one.spinning => (Busy { what, on: false, about: None }, Order::Spin { fan }),
                    _ => return,
                })
            }
            _ => return,
        };
        self.sure.away();
        self.order(busy, home, order, desk, cx);
    }
}
