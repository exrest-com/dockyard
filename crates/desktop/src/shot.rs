//! Zrzut okna jako JPEG i przeliczanie jego pikseli z powrotem na ekran, a na życzenie także plik PNG w pełnym rozmiarze.

use crate::window;
use std::{
    ffi::c_void,
    fs::{self, OpenOptions},
    io::{self, Write},
    mem::size_of,
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    core::{Result, GUID},
    Win32::{
        Foundation::{E_FAIL, HGLOBAL, HWND, POINT, RECT},
        Graphics::{
            Gdi::{
                BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
                MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
                DIB_RGB_COLORS, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
            },
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR,
                GUID_WICPixelFormat32bppBGR, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
                WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
            },
        },
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::Com::{CoCreateInstance, StructuredStorage::CreateStreamOnHGlobal, CLSCTX_INPROC_SERVER, STREAM_SEEK_SET},
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{GetClientRect, GetWindowRect, WindowFromPoint},
        },
    },
};

/// Dłuższy bok zwykłego zrzutu.
pub const MAX_SIDE: i32 = 1280;
/// Zamiast długości boku: bez zmniejszania i bez strat, do zapisania w pliku.
pub const FULL: i32 = i32::MAX;
/// Rysuje także okna używające karty graficznej, np. przeglądarki.
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// Skąd pochodzi obraz: fragment ekranu i rozmiar po zmniejszeniu.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Okno, z którego zrobiono zrzut; 0 = cały monitor.
    pub window: isize,
    pub area: RECT,
    pub width: i32,
    pub height: i32,
    /// PNG zamiast JPEG.
    exact: bool,
}

impl Frame {
    fn new(window: isize, area: RECT, side: i32) -> Self {
        let (width, height) = fit(area.right - area.left, area.bottom - area.top, side);
        Frame { window, area, width, height, exact: side == FULL }
    }

    /// Piksel obrazu → piksel ekranu. Okno mogło się od tego czasu przesunąć (`now`).
    pub fn to_screen(self, x: i32, y: i32, now: RECT) -> std::result::Result<(i32, i32), String> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return Err(format!("[{x},{y}] is outside the last screenshot ({}x{})", self.width, self.height));
        }
        let size = |r: RECT| (r.right - r.left, r.bottom - r.top);
        if size(now) != size(self.area) {
            return Err("the window changed size since the last screenshot, take a new one".into());
        }
        // Środek piksela, bo przy zmniejszeniu jeden piksel obrazu to kilka pikseli ekranu.
        let scale = |v: i32, full: i32, small: i32| ((2 * v as i64 + 1) * full as i64 / (2 * small as i64)) as i32;
        let (full_w, full_h) = size(self.area);
        Ok((now.left + scale(x, full_w, self.width), now.top + scale(y, full_h, self.height)))
    }
}

fn fit(width: i32, height: i32, side: i32) -> (i32, i32) {
    let longest = width.max(height).max(1);
    if longest <= side {
        return (width, height);
    }
    let shrink = |full: i32| ((full as i64 * side as i64 / longest as i64) as i32).max(1);
    (shrink(width), shrink(height))
}

/// Obraz samego okna, także gdy coś je zasłania; `None` zamiast obrazu, gdy okno się nie narysowało.
/// Gry na prośbę o narysowanie oddają czerń albo biel, więc tę na wierzchu bierzemy z ekranu.
/// Może zawisnąć razem z programem, więc wołać tylko na wątku, na który nikt nie musi czekać.
pub fn of_window(hwnd: HWND, side: i32, game: bool) -> Result<(Frame, Option<Vec<u8>>)> {
    let area = window::frame(hwnd);
    let frame = Frame::new(window::id(hwnd), area, side);
    let mut outer = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut outer) }?;
    let inside = client(hwnd);
    // Wnętrze liczymy względem obrazu, bo puste wnętrze w narysowanej ramce to też brak obrazu.
    let within = |origin: RECT| RECT {
        left: inside.left - origin.left,
        top: inside.top - origin.top,
        right: inside.right - origin.left,
        bottom: inside.bottom - origin.top,
    };
    let screen = || from_screen(area).ok().filter(|canvas| canvas.only_color(within(area)).is_none());
    let screen_first = game && window::in_front(hwnd);
    if screen_first {
        if let Some(canvas) = screen() {
            return Ok((frame, Some(canvas.image(0, 0, &frame)?)));
        }
    }
    let canvas = Canvas::new(outer.right - outer.left, outer.bottom - outer.top)?;
    let drawn = unsafe { PrintWindow(hwnd, canvas.dc, PW_RENDERFULLCONTENT) }.as_bool();
    // Programy nieznające skalowania rysują się mniejsze, więc piksele by się nie zgadzały.
    let scaled = window::scale_differs(hwnd, unsafe { GetDpiForWindow(hwnd) });
    let color = canvas.only_color(within(outer));
    let print = || canvas.image(area.left - outer.left, area.top - outer.top, &frame);
    if drawn && !scaled && color.is_none() {
        return Ok((frame, Some(print()?)));
    }
    // Gry i część odtwarzaczy nie rysują się na żądanie; zostaje to, co widać na ekranie.
    if !screen_first && !is_covered(hwnd, area) {
        if let Some(canvas) = screen() {
            return Ok((frame, Some(canvas.image(0, 0, &frame)?)));
        }
    }
    // Zwykły program bywa jednobarwny, np. pusta kartka, ale czerń to zawsze brak obrazu.
    let plain = drawn && !scaled && !game && color.is_some_and(|c| c != [0, 0, 0]);
    Ok((frame, plain.then(print).transpose()?))
}

