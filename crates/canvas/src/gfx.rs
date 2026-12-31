//! Rysowanie poleceń przez Direct2D. Maluje procesor (WARP), bo obrazy są małe i rzadko się zmieniają, a sam sterownik karty
//! zajmuje kilkadziesiąt megabajtów i trzyma kartę w gotowości. Ruch i przezroczystość składa potem system.

use crate::{
    color::Color,
    geom::{pt, rect, Mat, Point, Rect, Size},
    svg::{Path, Seg},
    text::{Block, Words},
    wall::{kernel, Wall},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc,
    },
};
use windows::{
    core::{Error, Interface, Result, GUID},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION},
            Dxgi::{Common::*, IDXGIDevice, IDXGIDevice3},
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        UI::Shell::SHCreateMemStream,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

/* ---- obrazki ---- */

/// Obrazek w pamięci: BGRA, kolory przemnożone przez przezroczystość.
#[derive(Clone)]
pub struct Picture {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub data: Arc<Vec<u8>>,
    /// Zaraz zastąpi go następny, więc nie ma czego pamiętać.
    brief: bool,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "obrazek {} {}×{}", self.id, self.w, self.h)
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

impl Picture {
    pub fn new(w: u32, h: u32, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), (w * h * 4) as usize);
        Picture { id: NEXT.fetch_add(1, Relaxed), w, h, data: Arc::new(data), brief: false }
    }

    /// Obrazek na jedną klatkę, na przykład ruch policzony piksel po pikselu. Po namalowaniu nic po nim nie zostaje.
    /// Rozciąga go `Cmd::Push` ze skalą, także różną w obu kierunkach.
    pub fn brief(w: u32, h: u32, data: Vec<u8>) -> Self {
        Picture { brief: true, ..Picture::new(w, h, data) }
    }

    /// Kolejność z pliku PNG, bez przemnożenia.
    pub fn from_rgba(w: u32, h: u32, mut data: Vec<u8>) -> Self {
        for p in data.chunks_exact_mut(4) {
            let a = p[3] as u32;
            let one = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            (p[0], p[1], p[2]) = (one(p[2]), one(p[1]), one(p[0]));
        }
        Picture::new(w, h, data)
    }

    /// Czyta PNG, JPEG, WebP, GIF (pierwszą klatkę) i BMP. Większy niż `most` pikseli w boku od razu pomniejsza.
    pub fn decode(bytes: &[u8], most: u32) -> Option<Self> {
        let read = || -> Result<Picture> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // wątek mógł już wybrać inaczej i tak też działa
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                let stream = wic.CreateStream()?;
                stream.InitializeFromMemory(bytes)?;
                let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
                let convert = wic.CreateFormatConverter()?;
                convert.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
                let (mut w, mut h) = (0, 0);
                convert.GetSize(&mut w, &mut h)?;
                let mut source: IWICBitmapSource = convert.cast()?;
                if w.max(h) > most {
                    let k = most as f64 / w.max(h) as f64;
                    (w, h) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
                    let small = wic.CreateBitmapScaler()?;
                    small.Initialize(&source, w, h, WICBitmapInterpolationModeFant)?;
                    source = small.cast()?;
                }
                let mut data = vec![0; (w * h * 4) as usize];
                source.CopyPixels(std::ptr::null(), w * 4, &mut data)?;
                Ok(Picture::new(w, h, data))
            }
        };
        read().ok()
    }

    pub fn png(&self) -> Vec<u8> {
        let mut plain = Vec::with_capacity(self.data.len());
        for p in self.data.chunks_exact(4) {
            let a = p[3] as u32;
            let one = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
            plain.extend([one(p[2]), one(p[1]), one(p[0]), p[3]]);
        }
        let mut out = Vec::new();
        let mut file = png::Encoder::new(&mut out, self.w, self.h);
        file.set_color(png::ColorType::Rgba);
        file.set_depth(png::BitDepth::Eight);
        file.write_header().and_then(|mut to| to.write_image_data(&plain)).expect("zapis PNG do pamięci");
        out
    }
}

/* ---- polecenia ---- */

