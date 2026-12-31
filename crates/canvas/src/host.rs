//! Prawdziwe okna. Wszystkie żyją w jednym wątku, który śpi, dopóki nic się nie dzieje. Okno nie ma własnego obrazu w pamięci
//! systemu: jego warstwy składa DirectComposition, więc ruch i znikanie nie wymagają malowania.
//!
//! Procedura okna tylko odkłada zdarzenia, a obsługuje je pętla. Windows woła ją czasem w środku naszej własnej pracy, na przykład
//! przy zmianie rozmiaru, i wtedy nie wolno ruszać tego, na czym właśnie pracujemy.

use crate::{
    geom::{pt, Mat, Point, Rect, Size},
    gfx::{extent, Cmd, Gfx},
    node::{Cursor, Id, Role},
    scene::Sheet,
    drop,
    ime,
    stage::{Button, Cx, Deed, Drop, Effect, Item, Key, Mods, Order, Pointer, Stage, View},
    uia,
    wall::Wall,
};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{mpsc, Arc, Mutex},
    time::Instant,
};
use windows::{
    core::{w, Interface, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::D2D_RECT_F, ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_ALIASED},
            DirectComposition::*,
            Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM},
            Dwm::DwmExtendFrameIntoClientArea,
            Gdi::{ClientToScreen, CreateRectRgn, GetMonitorInfoW, MonitorFromWindow, ScreenToClient, SetWindowRgn, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        System::{
            Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
            Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING},
            RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
            SystemServices::GUID_SESSION_DISPLAY_STATUS,
            Threading::{CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS},
        },
        UI::{
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_CONTROL, VK_F4, VK_MENU, VK_SHIFT, VK_SPACE},
            WindowsAndMessaging::*,
        },
    },
};
use windows_numerics::Matrix3x2;

/// Najkrótszy odstęp między klatkami w milisekundach. Szybszych i tak nie widać, a na monitorze 280 Hz kosztowałyby dwa razy tyle.
const PACE: f64 = 1000.0 / 144.0;
const WAKE: u32 = WM_APP + 1;

type Job = Box<dyn FnOnce(&mut Host) + Send>;

/// Pilot do wątku okien; można go mieć w dowolnym wątku.
#[derive(Clone)]
pub struct Remote {
    window: isize,
    jobs: Arc<Mutex<VecDeque<Job>>>,
}

impl Remote {
    /// Zleca pracę i nie czeka.
    pub fn post(&self, job: impl FnOnce(&mut Host) + Send + 'static) {
        self.jobs.lock().unwrap().push_back(Box::new(job));
        let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), WAKE, WPARAM(0), LPARAM(0)) };
    }
    /// Zleca pracę i czeka na wynik. Nie wolno z wątku okien ani wtedy, gdy ten czeka na pytającego.
    pub fn ask<R: Send + 'static>(&self, job: impl FnOnce(&mut Host) -> R + Send + 'static) -> Option<R> {
        let (tell, hear) = mpsc::channel();
        self.post(move |host| {
            let _ = tell.send(job(host));
        });
        hear.recv().ok()
    }
}

/// Jakie okno zrobić. Położenie jest w pikselach ekranu.
#[derive(Clone, Debug)]
pub struct Spec {
    pub label: String,
    pub title: String,
    pub place: RECT,
    /// Nad innymi oknami.
    pub top: bool,
    /// Nigdy nie zabiera klawiatury.
    pub quiet: bool,
    /// Przepuszcza wskaźnik.
    pub ghost: bool,
    /// Zwykłe okno programu: ma ikonę na pasku zadań, da się je przesuwać i rozciągać, byle nie było mniejsze niż to.
    pub app: Option<Size>,
    /// Przyjmuje pliki przeciągane z innych programów (`View::drop`).
    pub drops: bool,
}

impl Spec {
    /// Okno paska, dymka i okienka: bez ramki, zawsze na wierzchu, nigdy na pasku zadań.
    pub fn overlay(label: &str, title: &str, place: RECT) -> Self {
        Spec { label: label.into(), title: title.into(), place, top: true, quiet: true, ghost: false, app: None, drops: false }
    }
}

/// Tyle od brzegu zwykłego okna i od jego rogu można je złapać i rozciągnąć.
const EDGE: f32 = 6.0;
const CORNER: f32 = 14.0;

enum Event {
    Pointer(What, i32, i32),
    Wheel(i32, i32, i32),
    /// To samo w bok.
    Across(i32, i32, i32),
    Leave,
    Lost,
    /// Klawisz, to, co było z nim trzymane, i czy Windows go tylko powtarza.
    Key(u16, Mods, bool),
    Char(u16),
    /// Tekst zatwierdzony w IME i układany dopiero, z miejscem kursora.
    Said(String),
    Compose(String, u32),
    /// Prośba czytnika ekranu.
    Deed(u64, Deed),
    Sized,
    Focus(bool),
    Shown(bool),
    Gone,
    Close,
    /// Człowiek zmienił coś w ustawieniach Windows.
    Setting,
}

enum What {
    Move,
    Down(Button),
    Up(Button),
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    /// Osobno, bo wiadomość o ekranie może przyjść w środku naszej pracy z oknami, a zgubiona zostawiłaby je nieruchome.
    static DARK: Cell<Dark> = const { Cell::new(Dark { off: false, locked: false }) };
    static EVENTS: RefCell<VecDeque<(isize, Event)>> = const { RefCell::new(VecDeque::new()) };
    static CURSORS: RefCell<HashMap<isize, Cursor>> = RefCell::default();
    /// Okna, w których ktoś teraz pisze: tylko one same rysują układany tekst.
    static WRITING: RefCell<HashSet<isize>> = RefCell::default();
    /// Zwykłe okna i najmniejszy rozmiar każdego z nich.
    static APPS: RefCell<HashMap<isize, Size>> = RefCell::default();
    /// Okno jest właśnie przesuwane albo rozciągane i pętla należy do Windows.
    static MODAL: Cell<bool> = const { Cell::new(false) };
    /// Ile prac z `defer` właśnie trwa.
    static BEATS: Cell<u32> = const { Cell::new(0) };
}

/// Widok z zatartym typem.
trait Pane {
    fn frame(&mut self, now: f64);
    fn due(&self) -> Option<f64>;
    fn root(&self) -> &Sheet;
    fn cx(&mut self) -> &mut Cx;
    fn any(&mut self) -> &mut dyn Any;
    fn pointer(&mut self, what: Pointer, now: f64);
    fn key(&mut self, key: Key, now: f64) -> bool;
    fn focus(&mut self, has: bool, now: f64);
    fn watched(&mut self, on: bool, now: f64);
    fn compose(&mut self, text: String, caret: u32, now: f64) -> bool;
    fn hidden(&self) -> bool;
    fn gripped(&self, p: Point) -> bool;
    fn carry(&mut self, drop: &Drop, now: f64) -> Effect;
    fn items(&self) -> Vec<Item>;
    fn focus_key(&self) -> Option<u64>;
    fn key_at(&self, p: Point) -> Option<u64>;
    fn act(&mut self, key: u64, deed: Deed, now: f64) -> bool;
    fn cursor(&self) -> Cursor;
    fn roles(&self) -> Vec<(Option<Id>, Role, String, Option<String>, Rect)>;
    fn press(&mut self, id: Id, now: f64) -> bool;
}

impl<V: View> Pane for Stage<V> {
    fn frame(&mut self, now: f64) {
        Stage::frame(self, now)
    }
    fn due(&self) -> Option<f64> {
        Stage::due(self)
    }
    fn root(&self) -> &Sheet {
        &self.root
    }
    fn cx(&mut self) -> &mut Cx {
        &mut self.cx
    }
    fn any(&mut self) -> &mut dyn Any {
        self
    }
    fn pointer(&mut self, what: Pointer, now: f64) {
        Stage::pointer(self, what, now)
    }
    fn key(&mut self, key: Key, now: f64) -> bool {
        Stage::key(self, key, now)
    }
    fn focus(&mut self, has: bool, now: f64) {
        Stage::focus(self, has, now)
    }
    fn watched(&mut self, on: bool, now: f64) {
        Stage::watched(self, on, now)
    }
    fn compose(&mut self, text: String, caret: u32, now: f64) -> bool {
        Stage::compose(self, text, caret, now)
    }
    fn hidden(&self) -> bool {
        Stage::hidden(self)
    }
    fn gripped(&self, p: Point) -> bool {
        Stage::gripped(self, p)
    }
    fn carry(&mut self, drop: &Drop, now: f64) -> Effect {
        Stage::carry(self, drop, now)
    }
    fn items(&self) -> Vec<Item> {
        Stage::items(self)
    }
    fn focus_key(&self) -> Option<u64> {
        Stage::focus_key(self)
    }
    fn key_at(&self, p: Point) -> Option<u64> {
        Stage::key_at(self, p)
    }
    fn act(&mut self, key: u64, deed: Deed, now: f64) -> bool {
        Stage::act(self, key, deed, now)
    }
    fn cursor(&self) -> Cursor {
        Stage::cursor(self)
    }
    fn roles(&self) -> Vec<(Option<Id>, Role, String, Option<String>, Rect)> {
        Stage::roles(self).map(|(id, role, name, value, place)| (id, role, name.to_owned(), value.map(str::to_owned), place)).collect()
    }
    fn press(&mut self, id: Id, now: f64) -> bool {
        Stage::press(self, id, now)
    }
}

/* ---- obraz okna ---- */

/// Warstwa na ekranie: to, co już pokazaliśmy, i wizual z jej obrazem.
struct Skin {
    id: Id,
    /// Przycina; jest zawsze, bo przycięcie może przyjść i odejść.
    outer: IDCompositionVisual2,
    /// Przesuwa i przygasza; w nim leży obraz, a nad nim warstwy dzieci.
    inner: IDCompositionVisual2,
    image: IDCompositionVisual2,
    surface: Option<(IDCompositionSurface, u32, u32)>,
    /// Lewy górny róg obrazu we współrzędnych warstwy, w pikselach obrazu.
    spot: (i32, i32),
    mat: Option<Mat>,
    opacity: f32,
    clip: Option<(Rect, f32)>,
    raster: f32,
    cmds: Vec<Cmd>,
    kids: Vec<Skin>,
}

/// Ile pracy kosztowały klatki; do pomiarów.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    pub frames: u64,
    pub paints: u64,
    pub pixels: u64,
    /// Milisekundy pracy nad klatkami razem z malowaniem.
    pub ms: f64,
}

struct Painter<'a> {
    gfx: &'a Gfx,
    device: &'a IDCompositionDesktopDevice,
    wall: Option<&'a Wall>,
    scale: f32,
    spent: &'a mut Spent,
}

impl Skin {
    fn new(device: &IDCompositionDesktopDevice, id: Id) -> Result<Self> {
        unsafe {
            let (outer, inner, image) = (device.CreateVisual()?, device.CreateVisual()?, device.CreateVisual()?);
            outer.AddVisual(&inner, true, None)?;
            inner.AddVisual(&image, true, None)?;
            inner.SetOpacityMode(DCOMPOSITION_OPACITY_MODE_LAYER)?;
            // Krawędzie obrazu są przezroczyste albo leżą na pikselach, więc wygładzanie robi tylko obrócone.
            outer.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            image.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            Ok(Skin { id, outer, inner, image, surface: None, spot: (0, 0), mat: None, opacity: 1.0, clip: None, raster: 0.0, cmds: Vec::new(), kids: Vec::new() })
        }
    }

