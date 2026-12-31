//! Pisanie w Windows: układanie tekstu w IME, miejsce kursora i schowek.

use crate::field::Clip;
use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData},
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Ole::CF_UNICODETEXT,
    },
    UI::{
        Input::Ime::*,
        WindowsAndMessaging::{CreateCaret, DestroyCaret, GetCaretBlinkTime, SetCaretPos},
    },
};

/// W `WM_IME_SETCONTEXT`: Windows ma sam pokazać układany tekst. My robimy to w polu.
pub const WINDOW: isize = 0x80000000;

/// Co ile milisekund mruga kursor; zero, gdy człowiek wyłączył to w Windows.
pub fn blink() -> f64 {
    match unsafe { GetCaretBlinkTime() } {
        u32::MAX => 0.0,
        ms => ms as f64,
    }
}

fn with<R>(hwnd: HWND, work: impl FnOnce(HIMC) -> R) -> Option<R> {
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return None;
        }
        let done = work(context);
        let _ = ImmReleaseContext(hwnd, context);
        Some(done)
    }
}

/// Co jest w tej wiadomości: tekst zatwierdzony i ten, który dopiero się układa.
pub fn read(hwnd: HWND, what: LPARAM) -> (Option<String>, Option<(String, u32)>) {
    let has = |kind: IME_COMPOSITION_STRING| what.0 as u32 & kind.0 != 0;
    with(hwnd, |context| unsafe {
        let text = |kind: IME_COMPOSITION_STRING| {
            let bytes = ImmGetCompositionStringW(context, kind, None, 0).max(0) as usize;
            let mut units = vec![0u16; bytes / 2];
            let got = ImmGetCompositionStringW(context, kind, Some(units.as_mut_ptr() as _), bytes as u32).max(0) as usize;
            String::from_utf16_lossy(&units[..(got / 2).min(units.len())])
        };
        let made = has(GCS_COMPSTR).then(|| (text(GCS_COMPSTR), (ImmGetCompositionStringW(context, GCS_CURSORPOS, None, 0).max(0) & 0xffff) as u32));
        // Bez żadnej części Windows mówi, że układanie porzucono.
        (has(GCS_RESULTSTR).then(|| text(GCS_RESULTSTR)), made.or((what.0 == 0).then(Default::default)))
    }).unwrap_or_default()
}

/// Porzuca układany tekst, bo pole już go przyjęło.
pub fn cancel(hwnd: HWND) {
    with(hwnd, |context| unsafe { ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0) });
}

/// Hasła wpisuje się bez podpowiedzi.
pub fn allow(hwnd: HWND, on: bool) {
    let _ = unsafe { ImmAssociateContextEx(hwnd, HIMC::default(), if on { IACE_DEFAULT } else { 0 }) };
}

/// Mówi Windows, gdzie jest kursor: tam otwierają się propozycje IME i emoji, za nim idzie Lupa. Sam kursor rysujemy my, więc
/// ten systemowy nigdy się nie pokazuje i nie mruga.
pub fn place(hwnd: HWND, old: Option<RECT>, new: Option<RECT>) {
    unsafe {
        let Some(r) = new else {
            let _ = DestroyCaret();
            return;
        };
        if old.is_none_or(|old| old.bottom - old.top != r.bottom - r.top) {
            let _ = CreateCaret(hwnd, None, r.right - r.left, r.bottom - r.top);
        }
        let _ = SetCaretPos(r.left, r.top);
        with(hwnd, |context| {
            let at = POINT { x: r.left, y: r.top };
            let _ = ImmSetCompositionWindow(context, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, rcArea: r });
            let _ = ImmSetCandidateWindow(context, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: at, rcArea: r });
        });
    }
}

/* ---- schowek ---- */

/// Prawdziwy schowek, w imieniu tego okna.
pub struct Board(pub HWND);

pub(crate) struct Open;

impl Open {
    pub(crate) fn new(hwnd: HWND) -> Option<Self> {
        // Przez chwilę może go trzymać inny program, na przykład historia schowka.
        (0..6).find_map(|turn| {
            if turn > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            unsafe { OpenClipboard(Some(hwnd)) }.is_ok().then_some(Open)
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Tekst w pamięci takiej, jaką przyjmuje schowek: UTF-16 z zerem na końcu.
fn pack(words: &str) -> Option<HGLOBAL> {
    let units: Vec<u16> = words.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).ok()?;
        let to = GlobalLock(memory) as *mut u16;
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        to.copy_from_nonoverlapping(units.as_ptr(), units.len());
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}

fn unpack(memory: HGLOBAL) -> Option<String> {
    unsafe {
        let from = GlobalLock(memory) as *const u16;
        if from.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(from, GlobalSize(memory) / 2);
        let words = String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
        let _ = GlobalUnlock(memory);
        Some(words)
    }
}

impl Clip for Board {
    fn read(&self) -> Option<String> {
        let _open = Open::new(self.0)?;
        unpack(HGLOBAL(unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }.ok()?.0))
    }
    fn write(&self, words: &str) {
        let Some(_open) = Open::new(self.0) else { return };
        let Some(memory) = pack(words) else { return };
        unsafe {
            // Oddana pamięć należy już do schowka.
            if EmptyClipboard().is_err() || SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_survives_the_memory_of_the_clipboard() {
        let memory = pack("Zażółć\ngęślą 🙂").unwrap();
        assert_eq!(unpack(memory).as_deref(), Some("Zażółć\r\ngęślą 🙂"));
        let _ = unsafe { GlobalFree(Some(memory)) };
    }
}