#[derive(Clone, PartialEq, Debug)]
pub enum Paint {
    Solid(Color),
    Linear { from: Point, to: Point, stops: Vec<(f32, Color)> },
    Radial { at: Point, r: Size, stops: Vec<(f32, Color)> },
    /// Rozmyta tapeta pod nalotem. `at` to położenie początku współrzędnych na monitorze.
    Glass { at: Point, tint: Color, solid: Color },
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Paint::Solid(color)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Shape {
    /// Prostokąt i promienie rogów: lewy górny, prawy górny, prawy dolny, lewy dolny.
    Box(Rect, [f32; 4]),
    Oval(Rect),
    Path(Rc<Path>, Mat),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pen {
    pub width: f32,
    /// Kreska kończy się równo, a nie zaokrągleniem.
    pub square: bool,
    /// Długość kreski i przerwy.
    pub dash: Option<(f32, f32)>,
}

pub const fn pen(width: f32) -> Pen {
    Pen { width, square: false, dash: None }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cmd {
    Fill(Shape, Paint),
    Line(Shape, Paint, Pen),
    Text(Rc<Block>, Point, Color),
    /// `cover`: wypełnia całe miejsce i obcina nadmiar, a bez tego mieści się cały.
    Picture { picture: Picture, to: Rect, round: f32, opacity: f32, cover: bool },
    Shadow { rect: Rect, round: f32, blur: f32, color: Color },
    /// Od teraz do `Pop` wszystko jest przekształcone, przycięte i przygaszone. `mask` przepuszcza tyle, ile ma przezroczystości.
    Push { mat: Mat, clip: Option<(Rect, f32)>, opacity: f32, mask: Option<Paint> },
    Pop,
}

/// Prostokąt, w którym mieści się wszystko, co narysują polecenia.
pub fn extent(cmds: &[Cmd]) -> Rect {
    let mut stack = vec![(Mat::ID, None::<Rect>)];
    let mut all = Rect::default();
    for cmd in cmds {
        let (mat, clip) = *stack.last().unwrap();
        let of = |shape: &Shape| match shape {
            Shape::Box(r, _) | Shape::Oval(r) => *r,
            Shape::Path(path, m) => m.bounds(&path.bounds),
        };
        let r = match cmd {
            Cmd::Fill(shape, _) => of(shape),
            Cmd::Line(shape, _, pen) => of(shape).grow(pen.width),
            Cmd::Text(block, at, _) => rect(at.x, at.y, block.size.w, block.size.h).grow(3.0), // pismo pochyłe wystaje poza swój wiersz
            Cmd::Picture { to, .. } => *to,
            Cmd::Shadow { rect, blur, .. } => rect.grow(blur * 1.5),
            Cmd::Push { mat: m, clip: c, .. } => {
                let m = m.then(&mat);
                let c = c.map(|(r, _)| m.bounds(&r)).map(|r| clip.map_or(r, |old| old.cut(&r))).or(clip);
                stack.push((m, c));
                continue;
            }
            Cmd::Pop => {
                if stack.len() > 1 {
                    stack.pop();
                }
                continue;
            }
        };
        let r = mat.bounds(&r);
        all = all.union(&clip.map_or(r, |c| c.cut(&r)));
    }
    all
}

/* ---- urządzenia ---- */

struct Kept<T> {
    what: T,
    seen: u32,
}

pub struct Gfx {
    pub words: Words,
    factory: ID2D1Factory1,
    d3d: RefCell<ID3D11Device>,
    device: RefCell<ID2D1Device>,
    round: ID2D1StrokeStyle,
    square: ID2D1StrokeStyle,
    paths: RefCell<HashMap<u64, Kept<ID2D1PathGeometry>>>,
    pictures: RefCell<HashMap<u64, Kept<ID2D1Bitmap1>>>,
    shadows: RefCell<HashMap<u64, Kept<Picture>>>,
    turn: Cell<u32>,
}

fn d3d_device() -> Result<ID3D11Device> {
    let mut last = Error::empty();
    for kind in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
        let mut device = None;
        match unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None) } {
            Ok(()) => return device.ok_or_else(Error::empty),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn color_f(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn rect_f(r: &Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}

fn vec2(p: Point) -> Vector2 {
    Vector2 { X: p.x, Y: p.y }
}

fn matrix(m: &Mat) -> Matrix3x2 {
    Matrix3x2 { M11: m.a, M12: m.b, M21: m.c, M22: m.d, M31: m.x, M32: m.y }
}

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d3d = d3d_device()?;
            let device = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let style = |cap: D2D1_CAP_STYLE, join: D2D1_LINE_JOIN| {
                let look = D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: join, miterLimit: 4.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 };
                factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&look, None)
            };
            let (round, square) = (style(D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND)?, style(D2D1_CAP_STYLE_FLAT, D2D1_LINE_JOIN_MITER)?);
            Ok(Gfx {
                words: Words::new()?, factory, d3d: RefCell::new(d3d), device: RefCell::new(device), round, square,
                paths: RefCell::default(), pictures: RefCell::default(), shadows: RefCell::default(), turn: Cell::new(0),
            })
        }
    }

    pub fn device(&self) -> ID2D1Device {
        self.device.borrow().clone()
    }

    /// Karta albo sterownik mogą zniknąć w każdej chwili. Zwraca, czy trzeba wszystko namalować od nowa.
    pub fn recover(&self) -> bool {
        if !self.gone() {
            return false;
        }
        let made = d3d_device().and_then(|d3d| Ok((unsafe { self.factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)? }, d3d)));
        let Ok((device, d3d)) = made else { return false };
        *self.device.borrow_mut() = device;
        *self.d3d.borrow_mut() = d3d;
        self.pictures.borrow_mut().clear();
        true
    }

    /// Urządzenie zniknęło i nic już nie namaluje.
    pub fn gone(&self) -> bool {
        unsafe { self.d3d.borrow().GetDeviceRemovedReason() }.is_err()
    }

    /// Oddaje pamięć odłożoną na później; woła się to, gdy nic się już nie rusza.
    pub fn trim(&self) {
        unsafe {
            self.device.borrow().ClearResources(0);
            if let Ok(device) = self.d3d.borrow().cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }

    /// Raz na klatkę: zapomina to, czego dawno nikt nie rysował.
    pub fn next_turn(&self) {
        let now = self.turn.get().wrapping_add(1);
        self.turn.set(now);
        self.words.next_turn();
        if now % 256 == 0 {
            let fresh = |seen: u32| now.wrapping_sub(seen) < 512;
            self.paths.borrow_mut().retain(|_, kept| fresh(kept.seen));
            self.pictures.borrow_mut().retain(|_, kept| fresh(kept.seen));
            self.shadows.borrow_mut().retain(|_, kept| fresh(kept.seen));
        }
    }

    fn path(&self, path: &Path) -> Result<ID2D1PathGeometry> {
        let seen = self.turn.get();
        if let Some(kept) = self.paths.borrow_mut().get_mut(&path.id) {
            kept.seen = seen;
            return Ok(kept.what.clone());
        }
        let geometry = unsafe {
            let geometry = self.factory.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.SetFillMode(if path.even { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            let mut open = false;
            let mut start = pt(0.0, 0.0);
            for seg in &path.segs {
                if !open && !matches!(seg, Seg::Move(_) | Seg::Close) {
                    sink.BeginFigure(vec2(start), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                match seg {
                    Seg::Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            open = false;
                        }
                        start = *p;
                    }
                    Seg::Line(p) => sink.AddLine(vec2(*p)),
                    Seg::Curve(a, b, c) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: vec2(*a), point2: vec2(*b), point3: vec2(*c) }),
                    Seg::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            geometry
        };
        self.paths.borrow_mut().insert(path.id, Kept { what: geometry.clone(), seen });
        Ok(geometry)
    }

    fn bitmap(&self, dc: &ID2D1DeviceContext, picture: &Picture) -> Result<ID2D1Bitmap1> {
        let seen = self.turn.get();
        if let Some(kept) = self.pictures.borrow_mut().get_mut(&picture.id) {
            kept.seen = seen;
            return Ok(kept.what.clone());
        }
        let look = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        let bitmap = unsafe { dc.CreateBitmap(D2D_SIZE_U { width: picture.w, height: picture.h }, Some(picture.data.as_ptr() as _), picture.w * 4, &look)? };
        if !picture.brief {
            self.pictures.borrow_mut().insert(picture.id, Kept { what: bitmap.clone(), seen });
        }
        Ok(bitmap)
    }

    /// Rozmyty prostokąt w pikselach ekranu, tak mały, jak się da: większy cień to rozciągnięty środek tego samego.
    fn shadow(&self, w: u32, h: u32, round: f32, blur: f32, color: Color) -> Picture {
        let key = crate::mix(&[w as u64, h as u64, round.to_bits() as u64, blur.to_bits() as u64, color.r.to_bits() as u64, color.g.to_bits() as u64, color.b.to_bits() as u64, color.a.to_bits() as u64]);
        let seen = self.turn.get();
        if let Some(kept) = self.shadows.borrow_mut().get_mut(&key) {
            kept.seen = seen;
            return kept.what.clone();
        }
        let pad = (blur * 1.5).ceil() as usize;
        let (iw, ih) = (w as usize + 2 * pad, h as usize + 2 * pad);
        let r = round.min(w as f32 / 2.0).min(h as f32 / 2.0);
        let mut mask = vec![0f32; iw * ih];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (dx, dy) = ((r - px).max(px - (w as f32 - r)).max(0.0), (r - py).max(py - (h as f32 - r)).max(0.0));
                mask[(y + pad) * iw + x + pad] = if dx > 0.0 && dy > 0.0 { (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            }
        }
        let half = kernel(blur / 2.0);
        let soft = |from: &[f32], w: usize, h: usize| {
            let mut to = vec![0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let at = |i: isize| if i < 0 || i as usize >= w { 0.0 } else { from[y * w + i as usize] };
                    to[x * h + y] = half.iter().enumerate().map(|(i, k)| if i == 0 { at(x as isize) * k } else { (at(x as isize - i as isize) + at(x as isize + i as isize)) * k }).sum();
                }
            }
            to
        };
        let done = soft(&soft(&mask, iw, ih), ih, iw);
        let data = done.iter().flat_map(|m| {
            let a = m * color.a;
            [color.b * a, color.g * a, color.r * a, a].map(|v| (v * 255.0 + 0.5) as u8)
        }).collect();
        let picture = Picture::new(iw as u32, ih as u32, data);
        self.shadows.borrow_mut().insert(key, Kept { what: picture.clone(), seen });
        picture
    }

    /// Maluje polecenia. `base` prowadzi z ich współrzędnych do pikseli, a `scale` mówi, ile pikseli ma jeden logiczny.
    pub fn paint(&self, dc: &ID2D1DeviceContext, base: Mat, scale: f32, cmds: &[Cmd], wall: Option<&Wall>) -> Result<()> {
        unsafe {
            dc.SetDpi(96.0, 96.0);
            dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.SetTransform(&matrix(&base));
            let mut stack: Vec<(Mat, Option<bool>)> = vec![(base, None)]; // drugie: czym zdjąć przycięcie (true to warstwa)
            for cmd in cmds {
                match cmd {
                    Cmd::Push { mat, clip, opacity, mask } => {
                        let now = mat.then(&stack.last().unwrap().0);
                        dc.SetTransform(&matrix(&now));
                        let straight = now.b == 0.0 && now.c == 0.0;
                        let pop = match clip {
                            Some((r, round)) if *opacity >= 1.0 && *round <= 0.0 && straight && mask.is_none() => {
                                dc.PushAxisAlignedClip(&rect_f(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                                Some(false)
                            }
                            None if *opacity >= 1.0 && mask.is_none() => None,
                            _ => {
                                let shape = match clip {
                                    Some((r, round)) => Some(self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rect_f(r), radiusX: *round, radiusY: *round })?.cast::<ID2D1Geometry>()?),
                                    None => None,
                                };
                                let veil = match mask {
                                    Some(paint) => Some(self.brush(dc, paint, wall)?),
                                    None => None,
                                };
                                let far = 1e6;
                                let look = D2D1_LAYER_PARAMETERS1 {
                                    contentBounds: clip.map_or(D2D_RECT_F { left: -far, top: -far, right: far, bottom: far }, |(r, _)| rect_f(&r)),
                                    geometricMask: std::mem::ManuallyDrop::new(shape),
                                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                    maskTransform: matrix(&Mat::ID),
                                    opacity: *opacity,
                                    opacityBrush: std::mem::ManuallyDrop::new(veil),
                                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                                };
                                dc.PushLayer(&look, None);
                                drop(std::mem::ManuallyDrop::into_inner(look.geometricMask));
                                drop(std::mem::ManuallyDrop::into_inner(look.opacityBrush));
                                Some(true)
                            }
                        };
                        stack.push((now, pop));
                    }
                    Cmd::Pop => {
                        if stack.len() < 2 {
                            continue;
                        }
                        match stack.pop().unwrap().1 {
                            Some(true) => dc.PopLayer(),
                            Some(false) => dc.PopAxisAlignedClip(),
                            None => {}
                        }
                        dc.SetTransform(&matrix(&stack.last().unwrap().0));
                    }
                    Cmd::Fill(shape, paint) => {
                        self.fill(dc, shape, &self.brush(dc, paint, wall)?)?;
                        if let (Paint::Glass { tint, .. }, true) = (paint, wall.is_some()) {
                            self.fill(dc, shape, &self.brush(dc, &Paint::Solid(*tint), None)?)?;
                        }
                    }
                    Cmd::Line(shape, paint, pen) => {
                        let brush = self.brush(dc, paint, wall)?;
                        let dashed;
                        let style = match pen.dash {
                            Some((on, off)) => {
                                let cap = if pen.square { D2D1_CAP_STYLE_FLAT } else { D2D1_CAP_STYLE_ROUND };
                                let look = D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 4.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0.0 };
                                dashed = self.factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&look, Some(&[on / pen.width, off / pen.width]))?;
                                &dashed
                            }
                            None if pen.square => &self.square,
                            None => &self.round,
                        };
                        match shape {
                            Shape::Box(r, q) if q.iter().all(|v| *v == q[0]) => dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect_f(r), radiusX: q[0], radiusY: q[0] }, &brush, pen.width, style),
                            Shape::Box(r, q) => dc.DrawGeometry(&self.path(&corners(*r, *q))?, &brush, pen.width, style),
                            Shape::Oval(r) => dc.DrawEllipse(&oval(r), &brush, pen.width, style),
                            Shape::Path(path, m) => {
                                dc.SetTransform(&matrix(&m.then(&stack.last().unwrap().0)));
                                // Grubość jest w pikselach okna, a nie rysunku.
                                let k = (m.a * m.d - m.b * m.c).abs().sqrt().max(1e-4);
                                dc.DrawGeometry(&self.path(path)?, &brush, pen.width / k, style);
                                dc.SetTransform(&matrix(&stack.last().unwrap().0));
                            }
                        }
                    }
                    Cmd::Text(block, at, color) => {
                        for (back, own) in &block.backs {
                            let own = dc.CreateSolidColorBrush(&color_f(own.fade(color.a.max(0.0))), None)?;
                            dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect_f(&back.shift(at.x, at.y)), radiusX: Block::ROUND, radiusY: Block::ROUND }, &own);
                        }
                        let brush = dc.CreateSolidColorBrush(&color_f(*color), None)?;
                        for run in &block.runs {
                            if let Some(own) = run.color {
                                let own = dc.CreateSolidColorBrush(&color_f(own.fade(color.a.max(0.0))), None)?;
                                block.layout.SetDrawingEffect(&own, windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_RANGE { startPosition: run.from, length: run.len })?;
                            }
                        }
                        dc.DrawTextLayout(vec2(*at), &block.layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    }
                    Cmd::Picture { picture, to, round, opacity, cover } => {
                        let bitmap = self.bitmap(dc, picture)?;
                        let (pw, ph) = (picture.w as f32, picture.h as f32);
                        let (kx, ky) = (to.w / pw, to.h / ph);
                        let k = if *cover { kx.max(ky) } else { kx.min(ky) };
                        let whole = rect(to.x + (to.w - pw * k) / 2.0, to.y + (to.h - ph * k) / 2.0, pw * k, ph * k);
                        let seen = if *cover { *to } else { whole };
                        if *round <= 0.0 {
                            let from = rect((seen.x - whole.x) / k, (seen.y - whole.y) / k, seen.w / k, seen.h / k);
                            dc.DrawBitmap(&bitmap, Some(&rect_f(&seen)), *opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&rect_f(&from)), None);
                        } else {
                            let look = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
                            let place = D2D1_BRUSH_PROPERTIES { opacity: *opacity, transform: matrix(&Mat::scale(k, k).then(&Mat::shift(whole.x, whole.y))) };
                            let brush = dc.CreateBitmapBrush(&bitmap, Some(&look), Some(&place))?;
                            dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect_f(&seen), radiusX: *round, radiusY: *round }, &brush);
                        }
                    }
                    Cmd::Shadow { rect: r, round, blur, color } => {
                        let (blur, round) = (blur * scale, round * scale);
                        let corner = (round + blur * 1.5).ceil();
                        let small = |side: f32| (side * scale).round().max(1.0).min(2.0 * corner + 1.0) as u32;
                        let picture = self.shadow(small(r.w), small(r.h), round, blur, *color);
                        let bitmap = self.bitmap(dc, &picture)?;
                        let pad = (blur * 1.5).ceil();
                        let to = r.grow(pad / scale);
                        // Rogi zostają, jakie są, a rozciąga się tylko środek.
                        let cuts = |from: u32, at: f32, size: f32| {
                            let edge = ((from as f32 - 1.0) / 2.0).floor();
                            let slim = edge / scale;
                            [(0.0, edge, at, slim), (edge, from as f32 - 2.0 * edge, at + slim, size - 2.0 * slim), (from as f32 - edge, edge, at + size - slim, slim)]
                        };
                        for (sy, sh, y, h) in cuts(picture.h, to.y, to.h) {
                            for (sx, sw, x, w) in cuts(picture.w, to.x, to.w) {
                                if w > 0.0 && h > 0.0 {
                                    dc.DrawBitmap(&bitmap, Some(&rect_f(&rect(x, y, w, h))), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&rect_f(&rect(sx, sy, sw, sh))), None);
                                }
                            }
                        }
                    }
                }
            }
            for (_, pop) in stack.into_iter().rev() {
                match pop {
                    Some(true) => dc.PopLayer(),
                    Some(false) => dc.PopAxisAlignedClip(),
                    None => {}
                }
            }
            Ok(())
        }
    }

    fn fill(&self, dc: &ID2D1DeviceContext, shape: &Shape, brush: &ID2D1Brush) -> Result<()> {
        unsafe {
            match shape {
                Shape::Box(r, q) if *q == [0.0; 4] => dc.FillRectangle(&rect_f(r), brush),
                Shape::Box(r, q) if q.iter().all(|v| *v == q[0]) => {
                    let round = q[0].min(r.w / 2.0).min(r.h / 2.0);
                    dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect_f(r), radiusX: round, radiusY: round }, brush);
                }
                Shape::Box(r, q) => dc.FillGeometry(&self.path(&corners(*r, *q))?, brush, None),
                Shape::Oval(r) => dc.FillEllipse(&oval(r), brush),
                Shape::Path(path, m) => {
                    let mut old = Matrix3x2::default();
                    dc.GetTransform(&mut old);
                    let was = Mat { a: old.M11, b: old.M12, c: old.M21, d: old.M22, x: old.M31, y: old.M32 };
                    dc.SetTransform(&matrix(&m.then(&was)));
                    // Pędzel zostaje we współrzędnych okna, choć rysunek ma swoje.
                    let mut own = Matrix3x2::default();
                    brush.GetTransform(&mut own);
                    if let Some(back) = m.back() {
                        let b = Mat { a: own.M11, b: own.M12, c: own.M21, d: own.M22, x: own.M31, y: own.M32 };
                        brush.SetTransform(&matrix(&b.then(&back)));
                    }
                    dc.FillGeometry(&self.path(path)?, brush, None);
                    brush.SetTransform(&own);
                    dc.SetTransform(&old);
                }
            }
        }
        Ok(())
    }

    fn brush(&self, dc: &ID2D1DeviceContext, paint: &Paint, wall: Option<&Wall>) -> Result<ID2D1Brush> {
        let stops = |list: &[(f32, Color)]| unsafe {
            let list: Vec<D2D1_GRADIENT_STOP> = list.iter().map(|(at, color)| D2D1_GRADIENT_STOP { position: *at, color: color_f(*color) }).collect();
            dc.CreateGradientStopCollection(&list, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)
        };
        unsafe {
            match (paint, wall) {
                (Paint::Glass { at, .. }, Some(wall)) => {
                    let bitmap = self.bitmap(dc, &wall.picture)?;
                    let look = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
                    let place = Mat::scale(wall.screen.w / wall.picture.w as f32, wall.screen.h / wall.picture.h as f32).then(&Mat::shift(-at.x, -at.y));
                    dc.CreateBitmapBrush(&bitmap, Some(&look), Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: matrix(&place) }))?.cast()
                }
                // Bez tapety szkło ma swój kolor i nalot niczego by w nim nie zmienił.
                (Paint::Glass { solid, .. }, None) | (Paint::Solid(solid), _) => dc.CreateSolidColorBrush(&color_f(*solid), None)?.cast(),
                (Paint::Linear { from, to, stops: list }, _) => {
                    dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: vec2(*from), endPoint: vec2(*to) }, None, &stops(list)?)?.cast()
                }
                (Paint::Radial { at, r, stops: list }, _) => {
                    let look = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: vec2(*at), gradientOriginOffset: vec2(pt(0.0, 0.0)), radiusX: r.w, radiusY: r.h };
                    dc.CreateRadialGradientBrush(&look, None, &stops(list)?)?.cast()
                }
            }
        }
    }

    /// Maluje na obrazku zamiast na ekranie.
    pub fn picture(&self, size: Size, scale: f32, cmds: &[Cmd], wall: Option<&Wall>) -> Result<Picture> {
        let (w, h) = ((size.w * scale).round().max(1.0) as u32, (size.h * scale).round().max(1.0) as u32);
        self.drawn(w, h, |dc| self.paint(dc, Mat::scale(scale, scale), scale, cmds, wall))
    }

    /// Rysunek z pliku SVG w kwadracie o tym boku, cały i na środku. Umie tyle co Direct2D, więc bez napisów i filtrów.
    pub fn vector(&self, bytes: &[u8], side: u32) -> Option<Picture> {
        let whole = fitted(std::str::from_utf8(bytes).ok()?.trim_start_matches('\u{feff}'))?;
        let draw = |dc: &ID2D1DeviceContext| unsafe {
            let dc: ID2D1DeviceContext5 = dc.cast()?;
            let stream = SHCreateMemStream(Some(whole.as_bytes())).ok_or_else(Error::from_win32)?;
            let drawing = dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: side as f32, height: side as f32 })?;
            dc.DrawSvgDocument(&drawing);
            Ok(())
        };
        self.drawn(side, side, draw).ok()
    }

    fn drawn(&self, w: u32, h: u32, paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<Picture> {
        unsafe {
            let dc = self.device.borrow().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let mut look = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let area = D2D_SIZE_U { width: w, height: h };
            let target = dc.CreateBitmap(area, None, 0, &look)?;
            look.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let read = dc.CreateBitmap(area, None, 0, &look)?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let done = paint(&dc);
            dc.EndDraw(None, None)?;
            done?;
            read.CopyFromBitmap(None, &target, None)?;
            let map = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut data = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                data.extend_from_slice(std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), w as usize * 4));
            }
            read.Unmap()?;
            Ok(Picture::new(w, h, data))
        }
    }
}