    fn dress(&mut self, sheet: &Sheet, p: &mut Painter) -> Result<()> {
        let s = p.scale;
        unsafe {
            if self.mat != Some(sheet.mat) {
                let m = &sheet.mat;
                self.inner.SetTransform2(&Matrix3x2 { M11: m.a, M12: m.b, M21: m.c, M22: m.d, M31: m.x * s, M32: m.y * s })?;
                self.mat = Some(sheet.mat);
            }
            if self.opacity != sheet.opacity {
                self.inner.cast::<IDCompositionVisual3>()?.SetOpacity2(sheet.opacity)?;
                self.opacity = sheet.opacity;
            }
            if self.clip != sheet.clip {
                match sheet.clip {
                    Some((r, round)) => {
                        let clip = p.device.CreateRectangleClip()?;
                        clip.SetLeft2(r.x * s)?;
                        clip.SetTop2(r.y * s)?;
                        clip.SetRight2(r.right() * s)?;
                        clip.SetBottom2(r.bottom() * s)?;
                        let q = round * s;
                        clip.SetTopLeftRadiusX2(q)?;
                        clip.SetTopLeftRadiusY2(q)?;
                        clip.SetTopRightRadiusX2(q)?;
                        clip.SetTopRightRadiusY2(q)?;
                        clip.SetBottomLeftRadiusX2(q)?;
                        clip.SetBottomLeftRadiusY2(q)?;
                        clip.SetBottomRightRadiusX2(q)?;
                        clip.SetBottomRightRadiusY2(q)?;
                        self.outer.SetClip(&clip)?;
                    }
                    None => self.outer.SetClip(None)?,
                }
                self.clip = sheet.clip;
            }
        }
        if sheet.opacity <= 0.0 {
            return Ok(()); // i tak jej nie widać, a obraz może się jeszcze przydać
        }
        let raster = s * sheet.sharp;
        if self.raster != raster || self.cmds != sheet.cmds {
            self.paint(sheet, raster, p)?;
            self.raster = raster;
            self.cmds.clone_from(&sheet.cmds);
        }
        self.match_kids(&sheet.kids, p)
    }

    fn match_kids(&mut self, sheets: &[Sheet], p: &mut Painter) -> Result<()> {
        let same = self.kids.len() == sheets.len() && self.kids.iter().zip(sheets).all(|(kid, sheet)| kid.id == sheet.id);
        if !same {
            let mut old: Vec<Option<Skin>> = std::mem::take(&mut self.kids).into_iter().map(Some).collect();
            unsafe {
                self.inner.RemoveAllVisuals()?;
                self.inner.AddVisual(&self.image, true, None)?;
            }
            let mut below = self.image.clone();
            for sheet in sheets {
                let kid = match old.iter_mut().find(|kid| kid.as_ref().is_some_and(|kid| kid.id == sheet.id)).and_then(Option::take) {
                    Some(kid) => kid,
                    None => Skin::new(p.device, sheet.id)?,
                };
                unsafe { self.inner.AddVisual(&kid.outer, true, &below)? };
                below = kid.outer.clone();
                self.kids.push(kid);
            }
        }
        self.kids.iter_mut().zip(sheets).try_for_each(|(kid, sheet)| kid.dress(sheet, p))
    }

    fn paint(&mut self, sheet: &Sheet, raster: f32, p: &mut Painter) -> Result<()> {
        let area = extent(&sheet.cmds);
        unsafe {
            if area.is_empty() {
                self.image.SetContent(None)?;
                self.surface = None;
                return Ok(());
            }
            let (left, top) = ((area.x * raster).floor() as i32 - 1, (area.y * raster).floor() as i32 - 1);
            let (w, h) = (((area.right() * raster).ceil() as i32 + 1 - left) as u32, ((area.bottom() * raster).ceil() as i32 + 1 - top) as u32);
            // Trochę za duży obraz zostaje: przy rosnącym elemencie nie trzeba go wtedy robić w każdej klatce.
            let fits = self.surface.as_ref().is_some_and(|(_, sw, sh)| w <= *sw && h <= *sh && *sw * *sh <= (w * h * 2).max(4096));
            if !fits {
                let grows = self.surface.is_some();
                let step = |v: u32| if grows { v.next_multiple_of(16) } else { v };
                let (w, h) = (step(w), step(h));
                let surface = p.device.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
                self.image.SetContent(&surface)?;
                self.surface = Some((surface, w, h));
            }
            let (surface, w, h) = self.surface.as_ref().unwrap();
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = surface.BeginDraw(None, &mut at)?;
            dc.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
            dc.PushAxisAlignedClip(&D2D_RECT_F { left: at.x as f32, top: at.y as f32, right: (at.x + *w as i32) as f32, bottom: (at.y + *h as i32) as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
            dc.Clear(None);
            let base = Mat::scale(raster, raster).then(&Mat::shift((at.x - left) as f32, (at.y - top) as f32));
            let done = p.gfx.paint(&dc, base, raster, &sheet.cmds, p.wall);
            dc.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
            dc.PopAxisAlignedClip();
            surface.EndDraw()?;
            done?;
            p.spent.paints += 1;
            p.spent.pixels += (*w * *h) as u64;
            let back = p.scale / raster;
            if self.spot != (left, top) || self.raster != raster {
                self.image.SetTransform2(&Matrix3x2 { M11: back, M12: 0.0, M21: 0.0, M22: back, M31: left as f32 * back, M32: top as f32 * back })?;
                self.spot = (left, top);
            }
        }
        Ok(())
    }
}

/* ---- okna ---- */

struct Window {
    label: String,
    hwnd: HWND,
    pane: Box<dyn Pane>,
    target: Option<IDCompositionTarget>,
    skin: Skin,
    visible: bool,
    /// Zwinięte na pasek zadań: nikt go nie widzi, więc stoi.
    iconic: bool,
    /// To, co widok już o tym wie.
    seen: bool,
    tracked: bool,
    /// Druga połowa znaku spoza podstawowego zestawu, na przykład emoji.
    half: Option<u16>,
    drawn: bool,
    drops: bool,
    /// Kursor w polu, w pikselach okna: tam, gdzie zna go Windows.
    caret: Option<RECT>,
    /// W tajnym polu nie działa IME.
    hidden: bool,
    /// Część okna, która działa (`Cx::reach`), w pikselach okna: taka, jaką zna Windows.
    reach: Option<RECT>,
    /// To, co ostatnio usłyszał czytnik ekranu.
    told: Option<uia::Told>,
    items: Option<Rc<Vec<Item>>>,
    /// Obraz się nie udał: do tej chwili nie ma co próbować znowu.
    later: f64,
}

impl Window {
    /// Kiedy trzeba je narysować.
    fn due(&self) -> Option<f64> {
        self.pane.due().filter(|_| self.visible && !self.iconic).map(|due| due.max(self.later))
    }
}

type Hook = Rc<dyn Fn(&mut Host, HWND, Order)>;
type Told = Rc<dyn Fn(&mut Host)>;

pub struct Host {
    pub gfx: Rc<Gfx>,
    pub spent: Spent,
    device: IDCompositionDesktopDevice,
    windows: Vec<Window>,
    /// Rozmyte tapety monitorów, po ich położeniu.
    walls: Vec<(RECT, Rc<Wall>)>,
    /// Co zrobić z prośbami widoków.
    hook: Option<Hook>,
    told: Option<Told>,
    after: Vec<Box<dyn FnOnce()>>,
    start: Instant,
    last: f64,
    busy: bool,
    still: bool,
    /// Urządzenie zniknęło, a nowe jeszcze nie powstało: kiedy spróbować.
    lost: Option<f64>,
    revived: f64,
    remote: Remote,
}

/// Ekran jest wyłączony albo zablokowany, więc nikt niczego nie widzi.
#[derive(Clone, Copy, Default)]
struct Dark {
    off: bool,
    locked: bool,
}

/// Co ile próbować znowu, gdy Windows nie daje malować.
const RETRY: f64 = 500.0;
/// Po takim spokoju oddajemy pamięć odłożoną na ruch.
const CALM: f64 = 400.0;

fn dcomp(gfx: &Gfx) -> Result<IDCompositionDesktopDevice> {
    unsafe { DCompositionCreateDevice2(&gfx.device()) }
}

/// Uruchamia wątek okien.
pub fn start() -> Result<Remote> {
    let (tell, hear) = mpsc::channel();
    std::thread::Builder::new().name("okna".into()).spawn(move || { // bez tłumaczenia
        match begin() {
            Ok((remote, timer)) => {
                let _ = tell.send(Ok(remote));
                run(timer);
            }
            Err(e) => drop(tell.send(Err(e))),
        }
    }).expect("wątek okien");
    hear.recv().unwrap_or_else(|_| Err(windows::core::Error::empty()))
}

fn begin() -> Result<(Remote, HANDLE)> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance = GetModuleHandleW(None)?.into();
        for (name, proc) in [(CLASS, window as Proc), (CORE, core as Proc)] {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: name, ..Default::default() };
            RegisterClassW(&class);
        }
        let core = CreateWindowExW(Default::default(), CORE, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance), None)?;
        let remote = Remote { window: core.0 as isize, jobs: Arc::default() };
        let gfx = Rc::new(Gfx::new()?);
        let device = dcomp(&gfx)?;
        let host = Host {
            gfx, spent: Spent::default(), device, windows: Vec::new(), walls: Vec::new(), hook: None, told: None, after: Vec::new(), start: Instant::now(), last: 0.0, busy: false, still: false, lost: None, revived: f64::NEG_INFINITY, remote: remote.clone(),
        };
        HOST.set(Some(host));
        // Bez tych wiadomości program rysuje dalej, jak dotąd.
        let _ = RegisterPowerSettingNotification(core.into(), &GUID_SESSION_DISPLAY_STATUS, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = WTSRegisterSessionNotification(core, NOTIFY_FOR_THIS_SESSION);
        let timer = CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)?;
        Ok((remote, timer))
    }
}

