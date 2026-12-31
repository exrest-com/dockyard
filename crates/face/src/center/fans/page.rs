//! Strona jednego wentylatora: jego liczby, kto nim steruje, krzywa i temperatury, których słucha. Karta z
//! kilkoma wentylatorami ma też wspólną stronę dla wszystkich.

use super::{
    curve::{chart, Seen},
    on_card,
    overview::{about, card_status, mark, none, reading, why, FAN},
    state::{asks, degrees, holder, hottest, reason, same_rules, sources, span, stranger, turning, Driven, Kind, Now, One, What, Who},
    stops, Msg, Page,
};
use crate::{
    center::bits::{self, button, line, Tone},
    theme,
};
use canvas::{
    curve::SPRING,
    geom::{Edges, Mat},
    node::{column, icon, row, text, Id, Node, Pack, Role, Side},
    stage::Cx,
    text::Face,
};
use words::{pick, say};

pub const HOME: &str = "powrót do wentylatorów";
pub const PLUG: &str = "kto steruje wentylatorem";
pub const RENEW: &str = "odśwież pomocnika karty";
pub const AGAIN: &str = "odśwież pomocnika płyty";
pub const REMOVE: &str = "usuń pomocnika";
pub const DRIVER: &str = "pobierz PawnIO";
const SPIN: &str = "rozkręć";
const PUMP: &str = "to pompka";
/// Guziki, które znikają albo blokują się, gdy idzie polecenie.
pub const BUTTONS: [&str; 6] = [RENEW, AGAIN, REMOVE, DRIVER, SPIN, PUMP];

/// Strzałka, która pod kursorem wyrywa się w swoją stronę.
fn arrow(cx: &mut Cx, id: Id, svg: &str, size: f32, way: f32) -> Node<Msg> {
    let hot = cx.hovered(id) || cx.ringed(id);
    let far = cx.on(id.of("strzałka"), hot, SPRING);
    icon(svg, size).stroke(1.5).mat(Mat::shift(way * 2.5 * far, 0.0)).layer()
}

impl Page {
    /// Czy przełącznik na tej stronie jest włączony, więc krzywa coś zmienia.
    pub(super) fn runs(&self, first: &One, now: &Now) -> bool {
        let mine = |busy: &&super::Busy| match &busy.what {
            What::Card => first.kind == Kind::Card,
            What::Socket(id) => *id == first.id,
            What::Board => false,
        };
        now.busy.as_ref().filter(mine).filter(|busy| busy.about.is_some()).map_or(first.runs, |busy| busy.on)
    }

    pub(super) fn page(&mut self, cx: &mut Cx, now: &Now, room: f32) -> Node<Msg> {
        let some = self.chosen(now);
        if let Some(first) = some.first() {
            self.title = if first.kind == Kind::Socket { first.name.clone() } else if some.len() > 1 { pick("Wentylatory karty", "Card fans").into() } else { on_card(&first.name) };
        }
        let mut all = vec![self.head(cx, now, !some.is_empty())];
        let (Some(first), Some(seen)) = (some.first(), self.seen(now)) else {
            // Wentylator zniknął, na przykład na czas gry. Strona zostaje i mówi czemu, bo zwykle za chwilę wraca.
            let board = self.pick.as_deref().is_some_and(|id| id.starts_with("board/"));
            let why = if board { why(now) } else { now.support.clone().unwrap_or_else(|| card_status(now, false)) };
            all.push(none(&format!("{} {why}", pick("Tego wentylatora teraz nie widać.", "This fan is not visible now."))));
            return column(all).gap(8.0);
        };
        if first.kind == Kind::Card && now.fans.len() > 1 {
            let ids: Vec<Option<String>> = [None].into_iter().chain(now.fans.iter().map(|fan| Some(fan.id.clone()))).collect();
            let names: Vec<&str> = [pick("Wszystkie", "All")].into_iter().chain(now.fans.iter().map(|fan| fan.name.as_str())).collect();
            let picked = ids.iter().position(|id| *id == self.pick);
            all.push(row([bits::chips(cx, "wentylatory do wyboru", pick("Wentylatory karty", "Card fans"), &names, picked, |at| Msg::Choose(ids[at].clone()))]));
        }
        all.push(readings(&some, now, room));
        all.push(self.plug(cx, &some, now));
        if !same_rules(&some) {
            all.push(about(pick("Te wentylatory mają różne ustawienia. Widać krzywą pierwszego, a każda zmiana punktu ustawi ją wszystkim.", "These fans have different settings. The curve of the first one is shown, and any change to a point sets it for all of them.")));
        }
        all.extend(self.lines(cx, &seen, room));
        if first.kind == Kind::Socket {
            all.push(about(&hint(first)));
        }
        all.extend(heard(cx, first, now));
        let back = if first.kind == Kind::Socket { pick("gniazda płyty wracają do ustawień z BIOS-u", "the board's headers go back to the BIOS settings") } else { pick("karta wraca do swoich ustawień", "the card goes back to its own settings") };
        all.push(about(&format!("{} {back}.", pick("Po wyłączeniu, zamknięciu albo awarii Dockyarda", "After Dockyard is turned off, closed or crashes"))));
        column(all).gap(8.0)
    }

