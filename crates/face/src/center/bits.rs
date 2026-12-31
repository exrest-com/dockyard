//! Części, z których złożony jest każdy dział Centrum: karty i wiersze z przełącznikami, tytuły, panele, kafelki, segmenty, suwaki,
//! guziki i pytanie „Na pewno?”. Każda sama reaguje na kursor i klawiaturę, a w stylu macOS wygląda jak w tamtejszych ustawieniach.
//!
//! Znaki (`sign`) to środek rysunku 20 × 20, bez `<svg>`.

use crate::{
    keys as code,
    level::{self, Hand},
    popup, theme,
};
use canvas::{
    color::{black, white, Color},
    curve::{keys, over, EASE, PLAIN, SPRING, TOUCH},
    field::{Field, Input, Style as Pen},
    geom::{rect, Edges, Mat, Rect},
    gfx::{Cmd, Shape},
    layout::measure,
    node::{blank, column, draw, icon, row, text, Drag, Id, Len, Node, Pack, Place, Ring, Role, Side},
    stage::Cx,
    text::{Align, Type},
};

/// Krzyżyk przy usuwaniu i zamykaniu.
pub const CROSS: &str = r#"<path d="m6 6 8 8M14 6l-8 8"/>"#;
/// Tyle musi minąć między pytaniem a zgodą: dwuklik to za mało, żeby zdążyć je przeczytać.
pub const READ: f64 = 700.0;

/// Okna wyglądają jak w macOS.
pub fn mac() -> bool {
    theme::look().mac_windows()
}

/// Zaokrąglenie panelu z wierszami.
fn bend() -> f32 {
    if mac() { 12.0 } else { 16.0 }
}

/// Tło, które pokazuje się pod kursorem.
pub fn warm(cx: &mut Cx, id: Id, rest: Color, hot: Color) -> Color {
    let on = cx.hovered(id);
    cx.tint(id.of("warm"), if on { hot } else { rest }, over(150.0, PLAIN))
}

/// Znak, który podskakuje i przechyla się, gdy kursor jest nad `tile`.
pub fn sign<M: 'static>(cx: &mut Cx, tile: Id, svg: &str, size: f32) -> Node<M> {
    let hot = cx.hovered(tile);
    let far = cx.on(tile.of("sign"), hot, SPRING);
    icon(svg, size).stroke(1.5).mat(Mat::scale(1.0 + 0.16 * far, 1.0 + 0.16 * far).then(&Mat::turn(-5.0 * far))).layer()
}

/* ---- tytuły i dopiski ---- */

/// Tytuł nad kartami albo panelem.
pub fn title<M>(words: &str, top: f32) -> Node<M> {
    text(words).font(12.0, 600).ink(theme::now().muted).margin(Edges::css(top, 6.0, 7.0, 6.0)).role(Role::Heading, words)
}

/// Karty albo panel pod wspólnym tytułem.
pub fn group<M>(words: &str, inside: Node<M>) -> Node<M> {
    column([title(words, 12.0), inside])
}

/// Mały szary dopisek pod kartami, `.tip` i `.terms`.
pub fn tip<M>(words: &str) -> Node<M> {
    text(words).font(11.5, 400).line(16.0).lines(0).ink(theme::now().muted).margin(Edges::css(7.0, 6.0, 0.0, 6.0))
}

/// Dopisek w panelu, pod jego wierszami (`.aside`).
pub fn aside<M>(words: &str) -> Node<M> {
    text(words).font(12.0, 400).line(16.0).lines(0).ink(theme::now().muted).margin(Edges::css(0.0, 14.0, 12.0, 14.0))
}

/* ---- siatki ---- */

/// Równe kolumny, każda szeroka co najmniej na `least`. `fit`: gdy rzeczy jest mało, zajmują całą szerokość, a inaczej zostaje pusto.
/// `tall`: w wierszu wszystkie są tak wysokie jak najwyższa.
pub fn grid<M>(room: f32, least: f32, gap: f32, fit: bool, tall: bool, all: Vec<Node<M>>) -> Node<M> {
    let most = (((room + gap) / (least.min(room) + gap)).floor() as usize).max(1);
    let count = if fit { most.min(all.len().max(1)) } else { most };
    let wide = (room - gap * (count - 1) as f32) / count as f32;
    let mut lines: Vec<Vec<Node<M>>> = Vec::new();
    for one in all {
        if lines.last().is_none_or(|line| line.len() == count) {
            lines.push(Vec::new());
        }
        lines.last_mut().expect("jest wiersz").push(one.w(wide));
    }
    column(lines.into_iter().map(|line| row(line).gap(gap).align(if tall { Side::Stretch } else { Side::Start }))).gap(gap)
}

/// Dwie szpalty, w których grupy idą po kolei, a obie są mniej więcej równe (`columns` z CSS). Gdy miejsca jest mało, jedna.
pub fn columns<M>(cx: &Cx, room: f32, least: f32, gap: f32, all: Vec<Node<M>>) -> Node<M> {
    if room < 2.0 * least + gap || all.len() < 2 {
        return column(all);
    }
    let wide = (room - gap) / 2.0;
    let highs: Vec<f32> = all.iter().map(|one| measure(one, Some(wide), cx.words()).h + one.lay.margin.down()).collect();
    let whole: f32 = highs.iter().sum();
    // Najniższa para szpalt; przy równych pierwsza jest dłuższa.
    let tall = |cut: usize| { let left: f32 = highs[..cut].iter().sum(); left.max(whole - left) };
    let cut = (1..all.len()).rev().min_by(|a, b| tall(*a).total_cmp(&tall(*b))).unwrap_or(1);
    let mut first = all;
    let second = first.split_off(cut);
    row([column(first).w(wide), column(second).w(wide)]).gap(gap).align(Side::Start)
}

