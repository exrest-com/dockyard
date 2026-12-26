//! Gdzie jest OpenBot, w jakiej wersji i czy pozwala na pytania. Do jego danych nie zaglądamy.

use std::{
    env,
    ffi::c_void,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO},
        System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
    },
};

pub const FILE: &str = "OpenBot.exe";
/// Wpis instalatora; zna folder także wtedy, gdy człowiek wybrał własny.
const SETUP: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\df305836-e26f-5152-8da0-cadfa0a70d09");

/// Plik programu, jeśli jest na tym komputerze.
pub fn find() -> Option<PathBuf> {
    let usual = env::var_os("LOCALAPPDATA").map(|local| Path::new(&local).join(r"Programs\OpenBot").join(FILE));
    usual.filter(|exe| exe.is_file()).or_else(|| [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(icon).find_map(|icon| from_icon(&icon)))
}

/// Instalator wskazuje ikonę w samym programie: `C:\…\OpenBot.exe,0`.
fn from_icon(icon: &str) -> Option<PathBuf> {
    let exe = PathBuf::from(icon.rsplit_once(',').map_or(icon, |(file, _)| file).trim_matches('"'));
    (exe.is_absolute() && exe.file_name()?.eq_ignore_ascii_case(FILE) && exe.is_file()).then_some(exe)
}

fn icon(root: HKEY) -> Option<String> {
    let mut text = [0u16; 512];
    let mut size = size_of_val(&text) as u32;
    unsafe { RegGetValueW(root, SETUP, w!("DisplayIcon"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) }.ok().ok()?;
    let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..length]))
}

/// Czy OpenBot przygotował miejsce dla skryptów, czyli czy któryś agent na nie pozwala. W środku leży hasło,
/// więc pytamy tylko o to, czy folder istnieje.
pub fn scripts_allowed() -> bool {
    env::var_os("APPDATA").is_some_and(|data| Path::new(&data).join(r"OpenBot\automation").is_dir())
}

/// Wersja zapisana w pliku programu, np. `0.95.0`.
pub fn version(exe: &Path) -> Option<String> {
    let file = HSTRING::from(exe);
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut found, mut length) = (std::ptr::null_mut::<c_void>(), 0);
        let there = VerQueryValueW(data.as_ptr().cast(), w!(r"\"), &mut found, &mut length).as_bool();
        if !there || found.is_null() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = found.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (high, low) = (info.dwProductVersionMS, info.dwProductVersionLS);
        Some(format!("{}.{}.{}", high >> 16, high & 0xffff, low >> 16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_tells_its_version() {
        let system = PathBuf::from(env::var_os("WINDIR").unwrap());
        let told = version(&system.join("explorer.exe")).unwrap();
        assert!(told.starts_with("10.0.") && told.len() > 6, "{told}");
        assert_eq!((version(&system.join("win.ini")), version(Path::new("nie-ma.exe"))), (None, None));
    }

    #[test]
    fn the_installer_may_point_to_another_folder() {
        let dir = env::temp_dir().join(format!("dockyard-openbot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(FILE);
        assert_eq!(from_icon(&format!("{},0", exe.display())), None, "wpis po odinstalowanym programie");
        std::fs::write(&exe, "").unwrap();
        assert_eq!(from_icon(&format!("{},0", exe.display())), Some(exe.clone()));
        assert_eq!(from_icon(&format!("\"{}\"", exe.display())), Some(exe.clone()));
        std::fs::write(dir.join("inny.exe"), "").unwrap();
        for strange in ["", ",0", "OpenBot.exe,0", &dir.join("inny.exe").display().to_string()] {
            assert_eq!(from_icon(strange), None, "{strange}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
