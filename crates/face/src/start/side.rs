//! Boczny panel Startu: konto, foldery i zasilanie. W wyspie to te same guziki, tylko okrągłe, w rzędzie obok szukania.

use super::{Act, Msg, Power, Start};
use crate::theme;
use canvas::{
    color::black,
    curve::{keys, over, BOTH, EASE, PLAIN, SPRING},
    geom::{Edges, Mat},
    node::{blank, column, icon, part, picture, row, stack, text, Id, Node, Ring, Role},
    stage::Cx,
    text::{Align, Face, Text, Type},
};
use words::{pick, say};

pub(super) struct Link {
    pub target: &'static str,
    name: (&'static str, &'static str),
    svg: &'static str,
    /// Rusza się cały rysunek, a nie tylko jego część.
    whole: Whole,
}

#[derive(Clone, Copy, PartialEq)]
enum Whole {
    No,
    Sway,
    Lift,
}

// Oba języki obok siebie: bez tłumaczenia od tego miejsca
pub(super) const LINKS: [Link; 8] = [
    Link { target: "ms-settings:yourinfo", name: ("Twoje konto", "Your account"), svg: "", whole: Whole::No },
    Link { target: "shell:Desktop", name: ("Pulpit", "Desktop"), whole: Whole::Lift, svg: r#"<svg viewBox="0 0 20 20"><rect x="3" y="4" width="14" height="9.5" rx="1.8"/><path d="M10 13.5v3M7 16.5h6"/></svg>"# },
    Link { target: "shell:Personal", name: ("Dokumenty", "Documents"), whole: Whole::Sway, svg: r#"<svg viewBox="0 0 20 20"><path d="M5.5 3h6l3.5 3.5V17h-9.5ZM11.5 3v3.5H15M8 10.5h4.5M8 13.5h4.5"/></svg>"# },
    Link { target: "shell:Downloads", name: ("Pobrane", "Downloads"), whole: Whole::No, svg: r#"<svg viewBox="0 0 20 20"><path class="drop" d="M10 3.5V12m-3.5-3.3L10 12.2l3.5-3.5"/><path d="M4 16.5h12"/></svg>"# },
    Link { target: "shell:My Pictures", name: ("Obrazy", "Pictures"), whole: Whole::No, svg: r#"<svg viewBox="0 0 20 20"><rect x="3" y="4" width="14" height="12" rx="2"/><circle class="lift" cx="7.3" cy="8.2" r="1.3"/><path d="m4 14 3.8-3.5 2.7 2.4 2.6-2.9 3.9 4"/></svg>"# },
    Link { target: "shell:MyComputerFolder", name: ("Pliki", "Files"), whole: Whole::Sway, svg: r#"<svg viewBox="0 0 20 20"><path d="M3 6.2c0-.9.6-1.5 1.5-1.5h3.3l1.7 1.8h6c.9 0 1.5.6 1.5 1.5v6c0 .9-.6 1.5-1.5 1.5h-11c-.9 0-1.5-.6-1.5-1.5Z"/></svg>"# },
    Link { target: "ms-settings:", name: ("Ustawienia", "Settings"), whole: Whole::No, svg: r#"<svg viewBox="0 0 20 20"><path d="M3.5 6.5h7M15 6.5h1.5M3.5 13.5H5M9.5 13.5h7"/><circle class="slide" cx="12.7" cy="6.5" r="2.2"/><circle class="slide-back" cx="7.2" cy="13.5" r="2.2"/></svg>"# },
    Link { target: "dockyard:center", name: ("Dockyard", "Dockyard"), whole: Whole::No, svg: r#"<svg viewBox="0 0 20 20"><path d="M3 16h14"/><path class="lift" d="M5.5 12.5V8M10 12.5V4.5M14.5 12.5V9.5"/></svg>"# },
];
// bez tłumaczenia do tego miejsca

const POWERS: [Power; 4] = [Power::Lock, Power::Sleep, Power::Restart, Power::Shutdown];
/// Drugie kliknięcie liczy się dopiero po takim czasie: dwuklik i przytrzymany Enter to za mało, bo pytania nikt nie zdążyłby przeczytać.
const READ: f64 = 700.0;

pub(super) fn power_id(power: Power) -> Id {
    ("zasilanie", power as usize).into()
}

impl Power {
    fn name(self) -> &'static str {
        match self {
            Power::Lock => pick("Zablokuj", "Lock"),
            Power::Sleep => pick("Uśpij", "Sleep"),
            Power::Restart => pick("Uruchom ponownie", "Restart"),
            Power::Shutdown => pick("Wyłącz", "Shut down"),
        }
    }
    fn ask(self) -> Option<&'static str> {
        match self {
            Power::Restart => Some(pick("Uruchomić ponownie?", "Restart now?")),
            Power::Shutdown => Some(pick("Wyłączyć komputer?", "Shut down the computer?")),
            _ => None,
        }
    }
    fn svg(self) -> &'static str {
        match self {
            Power::Lock => r#"<svg viewBox="0 0 20 20"><rect x="4" y="9" width="12" height="7.5" rx="2"/><path class="lift" d="M6.8 9V6.6a3.2 3.2 0 0 1 6.4 0V9"/></svg>"#,
            Power::Sleep => r#"<svg viewBox="0 0 20 20"><path d="M16 12.2A6.6 6.6 0 0 1 7.8 4a6.6 6.6 0 1 0 8.2 8.2Z"/></svg>"#,
            Power::Restart => r#"<svg viewBox="0 0 20 20"><path d="M15.8 10a5.8 5.8 0 1 1-1.9-4.3L16 7.6M16 3.8v3.8h-3.8"/></svg>"#,
            Power::Shutdown => r#"<svg viewBox="0 0 20 20"><path class="glow" d="M10 3v6.5"/><path d="M6 5.4a6 6 0 1 0 8 0"/></svg>"#,
        }
    }
}

/// Każda ikona rusza się zgodnie z tym, co przedstawia. `turn` i `size` to jej położenie pod wskaźnikiem.
fn alive(cx: &mut Cx, id: Id, svg: &str, side: f32, whole: Whole, (turn, size): (f32, f32)) -> Node<Msg> {
    let hovered = cx.hovered(id);
    let grown = cx.on(id.of("rośnie"), hovered, SPRING);
    let t = cx.play(id.of("ruch"), hovered as usize, 700.0).filter(|_| hovered);
    let at = |frames: &[(f32, f32)], t: Option<f32>, rest: f32| t.map_or(rest, |t| keys(t, frames, BOTH, rest));
    // Ruch całej ikony na ten czas zabiera jej powiększenie, jak w arkuszu.
    let keep = if whole == Whole::No { 1.0 } else { at(&[(0.3, 0.0), (0.7, 0.0)], t, 1.0) };
    let k = 1.0 + (size - 1.0) * grown * keep;
    let mut mat = Mat::scale(k, k).then(&Mat::turn(turn * grown));
    match whole {
        Whole::Sway => mat = mat.then(&Mat::turn(at(&[(0.25, -14.0), (0.6, 10.0)], t, 0.0))),
        Whole::Lift => mat = mat.then(&Mat::shift(0.0, at(&[(0.4, -2.5), (0.75, 0.6)], t, 0.0))),
        Whole::No => {}
    }
    let node = icon(svg, side).mat(mat);
    let node = match t {
        Some(_) => node.part(part("lift").mat(Mat::shift(0.0, at(&[(0.4, -2.5), (0.75, 0.6)], t, 0.0))))
            .part(part("drop").mat(Mat::shift(0.0, at(&[(0.4, 5.0), (0.41, -5.0), (0.75, 1.0)], t, 0.0))).opacity(at(&[(0.4, 0.0), (0.41, 0.0), (0.75, 1.0)], t, 1.0)))
            .part(part("slide").mat(Mat::shift(at(&[(0.35, -3.5), (0.7, 1.5)], t, 0.0), 0.0)))
            .part(part("slide-back").mat(Mat::shift(at(&[(0.35, -3.5), (0.7, 1.5)], t.map(|t| 1.0 - t), 0.0), 0.0)))
            .part(part("glow").opacity(at(&[(0.4, 0.15)], t, 1.0))),
        None => node,
    };
    node.when(hovered || grown != 0.0, |node| node.sharp(1.2))
}

fn grown_face(cx: &mut Cx, id: Id) -> f32 {
    let hovered = cx.hovered(id);
    1.0 + 0.06 * cx.on(id.of("rośnie"), hovered, SPRING)
}

impl Start {
    pub(super) fn power(&mut self, power: Power, cx: &mut Cx) {
        if power.ask().is_some() {
            match self.armed {
                Some((armed, since)) if armed == power => {
                    if cx.now - since < READ {
                        self.armed = Some((power, cx.now));
                        return;
                    }
                }
                _ => {
                    self.armed = Some((power, cx.now));
                    cx.focus(power_id(power));
                    return;
                }
            }
        }
        self.armed = None;
        (self.tell)(Act::Power(power));
    }

    /// Zdjęcie konta; litera zastępuje je, gdy konto nie ma zdjęcia.
    fn face(&self, side: f32, letter: f32) -> Node<Msg> {
        let theme = theme::now();
        match &self.user.1 {
            Some(image) => picture(image.clone(), side, side).cover().round(side / 2.0),
            None => stack([text(self.user.0.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default()).font(letter, 600).face(Face::Display).line(letter).ink(theme.on_accent)]).size(side, side).round(side / 2.0).fill(theme.accent),
        }
    }

    /// Panel obok listy.
    pub(super) fn nav(&mut self, cx: &mut Cx, wide: f32, high: f32) -> Node<Msg> {
        let theme = theme::now();
        let q = theme.large - 1.0;
        let mut kids = Vec::new();
        for (n, link) in LINKS.iter().enumerate() {
            let id = Id::from(("odnośnik", n));
            let name = pick(link.name.0, link.name.1);
            let near = cx.hovered(id) || cx.ringed(id);
            let node = if n == 0 {
                let k = grown_face(cx, id);
                let ring = blank().at(-1.0, -1.0).size(74.0, 74.0).round(37.0).edge(1.0, theme.edge);
                let face = blank().size(72.0, 72.0).round(36.0).shadow(0.0, 5.0, 16.0, black(0.3)).kids([self.face(72.0, 28.0).at(0.0, 0.0), ring]).when(k != 1.0, |face| face.mat(Mat::scale(k, k)).sharp(1.1));
                column([face, text(self.user.0.as_str()).font(14.0, 600)]).align(canvas::node::Side::Center).gap(10.0).pad(Edges::css(12.0, 8.0, 10.0, 8.0)).margin(Edges::css(0.0, 0.0, 18.0, 0.0)).round(18.0)
            } else {
                row([alive(cx, id, link.svg, 18.0, link.whole, (0.0, 1.16)), text(name)]).gap(11.0).pad(Edges::css(0.0, 12.0, 0.0, 12.0)).h(38.0).round(12.0)
            };
            let tip = if n == 7 { pick("Centrum: wszystkie przełączniki paska", "Dockyard Center: all the bar switches") } else { "" };
            kids.push(node.when(near, |node| node.fill(theme.raised)).id(id).ring(Ring::Off).click(Msg::Open(n)).tip(tip).role(Role::Button, name));
        }
        let panel = column(kids).gap(2.0).pad(Edges::css(14.0, 10.0, 12.0, 10.0)).at(0.0, 0.0).size(wide, high).corners([q, 0.0, 0.0, q]).fill(theme.shade);
        let room = wide - 20.0;
        let step = (room - 4.0 * 36.0) / 3.0 + 36.0;
        let mut all = Vec::new();
        for (n, power) in POWERS.into_iter().enumerate() {
            let button = self.button(cx, power, 36.0);
            let shown = self.asks(cx, power);
            let (up, seen) = (5.0 * (1.0 - cx.on(power_id(power).of("dymek"), shown, over(220.0, EASE))), cx.on(power_id(power).of("krycie"), shown, over(140.0, PLAIN)));
            let bubble = (seen > 0.0).then(|| {
                let (words, w, h) = self.bubble(cx, power);
                // Skrajne dymki trzymają się swoich boków, a pozostałe środka.
                let x = [0.0, 18.0 - w / 2.0, 18.0 - w / 2.0, 36.0 - w][n];
                words.at(10.0 + n as f32 * step + x, high - 12.0 - 36.0 - 9.0 - h).mat(Mat::shift(0.0, up)).opacity(seen)
            });
            all.push(button.at(10.0 + n as f32 * step, high - 12.0 - 36.0));
            all.extend(bubble);
        }
        blank().at(0.0, 0.0).size(wide, high).kid(panel).kids(all)
    }

    /// Guziki w rzędzie obok szukania. Same ikony potrzebują podpisu w dymku.
    pub(super) fn round(&mut self, cx: &mut Cx, w: f32) -> Vec<Node<Msg>> {
        let theme = theme::now();
        // Konto stoi na końcu.
        (1..=LINKS.len()).map(|at| at % LINKS.len()).enumerate().map(|(place, n)| {
            let (id, link) = (Id::from(("odnośnik", n)), &LINKS[n]);
            let name = pick(link.name.0, link.name.1);
            let near = cx.hovered(id) || cx.ringed(id);
            let inside = if n == 0 {
                let k = grown_face(cx, id);
                self.face(26.0, 12.0).when(k != 1.0, |face| face.mat(Mat::scale(k, k)).sharp(1.1))
            } else {
                alive(cx, id, link.svg, 19.0, link.whole, (0.0, 1.16))
            };
            // Konto ma w arkuszu własne odstępy, więc stoi trochę wyżej niż reszta.
            let (top, high, inside) = if n == 0 { (4.0, 48.0, inside.margin(Edges::css(2.0, 0.0, 0.0, 0.0))) } else { (19.0, 36.0, inside) };
            stack([inside]).at(w - 12.0 - (8 - place) as f32 * 36.0, top).size(36.0, high).round(18.0).when(near, |node| node.fill(theme.raised)).id(id).ring(Ring::Off).click(Msg::Open(n)).tip(name).role(Role::Button, name)
        }).collect()
    }

    /// W wyspie widać jeden guzik zasilania, a pozostałe wysuwają się nad nim.
    pub(super) fn stack(&mut self, cx: &mut Cx, w: f32, h: f32) -> Node<Msg> {
        const SIDE: f32 = 38.0;
        const STEP: f32 = SIDE + 3.0;
        let theme = theme::now();
        let open = cx.hovered("zasilanie") || POWERS.iter().any(|power| cx.focused(power_id(*power)));
        let (seen, near) = (cx.on("zasilanie widać", open, over(140.0, PLAIN)), cx.on("zasilanie rośnie", open, over(300.0, EASE)));
        let high = 4.0 * SIDE + 9.0;
        let (x, y) = (w - 11.0 - SIDE, h - 9.0 - high);
        // Zwinięte guziki przepuszczają kliknięcia do listy pod nimi, więc całe miejsce jest wtedy tylko na dolnym.
        let up = if open { 0.0 } else { 3.0 * STEP };
        let mut kids = Vec::new();
        if seen > 0.0 {
            let back = blank().at(-5.0, -5.0 - up).size(SIDE + 10.0, high + 10.0).round(24.0).fill(theme.island).shadow(0.0, 3.0, 12.0, black(0.34)).pivot(0.5, 1.0).mat(Mat::scale(1.0, 0.3 + 0.7 * near)).opacity(seen);
            kids.push(back.off().layer());
        }
        let aside = POWERS[..3].iter().any(|power| cx.hovered(power_id(*power)) || cx.ringed(power_id(*power)));
        let mut bubbles = Vec::new();
        for (n, power) in POWERS.into_iter().enumerate() {
            let (id, last) = (power_id(power), n == 3);
            let button = self.button(cx, power, SIDE).at(0.0, n as f32 * STEP - up);
            if last {
                kids.push(button.layer());
            } else if seen > 0.0 || near > 0.0 {
                kids.push(button.opacity(seen).mat(Mat::shift(0.0, 14.0 * (1.0 - near))).when(!open, Node::off).layer());
            }
            // Obok dolnego guzika leży pigułka, więc jego pytanie staje nad nią i ustępuje sąsiadowi, na którego się wskazuje.
            let shown = self.asks(cx, power) && !(last && aside);
            let (away, seen) = (6.0 * (1.0 - cx.on(id.of("dymek"), shown, over(220.0, EASE))), cx.on(id.of("krycie"), shown, over(140.0, PLAIN)));
            if seen > 0.0 {
                let (words, wide, tall) = self.bubble(cx, power);
                let bar = theme::look().style.bar.height;
                let top = if last { n as f32 * STEP + SIDE - bar - 4.0 - tall } else { n as f32 * STEP + (SIDE - tall) / 2.0 };
                bubbles.push(words.at(-12.0 - wide, top).mat(Mat::shift(away, 0.0)).opacity(seen));
            }
        }
        // Zwinięte guziki przepuszczają kliknięcia do listy pod nimi.
        let area = blank().at(0.0, up).size(SIDE, high - up).id("zasilanie").kids(kids);
        blank().at(x, y).size(SIDE, high).kid(area).kids(bubbles)
    }

    fn asks(&self, cx: &Cx, power: Power) -> bool {
        let id = power_id(power);
        cx.hovered(id) || cx.ringed(id) || self.armed.is_some_and(|armed| armed.0 == power)
    }

    fn button(&self, cx: &mut Cx, power: Power, side: f32) -> Node<Msg> {
        let (id, theme) = (power_id(power), theme::now());
        let armed = self.armed.is_some_and(|armed| armed.0 == power);
        let near = cx.hovered(id) || cx.ringed(id);
        let pose = match power {
            Power::Restart => (360.0, 1.12),
            Power::Sleep => (-24.0, 1.16),
            _ => (0.0, 1.16),
        };
        let size = if theme::look().style.bar.island { 19.0 } else { 18.0 };
        let sign = alive(cx, id, power.svg(), size, Whole::No, pose);
        let node = stack([sign]).size(side, side).round(side / 2.0).id(id).ring(Ring::Off).click(Msg::Power(power)).role(Role::Button, power.name());
        if armed { node.fill(theme.primary).ink(theme.on_primary).value(self.words(power)) } else { node.when(near, |node| node.fill(theme.raised)) }
    }

    fn words(&self, power: Power) -> String {
        match power.ask().filter(|_| self.armed.is_some_and(|armed| armed.0 == power)) {
            Some(ask) => say!("{ask} Kliknij jeszcze raz.", "{ask} Click again."),
            None => power.name().into(),
        }
    }

    /// Dymek nad guzikiem i jego rozmiar.
    fn bubble(&self, cx: &Cx, power: Power) -> (Node<Msg>, f32, f32) {
        const MOST: f32 = 134.0 - 20.0;
        let theme = theme::now();
        let words = self.words(power);
        let look = Type { size: 12.0, weight: 600, line: 15.6, align: Align::Center, ..Type::default() };
        let whole = cx.width(&Text { words: words.clone(), look: Type { align: Align::Start, ..look }, ..Text::default() });
        let block = cx.words().block(&Text { words: words.clone(), look, flow: canvas::text::Flow::Wrap, ..Text::default() }, Some(whole.min(MOST) + 0.5));
        let (w, h) = (whole.min(MOST).ceil() + 20.0, block.lines as f32 * 15.6 + 12.0);
        let ring = blank().at(-1.0, -1.0).size(w + 2.0, h + 2.0).round(11.0).edge(1.0, theme.edge);
        let node = blank().size(w, h).round(10.0).fill(theme.island).shadow(0.0, 4.0, 12.0, black(0.35)).ink(theme.text).kids([text(words).typed(look).lines(0).at(10.0, 6.0).w(w - 20.0), ring]).off().layer();
        (node, w, h)
    }
}