    /// Wykres i pod nim te same punkty jako liczby. Cały ma być widoczny bez przewijania, razem z liczbami nad nim.
    fn lines(&mut self, cx: &mut Cx, seen: &Seen, room: f32) -> [Node<Msg>; 2] {
        let high = (cx.size.h - 376.0).clamp(200.0, 520.0);
        let chart = chart(cx, seen, room, high, &mut self.captions);
        [chart, self.numbers.node(cx, seen, room)]
    }

    fn head(&mut self, cx: &mut Cx, now: &Now, there: bool) -> Node<Msg> {
        let theme = theme::now();
        let id = Id::from(HOME);
        let back = arrow(cx, id, r#"<path d="m11.5 5-5 5 5 5"/>"#, 16.0, -1.0);
        let fill = bits::warm(cx, id, theme.raised, theme.edge);
        let words = pick("Wentylatory", "Fans");
        let home = row([back, text(words).font(12.5, 400)]).gap(5.0).h(30.0).pad(Edges::css(0.0, 14.0, 0.0, 8.0)).round(15.0).fill(fill).id(id).click(Msg::Back).role(Role::Button, words);
        let title = text(self.title.clone()).font(18.0, 600).face(Face::Display).line(24.0).flex().pad(Edges::css(0.0, 4.0, 0.0, 4.0)).role(Role::Heading, self.title.clone());
        let mut all = vec![home, title];
        if there {
            let words = pick("Przywróć zwykłą", "Restore the usual");
            all.push(button(cx, "przywróć zwykłą krzywą", words, Tone::Quiet, Some(Msg::Reset)).tip(pick("Przywraca krzywą, od której zaczyna Dockyard", "Restores the curve Dockyard starts with")));
            let stops = stops(now);
            if stops.len() > 1 {
                let at = self.stop_at(&stops, now) as i32;
                all.push(row([-1, 1].map(|by| {
                    let near = &stops[(at + by).rem_euclid(stops.len() as i32) as usize].1;
                    let name = format!("{}: {near}", if by > 0 { pick("Następny", "Next") } else { pick("Poprzedni", "Previous") });
                    let id = Id::from("sąsiedni wentylator").of(if by > 0 { "następny" } else { "poprzedni" });
                    let mark = arrow(cx, id, if by < 0 { r#"<path d="m12 5-5 5 5 5"/>"# } else { r#"<path d="m8 5 5 5-5 5"/>"# }, 18.0, by as f32);
                    let fill = bits::warm(cx, id, theme.raised.alpha(0.0), theme.raised);
                    row([mark]).pack(Pack::Center).size(32.0, 32.0).round(16.0).fill(fill).id(id).click(Msg::Step(by)).tip(name.clone()).role(Role::Button, name)
                })).margin(Edges::css(-2.0, 0.0, -2.0, 0.0)));
            }
        }
        row(all).gap(8.0)
    }

    fn plug(&mut self, cx: &mut Cx, some: &[One], now: &Now) -> Node<Msg> {
        let (id, first) = (Id::from(PLUG), &some[0]);
        let one = Some(first).filter(|one| one.kind == Kind::Socket);
        let on = self.runs(first, now);
        // Między kliknięciem a odpowiedzią wiadomo tylko, czego chce człowiek.
        let wait = now.busy.as_ref().filter(|busy| if let Some(one) = one { busy.what == What::Socket(one.id.clone()) } else { busy.what == What::Card }).and_then(|busy| busy.about);
        let held = if wait.is_some() { (Who::Own, String::new()) } else { some.iter().map(|fan| holder(fan, now)).find(|(who, _)| *who == Who::Other).unwrap_or_else(|| holder(first, now)) };
        let title = match (held.0, on, one) {
            (Who::Other, ..) => say!("Steruje {}", "Controlled by {}", held.1),
            (_, true, _) => pick("Steruje Dockyard", "Controlled by Dockyard").into(),
            (.., Some(_)) => pick("Steruje BIOS", "Controlled by BIOS").into(),
            (Who::Own, ..) => pick("Steruje karta", "Controlled by card").into(),
            _ => pick("Sterowanie wyłączone", "Control off").into(),
        };
        let status = match one {
            None => card_status(now, false),
            Some(_) if wait.is_some() => wait.unwrap_or_default().into(),
            Some(_) if now.old => why(now),
            Some(_) if held.0 == Who::Trial => pick("Pełne obroty przez chwilę. Posłuchaj, który to", "Full speed for a moment. Listen to which one it is").into(),
            Some(one) if on || one.spinning => driven(one, now),
            Some(_) => pick("Krzywa niżej zadziała po włączeniu", "The curve below works once it is on").into(),
        };
        let sign = mark(cx, id, FAN, on);
        let aloud = if one.is_some() { pick("Dockyard steruje tym gniazdem", "Dockyard controls this header") } else { pick("Dockyard steruje kartą graficzną", "Dockyard controls the graphics card") };
        let mut plug = line(id, FAN, title, status).picture(sign).aloud(aloud).stuck(now.busy.is_some() || one.is_none() && now.support.is_some() && !on);
        if let Some(one) = one {
            // Zajęty guzik tylko blednie, bo zablokowany zgubiłby klawiaturę.
            let faint = |node: Node<Msg>, busy: bool| if busy { node.opacity(0.5) } else { node };
            let busy = now.busy.is_some();
            // Czasem wiadomo to z opisu płyty.
            if !one.pump || one.marked {
                let words = pick("To pompka", "This is a pump");
                let node = button(cx, PUMP, words, if one.marked { Tone::Picked } else { Tone::Quiet }, Some(Msg::Pump)).tip(pick("Pompka nigdy nie zejdzie poniżej 60%", "A pump never goes below 60%")).role(Role::Item(one.marked), words);
                plug = plug.control(faint(node, busy));
            }
            let words = if one.spinning { pick("Rozkręcam…", "Spinning up…") } else { pick("Rozkręć na chwilę", "Spin up for a moment") };
            let node = button(cx, SPIN, words, Tone::Quiet, Some(Msg::Spin)).tip(pick("Pełne obroty przez 6 sekund, żeby usłyszeć, który to wentylator", "Full speed for 6 seconds, so you can hear which fan it is"));
            plug = plug.control(faint(node, busy || one.spinning));
        }
        let theme = theme::now();
        plug.switch(cx, Some(on), Msg::Plug).still().loose(cx, [14.0; 4], 54.0, Edges::css(6.0, 16.0, 6.0, 16.0)).fill(theme.shade).when(!cx.ringed(id.of("switch")), |node| node.edge(1.0, theme.line))
    }
}

/// Czemu gniazdo, które oddano Dockyardowi, kręci się tak, jak się kręci.
fn driven(one: &One, now: &Now) -> String {
    let board = now.machine.as_ref();
    match one.driven {
        Some(Driven::Full) => pick("Teraz pełne obroty, dla bezpieczeństwa", "Now full speed, for safety").into(),
        Some(Driven::Other) if board.is_some_and(|board| board.rival.is_some()) => say!("Zamknij {0}, a Dockyard przejmie gniazdo", "Close {0}, and Dockyard takes the header", stranger(now)),
        Some(Driven::Other) => pick("Coś innego zmienia te obroty, więc Dockyard ustępuje", "Something else changes these speeds, so Dockyard steps back").into(),
        Some(Driven::Curve) => pick("Obroty idą według krzywej niżej", "Speeds follow the curve below").into(),
        _ => board.and_then(|board| board.trouble.clone()).unwrap_or_else(|| pick("Przejmuję gniazdo…", "Taking over the header…").into()),
    }
}

fn hint(one: &One) -> String {
    let silent = if one.rpm != Some(0) {
        ""
    } else if one.quieted {
        pick("Płyta przestała dostawać stąd sygnał obrotów. Sprawdź, czy wentylator się kręci. ", "The board stopped getting a speed signal from here. Check whether the fan spins. ")
    } else {
        pick("Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można. ", "The board does not get a speed signal from here. The fan may be here, for example on a splitter, and it can still be controlled. ")
    };
    format!("{silent}{}", if one.pump { pick("Pompka nigdy nie zejdzie poniżej 60%.", "A pump never goes below 60%.") } else { pick("Jeśli jest tu pompka, zaznacz „To pompka”.", "If there is a pump here, tick “This is a pump”.") })
}

fn readings(some: &[One], now: &Now, room: f32) -> Node<Msg> {
    let warm = hottest(&some[0], now);
    let (turns, how) = turning(some, now);
    let wish = span(some.iter().map(|fan| asks(fan, now).speed.map(u32::from)), "%").filter(|_| !now.old).unwrap_or("–".into());
    // Powód pierwszego, którym rządzi coś innego niż krzywa. Wspólna krzywa daje pozostałym to samo.
    let odd = [Who::Full, Who::Other].iter().find_map(|who| some.iter().find(|fan| holder(fan, now).0 == *who)).unwrap_or(&some[0]);
    let all = [
        reading(&warm.name, &degrees(warm.heat), &warm.about, false), reading(pick("Obroty teraz", "Speed now"), &turns, &how, false),
        reading(pick("Według krzywej", "By the curve"), &wish, &reason(odd, now), false),
    ];
    row(all.map(|one| one.w((room - 16.0) / 3.0))).gap(8.0).align(Side::Stretch)
}

/// Temperatury, których słucha wentylator. Liczy się najwyższa z zaznaczonych.
fn heard(cx: &mut Cx, fan: &One, now: &Now) -> Option<Node<Msg>> {
    let all = sources(fan, now);
    if all.len() < 2 {
        return None;
    }
    let names: Vec<&str> = all.iter().map(|sensor| sensor.name.as_str()).collect();
    let on: Vec<bool> = all.iter().map(|sensor| fan.sensors.contains(&sensor.id)).collect();
    let ids: Vec<String> = all.iter().map(|sensor| sensor.id.clone()).collect();
    let chips = bits::many(cx, "czego słucha wentylator", pick("Temperatura, której słucha wentylator", "Temperature the fan listens to"), &names, &on, |at| Msg::Listen(ids[at].clone()));
    let theme = theme::now();
    let small = text(pick("Liczy się najwyższa z zaznaczonych", "The highest of the ticked ones counts")).font(11.5, 400).ink(theme.muted);
    Some(row([text(pick("Słucha temperatury", "Listens to")).font(13.0, 400), chips.shrink(1.0), small]).gap(8.0).wrap().pad(Edges::css(2.0, 6.0, 2.0, 6.0)))
}
