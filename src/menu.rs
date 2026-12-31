//! Menu przy kursorze. Żyje na wątku głównym i trzyma je niewidoczne okno pomocnicze, a nasze okna mają swój wątek,
//! więc pasek dalej się rusza, kiedy menu jest otwarte.

use crate::{dock::{self, Dock}, is_app_window, on_menu, pane::Pane, preview, win};
use std::sync::{
    atomic::Ordering::Relaxed,
    mpsc::channel,
    OnceLock,
};
use tauri::{
    menu::{ContextMenu, Menu, MenuEvent}, // `ContextMenu` daje uchwyt menu Windows
    AppHandle, Manager, Wry,
};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        UI::WindowsAndMessaging::{
            CreateWindowExW, GetCursorPos, GetForegroundWindow, GetMenuItemCount, GetMenuItemID, PostMessageW, SetForegroundWindow, TrackPopupMenu, HMENU, TPM_LEFTALIGN, TPM_RETURNCMD,
            WM_NULL, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

/// Pokazuje menu przy kursorze i wraca dopiero po jego zamknięciu. Nie wolno z wątku głównego ani z wątku naszych okien.
pub fn show(pane: &Pane, menu: tauri::Result<Menu<Wry>>) -> tauri::Result<()> {
    let (menu, app) = (menu?, pane.app());
    preview::hide(app);
    let dock = app.state::<Dock>();
    let before = unsafe { GetForegroundWindow() }.0 as isize;
    dock.menu_open.store(dock::is_shelf(pane.label()), Relaxed);
    let result = open(app, menu);
    dock.menu_open.store(false, Relaxed);
    // Menu musi na chwilę dostać fokus. Jeśli nic go potem nie przejęło, oddajemy go z powrotem.
    // Robimy to na wątku głównym, żeby najpierw wykonał się wybór z menu.
    let _ = app.run_on_main_thread(move || {
        let front = unsafe { GetForegroundWindow() };
        if win::pid(front) == std::process::id() && !is_app_window(front) {
            win::activate_visible(HWND(before as _));
        }
    });
    result
}

fn open(app: &AppHandle, menu: Menu<Wry>) -> tauri::Result<()> {
    let (done, wait) = channel();
    let owner = app.clone();
    app.run_on_main_thread(move || {
        if let Some(id) = pick(&menu) {
            on_menu(&owner, MenuEvent { id });
        }
        let _ = done.send(());
    })?;
    let _ = wait.recv();
    Ok(())
}

/// Co wybrał człowiek. Numery pozycji nadaje biblioteka menu, więc szukamy po miejscu na liście.
fn pick(menu: &Menu<Wry>) -> Option<tauri::menu::MenuId> {
    let list = HMENU(menu.hpopupmenu().ok()? as _);
    let chosen = unsafe {
        let mut at = POINT::default();
        GetCursorPos(&mut at).ok()?;
        let owner = keeper()?;
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenu(list, TPM_LEFTALIGN | TPM_RETURNCMD, at.x, at.y, None, owner, None).0;
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0)); // bez tego następne menu potrafi od razu zniknąć
        chosen as u32
    };
    if chosen == 0 {
        return None;
    }
    let at = (0..unsafe { GetMenuItemCount(Some(list)) }).find(|at| unsafe { GetMenuItemID(list, *at) } == chosen)?;
    Some(menu.items().ok()?.get(at as usize)?.id().clone())
}

/// Okno, do którego należy menu. Musi powstać na wątku głównym, tak jak samo menu.
fn keeper() -> Option<HWND> {
    static KEEPER: OnceLock<isize> = OnceLock::new();
    let hwnd = *KEEPER.get_or_init(|| {
        unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.map_or(0, |hwnd| hwnd.0 as isize)
    });
    (hwnd != 0).then_some(HWND(hwnd as _))
}