/// Wnętrze okna w pikselach ekranu.
fn client(hwnd: HWND) -> RECT {
    let mut size = RECT::default();
    let mut corner = POINT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut size);
        let _ = ClientToScreen(hwnd, &mut corner);
    }
    RECT { left: corner.x, top: corner.y, right: corner.x + size.right, bottom: corner.y + size.bottom }
}

/// Na ekranie widać w tym miejscu inny program, więc nie wolno go pokazać jako to okno.
fn is_covered(hwnd: HWND, area: RECT) -> bool {
    let at = |start: i32, end: i32, part: i32| start + (end - start) * part / 4;
    (1..4).flat_map(|x| (1..4).map(move |y| (x, y))).any(|(x, y)| {
        let point = POINT { x: at(area.left, area.right, x), y: at(area.top, area.bottom, y) };
        let top = window::root(unsafe { WindowFromPoint(point) });
        !top.is_invalid() && top != hwnd && !window::owned_by(top, hwnd)
    })
}

/// Cały monitor, na którym leży okno.
pub fn of_monitor(near: HWND, side: i32) -> Result<(Frame, Vec<u8>)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(near, MONITOR_DEFAULTTONEAREST), &mut info) }.ok()?;
    let frame = Frame::new(0, info.rcMonitor, side);
    let image = from_screen(info.rcMonitor)?.image(0, 0, &frame)?;
    Ok((frame, image))
}

fn from_screen(area: RECT) -> Result<Canvas> {
    let canvas = Canvas::new(area.right - area.left, area.bottom - area.top)?;
    unsafe {
        let screen = GetDC(None);
        let copied = BitBlt(
            canvas.dc, 0, 0, canvas.width, canvas.height, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, screen);
        copied?;
    }
    Ok(canvas)
}