/* ---- wiersze i karty ---- */

/// Wiersz ustawień: znak, nazwa, opis i to, czym się go ustawia. Sam stoi jako karta, a w panelu jako jeden z wierszy.
pub struct Line<M> {
    id: Id,
    sign: Option<Node<M>>,
    svg: &'static str,
    name: String,
    about: String,
    hot: bool,
    off: bool,
    sure: bool,
    dead: bool,
    click: Option<M>,
    presses: bool,
    /// Jaśnieje pod kursorem, choć kliknięcie nic nie robi.
    warm: bool,
    controls: Vec<Node<M>>,
    feet: Vec<Node<M>>,
    part: Option<f32>,
    /// Jego klawiatura obwodzi cały wiersz.
    ringer: Option<Id>,
    watch: Option<(M, M)>,
    called: bool,
    /// Jak przełącznik nazywa czytnik ekranu, gdy sama nazwa wiersza nie wystarcza.
    aloud: Option<String>,
    stuck: bool,
    fault: bool,
    /// Nie jaśnieje pod kursorem.
    still: bool,
    /// Jedna z kilku możliwości: czy obowiązuje i czy zatrzymuje się na niej Tab.
    picked: Option<(bool, bool)>,
}

/// Wiersz bez kontrolki. `svg` to środek rysunku.
pub fn line<M: Clone + 'static>(id: impl Into<Id>, svg: &'static str, name: impl Into<String>, about: impl Into<String>) -> Line<M> {
    Line {
        id: id.into(), sign: None, svg, name: name.into(), about: about.into(), hot: false, off: false, sure: false, dead: false, click: None, presses: false, warm: false, controls: Vec::new(), feet: Vec::new(), part: None, ringer: None, watch: None,
        called: false, aloud: None, stuck: false, fault: false, still: false, picked: None,
    }
}

