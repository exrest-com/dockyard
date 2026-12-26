//! Schowek wspólny z Eksploratorem Windows: wytnij, kopiuj i wklej działają między oknami.

use crate::{path, Reply};
use serde::Serialize;
use std::{ptr, slice, thread, time::Duration};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE},
        },
        UI::{
            Shell::{DragQueryFileW, CFSTR_PREFERREDDROPEFFECT, HDROP},
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE},
        },
    },
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Clip {
    pub paths: Vec<String>,
    /// Wycięte, więc wklejenie je przeniesie.
    pub cut: bool,
}

pub fn copy(paths: &[String], cut: bool) -> Reply<()> {
    let paths = usable(paths)?;
    let (files, effect) = (file_list(&paths), effect(cut));
    let put = || unsafe {
        let _open = Open::new()?;
        EmptyClipboard()?;
        // Gotowe dane zostają w Windows, więc wklejenie działa także po zamknięciu programu.
        give(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT), &effect)?;
        give(CF_HDROP.0 as u32, &files)
    };
    put().map_err(|_| words::pick("Schowek jest zajęty przez inny program. Spróbuj jeszcze raz.", "Another program is using the clipboard. Try again.").into())
}

/// Pliki w schowku, także te skopiowane w innym programie.
pub fn clipboard() -> Option<Clip> {
    unsafe {
        IsClipboardFormatAvailable(CF_HDROP.0 as u32).ok()?;
        let _open = Open::new().ok()?;
        let paths = read_files(HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0));
        let effect = GetClipboardData(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT)).ok();
        still_there(paths, effect.is_some_and(|effect| is_cut(&bytes(HGLOBAL(effect.0)))))
    }
}

/// Wyciętych plików po wklejeniu już nie ma na starym miejscu, choć schowek wciąż je pamięta. O sieć nie pytamy.
fn still_there(mut paths: Vec<String>, cut: bool) -> Option<Clip> {
    if cut {
        paths.retain(|path| path::drive_kind(path) == path::NETWORK || path::exists(path));
    }
    (!paths.is_empty()).then_some(Clip { paths, cut })
}

/// Tylko to, co leży na dysku i nie w Koszu: stamtąd wraca się przez „Przywróć”. Bez nazw, które Windows pomyliłby z innymi.
pub fn usable(paths: &[String]) -> Reply<Vec<String>> {
    let clean = paths.iter().map(|path| path::normal(path).filter(|path| !path::in_bin(path) && path::slippery(path).is_none())).collect::<Option<Vec<_>>>();
    clean.filter(|paths| !paths.is_empty()).ok_or_else(|| words::pick("Tego nie da się skopiować ani przeciągnąć.", "This can't be copied or dragged.").into())
}

/// Lista plików w postaci `DROPFILES`: nagłówek, a po nim ścieżki zakończone zerami.
fn file_list(paths: &[String]) -> Vec<u8> {
    const HEAD: u32 = 20;
    let head = [HEAD, 0, 0, 0, 1]; // początek listy, dwa razy położenie, obszar okna, szerokie znaki
    let names = paths.iter().flat_map(|path| path.encode_utf16().chain([0])).chain([0]);
    head.into_iter().flat_map(u32::to_le_bytes).chain(names.flat_map(u16::to_le_bytes)).collect()
}

/// Tak samo mówi o tym Eksplorator: kopiowanie dopuszcza też skrót.
fn effect(cut: bool) -> [u8; 4] {
    if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 }.to_le_bytes()
}

fn is_cut(effect: &[u8]) -> bool {
    let effect = effect.first_chunk().map_or(0, |bytes| u32::from_le_bytes(*bytes));
    effect & DROPEFFECT_MOVE.0 != 0 && effect & DROPEFFECT_COPY.0 == 0
}

pub fn read_files(files: HDROP) -> Vec<String> {
    unsafe {
        let count = DragQueryFileW(files, u32::MAX, None);
        (0..count)
            .filter_map(|i| {
                let mut name = vec![0u16; DragQueryFileW(files, i, None) as usize + 1];
                let length = DragQueryFileW(files, i, Some(&mut name)) as usize;
                path::normal(&String::from_utf16_lossy(name.get(..length)?))
            })
            .collect()
    }
}

/// Kopia bloku pamięci, który należy do kogoś innego.
pub fn bytes(block: HGLOBAL) -> Vec<u8> {
    unsafe {
        let start = GlobalLock(block) as *const u8;
        if start.is_null() {
            return Vec::new();
        }
        let copy = slice::from_raw_parts(start, GlobalSize(block)).to_vec();
        let _ = GlobalUnlock(block);
        copy
    }
}

fn block(data: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let start = GlobalLock(block) as *mut u8;
        if start.is_null() {
            let _ = GlobalFree(Some(block));
            return Err(windows::core::Error::from_win32());
        }
        ptr::copy_nonoverlapping(data.as_ptr(), start, data.len());
        let _ = GlobalUnlock(block);
        Ok(block)
    }
}

/// Oddaje dane schowkowi. Od tej chwili to on je zwalnia.
unsafe fn give(format: u32, data: &[u8]) -> Result<()> {
    let block = block(data)?;
    SetClipboardData(format, Some(HANDLE(block.0))).map(drop).inspect_err(|_| {
        let _ = GlobalFree(Some(block));
    })
}

/// Otwarty schowek. Bez okna właściciela Windows nie przyjąłby danych, więc na chwilę powstaje niewidoczne.
struct Open(HWND);

impl Open {
    fn new() -> Result<Self> {
        unsafe {
            let owner = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
            // Inny program mógł go właśnie otworzyć, zwykle na ułamek sekundy.
            let mut tries = 0;
            while let Err(e) = OpenClipboard(Some(owner)) {
                tries += 1;
                if tries > 15 {
                    let _ = DestroyWindow(owner);
                    return Err(e);
                }
                thread::sleep(Duration::from_millis(20));
            }
            Ok(Open(owner))
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
            let _ = DestroyWindow(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;

    /// Bez prawdziwego schowka: Windows czyta listę wprost z naszego bloku pamięci.
    #[test]
    fn windows_reads_our_list() {
        let paths = vec![r"C:\Zdjęcia\żółw 😀.jpg".to_owned(), format!(r"D:\{}", "długa ".repeat(60).trim_end())];
        let block = block(&file_list(&paths)).unwrap();
        assert_eq!(read_files(HDROP(block.0)), paths);
        assert_eq!(bytes(block)[..20], file_list(&paths)[..20]);
        let _ = unsafe { GlobalFree(Some(block)) };
    }

    #[test]
    fn cut_and_copy_like_explorer() {
        assert_eq!((effect(true), effect(false)), ([2, 0, 0, 0], [5, 0, 0, 0]));
        assert!(is_cut(&[2, 0, 0, 0]) && !is_cut(&[5, 0, 0, 0]) && !is_cut(&[3, 0, 0, 0]) && !is_cut(&[2]) && !is_cut(&[]));
    }

    #[test]
    fn pasted_files_are_not_offered_again() {
        let temp = Temp::new("schowek");
        let (a, b) = (temp.file("a.txt", ""), temp.at("przeniesiony.txt"));
        assert_eq!(still_there(vec![a.clone(), b.clone()], true), Some(Clip { paths: vec![a], cut: true }));
        assert_eq!(still_there(vec![b.clone()], true), None);
        assert!(still_there(vec![b], false).is_some());
        assert!(usable(&["bin:".into()]).is_err() && usable(&[]).is_err() && usable(&[r"C:\$Recycle.Bin\a".into()]).is_err());
        assert!(usable(&[r"C:\dane.".into()]).is_err());
    }
}
