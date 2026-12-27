//! Powłoka Windows: lista zainstalowanych aplikacji, ikony i uruchamianie.

use crate::{config::Item, win};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    ffi::c_void, mem::size_of, os::windows::process::CommandExt, path::Path, process::Command, thread,
    time::Duration,
};
use tauri::image::Image;
use windows::{
    core::{Error, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, E_FAIL, SIZE},
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
        },
        Storage::EnhancedStorage::{PKEY_FileDescription, PKEY_Link_TargetParsingPath},
        System::Com::{
            CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
            COINIT_DISABLE_OLE1DDE,
        },
        UI::{
            Shell::{
                BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
                SHCreateItemFromParsingName, ShellExecuteExW, SEE_MASK_FLAG_NO_UI,
                SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SIGDN, SIGDN_NORMALDISPLAY,
                SIGDN_PARENTRELATIVEPARSING, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
            },
            WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO, SW_SHOWNORMAL},
        },
    },
};

pub const APPS_FOLDER: &str = "shell:AppsFolder";

/// Inicjuje COM na bieżącym wątku i sprząta po wyjściu z zakresu.
pub struct Com(bool);

impl Com {
    pub fn new() -> Self {
        let flags = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
        Com(unsafe { CoInitializeEx(None, flags) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Result<String> {
    unsafe {
        let raw: PWSTR = item.GetDisplayName(kind)?;
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Ok(text)
    }
}

/// To samo, co „Wszystkie aplikacje” w menu Start: programy klasyczne i te ze Sklepu.
pub fn list_apps() -> Result<Vec<Item>> {
    let _com = Com::new();
    let mut apps = Vec::new();
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(APPS_FOLDER), None)?;
        let entries: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            let mut fetched = 0;
            let _ = entries.Next(&mut slot, Some(&mut fetched));
            let Some(item) = slot[0].take().filter(|_| fetched == 1) else { break };
            let (Ok(name), Ok(id)) = (
                display_name(&item, SIGDN_NORMALDISPLAY),
                display_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            if !is_noise(&name, &id) {
                apps.push(Item { name, target: format!("{APPS_FOLDER}\\{id}") });
            }
        }
    }
    Ok(apps)
}

/// Deinstalatory i linki do stron WWW, które instalatory wrzucają do menu Start.
fn is_noise(name: &str, id: &str) -> bool {
    let name = name.to_lowercase();
    id.starts_with("http") || ["uninstall", "odinstaluj", "deinstal"].iter().any(|w| name.contains(w))
}

/// Czy wpis ze Startu prowadzi do pliku, który jest na dysku. Po odinstalowanym programie zostaje czasem sam skrót.
pub fn is_there(target: &str) -> bool {
    let _com = Com::new();
    let read = || unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let raw = item.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let path = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Some(path)
    };
    // Programy ze Sklepu nie mają ścieżki, a dysku sieciowego lepiej nie pytać.
    read().is_none_or(|path| path.get(1..3) != Some(r":\") || Path::new(&path).exists())
}

/// Nazwa i `target` aplikacji ze Startu o podanym AppUserModelID, o ile taka istnieje.
pub fn app_by_id(id: &str) -> Option<Item> {
    let target = format!("{APPS_FOLDER}\\{id}");
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(&target), None).ok()?;
        Some(Item { name: display_name(&item, SIGDN_NORMALDISPLAY).ok()?, target })
    }
}

/// Program spoza menu Start: nazwa z opisu w pliku exe, a gdy go brak — nazwa pliku.
pub fn app_by_exe(path: &str) -> Item {
    let described = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None)
            .and_then(|item| item.GetString(&PKEY_FileDescription))
            .ok()
            .map(|raw| {
                let text = String::from_utf16_lossy(raw.as_wide());
                CoTaskMemFree(Some(raw.0 as *const c_void));
                text
            })
    };
    let stem = || Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = described.filter(|d| !d.trim().is_empty()).unwrap_or_else(stem);
    Item { name, target: path.to_owned() }
}

pub fn launch(target: &str) -> Result<()> {
    let _com = Com::new();
    let file = HSTRING::from(target);
    // Program uruchamiany wprost z exe dostaje swój folder jako katalog roboczy, jak w Eksploratorze.
    let folder = Path::new(target)
        .parent()
        .filter(|p| !target.starts_with("shell:") && p.is_dir())
        .map(|p| HSTRING::from(p.as_os_str()));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    win::claim_foreground();
    unsafe {
        match ShellExecuteExW(&mut info) {
            // Użytkownik kliknął „Nie” w oknie UAC — to nie błąd.
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
            other => other,
        }
    }
}

/// Otwiera folder z zaznaczonym plikiem.
pub fn reveal(path: &str) -> std::result::Result<(), String> {
    // Eksplorator czyta to po swojemu: cudzysłów musi objąć samą ścieżkę, nie cały argument.
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map(drop)
        .map_err(|e| words::say!("Nie udało się otworzyć folderu: {e}", "The folder could not be opened: {e}"))
}

