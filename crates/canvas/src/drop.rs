//! Pliki przeciągane z innych programów. Windows pyta o nie w wątku okien i od razu czeka na odpowiedź: co z nimi zrobimy.

use crate::{
    host::{pump, visit},
    stage::{Drop, Effect, Mods},
};
use std::{cell::RefCell, rc::Rc};
use windows::{
    core::{implement, Ref, Result},
    Win32::{
        Foundation::{HWND, POINT, POINTL},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::*,
            SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{CLSID_DragDropHelper, DragQueryFileW, IDropTargetHelper, HDROP},
            WindowsAndMessaging::IsWindowVisible,
        },
    },
};

/// Pyta o to `grfKeyState`, a w bibliotece nie ma tej stałej.
const MK_ALT: u32 = 0x20;

/// Zaczyna przyjmować pliki w tym oknie.
pub fn accept(hwnd: HWND) -> bool {
    unsafe {
        // Wątek jest już STA; to dokłada samo przeciąganie i można powtarzać.
        if OleInitialize(None).is_err() {
            return false;
        }
        let target: IDropTarget = Target::new(hwnd).into();
        RegisterDragDrop(hwnd, &target).is_ok()
    }
}

pub fn refuse(hwnd: HWND) {
    let _ = unsafe { RevokeDragDrop(hwnd) };
}

struct Carry {
    files: Rc<Vec<String>>,
    /// Ostatnie miejsce i klawisze. Windows pyta co chwilę, także gdy nic się nie ruszyło.
    last: Option<(i32, i32, Mods)>,
    effect: Effect,
    /// Rysuje obrazek pliku przy wskaźniku.
    ghost: Option<IDropTargetHelper>,
}

#[implement(IDropTarget, Agile = false)]
pub struct Target {
    hwnd: HWND,
    carry: RefCell<Option<Carry>>,
}

fn files(data: &IDataObject) -> Vec<String> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else { return Vec::new() };
        let list = HDROP(medium.u.hGlobal.0);
        let names = (0..DragQueryFileW(list, u32::MAX, None)).map(|at| {
            let mut name = vec![0u16; DragQueryFileW(list, at, None) as usize + 1];
            let len = DragQueryFileW(list, at, Some(&mut name)) as usize;
            String::from_utf16_lossy(&name[..len])
        }).collect();
        ReleaseStgMedium(&mut medium);
        names
    }
}

fn held(keys: MODIFIERKEYS_FLAGS) -> Mods {
    Mods { ctrl: keys.contains(MK_CONTROL), shift: keys.contains(MK_SHIFT), alt: keys.0 & MK_ALT != 0 }
}

/// To, czego chce widok, jeśli drugi program na to pozwala.
fn allowed(want: Effect, may: DROPEFFECT) -> DROPEFFECT {
    let want = match want {
        Effect::None => DROPEFFECT_NONE,
        Effect::Copy => DROPEFFECT_COPY,
        Effect::Move => DROPEFFECT_MOVE,
        Effect::Link => DROPEFFECT_LINK,
    };
    want & may
}

impl Target {
    pub fn new(hwnd: HWND) -> Self {
        Target { hwnd, carry: RefCell::new(None) }
    }

    fn tell(&self, at: &POINTL, make: impl FnOnce(crate::geom::Point) -> Drop) -> Option<Effect> {
        let mut p = POINT { x: at.x, y: at.y };
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        visit(|host| host.dropped(self.hwnd, |logical| make(logical(p.x, p.y))))
    }

    fn over(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, may: DROPEFFECT) -> DROPEFFECT {
        let mut carry = self.carry.borrow_mut();
        let Some(carry) = carry.as_mut() else { return DROPEFFECT_NONE };
        let mods = held(keys);
        if carry.last != Some((at.x, at.y, mods)) {
            let files = carry.files.clone();
            if let Some(effect) = self.tell(at, |at| Drop::Over { at, files, mods }) {
                (carry.last, carry.effect) = (Some((at.x, at.y, mods)), effect);
            }
        }
        allowed(carry.effect, may)
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<'_, IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let data = data.ok()?;
        let files = files(data);
        let effect = unsafe { &mut *effect };
        // Bez plików, na przykład z zaznaczonym tekstem, widok o niczym się nie dowiaduje.
        *self.carry.borrow_mut() = (!files.is_empty()).then(|| Carry { files: Rc::new(files), last: None, effect: Effect::None, ghost: None });
        *effect = self.over(keys, at, *effect);
        unsafe {
            if let Some(carry) = self.carry.borrow_mut().as_mut().filter(|_| IsWindowVisible(self.hwnd).as_bool()) {
                carry.ghost = CoCreateInstance::<_, IDropTargetHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
                if let Some(ghost) = &carry.ghost {
                    let _ = ghost.DragEnter(self.hwnd, data, &POINT { x: at.x, y: at.y }, *effect);
                }
            }
        }
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let effect = unsafe { &mut *effect };
        *effect = self.over(keys, at, *effect);
        if let Some(ghost) = self.carry.borrow().as_ref().and_then(|carry| carry.ghost.as_ref()) {
            let _ = unsafe { ghost.DragOver(&POINT { x: at.x, y: at.y }, *effect) };
        }
        // Gdy przeciąga się z naszego okna, pętla należy do Windows, a lista ma się przewijać i foldery otwierać.
        pump();
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        let Some(carry) = self.carry.take() else { return Ok(()) };
        if let Some(ghost) = carry.ghost {
            let _ = unsafe { ghost.DragLeave() };
        }
        visit(|host| host.dropped(self.hwnd, |_| Drop::Leave));
        Ok(())
    }

    fn Drop(&self, data: Ref<'_, IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let effect = unsafe { &mut *effect };
        let Some(carry) = self.carry.take() else {
            *effect = DROPEFFECT_NONE;
            return Ok(());
        };
        let (files, mods) = (carry.files, held(keys));
        let done = self.tell(at, |at| Drop::Done { at, files, mods }).unwrap_or_default();
        *effect = allowed(done, *effect);
        if let (Some(ghost), Ok(data)) = (carry.ghost, data.ok()) {
            let _ = unsafe { ghost.Drop(data, &POINT { x: at.x, y: at.y }, *effect) };
        }
        Ok(())
    }
}
