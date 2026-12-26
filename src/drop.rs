//! Przyjmowanie plików przeciąganych z pulpitu i Eksploratora.
//!
//! OLE nie dostarcza upuszczanych plików do okna przykrytego przez WebView2 (jego okna potomne
//! należą do innego procesu). Dlatego na czas przeciągania podkładamy pod kursor własne,
//! praktycznie niewidoczne okno, które odbiera pliki i przekazuje zdarzenia półce.

use crate::{dock::Dock, win};
use serde::Serialize;
use std::{cell::RefCell, sync::atomic::Ordering::Relaxed, thread};
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    core::{implement, w, Ref, Result},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, POINTL, RECT, WPARAM},
        System::{
            Com::{
                CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC,
                TYMED_HGLOBAL,
            },
            LibraryLoader::GetModuleHandleW,
            Ole::{
                IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Shell::{CLSID_DragDropHelper, DragQueryFileW, IDropTargetHelper, HDROP},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowRect,
                RegisterClassW, SetLayeredWindowAttributes, LWA_ALPHA, MSG, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
};

/// Uruchamia okno-łapacz. Do której półki trafią pliki, mówi `Dock::catching`.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        if let Err(e) = unsafe { host(app) } {
            eprintln!("przeciąganie: {e}");
        }
    });
}

unsafe fn host(app: AppHandle) -> Result<()> {
    OleInitialize(None)?;
    let module = GetModuleHandleW(None)?.into();
    let class = w!("DockyardDrop");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: module,
        lpszClassName: class,
        ..Default::default()
    });
    let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED;
    let hwnd =
        CreateWindowExW(ex, class, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(module), None)?;
    // Zupełnie przezroczyste okno system pomija przy trafianiu kursorem, stąd 1/255.
    SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)?;

    let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
    let paths = RefCell::default();
    let target: IDropTarget = Catcher { app: app.clone(), hwnd, paths, told: RefCell::default(), helper }.into();
    RegisterDragDrop(hwnd, &target)?;
    *app.state::<Dock>().catcher.lock().unwrap() = Some(hwnd.0 as isize);

    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        DispatchMessageW(&message);
    }
    Ok(())
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, w, l)
}

#[derive(Clone, Serialize)]
struct Files {
    paths: Vec<String>,
    /// Położenie kursora w pikselach CSS, od lewego górnego rogu okna półki.
    x: f64,
    y: f64,
}

#[implement(IDropTarget)]
struct Catcher {
    app: AppHandle,
    hwnd: HWND,
    paths: RefCell<Vec<String>>,
    /// Okno półki, które ostatnio usłyszało o plikach.
    told: RefCell<String>,
    /// Rysuje pod kursorem miniaturę przeciąganego pliku, tak jak Eksplorator.
    helper: Option<IDropTargetHelper>,
}

impl Catcher {
    fn send(&self, event: &str, at: &POINTL) {
        let (label, shelf) = self.app.state::<Dock>().catching.lock().unwrap().clone();
        let (mut rect, shelf) = (RECT::default(), HWND(shelf as _));
        let _ = unsafe { GetWindowRect(shelf, &mut rect) };
        let scale = win::screen_of(shelf).map_or(1.0, |s| s.scale);
        let place = |at: i32, from: i32| (at - from) as f64 / scale;
        let files = Files { paths: self.paths.borrow().clone(), x: place(at.x, rect.left), y: place(at.y, rect.top) };
        // Plik przeszedł prosto na półkę innego monitora. Okno łapiące jest to samo, więc system o tym nie powie,
        // a poprzednia półka trzymałaby otwarte miejsce.
        let before = self.told.replace(label.clone());
        let event = if before.is_empty() || before == label || event == "files-enter" {
            event
        } else {
            let _ = self.app.emit_to(before, "files-leave", files.clone());
            if event == "files-over" { "files-enter" } else { event }
        };
        let _ = self.app.emit_to(label, event, files);
    }

    unsafe fn answer(&self, effect: *mut DROPEFFECT) -> DROPEFFECT {
        *effect = if self.paths.borrow().is_empty() { DROPEFFECT_NONE } else { chosen(*effect) };
        *effect
    }

    fn set_over(&self, over: bool) {
        self.app.state::<Dock>().files_over.store(over, Relaxed);
    }
}

/// Prosimy o utworzenie skrótu, także nad Koszem. Gdyby program, z którego idą pliki, usłyszał o przeniesieniu, sam by je
/// usunął, i to na stałe. Do Kosza przenosimy je my, po upuszczeniu.
fn chosen(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.contains(DROPEFFECT_LINK) {
        DROPEFFECT_LINK
    } else {
        allowed & DROPEFFECT_COPY
    }
}

fn point(at: &POINTL) -> POINT {
    POINT { x: at.x, y: at.y }
}

impl IDropTarget_Impl for Catcher_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        *self.paths.borrow_mut() = read_paths(data);
        let chosen = unsafe { self.answer(effect) };
        if let Some(helper) = &self.helper {
            let _ = unsafe { helper.DragEnter(self.hwnd, data, &point(at), chosen) };
        }
        if chosen != DROPEFFECT_NONE {
            self.set_over(true);
            self.send("files-enter", at);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let chosen = unsafe { self.answer(effect) };
        if let Some(helper) = &self.helper {
            let _ = unsafe { helper.DragOver(&point(at), chosen) };
        }
        if chosen != DROPEFFECT_NONE {
            self.send("files-over", at);
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper {
            let _ = unsafe { helper.DragLeave() };
        }
        self.set_over(false);
        self.send("files-leave", &POINTL::default());
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let chosen = unsafe { self.answer(effect) };
        if let (Some(helper), Ok(data)) = (&self.helper, data.ok()) {
            let _ = unsafe { helper.Drop(data, &point(at), chosen) };
        }
        self.set_over(false);
        self.send(if chosen == DROPEFFECT_NONE { "files-leave" } else { "files-drop" }, at);
        Ok(())
    }
}

fn read_paths(data: &IDataObject) -> Vec<String> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else { return Vec::new() };
        let files = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(files, u32::MAX, None);
        let paths = (0..count)
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(files, i, None) as usize + 1];
                let len = DragQueryFileW(files, i, Some(&mut name)) as usize;
                String::from_utf16_lossy(&name[..len])
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::DROPEFFECT_MOVE;

    #[test]
    fn the_source_never_hears_that_its_files_were_moved() {
        for allowed in 0..8 {
            let answer = chosen(DROPEFFECT(allowed));
            assert_eq!(answer & DROPEFFECT_MOVE, DROPEFFECT_NONE, "{allowed}");
        }
        assert_eq!(chosen(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        assert_eq!(chosen(DROPEFFECT_COPY | DROPEFFECT_MOVE), DROPEFFECT_COPY);
        assert_eq!(chosen(DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK), DROPEFFECT_LINK);
    }
}