/// Ten sam SVG bez własnej wielkości, więc wypełnia miejsce, które dostanie. Bez `viewBox` jego polem jest ta wielkość.
fn fitted(svg: &str) -> Option<String> {
    let from = svg.find("<svg")? + 4;
    let to = from + svg[from..].find('>')?;
    let (mut head, mut size, mut boxed) = (String::new(), [None; 2], false);
    let mut rest = &svg[from..to];
    while let Some(at) = rest.find('=') {
        let name = rest[..at].trim();
        let value = rest[at + 1..].trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let end = value[1..].find(quote)? + 1;
        let said = &value[1..end];
        match name {
            "width" => size[0] = said.trim_end_matches(|c: char| c.is_alphabetic()).trim().parse::<f32>().ok(),
            "height" => size[1] = said.trim_end_matches(|c: char| c.is_alphabetic()).trim().parse::<f32>().ok(),
            _ => {
                boxed |= name == "viewBox";
                head.push_str(&format!(" {name}={quote}{said}{quote}"));
            }
        }
        rest = &value[end + 1..];
    }
    if let ([Some(w), Some(h)], false) = (size, boxed) {
        head.push_str(&format!(" viewBox=\"0 0 {w} {h}\""));
    }
    Some(format!("{}{head}{}{}", &svg[..from], rest.trim(), &svg[to..]))
}

