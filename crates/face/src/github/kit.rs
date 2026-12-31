//! Klocki, z których składają się listy i strony: wiersz, znak, plakietka, kropka testów, twarz konta, mały przycisk.

use super::{data::Ci, Msg};
use crate::{
    album::{self, Key},
    theme::Theme,
    time::{self, Local},
};
use canvas::{
    color::Color,
    curve::{keys, over, BOTH, EASE, SPRING},
    geom::{Edges, Mat},
    node::{blank, icon, picture, row, stack, text, Id, Node, Pack, Part, Ring, Role},
    stage::Cx,
};
use std::rc::Rc;
use words::{pick, plural};

pub struct Kit {
    pub theme: Rc<Theme>,
    pub now: Local,
    pub offset: i64,
    /// Przesunięcie strefy w minutach w chwili podanej w milisekundach: latem jest inne niż zimą.
    pub zone: Option<fn(i64) -> i64>,
    pub big: bool,
    /// Szerokość treści.
    pub wide: f32,
    /// Lista z treścią, jej przewinięcie teraz i w poprzedniej klatce.
    pub list: Id,
    pub scroll: (f32, f32),
}

/// Wskaźnik albo klawiatura jest na tym elemencie.
pub fn lit(cx: &Cx, id: Id) -> bool {
    cx.hovered(id) || cx.ringed(id)
}

/// Ruch części ikony po wejściu wskaźnika: ile z niego minęło.
pub fn play(cx: &mut Cx, id: Id, ms: f32) -> Option<f32> {
    let on = lit(cx, id);
    cx.play(id.of("play"), usize::from(on), ms).filter(|_| on)
}

/// Największe wychylenie w dwóch piątych drogi.
pub fn swing(t: Option<f32>, far: f32) -> f32 {
    t.map_or(0.0, |t| keys(t, &[(0.4, far)], EASE, 0.0))
}

/// `count(3, ["zmiana", "zmiany", "zmian"], ["change", "changes"])` to „3 zmiany” albo „3 changes”.
pub fn count(n: u64, polish: [&'static str; 3], english: [&'static str; 2]) -> String {
    format!("{n} {}", plural(n, polish, english))
}

pub fn join<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Jak idą testy; bez słowa, gdy ich nie ma albo się nie liczą.
pub fn tests(ci: Option<Ci>) -> &'static str {
    match ci {
        Some(Ci::Good) => pick("Testy przechodzą", "Tests pass"),
        Some(Ci::Bad) => pick("Testy nie przechodzą", "Tests fail"),
        Some(Ci::Busy) => pick("Testy trwają", "Tests running"),
        Some(Ci::Skipped) | None => "",
    }
}

/// „812 B”, „4 KB”, „1,3 MB”.
pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{} KB", (bytes as f64 / 1024.0).round());
    }
    let tenths = (bytes as f64 / 1_048_576.0 * 10.0).round() as u64;
    let (whole, rest) = (tenths / 10, tenths % 10);
    let mut digits = whole.to_string();
    // Po polsku odstęp dopiero od pięciu cyfr.
    if digits.len() > pick(4, 3) {
        digits.insert_str(digits.len() - 3, pick("\u{a0}", ","));
    }
    if rest > 0 { format!("{digits}{}{rest} MB", pick(",", ".")) } else { format!("{digits} MB") }
}

/// „12 s”, „3 min 5 s”, „1 godz. 2 min”.
pub fn seconds(n: Option<i64>) -> String {
    match n {
        None => String::new(),
        Some(n) if n < 60 => format!("{n} s"),
        Some(n) if n < 3600 => format!("{} min {} s", n / 60, n % 60),
        Some(n) => format!("{} {} {} min", n / 3600, pick("godz.", "h"), n % 3600 / 60),
    }
}

impl Kit {
    pub fn new(theme: Rc<Theme>, now: Local, offset: i64, big: bool) -> Self {
        Kit { theme, now, offset, zone: None, big, wide: 0.0, list: Id::from("content"), scroll: (0.0, 0.0) }
    }

    /// Ile tego elementu wyjechało już nad górę listy.
    pub fn stuck(&self, cx: &Cx, id: Id) -> f32 {
        let (Some(list), Some(place)) = (cx.place(self.list), cx.place(id)) else { return 0.0 };
        (self.scroll.0 - (place.y - list.y + self.scroll.1)).max(0.0)
    }

