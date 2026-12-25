//! Wspólne kawałki rozmowy z powłoką Windows.

use crate::path;
use std::ffi::c_void;
use windows::{
    core::{Interface, Result, HRESULT, HSTRING, PWSTR},
    Win32::{
        Foundation::E_INVALIDARG,
        System::{
            Com::{
                CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject, COINIT_APARTMENTTHREADED,
                COINIT_DISABLE_OLE1DDE,
            },
            Ole::{OleInitialize, OleUninitialize},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, IShellItem, ILFree, SHCreateItemFromParsingName,
            SHCreateItemFromRelativeName, SHCreateShellItemArrayFromIDLists, SHGetIDListFromObject, SIGDN,
            SIGDN_FILESYSPATH,
        },
    },
};

/// Inicjuje COM na bieżącym wątku i sprząta po wyjściu z zakresu.
pub struct Com(bool);

impl Com {
    pub fn new() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// To samo dla przeciągania. Wątek okna zwykle ma już OLE, wtedy tylko podbijamy licznik.
pub struct Ole;

impl Ole {
    pub fn new() -> Result<Self> {
        unsafe { OleInitialize(None) }.map(|()| Ole)
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}

pub fn take(raw: PWSTR) -> String {
    if raw.is_null() {
        return String::new();
    }
    unsafe {
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const c_void));
        text
    }
}

pub fn shown(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe { item.GetDisplayName(kind) }.ok().map(take).filter(|text| !text.is_empty())
}

/// Powłoka zna ścieżki w całości tylko do ok. 260 znaków. Do dłuższych schodzimy po jednym folderze.
const WHOLE: usize = 240;

/// Nasz własny kod błędu: powłoka podsuwa inny plik niż ten, o który prosiliśmy.
pub const OTHER: HRESULT = HRESULT(0xA0440001_u32 as i32);

/// Element powłoki dla ścieżki z `path::normal`. Zawsze ten sam plik albo błąd: powłoka „poprawia” niektóre nazwy, na
/// przykład gubi kropkę na końcu, i oddaje wtedy sąsiada.
pub fn item(path: &str) -> Result<IShellItem> {
    let found = parsed(path)?;
    let own = shown(&found, SIGDN_FILESYSPATH).and_then(|own| path::normal(&own)).unwrap_or_default();
    if path::same(&own, path) || path::same(&path::long(&own), &path::long(path)) { Ok(found) } else { Err(OTHER.into()) }
}

fn parsed(path: &str) -> Result<IShellItem> {
    let whole = |path: &str| unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None) };
    let direct = whole(path);
    if direct.is_ok() || path.len() < WHOLE {
        return direct;
    }
    let mut above = vec![path.to_owned()];
    while let Some(up) = above.last().filter(|p| p.len() >= WHOLE).and_then(|p| path::parent(p)) {
        above.push(up);
    }
    let mut found = whole(&above.pop().ok_or(E_INVALIDARG)?)?;
    while let Some(next) = above.pop() {
        found = unsafe { SHCreateItemFromRelativeName(&found, &HSTRING::from(path::last(&next)), None)? };
    }
    Ok(found)
}

/// Lista identyfikatorów powłoki, zwalniana sama.
pub struct Ids(pub *mut ITEMIDLIST);

impl Ids {
    pub fn of(item: &IShellItem) -> Result<Self> {
        unsafe { SHGetIDListFromObject(item) }.map(Ids)
    }
}

impl Drop for Ids {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}

/// Pliki jako dane powłoki: takie same, jakie daje Eksplorator. Mogą leżeć w różnych folderach.
pub fn data(paths: &[String]) -> Result<IDataObject> {
    let ids = paths.iter().map(|path| Ids::of(&item(path)?)).collect::<Result<Vec<_>>>()?;
    let raw: Vec<_> = ids.iter().map(|ids| ids.0 as *const ITEMIDLIST).collect();
    unsafe { SHCreateShellItemArrayFromIDLists(&raw)?.BindToHandler(None, &BHID_DataObject) }
}

/// Ile razy obiekt jest teraz trzymany, razem z nami.
pub fn held(object: &IDataObject) -> u32 {
    let raw = object.as_raw();
    // Klon podbija licznik, a oddanie go mówi, ile zostało.
    let copy = std::mem::ManuallyDrop::new(object.clone());
    unsafe { (copy.vtable().base__.Release)(raw) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;

    #[test]
    fn neighbour_is_not_taken_for_the_file() {
        let (_com, temp) = (Com::new(), Temp::new("sąsiad"));
        for name in ["dane", "dane.", "Zdjęcie.JPG", "odstęp", "odstęp "] {
            temp.file(name, "");
        }
        for name in ["dane.", "odstęp "] {
            assert_eq!(item(&temp.at(name)).unwrap_err().code(), OTHER, "{name}");
        }
        assert!(item(&temp.at("dane")).is_ok() && item(&temp.at("zdjęcie.jpg")).is_ok());
        if path::exists(r"C:\PROGRA~1") {
            assert!(item(r"C:\PROGRA~1").is_ok());
        }
    }
}
