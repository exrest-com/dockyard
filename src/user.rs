//! Nazwa i zdjęcie konta Windows. Ścieżki do zdjęcia trzyma rejestr pod identyfikatorem użytkownika.

use std::{fs, mem::size_of_val, path::PathBuf};
use windows::{
    core::{w, Owned, Result, HSTRING, PWSTR},
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL},
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
        System::{
            Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
};

pub struct User {
    pub name: String,
    /// Plik ze zdjęciem; brak oznacza, że konto go nie ma.
    pub picture: Option<Vec<u8>>,
}

pub fn user() -> User {
    User { name: std::env::var("USERNAME").unwrap_or_default(), picture: picture() }
}

fn picture() -> Option<Vec<u8>> {
    fs::read(picture_path().ok()?).ok()
}

fn picture_path() -> Result<PathBuf> {
    let key = HSTRING::from(format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{}", sid()?));
    let mut text = [0u16; 512];
    let mut size = size_of_val(&text) as u32;
    // 208 pikseli wystarcza na nasze kółko nawet przy skali 250%.
    unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("Image208"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
            .ok()?;
    }
    let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Ok(String::from_utf16_lossy(&text[..length]).into())
}

/// Identyfikator (SID) użytkownika, na którego koncie działa program.
pub fn sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut data = [0u64; 32]; // u64, bo struktura zaczyna się od wskaźnika
        let mut size = 0;
        GetTokenInformation(*token, TokenUser, Some(data.as_mut_ptr().cast()), size_of_val(&data) as u32, &mut size)?;
        let user = &*data.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let name = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(name?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_account() {
        assert!(sid().unwrap().starts_with("S-1-5-"));
        // Zdjęcia może nie być, ale jeśli jest, to nie puste.
        assert!(picture().is_none_or(|uri| uri.len() > 200));
    }
}
