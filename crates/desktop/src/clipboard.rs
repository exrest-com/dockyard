//! Schowek: tylko do pokazania w pytaniu, co zaraz zostanie wklejone.

use crate::window;
use std::time::Duration;
use windows::Win32::{
    Foundation::{HANDLE, HGLOBAL},
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    },
    UI::Shell::{DragQueryFileW, HDROP},
};

#[cfg(not(test))]
const TEXT: u32 = 13;
#[cfg(not(test))]
const FILES: u32 = 15;

/// Testy nie zaglądają do cudzego schowka, tylko podstawiają własną zawartość.
#[cfg(test)]
pub struct Fake {
    pub text: Option<String>,
    pub files: Option<Vec<String>>,
}

#[cfg(test)]
thread_local! {
    pub static FAKE: std::cell::RefCell<Fake> = const { std::cell::RefCell::new(Fake { text: None, files: None }) };
}

pub fn has_text() -> bool {
    #[cfg(test)]
    return FAKE.with_borrow(|fake| fake.text.is_some());
    #[cfg(not(test))]
    has(TEXT)
}

/// Tekst z Enterami jako `\n`; `None`, gdy go nie ma albo nie da się odczytać.
pub fn text() -> Option<String> {
    #[cfg(test)]
    return FAKE.with_borrow(|fake| fake.text.clone());
    #[cfg(not(test))]
    read(TEXT, read_text)
}

/// Pliki skopiowane np. w Eksploratorze; pusta lista, gdy są, ale nie da się ich odczytać.
pub fn files() -> Option<Vec<String>> {
    #[cfg(test)]
    return FAKE.with_borrow(|fake| fake.files.clone());
    #[cfg(not(test))]
    has(FILES).then(|| read(FILES, |handle| Some(read_files(handle))).unwrap_or_default())
}

#[cfg_attr(test, allow(dead_code))]
fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

#[cfg_attr(test, allow(dead_code))]
fn read<T>(format: u32, take: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    if !has(format) || !window::within(Duration::from_millis(100), || unsafe { OpenClipboard(None) }.is_ok()) {
        return None;
    }
    let found = unsafe { GetClipboardData(format) }.ok().and_then(take);
    let _ = unsafe { CloseClipboard() };
    found
}

#[cfg_attr(test, allow(dead_code))]
fn read_text(handle: HANDLE) -> Option<String> {
    let memory = HGLOBAL(handle.0);
    let text = unsafe {
        let start = GlobalLock(memory) as *const u16;
        if start.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
        let len = units.iter().position(|c| *c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..len]);
        let _ = GlobalUnlock(memory);
        text
    };
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn read_files(handle: HANDLE) -> Vec<String> {
    let drop = HDROP(handle.0);
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let name = |i| {
        let mut buffer = vec![0u16; unsafe { DragQueryFileW(drop, i, None) } as usize + 1];
        let len = unsafe { DragQueryFileW(drop, i, Some(&mut buffer)) } as usize;
        String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
    };
    (0..count).map(name).filter(|name| !name.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Foundation::GlobalFree,
        System::Memory::{GlobalAlloc, GMEM_MOVEABLE},
        UI::Shell::DROPFILES,
    };

    #[test]
    fn reads_every_copied_file() {
        let names = ["C:\\dane\\faktura.pdf", "C:\\dane\\żółty plik.txt"];
        let list: Vec<u16> = names.iter().flat_map(|n| n.encode_utf16().chain([0])).chain([0]).collect();
        let head = size_of::<DROPFILES>();
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, head + list.len() * 2).unwrap();
            let start = GlobalLock(memory) as *mut u8;
            let header = DROPFILES { pFiles: head as u32, fWide: true.into(), ..Default::default() };
            (start as *mut DROPFILES).write_unaligned(header);
            std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, start.add(head), list.len() * 2);
            let _ = GlobalUnlock(memory);
            let read = read_files(HANDLE(memory.0));
            let _ = GlobalFree(Some(memory));
            assert_eq!(read, names);
        }
    }
}
