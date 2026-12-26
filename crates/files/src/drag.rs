//! Wyciąganie plików z okna: do innego folderu, na pulpit, do przeglądarki albo na półkę.

use crate::{
    clip,
    com::{self, Ole},
    Reply,
};
use serde::Serialize;
use windows::{
    core::{implement, BOOL, HRESULT},
    Win32::{
        Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, S_OK},
        System::{
            Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,
            Ole::{IDropSource, IDropSource_Impl, ReleaseStgMedium, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE},
            SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            Shell::{SHDoDragDrop, CFSTR_LOGICALPERFORMEDDROPEFFECT},
        },
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    None,
    Copy,
    Move,
    Link,
}

/// Trwa, dopóki człowiek trzyma przycisk myszy. Wołane na wątku okna `owner`.
pub fn drag(owner: isize, paths: &[String]) -> Reply<Effect> {
    let paths = clip::usable(paths)?;
    let failed = |_| words::pick("Windows nie pozwolił przeciągnąć tych plików.", "Windows did not allow these files to be dragged.").to_owned();
    let _ole = Ole::new().map_err(failed)?;
    let data = com::data(&paths).map_err(|_| words::pick("Tych plików już nie ma.", "These files no longer exist.").to_owned())?;
    // Prośba idzie ze strony, więc przycisk mógł już zostać puszczony. Wtedy Windows upuściłby pliki tam, gdzie stoi kursor.
    let held = |key: i32| unsafe { GetAsyncKeyState(key) } < 0;
    if !held(VK_LBUTTON.0 as i32) && !held(VK_RBUTTON.0 as i32) {
        return Ok(Effect::None);
    }
    let window = (owner != 0).then_some(HWND(owner as _));
    let source: IDropSource = Source.into();
    // SHDoDragDrop, bo od razu rysuje pod kursorem miniaturę plików.
    let effect = unsafe { SHDoDragDrop(window, &data, &source, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK) }.map_err(failed)?;
    // Po przeniesieniu pliki zabrał już cel; mówi o tym osobno, żeby źródło niczego nie kasowało. My i tak nigdy nie kasujemy.
    Ok(named(if effect.0 == 0 { performed(&data).unwrap_or(effect) } else { effect }))
}

fn named(effect: DROPEFFECT) -> Effect {
    if effect.contains(DROPEFFECT_MOVE) {
        Effect::Move
    } else if effect.contains(DROPEFFECT_COPY) {
        Effect::Copy
    } else if effect.contains(DROPEFFECT_LINK) {
        Effect::Link
    } else {
        Effect::None
    }
}

fn performed(data: &IDataObject) -> Option<DROPEFFECT> {
    unsafe {
        let format = FORMATETC {
            cfFormat: RegisterClipboardFormatW(CFSTR_LOGICALPERFORMEDDROPEFFECT) as u16,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let mut medium = data.GetData(&format).ok()?;
        let bytes = clip::bytes(medium.u.hGlobal);
        ReleaseStgMedium(&mut medium);
        Some(DROPEFFECT(u32::from_le_bytes(*bytes.first_chunk()?)))
    }
}

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        // Drugi przycisk w trakcie przeciągania to rezygnacja, jak w Eksploratorze.
        if escape.as_bool() || keys.contains(MK_LBUTTON | MK_RBUTTON) {
            DRAGDROP_S_CANCEL
        } else if keys & (MK_LBUTTON | MK_RBUTTON) == MODIFIERKEYS_FLAGS(0) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;
    use windows::Win32::{System::Ole::CF_HDROP, UI::Shell::HDROP};

    /// Bez przeciągania: czy cel dostałby prawdziwe ścieżki, także z różnych folderów naraz.
    #[test]
    fn dragged_data_names_the_files() {
        let temp = Temp::new("przeciąganie");
        let _ole = Ole::new().unwrap();
        let paths = vec![temp.file("a.txt", "a"), temp.file(r"folder ż\b.txt", "b"), temp.folder("c")];
        let data = com::data(&paths).unwrap();
        let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut medium = unsafe { data.GetData(&format) }.unwrap();
        assert_eq!(clip::read_files(HDROP(unsafe { medium.u.hGlobal }.0)), paths);
        unsafe { ReleaseStgMedium(&mut medium) };
        assert_eq!(performed(&data), None);
        assert!(com::held(&data) >= 1);
        assert!(com::data(&[temp.at("nie ma")]).is_err());
    }

    #[test]
    fn escape_cancels_and_release_drops() {
        let source: IDropSource = Source.into();
        let ask = |escape: bool, keys| unsafe { source.QueryContinueDrag(escape, keys) };
        assert_eq!((ask(false, MK_LBUTTON), ask(false, MODIFIERKEYS_FLAGS(0))), (S_OK, DRAGDROP_S_DROP));
        assert_eq!((ask(true, MK_LBUTTON), ask(false, MK_LBUTTON | MK_RBUTTON)), (DRAGDROP_S_CANCEL, DRAGDROP_S_CANCEL));
        assert_eq!((named(DROPEFFECT(0)), named(DROPEFFECT_MOVE), named(DROPEFFECT_LINK)), (Effect::None, Effect::Move, Effect::Link));
    }
}
