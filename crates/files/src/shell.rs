//! Drobne pytania do powłoki Windows.

use crate::{
    com::{self, Com},
    ops::{cancelled, quoted, words},
    path, Reply, BIN, COMPUTER, RECENT,
};
use std::{fs, sync::mpsc, thread, time::{Duration, Instant}};
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAW},
        System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
        UI::{
            Shell::{
                IShellItem, IShellLinkW, SHCreateItemFromIDList, SHCreateItemFromParsingName, SHMultiFileProperties, SHObjectProperties,
                SHOpenWithDialog, ShellLink, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SHOP_FILEPATH, SIGDN_DESKTOPABSOLUTEPARSING,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT},
        },
    },
};

/// Dokąd prowadzi skrót `.lnk`.
pub fn follow(path: &str) -> Option<String> {
    let _com = Com::new();
    target_of(&link_path(path)?)
}

fn link_path(path: &str) -> Option<String> {
    path::normal(path).filter(|path| path::extension(path) == "lnk")
}

/// To, co skrót ma zapisane, bez sprawdzania celu. `Resolve` umiałby szukać zgubionego pliku po całym dysku i czekać na
/// sieć, a my chcemy odpowiedzi od razu i bez okienek. Potrzebuje COM.
pub fn target_of(link: &str) -> Option<String> {
    let link = read_link(link)?;
    let (path, _) = stored(&link);
    path.or_else(|| com::shown(&pointed(&link)?, SIGDN_FILESYSPATH))
}

fn read_link(path: &str) -> Option<IShellLinkW> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path::raw(path).as_path()), STGM_READ).ok()?;
        Some(link)
    }
}

/// Ścieżka celu i to, czy był folderem, gdy powstawał skrót.
fn stored(link: &IShellLinkW) -> (Option<String>, bool) {
    let mut path = [0u16; 1024];
    let mut about = WIN32_FIND_DATAW::default();
    let read = unsafe { link.GetPath(&mut path, &mut about, 0) };
    let path = String::from_utf16_lossy(path.split(|c| *c == 0).next().unwrap_or_default());
    (Some(path).filter(|path| read.is_ok() && !path.is_empty()), about.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0)
}

fn pointed(link: &IShellLinkW) -> Option<IShellItem> {
    unsafe {
        let ids = com::Ids(link.GetIDList().ok().filter(|ids| !ids.is_null())?);
        SHCreateItemFromIDList(ids.0).ok()
    }
}

/// Zwykła ścieżka folderu, na który wskazuje cel z półki albo ze Startu: ścieżka, `shell:Downloads`, skrót `.lnk`
/// do folderu, `shell:MyComputerFolder` (`computer:`), `shell:RecycleBinFolder` (`bin:`). Nic, gdy to nie folder.
pub fn folder_of(target: &str) -> Option<String> {
    if [RECENT, BIN, COMPUTER].contains(&target) {
        return Some(target.to_owned());
    }
    if let Some(path) = path::normal(target) {
        if path::extension(&path) != "lnk" {
            return folder(path);
        }
        let _com = Com::new();
        let link = read_link(&path)?;
        return match stored(&link) {
            (Some(goal), was_folder) => {
                let goal = path::normal(&goal)?;
                // Komputer w sieci może nie odpowiadać. Sam skrót wie, czy prowadzi do folderu.
                if path::drive_kind(&goal) == path::NETWORK { was_folder.then_some(goal) } else { folder(goal) }
            }
            (None, _) => folder_of_item(&pointed(&link)?),
        };
    }
    // Reszta tylko jako znane miejsca Windows. Programy ze Startu odpadają od razu, bo jest ich dużo i nie są folderami.
    let lower = target.to_lowercase();
    if !lower.starts_with("shell:") && !lower.starts_with("::{") || lower.starts_with(r"shell:appsfolder\") {
        return None;
    }
    let _com = Com::new();
    folder_of_item(&unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(target), None) }.ok()?)
}

fn folder(path: String) -> Option<String> {
    fs::metadata(path::raw(&path)).is_ok_and(|about| about.is_dir()).then_some(path)
}

fn folder_of_item(item: &IShellItem) -> Option<String> {
    if let Some(path) = com::shown(item, SIGDN_FILESYSPATH).and_then(|path| path::normal(&path)) {
        return folder(path);
    }
    match com::shown(item, SIGDN_DESKTOPABSOLUTEPARSING)?.to_uppercase().as_str() {
        "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}" => Some(COMPUTER.to_owned()),
        "::{645FF040-5081-101B-9F08-00AA002F954E}" => Some(BIN.to_owned()),
        _ => None,
    }
}

fn existing(path: &str) -> Reply<String> {
    let path = path::normal(path).ok_or_else(|| words::pick("To nie jest plik na dysku.", "This is not a file on a drive."))?;
    if path::exists(&path) || path::is_root(&path) { Ok(path) } else { Err(words::say!("{} już nie ma.", "{} no longer exists.", quoted(&path))) }
}

fn window(owner: isize) -> Option<HWND> {
    (owner != 0).then_some(HWND(owner as _))
}

