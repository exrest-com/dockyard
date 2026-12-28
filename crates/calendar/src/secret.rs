//! Adresy kalendarzy w Menedżerze poświadczeń Windows, a nie w ustawieniach Dockyard: plik z ustawieniami ludzie kopiują
//! i pokazują innym, a z takim adresem każdy widziałby cały kalendarz.

use crate::Link;
use windows::{
    core::{Result, HSTRING, PWSTR},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC},
    },
};

pub fn read(name: &str) -> Option<Link> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let one = &*found;
        let address = (!one.CredentialBlob.is_null()).then(|| std::slice::from_raw_parts(one.CredentialBlob, one.CredentialBlobSize as usize).to_vec());
        CredFree(found.cast());
        // Wpis mógł zmienić ktoś inny, więc sprawdzamy go jak wklejony.
        Link::new(&String::from_utf8(address?).ok()?)
    }
}

pub fn write(name: &str, link: &Link) -> Result<()> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // Nazwę użytkownika widać na liście w Windows, więc jest nią sam komputer.
    let (mut name, mut host, mut address) = (wide(name), wide(&link.host()), link.address.clone().into_bytes());
    let one = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        UserName: PWSTR(host.as_mut_ptr()),
        CredentialBlobSize: address.len() as u32,
        CredentialBlob: address.as_mut_ptr(),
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
        for address in ["https://example.org/private-a/basic.ics".into(), format!("https://example.org/{}", "b".repeat(1980))] {
            let link = Link::new(&address).unwrap();
            write(&name, &link).unwrap();
            assert_eq!(read(&name), Some(link));
        }
        forget(&name).unwrap();
        assert!(read(&name).is_none());
    }
}