impl<M: Clone + 'static> Line<M> {
    /// Przełącznik na końcu; przestawia go też kliknięcie w dowolne miejsce wiersza. `None`: prawdziwy stan jeszcze nie przyszedł.
    pub fn switch(mut self, cx: &mut Cx, on: Option<bool>, flip: M) -> Self {
        let id = self.id.of("switch");
        let node = popup::switch(cx, id, self.aloud.as_deref().unwrap_or(&self.name), on == Some(true), flip.clone()).ring(Ring::Off);
        let works = on.is_some() && !self.stuck;
        self.controls.push(if works { node } else { node.off().opacity(0.5) });
        self.click = works.then_some(flip);
        self.ringer = Some(id);
        self
    }
    /// Nazwa przełącznika dla czytnika ekranu. Przed `switch`.
    pub fn aloud(mut self, name: impl Into<String>) -> Self {
        self.aloud = Some(name.into());
        self
    }
    /// Przełącznik pokazuje stan, ale teraz nie działa. Przed `switch`.
    pub fn stuck(mut self, yes: bool) -> Self {
        self.stuck = yes;
        self
    }
    /// Opis mówi o kłopocie.
    pub fn fault(mut self, yes: bool) -> Self {
        self.fault = yes;
        self
    }
    /// Tło zostaje takie samo pod kursorem.
    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }
    /// Cały wiersz jest przyciskiem.
    pub fn press(mut self, click: M) -> Self {
        (self.click, self.presses, self.ringer) = (Some(click), true, Some(self.id));
        self
    }
    /// Jedna z kilku możliwości: kółko zamiast znaku, a wybiera kliknięcie w cały wiersz. Tab ma stawać na jednej z nich (`stop`), a po
    /// pozostałych chodzi się strzałkami. Bez `pick` teraz nie da się jej wybrać.
    pub fn choose(mut self, cx: &mut Cx, on: bool, stop: bool, pick: Option<M>) -> Self {
        let theme = theme::now();
        let thick = cx.ease(self.id.of("kółko"), if on { 5.5 } else { 1.5 }, over(150.0, PLAIN));
        let ring = blank().size(18.0, 18.0).round(9.0).edge(thick, if on { theme.accent } else { theme.muted }).opacity(if pick.is_some() { 1.0 } else { 0.4 });
        (self.sign, self.ringer, self.picked) = (Some(row([ring]).margin(Edges::css(0.0, 1.0, 0.0, 1.0))), Some(self.id), Some((on, stop)));
        self.click = pick;
        self
    }
    /// Lista, guzik albo coś innego na końcu wiersza.
    pub fn control(mut self, node: Node<M>) -> Self {
        self.controls.push(node);
        self
    }
    /// To samo, ale przed ostatnią kontrolką, na przykład guzik przed przełącznikiem.
    pub fn before(mut self, node: Node<M>) -> Self {
        self.controls.insert(self.controls.len().saturating_sub(1), node);
        self
    }
    /// To, co stoi pod wierszem, na przykład kłopot albo postęp.
    pub fn foot(mut self, node: Node<M>) -> Self {
        self.feet.push(node);
        self
    }
    /// Zamiast rysunku kreskowego.
    pub fn picture(mut self, node: Node<M>) -> Self {
        self.sign = Some(node);
        self
    }
    /// Wskazany na podglądzie pulpitu.
    pub fn hot(mut self, yes: bool) -> Self {
        self.hot = yes;
        self
    }
    /// Przygaszony: wyłączony albo na razie nic nie zmienia.
    pub fn off(mut self, yes: bool) -> Self {
        self.off = yes;
        self
    }
    /// Pyta, czy na pewno.
    pub fn sure(mut self, yes: bool) -> Self {
        self.sure = yes;
        self
    }
    pub fn dead(mut self, yes: bool) -> Self {
        self.dead = yes;
        self
    }
    /// Postęp na dolnej krawędzi, od zera do jednego.
    pub fn part(mut self, part: Option<f32>) -> Self {
        self.part = part;
        self
    }
    /// Kursor wszedł i wyszedł.
    pub fn watch(mut self, enter: M, leave: M) -> Self {
        self.watch = Some((enter, leave));
        self
    }
    /// Tu przyprowadziła zębatka z okienka, więc wiersz na chwilę się podświetla.
    pub fn called(mut self, yes: bool) -> Self {
        self.called = yes;
        self
    }

    /// Osobna karta.
    pub fn card(self, cx: &mut Cx) -> Node<M> {
        if mac() { panel(cx, vec![Line { warm: true, ..self }]) } else { self.node(cx, [14.0; 4], false, 62.0, Edges::css(8.0, 12.0, 8.0, 12.0)) }
    }

    /// Karta na samej górze strony kafelka: wszędzie taka sama, także w stylu macOS.
    pub fn tile(self, cx: &mut Cx) -> Node<M> {
        self.node(cx, [14.0; 4], false, 58.0, Edges::css(8.0, 12.0, 8.0, 12.0))
    }

    /// Wiersz we własnym układzie, bez tła i obwódki. `tall` to najmniejsza wysokość.
    pub fn loose(self, cx: &mut Cx, corners: [f32; 4], tall: f32, pad: Edges) -> Node<M> {
        self.node(cx, corners, true, tall, pad)
    }

    fn node(self, cx: &mut Cx, corners: [f32; 4], listed: bool, tall: f32, pad: Edges) -> Node<M> {
        let (id, theme, works) = (self.id, theme::now(), self.click.is_some());
        let near = self.hot || cx.hovered(id) && !self.dead && !self.still && (!listed || self.click.is_some() || self.warm);
        let rest = if self.sure { theme.danger_soft } else if listed { theme.shade.alpha(0.0) } else { theme.shade };
        let fill = cx.tint(id.of("fill"), if near && !self.sure { theme.raised } else { rest }, over(150.0, PLAIN));
        let faint = if self.off { 0.62 } else { 1.0 };
        let ink = if self.sure { theme.danger } else { theme.text };
        let picture = self.sign.unwrap_or_else(|| sign(cx, id, self.svg, 20.0)).opacity(faint);
        let words = column([text(self.name.clone()).font(13.0, 600).line(18.0).when(self.picked.is_some(), |node| node.lines(0))])
            .when(!self.about.is_empty(), |node| node.kid(text(self.about.clone()).font(11.5, 400).line(15.0).lines(0).ink(if self.sure { ink } else if self.fault { theme.danger } else { theme.muted })))
            .flex().opacity(faint);
        let main = row([picture, words]).kids(self.controls).gap(11.0).ink(ink);
        let main = if self.feet.is_empty() { main.min_h(tall - pad.down()) } else { main };
        let ringed = self.ringer.is_some_and(|ringer| cx.ringed(ringer));
        let edge = if ringed || self.hot && !listed { Some((1.5, theme.accent)) } else if listed { None } else { Some((1.0, theme.line)) };
        let mut node = column([main]).kids(self.feet.into_iter().map(|foot| foot.margin(Edges::css(11.0, 0.0, 5.0, 31.0)))).min_h(tall).pad(pad).corners(corners).fill(fill).id(id).ring(Ring::Off).with(edge, |node, (width, color)| node.edge(width, color));
        let busy = cx.on(id.of("busy"), self.part.is_some(), over(300.0, PLAIN));
        if busy > 0.0 {
            let part = cx.ease(id.of("part"), self.part.unwrap_or(1.0), over(300.0, PLAIN));
            node = node.clip().kid(blank().fill(theme.accent.fade(busy)).h(3.0).w(Len::Part(part)).place(Place { l: Some(0.0), b: Some(0.0), ..Place::default() }));
        }
        node = node.kids(calling(cx, id, self.called));
        if let Some(click) = self.click.filter(|_| !self.dead) {
            node = node.click(click);
        }
        if self.presses {
            let said = if self.about.is_empty() { self.name.clone() } else { format!("{}, {}", self.name, self.about) };
            node = node.role(Role::Button, said);
        }
        if let Some((on, stop)) = self.picked.filter(|_| works) {
            node = node.role(Role::Item(on), self.name).when(!stop, Node::skip);
        }
        if let Some((enter, leave)) = self.watch {
            node = node.enter(enter).leave(leave);
        }
        if self.dead { node.opacity(0.5).off() } else { node }
    }
}

