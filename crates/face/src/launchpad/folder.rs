//! Otwarty folder: jego wymiary, nazwa, przewijanie i to, jak wyrasta z ikony i do niej wraca.

use super::*;
use canvas::color::black;

/// Odstęp siatki od brzegu folderu.
const ROOM: f32 = 26.0;
const TITLE_HIGH: f32 = 43.75;

/// Siatka w folderze: ta sama co na stronie, tylko węższa i bez stron.
#[derive(Clone, Copy, Default, Debug)]
pub struct Inner {
    pub cols: usize,
    pub slot: f32,
    pub cell: Size,
    /// Róg panelu na ekranie.
    pub at: Point,
    /// Panel i jego zawartość, która bywa wyższa.
    pub size: Size,
    pub tall: f32,
}

impl Inner {
    /// Środek ikony, od rogu zawartości.
    pub fn center(&self, index: usize, icon: f32) -> Point {
        let cols = self.cols.max(1);
        pt(ROOM + ((index % cols) as f32 + 0.5) * self.cell.w, ROOM + (index / cols) as f32 * self.cell.h + (self.cell.h - icon - 28.0) / 2.0 + icon / 2.0)
    }
    /// Kolumna i rząd pod tym miejscem zawartości.
    pub fn cell_at(&self, x: f32, y: f32) -> (f32, f32) {
        (((x - ROOM) / self.cell.w).floor(), ((y - ROOM) / self.cell.h).floor())
    }
    /// Dość daleko od panelu, żeby ikona z niego wyszła.
    pub fn outside(&self, p: Point) -> bool {
        !rect(self.at.x, self.at.y, self.size.w, self.size.h).grow(12.0).contains(p)
    }
}

/// Folder, który wraca do swojej ikony.
pub struct Shrinks {
    entry: Entry,
    inner: Inner,
    scroll: f32,
    since: f64,
}

#[derive(Default)]
pub struct Scroll {
    /// Dokąd i ile widać teraz.
    pub to: f32,
    pub now: f32,
    jump: bool,
    /// Skąd ruszył chwycony pasek.
    grip: Option<f32>,
}

impl Scroll {
    fn set(&mut self, to: f32) {
        (self.to, self.jump) = (to, true);
    }
}

impl Launchpad {
    pub(super) fn measure_inner(&mut self) {
        let Some(count) = self.unfolded().and_then(Entry::items).map(<[String]>::len) else { return };
        let (shape, free) = (self.shape, self.free);
        let cols = shape.cols.min(count.clamp(3, shape.cols.saturating_sub(2).clamp(3, 5)));
        let cell = Size { w: shape.cell.w.min(shape.icon * 1.4 + 70.0), h: shape.cell.h };
        let tallest = self.size.h - free.top - free.bottom - 200.0; // bez pola szukania, nazwy folderu i brzegów
        let rows = count.div_ceil(cols);
        let most = ((tallest / cell.h - 0.4).floor().max(0.0) as usize).min(shape.rows.saturating_sub(1)).max(1);
        // Ucięty rząd mówi, że jest co przewinąć.
        let size = Size { w: cols as f32 * cell.w + 2.0 * ROOM, h: (if rows > most { most as f32 + 0.4 } else { rows as f32 }) * cell.h + 2.0 * ROOM };
        let (top, low) = (free.top + 80.0, self.size.h - free.bottom - 8.0);
        let at = pt(self.middle() - size.w / 2.0, top + (low - top - TITLE_HIGH - 16.0 - size.h) / 2.0 + TITLE_HIGH + 16.0);
        self.inner = Inner { cols, slot: (cell.w - 12.0).min(shape.slot), cell, at, size, tall: rows as f32 * cell.h + 2.0 * ROOM };
    }

    pub(super) fn unfold(&mut self, key: Key, cx: &mut Cx) {
        self.tune(None, cx);
        let Some(Entry::Folder { name, .. }) = self.now().iter().find(|one| one.is(&key)).cloned() else { return };
        self.title.set(&name);
        (self.folder, self.grown, self.shrinks) = (Some(key), cx.now, None);
        self.measure_inner();
        self.scroll.set(0.0);
        self.select(None);
        self.paint(false);
    }