    pub fn ago(&self, when: &str) -> String {
        crate::news::ago(when, self.now, time::read(when).map_or(self.offset, |at| self.shift(at)))
    }
    fn shift(&self, at: i64) -> i64 {
        self.zone.map_or(self.offset, |zone| zone(at))
    }
    fn local(&self, when: &str) -> Option<Local> {
        time::read(when).map(|at| Local::new(at, self.shift(at)))
    }
    /// „5.12.2026, 09:05:07” albo „05/12/2026, 09:05:07”.
    pub fn moment(&self, when: &str) -> String {
        let Some(at) = self.local(when) else { return String::new() };
        let day = if words::english() { format!("{:02}/{:02}/{}", at.day, at.month, at.year) } else { format!("{}.{:02}.{}", at.day, at.month, at.year) };
        format!("{day}, {}:{:02}", at.clock(), at.second)
    }
    pub fn clock(&self, when: &str) -> String {
        self.local(when).map(|at| at.clock()).unwrap_or_default()
    }
    /// Nagłówek dnia: „Dzisiaj”, „Wczoraj” albo „Wtorek, 22 grudnia”.
    pub fn day(&self, when: &str) -> String {
        let Some(at) = self.local(when) else { return pick("Dzisiaj", "Today").into() };
        match self.now.days() - at.days() {
            ..=0 => pick("Dzisiaj", "Today").into(),
            1 => pick("Wczoraj", "Yesterday").into(),
            _ => {
                let long = at.long();
                let mut letters = long.chars();
                letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
            }
        }
    }

    pub fn small(&self, words: impl Into<String>) -> Node<Msg> {
        text(words).font(12.0, 400).ink(self.theme.muted)
    }
    /// Dopisek, który zawsze mieści się cały.
    pub fn note(&self, words: impl Into<String>) -> Node<Msg> {
        self.small(words).tabular().shrink(0.0)
    }
    pub fn time(&self, when: &str) -> Node<Msg> {
        self.note(self.ago(when)).tip(self.moment(when))
    }
    pub fn heading(&self, words: impl Into<String>) -> Node<Msg> {
        text(words).font(12.0, 600).ink(self.theme.muted).pad(Edges::css(10.0, 8.0, 6.0, 8.0)).role(Role::Heading, "")
    }
    pub fn quiet(&self, words: impl Into<String>) -> Node<Msg> {
        text(words).lines(0).ink(self.theme.muted).pad(Edges::sides(14.0, 10.0))
    }

    /// Wiersz listy. Bez `click` niczego nie otwiera i nie reaguje na wskaźnik.
    pub fn row(&self, cx: &Cx, id: Id, name: &str, kids: Vec<Node<Msg>>, click: Option<Msg>) -> Node<Msg> {
        let shown = click.is_some() && lit(cx, id);
        row(kids).id(id).gap(12.0).min_h(50.0).pad(Edges::sides(7.0, 10.0)).round(12.0).ring(Ring::Off).when(shown, |row| row.fill(self.theme.raised)).with(click, |row, click| row.click(click).role(Role::Button, name))
    }
    /// Niski wiersz: plik, folder albo rzecz do pobrania.
    pub fn thin(&self, cx: &Cx, id: Id, name: &str, kids: Vec<Node<Msg>>, click: Msg) -> Node<Msg> {
        self.row(cx, id, name, kids, Some(click)).min_h(36.0).pad(Edges::sides(5.0, 10.0))
    }
    /// Dwa wiersze tekstu. W dużym oknie tytuł jest cały, choćby w kilku wierszach.
    pub fn body(&self, title: Node<Msg>, about: String) -> Node<Msg> {
        let about = self.small(about);
        let (title, about) = if self.big { (title.lines(0), about.lines(0).margin(Edges::css(1.0, 0.0, 0.0, 0.0))) } else { (title, about) };
        canvas::node::column([title, about]).flex()
    }

    /// Kolorowy znak z lewej. `turning` to testy, które trwają.
    pub fn sign(&self, cx: &mut Cx, id: Id, svg: &str, hue: Option<Color>, turning: bool) -> Node<Msg> {
        let color = hue.unwrap_or(self.theme.muted);
        let over = cx.hovered(id);
        let grown = 1.0 + 0.16 * cx.on(id.of("sign"), over, SPRING);
        let drawn = icon(svg, 18.0).mat(Mat::scale(grown, grown));
        let drawn = if turning { drawn.mat(Mat::turn(360.0 * cx.round(1400.0, 33.0))).layer() } else { drawn };
        stack([drawn]).size(32.0, 32.0).round(10.0).fill(color.fade(0.15)).ink(color)
    }

    pub fn dot(&self, ci: Option<Ci>) -> Node<Msg> {
        let theme = &self.theme;
        let dot = blank().size(8.0, 8.0).round(4.0);
        match ci {
            Some(Ci::Good) => dot.fill(theme.good),
            Some(Ci::Bad) => dot.fill(theme.danger),
            Some(Ci::Busy) => dot.fill(theme.sun),
            Some(Ci::Skipped) => dot.edge(1.5, theme.muted),
            None => dot.fill(theme.line),
        }
    }