/// Obrys, który pojawia się i gaśnie na miejscu, do którego kogoś przyprowadzono. Trwa 1,8 s od chwili, w której `yes` stało się prawdą.
pub fn calling<M: 'static>(cx: &mut Cx, id: Id, yes: bool) -> Option<Node<M>> {
    let t = cx.age(yes.then(|| id.of("called"))?) as f32 / CALLED;
    if t >= 1.0 {
        return None;
    }
    cx.soon();
    let shown = keys(t, &[(0.0, 0.0), (0.15, 1.0), (0.65, 1.0), (1.0, 0.0)], PLAIN, 0.0);
    Some(blank().edge(2.0, theme::now().accent.fade(shown)).round(bend()).over())
}
pub const CALLED: f32 = 1800.0;

/// Wiersze pod sobą na jednym tle, rozdzielone cienką kreską.
pub fn panel<M: Clone + 'static>(cx: &mut Cx, lines: Vec<Line<M>>) -> Node<M> {
    mixed(cx, None, lines, None)
}

/// To samo, ale na początku albo na końcu stoi coś, co nie jest wierszem ustawień.
pub fn mixed<M: Clone + 'static>(cx: &mut Cx, first: Option<Node<M>>, lines: Vec<Line<M>>, end: Option<Node<M>>) -> Node<M> {
    let (above, below, last) = (first.is_some(), end.is_some(), lines.len().saturating_sub(1));
    let (round, (tall, pad)) = (bend(), if mac() { (52.0, Edges::css(7.0, 14.0, 7.0, 14.0)) } else { (64.0, Edges::css(9.0, 14.0, 9.0, 14.0)) });
    let rows: Vec<_> = lines.into_iter().enumerate().map(|(at, line)| {
        let (highest, lowest) = (at == 0 && !above, at == last && !below);
        let (top, low) = (if highest { round } else { 0.0 }, if lowest { round } else { 0.0 });
        // Kreska nad wierszem liczy się do jego wysokości.
        line.node(cx, [top, top, low, low], true, if highest { tall } else { tall - 1.0 }, pad)
    }).collect();
    sheet(first.into_iter().chain(rows).chain(end).collect())
}

/// To samo z dowolnych wierszy, na przykład z `knob`.
pub fn sheet<M>(rows: Vec<Node<M>>) -> Node<M> {
    let theme = theme::now();
    let mut all = Vec::with_capacity(rows.len() * 2);
    for (at, one) in rows.into_iter().enumerate() {
        if at > 0 {
            all.push(blank().h(1.0).fill(theme.line).margin(Edges::css(0.0, 1.0, 0.0, 1.0)));
        }
        all.push(one);
    }
    column(all).round(bend()).fill(theme.shade).edge(1.0, theme.line)
}

/// Karty obok siebie, a w stylu macOS jedna lista.
pub fn cards<M: Clone + 'static>(cx: &mut Cx, room: f32, least: f32, lines: Vec<Line<M>>) -> Node<M> {
    if mac() {
        return panel(cx, lines.into_iter().map(|line| Line { warm: true, ..line }).collect());
    }
    let all = lines.into_iter().map(|line| line.card(cx)).collect();
    grid(room, least, 8.0, false, false, all)
}

/// Niski wiersz z samą nazwą i kontrolkami, jak w dziale Wygląd.
pub fn knob<M>(name: &str, controls: Vec<Node<M>>) -> Node<M> {
    row([text(name).font(13.0, 600).flex()]).kids(controls).gap(12.0).h(41.0).pad(Edges::css(0.0, 14.0, 0.0, 14.0))
}

/* ---- guziki ---- */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Quiet,
    /// Najważniejszy na karcie.
    Main,
    /// Wybrany z kilku.
    Picked,
}

/// Guzik z napisem. Wyłączony (`None`) jest przygaszony i nie działa.
pub fn button<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, words: &str, tone: Tone, click: Option<M>) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let near = cx.hovered(id) && click.is_some();
    let (fill, ink) = match tone {
        Tone::Quiet => (if near { theme.edge } else { theme.raised }, theme.text),
        Tone::Main => (if near { theme.primary.fade(0.88) } else { theme.primary }, theme.on_primary),
        Tone::Picked => (theme.accent, theme.on_accent),
    };
    let fill = cx.tint(id.of("fill"), fill, over(150.0, PLAIN));
    let node = row([text(words).font(12.5, 400)]).id(id).pack(Pack::Center).h(30.0).pad(Edges::css(0.0, 13.0, 0.0, 13.0)).round(15.0).fill(fill).ink(ink).role(Role::Button, words);
    match click {
        Some(click) => node.click(click),
        None => node.opacity(0.5).off(),
    }
}

/// Okrągły przycisk z samym znakiem, `tip` jest też jego nazwą.
pub fn extra<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, svg: &str, tip: &str, size: f32, click: M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let hot = cx.hovered(id) || cx.ringed(id);
    let near = cx.on(id.of("near"), hot, over(150.0, PLAIN));
    let side = (size * 0.56).round();
    row([sign(cx, id, svg, side)]).pack(Pack::Center).size(size, size).id(id).round(size / 2.0).fill(theme.edge.fade(near)).ink(theme.muted.mix(theme.text, near)).click(click).tip(tip).role(Role::Button, tip)
}

/// Kilka możliwości obok siebie jako osobne guziki, a w stylu macOS w jednej kapsule. `picked` to wybrana, o ile któraś jest.
pub fn chips<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, name: &str, words: &[&str], picked: Option<usize>, pick: impl Fn(usize) -> M) -> Node<M> {
    let on: Vec<bool> = (0..words.len()).map(|at| picked == Some(at)).collect();
    many(cx, id, name, words, &on, pick)
}