    pub(super) fn shut(&mut self, jump: bool, cx: &mut Cx) {
        if self.folder.is_none() {
            return;
        }
        self.rename(cx);
        if cx.focused(TITLE) {
            self.field.focus(cx);
        }
        self.naming = false;
        self.shrinks = self.unfolded().cloned().filter(|_| !jump && !cx.still).map(|entry| Shrinks { entry, inner: self.inner, scroll: self.scroll.now, since: cx.now });
        self.folder = None;
        self.select(None);
        if self.carry.is_none() {
            self.adopt(cx);
        }
        cx.redraw();
    }

    /// Nazwa, jaka była przed pisaniem.
    pub(super) fn name_again(&mut self) {
        if let Some(Entry::Folder { name, .. }) = self.unfolded().cloned() {
            self.title.set(&name);
        }
    }
    pub(super) fn rename(&mut self, cx: &mut Cx) {
        let Some(Entry::Folder { name, .. }) = self.unfolded().cloned() else { return };
        let new = self.title.text().trim().to_owned();
        if new.is_empty() || new == name {
            return self.title.set(&name);
        }
        let Some(key) = self.folder.clone() else { return };
        self.commit(&edit(&self.slots, &key, Some(&new), None), cx);
    }
    pub(super) fn titled(&mut self, input: Input, cx: &mut Cx) {
        match input {
            Input::Focus { .. } => self.naming = true,
            Input::Blur => self.naming = false,
            _ => {}
        }
        if self.title.take(input, cx) == Told::Blurred {
            self.rename(cx);
        }
    }

    /// Przewija folder tak, żeby zaznaczona ikona była cała widoczna.
    pub(super) fn reveal(&mut self) {
        let (Some(key), true) = (&self.current, self.folder.is_some()) else { return };
        let Some(index) = self.contents().iter().position(|one| one.is(key)) else { return };
        let top = self.inner.center(index, self.shape.icon).y - self.shape.icon / 2.0;
        let low = top + self.shape.icon + 9.0 + self.shape.font() * 1.3;
        self.scroll.set(self.scroll.to.min(top).max(low - self.inner.size.h));
    }
    pub(super) fn bar(&mut self, pull: Pull) {
        let far = self.inner.tall - self.inner.size.h;
        match pull {
            Pull::Down { .. } => self.scroll.grip = Some(self.scroll.now),
            Pull::Move { dy, .. } => {
                if let Some(from) = self.scroll.grip {
                    let track = self.inner.size.h - 2.0 * theme::now().large * 1.3;
                    self.scroll.set(from + dy * far / (track * (1.0 - self.inner.size.h / self.inner.tall)).max(1.0));
                }
            }
            _ => self.scroll.grip = None,
        }
    }