pub fn icon_png(target: &str, size: i32) -> Result<Vec<u8>> {
    image_png(target, size, SIIGBF_ICONONLY, 8)
}

pub fn thumbnail_png(path: &str) -> Result<Vec<u8>> {
    image_png(path, 640, SIIGBF_THUMBNAILONLY, 8)
}

/// Miniatura pliku na liście. Większość plików jej nie ma, więc pytamy raz: czekanie zajęłoby kolejkę innym.
pub fn preview_png(path: &str, size: i32) -> Result<Vec<u8>> {
    image_png(path, size, SIIGBF_THUMBNAILONLY, 0)
}

fn image_png(target: &str, size: i32, kind: SIIGBF, patience: u64) -> Result<Vec<u8>> {
    let _com = Com::new();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
        // Przy pierwszym odczycie Windows bywa niegotowy i zgłasza błąd, choć ikona istnieje.
        let mut tries = 0;
        let bitmap = loop {
            match factory.GetImage(SIZE { cx: size, cy: size }, kind) {
                Err(_) if tries < patience => {
                    tries += 1;
                    thread::sleep(Duration::from_millis(60 * tries));
                }
                other => break other?,
            }
        };
        let pixels = read_pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (width, height, mut bgra) = pixels?;
        to_straight_rgba(&mut bgra);
        let small = if kind == SIIGBF_ICONONLY && width == height { without_frame(width, &bgra) } else { None };
        let png = match small {
            Some((side, rgba)) => encode_png(side, side, &rgba),
            None => encode_png(width, height, &bgra),
        };
        png.ok_or_else(|| Error::from(E_FAIL))
    }
}

/// Gdy program nie ma dużej ikony, Windows rysuje małą na środku pustego kwadratu z cienką ramką. Zostawiamy sam środek.
fn without_frame(side: u32, rgba: &[u8]) -> Option<(u32, Vec<u8>)> {
    const SMALL: u32 = 48;
    let gap = side.checked_sub(SMALL)? / 2;
    let line = side / 40 + 2;
    let at = |x: u32, y: u32| ((y * side + x) * 4) as usize;
    let around = |depth: u32, from: u32| (from..side - from).flat_map(move |i| [(i, depth), (i, side - 1 - depth), (depth, i), (side - 1 - depth, i)]);
    let framed = around(0, side / 4).all(|(x, y)| (1..=128).contains(&rgba[at(x, y) + 3]));
    if line >= gap || !framed || !(line..gap).all(|depth| around(depth, depth).all(|(x, y)| rgba[at(x, y) + 3] == 0)) {
        return None;
    }
    let kept = (SMALL * 4 / 3).min(side - 2 * line);
    let from = (side - kept) / 2;
    let rows = (from..from + kept).flat_map(|y| &rgba[at(from, y)..at(from + kept, y)]);
    Some((kept, rows.copied().collect()))
}

/// Ikona naszego okna z obrazka wbudowanego w program.
pub fn window_icon(png: &[u8]) -> Option<Image<'static>> {
    let mut reader = png::Decoder::new(png).read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).ok()?;
    let right = info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight;
    right.then(|| Image::new_owned(rgba, info.width, info.height))
}

pub fn data_uri(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

pub fn from_data_uri(uri: &str) -> Vec<u8> {
    uri.split_once(',').and_then(|(_, data)| STANDARD.decode(data).ok()).unwrap_or_default()
}

/// Ikona z zasobnika. Uchwyt należy do innego programu, więc niczego w nim nie zwalniamy.
pub fn hicon_png(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let color = read_pixels(info.hbmColor);
        let mask = read_pixels(info.hbmMask);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());

        let Ok((width, height, mut pixels)) = color else {
            return mono_png(&mask.ok()?);
        };
        let has_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
        for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
            p.swap(0, 2);
            if !has_alpha {
                // Stary format: przezroczystość jest w osobnej masce, biel = przezroczyste.
                let hidden = mask.as_ref().is_ok_and(|(_, _, m)| m.get(i * 4) == Some(&255));
                p[3] = if hidden { 0 } else { 255 };
            }
        }
        encode_png(width, height, &pixels)
    }
}

/// Ikona czarno-biała to jedna bitmapa: u góry maska przezroczystości, pod nią kolor.
fn mono_png((width, height, data): &(u32, u32, Vec<u8>)) -> Option<Vec<u8>> {
    let (mask, color) = data.split_at(data.len() / 2);
    let pixels = mask.chunks_exact(4).zip(color.chunks_exact(4));
    let rgba: Vec<u8> = pixels.flat_map(|(m, c)| [c[2], c[1], c[0], 255 - m[0]]).collect();
    encode_png(*width, height / 2, &rgba)
}

