//! Napisy: krój, mierzenie i łamanie wierszy. Robi to DirectWrite, a my pamiętamy gotowe układy, bo ten sam napis wraca w każdej klatce.

use crate::{
    color::Color,
    geom::{pt, rect, Point, Rect, Size},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::{
    core::{w, Interface, Result, BOOL, PCWSTR},
    Win32::Graphics::DirectWrite::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Face {
    #[default]
    Ui,
    /// Duże napisy, na przykład temperatura w okienku pogody.
    Display,
    Mono,
    /// Jak `Mono`, ale z łączonymi znakami: strzałki i porównania w kodzie.
    Code,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Type {
    pub size: f32,
    pub weight: u16,
    pub face: Face,
    /// Cyfry równej szerokości: liczby, które się zmieniają, nie skaczą.
    pub tabular: bool,
    pub italic: bool,
    /// Odstęp między literami, w częściach wielkości pisma.
    pub spacing: f32,
    /// Wysokość wiersza w pikselach; zero to 1,35 wielkości pisma.
    pub line: f32,
    pub align: Align,
}

impl Default for Type {
    fn default() -> Self {
        Type { size: 13.0, weight: 400, face: Face::Ui, tabular: false, italic: false, spacing: 0.0, line: 0.0, align: Align::Start }
    }
}

impl Type {
    pub fn height(&self) -> f32 {
        if self.line > 0.0 { self.line } else { self.size * 1.35 }
    }
}

/// Kawałek napisu, który wygląda inaczej niż reszta. Miejsca liczą się w znakach UTF-16, tak jak w Windows.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Run {
    pub from: u32,
    pub len: u32,
    pub weight: Option<u16>,
    pub size: Option<f32>,
    pub color: Option<Color>,
    pub mono: bool,
    /// Pismo `Face::Code`.
    pub code: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Zaokrąglone tło, jak pod `kodem` w tekście. Ma po bokach zapas, który odsuwa sąsiednie słowa.
    pub back: Option<Color>,
}

/// Zapas tła `Run::back` po bokach oraz nad i pod literami, i jego zaokrąglenie.
const BACK: (f32, f32, f32) = (5.0, 1.0, 5.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Flow {
    /// Jeden wiersz, a gdy brakuje miejsca, wielokropek.
    #[default]
    One,
    Wrap,
    /// Najwyżej tyle wierszy.
    Most(u32),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Text {
    pub words: String,
    pub look: Type,
    pub runs: Vec<Run>,
    pub flow: Flow,
}

/// Ułożony napis.
pub struct Block {
    pub id: u64,
    pub size: Size,
    pub lines: u32,
    pub runs: Vec<Run>,
    /// Tła kawałków, po jednym na wiersz.
    pub(crate) backs: Vec<(Rect, Color)>,
    pub(crate) layout: IDWriteTextLayout,
}

impl Block {
    pub(crate) const ROUND: f32 = BACK.2;
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "napis {:x} {:?}", self.id, self.size)
    }
}

impl Block {
    /// Miejsce w tekście najbliższe punktowi.
    pub fn index(&self, p: Point) -> usize {
        let (mut after, mut inside, mut hit) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        match unsafe { self.layout.HitTestPoint(p.x, p.y, &mut after, &mut inside, &mut hit) } {
            Ok(()) => (hit.textPosition + if after.as_bool() { hit.length } else { 0 }) as usize,
            Err(_) => 0,
        }
    }
    /// Gdzie stoi kursor przed tym znakiem.
    pub fn caret(&self, index: usize) -> Rect {
        let (mut x, mut y, mut hit) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let _ = unsafe { self.layout.HitTestTextPosition(index as u32, false, &mut x, &mut y, &mut hit) };
        rect(x, y, 1.0, hit.height)
    }
    /// Prostokąty zaznaczenia.
    pub fn range(&self, from: usize, to: usize) -> Vec<Rect> {
        let mut found = vec![DWRITE_HIT_TEST_METRICS::default(); 64];
        let mut count = 0;
        let mut ask = |found: &mut Vec<DWRITE_HIT_TEST_METRICS>| unsafe { self.layout.HitTestTextRange(from as u32, to.saturating_sub(from) as u32, 0.0, 0.0, Some(found), &mut count) }.map(|()| count as usize).map_err(|_| count as usize);
        // Długie zaznaczenie ma więcej wierszy, niż było miejsca.
        let done = match ask(&mut found) {
            Err(more) if more > found.len() => {
                found.resize(more, Default::default());
                ask(&mut found)
            }
            done => done,
        };
        let Ok(count) = done else { return Vec::new() };
        found[..count.min(found.len())].iter().map(|m| rect(m.left, m.top, m.width, m.height)).collect()
    }
}

struct Known {
    block: Rc<Block>,
    seen: u32,
    long: bool,
}

/// Od tylu bajtów układ napisu zajmuje tyle, że nie ma po co trzymać go na zapas.
const LONG: usize = 4096;

pub struct Words {
    factory: IDWriteFactory,
    fonts: IDWriteFontCollection,
    formats: RefCell<HashMap<u64, IDWriteTextFormat>>,
    blocks: RefCell<HashMap<u64, Known>>,
    turn: std::cell::Cell<u32>,
    /// Jest wśród nich jakiś długi.
    long: std::cell::Cell<bool>,
    names: [PCWSTR; 4],
}

/// Linia pisma w wierszu. Napis stoi w jego połowie, a nieparzysta reszta idzie pod niego, tak jak w przeglądarce.
fn base(look: &Type, up: f32, down: f32) -> f32 {
    ((look.height() - up - down) / 2.0).floor() + up
}

const FAMILIES: [&[PCWSTR]; 4] = [
    &[w!("Segoe UI Variable Text"), w!("Segoe UI")],
    &[w!("Segoe UI Variable Display"), w!("Segoe UI")],
    &[w!("Cascadia Mono"), w!("Consolas")],
    &[w!("Cascadia Code"), w!("Cascadia Mono"), w!("Consolas")],
];

/// Windows zjada odstęp, za którym ma stanąć wielokropek, a my go zostawiamy. Zwraca, ile znaków razem z nim się mieści,
/// albo nic, gdy napis jest cały lub urywa się na literze.
unsafe fn spaced(layout: &IDWriteTextLayout, room: f32) -> Option<usize> {
    let (mut line, mut count) = ([DWRITE_LINE_METRICS::default()], 0);
    unsafe { layout.GetLineMetrics(Some(&mut line), &mut count) }.ok()?;
    if !line[0].isTrimmed.as_bool() {
        return None;
    }
    let mut all = vec![DWRITE_CLUSTER_METRICS::default(); line[0].length as usize];
    unsafe { layout.GetClusterMetrics(Some(&mut all), &mut count) }.ok()?;
    let (mut far, mut seen, mut space) = (0.0, 0, false);
    for one in &all[..count as usize] {
        far += one.width;
        if far > room {
            break;
        }
        (seen, space) = (seen + one.length as usize, one._bitfield & 2 != 0); // drugi bit to `isWhitespace`
    }
    space.then_some(seen)
}

impl Words {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            factory.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or_else(windows::core::Error::empty)?;
            let known = |name: &PCWSTR| {
                let (mut index, mut exists) = (0, BOOL(0));
                fonts.FindFamilyName(*name, &mut index, &mut exists).is_ok() && exists.as_bool()
            };
            let names = FAMILIES.map(|list| list.iter().find(|name| known(name)).copied().unwrap_or(w!("Segoe UI")));
            Ok(Words { factory, fonts, formats: RefCell::default(), blocks: RefCell::default(), turn: Default::default(), long: Default::default(), names })
        }
    }

    /// Ile litery sięgają nad linię i pod nią, w pełnych pikselach.
    fn rise(&self, look: &Type) -> Result<Option<(f32, f32)>> {
        let style = if look.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        let (mut index, mut exists, mut m) = (0, BOOL(0), DWRITE_FONT_METRICS::default());
        unsafe {
            self.fonts.FindFamilyName(self.names[look.face as usize], &mut index, &mut exists)?;
            if !exists.as_bool() {
                return Ok(None);
            }
            self.fonts.GetFontFamily(index)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(look.weight as i32), DWRITE_FONT_STRETCH_NORMAL, style)?.GetMetrics(&mut m);
        }
        let em = look.size / m.designUnitsPerEm as f32;
        Ok(Some(((m.ascent as f32 * em).round(), (m.descent as f32 * em).round())))
    }

    fn format(&self, look: &Type) -> Result<IDWriteTextFormat> {
        let key = crate::mix(&[look.size.to_bits() as u64, look.weight as u64, look.face as u64, look.italic as u64, look.height().to_bits() as u64, look.align as u64]);
        if let Some(format) = self.formats.borrow().get(&key) {
            return Ok(format.clone());
        }
        let format = unsafe {
            let style = if look.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
            let weight = DWRITE_FONT_WEIGHT(look.weight as i32);
            let name = self.names[look.face as usize];
            let format = self.factory.CreateTextFormat(name, None, weight, style, DWRITE_FONT_STRETCH_NORMAL, look.size, w!(""))?;
            if let Some((up, down)) = self.rise(look)? {
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, look.height(), base(look, up, down))?;
            }
            format.SetTextAlignment([DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING][look.align as usize])?;
            format
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }

    /// `whole`: napis, w którym odstęp przed wielokropkiem jest już na swoim miejscu.
    fn lay(&self, text: &Text, width: Option<f32>, id: u64, whole: bool) -> Result<Block> {
        let look = &text.look;
        let units: Vec<u16> = text.words.encode_utf16().collect();
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: units.len() as u32 };
        unsafe {
            let format = self.format(look)?;
            let layout = self.factory.CreateTextLayout(&units, &format, width.unwrap_or(1e6), 1e6)?;
            if look.tabular {
                let digits = self.factory.CreateTypography()?;
                // Własna lista cech wyłącza zwykłe, także podcinanie par liter.
                for tag in [DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_FEATURE_TAG_KERNING] {
                    digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: 1 })?;
                }
                layout.SetTypography(&digits, all)?;
            }
            if look.spacing != 0.0 {
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, look.spacing * look.size, 0.0, all)?;
            }
            for run in &text.runs {
                let range = DWRITE_TEXT_RANGE { startPosition: run.from, length: run.len };
                if let Some(weight) = run.weight {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT(weight as i32), range)?;
                }
                if let Some(size) = run.size {
                    layout.SetFontSize(size, range)?;
                }
                if run.mono {
                    layout.SetFontFamilyName(self.names[Face::Mono as usize], range)?;
                }
                if run.code {
                    layout.SetFontFamilyName(self.names[Face::Code as usize], range)?;
                }
                if run.italic {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
                if run.underline {
                    layout.SetUnderline(true, range)?;
                }
                if run.strike {
                    layout.SetStrikethrough(true, range)?;
                }
            }
            for run in text.runs.iter().filter(|run| run.back.is_some() && run.len > 0) {
                let (space, last) = (layout.cast::<IDWriteTextLayout1>()?, run.from + run.len - 1);
                let one = |at| DWRITE_TEXT_RANGE { startPosition: at, length: 1 };
                space.SetCharacterSpacing(BACK.0, if last == run.from { BACK.0 } else { 0.0 }, 0.0, one(run.from))?;
                if last > run.from {
                    space.SetCharacterSpacing(0.0, BACK.0, 0.0, one(last))?;
                }
            }
            if text.flow == Flow::One {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            } else {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            }
            if width.is_some() && text.flow != Flow::Wrap {
                if let Flow::Most(lines) = text.flow {
                    layout.SetMaxHeight(look.height() * lines as f32 + 0.5)?;
                }
                let sign = self.factory.CreateEllipsisTrimmingSign(&format)?;
                layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
                if let Some(seen) = width.filter(|_| text.flow == Flow::One && !whole).and_then(|width| spaced(&layout, width - sign.GetMetrics().ok()?.width)) {
                    let words = String::from_utf16_lossy(&units[..seen]) + "…";
                    let runs = text.runs.iter().map(|run| Run { len: run.len.min((seen as u32).saturating_sub(run.from)), ..*run }).filter(|run| run.len > 0).collect();
                    return self.lay(&Text { words, runs, ..text.clone() }, width, id, true);
                }
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let lines = match text.flow {
                Flow::Most(most) if width.is_some() => m.lineCount.min(most),
                _ => m.lineCount,
            }.max(1);
            let size = Size { w: m.widthIncludingTrailingWhitespace, h: look.height() * lines as f32 };
            let mut block = Block { id, size, lines, runs: text.runs.clone(), backs: Vec::new(), layout };
            for run in &text.runs {
                let Some(color) = run.back else { continue };
                let own = Type { size: run.size.unwrap_or(look.size), face: if run.mono { Face::Mono } else { look.face }, weight: run.weight.unwrap_or(look.weight), italic: run.italic || look.italic, ..*look };
                if let (Some((up, down)), Some(all)) = (self.rise(&own)?, self.rise(look)?) {
                    let top = base(look, all.0, all.1) - up - BACK.1;
                    let lines = block.range(run.from as usize, (run.from + run.len) as usize).into_iter().filter(|r| r.y < size.h - 0.5);
                    block.backs.extend(lines.map(|r| (rect(r.x, r.y + top, r.w, up + down + 2.0 * BACK.1), color)));
                }
            }
            Ok(block)
        }
    }

    /// Układa napis. `width` to miejsce; bez niego wychodzi tak szeroki, jak chce.
    pub fn block(&self, text: &Text, width: Option<f32>) -> Rc<Block> {
        let look = &text.look;
        let mut key = vec![
            crate::hash(text.words.as_bytes()), look.size.to_bits() as u64, look.weight as u64, look.face as u64 | (look.tabular as u64) << 8 | (look.italic as u64) << 9 | (look.align as u64) << 10,
            look.spacing.to_bits() as u64, look.height().to_bits() as u64, width.map_or(u64::MAX, |w| (w * 64.0).round() as u64),
            match text.flow { Flow::One => 0, Flow::Wrap => 1, Flow::Most(n) => 2 + n as u64 },
        ];
        let paint = |color: Option<Color>| color.map_or(0, |c| crate::mix(&[c.r.to_bits() as u64, c.g.to_bits() as u64, c.b.to_bits() as u64, c.a.to_bits() as u64]));
        for r in &text.runs {
            let kinds = (r.mono as u64) << 16 | (r.italic as u64) << 17 | (r.underline as u64) << 18 | (r.code as u64) << 19 | (r.strike as u64) << 20;
            key.extend([(r.from as u64) << 32 | r.len as u64, r.weight.unwrap_or(0) as u64 | kinds, r.size.unwrap_or(0.0).to_bits() as u64, paint(r.color), paint(r.back)]);
        }
        let id = crate::mix(&key);
        let seen = self.turn.get();
        if let Some(known) = self.blocks.borrow_mut().get_mut(&id) {
            known.seen = seen;
            return known.block.clone();
        }
        let block = self.lay(text, width, id, false).or_else(|e| {
            eprintln!("napis: {e}");
            self.lay(&Text { look: *look, ..Text::default() }, None, id, true)
        });
        let block = Rc::new(block.unwrap_or_else(|e| panic!("napis: {e}"))); // nawet pusty się nie ułożył
        let long = text.words.len() > LONG;
        self.long.set(self.long.get() || long);
        self.blocks.borrow_mut().insert(id, Known { block: block.clone(), seen, long });
        block
    }

    pub fn width(&self, words: &str, look: Type) -> f32 {
        self.block(&Text { words: words.to_owned(), look, ..Text::default() }, None).size.w
    }

    /// Zapomina napisy, których dawno nie było. Woła się to raz na klatkę.
    pub fn next_turn(&self) {
        let now = self.turn.get().wrapping_add(1);
        self.turn.set(now);
        if now % 256 == 0 || self.long.take() {
            self.blocks.borrow_mut().retain(|_, known| {
                let fresh = now.wrapping_sub(known.seen) < if known.long { 3 } else { 512 };
                self.long.set(self.long.get() || fresh && known.long);
                fresh
            });
        }
    }

    pub fn point(block: &Block, index: usize) -> Point {
        let r = block.caret(index);
        pt(r.x, r.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(words: &str, flow: Flow) -> Text {
        Text { words: words.into(), flow, ..Text::default() }
    }

    #[test]
    fn a_run_may_be_code_or_crossed_out() {
        let words = Words::new().unwrap();
        let with = |run: Run| words.block(&Text { runs: vec![Run { from: 0, len: 6, ..run }], ..text("iiiiii", Flow::One) }, None);
        let (plain, code, strike) = (with(Run::default()), with(Run { code: true, ..Run::default() }), with(Run { strike: true, ..Run::default() }));
        assert!(code.size.w > plain.size.w * 1.5, "każda litera kodu jest tak samo szeroka");
        assert!(strike.size == plain.size && strike.id != plain.id);
    }

    #[test]
    fn a_long_name_ends_with_dots_and_a_paragraph_breaks() {
        let words = Words::new().unwrap();
        let long = "Zażółć gęślą jaźń, a potem jeszcze raz to samo";
        let free = words.block(&text(long, Flow::One), None);
        assert!(free.size.w > 200.0 && free.lines == 1);
        let cut = words.block(&text(long, Flow::One), Some(100.0));
        assert!(cut.size.w <= 100.5 && cut.lines == 1, "{cut:?}");
        let folded = words.block(&text(long, Flow::Wrap), Some(100.0));
        assert!(folded.lines >= 3 && (folded.size.h - folded.lines as f32 * 17.55).abs() < 0.01);
        assert_eq!(words.block(&text(long, Flow::Most(2)), Some(100.0)).lines, 2);
    }

    #[test]
    fn a_space_before_the_dots_stays() {
        let words = Words::new().unwrap();
        let wide = |part: &str| words.width(part, Type::default());
        assert!((wide("a b") - wide("a\u{a0}b")).abs() < 0.01);
        // Miejsca jest na odstęp i wielokropek, ale nie na następną literę.
        let (seen, dots) = (wide("Rozmowa o "), wide("…"));
        let cut = words.block(&text("Rozmowa o WWWWWW", Flow::One), Some(seen + dots + 1.0));
        assert!((cut.size.w - seen - dots).abs() < 0.6, "{} {seen} {dots}", cut.size.w);
    }

    #[test]
    fn letters_far_apart_end_with_dots_too() {
        let words = Words::new().unwrap();
        for width in 1..140 {
            let look = Type { spacing: 0.5, ..Type::default() };
            assert_eq!(words.block(&Text { words: "A B C D E F G".into(), look, flow: Flow::One, ..Text::default() }, Some(width as f32)).lines, 1);
        }
    }

    #[test]
    fn a_long_text_is_not_kept_for_later() {
        let words = Words::new().unwrap();
        let long = text(&"słowo ".repeat(2000), Flow::Wrap);
        let kept = |words: &Words| words.blocks.borrow().len();
        words.block(&text("krótki", Flow::One), None);
        for _ in 0..5 {
            words.block(&long, Some(300.0));
            words.next_turn();
        }
        assert_eq!(kept(&words), 2, "póki go widać, zostaje");
        (0..3).for_each(|_| words.next_turn());
        assert_eq!((kept(&words), words.long.get()), (1, false));
    }

    #[test]
    fn changing_numbers_keep_their_width() {
        let words = Words::new().unwrap();
        let look = Type { tabular: true, ..Type::default() };
        assert_eq!(words.width("11:11", look), words.width("08:46", look));
        assert_ne!(words.width("11:11", Type::default()), words.width("08:46", Type::default()));
    }

    #[test]
    fn letters_next_to_changing_numbers_stand_as_close_as_usual() {
        let words = Words::new().unwrap();
        let look = Type { tabular: true, ..Type::default() };
        assert_eq!(words.width("Tydz.", look), words.width("Tydz.", Type::default()));
    }

    #[test]
    fn a_line_lower_than_its_letters_moves_them_up_by_a_whole_pixel() {
        let words = Words::new().unwrap();
        let base = |size: f32, line: f32| {
            let block = words.block(&Text { look: Type { size, line, ..Type::default() }, ..text("5", Flow::One) }, None);
            let mut lines = [DWRITE_LINE_METRICS::default()];
            unsafe { block.layout.GetLineMetrics(Some(&mut lines), &mut 0).unwrap() };
            lines[0].baseline
        };
        // Litery 11 px mają 12 nad linią i 3 pod nią, więc w wierszu 14 px brakuje jednego piksela.
        assert_eq!((base(11.0, 14.0), base(12.0, 14.0), base(11.5, 0.0)), (11.0, 12.0, 12.0));
    }

    #[test]
    fn the_same_text_is_laid_out_once() {
        let words = Words::new().unwrap();
        let (a, b) = (words.block(&text("Dockyard", Flow::One), None), words.block(&text("Dockyard", Flow::One), None));
        assert!(Rc::ptr_eq(&a, &b));
        let bold = Text { runs: vec![Run { from: 0, len: 4, weight: Some(600), ..Run::default() }], ..text("Dockyard", Flow::One) };
        assert_ne!(words.block(&bold, None).id, a.id);
        for _ in 0..1024 {
            words.next_turn();
        }
        assert!(!Rc::ptr_eq(&a, &words.block(&text("Dockyard", Flow::One), None)), "zapomniany");
    }

    #[test]
    fn a_word_on_its_own_background_moves_its_neighbours_away() {
        let words = Words::new().unwrap();
        let back = Some(crate::color::white(0.1));
        let code = |back, width| words.block(&Text { runs: vec![Run { from: 2, len: 4, mono: true, size: Some(12.0), back, ..Run::default() }], ..text("z kodem w tekście", Flow::Wrap) }, width);
        let (plain, dressed) = (code(None, None), code(back, None));
        assert!((dressed.size.w - plain.size.w - 10.0).abs() < 0.1 && plain.backs.is_empty(), "{plain:?} {dressed:?}");
        let [(place, _)] = dressed.backs[..] else { panic!("{:?}", dressed.backs) };
        assert!((place.x - plain.range(2, 6)[0].x).abs() < 0.1 && place.y >= 0.0 && place.bottom() <= dressed.size.h + 1.0, "{place:?}");
        let long = words.block(&Text { runs: vec![Run { from: 0, len: 19, back, ..Run::default() }], ..text("bardzo długi kawałek", Flow::Wrap) }, Some(80.0));
        assert_eq!(long.backs.len() as u32, long.lines, "w każdym wierszu osobno");
    }

    #[test]
    fn a_click_finds_its_letter() {
        let words = Words::new().unwrap();
        let block = words.block(&text("abcdef", Flow::One), None);
        let third = block.caret(3);
        assert_eq!(block.index(pt(third.x + 0.5, 5.0)), 3);
        assert_eq!(block.index(pt(500.0, 5.0)), 6);
        assert_eq!(block.range(1, 4).len(), 1);
    }
}
