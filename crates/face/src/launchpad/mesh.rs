//! Kontrolki siatki i jej zapis.

use super::grid::{Grid, Shape, COLS, ICON, ROWS};
use crate::{find::keys, theme};
use canvas::{
    color::{black, white},
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat},
    node::{blank, column, row, stack, text, Drag, Id, Node, Pack, Role, Side},
    stage::Cx,
};
use words::{pick, say};

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Suwak pod palcem.
    Pull(Drag),
    /// Suwak z czytnika ekranu.
    To(f32),
    Cols(Option<u8>),
    Rows(Option<u8>),
    Reset,
}

/// Najczęściej co tyle zapis w trakcie przesuwania suwaka.
const REST: f64 = 220.0;

#[derive(Default)]
pub struct Mesh {
    pub grid: Grid,
    /// Stoi w zwykłym oknie, więc bierze jego kolory, a nie te na ciemnej tapecie.
    pub plain: bool,
    /// To, co ma zapisane program.
    kept: Grid,
    // W drodze jest najwyżej jedno polecenie, a kolejne ruchy czekają. Liczy się ostatni z nich.
    wanted: Option<Grid>,
    busy: bool,
    timer: Option<f64>,
    /// Odpowiedź sprzed ostatniej zmiany już jej nie cofnie.
    turns: u32,
    asked: u32,
}

fn thumb() -> f32 {
    if theme::look().mac_windows() { 24.0 } else { 16.0 }
}

/// Wielkość z położenia na suwaku o tej szerokości.
fn size_at(x: f32, w: f32) -> u16 {
    let t = ((x - thumb() / 2.0) / (w - thumb()).max(1.0)).clamp(0.0, 1.0);
    ICON.0 + 2 * (t * (ICON.1 - ICON.0) as f32 / 2.0).round() as u16
}

const RANGE: &str = "wielkość ikon";
const RESET: &str = "siatka od nowa";
fn option(rows: bool, count: Option<u8>) -> Id {
    (("siatka", rows as usize), count.map_or(0, usize::from)).into()
}
fn counts(rows: bool) -> impl Iterator<Item = Option<u8>> {
    let (low, high) = if rows { ROWS } else { COLS };
    std::iter::once(None).chain((low..=high).map(Some))
}

impl Mesh {
    /// Mówi, czy siatka jest inna.
    fn take(&mut self, next: Grid) -> bool {
        std::mem::replace(&mut self.grid, next) != next
    }
    fn change(&mut self, next: Grid, now: f64) -> bool {
        if next == self.grid {
            return false;
        }
        self.turns += 1;
        self.wanted = Some(next);
        self.timer.get_or_insert(now + REST);
        self.take(next)
    }
    pub fn tick(&mut self, cx: &mut Cx) -> Option<Grid> {
        let at = self.timer?;
        if cx.now >= at {
            return self.push();
        }
        let left = at - cx.now;
        cx.later(left);
        None
    }
    /// To, co czeka na zapis, jeśli nic nie jest w drodze.
    pub fn push(&mut self) -> Option<Grid> {
        self.timer = None;
        if self.busy {
            return None;
        }
        let sent = self.wanted.take()?;
        self.busy = true;
        Some(sent)
    }
    /// Odpowiedź na zapis. Oddaje, czy siatka jest inna.
    pub fn answered(&mut self, saved: Option<Grid>, now: f64) -> bool {
        self.busy = false;
        self.kept = saved.unwrap_or(self.kept);
        if self.wanted.is_some() {
            self.timer.get_or_insert(now + REST);
        }
        saved.is_none() && self.wanted.is_none() && self.take(self.kept)
    }
    /// Stan od programu. W trakcie zmieniania tutaj czeka, bo za chwilę i tak zapisze się ta zmiana.
    fn show(&mut self, told: Grid) -> bool {
        self.kept = told;
        self.wanted.is_none() && !self.busy && self.take(told)
    }
    /// Ktoś zmienił siatkę gdzie indziej.
    pub fn told(&mut self, grid: Grid) -> bool {
        self.turns += 1;
        self.show(grid)
    }
    pub fn ask(&mut self) {
        self.asked = self.turns;
    }
    pub fn state(&mut self, grid: Grid) -> bool {
        self.asked == self.turns && self.show(grid)
    }