/// Okienko Windows „Otwórz za pomocą”.
pub fn open_with(owner: isize, path: &str) -> Reply<()> {
    let path = existing(path)?;
    let _com = Com::new();
    let file = HSTRING::from(path);
    let ask = OPENASINFO { pcszFile: PCWSTR(file.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC };
    match unsafe { SHOpenWithDialog(window(owner), &ask) } {
        Err(e) if !cancelled(e.code()) => Err(words(e.code())),
        _ => Ok(()),
    }
}

/// Okienko Windows „Właściwości”.
pub fn properties(owner: isize, paths: &[String]) -> Reply<()> {
    let paths = paths.iter().map(|path| existing(path)).collect::<Reply<Vec<_>>>()?;
    let failed = || words::pick("Windows nie pokazał właściwości.", "Windows did not show the properties.").to_owned();
    match paths.as_slice() {
        [] => Ok(()),
        [one] => {
            let _com = Com::new();
            let shown = unsafe { SHObjectProperties(window(owner), SHOP_FILEPATH, &HSTRING::from(one.as_str()), PCWSTR::null()) };
            shown.as_bool().then_some(()).ok_or_else(failed)
        }
        _ => {
            let (tell, told) = mpsc::channel();
            let host = thread::Builder::new().spawn(move || many_properties(&paths, |shown| { let _ = tell.send(shown); }));
            host.map_err(|_| failed())?;
            if told.recv().unwrap_or(false) { Ok(()) } else { Err(failed()) }
        }
    }
}

/// Okienko dla wielu plików żyje na własnym wątku Windows, ale pyta o nie nasz obiekt danych. Ten wątek musi więc
/// odpowiadać, dopóki okienko go trzyma.
fn many_properties(paths: &[String], tell: impl FnOnce(bool)) {
    const TICK: u32 = 500;
    let _com = Com::new();
    let Ok(data) = com::data(paths) else { return tell(false) };
    let ours = com::held(&data);
    let shown = unsafe { SHMultiFileProperties(&data, 0) }.is_ok();
    tell(shown);
    let start = Instant::now();
    while shown && (com::held(&data) > ours || start.elapsed() < Duration::from_secs(3)) {
        unsafe {
            MsgWaitForMultipleObjects(None, false, TICK, QS_ALLINPUT);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::temp::Temp;

    /// Zapisuje prawdziwy skrót.
    pub fn link(at: &str, to: &str) {
        let _com = Com::new();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(to), None).unwrap();
            link.SetIDList(com::Ids::of(&item).unwrap().0).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(at), true).unwrap();
        }
    }

    #[test]
    fn shortcuts_are_followed() {
        let temp = Temp::new("skróty");
        let (file, folder) = (temp.file("umowa ą.txt", "a"), temp.folder("Zdjęcia"));
        for (name, to) in [("plik.lnk", file.as_str()), ("folder.lnk", folder.as_str()), ("kosz.lnk", "shell:RecycleBinFolder")] {
            link(&temp.at(name), to);
        }
        assert_eq!((follow(&temp.at("plik.lnk")), follow(&temp.at("folder.lnk"))), (Some(file.clone()), Some(folder.clone())));
        assert_eq!((follow(&file), follow(&temp.at("nie ma.lnk")), follow(&temp.file("zły.lnk", "bzdury"))), (None, None, None));
        assert_eq!(folder_of(&temp.at("folder.lnk")), Some(folder.clone()));
        assert_eq!(folder_of(&temp.at("kosz.lnk")).as_deref(), Some(BIN));
        assert_eq!(folder_of(&temp.at("plik.lnk")), None);
        // Cel zniknął: skrót dalej wie, dokąd prowadził, ale to już nie folder.
        fs::remove_dir(&folder).unwrap();
        assert_eq!((follow(&temp.at("folder.lnk")), folder_of(&temp.at("folder.lnk"))), (Some(folder), None));
    }

    #[test]
    fn targets_from_the_shelf() {
        let downloads = crate::places::known(&windows::Win32::UI::Shell::FOLDERID_Downloads);
        assert_eq!(folder_of("shell:Downloads"), downloads);
        for (target, folder) in [
            ("shell:MyComputerFolder", Some(COMPUTER)),
            ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", Some(COMPUTER)),
            ("shell:RecycleBinFolder", Some(BIN)),
            ("bin:", Some(BIN)),
            ("c:/windows/", Some(r"C:\windows")),
            (r"C:\Windows\explorer.exe", None),
            ("shell:AppsFolder", None),
            (r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", None),
            ("shell:brak", None),
            ("dockyard:files", None),
            ("https://example.com", None),
            ("", None),
        ] {
            assert_eq!(folder_of(target).as_deref(), folder, "{target}");
        }
    }

    #[test]
    fn missing_files_have_no_windows_to_show() {
        assert_eq!(open_with(0, r"C:\nie ma.txt").unwrap_err(), "„nie ma.txt” już nie ma.");
        assert!(properties(0, &["bin:".into()]).is_err());
        assert_eq!(properties(0, &[]), Ok(()));
    }
}
