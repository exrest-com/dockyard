//! Adresy kalendarzy i logowanie do Google w Menedżerze poświadczeń Windows, a nie w ustawieniach Dockyard: plik z ustawieniami
//! ludzie kopiują i pokazują innym, a z takim adresem każdy widziałby cały kalendarz.

use crate::{
    google::{Pass, Place},
    Link,
};
use windows::{
    core::{Result, HSTRING, PWSTR},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC},
    },
};

/// Skąd jest kalendarz. Program sprzed logowania do Google nie zna drugiego i mówi, że adresu nie ma.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Link(Link),
    Google(Place),
}

/// Wpis mógł zmienić ktoś inny, więc sprawdzamy go jak wklejony.
pub fn read(name: &str) -> Option<Source> {
    let text = get(name)?;
    Place::read(&text).map(Source::Google).or_else(|| Link::new(&text).map(Source::Link))
}

/// Nazwę użytkownika widać na liście w Windows, więc jest nią sam komputer.
pub fn write(name: &str, source: &Source) -> Result<()> {
    match source {
        Source::Link(link) => put(name, &link.host(), link.address.clone()),
        Source::Google(place) => put(name, "Google", place.write()),
    }
}

pub fn read_pass(name: &str) -> Option<Pass> {
    Pass::read(&get(name)?)
}

pub fn write_pass(name: &str, pass: &Pass) -> Result<()> {
    put(name, "Google", pass.write())
}

fn get(name: &str) -> Option<String> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let one = &*found;
        let text = (!one.CredentialBlob.is_null()).then(|| std::slice::from_raw_parts(one.CredentialBlob, one.CredentialBlobSize as usize).to_vec());
        CredFree(found.cast());
        String::from_utf8(text?).ok()
    }
}

fn put(name: &str, user: &str, text: String) -> Result<()> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut name, mut user, mut text) = (wide(name), wide(user), text.into_bytes());
    let one = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: text.len() as u32,
        CredentialBlob: text.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&one, 0) }
}

/// Brak wpisu to też sukces.
pub fn forget(name: &str) -> Result<()> {
    match unsafe { CredDeleteW(&HSTRING::from(name), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keeps_the_address_and_gives_it_back() {
        let name = format!("Dockyard calendar test {}", std::process::id());
        assert!(read(&name).is_none() && forget(&name).is_ok());
        let links = ["https://example.org/private-a/basic.ics".into(), format!("https://example.org/{}", "b".repeat(1980))].map(|address| Source::Link(Link::new(&address).unwrap()));
        let places = ["google-main:ada@example.org".into(), format!("google:{}", "b".repeat(1000))].map(|text| Source::Google(Place::read(&text).unwrap()));
        for source in links.into_iter().chain(places) {
            write(&name, &source).unwrap();
            assert_eq!(read(&name), Some(source));
            assert!(read_pass(&name).is_none(), "kalendarz to nie logowanie");
        }
        // Google obiecuje, że stała przepustka ma najwyżej 512 znaków.
        let pass = Pass { refresh: "r".repeat(2048), whose: "w".repeat(43) };
        write_pass(&name, &pass).unwrap();
        assert!(read_pass(&name) == Some(pass) && read(&name).is_none());
        forget(&name).unwrap();
        assert!(read(&name).is_none());
    }
}
