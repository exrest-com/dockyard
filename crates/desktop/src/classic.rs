//! Klasyczne listy Win32. UI Automation zmienia w nich wybór, ale nie zawiadamia o tym programu,
//! więc formularz pokazywałby nową wartość, a działał na starej. Robimy to więc komunikatami.

use crate::window;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};

const MAX_OPTIONS: usize = 2_000;
/// Dłuższa pozycja to nie jest zwykła lista.
const MAX_TEXT: isize = 4_096;

fn is_class(hwnd: HWND, part: &str) -> bool {
    // WinForms i Delphi dodają własne przedrostki, np. „WindowsForms10.COMBOBOX.app…”.
    !hwnd.is_invalid() && window::class_name(hwnd).to_lowercase().contains(part)
}

fn style(hwnd: HWND) -> i32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as i32 }
}

fn ask(hwnd: HWND, message: u32, w: usize, l: isize) -> Option<isize> {
    let mut answer = 0usize;
    let slot = Some(&mut answer as *mut usize);
    let sent = unsafe { SendMessageTimeoutW(hwnd, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 500, slot) };
    (sent.0 != 0).then_some(answer as isize)
}

/// Pozycje klasycznej listy rozwijanej; `None`, gdy to inna kontrolka albo rysuje pozycje sama.
pub fn combo_options(hwnd: HWND) -> Option<Vec<String>> {
    let drawn = style(hwnd) & (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) != 0;
    if !is_class(hwnd, "combobox") || (drawn && style(hwnd) & CBS_HASSTRINGS == 0) {
        return None;
    }
    let count = ask(hwnd, CB_GETCOUNT, 0, 0).filter(|c| *c > 0)? as usize;
    let text = |i: usize| -> Option<String> {
        let len = ask(hwnd, CB_GETLBTEXTLEN, i, 0).filter(|len| (0..=MAX_TEXT).contains(len))? as usize;
        // Z zapasem, bo pozycja mogła się tymczasem wydłużyć, a Windows nie zna rozmiaru bufora.
        let mut buffer = vec![0u16; len + 1 + MAX_TEXT as usize];
        ask(hwnd, CB_GETLBTEXT, i, buffer.as_mut_ptr() as isize)?;
        Some(String::from_utf16_lossy(&buffer[..len]))
    };
    (0..count.min(MAX_OPTIONS)).map(text).collect()
}

/// Wybiera pozycję i zawiadamia program tak, jakby zrobił to użytkownik.
pub fn choose(combo: HWND, index: usize) -> bool {
    if ask(combo, CB_SETCURSEL, index, 0) != Some(index as isize) {
        return false;
    }
    notify(combo, CBN_SELENDOK);
    notify(combo, CBN_SELCHANGE);
    true
}

/// Zawiadamia program o wyborze, który UI Automation zrobiło na liście `ListBox`.
pub fn list_changed(hwnd: HWND) {
    if is_class(hwnd, "listbox") && style(hwnd) & LBS_NOTIFY != 0 {
        notify(hwnd, LBN_SELCHANGE);
    }
}

fn notify(control: HWND, code: u32) {
    unsafe {
        let Ok(parent) = GetParent(control) else { return };
        let id = GetDlgCtrlID(control) as usize & 0xffff;
        // Bez czekania na odpowiedź: program może w reakcji otworzyć okno modalne.
        let _ = PostMessageW(Some(parent), WM_COMMAND, WPARAM(id | (code as usize) << 16), LPARAM(window::id(control)));
    }
}