/// To samo, ale może obowiązywać kilka naraz. Gdy się nie mieszczą, przechodzą do następnego wiersza.
pub fn many<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, name: &str, words: &[&str], on: &[bool], pick: impl Fn(usize) -> M) -> Node<M> {
    let (id, theme, mac) = (id.into(), theme::now(), mac());
    let all = words.iter().zip(on).enumerate().map(|(at, (words, on))| {
        let (one, on) = (id.of(at), *on);
        let near = cx.hovered(one);
        let rest = if mac { theme.raised.alpha(0.0) } else { theme.raised };
        let fill = cx.tint(one.of("fill"), if on { theme.accent } else if near && !mac { theme.edge } else { rest }, over(150.0, PLAIN));
        let high = if mac { 24.0 } else { 28.0 };
        row([text(*words).font(12.5, 400)]).id(one).pack(Pack::Center).h(high).pad(Edges::css(0.0, 13.0, 0.0, 13.0)).round(high / 2.0).fill(fill).ink(if on { theme.on_accent } else { theme.text })
            .when(on && mac, |node| node.shadow(0.0, 1.0, 3.0, black(0.25))).click(pick(at)).role(Role::Item(on), *words)
    }).collect::<Vec<_>>();
    let node = row(all).wrap().role(Role::None, name);
    if mac { node.gap(2.0).pad(Edges::all(2.0)).round(14.0).fill(theme.raised) } else { node.gap(5.0) }
}

/// Kilka możliwości w jednym wgłębieniu, z których zawsze obowiązuje jedna. `None` w `picked`: jeszcze nie wiadomo, więc nie działa.
pub fn segment<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, words: &[&str], picked: Option<usize>, pick: impl Fn(usize) -> M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    row(words.iter().enumerate().map(|(at, words)| {
        let (one, on) = (id.of(at), picked == Some(at));
        let fill = cx.tint(one.of("fill"), if on { theme.edge } else { theme.edge.alpha(0.0) }, over(150.0, PLAIN));
        let lit = on || cx.hovered(one);
        let ink = cx.tint(one.of("ink"), if lit { theme.text } else { theme.muted }, over(150.0, PLAIN));
        let node = row([text(*words).font(12.5, if on { 600 } else { 400 })]).id(one).pack(Pack::Center).h(26.0).pad(Edges::css(0.0, 11.0, 0.0, 11.0)).round(10.0).fill(fill).ink(ink).role(Role::Item(on), *words);
        if picked.is_some() { node.click(pick(at)) } else { node.off() }
    })).gap(2.0).pad(Edges::all(3.0)).round(13.0).fill(theme.shade).edge(1.0, theme.line)
}

/* ---- kafelki ---- */

/// Kafelek nad stroną widgetu albo nakładki. `on` pokazuje kropką, czy ta część jest włączona.
pub struct Tab<'a> {
    pub name: &'a str,
    pub svg: &'a str,
    pub on: bool,
}

/// Rząd kafelków. `hover(Some)` mówi, na który wskazuje kursor. Z klawiatury chodzi po nich `tab_step`.
pub fn tabs<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, room: f32, all: &[Tab], chosen: usize, pick: impl Fn(usize) -> M, hover: impl Fn(Option<usize>) -> M) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let wide = ((room - 8.0 - 4.0 * all.len().saturating_sub(1) as f32) / all.len().max(1) as f32).max(60.0);
    let tiles = all.iter().enumerate().map(|(at, tab)| {
        let (one, on) = (id.of(at), at == chosen);
        let lit = on || cx.hovered(one) || cx.ringed(one);
        let near = cx.on(one.of("lit"), lit, over(150.0, PLAIN));
        let dot = cx.on(one.of("dot"), tab.on, over(200.0, EASE));
        let mark = blank().size(5.0, 5.0).round(2.5).fill(theme.accent).at(wide / 2.0 + 14.0, 9.0).mat(Mat::scale(dot, dot));
        column([sign(cx, one, tab.svg, 20.0), text(tab.name).font(12.0, if on { 600 } else { 400 }).line(15.0).max_w(wide - 4.0)]).align(Side::Center).gap(4.0).w(wide).pad(Edges::css(9.0, 2.0, 7.0, 2.0)).round(14.0)
            .fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).id(one).when(dot > 0.0, |node| node.kid(mark))
            .click(pick(at)).enter(hover(Some(at))).leave(hover(None)).ring(Ring::Inside(theme.focus)).when(!on, Node::skip).role(Role::Tab(on), tab.name)
    }).collect::<Vec<_>>();
    // Węższe okno przewija rząd tak, żeby wybrany był widoczny.
    let whole = wide * all.len() as f32 + 4.0 * all.len().saturating_sub(1) as f32;
    let far = (whole + 8.0 - room).max(0.0);
    let to = ((wide + 4.0) * chosen as f32 + wide / 2.0 - room / 2.0).clamp(0.0, far);
    let at = cx.ease(id.of("roll"), to, over(220.0, EASE));
    row([row(tiles).gap(4.0).scroll(at, 0.0).w(room - 8.0)]).pad(Edges::all(4.0)).margin(Edges::css(10.0, 0.0, 8.0, 0.0)).round(18.0).fill(theme.solid).edge(1.0, theme.line)
}