fn oval(r: &Rect) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: vec2(r.center()), radiusX: r.w / 2.0, radiusY: r.h / 2.0 }
}

/// Prostokąt, którego każdy róg ma swój promień.
pub fn corners(r: Rect, q: [f32; 4]) -> Path {
    let most = r.w.min(r.h).max(0.0) / 2.0;
    let [a, b, c, d] = q.map(|v| v.clamp(0.0, most));
    const K: f32 = 1.0 - 0.552_284_8;
    let (x, y, right, bottom) = (r.x, r.y, r.right(), r.bottom());
    Path::new(vec![
        Seg::Move(pt(x + a, y)),
        Seg::Line(pt(right - b, y)),
        Seg::Curve(pt(right - b * K, y), pt(right, y + b * K), pt(right, y + b)),
        Seg::Line(pt(right, bottom - c)),
        Seg::Curve(pt(right, bottom - c * K), pt(right - c * K, bottom), pt(right - c, bottom)),
        Seg::Line(pt(x + d, bottom)),
        Seg::Curve(pt(x + d * K, bottom), pt(x, bottom - d * K), pt(x, bottom - d)),
        Seg::Line(pt(x, y + a)),
        Seg::Curve(pt(x, y + a * K), pt(x + a * K, y), pt(x + a, y)),
        Seg::Close,
    ])
}

