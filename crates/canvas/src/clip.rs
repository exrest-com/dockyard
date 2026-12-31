//! Obrazek ze schowka: zrzut ekranu, grafika skopiowana ze strony albo plik skopiowany w folderze.

use crate::{gfx::Picture, ime::Open};
use windows::{
    core::w,
    Win32::{
        Foundation::{HGLOBAL, HWND},
        System::{
            DataExchange::{GetClipboardData, RegisterClipboardFormatW},
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_DIB, CF_HDROP},
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
};

/// Większe i tak trafiają na mały kwadrat, a czyta się je w pamięci.
const MOST: u32 = 2048;
/// Tyle może ważyć skopiowany plik.
const HEAVY: u64 = 40 << 20;

pub fn picture(owner: HWND) -> Option<Picture> {
    let bytes = {
        let _open = Open::new(owner)?;
        // PNG pamięta przezroczystość, a zwykła bitmapa nie, więc ma pierwszeństwo.
        let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        copy(png).or_else(|| bitmap(&copy(CF_DIB.0 as u32)?)).or_else(file)
    }; // schowek jest już wolny, a rozpakowanie trwa
    Picture::decode(&bytes?, MOST)
}

fn copy(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let from = GlobalLock(memory) as *const u8;
        if from.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(from, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        (!bytes.is_empty()).then_some(bytes)
    }
}

/// Pierwszy ze skopiowanych plików.
fn file() -> Option<Vec<u8>> {
    let path = unsafe {
        let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
        let mut path = vec![0; DragQueryFileW(drop, 0, None) as usize + 1];
        let len = DragQueryFileW(drop, 0, Some(&mut path)) as usize;
        String::from_utf16(&path[..len]).ok()?
    };
    std::fs::metadata(&path).ok().filter(|about| about.is_file() && about.len() <= HEAVY)?;
    std::fs::read(path).ok()
}

/// W schowku bitmapa leży bez nagłówka pliku. Dopisujemy go, żeby przeczytał ją zwykły dekoder.
fn bitmap(dib: &[u8]) -> Option<Vec<u8>> {
    let number = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let (header, depth, packing, colors) = (number(0)?, number(12)? >> 16, number(16)?, number(32)?);
    if header < 40 || header as usize > dib.len() {
        return None;
    }
    // Za krótkim nagłówkiem mogą jeszcze stać maski kolorów, a za nim paleta.
    let masks = match (header, packing) {
        (40, 3) => 12,
        (40, 6) => 16,
        _ => 0,
    };
    let palette = if colors == 0 && depth <= 8 { 1 << depth } else { colors.min(256) };
    let start = 14 + header + masks + palette * 4;
    let mut file = Vec::with_capacity(dib.len() + 14);
    file.extend(b"BM");
    file.extend((dib.len() as u32 + 14).to_le_bytes());
    file.extend([0; 4]);
    file.extend(start.to_le_bytes());
    file.extend(dib);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dib(packing: u32, extra: &[u8]) -> Vec<u8> {
        let mut dib = Vec::new();
        for number in [40u32, 2, 1, 1 | 32 << 16, packing, 8, 0, 0, 0, 0] {
            dib.extend(number.to_le_bytes());
        }
        dib.extend(extra);
        dib.extend([0, 0, 255, 0, 255, 0, 0, 0]); // czerwony i niebieski, w kolejności BGR
        dib
    }

    /// Tak leży w schowku zrzut ekranu. Prawdziwego schowka próba nie rusza.
    #[test]
    fn a_screenshot_is_read_with_or_without_colour_masks() {
        let masks: Vec<u8> = [0x00ff0000u32, 0x0000ff00, 0x000000ff].into_iter().flat_map(u32::to_le_bytes).collect();
        for dib in [dib(0, &[]), dib(3, &masks)] {
            let picture = Picture::decode(&bitmap(&dib).unwrap(), MOST).unwrap();
            assert_eq!((picture.w, picture.h), (2, 1));
            assert_eq!(picture.data[..], [0, 0, 255, 255, 255, 0, 0, 255], "kolory i pełne krycie");
        }
    }

    #[test]
    fn rubbish_is_not_a_picture() {
        assert!(bitmap(b"").is_none() && bitmap(&[9; 20]).is_none());
        let cut = &dib(0, &[])[..44];
        assert!(bitmap(cut).is_none_or(|file| Picture::decode(&file, MOST).is_none()));
    }
}