/// Bitmapa 32-bitowa, do której rysuje Windows, a my czytamy jej piksele.
struct Canvas {
    dc: HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Result<Self> {
        if width <= 0 || height <= 0 || width as i64 * height as i64 > 100_000_000 {
            return Err(E_FAIL.into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // ujemna = wiersze od góry
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            Ok(Canvas { dc, bitmap, bits: bits as *mut u8, width, height })
        }
    }

    fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, self.width as usize * self.height as usize * 4) }
    }

    /// Kolor fragmentu, jeśli cały jest jednobarwny; pusty fragment liczy się jak czarny.
    fn only_color(&self, part: RECT) -> Option<[u8; 3]> {
        let columns = part.left.clamp(0, self.width) as usize..part.right.clamp(0, self.width) as usize;
        let mut rows = part.top.clamp(0, self.height) as usize..part.bottom.clamp(0, self.height) as usize;
        if columns.is_empty() || rows.is_empty() {
            return Some([0, 0, 0]);
        }
        let pixels = self.pixels().as_chunks::<4>().0;
        let color = |p: &[u8; 4]| [p[0], p[1], p[2]];
        let first = color(&pixels[rows.start * self.width as usize + columns.start]);
        let row = |y: usize| &pixels[y * self.width as usize..][columns.clone()];
        rows.all(|y| row(y).iter().all(|p| color(p) == first)).then_some(first)
    }

    /// Wycina fragment od (x, y), zmniejsza do rozmiaru z `frame` i pakuje do JPEG albo PNG.
    fn image(&self, x: i32, y: i32, frame: &Frame) -> Result<Vec<u8>> {
        let stride = self.width as usize * 4;
        let start = y.max(0) as usize * stride + x.max(0) as usize * 4;
        let width = (frame.area.right - frame.area.left).min(self.width - x.max(0));
        let height = (frame.area.bottom - frame.area.top).min(self.height - y.max(0));
        if width <= 0 || height <= 0 {
            return Err(E_FAIL.into());
        }
        encode(&self.pixels()[start..], width, height, stride, frame)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn encode(pixels: &[u8], width: i32, height: i32, stride: usize, frame: &Frame) -> Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        // Ostatni wiersz wycinka kończy się przed końcem bitmapy, więc bierzemy tylko tyle, ile trzeba.
        let needed = stride * (height as usize - 1) + width as usize * 4;
        let format = &GUID_WICPixelFormat32bppBGR;
        let source =
            wic.CreateBitmapFromMemory(width as u32, height as u32, format, stride as u32, &pixels[..needed])?;
        let small = wic.CreateBitmapScaler()?;
        small.Initialize(&source, frame.width as u32, frame.height as u32, WICBitmapInterpolationModeFant)?;
        let plain = wic.CreateFormatConverter()?;
        let mut kind: GUID = GUID_WICPixelFormat24bppBGR;
        plain.Initialize(&small, &kind, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;

        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let format = if frame.exact { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg };
        let encoder = wic.CreateEncoder(format, ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut image = None;
        encoder.CreateNewFrame(&mut image, ptr::null_mut())?;
        let image = image.ok_or(windows::core::Error::from(E_FAIL))?;
        image.Initialize(None)?;
        image.SetSize(frame.width as u32, frame.height as u32)?;
        image.SetPixelFormat(&mut kind)?;
        let plain: IWICBitmapSource = windows::core::Interface::cast(&plain)?;
        image.WriteSource(&plain, ptr::null())?;
        image.Commit()?;
        encoder.Commit()?;

        let mut end = 0;
        stream.Seek(0, windows::Win32::System::Com::STREAM_SEEK_END, Some(&mut end))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0u8; end as usize];
        let mut read = 0;
        stream.Read(bytes.as_mut_ptr() as *mut c_void, bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

/// Zapisuje obraz pod nową nazwą. Istniejącego pliku nie zastępuje, tylko dopisuje numer: „Zrzut (2).png”.
pub fn save(folder: &Path, name: &str, png: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for number in 1..1000 {
        let name = if number == 1 { format!("{name}.png") } else { format!("{name} ({number}).png") };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => return file.write_all(png).map(|()| path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn small_images_map_one_to_one() {
        let area = rect(-1920, 200, -1120, 800);
        let frame = Frame::new(1, area, MAX_SIDE);
        assert_eq!((frame.width, frame.height), (800, 600));
        assert_eq!(frame.to_screen(0, 0, area), Ok((-1920, 200)));
        assert_eq!(frame.to_screen(799, 599, area), Ok((-1121, 799)));
    }

    #[test]
    fn shrunk_images_hit_the_middle_of_the_source_pixels() {
        let area = rect(-3840, -100, 0, 2060); // monitor 4K na lewo od głównego
        let frame = Frame::new(0, area, MAX_SIDE);
        assert_eq!((frame.width, frame.height), (1280, 720));
        assert_eq!(frame.to_screen(0, 0, area), Ok((-3839, -99)));
        assert_eq!(frame.to_screen(1279, 719, area), Ok((-2, 2058)));
    }

    #[test]
    fn follows_a_moved_window_but_not_a_resized_one() {
        let frame = Frame::new(1, rect(0, 0, 400, 300), MAX_SIDE);
        assert_eq!(frame.to_screen(10, 20, rect(-50, 70, 350, 370)), Ok((-40, 90)));
        assert!(frame.to_screen(10, 20, rect(0, 0, 500, 300)).is_err());
        assert!(frame.to_screen(400, 20, rect(0, 0, 400, 300)).is_err());
        assert!(frame.to_screen(-1, 20, rect(0, 0, 400, 300)).is_err());
    }

    #[test]
    fn encodes_and_shrinks() {
        let _com = crate::link::Com::new(crate::link::Apartment::Multi);
        let canvas = Canvas::new(2000, 1000).unwrap();
        let all = rect(0, 0, 2000, 1000);
        assert_eq!(canvas.only_color(all), Some([0, 0, 0]));
        // Narysowana ramka nie zmienia tego, że wnętrze jest puste.
        unsafe { *canvas.bits.add(4 * 2000 * 5 + 4) = 200 };
        assert_eq!(canvas.only_color(all), None);
        assert_eq!(canvas.only_color(rect(0, 30, 2000, 1000)), Some([0, 0, 0]));
        let jpeg = canvas.image(0, 0, &Frame::new(0, all, MAX_SIDE)).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
        // Rozmiar w PNG leży zawsze w tym samym miejscu, zapisany od najstarszego bajtu.
        let png = canvas.image(0, 0, &Frame::new(0, all, FULL)).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(png[16..24], [2000u32.to_be_bytes(), 1000u32.to_be_bytes()].concat());
    }

    #[test]
    fn saved_pictures_never_replace_each_other() {
        let folder = std::env::temp_dir().join(format!("dockyard-zrzuty-{}", std::process::id()));
        let paths = [b"raz", b"dwa"].map(|image| save(&folder, "Zrzut", image).unwrap());
        let read = paths.each_ref().map(|path| fs::read(path).unwrap());
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(paths, [folder.join("Zrzut.png"), folder.join("Zrzut (2).png")]);
        assert_eq!(read, [b"raz", b"dwa"]);
    }
}