    pub(super) fn folder_node(&mut self, cx: &mut Cx) -> Vec<Node<Msg>> {
        let open = self.unfolded().cloned();
        let ease = |ms: f32, since: f64| if cx.still { 1.0 } else { EASE.at(((cx.now - since) as f32 / ms).min(1.0)) };
        // Ile z drogi od ikony do pełnej wielkości i ile widać nazwy.
        let (entry, inner, near, title) = match (open, &self.shrinks) {
            (Some(entry), _) => (entry, self.inner, ease(340.0, self.grown), ease(200.0, self.grown)),
            (None, Some(old)) => (old.entry.clone(), old.inner, 1.0 - ease(220.0, old.since), 1.0 - ease(200.0, old.since)),
            (None, None) => return Vec::new(),
        };
        let open = self.folder.is_some();
        if !open && near <= 0.0 {
            self.shrinks = None;
            return Vec::new();
        }
        if !open || near < 1.0 {
            cx.soon();
        }
        let key = entry.key();
        let far = (inner.tall - inner.size.h).max(0.0);
        if open {
            self.scroll.to = self.scroll.to.clamp(0.0, far);
            let how = if std::mem::take(&mut self.scroll.jump) { JUMP } else { over(180.0, EASE) };
            self.scroll.now = cx.ease("zwój folderu", self.scroll.to, how);
        }
        let scroll = self.shrinks.as_ref().filter(|_| !open).map_or(self.scroll.now, |old| old.scroll);

        let slide = if self.slide { over(320.0, EASE) } else { JUMP };
        let items: Vec<Entry> = entry.items().unwrap_or_default().iter().cloned().map(Entry::App).collect();
        let mut slots = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let to = inner.center(i, self.shape.icon);
            let [x, y, ..] = cx.pose(id_of(&item.key()).of("miejsce w folderze"), [to.x, to.y, 0.0, 0.0], slide);
            if (y - scroll) > -self.shape.icon && (y - scroll) < inner.size.h + self.shape.icon {
                slots.push(self.slot(cx, item, pt(x, y - scroll), inner.slot, true, true));
            }
        }
        let corner = theme::now().large * 1.3;
        let bar = (far > 0.0).then(|| {
            // Tor kończy się tam, gdzie zaczynają się zaokrąglone rogi.
            let track = inner.size.h - 2.0 * corner;
            let (id, high) = ("pasek folderu", (track * inner.size.h / inner.tall).max(30.0));
            let lit = cx.hovered(id) || self.scroll.grip.is_some();
            let lit = cx.on("pasek folderu świeci", lit, over(140.0, PLAIN));
            let line = blank().size(5.0, high - 4.0).at(4.0, 2.0).round(2.5).fill(EDGE.mix(MUTED, lit));
            blank().size(11.0, high).at(inner.size.w - 13.0, corner + (track - high) * scroll / far).id(id).drag(Msg::Bar).kid(line).layer()
        });
        // Ta sama tapeta, tylko jaśniejsza: panel zasłania siatkę bez rozmywania jej na żywo.
        let tint = laid(white(0.11), VEIL);
        let from = self.spot(&key).unwrap_or(pt(inner.at.x + inner.size.w / 2.0, inner.at.y + inner.size.h / 2.0));
        let away = 1.0 - near;
        let small = 1.0 - 0.8 * away;
        let mat = Mat::scale(small, small).then(&Mat::shift((from.x - inner.at.x - inner.size.w / 2.0) * away, (from.y - inner.at.y - inner.size.h / 2.0) * away));
        let panel = blank().size(inner.size.w, inner.size.h).at(inner.at.x, inner.at.y).round(corner).glass(tint, laid(tint, BARE)).shadow(0.0, 24.0, 30.0, black(0.3)).opacity(near.max(0.01)).mat(mat).layer().id(PANEL)
            .drag(|pull| Msg::Hand(None, true, pull)).wheel(Msg::Roll).ring(Ring::Off).when(!open, Node::off).kid(blank().size(inner.size.w, inner.size.h).at(0.0, 0.0).round(corner).clip().kids(slots)).kids(bar);

        let wide = ((self.size.w - self.free.left - self.free.right) * 0.7).min(520.0);
        let look = Type { size: 25.0, weight: 600, ..Type::default() };
        let words = self.title.text().to_owned();
        let room = (cx.width(&Text { words: words.clone(), look, ..Text::default() }).ceil() + 2.0).min(wide - 28.0);
        let glow = if cx.focused(TITLE) { 0.16 } else if cx.hovered("nazwa") { 0.1 } else { 0.0 };
        let glow = cx.ease("nazwa świeci", glow, over(200.0, PLAIN));
        let name = pick("Nazwa folderu", "Folder name");
        let shade = art::shadow(cx, &words, look, room).at((wide - room) / 2.0, 5.0);
        let input = self.title.node(cx, &Style { look, ..Style::default() }, Msg::Title).size(room, look.height()).at((wide - room) / 2.0, 5.0).ring(Ring::Off).role(Role::Input, name);
        let title = blank().size(wide, TITLE_HIGH).at(self.middle() - wide / 2.0, inner.at.y - 16.0 - TITLE_HIGH).round(theme::now().radius).fill(white(glow)).opacity(title.max(0.01)).layer().id("nazwa").click(Msg::Name).when(!open, Node::off).kids([shade, input]);
        vec![title, panel]
    }

    /// Środek ikony na bieżącej stronie, także gdy leży na innej.
    pub(super) fn spot(&self, key: &Key) -> Option<Point> {
        let index = self.index(key)?;
        let at = self.shape.center(index);
        Some(pt(at.x + ((index / self.shape.per.max(1)) as f32 - self.page as f32) * self.size.w, at.y))
    }
    /// To samo, ale w otwartym folderze wśród jego ikon.
    pub(super) fn on_screen(&self, key: &Key) -> Option<Point> {
        if self.folder.is_none() {
            return self.spot(key);
        }
        let at = self.inner.center(self.contents().iter().position(|one| one.is(key))?, self.shape.icon);
        Some(pt(at.x + self.inner.at.x, at.y + self.inner.at.y - self.scroll.now))
    }
}