    fn plate(&self, words: &str, ink: Color, fill: Color) -> Node<Msg> {
        text(words).font(11.5, 400).line(17.0).ink(ink).pad(Edges::sides(2.0, 8.0)).round(10.0).fill(fill).shrink(0.0)
    }
    pub fn chip(&self, words: &str) -> Node<Msg> {
        self.plate(words, self.theme.muted, self.theme.raised)
    }
    pub fn good(&self, words: &str) -> Node<Msg> {
        self.plate(words, self.theme.good, self.theme.raised)
    }
    pub fn bad(&self, words: &str) -> Node<Msg> {
        self.plate(words, self.theme.danger, self.theme.danger_soft)
    }
    pub fn violet(&self, words: &str) -> Node<Msg> {
        let theme = &self.theme;
        self.plate(words, theme.glow_violet.mix(theme.text, 0.4), theme.glow_violet.fade(0.16))
    }
    pub fn label(&self, tag: &super::data::Tag) -> Node<Msg> {
        let hue = Color::parse(&format!("#{}", tag.color)).filter(|_| tag.color.len() == 6).unwrap_or(self.theme.muted);
        self.plate(&tag.name, self.theme.text, hue.fade(0.3)).max_w(150.0)
    }
    pub fn plus(&self, lines: u64) -> Node<Msg> {
        text(format!("+{lines}")).font(12.0, 600).tabular().ink(self.theme.good).shrink(0.0)
    }
    pub fn minus(&self, lines: u64) -> Node<Msg> {
        text(format!("−{lines}")).font(12.0, 600).tabular().ink(self.theme.danger).shrink(0.0)
    }
    /// Ile nowości.
    pub fn badge(&self, number: usize, small: bool) -> Node<Msg> {
        let (wide, side, size, line) = if small { (18.0, 5.0, 11.0, 16.0) } else { (20.0, 6.0, 11.5, 18.0) };
        let theme = &self.theme;
        row([text(number.to_string()).font(size, 600).line(line).tabular().shrink(0.0).ink(theme.on_accent)]).pack(Pack::Center).min_w(wide).pad(Edges::sides(1.0, side)).round(10.0).fill(theme.accent)
            .tip(count(number as u64, ["nowa zmiana", "nowe zmiany", "nowych zmian"], ["new change", "new changes"]))
    }

    /// Obrazek konta, a dopóki go nie ma, pierwsza litera.
    pub fn face(&self, login: &str, avatar: &str, size: f32, round: f32) -> Node<Msg> {
        let here = (!avatar.is_empty()).then(|| album::find(&Key::Face(avatar.to_owned())).picture()).flatten();
        let inside = match here {
            Some(found) => picture(found, size, size).cover().round(round),
            None => text(login.chars().next().map(|first| first.to_uppercase().to_string()).unwrap_or_default()).font(12.0, 600).shrink(0.0),
        };
        stack([inside]).size(size, size).round(round).fill(self.theme.raised)
    }

    /// Mały przycisk w treści.
    pub fn push(&self, cx: &Cx, id: Id, words: &str, click: Msg) -> Node<Msg> {
        let fill = if cx.hovered(id) { self.theme.edge } else { self.theme.raised };
        text(words).font(12.0, 400).pad(Edges::sides(4.0, 11.0)).round(9.0).fill(fill).shrink(0.0).id(id).click(click).role(Role::Button, words)
    }

    /// Okrągły przycisk z ikoną. Ikona kurczy się pod palcem.
    pub fn round(&self, cx: &mut Cx, id: Id, name: &str, drawn: Node<Msg>, click: Msg) -> Node<Msg> {
        let (shown, down) = (lit(cx, id), cx.pressed(id));
        let small = 1.0 - 0.14 * cx.on(id.of("down"), down, over(180.0, EASE));
        stack([drawn.mat(Mat::scale(small, small))]).id(id).size(34.0, 34.0).round(17.0).ring(Ring::Off).when(shown, |node| node.fill(self.theme.raised)).click(click).tip(name).role(Role::Button, name)
    }

    /// Krycie tego, na co się czeka: tam i z powrotem.
    pub fn beat(&self, cx: &mut Cx) -> f32 {
        if cx.still {
            return 0.8;
        }
        let t = cx.round(2200.0, 33.0) * 2.0;
        0.35 + 0.45 * BOTH.at(if t < 1.0 { t } else { 2.0 - t })
    }

    /// Miejsce na wiersz, który dopiero przyjdzie.
    pub fn wait(&self, cx: &mut Cx, high: f32) -> Node<Msg> {
        let shown = self.beat(cx);
        blank().h(high).margin(Edges::sides(2.0, 0.0)).round(12.0).fill(self.theme.raised).opacity(shown).layer()
    }
}

/// Część ikony, która ucieka i wraca.
pub fn away(class: &'static str, x: f32, y: f32) -> Part {
    canvas::node::part(class).mat(Mat::shift(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_hour_in_summer_is_a_summer_one() {
        let now = time::read("2026-12-31T12:00:00Z").unwrap();
        let mut kit = Kit::new(crate::theme::now(), Local::new(now, 60), 60, true);
        assert_eq!(kit.clock("2026-07-01T10:15:00Z"), "11:15", "bez strefy liczy się dzisiejsze przesunięcie");
        kit.zone = Some(|at| if at < time::read("2026-10-25T01:00:00Z").unwrap() { 120 } else { 60 });
        assert_eq!((kit.clock("2026-07-01T10:15:00Z"), kit.clock("2026-12-01T10:15:00Z")), ("12:15".into(), "11:15".into()));
    }
}