    pub fn focus(&self, cx: &mut Cx) {
        cx.focus(RANGE);
    }
    /// Gdzie zatrzymuje się Tab: z każdego wyboru jest to tylko zaznaczone pole.
    pub fn stops(&self) -> Vec<Id> {
        let mut all = vec![RANGE.into(), option(false, self.grid.cols), option(true, self.grid.rows)];
        all.extend((self.grid != Grid::default()).then(|| Id::from(RESET)));
        all
    }

    /// Mówi, czy siatka jest inna.
    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> bool {
        let grid = self.grid;
        let next = match message {
            Msg::Pull(Drag::Down { x, w, .. } | Drag::Move { x, w, .. }) => Grid { icon: Some(size_at(x, w)), ..grid },
            Msg::Pull(_) => return false,
            Msg::To(size) => Grid { icon: Some((size as u16 / 2 * 2).clamp(ICON.0, ICON.1)), ..grid },
            Msg::Cols(cols) => Grid { cols, ..grid },
            Msg::Rows(rows) => Grid { rows, ..grid },
            Msg::Reset => {
                self.focus(cx); // przycisk zaraz zniknie
                Grid::default()
            }
        };
        self.change(next, cx.now)
    }

    /// Klawisze suwaka i wyboru liczb. `None`, gdy to nie ich klawisz.
    pub fn key(&mut self, code: u16, shape: &Shape, cx: &mut Cx) -> Option<bool> {
        let way = match code {
            keys::RIGHT | keys::DOWN => 1,
            keys::LEFT | keys::UP => -1,
            _ => 0,
        };
        if cx.focused(RANGE) {
            let now = self.grid.icon.map_or(shape.icon as i32, i32::from);
            let to = match code {
                keys::RIGHT | keys::UP => now + 2,
                keys::LEFT | keys::DOWN => now - 2,
                keys::PAGE_UP => now + 8,
                keys::PAGE_DOWN => now - 8,
                keys::HOME => ICON.0 as i32,
                keys::END => ICON.1 as i32,
                _ => return None,
            };
            return Some(self.update(Msg::To(to.max(0) as f32), cx));
        }
        for (rows, now) in [(false, self.grid.cols), (true, self.grid.rows)] {
            let all: Vec<_> = counts(rows).collect();
            if way != 0 && all.iter().any(|count| cx.focused(option(rows, *count))) {
                let at = all.iter().position(|count| *count == now).unwrap_or(0) as i32;
                let next = all[(at + way).rem_euclid(all.len() as i32) as usize];
                cx.focus(option(rows, next));
                return Some(self.update(if rows { Msg::Rows(next) } else { Msg::Cols(next) }, cx));
            }
        }
        None
    }