fn run(timer: HANDLE) {
    let mut message = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    HOST.set(None);
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let wait = step();
            match wait {
                Some(ms) if ms <= 0.0 => {}
                Some(ms) if ms < 40.0 => {
                    let due = -(ms * 10_000.0) as i64;
                    let _ = SetWaitableTimer(timer, &due, 0, None, None, false);
                    MsgWaitForMultipleObjectsEx(Some(&[timer]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                // Dłuższe czekanie nie musi być dokładne, a system może je połączyć z innym.
                other => {
                    MsgWaitForMultipleObjectsEx(None, other.map_or(INFINITE, |ms| ms.min(1e8).ceil() as u32), QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }
}

const INFINITE: u32 = u32::MAX;

/// Obsługuje wszystko, co czeka, i mówi, za ile milisekund znów będzie coś do zrobienia.
fn step() -> Option<f64> {
    let (after, wait, core) = HOST.with_borrow_mut(|host| {
        let Some(host) = host else { return (Vec::new(), None, HWND::default()) };
        host.work();
        let wait = host.draw();
        (std::mem::take(&mut host.after), wait, HWND(host.remote.window as _))
    });
    if after.is_empty() {
        return wait;
    }
    let _beat = Beat::start(core);
    after.into_iter().for_each(|job| job()); // już bez trzymania okien, więc może nawet czekać
    Some(0.0)
}

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
const CLASS: PCWSTR = w!("DockyardCanvas");
const CORE: PCWSTR = w!("DockyardCanvasCore");

/// Zlecenia czekają na nasz obrót pętli. Gdy pętla należy do Windows, na przykład w czasie przeciągania plików do innego programu,
/// budzi nas to okno: inaczej paski stanęłyby, a program uznałby, że się zawiesiły.
unsafe extern "system" fn core(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WAKE | WM_TIMER => {
            pump();
            LRESULT(0)
        }
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => {
            let said = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            if said.PowerSetting == GUID_SESSION_DISPLAY_STATUS {
                DARK.set(Dark { off: said.Data[0] == 0, ..DARK.get() });
            }
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => DARK.set(Dark { locked: true, ..DARK.get() }),
                WTS_SESSION_UNLOCK => DARK.set(Dark { locked: false, ..DARK.get() }),
                _ => {}
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Odmierza klatki, dopóki trwa praca z własną pętlą wiadomości.
struct Beat(HWND);

impl Beat {
    fn start(core: HWND) -> Self {
        BEATS.set(BEATS.get() + 1);
        unsafe { SetTimer(Some(core), 1, 10, None) };
        Beat(core)
    }
}

impl std::ops::Drop for Beat {
    fn drop(&mut self) {
        BEATS.set(BEATS.get() - 1);
        if BEATS.get() == 0 {
            let _ = unsafe { KillTimer(Some(self.0), 1) };
        }
    }
}

fn put(hwnd: HWND, event: Event) {
    // Kto klika albo pisze, ten patrzy, nawet gdyby wiadomość o włączonym ekranie nie doszła.
    if matches!(event, Event::Pointer(What::Down(..), ..) | Event::Key(..)) {
        DARK.set(Dark::default());
    }
    EVENTS.with_borrow_mut(|events| events.push_back((hwnd.0 as isize, event)));
    if MODAL.get() {
        pump();
    }
}

fn xy(lparam: LPARAM) -> (i32, i32) {
    (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)
}

unsafe extern "system" fn window(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let put = |event: Event| put(hwnd, event);
    let writing = || WRITING.with_borrow(|all| all.contains(&key));
    let least = || APPS.with_borrow(|all| all.get(&key).copied());
    let point = |what: What| {
        let (x, y) = xy(lparam);
        put(Event::Pointer(what, x, y));
        LRESULT(0)
    };
    unsafe {
        match message {
            WM_MOUSEMOVE => point(What::Move),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => point(What::Down(Button::Left)),
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => point(What::Down(Button::Right)),
            WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => point(What::Down(Button::Middle)),
            WM_LBUTTONUP => point(What::Up(Button::Left)),
            WM_RBUTTONUP => point(What::Up(Button::Right)),
            WM_MBUTTONUP => point(What::Up(Button::Middle)),
            WM_MOUSEWHEEL => {
                let (x, y) = xy(lparam);
                put(Event::Wheel((wparam.0 >> 16) as i16 as i32, x, y));
                LRESULT(0)
            }
            WM_MOUSEHWHEEL => {
                let (x, y) = xy(lparam);
                put(Event::Across((wparam.0 >> 16) as i16 as i32, x, y));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                put(Event::Leave);
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                put(Event::Lost);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                // Stan Shift i Ctrl trzeba zapisać od razu: zanim pętla do tego dojdzie, mogą już być puszczone.
                put(Event::Key(wparam.0 as u16, mods(), lparam.0 & 1 << 30 != 0));
                LRESULT(0)
            }
            WM_CHAR => {
                put(Event::Char(wparam.0 as u16));
                LRESULT(0)
            }
            // Klawisz z Altem i F10. Alt+F4 zostaje dla Windows.
            WM_SYSKEYDOWN if wparam.0 != VK_F4.0 as usize => {
                put(Event::Key(wparam.0 as u16, mods(), lparam.0 & 1 << 30 != 0));
                LRESULT(0)
            }
            // Bez tego sam Alt zabiera klawiaturę do menu, którego nie mamy, a Alt z literą piszczy. Alt+spacja otwiera menu okna.
            WM_SYSKEYUP => LRESULT(0),
            WM_SYSCHAR if wparam.0 != VK_SPACE.0 as usize => LRESULT(0),
            // Boczne przyciski myszy znaczą to samo, co klawisze „wstecz” i „dalej”.
            WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => LRESULT(1),
            WM_XBUTTONUP => {
                put(Event::Key(if wparam.0 >> 16 & 1 != 0 { VK_BROWSER_BACK } else { VK_BROWSER_FORWARD }.0, mods(), false));
                LRESULT(1)
            }
            WM_IME_SETCONTEXT if writing() => DefWindowProcW(hwnd, message, wparam, LPARAM(lparam.0 & !ime::WINDOW)),
            WM_IME_STARTCOMPOSITION if writing() => LRESULT(0),
            WM_IME_COMPOSITION if writing() => {
                let (said, made) = ime::read(hwnd, lparam);
                said.into_iter().for_each(|said| put(Event::Said(said)));
                made.into_iter().for_each(|(made, caret)| put(Event::Compose(made, caret)));
                LRESULT(0)
            }
            WM_IME_ENDCOMPOSITION if writing() => {
                put(Event::Compose(String::new(), 0));
                LRESULT(0)
            }
            WM_GETOBJECT => uia::answer(hwnd, wparam, lparam).unwrap_or_else(|| DefWindowProcW(hwnd, message, wparam, lparam)),
            WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
                let name = match CURSORS.with_borrow(|cursors| cursors.get(&key).copied().unwrap_or_default()) {
                    Cursor::Arrow => IDC_ARROW,
                    Cursor::Hand => IDC_HAND,
                    Cursor::Text => IDC_IBEAM,
                    Cursor::Across => IDC_SIZEWE,
                    Cursor::Down => IDC_SIZENS,
                    Cursor::Move => IDC_SIZEALL,
                };
                SetCursor(LoadCursorW(None, name).ok());
                LRESULT(1)
            }
            // Belkę i ramkę ma narysować widok, więc całe okno jest nasze. Powiększone wystaje o ramkę poza ekran.
            WM_NCCALCSIZE if wparam.0 != 0 && GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 => {
                if IsZoomed(hwnd).as_bool() {
                    let area = &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let (x, y) = rim(hwnd);
                    *area = RECT { left: area.left + x, top: area.top + y, right: area.right - x, bottom: area.bottom - y };
                }
                LRESULT(0)
            }
            WM_NCHITTEST if least().is_some() => LRESULT(grip(hwnd, xy(lparam)) as isize),
            WM_GETMINMAXINFO if least().is_some() => {
                let (least, scale) = (least().unwrap(), scale_of(hwnd));
                (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (least.w * scale).round() as i32, y: (least.h * scale).round() as i32 };
                LRESULT(0)
            }
            WM_MOUSEACTIVATE if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 => LRESULT(MA_NOACTIVATE as isize),
            WM_WINDOWPOSCHANGED => {
                put(Event::Sized);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_SHOWWINDOW => {
                put(Event::Shown(wparam.0 != 0));
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_DPICHANGED => {
                let r = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                put(Event::Sized);
                LRESULT(0)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                put(Event::Focus(message == WM_SETFOCUS));
                LRESULT(0)
            }
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                MODAL.set(message == WM_ENTERSIZEMOVE);
                if message == WM_ENTERSIZEMOVE {
                    SetTimer(Some(hwnd), 1, 10, None);
                } else {
                    let _ = KillTimer(Some(hwnd), 1);
                }
                LRESULT(0)
            }
            // Menu okna (Alt+spacja) też ma własną pętlę.
            WM_ENTERMENULOOP => {
                SetTimer(Some(hwnd), 1, 10, None);
                LRESULT(0)
            }
            WM_EXITMENULOOP => {
                let _ = KillTimer(Some(hwnd), 1);
                LRESULT(0)
            }
            WM_TIMER => {
                pump();
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                put(Event::Setting);
                LRESULT(0)
            }
            WM_CLOSE => {
                put(Event::Close);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                put(Event::Gone);
                CURSORS.with_borrow_mut(|cursors| cursors.remove(&key));
                WRITING.with_borrow_mut(|all| all.remove(&key));
                APPS.with_borrow_mut(|all| all.remove(&key));
                uia::gone(hwnd);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn scale_of(hwnd: HWND) -> f32 {
    (unsafe { GetDpiForWindow(hwnd) }.max(96)) as f32 / 96.0
}

/// Szerokość ramki, o którą powiększone okno wystaje poza ekran.
fn rim(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad, GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad)
    }
}

/// Za co człowiek łapie zwykłe okno w tym miejscu ekranu: za brzeg, za belkę czy za treść.
fn grip(hwnd: HWND, (x, y): (i32, i32)) -> u32 {
    let (mut at, mut area) = (POINT { x, y }, RECT::default());
    let full = unsafe {
        let _ = ScreenToClient(hwnd, &mut at);
        let _ = GetClientRect(hwnd, &mut area);
        IsZoomed(hwnd).as_bool()
    };
    let scale = scale_of(hwnd);
    let p = pt(at.x as f32 / scale, at.y as f32 / scale);
    if let Some(edge) = edge(p, Size { w: area.right as f32 / scale, h: area.bottom as f32 / scale }).filter(|_| !full) {
        return edge;
    }
    let held = visit(|host| host.windows.iter().find(|window| window.hwnd == hwnd).is_some_and(|window| window.pane.gripped(p)));
    if held == Some(true) { HTCAPTION } else { HTCLIENT }
}

fn edge(p: Point, size: Size) -> Option<u32> {
    let near = |reach: f32| (p.x < reach, p.y < reach, p.x >= size.w - reach, p.y >= size.h - reach);
    let (left, top, right, bottom) = near(EDGE);
    if !(left || top || right || bottom) {
        return None;
    }
    let corner = near(CORNER);
    Some(match corner {
        (true, true, ..) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, _, true, true) => HTBOTTOMRIGHT,
        _ if left => HTLEFT,
        _ if top => HTTOP,
        _ if right => HTRIGHT,
        _ => HTBOTTOM,
    })
}

/// Klatka w czasie, gdy pętla należy do Windows. Gdy sami coś właśnie robimy, zdarzenie poczeka.
pub(crate) fn pump() {
    if HOST.with(|host| host.try_borrow_mut().is_ok()) {
        step();
    }
}

fn mods() -> Mods {
    let down = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
    Mods { ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), alt: down(VK_MENU) }
}

/// Monitor, na którym stoi okno.
pub fn monitor_of(hwnd: HWND) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
    info.rcMonitor
}

impl Host {
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0 + 1.0
    }

    pub fn remote(&self) -> Remote {
        self.remote.clone()
    }

    /// Praca, która może otworzyć obcą pętlę wiadomości, na przykład przeciąganie plików. Rusza zaraz po tej klatce.
    pub fn defer(&mut self, job: impl FnOnce() + 'static) {
        self.after.push(Box::new(job));
    }

    pub fn on_order(&mut self, hook: impl Fn(&mut Host, HWND, Order) + 'static) {
        self.hook = Some(Rc::new(hook));
    }

    /// Woła po każdej zmianie w ustawieniach Windows, na przykład motywu; `redress` maluje potem wszystko od nowa.
    pub fn on_setting(&mut self, told: impl Fn(&mut Host) + 'static) {
        self.told = Some(Rc::new(told));
    }

    /// Kolory albo styl są inne, więc każde okno potrzebuje nowej klatki.
    pub fn redress(&mut self) {
        self.windows.iter_mut().for_each(|window| window.pane.cx().redraw());
    }

    /// Robi ukryte okno. Pierwszy obraz powstaje przed pokazaniem, więc nigdy nie widać pustego.
    pub fn open<V: View>(&mut self, spec: Spec, view: V) -> Result<HWND> {
        self.close(&spec.label);
        let mut ex = WS_EX_NOREDIRECTIONBITMAP;
        if spec.top {
            ex |= WS_EX_TOPMOST;
        }
        if spec.quiet {
            ex |= WS_EX_NOACTIVATE;
        }
        if spec.ghost {
            ex |= WS_EX_LAYERED | WS_EX_TRANSPARENT;
        }
        ex |= if spec.app.is_some() { WS_EX_APPWINDOW } else { WS_EX_TOOLWINDOW };
        // Po stylu zwykłego okna Windows poznaje, że ma mu dać cień, zaokrąglenie, ruch przy zwijaniu i przyciąganie do krawędzi.
        let style = if spec.app.is_some() { WS_OVERLAPPEDWINDOW } else { WS_POPUP };
        let r = spec.place;
        unsafe {
            let hwnd = CreateWindowExW(ex, CLASS, &HSTRING::from(&spec.title), style, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            self.furnish(hwnd, spec, view).inspect_err(|_| drop(DestroyWindow(hwnd)))
        }
    }

    fn furnish<V: View>(&mut self, hwnd: HWND, spec: Spec, view: V) -> Result<HWND> {
        let r = spec.place;
        unsafe {
            if let Some(least) = spec.app {
                APPS.with_borrow_mut(|all| all.insert(hwnd.0 as isize, least));
                let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() }); // bez tego nie ma cienia
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
            let skin = Skin::new(&self.device, Id(0))?;
            let target = self.device.CreateTargetForHwnd(hwnd, true)?;
            target.SetRoot(&skin.outer)?;
            let mut cx = Cx::new(self.gfx.clone(), Size::default(), 1.0);
            cx.motion.still = self.still;
            cx.clip = Rc::new(ime::Board(hwnd));
            cx.blink = ime::blink();
            let drops = spec.drops && drop::accept(hwnd);
            let mut window = Window { label: spec.label, hwnd, pane: Box::new(Stage::new(view, cx)), target: Some(target), skin, visible: false, iconic: false, seen: false, tracked: false, half: None, drawn: false, drops, caret: None, hidden: false, reach: None, told: None, items: None, later: 0.0 };
            self.fit(&mut window);
            self.windows.push(window);
            Ok(hwnd)
        }
    }

    pub fn close(&mut self, label: &str) {
        if let Some(at) = self.windows.iter().position(|window| window.label == label) {
            let now = self.now();
            let mut window = self.windows.remove(at);
            window.visible = false;
            window.notice(now);
            if window.drops {
                drop::refuse(window.hwnd);
            }
            let _ = unsafe { DestroyWindow(window.hwnd) };
        }
    }

    pub fn hwnd(&self, label: &str) -> Option<HWND> {
        self.windows.iter().find(|window| window.label == label).map(|window| window.hwnd)
    }

    pub fn label(&self, hwnd: HWND) -> Option<&str> {
        self.windows.iter().find(|window| window.hwnd == hwnd).map(|window| window.label.as_str())
    }

    pub fn labels(&self) -> Vec<String> {
        self.windows.iter().map(|window| window.label.clone()).collect()
    }

    /// Praca na widoku z tego okna. `None`, gdy okna nie ma albo jest w nim co innego.
    pub fn with<V: View, R>(&mut self, label: &str, work: impl FnOnce(&mut Stage<V>) -> R) -> Option<R> {
        let now = self.now();
        let window = self.windows.iter_mut().find(|window| window.label == label)?;
        let stage = window.pane.any().downcast_mut::<Stage<V>>()?;
        stage.cx.motion.now = now;
        stage.cx.redraw();
        Some(work(stage))
    }

    /// To samo dla każdego okna z takim widokiem.
    pub fn each<V: View>(&mut self, mut work: impl FnMut(&str, &mut Stage<V>)) {
        let now = self.now();
        for window in &mut self.windows {
            if let Some(stage) = window.pane.any().downcast_mut::<Stage<V>>() {
                stage.cx.motion.now = now;
                stage.cx.redraw();
                work(&window.label, stage);
            }
        }
    }

    /// Pokazuje okno bez zabierania klawiatury albo je chowa. Schowane nie trzyma w pamięci żadnego obrazu.
    pub fn show(&mut self, label: &str, on: bool) {
        let Some(at) = self.windows.iter().position(|window| window.label == label) else { return };
        self.seen(at, on);
        if on {
            self.ready(at);
        }
        let _ = unsafe { ShowWindow(self.windows[at].hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        if !on {
            self.windows[at].skin.bare();
            self.commit();
            self.gfx.trim();
        }
    }

    /// Pokazuje zwykłe okno programu i daje mu klawiaturę. Powiększone zna swój rozmiar dopiero na ekranie; do pierwszego obrazu jest przezroczyste.
    pub fn present(&mut self, label: &str, full: bool) {
        let Some(at) = self.windows.iter().position(|window| window.label == label) else { return };
        self.seen(at, true);
        if !full {
            self.ready(at);
        }
        let _ = unsafe { ShowWindow(self.windows[at].hwnd, if full { SW_SHOWMAXIMIZED } else { SW_SHOW }) };
        if full {
            self.ready(at);
        }
    }

    fn seen(&mut self, at: usize, on: bool) {
        let now = self.now();
        self.windows[at].visible = on;
        self.windows[at].notice(now);
    }

    /// Maluje okno, choć jest jeszcze ukryte.
    fn ready(&mut self, at: usize) {
        let now = self.now();
        let mut window = self.windows.remove(at);
        self.fit(&mut window);
        self.paint(&mut window, now);
        window.mind();
        self.windows.insert(at, window);
        self.commit();
    }

    /// Układa okno, którego nikt jeszcze nie widzi, żeby widok zdążył poprosić o obrazki. Niczego nie maluje.
    pub fn rehearse(&mut self, label: &str) {
        let Some(at) = self.windows.iter().position(|window| window.label == label && !window.visible) else { return };
        let now = self.now();
        let mut window = self.windows.remove(at);
        self.fit(&mut window);
        window.pane.frame(now);
        self.windows.insert(at, window);
    }

    pub fn set_walls(&mut self, walls: Vec<(RECT, Rc<Wall>)>) {
        self.walls = walls;
        self.refit();
    }

    /// Człowiek wyłączył animacje w Windows.
    pub fn set_still(&mut self, still: bool) {
        self.still = still;
        for window in &mut self.windows {
            window.pane.cx().motion.still = still;
        }
    }

    fn refit(&mut self) {
        let mut windows = std::mem::take(&mut self.windows);
        for window in &mut windows {
            self.fit(window);
            window.skin.forget_glass();
        }
        self.windows = windows;
    }

    /// Rozmiar, skala i tapeta zależą od tego, gdzie okno stoi.
    fn fit(&self, window: &mut Window) {
        let (mut corner, mut inner) = (POINT::default(), RECT::default());
        let full = unsafe {
            window.iconic = IsIconic(window.hwnd).as_bool();
            if window.iconic {
                return; // zwinięte nie ma rozmiaru
            }
            let _ = ClientToScreen(window.hwnd, &mut corner);
            let _ = GetClientRect(window.hwnd, &mut inner);
            IsZoomed(window.hwnd).as_bool()
        };
        let scale = scale_of(window.hwnd);
        let monitor = monitor_of(window.hwnd);
        let size = Size { w: inner.right as f32 / scale, h: inner.bottom as f32 / scale };
        let at = pt((corner.x - monitor.left) as f32 / scale, (corner.y - monitor.top) as f32 / scale);
        let wall = self.walls.iter().find(|(area, _)| *area == monitor).map(|(_, wall)| wall.clone());
        let cx = window.pane.cx();
        if cx.size != size || cx.scale != scale || cx.at != at || cx.wall != wall || cx.full != full {
            (cx.size, cx.scale, cx.at, cx.wall, cx.full) = (size, scale, at, wall, full);
            cx.redraw();
        }
    }

    fn work(&mut self) {
        loop {
            let job = self.remote.jobs.lock().unwrap().pop_front();
            if let Some(job) = job {
                job(self);
                continue;
            }
            let Some((hwnd, event)) = EVENTS.with_borrow_mut(VecDeque::pop_front) else { return };
            self.event(HWND(hwnd as _), event);
        }
    }

    fn event(&mut self, hwnd: HWND, event: Event) {
        let now = self.now();
        let Some(at) = self.windows.iter().position(|window| window.hwnd == hwnd) else { return };
        let window = &mut self.windows[at];
        let cx = window.pane.cx();
        cx.mods = mods();
        let scale = cx.scale;
        let logical = |x: i32, y: i32| pt(x as f32 / scale, y as f32 / scale);
        match event {
            Event::Pointer(what, x, y) => {
                let p = logical(x, y);
                unsafe {
                    if !window.tracked {
                        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        window.tracked = TrackMouseEvent(&mut track).is_ok();
                    }
                    match what {
                        What::Move => window.pane.pointer(Pointer::Move(p), now),
                        What::Down(button) => {
                            SetCapture(hwnd);
                            window.pane.pointer(Pointer::Down(button, p), now);
                        }
                        What::Up(button) => {
                            window.pane.pointer(Pointer::Up(button, p), now);
                            let _ = ReleaseCapture();
                        }
                    }
                }
            }
            Event::Wheel(delta, x, y) => {
                let mut p = POINT { x, y };
                let _ = unsafe { ScreenToClient(hwnd, &mut p) };
                window.pane.pointer(Pointer::Wheel(delta as f32 / WHEEL_DELTA as f32, logical(p.x, p.y)), now);
            }
            Event::Across(delta, x, y) => {
                let mut p = POINT { x, y };
                let _ = unsafe { ScreenToClient(hwnd, &mut p) };
                window.pane.pointer(Pointer::Across(delta as f32 / WHEEL_DELTA as f32, logical(p.x, p.y)), now);
            }
            Event::Leave => {
                window.tracked = false;
                window.pane.pointer(Pointer::Leave, now);
            }
            Event::Lost => window.pane.pointer(Pointer::Lost, now),
            Event::Key(code, mods, again) => {
                let cx = window.pane.cx();
                (cx.mods, cx.again) = (mods, again);
                window.pane.key(Key::Down(code, mods), now);
            }
            Event::Said(text) => {
                window.pane.key(Key::Typed(text), now);
            }
            Event::Compose(text, caret) => {
                window.pane.compose(text, caret, now);
            }
            Event::Deed(key, deed) => {
                window.pane.act(key, deed, now);
            }
            Event::Char(unit) => {
                let text = match (window.half.take(), unit) {
                    (_, 0xd800..=0xdbff) => {
                        window.half = Some(unit);
                        return;
                    }
                    (Some(first), 0xdc00..=0xdfff) => String::from_utf16_lossy(&[first, unit]),
                    (_, unit) => String::from_utf16_lossy(&[unit]),
                };
                // Klawisze sterujące przychodzą już jako `Down`.
                if !text.chars().all(char::is_control) {
                    window.pane.key(Key::Typed(text), now);
                }
            }
            Event::Sized => {
                let mut window = self.windows.remove(at);
                self.fit(&mut window);
                window.notice(now);
                self.windows.insert(at, window);
                return;
            }
            Event::Shown(on) => {
                window.visible = on;
                window.notice(now);
                if on {
                    window.pane.cx().redraw();
                } else {
                    window.tracked = false;
                    window.pane.pointer(Pointer::Leave, now);
                }
            }
            Event::Focus(has) => {
                if has {
                    window.pane.cx().blink = ime::blink();
                }
                window.pane.focus(has, now);
            }
            Event::Setting => {
                // Rozgłoszenie dostaje każde okno, a wystarczy usłyszeć je raz.
                if let Some(told) = self.told.clone().filter(|_| at == 0) {
                    told(self);
                }
                return;
            }
            Event::Close => {
                match self.hook.clone() {
                    Some(hook) => hook(self, hwnd, Order::Close),
                    None => {
                        let label = window.label.clone();
                        self.close(&label);
                    }
                }
                return;
            }
            Event::Gone => {
                self.windows.remove(at);
                return;
            }
        }
        self.windows[at].mind();
        self.obey(at);
    }

    /// Element pod kluczem i jego sąsiedzi, dla czytnika ekranu. Okno, którego nikt jeszcze nie widział, najpierw się układa.
    pub(crate) fn items(&mut self, hwnd: HWND) -> Option<(Rc<Vec<Item>>, f32)> {
        let at = self.windows.iter().position(|window| window.hwnd == hwnd)?;
        if !self.windows[at].drawn {
            self.ready(at);
        }
        let window = &mut self.windows[at];
        let scale = window.pane.cx().scale;
        Some((window.items.get_or_insert_with(|| Rc::new(window.pane.items())).clone(), scale))
    }

    pub(crate) fn focus_key(&self, hwnd: HWND) -> Option<u64> {
        self.windows.iter().find(|window| window.hwnd == hwnd)?.pane.focus_key()
    }

    pub(crate) fn key_at(&mut self, hwnd: HWND, x: i32, y: i32) -> Option<u64> {
        let window = self.windows.iter_mut().find(|window| window.hwnd == hwnd)?;
        let scale = window.pane.cx().scale;
        window.pane.key_at(pt(x as f32 / scale, y as f32 / scale))
    }

    /// Pliki nad oknem. Odpowiedź musi być od razu, więc nie czeka w kolejce.
    pub(crate) fn dropped(&mut self, hwnd: HWND, make: impl FnOnce(&dyn Fn(i32, i32) -> Point) -> Drop) -> Effect {
        let now = self.now();
        let Some(at) = self.windows.iter().position(|window| window.hwnd == hwnd) else { return Effect::None };
        let window = &mut self.windows[at];
        let scale = window.pane.cx().scale;
        let effect = window.pane.carry(&make(&|x, y| pt(x as f32 / scale, y as f32 / scale)), now);
        self.obey(at);
        effect
    }

    /// Daje oknu klawiaturę. Windows może odmówić, jeśli człowiek nie zrobił niczego w naszym programie.
    pub fn activate(&mut self, label: &str) -> bool {
        self.hwnd(label).is_some_and(|hwnd| unsafe { SetForegroundWindow(hwnd) }.as_bool())
    }

    /// Przekazuje prośby widoku dalej.
    fn obey(&mut self, at: usize) {
        let window = &mut self.windows[at];
        let (hwnd, orders) = (window.hwnd, std::mem::take(&mut window.pane.cx().orders));
        if std::mem::take(&mut window.pane.cx().lift) {
            // Dalej prowadzi je Windows, tak samo jak za zwykłą belkę.
            self.defer(move || unsafe {
                let _ = ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(GetMessagePos() as isize)));
            });
        }
        for order in orders {
            match (order, &self.hook) {
                // Animacja i zmiana rozmiaru idą przez wiadomości, więc dopiero po tej klatce.
                (Order::Minimize, _) => self.defer(move || { let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) }; }),
                (Order::Maximize, _) => self.defer(move || { let _ = unsafe { ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) }; }),
                (order, Some(hook)) => hook.clone()(self, hwnd, order),
                (Order::Close, None) => put(hwnd, Event::Close),
                (Order::Tip(_), None) => {}
            }
        }
    }

    fn paint(&mut self, window: &mut Window, now: f64) {
        if !self.joined(window, now) {
            return;
        }
        window.pane.cx().reach = None;
        window.pane.frame(now);
        let wall = window.pane.cx().wall.clone();
        let scale = window.pane.cx().scale;
        let mut painter = Painter { gfx: &self.gfx, device: &self.device, wall: wall.as_deref(), scale, spent: &mut self.spent };
        window.later = 0.0;
        if let Err(e) = window.skin.dress(window.pane.root(), &mut painter) {
            eprintln!("okno {}: {e}", window.label);
            window.later = now + RETRY;
            window.pane.cx().redraw();
            if self.gfx.gone() {
                self.lose();
            }
        }
        window.drawn = true;
        window.items = None;
        self.spent.frames += 1;
        // Czytnik ekranu słyszy o zmianach już po klatce, bo od razu o wszystko pyta.
        if uia::listened(window.hwnd) {
            let (hwnd, told) = (window.hwnd, uia::Told::new(window.pane.items(), window.pane.focus_key().filter(|_| window.pane.cx().active())));
            let news = told.since(window.told.as_ref());
            window.told = Some(told);
            if !news.is_empty() {
                self.after.push(Box::new(move || uia::tell(hwnd, news)));
            }
        }
    }

    /// Rysuje okna, na które przyszła pora. Oddaje, za ile milisekund będzie następna klatka.
    fn draw(&mut self) -> Option<f64> {
        let now = self.now();
        let dark = DARK.get();
        if dark.off || dark.locked {
            return self.rest(None);
        }
        if let Some(when) = self.lost {
            if when > now {
                return Some(when - now);
            }
            if !self.revive() {
                return Some(RETRY);
            }
        }
        let due = |windows: &[Window]| windows.iter().filter_map(Window::due).reduce(f64::min);
        let next = due(&self.windows).map(|due| due.max(self.last + PACE));
        if next.is_none_or(|next| next > now) {
            return self.rest(next.map(|next| next - now));
        }
        self.busy = true;
        self.last = now;
        self.gfx.next_turn();
        for at in 0..self.windows.len() {
            if self.windows[at].due().is_some_and(|due| due <= now) {
                let mut window = self.windows.remove(at);
                self.paint(&mut window, now);
                window.mind();
                self.windows.insert(at, window);
            }
        }
        self.commit();
        for at in 0..self.windows.len() {
            if at < self.windows.len() {
                self.obey(at);
            }
        }
        self.spent.ms += self.now() - now;
        let next = due(&self.windows).map(|due| (due.max(now + PACE) - self.now()).max(0.0));
        self.rest(next)
    }

    /// Po ruchu oddaje pamięć, którą Direct2D trzyma na zapas. Jeśli na to za wcześnie, każe wrócić.
    fn rest(&mut self, wait: Option<f64>) -> Option<f64> {
        if !self.busy || wait.is_some_and(|wait| wait <= CALM) {
            return wait;
        }
        let calm = self.now() - self.last;
        if calm < CALM {
            return Some(CALM - calm);
        }
        self.busy = false;
        self.gfx.trim();
        wait
    }

    /// Pokazuje to, co namalowane. Gdy się nie uda, urządzenie zniknęło, na przykład przy zmianie sterownika.
    fn commit(&mut self) {
        if let Err(e) = unsafe { self.device.Commit() } {
            eprintln!("obraz: {e}");
            self.lose();
        }
    }

    fn lose(&mut self) {
        self.lost = Some(self.now().max(self.revived + RETRY));
    }

    /// Po zniknięciu urządzenia wszystkie obrazy trzeba zrobić od nowa.
    fn revive(&mut self) -> bool {
        self.revived = self.now();
        self.lose();
        self.gfx.recover();
        let Ok(device) = dcomp(&self.gfx) else { return false };
        self.device = device;
        for window in &mut self.windows {
            window.target = None; // okno może mieć tylko jeden
            window.later = 0.0;
            window.pane.cx().redraw();
        }
        self.lost = None;
        true
    }

    /// Łączy okno z nowym urządzeniem. To, któremu się nie uda, próbuje potem samo i nie wstrzymuje innych.
    fn joined(&self, window: &mut Window, now: f64) -> bool {
        if window.target.is_some() {
            return true;
        }
        let made = Skin::new(&self.device, Id(0)).and_then(|skin| unsafe {
            let target = self.device.CreateTargetForHwnd(window.hwnd, true)?;
            target.SetRoot(&skin.outer)?;
            Ok((skin, target))
        });
        match made {
            Ok((skin, target)) => (window.skin, window.target) = (skin, Some(target)),
            Err(e) => {
                eprintln!("okno {}: {e}", window.label);
                window.later = now + RETRY;
            }
        }
        window.target.is_some()
    }

    /// Obraz okna taki, jak je maluje program, bez zaglądania na ekran.
    pub fn shot(&mut self, label: &str) -> Option<crate::gfx::Picture> {
        let window = self.windows.iter_mut().find(|window| window.label == label)?;
        let (size, scale, wall) = { let cx = window.pane.cx(); (cx.size, cx.scale, cx.wall.clone()) };
        self.gfx.picture(size, scale, &window.pane.root().flat(), wall.as_deref()).ok()
    }

    /// Co okno mówi czytnikowi ekranu.
    pub fn roles(&self, label: &str) -> Vec<(Option<Id>, Role, String, Option<String>, Rect)> {
        self.windows.iter().find(|window| window.label == label).map(|window| window.pane.roles()).unwrap_or_default()
    }

    pub fn press(&mut self, label: &str, id: Id) -> bool {
        let now = self.now();
        self.windows.iter_mut().find(|window| window.label == label).is_some_and(|window| window.pane.press(id, now))
    }

    /// Wskaźnik na niby, do prób.
    pub fn poke(&mut self, label: &str, what: Pointer) {
        let now = self.now();
        if let Some(at) = self.windows.iter().position(|window| window.label == label) {
            self.windows[at].pane.pointer(what, now);
            self.obey(at);
        }
    }

    pub fn quit(&mut self) {
        while let Some(window) = self.windows.first() {
            let label = window.label.clone();
            self.close(&label);
        }
        unsafe { PostQuitMessage(0) };
    }
}

impl Window {
    /// Mówi widokowi, czy ktoś go widzi, gdy to się zmieniło.
    fn notice(&mut self, now: f64) {
        let on = self.visible && !self.iconic;
        if std::mem::replace(&mut self.seen, on) != on {
            self.pane.watched(on, now);
        }
    }

    /// To, co Windows ma wiedzieć po każdej zmianie: kształt wskaźnika, a przy pisaniu miejsce kursora i IME.
    fn mind(&mut self) {
        let key = self.hwnd.0 as isize;
        let cursor = self.pane.cursor();
        CURSORS.with_borrow_mut(|cursors| cursors.insert(key, cursor));
        let cx = self.pane.cx();
        let (writes, scale) = (cx.active() && cx.typing(), cx.scale);
        if std::mem::take(&mut cx.settled) {
            ime::cancel(self.hwnd);
        }
        let caret = cx.caret.filter(|_| writes).map(|r| {
            let px = |v: f32| (v * scale).round() as i32;
            RECT { left: px(r.x), top: px(r.y), right: px(r.right()).max(px(r.x) + 1), bottom: px(r.bottom()) }
        });
        let reach = cx.reach.map(|r| {
            let (low, high) = (|v: f32| (v * scale).floor() as i32, |v: f32| (v * scale).ceil() as i32);
            RECT { left: low(r.x), top: low(r.y), right: high(r.right()), bottom: high(r.bottom()) }
        });
        WRITING.with_borrow_mut(|all| if writes { all.insert(key) } else { all.remove(&key) });
        if reach != self.reach {
            self.reach = reach;
            // Kształt przejmuje system. Okno jest składane, więc obraz pod nim się nie zmienia i nie trzeba go odrysowywać.
            unsafe { SetWindowRgn(self.hwnd, reach.map(|r| CreateRectRgn(r.left, r.top, r.right, r.bottom)), false) };
        }
        let hidden = writes && self.pane.hidden();
        if hidden != self.hidden {
            self.hidden = hidden;
            ime::allow(self.hwnd, !hidden);
        }
        if caret != self.caret {
            ime::place(self.hwnd, self.caret, caret);
            self.caret = caret;
        }
    }
}

/// Praca na oknach z wywołania, które przyszło z zewnątrz. `None`, gdy sami właśnie na nich pracujemy.
pub(crate) fn visit<R>(work: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|host| host.try_borrow_mut().ok()?.as_mut().map(work))
}

/// Prośba czytnika ekranu; robi ją pętla, więc on nie czeka na skutki.
pub(crate) fn deed(hwnd: HWND, key: u64, deed: Deed) {
    put(hwnd, Event::Deed(key, deed));
}

impl Skin {
    /// Oddaje obrazy swoje i dzieci. Wizual zostaje, a następna klatka namaluje wszystko od nowa.
    fn bare(&mut self) {
        let _ = unsafe { self.image.SetContent(None).and_then(|_| self.inner.RemoveAllVisuals()).and_then(|_| self.inner.AddVisual(&self.image, true, None)) };
        (self.surface, self.raster) = (None, 0.0);
        (self.cmds, self.kids) = (Vec::new(), Vec::new());
    }

    /// Tapeta się zmieniła, choć polecenia są te same.
    fn forget_glass(&mut self) {
        if self.cmds.iter().any(|cmd| matches!(cmd, Cmd::Fill(_, crate::gfx::Paint::Glass { .. }))) {
            self.raster = 0.0;
        }
        self.kids.iter_mut().for_each(Skin::forget_glass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{color::rgb, curve::{over, Curve}, node::*};
    use std::time::Duration;

    struct Mover {
        far: bool,
        clicks: u32,
    }

    impl View for Mover {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            let x = cx.ease("x", if self.far { 100.0 } else { 0.0 }, over(200.0, Curve::Linear));
            stack([
                blank().full().fill(rgb(0x202020)),
                blank().at(10.0, 10.0).size(30.0, 30.0).layer().id("box").fill(rgb(0xff0000)).mat(Mat::shift(x, 0.0)).click(()),
                row([text("Dockyard").font(20.0, 600)]).at(10.0, 60.0).size(60.0, 30.0).clip().round(8.0).kid(blank().layer().id("over").at(40.0, 0.0).size(80.0, 30.0).fill(rgb(0x00ff00))),
            ]).full()
        }
        fn update(&mut self, _: (), _: &mut Cx) {
            self.clicks += 1;
        }
    }

    /// Obraz, który okno naprawdę oddaje systemowi. Okno stoi daleko poza ekranem.
    fn seen(hwnd: HWND, w: i32, h: i32) -> Vec<[u8; 4]> {
        use windows::Win32::{Graphics::Gdi::*, Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS}};
        unsafe {
            let screen = GetDC(None);
            let (dc, bitmap) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, h));
            SelectObject(dc, bitmap.into());
            assert!(PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool());
            let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut data = vec![[0u8; 4]; (w * h) as usize];
            GetDIBits(dc, bitmap, 0, h as u32, Some(data.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
            let _ = (DeleteObject(bitmap.into()), DeleteDC(dc), ReleaseDC(None, screen));
            data
        }
    }

    #[test]
    fn a_real_window_moves_without_repainting_and_then_sleeps() {
        let remote = start().unwrap();
        let far = RECT { left: -20000, top: -20000, right: -19800, bottom: -19900 };
        let hwnd = remote.ask(move |host| {
            let hwnd = host.open(Spec::overlay("proba", "Próba", far), Mover { far: false, clicks: 0 }).unwrap();
            host.show("proba", true);
            hwnd.0 as isize
        }).unwrap();
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        pause(150);
        let hwnd = HWND(hwnd as _);
        let look = |x: usize, y: usize| { let [b, g, r, _] = seen(hwnd, 200, 100)[y * 200 + x]; [r, g, b] };
        assert_eq!((look(20, 20), look(120, 20)), ([255, 0, 0], [0x20; 3]));
        assert_eq!((look(65, 75), look(75, 75)), ([0, 255, 0], [0x20; 3]), "warstwa dziecka jest przycięta przez rodzica");
        assert_eq!(look(69, 61), [0x20; 3], "także na zaokrągleniu");

        let before = remote.ask(|host| {
            host.with::<Mover, _>("proba", |stage| stage.view.far = true);
            host.spent
        }).unwrap();
        pause(400);
        let after = remote.ask(|host| host.spent).unwrap();
        assert_eq!(look(120, 20), [255, 0, 0]);
        assert_eq!(after.paints, before.paints, "ruch niczego nie maluje");
        assert!((8..=60).contains(&(after.frames - before.frames)), "{before:?} {after:?}");
        pause(200);
        assert_eq!(remote.ask(|host| host.spent.frames).unwrap(), after.frames, "śpi");

        let clicks = remote.ask(|host| {
            let p = pt(120.0, 20.0);
            host.poke("proba", Pointer::Move(p));
            host.poke("proba", Pointer::Down(Button::Left, p));
            host.poke("proba", Pointer::Up(Button::Left, p));
            host.with::<Mover, _>("proba", |stage| stage.view.clicks)
        }).unwrap();
        assert_eq!(clicks, Some(1));
        assert_eq!(remote.ask(|host| host.shot("proba").map(|p| (p.w, p.h))).unwrap(), Some((200, 100)));
        remote.post(Host::quit);
    }

    /// Zapamiętuje, kiedy ktoś je widział.
    struct Eyed(Vec<bool>, std::sync::mpsc::Sender<Vec<bool>>);

    impl View for Eyed {
        type Msg = ();
        fn view(&mut self, _: &mut Cx) -> Node<()> {
            blank().full()
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
        fn watched(&mut self, on: bool, _: &mut Cx) {
            self.0.push(on);
            let _ = self.1.send(self.0.clone());
        }
    }

    /// Tak wygląda przeciąganie plików do innego programu: `SHDoDragDrop` oddaje sterowanie dopiero po puszczeniu przycisku.
    /// Rusza się bez końca.
    struct Alive;
    impl View for Alive {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            cx.redraw();
            cx.later(0.0);
            blank().full().fill(rgb(0xff0000)).opacity(0.5 + (cx.motion.now / 1000.0).fract() as f32 / 2.0)
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    #[test]
    fn nothing_moves_when_the_screen_is_off_and_a_lost_picture_comes_back() {
        let remote = start().unwrap();
        let far = RECT { left: -20000, top: -20000, right: -19800, bottom: -19900 };
        let hwnd = remote.ask(move |host| {
            let hwnd = host.open(Spec::overlay("proba", "Próba", far), Alive).unwrap();
            host.show("proba", true);
            hwnd.0 as isize
        }).unwrap();
        let core = HWND(remote.window as _);
        let moves = || {
            let frames = || remote.ask(|host| host.spent.frames).unwrap();
            let before = frames();
            std::thread::sleep(Duration::from_millis(200));
            frames() - before
        };
        let tell = |message, wparam: u32, lparam: isize| unsafe { SendMessageW(core, message, Some(WPARAM(wparam as usize)), Some(LPARAM(lparam))) };
        let screen = |state: u8| {
            let said = POWERBROADCAST_SETTING { PowerSetting: GUID_SESSION_DISPLAY_STATUS, DataLength: 4, Data: [state] };
            tell(WM_POWERBROADCAST, PBT_POWERSETTINGCHANGE, &raw const said as isize)
        };
        assert!(moves() > 5);
        screen(0);
        assert_eq!(moves(), 0, "ekran wyłączony");
        tell(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, 0);
        screen(1);
        assert_eq!(moves(), 0, "ekran zablokowany");
        // Wiadomość przychodzi także w środku naszej pracy z oknami.
        remote.ask(|host| unsafe { SendMessageW(HWND(host.remote.window as _), WM_WTSSESSION_CHANGE, Some(WPARAM(WTS_SESSION_UNLOCK as usize)), None) });
        assert!(moves() > 5);
        // Bez niej wystarczy kliknięcie.
        screen(0);
        assert_eq!(moves(), 0);
        unsafe { SendMessageW(HWND(hwnd as _), WM_LBUTTONDOWN, Some(WPARAM(1)), Some(LPARAM(5))) };
        assert!(moves() > 5);

        remote.ask(|host| host.lose());
        assert!(moves() > 5);
        assert!(remote.ask(|host| host.lost.is_none() && host.revived > 0.0).unwrap());
        assert!(seen(HWND(hwnd as _), 200, 100)[0][2] > 100, "obraz wrócił");
        remote.post(Host::quit);
    }

    #[test]
    fn work_and_frames_go_on_while_windows_runs_its_own_loop() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        let remote = start().unwrap();
        let far = RECT { left: -20000, top: -20000, right: -19800, bottom: -19900 };
        remote.ask(move |host| {
            host.open(Spec::overlay("proba", "Próba", far), Mover { far: false, clicks: 0 }).unwrap();
            host.show("proba", true);
        });
        std::thread::sleep(Duration::from_millis(150));
        let (tell, hear) = mpsc::channel();
        let over = Arc::new(AtomicBool::new(false));
        let end = over.clone();
        remote.post(move |host| host.defer(move || unsafe {
            let (began, mut message) = (Instant::now(), MSG::default());
            while !end.load(SeqCst) && began.elapsed() < Duration::from_secs(5) {
                MsgWaitForMultipleObjectsEx(None, 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            tell.send(began.elapsed()).unwrap();
        }));
        // Zlecenie z odpowiedzią wraca, a ruch zaczęty w środku tamtej pętli dochodzi do końca.
        let before = remote.ask(|host| { host.with::<Mover, _>("proba", |stage| stage.view.far = true); host.spent }).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let after = remote.ask(|host| host.spent).unwrap();
        over.store(true, SeqCst);
        assert!(hear.recv().unwrap() < Duration::from_secs(4), "nikt nie dosięgnął wątku okien");
        assert!((5..=60).contains(&(after.frames - before.frames)), "{before:?} {after:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(remote.ask(|_| BEATS.get()), Some(0), "potem znów śpi");
        remote.post(Host::quit);
    }

    #[test]
    fn a_window_knows_whether_anybody_sees_it() {
        let remote = start().unwrap();
        let far = RECT { left: -20000, top: -20000, right: -19800, bottom: -19900 };
        let (told, hears) = std::sync::mpsc::channel();
        remote.ask(move |host| {
            host.open(Spec::overlay("oko", "Próba", far), Eyed(Vec::new(), told)).unwrap();
            for on in [true, true, false, true] {
                host.show("oko", on);
            }
            host.close("oko"); // zamykane też się dowiaduje
        }).unwrap();
        assert_eq!(hears.into_iter().last(), Some(vec![true, false, true, false]));
        remote.post(Host::quit);
    }

    /// Karta niższa od swojego okna.
    struct Low(f32);

    impl View for Low {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            cx.reach = (self.0 > 0.0).then(|| Rect { x: 0.0, y: 0.0, w: cx.size.w, h: self.0 });
            stack([blank().at(0.0, 0.0).size(200.0, 40.0).layer().id("card").fill(rgb(0xff0000))]).full()
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    #[test]
    fn a_hidden_window_keeps_no_pictures_and_an_empty_part_lets_clicks_through() {
        use windows::Win32::Graphics::Gdi::GetWindowRgnBox;
        let remote = start().unwrap();
        let hwnd = remote.ask(move |host| {
            let hwnd = host.open(Spec::overlay("karta", "Karta", FAR), Low(40.0)).unwrap();
            host.show("karta", true);
            hwnd.0 as isize
        }).unwrap();
        let hwnd = HWND(hwnd as _);
        let kept = || remote.ask(|host| { let skin = &host.windows[0].skin; (skin.kids.len(), skin.kids.iter().filter(|kid| kid.surface.is_some()).count(), host.spent.paints) }).unwrap();
        let shape = || { let mut r = RECT::default(); let kind = unsafe { GetWindowRgnBox(hwnd, &mut r) }; (kind.0 > 1).then_some(r.bottom) };
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        pause(100);
        let scale = remote.ask(|host| host.with::<Low, _>("karta", |stage| stage.cx.scale).unwrap()).unwrap();
        let tall = |v: f32| Some((v * scale).ceil() as i32);
        assert_eq!((kept().0, kept().1, shape()), (1, 1, tall(40.0)));
        assert_eq!(seen(hwnd, 200, 100)[20 * 200 + 20], [0, 0, 255, 255]);

        remote.ask(|host| host.show("karta", false)).unwrap();
        pause(50);
        let hidden = kept();
        assert_eq!((hidden.0, hidden.1), (0, 0));
        // Zmiana w schowanym oknie nic nie maluje, a pokazane od razu ma cały obraz.
        remote.ask(|host| host.with::<Low, _>("karta", |stage| stage.view.0 = 60.0)).unwrap();
        pause(50);
        assert_eq!(kept(), hidden);
        remote.ask(|host| host.show("karta", true)).unwrap();
        assert_eq!((kept().0, kept().1, shape()), (1, 1, tall(60.0)));
        pause(100);
        assert_eq!(seen(hwnd, 200, 100)[20 * 200 + 20], [0, 0, 255, 255]);
        remote.ask(|host| host.with::<Low, _>("karta", |stage| stage.view.0 = 0.0)).unwrap();
        pause(100);
        assert_eq!(shape(), None, "bez tego działa całe okno");

        // Alt+F4 pyta program, a bez niego zamyka okno.
        let (tell, hear) = mpsc::channel();
        remote.post(move |host| host.on_order(move |host, hwnd, order| std::mem::drop(tell.send((host.label(hwnd).map(str::to_owned), order)))));
        unsafe { SendMessageW(hwnd, WM_CLOSE, None, None) };
        assert_eq!(hear.recv_timeout(Duration::from_secs(2)).unwrap(), (Some("karta".to_owned()), Order::Close));
        assert!(unsafe { IsWindow(Some(hwnd)) }.as_bool());
        remote.post(Host::quit);
    }

    /// Zwykłe okno: belka z przyciskiem, a pod nią treść.
    struct Plain(Vec<&'static str>);

    impl View for Plain {
        type Msg = &'static str;
        fn view(&mut self, _: &mut Cx) -> Node<&'static str> {
            let button = blank().at(150.0, 10.0).size(20.0, 20.0).click("close").id("x");
            stack([blank().at(0.0, 0.0).size(200.0, 40.0).grip().id("bar").kid(button), blank().at(0.0, 40.0).size(200.0, 60.0).click("body").id("body")]).full()
        }
        fn update(&mut self, message: &'static str, cx: &mut Cx) {
            self.0.push(message);
            cx.orders.push(Order::Close);
        }
    }

    #[test]
    fn an_ordinary_window_is_held_by_its_bar_and_edges_and_is_all_ours() {
        let remote = start().unwrap();
        // Nigdy nie jest pokazane, więc powiększone i zwinięte też tylko udaje: Windows pyta o to styl okna.
        let hwnd = remote.ask(|host| {
            let least = Size { w: 120.0, h: 80.0 };
            let hwnd = host.open(Spec { quiet: false, top: false, app: Some(least), ..Spec::overlay("okno", "Okno", RECT { left: -20000, top: -20000, right: -19800, bottom: -19900 }) }, Plain(Vec::new())).unwrap();
            host.ready(0);
            hwnd.0 as isize
        }).unwrap();
        let hwnd = HWND(hwnd as _);
        let scale = remote.ask(|host| host.with::<Plain, _>("okno", |stage| stage.cx.scale).unwrap()).unwrap();
        let send = |message: u32, w: usize, l: isize| unsafe { SendMessageW(hwnd, message, Some(WPARAM(w)), Some(LPARAM(l))) }.0;
        let at = |x: f32, y: f32| {
            let mut corner = POINT::default();
            let _ = unsafe { ClientToScreen(hwnd, &mut corner) };
            let px = |v: f32| (v * scale) as i32;
            send(WM_NCHITTEST, 0, ((corner.x + px(x)) as u16 as isize) | (((corner.y + px(y)) as u16 as isize) << 16)) as u32
        };
        let inner = || { let mut r = RECT::default(); let _ = unsafe { GetClientRect(hwnd, &mut r) }; (r.right, r.bottom) };
        assert_eq!(inner(), (200, 100), "belkę i ramkę rysuje widok");
        if scale == 1.0 {
            assert_eq!([at(60.0, 20.0), at(160.0, 20.0), at(60.0, 70.0)], [HTCAPTION, HTCLIENT, HTCLIENT]);
            assert_eq!([at(1.0, 50.0), at(199.0, 50.0), at(100.0, 1.0), at(100.0, 99.0)], [HTLEFT, HTRIGHT, HTTOP, HTBOTTOM]);
            assert_eq!([at(1.0, 9.0), at(195.0, 1.0), at(9.0, 98.0), at(199.0, 99.0)], [HTTOPLEFT, HTTOPRIGHT, HTBOTTOMLEFT, HTBOTTOMRIGHT]);
        }
        let mut limits = MINMAXINFO::default();
        send(WM_GETMINMAXINFO, 0, &mut limits as *mut _ as isize);
        assert_eq!((limits.ptMinTrackSize.x, limits.ptMinTrackSize.y), ((120.0 * scale).round() as i32, (80.0 * scale).round() as i32));

        let style = |add: u32, take: u32| unsafe {
            let old = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            SetWindowLongPtrW(hwnd, GWL_STYLE, ((old | add) & !take) as isize);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        };
        let full = || remote.ask(|host| host.with::<Plain, _>("okno", |stage| (stage.cx.full, stage.cx.size)).unwrap()).unwrap();
        style(WS_MAXIMIZE.0, 0);
        let (x, y) = rim(hwnd);
        assert_eq!(inner(), (200 - 2 * x, 100 - 2 * y), "to, co wystaje poza ekran, jest puste");
        assert_eq!(full(), (true, Size { w: (200 - 2 * x) as f32 / scale, h: (100 - 2 * y) as f32 / scale }));
        assert_eq!(at(0.0, 20.0), HTCAPTION, "powiększonego się nie rozciąga");
        style(0, WS_MAXIMIZE.0);
        assert!(!full().0);
        assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());

        // Kliknięty przycisk na belce prosi program o zamknięcie.
        let (tell, hear) = mpsc::channel();
        remote.post(move |host| host.on_order(move |_, _, order| std::mem::drop(tell.send(order))));
        remote.ask(|host| [Pointer::Move(pt(160.0, 20.0)), Pointer::Down(Button::Left, pt(160.0, 20.0)), Pointer::Up(Button::Left, pt(160.0, 20.0))].into_iter().for_each(|what| host.poke("okno", what))).unwrap();
        assert_eq!(hear.recv_timeout(Duration::from_secs(2)).unwrap(), Order::Close);
        assert_eq!(remote.ask(|host| host.with::<Plain, _>("okno", |stage| stage.view.0.clone()).unwrap()).unwrap(), ["close"]);
        remote.post(Host::quit);
    }

    /* ---- czytnik ekranu, klawisze i pliki, w oknie, którego nigdy nie widać ---- */

    use crate::field::{Field, Input, Style};
    use windows::{core::implement, Win32::{System::Com::*, UI::Accessibility::*}};

    #[derive(Default)]
    struct Form {
        on: bool,
        level: f32,
        more: bool,
        words: Field,
        pass: Option<Field>,
        done: Vec<String>,
    }

    #[derive(Clone)]
    enum Act {
        Save,
        Turn,
        Level(f32),
        Pick,
        Words(Input),
        Pass(Input),
    }

    impl View for Form {
        type Msg = Act;
        fn view(&mut self, cx: &mut Cx) -> Node<Act> {
            let pass = self.pass.get_or_insert_with(|| Field::new().secret()).node(cx, &Style::default(), Act::Pass);
            column([
                blank().id("save").h(20.0).click(Act::Save).role(Role::Button, "Zapisz").tip("Na zawsze"),
                blank().id("on").h(20.0).click(Act::Turn).role(Role::Switch(self.on), "Dźwięki"),
                blank().id("level").h(20.0).role(Role::Slider, "Głośność").range(self.level, 0.0, 100.0).slide(Act::Level),
                blank().id("load").h(20.0).role(Role::Meter, "Procesor").value("12%"),
                blank().id("tab").h(20.0).click(Act::Pick).role(Role::Tab(self.more), "Pogoda"),
                self.words.node(cx, &Style::default(), Act::Words).h(20.0).role(Role::Input, "Nazwa"),
                pass.h(20.0).role(Role::Input, "Hasło"),
            ]).kids(self.more.then(|| blank().h(20.0).role(Role::Heading, "Nowe")))
        }
        fn update(&mut self, act: Act, cx: &mut Cx) {
            match act {
                Act::Save => self.done.push("zapisz".into()),
                Act::Turn => self.on = !self.on,
                Act::Level(to) => self.level = to,
                Act::Pick => self.more = true,
                Act::Words(input) => drop(self.words.take(input, cx)),
                Act::Pass(input) => drop(self.pass.as_mut().map(|pass| pass.take(input, cx))),
            }
        }
        fn key(&mut self, key: Key, _: &mut Cx) -> bool {
            let Key::Down(code @ (0x27 | 0xa6 | 0xa7), _) = key else { return false };
            self.done.push(format!("klawisz {code:x}"));
            true
        }
        fn drop(&mut self, drop: &Drop, _: &mut Cx) -> Effect {
            self.done.push(format!("{drop:?}"));
            if matches!(drop, Drop::Leave) { Effect::None } else { Effect::Copy }
        }
    }

    const FAR: RECT = RECT { left: -20000, top: -20000, right: -19800, bottom: -19800 };

    fn form(remote: &Remote) -> HWND {
        HWND(remote.ask(|host| {
            let spec = Spec { quiet: false, drops: true, ..Spec::overlay("form", "Formularz", FAR) };
            host.open(spec, Form { level: 40.0, words: { let mut field = Field::new(); field.set("stara"); field }, ..Form::default() }).unwrap().0 as isize
        }).unwrap() as _)
    }

    /// Okno jest ukryte, więc nikt go nie rysuje: klatkę robi próba.
    fn frame(remote: &Remote) {
        remote.ask(|host| host.ready(0)).unwrap();
        remote.ask(|_| ()).unwrap(); // to, co odłożono na po klatce, już się stało
    }

    fn form_with<R: Send + 'static>(remote: &Remote, look: impl FnOnce(&mut Form) -> R + Send + 'static) -> R {
        remote.ask(|host| host.with::<Form, _>("form", |stage| look(&mut stage.view)).unwrap()).unwrap()
    }

    #[implement(IUIAutomationFocusChangedEventHandler, IUIAutomationStructureChangedEventHandler)]
    struct Ear(mpsc::Sender<String>);

    impl IUIAutomationFocusChangedEventHandler_Impl for Ear_Impl {
        fn HandleFocusChangedEvent(&self, who: windows::core::Ref<'_, IUIAutomationElement>) -> Result<()> {
            let who = who.ok()?;
            // Słychać cały komputer, a próbę obchodzi tylko jej okno.
            if unsafe { who.CurrentProcessId()? } as u32 == std::process::id() {
                let _ = self.0.send(unsafe { who.CurrentName()? }.to_string());
            }
            Ok(())
        }
    }

    impl IUIAutomationStructureChangedEventHandler_Impl for Ear_Impl {
        fn HandleStructureChangedEvent(&self, _: windows::core::Ref<'_, IUIAutomationElement>, _: StructureChangeType, _: *const SAFEARRAY) -> Result<()> {
            let _ = self.0.send("inne".into());
            Ok(())
        }
    }

    #[test]
    fn a_screen_reader_sees_and_uses_a_window() {
        let remote = start().unwrap();
        let hwnd = form(&remote);
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            // Bez tego Windows przed każdą prośbą przenosi klawiaturę na element, a człowiek właśnie pracuje.
            uia.cast::<IUIAutomation2>().unwrap().SetAutoSetFocus(false).unwrap();
            let window = uia.ElementFromHandle(hwnd).unwrap();
            assert_eq!(window.CurrentName().unwrap(), "Formularz");
            let all = || { let found = window.FindAll(TreeScope_Descendants, &uia.CreateTrueCondition().unwrap()).unwrap(); (0..found.Length().unwrap()).map(|at| found.GetElement(at).unwrap()).collect::<Vec<_>>() };
            let items = all();
            let told: Vec<(String, UIA_CONTROLTYPE_ID)> = items.iter().map(|item| (item.CurrentName().unwrap().to_string(), item.CurrentControlType().unwrap())).collect();
            assert_eq!(told, [
                ("Zapisz", UIA_ButtonControlTypeId), ("Dźwięki", UIA_ButtonControlTypeId), ("Głośność", UIA_SliderControlTypeId), ("Procesor", UIA_ProgressBarControlTypeId),
                ("Pogoda", UIA_TabItemControlTypeId), ("Nazwa", UIA_EditControlTypeId), ("Hasło", UIA_EditControlTypeId),
            ].map(|(name, kind)| (name.to_string(), kind)));
            let find = |name: &str| &items[told.iter().position(|(one, _)| one == name).unwrap()];
            let r = find("Dźwięki").CurrentBoundingRectangle().unwrap();
            let scale = remote.ask(|host| host.with::<Form, _>("form", |stage| stage.cx.scale).unwrap()).unwrap();
            let tall = (20.0 * scale) as i32;
            assert_eq!((r.left, r.top, r.right, r.bottom - r.top), (FAR.left, FAR.top + tall, FAR.right, tall));
            assert_eq!(find("Zapisz").CurrentHelpText().unwrap(), "Na zawsze");
            assert!(uia.CompareElements(&uia.ElementFromHandle(hwnd).unwrap(), &window).unwrap().as_bool());

            // Każdy element daje tylko to, co umie.
            let has = |name: &str, pattern| find(name).GetCurrentPattern(pattern).is_ok();
            assert_eq!([has("Zapisz", UIA_InvokePatternId), has("Zapisz", UIA_TogglePatternId), has("Dźwięki", UIA_InvokePatternId), has("Procesor", UIA_ValuePatternId), has("Pogoda", UIA_SelectionItemPatternId)], [true, false, false, true, true]);
            find("Zapisz").GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).unwrap().Invoke().unwrap();
            let switch: IUIAutomationTogglePattern = find("Dźwięki").GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
            assert_eq!(switch.CurrentToggleState().unwrap(), ToggleState_Off);
            switch.Toggle().unwrap();
            let level: IUIAutomationRangeValuePattern = find("Głośność").GetCurrentPatternAs(UIA_RangeValuePatternId).unwrap();
            assert_eq!((level.CurrentValue().unwrap(), level.CurrentMaximum().unwrap(), level.CurrentIsReadOnly().unwrap().as_bool()), (40.0, 100.0, false));
            level.SetValue(70.0).unwrap();
            assert!(level.SetValue(170.0).is_err());
            let words: IUIAutomationValuePattern = find("Nazwa").GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
            assert_eq!(words.CurrentValue().unwrap(), "stara");
            words.SetValue(&"nowa".into()).unwrap();
            let pass: IUIAutomationValuePattern = find("Hasło").GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
            pass.SetValue(&"tajne".into()).unwrap();
            assert_eq!(form_with(&remote, |form| (form.done.clone(), form.on, form.level, form.words.text().to_owned(), form.pass.as_ref().unwrap().text().to_owned())), (vec!["zapisz".to_owned()], true, 70.0, "nowa".into(), "tajne".into()));
            frame(&remote);
            assert_eq!((switch.CurrentToggleState().unwrap(), level.CurrentValue().unwrap(), words.CurrentValue().unwrap().to_string()), (ToggleState_On, 70.0, "nowa".into()));
            assert_eq!((pass.CurrentValue().unwrap().to_string(), find("Hasło").CurrentIsPassword().unwrap().as_bool()), (String::new(), true), "hasła nie da się przeczytać");

            // O zmianach słyszy ten, kto o to poprosił.
            let (tell, hear) = mpsc::channel();
            let ear = windows::core::ComObject::new(Ear(tell));
            uia.AddFocusChangedEventHandler(None, &ear.to_interface::<IUIAutomationFocusChangedEventHandler>()).unwrap();
            uia.AddStructureChangedEventHandler(&window, TreeScope_Subtree, None, &ear.to_interface::<IUIAutomationStructureChangedEventHandler>()).unwrap();
            // Windows potrafi powtórzyć zdarzenie, a na zajętym komputerze także je zgubić. Wtedy robimy to samo jeszcze raz.
            let until = |what: &str, again: &dyn Fn()| {
                let heard = (0..5).any(|_| loop {
                    match hear.recv_timeout(Duration::from_secs(2)) {
                        Ok(heard) if heard == what => return true,
                        Ok(_) => {}
                        Err(_) => { again(); return false }
                    }
                });
                assert!(heard, "nie słychać: {what}");
            };
            frame(&remote);
            // Prawdziwej klawiatury nikt tu nie zabiera: okno tylko słyszy, że ją ma.
            SendMessageW(hwnd, WM_SETFOCUS, None, None);
            SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(9)), None);
            frame(&remote);
            until("Zapisz", &|| for message in [WM_KILLFOCUS, WM_SETFOCUS] {
                SendMessageW(hwnd, message, None, None);
                frame(&remote);
            });
            assert!(find("Zapisz").CurrentHasKeyboardFocus().unwrap().as_bool());
            let choose = || {
                find("Pogoda").GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).unwrap().Select().unwrap();
                frame(&remote);
            };
            choose();
            until("inne", &|| {
                remote.ask(|host| host.with::<Form, _>("form", |stage| stage.view.more = false)).unwrap();
                frame(&remote);
                choose();
            });
            let fresh = all();
            assert_eq!((fresh.len(), fresh[7].CurrentName().unwrap().to_string()), (8, "Nowe".into()));
            uia.RemoveAllEventHandlers().unwrap();

            let stale = fresh[7].clone();
            remote.ask(|host| host.close("form")).unwrap();
            assert!(stale.CurrentName().is_err(), "element zamkniętego okna nie istnieje");
        }
        remote.post(Host::quit);
    }

    #[test]
    fn keys_reach_a_field_in_a_window() {
        let remote = start().unwrap();
        let hwnd = form(&remote);
        frame(&remote);
        let send = |message, wparam: usize, lparam: isize| unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) };
        send(WM_SETFOCUS, 0, 0);
        remote.ask(|host| host.with::<Form, _>("form", |stage| stage.view.words.focus(&mut stage.cx))).unwrap();
        frame(&remote);
        for unit in "ż🙂".encode_utf16() {
            send(WM_CHAR, unit as usize, 0);
        }
        send(WM_CHAR, 0x7f, 0); // Ctrl+Backspace przysyła też taki znak
        assert_eq!(form_with(&remote, |form| form.words.text().to_owned()), "staraż🙂");
        send(WM_KEYDOWN, 8, 0);
        send(WM_KEYDOWN, 8, 1 << 30);
        assert_eq!(form_with(&remote, |form| form.words.text().to_owned()), "stara");
        // Windows wie, gdzie jest kursor, choć rysujemy go sami.
        let caret = remote.ask(|host| (host.windows[0].caret, host.windows[0].hidden)).unwrap();
        assert!(caret.0.is_some_and(|r| r.left > 10 && r.bottom > r.top) && !caret.1, "{caret:?}");
        // Klawisze z Altem i boczne przyciski myszy też dochodzą, a Alt+F4 dalej zamyka okno.
        remote.ask(|host| host.with::<Form, _>("form", |stage| stage.view.done.clear())).unwrap();
        for (message, wparam) in [(WM_SYSKEYDOWN, 0x27), (WM_SYSKEYUP, 0x12), (WM_SYSCHAR, 'd' as usize), (WM_XBUTTONUP, 1 << 16), (WM_XBUTTONUP, 2 << 16)] {
            send(message, wparam, 0);
        }
        assert_eq!(form_with(&remote, |form| form.done.clone()), ["klawisz 27", "klawisz a6", "klawisz a7"]);
        // Miganie kursora to dwie klatki na sekundę, a bez klawiatury nie ma żadnej. Okno stoi daleko poza ekranem.
        remote.ask(|host| {
            host.windows[0].pane.cx().blink = 400.0;
            host.show("form", true);
        }).unwrap();
        let count = |ms| {
            let frames = remote.ask(|host| host.spent.frames).unwrap();
            std::thread::sleep(Duration::from_millis(ms));
            remote.ask(|host| host.spent.frames).unwrap() - frames
        };
        std::thread::sleep(Duration::from_millis(100));
        let blinks = count(1300);
        assert!((2..=4).contains(&blinks), "{blinks}");
        send(WM_KILLFOCUS, 0, 0);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!((remote.ask(|host| host.windows[0].caret).unwrap(), count(600)), (None, 0));
        remote.post(Host::quit);
    }

    #[test]
    fn files_from_another_program_reach_the_view() {
        use windows::Win32::{System::{Memory::*, Ole::*, SystemServices::{MK_CONTROL, MK_LBUTTON}}, UI::Shell::{SHCreateDataObject, DROPFILES}};
        /// Lista plików w takiej postaci, jaką daje Eksplorator.
        fn data(files: &[&str]) -> IDataObject {
            unsafe {
                let units: Vec<u16> = files.iter().flat_map(|file| file.encode_utf16().chain([0])).chain([0]).collect();
                let memory = GlobalAlloc(GHND, size_of::<DROPFILES>() + units.len() * 2).unwrap();
                let to = GlobalLock(memory) as *mut DROPFILES;
                to.write_unaligned(DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() });
                (to.add(1) as *mut u16).copy_from_nonoverlapping(units.as_ptr(), units.len());
                let _ = GlobalUnlock(memory);
                let data: IDataObject = SHCreateDataObject(None, None, None).unwrap();
                let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
                data.SetData(&format, &STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: memory }, pUnkForRelease: std::mem::ManuallyDrop::new(None) }, true).unwrap();
                data
            }
        }
        let remote = start().unwrap();
        form(&remote);
        frame(&remote);
        let (tell, hear) = mpsc::channel();
        remote.post(move |host| {
            let (hwnd, scale) = (host.windows[0].hwnd, host.windows[0].pane.cx().scale);
            assert!(host.windows[0].drops, "okno zgłosiło się po pliki");
            // Windows woła to między zdarzeniami, a nie w środku naszej pracy.
            host.defer(move || unsafe {
                let target: IDropTarget = drop::Target::new(hwnd).into();
                let at = |x: f32, y: f32| POINTL { x: FAR.left + (x * scale) as i32, y: FAR.top + (y * scale) as i32 };
                let ask = |work: &dyn Fn(*mut DROPEFFECT)| { let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE; work(&mut effect); effect };
                let files = data(&["C:\\a.txt", "C:\\zażółć 🙂.png"]);
                let mut got = vec![ask(&|effect| target.DragEnter(&files, MK_LBUTTON, at(10.0, 10.0), effect).unwrap())];
                got.push(ask(&|effect| target.DragOver(MK_LBUTTON, at(10.0, 10.0), effect).unwrap()));
                got.push(ask(&|effect| target.DragOver(MK_LBUTTON | MK_CONTROL, at(20.0, 10.0), effect).unwrap()));
                got.push(ask(&|effect| target.Drop(&files, MK_LBUTTON, at(20.0, 10.0), effect).unwrap()));
                let _ = ask(&|effect| target.DragEnter(&files, MK_LBUTTON, at(10.0, 10.0), effect).unwrap());
                target.DragLeave().unwrap();
                // Bez plików widok o niczym się nie dowiaduje.
                let empty: IDataObject = SHCreateDataObject(None, None, None).unwrap();
                got.push(ask(&|effect| target.DragEnter(&empty, MK_LBUTTON, at(10.0, 10.0), effect).unwrap()));
                target.DragLeave().unwrap();
                tell.send(got).unwrap();
            });
        });
        assert_eq!(hear.recv().unwrap(), [DROPEFFECT_COPY, DROPEFFECT_COPY, DROPEFFECT_COPY, DROPEFFECT_COPY, DROPEFFECT_NONE]);
        let files = Rc::new(vec!["C:\\a.txt".to_owned(), "C:\\zażółć 🙂.png".to_owned()]);
        let (none, ctrl) = (Mods::default(), Mods { ctrl: true, ..Mods::default() });
        let whole = |r: f32| (r * 1000.0).round() / 1000.0;
        let done = form_with(&remote, |form| form.done.clone());
        assert_eq!(done.len(), 5, "to samo miejsce nie pyta widoku drugi raz: {done:?}");
        let scale = remote.ask(|host| host.windows[0].pane.cx().scale).unwrap();
        if whole(scale) == 1.0 {
            assert_eq!(done, [
                Drop::Over { at: pt(10.0, 10.0), files: files.clone(), mods: none }, Drop::Over { at: pt(20.0, 10.0), files: files.clone(), mods: ctrl }, Drop::Done { at: pt(20.0, 10.0), files: files.clone(), mods: none },
                Drop::Over { at: pt(10.0, 10.0), files, mods: none }, Drop::Leave,
            ].map(|drop| format!("{drop:?}")));
        }
        remote.post(Host::quit);
    }
}