unsafe fn read_pixels(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>)> {
    let mut shape = BITMAP::default();
    let read = GetObjectW(
        bitmap.into(),
        size_of::<BITMAP>() as i32,
        Some(&mut shape as *mut _ as *mut c_void),
    );
    let (width, height) = (shape.bmWidth, shape.bmHeight.abs());
    if read == 0 || width <= 0 || height <= 0 {
        return Err(E_FAIL.into());
    }

    let mut info = BITMAPINFO {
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
    let mut data = vec![0u8; (width * height * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(
        dc,
        bitmap,
        0,
        height as u32,
        Some(data.as_mut_ptr() as *mut c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, dc);
    if lines == 0 {
        return Err(E_FAIL.into());
    }
    Ok((width as u32, height as u32, data))
}

/// BGRA z powłoki → RGBA dla PNG, z uwzględnieniem trzech wariantów kanału alfa.
fn to_straight_rgba(data: &mut [u8]) {
    let opaque = data.chunks_exact(4).all(|p| p[3] == 0); // stara ikona bez alfy
    let premultiplied = data.chunks_exact(4).all(|p| p[0].max(p[1]).max(p[2]) <= p[3]);
    for p in data.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        } else if premultiplied && p[3] != 0 {
            let alpha = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if width * height > 512 * 512 {
        encoder.set_compression(png::Compression::Fast); // duży podgląd ma się pokazać od razu, a nie być mały
    }
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(rgba).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_variants() {
        // BGRA: premultiplikowany półprzezroczysty czerwony wraca do pełnej czerwieni
        let mut soft = [0, 0, 128, 128];
        to_straight_rgba(&mut soft);
        assert_eq!(soft, [255, 0, 0, 128]);
        // kolor jaśniejszy niż alfa = już bez premultiplikacji
        let mut straight = [0, 0, 200, 100];
        to_straight_rgba(&mut straight);
        assert_eq!(straight, [200, 0, 0, 100]);
        // stara ikona bez kanału alfa
        let mut legacy = [10, 20, 30, 0];
        to_straight_rgba(&mut legacy);
        assert_eq!(legacy, [30, 20, 10, 255]);
    }

    #[test]
    fn small_icon_loses_the_frame_windows_draws_around_it() {
        for (side, kept) in [(64, 58), (96, 64), (128, 64), (256, 64)] {
            let gap = (side - 48) / 2;
            let draw = |icon: u32, frame: u8| -> Vec<u8> {
                let alpha = |x: u32, y: u32| match [x, y].iter().map(|&at| at.min(side - 1 - at)).min() {
                    Some(0) => frame,
                    Some(depth) if depth >= icon => 255,
                    _ => 0,
                };
                (0..side * side).flat_map(|i| [9, 9, 9, alpha(i % side, i / side)]).collect()
            };
            let (now, rgba) = without_frame(side, &draw(gap, 40)).unwrap();
            assert_eq!((now, rgba.len() as u32), (kept, kept * kept * 4));
            assert_eq!(rgba.chunks_exact(4).filter(|pixel| pixel[3] == 255).count(), 48 * 48);
            assert_eq!(without_frame(side, &draw(gap, 0)), None); // mała, ale taka ma być
            assert_eq!(without_frame(side, &draw(gap, 255)), None); // własna ramka programu
            assert_eq!(without_frame(side, &draw(1, 40)), None); // zwykła ikona z cieniem na brzegu
        }
        assert_eq!(without_frame(32, &[40; 32 * 32 * 4]), None);
    }

    #[test]
    fn monochrome_icon() {
        // 1×1: maska czarna (widoczny), kolor biały
        let png = mono_png(&(1, 2, vec![0, 0, 0, 0, 255, 255, 255, 0])).unwrap();
        let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
        let mut pixel = [0; 4];
        reader.next_frame(&mut pixel).unwrap();
        assert_eq!(pixel, [255, 255, 255, 255]);
    }

    /// Skrót świeżo skopiowany na półkę musi od razu mieć ikonę. Sprawdza skróty z tego komputera.
    #[test]
    #[ignore]
    fn fresh_copies_of_shortcuts_have_icons() {
        let dir = std::env::temp_dir().join(format!("dockyard-ikony-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let home = std::env::var("USERPROFILE").unwrap();
        let mut bad = Vec::new();
        for folder in [format!("{home}\\Desktop"), "C:\\Users\\Public\\Desktop".into()] {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let copy = dir.join(entry.file_name());
                if entry.path().is_dir() || std::fs::write(&copy, std::fs::read(entry.path()).unwrap_or_default()).is_err() {
                    continue;
                }
                let start = std::time::Instant::now();
                let result = icon_png(copy.to_str().unwrap(), 64);
                let ms = start.elapsed().as_millis();
                if result.is_err() || ms > 300 {
                    bad.push(format!("{:?} {ms} ms {:?}", entry.file_name(), result.err()));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn installed_apps_have_names_and_icons() {
        let apps = list_apps().unwrap();
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|a| !a.name.is_empty() && a.target.starts_with(APPS_FOLDER)));
        assert!(icon_png(&apps[0].target, 64).unwrap().starts_with(b"\x89PNG"));
    }
}