/// Dokąd na kafelkach prowadzi klawisz; za ostatnim jest pierwszy.
pub fn tab_step(code: u16, now: usize, count: usize) -> Option<usize> {
    Some(match code {
        code::RIGHT => (now + 1) % count,
        code::LEFT => (now + count - 1) % count,
        code::HOME => 0,
        code::END => count - 1,
        _ => return None,
    })
}

/* ---- suwak ---- */

/// Granice suwaka i krok.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// Od, do i co ile.
pub const fn span(min: f64, max: f64, step: f64) -> Span {
    Span { min, max, step }
}

impl Span {
    /// Najbliższa wartość, jaką suwak może mieć.
    pub fn near(self, value: f64) -> f64 {
        let steps = ((value - self.min) / self.step).round();
        // Bez zaokrąglenia 1,15 robi się z 0,05 jako 1,1500000000000001.
        (((self.min + steps * self.step) * 1e6).round() / 1e6).clamp(self.min, self.max)
    }
    pub fn part(self, value: f64) -> f32 {
        ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32
    }
    /// Wartość po klawiszu; `None`, gdy to nie klawisz suwaka.
    pub fn key(self, code: u16, now: f64) -> Option<f64> {
        let by = level::step(code)?;
        let by = if by.abs() == 10 { (0.1 * (self.max - self.min) / self.step).round().max(1.0) * by.signum() as f64 } else { by as f64 };
        Some(self.near(now + by * self.step))
    }
}

/// Suwak z gałką. `to` dostaje nową wartość, a `None`, gdy ręka tylko chwyciła gałkę albo ją puściła. `now` poza granicami staje na końcu.
pub fn slider<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, name: &str, wide: f32, span: Span, now: f64, said: &str, to: impl Fn(Option<f64>) -> M + Clone + 'static) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let thumb = if mac() { 24.0 } else { 16.0 };
    let part = span.part(now);
    let grow = if cx.held(id) { 1.22 } else if cx.hovered(id) { 1.12 } else { 1.0 };
    let grow = cx.ease(id.of("grow"), grow, over(220.0, EASE));
    let ringed = cx.ringed(id);
    let ring = cx.on(id.of("ring"), ringed, over(160.0, PLAIN));
    let (accent, track, focus) = (theme.accent, theme.edge, theme.focus);
    let body = draw(wide, 22.0, move |r: Rect, _| {
        let line = rect(r.x, r.y + 8.0, r.w, 6.0);
        let far = thumb / 2.0 + (r.w - thumb) * part;
        let (w, h) = (thumb * grow, 16.0 * grow);
        let ball = rect(r.x + far - w / 2.0, r.y + 11.0 - h / 2.0, w, h);
        let mut all = vec![
            Cmd::Push { mat: Mat::ID, clip: Some((line, 3.0)), opacity: 1.0, mask: None },
            Cmd::Fill(Shape::Box(line, [0.0; 4]), track.into()),
            Cmd::Fill(Shape::Box(rect(r.x, line.y, far, 6.0), [0.0; 4]), accent.into()),
            Cmd::Pop,
        ];
        if ring > 0.0 {
            all.push(Cmd::Fill(Shape::Box(ball.grow(3.0 * ring), [h / 2.0 + 3.0; 4]), focus.into()));
        } else {
            all.push(Cmd::Shadow { rect: ball.shift(0.0, 1.0), round: h / 2.0, blur: 3.0, color: black(0.45) });
        }
        all.push(Cmd::Fill(Shape::Box(ball, [h / 2.0; 4]), white(1.0).into()));
        all
    });
    let (put, slide) = (to.clone(), to);
    let value = move |part: f32| span.near(span.min + part as f64 * (span.max - span.min));
    let pull = move |drag: Drag| match level::pull(drag, thumb, part) {
        Hand::Grip(Some(part)) | Hand::Move(part) => put(Some(value(part)).filter(|value| *value != now)),
        _ => put(None),
    };
    blank().id(id).size(wide, 22.0).kid(body).ring(Ring::Off).drag(pull).role(Role::Slider, name).value(said).range(now as f32, span.min as f32, span.max as f32).slide(move |to| slide(Some(span.near(to as f64)))).layer()
}

/// Wartość obok suwaka.
pub fn output<M>(words: impl Into<String>, wide: f32) -> Node<M> {
    text(words).font(12.0, 400).tabular().ink(theme::now().muted).w(wide).text_align(Align::End)
}

/* ---- pole ---- */

/// Pole z podpowiedzią w pigułce.
pub fn field<M: Clone + 'static>(cx: &mut Cx, field: &mut Field, wide: f32, hint: &str, say: impl Fn(Input) -> M + 'static) -> Node<M> {
    let (near, theme) = (cx.focused(field.id()), theme::now());
    let pen = Pen { look: Type { size: 12.5, ..Type::default() }, hint: hint.into(), faint: theme.muted, ..Pen::default() };
    row([field.node(cx, &pen, say).flex().ring(Ring::Off).role(Role::Input, hint)]).size(wide, 30.0).pad(Edges::css(0.0, 13.0, 0.0, 13.0)).round(15.0).fill(theme.raised).when(near, |node| node.kid(blank().round(16.5).edge(1.5, theme.accent).place(Place { l: Some(-1.5), t: Some(-1.5), r: Some(-1.5), b: Some(-1.5) })))
}

/* ---- pytanie ---- */

/// Drugie kliknięcie to zgoda, ale dopiero gdy był czas przeczytać pytanie. Znika, gdy kursor albo klawiatura pójdą gdzie indziej.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sure(Option<f64>);