    /// Cała kratka kontrolek o tej szerokości. `shape` to siatka, która z ustawień wyszła.
    pub fn node(&self, cx: &mut Cx, w: f32, shape: &Shape) -> Node<Msg> {
        let theme = theme::now();
        let (edge, raised, muted, bright) = if self.plain { (theme.edge, theme.raised, theme.muted, theme.text) } else { (super::EDGE, super::RAISED, super::MUTED, white(1.0)) };
        let grid = self.grid;
        let size = grid.icon.map_or(shape.icon, f32::from);
        let line = |name: &str, inside: Vec<Node<Msg>>| row([text(name).font(13.0, 600).w(88.0)]).kids(inside).gap(12.0).h(36.0).w(w);

        let (thumb, wide) = (thumb(), w - 88.0 - 46.0 - 24.0);
        let at = thumb / 2.0 + (wide - thumb) * ((size - ICON.0 as f32) / (ICON.1 - ICON.0) as f32).clamp(0.0, 1.0);
        let swells = if cx.held(RANGE) { 1.22 } else if cx.hovered(RANGE) { 1.12 } else { 1.0 };
        let swells = cx.ease("palec", swells, over(220.0, EASE));
        let ringed = cx.ringed(RANGE);
        let name = pick("Wielkość ikon", "Icon size");
        let range = blank().size(wide, 22.0).id(RANGE).ring(canvas::node::Ring::Off).drag(Msg::Pull).slide(Msg::To).range(size, ICON.0 as f32, ICON.1 as f32).role(Role::Slider, name)
            .value(if grid.icon.is_none() { format!("{}, {} px", pick("automatycznie", "automatic"), shape.icon) } else { format!("{size} px") })
            .kid(blank().size(wide, 6.0).round(3.0).fill(edge).at(0.0, 8.0))
            .kid(blank().size(at, 6.0).corners([3.0, 0.0, 0.0, 3.0]).fill(theme.accent).at(0.0, 8.0))
            .kid(blank().size(thumb, 16.0).round(8.0).fill(white(1.0)).at(at - thumb / 2.0, 3.0).mat(Mat::scale(swells, swells))
                .when(ringed, |node| node.kid(blank().size(thumb + 6.0, 22.0).round(11.0).edge(3.0, theme.focus).at(-3.0, -3.0))).when(!ringed, |node| node.shadow(0.0, 1.0, 1.5, black(0.45))));
        let value = row([text(if grid.icon.is_none() { "Auto".into() } else { format!("{size} px") }).font(12.0, 400).tabular().ink(muted)]).pack(Pack::End).w(46.0);

        let mut choice = |rows: bool, now: Option<u8>| {
            let name = if rows { pick("Wiersze", "Rows") } else { pick("Kolumny", "Columns") };
            let all: Vec<_> = counts(rows).collect();
            let wide = w - 100.0;
            let each = (wide - 4.0 - 44.0 - 2.0 * (all.len() - 1) as f32) / (all.len() - 1) as f32;
            let picks = all.into_iter().map(|count| {
                let (id, on) = (option(rows, count), count == now);
                let (over_it, down) = (cx.hovered(id), cx.pressed(id));
                let fill = if on { theme.accent } else if over_it { edge } else { edge.alpha(0.0) };
                let fill = cx.tint(id.of("tło"), fill, over(150.0, PLAIN));
                let ink = cx.tint(id.of("napis"), if on { theme.on_accent } else { bright }, over(150.0, PLAIN));
                let small = cx.ease(id.of("ruch"), if down { 0.92 } else { 1.0 }, over(300.0, EASE));
                let words = count.map_or("Auto".to_owned(), |count| count.to_string());
                let spoken = count.map_or(pick("Automatycznie", "Automatic").to_owned(), |count| count.to_string());
                stack([text(words).font(12.0, if on { 600 } else { 400 }).tabular().ink(ink)]).size(if count.is_none() { 44.0 } else { each }, 24.0).round(12.0).fill(fill).mat(Mat::scale(small, small)).id(id)
                    .role(Role::Tab(on), format!("{name}: {spoken}")).click(if rows { Msg::Rows(count) } else { Msg::Cols(count) })
            });
            let picks: Vec<_> = picks.collect();
            line(name, vec![row(picks).gap(2.0).pad(Edges::all(2.0)).size(wide, 28.0).round(14.0).fill(raised)])
        };
        let (cols, rows) = (choice(false, grid.cols), choice(true, grid.rows));

        let tight = shape.icon < size || shape.cols < grid.cols.unwrap_or(0) as usize || shape.rows < grid.rows.unwrap_or(0) as usize;
        let (a, b, icon) = (shape.cols, shape.rows, shape.icon);
        let outcome = if tight { say!("Zmieści się {a} × {b}, ikony {icon} px", "Fits {a} × {b}, icons {icon} px") } else { say!("Na stronie {a} × {b}, ikony {icon} px", "On a page {a} × {b}, icons {icon} px") };
        let over_it = cx.hovered(RESET);
        let glow = cx.tint((RESET, "tło"), if over_it { edge } else { raised }, over(150.0, PLAIN));
        let reset = (grid != Grid::default()).then(|| {
            let name = pick("Przywróć automatyczne", "Back to automatic");
            row([text(name).font(12.5, 400)]).align(Side::Center).h(28.0).pad(Edges::css(0.0, 12.0, 0.0, 12.0)).round(14.0).fill(glow).id(RESET).role(Role::Button, name).click(Msg::Reset)
        });
        let foot = row([text(outcome).font(12.0, 400).tabular().ink(muted)]).kids(reset).pack(Pack::Between).gap(10.0).h(34.0).w(w).pad(Edges::css(4.0, 0.0, 0.0, 0.0));
        column([line(name, vec![range, value]), cols, rows, foot]).gap(2.0)
    }
}