#[allow(dead_code)]
const _: GUID = GUID_WICPixelFormat32bppPBGRA;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{black, rgb, white, CLEAR};

    fn draw(cmds: &[Cmd]) -> Picture {
        Gfx::new().unwrap().picture(Size { w: 40.0, h: 40.0 }, 1.0, cmds, None).unwrap()
    }
    fn at(p: &Picture, x: usize, y: usize) -> [u8; 4] {
        p.data[(y * p.w as usize + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn a_vector_drawing_fills_the_square_it_is_given() {
        let gfx = Gfx::new().unwrap();
        let body = r##"<rect width="20" height="10" fill="#ff0000"/></svg>"##;
        for head in [r#"<svg xmlns="http://www.w3.org/2000/svg" width="20px" height='10'>"#, r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10" width="200">"#] {
            let shot = gfx.vector(format!("{head}{body}").as_bytes(), 40).unwrap();
            let pixel = |x: usize, y: usize| shot.data[4 * (y * 40 + x)..][..4].to_vec();
            assert_eq!((pixel(1, 20), pixel(38, 20), pixel(20, 5)[3]), (vec![0, 0, 255, 255], vec![0, 0, 255, 255], 0), "{head}");
        }
        assert!(gfx.vector(b"<html></html>", 40).is_none() && gfx.vector(b"<svg <", 40).is_none());
    }

    #[test]
    fn fills_clips_and_fades() {
        let red = Paint::from(rgb(0xff0000));
        let p = draw(&[
            Cmd::Push { mat: Mat::ID, clip: Some((rect(0.0, 0.0, 20.0, 40.0), 0.0)), opacity: 1.0, mask: None },
            Cmd::Fill(Shape::Box(rect(0.0, 0.0, 40.0, 10.0), [0.0; 4]), red.clone()),
            Cmd::Pop,
            Cmd::Push { mat: Mat::shift(0.0, 20.0), clip: None, opacity: 0.5, mask: None },
            Cmd::Fill(Shape::Box(rect(0.0, 0.0, 40.0, 10.0), [0.0; 4]), red),
            Cmd::Pop,
        ]);
        assert_eq!((at(&p, 5, 5), at(&p, 25, 5), at(&p, 5, 15)), ([0, 0, 255, 255], [0; 4], [0; 4]));
        let half = at(&p, 5, 25);
        assert!(half[3].abs_diff(128) <= 1 && half[2] == half[3], "{half:?}");
    }

    #[test]
    fn a_shadow_is_soft_and_stretches_without_seams() {
        let p = draw(&[Cmd::Shadow { rect: rect(10.0, 10.0, 20.0, 20.0), round: 4.0, blur: 6.0, color: black(1.0) }]);
        let row: Vec<u8> = (0..40).map(|x| at(&p, x, 20)[3]).collect();
        assert!(row[20] > 240 && row[0] == 0 && row[10] > 90 && row[10] < 165, "{row:?}");
        assert!(row[..20].windows(2).all(|w| w[0] <= w[1]), "bez schodków: {row:?}");
    }

    #[test]
    fn a_mask_makes_a_hole() {
        let hole = Paint::Radial { at: pt(20.0, 20.0), r: Size { w: 10.0, h: 10.0 }, stops: vec![(0.0, CLEAR), (0.9, CLEAR), (1.0, white(1.0))] };
        let p = draw(&[Cmd::Push { mat: Mat::ID, clip: None, opacity: 1.0, mask: Some(hole) }, Cmd::Fill(Shape::Box(rect(0.0, 0.0, 40.0, 40.0), [0.0; 4]), white(1.0).into()), Cmd::Pop]);
        assert_eq!((at(&p, 20, 20)[3], at(&p, 2, 2)[3]), (0, 255));
    }

    #[test]
    fn glass_shows_the_part_of_the_wallpaper_that_lies_behind_it() {
        let mut data = [200u8, 0, 0, 255].repeat(48 * 27);
        for y in 0..27 {
            data[y * 48 * 4..][..24 * 4].copy_from_slice(&[0u8, 0, 200, 255].repeat(24));
        }
        let wall = Wall { picture: Picture::new(48, 27, data), screen: Size { w: 480.0, h: 270.0 } };
        let glass = |x: f32| Cmd::Fill(Shape::Box(rect(0.0, 0.0, 40.0, 40.0), [0.0; 4]), Paint::Glass { at: pt(x, 0.0), tint: black(0.5), solid: white(1.0) });
        let gfx = Gfx::new().unwrap();
        let see = |x: f32, wall: Option<&Wall>| at(&gfx.picture(Size { w: 40.0, h: 40.0 }, 1.0, &[glass(x)], wall).unwrap(), 20, 20);
        let (left, right) = (see(10.0, Some(&wall)), see(400.0, Some(&wall)));
        assert!(left[2].abs_diff(100) <= 1 && left[0] == 0 && right[0].abs_diff(100) <= 1 && right[2] == 0, "{left:?} {right:?}");
        assert_eq!(see(10.0, None), [255; 4], "bez tapety zostaje kolor szkła");
    }

    #[test]
    fn the_extent_follows_turns_and_clips() {
        let line = Cmd::Fill(Shape::Box(rect(0.0, 0.0, 10.0, 2.0), [0.0; 4]), white(1.0).into());
        let turned = extent(&[Cmd::Push { mat: Mat::turn(90.0), clip: None, opacity: 1.0, mask: None }, line.clone(), Cmd::Pop]);
        assert!((turned.x + 2.0).abs() < 1e-3 && (turned.h - 10.0).abs() < 1e-3, "{turned:?}");
        assert_eq!(extent(&[Cmd::Push { mat: Mat::ID, clip: Some((rect(4.0, 0.0, 3.0, 9.0), 0.0)), opacity: 1.0, mask: None }, line]), rect(4.0, 0.0, 3.0, 2.0));
    }

    #[test]
    fn a_brief_picture_stretches_smoothly_and_is_not_kept() {
        let small = Picture::brief(2, 1, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let gfx = Gfx::new().unwrap();
        let cmds = [
            Cmd::Push { mat: Mat::scale(20.0, 40.0), clip: None, opacity: 1.0, mask: None },
            Cmd::Picture { picture: small.clone(), to: rect(0.0, 0.0, 2.0, 1.0), round: 0.0, opacity: 1.0, cover: false },
            Cmd::Pop,
        ];
        let p = gfx.picture(Size { w: 40.0, h: 40.0 }, 1.0, &cmds, None).unwrap();
        let row: Vec<u8> = (0..40).map(|x| at(&p, x, 39)[0]).collect();
        assert!(row[0] < 8 && row[39] > 247 && row.windows(2).all(|w| w[0] <= w[1] && w[1] - w[0] < 30), "{row:?}");
        assert!(gfx.pictures.borrow().is_empty());
        assert_ne!(small, Picture::brief(2, 1, vec![0; 8]), "każda klatka to nowy obrazek");
    }

    #[test]
    fn pictures_survive_a_trip_through_png() {
        let p = Picture::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 200, 0, 128]);
        assert_eq!(&p.data[..], [0, 0, 255, 255, 0, 100, 0, 128]);
        let back = Picture::decode(&p.png(), 64).unwrap();
        assert_eq!((back.w, back.h, &back.data[..4]), (2, 1, &[0u8, 0, 255, 255][..]));
        let small = Picture::decode(&Picture::new(100, 50, vec![255; 20000]).png(), 10).unwrap();
        assert_eq!((small.w, small.h), (10, 5));
        assert!(Picture::decode(b"to nie obrazek", 10).is_none());
    }
}