impl Sure {
    pub fn asks(self) -> bool {
        self.0.is_some()
    }
    /// Kliknięto: `true`, gdy to już zgoda.
    pub fn press(&mut self, now: f64) -> bool {
        match self.0 {
            Some(asked) => now - asked > READ,
            None => {
                self.0 = Some(now);
                false
            }
        }
    }
    pub fn away(&mut self) {
        self.0 = None;
    }
}

/// Pilnuje, żeby odpowiedź na pytanie sprzed zdarzenia albo sprzed wyboru człowieka już niczego nie cofnęła. Odpowiedzi przychodzą w
/// kolejności pytań.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Turns {
    asked: u32,
    late: u32,
}

impl Turns {
    /// Poszło pytanie.
    pub fn ask(&mut self) {
        self.asked += 1;
    }
    /// Przyszło zdarzenie albo ktoś właśnie coś wybrał.
    pub fn event(&mut self) {
        self.late = self.asked;
    }
    /// Przyszła odpowiedź: czy jest jeszcze coś warta.
    pub fn answer(&mut self) -> bool {
        let good = self.late == 0;
        (self.asked, self.late) = (self.asked.saturating_sub(1), self.late.saturating_sub(1));
        good
    }
}

/// Treść strony wchodzi z dołu przy każdej zmianie `shown`.
pub fn come<M: 'static>(cx: &mut Cx, id: impl Into<Id>, shown: usize, ms: f32, inside: Node<M>) -> Node<M> {
    let id = id.into();
    let far = cx.play(id.of("come"), shown, ms).filter(|_| !cx.still).map_or(1.0, |t| EASE.at(t));
    if far >= 1.0 { inside } else { inside.opacity(far).mat(Mat::shift(0.0, 6.0 * (1.0 - far))) }
}

/// Szybka zmiana pod kursorem, wspólna dla rzeczy, które nie są stąd.
pub fn near(cx: &mut Cx, id: impl Into<Id>) -> f32 {
    let id = id.into();
    let on = cx.hovered(id) || cx.ringed(id);
    cx.on(id.of("near"), on, TOUCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{
        geom::{pt, Size},
        gfx::Gfx,
        stage::{Button, Pointer, Stage, View},
    };
    use std::rc::Rc;

    /// Widok z jednej części; zapamiętuje wszystko, co powiedziała.
    struct Case<F>(F, Vec<i32>);
    impl<F: FnMut(&mut Cx) -> Node<i32> + 'static> View for Case<F> {
        type Msg = i32;
        fn view(&mut self, cx: &mut Cx) -> Node<i32> {
            (self.0)(cx)
        }
        fn update(&mut self, message: i32, _: &mut Cx) {
            self.1.push(message);
        }
    }
    fn stage<F: FnMut(&mut Cx) -> Node<i32> + 'static>(view: F) -> Stage<Case<F>> {
        let mut stage = Stage::new(Case(view, Vec::new()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 600.0, h: 400.0 }, 1.0));
        stage.focus(true, 0.0);
        stage.frame(0.0);
        stage
    }
    fn click<F: FnMut(&mut Cx) -> Node<i32> + 'static>(stage: &mut Stage<Case<F>>, x: f32, y: f32, now: f64) {
        stage.pointer(Pointer::Move(pt(x, y)), now);
        stage.pointer(Pointer::Down(Button::Left, pt(x, y)), now);
        stage.pointer(Pointer::Up(Button::Left, pt(x, y)), now + 10.0);
        stage.frame(now + 10.0);
    }
    fn block(high: f32) -> Node<i32> {
        blank().h(high)
    }

    #[test]
    fn a_click_anywhere_in_a_row_moves_its_switch_once() {
        let mut stage = stage(|cx| column([line("muzyka", CROSS, "Muzyka", "Co gra").switch(cx, Some(true), 7).card(cx), line("nieznany", CROSS, "Jeszcze nie wiadomo", "").switch(cx, None, 8).card(cx)]).w(400.0));
        let row = stage.cx.place("muzyka").unwrap();
        click(&mut stage, row.x + 60.0, row.center().y, 100.0);
        let switch = stage.cx.place(Id::from("muzyka").of("switch")).unwrap().center();
        click(&mut stage, switch.x, switch.y, 1000.0);
        assert_eq!(stage.view.1, [7, 7]);
        let other = stage.cx.place("nieznany").unwrap().center();
        click(&mut stage, other.x, other.y, 2000.0);
        assert_eq!(stage.view.1, [7, 7]);
    }

    #[test]
    fn one_of_several_is_chosen_by_its_whole_row_and_tab_stops_once() {
        let mut stage = stage(|cx| {
            let lines = [("pierwszy", true, Some(1)), ("drugi", false, Some(2)), ("trzeci", false, None)].map(|(id, on, pick)| line(id, "", id, "opis").choose(cx, on, on, pick));
            column([panel(cx, lines.into()), button(cx, "dalej", "Dalej", Tone::Quiet, Some(9))]).w(400.0)
        });
        for (id, now) in [("drugi", 100.0), ("trzeci", 1000.0)] {
            let row = stage.cx.place(id).unwrap();
            click(&mut stage, row.right() - 30.0, row.center().y, now);
        }
        assert_eq!(stage.view.1, [2]);
        stage.cx.focus("pierwszy");
        stage.key(canvas::stage::Key::Down(code::TAB, Default::default()), 2000.0);
        assert!(stage.cx.focused("dalej"));
    }

    #[test]
    fn a_switched_off_button_says_nothing() {
        let mut stage = stage(|cx| row([button(cx, "tak", "Tak", Tone::Main, Some(1)), button(cx, "nie", "Nie", Tone::Quiet, None)]));
        assert!(stage.press("tak", 10.0) && !stage.press("nie", 20.0));
        assert_eq!(stage.view.1, [1]);
    }

    #[test]
    fn a_question_needs_time_to_read_and_goes_away() {
        let mut sure = Sure::default();
        assert!(!sure.press(0.0) && sure.asks() && !sure.press(READ - 1.0) && sure.press(READ + 1.0));
        sure.away();
        assert!(!sure.asks() && !sure.press(READ + 2.0));
    }

    #[test]
    fn an_answer_from_before_an_event_is_worth_nothing() {
        let mut turns = Turns::default();
        turns.ask();
        assert!(turns.answer());
        turns.ask();
        turns.ask();
        turns.event();
        turns.ask();
        assert_eq!([turns.answer(), turns.answer(), turns.answer()], [false, false, true]);
    }

    #[test]
    fn a_slider_stops_on_its_steps() {
        let zoom = span(1.0, 2.0, 0.05);
        assert_eq!((zoom.near(1.1499), zoom.near(9.0), zoom.near(-1.0), zoom.part(1.5)), (1.15, 2.0, 1.0, 0.5));
        assert_eq!((zoom.key(code::RIGHT, 1.1), zoom.key(code::LEFT, 1.0), zoom.key(code::END, 1.1), zoom.key(code::TAB, 1.1)), (Some(1.15), Some(1.0), Some(2.0), None));
        // Skok to jedna dziesiąta całości.
        assert_eq!(span(0.0, 100.0, 1.0).key(code::PAGE_UP, 20.0), Some(30.0));
    }

    #[test]
    fn a_slider_follows_the_hand_and_says_each_value_once() {
        let mut stage = stage(|cx| row([slider(cx, "szkło", "Szkło", 216.0, span(0.0, 100.0, 1.0), 50.0, "50%", |value| value.map_or(-1, |value| value as i32))]));
        let place = stage.cx.place("szkło").unwrap();
        let y = place.center().y;
        stage.pointer(Pointer::Move(pt(place.center().x, y)), 10.0);
        stage.pointer(Pointer::Down(Button::Left, pt(place.center().x, y)), 20.0);
        for x in [158.0, 5000.0, -50.0] {
            stage.pointer(Pointer::Move(pt(place.x + x, y)), 30.0);
        }
        let said: Vec<_> = stage.view.1.iter().copied().filter(|one| *one >= 0).collect();
        assert_eq!(said, [75, 100, 0]);
    }

    #[test]
    fn tiles_go_round_and_a_grid_fills_its_width() {
        assert_eq!([code::RIGHT, code::LEFT, code::HOME, code::END, code::TAB].map(|key| tab_step(key, 2, 3)), [Some(0), Some(1), Some(0), Some(2), None]);
        let stage = stage(|_| column([
            grid(600.0, 180.0, 6.0, true, false, vec![block(10.0).id("pierwszy"), block(10.0)]),
            grid(600.0, 180.0, 6.0, false, false, vec![block(10.0).id("wąski"), block(10.0)]),
        ]));
        assert_eq!((stage.cx.place("pierwszy").unwrap().w, stage.cx.place("wąski").unwrap().w), (297.0, 196.0));
    }

    #[test]
    fn two_columns_are_even_and_keep_the_order() {
        for (room, second) in [(600.0, 304.0), (500.0, 0.0)] {
            let stage = stage(move |cx| {
                let all = vec![block(100.0).id("a"), block(40.0).id("b"), block(60.0).id("c"), block(50.0).id("d")];
                columns(cx, room, 290.0, 8.0, all)
            });
            assert_eq!(stage.cx.place("c").unwrap().x, second);
            assert_eq!(stage.cx.place("b").unwrap().x, 0.0);
        }
    }

    #[test]
    fn a_called_row_lights_up_and_then_rests() {
        let mut stage = stage(|cx| line("muzyka", CROSS, "Muzyka", "").called(true).press(1).card(cx));
        stage.frame(300.0);
        assert!(stage.due().is_some());
        stage.frame(CALLED as f64 + 50.0);
        stage.frame(CALLED as f64 + 100.0);
        assert_eq!(stage.due(), None);
    }

    #[test]
    fn the_only_open_tile_stops_tab_and_a_segment_without_a_state_does_nothing() {
        let names = ["Pogoda", "Muzyka", "Limity"];
        let mut stage = stage(move |cx| {
            let all = names.map(|name| Tab { name, svg: CROSS, on: true });
            column([tabs(cx, "kafelki", 500.0, &all, 1, |at| at as i32, |_| -1), segment(cx, "część", &["Raz", "Dwa"], None, |at| 10 + at as i32), segment(cx, "inna", &["Raz", "Dwa"], Some(0), |at| 20 + at as i32)])
        });
        stage.key(canvas::stage::Key::Down(code::TAB, Default::default()), 10.0);
        assert!(stage.cx.focused(Id::from("kafelki").of(1)));
        assert!(!stage.press(Id::from("część").of(1), 20.0) && stage.press(Id::from("inna").of(1), 30.0) && stage.press(Id::from("kafelki").of(2), 40.0));
        assert_eq!(stage.view.1, [21, 2]);
    }
}
