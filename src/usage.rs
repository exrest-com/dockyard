//! Jak często używa się programów. Windows prowadzi taki licznik na potrzeby własnego Startu.

use std::{collections::HashMap, time::{Duration, SystemTime, UNIX_EPOCH}};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ},
    },
};

const COUNTERS: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count"
);
/// Dawno nieużywane programy nie są już „często używane”.
const RECENT: Duration = Duration::from_secs(30 * 24 * 3600);

/// Identyfikator programu małymi literami → czas pracy z nim w sekundach.
pub fn seconds_by_app() -> HashMap<String, u32> {
    let mut found = HashMap::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, COUNTERS, None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return found;
        }
        for index in 0.. {
            let mut name = [0u16; 1024];
            let mut data = [0u8; 2048];
            let (mut name_len, mut data_len) = (name.len() as u32, data.len() as u32);
            let status = RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            );
            if status != ERROR_SUCCESS {
                break;
            }
            if let Some(seconds) = recent_seconds(&data[..data_len as usize], SystemTime::now()) {
                let name = String::from_utf16_lossy(&name[..name_len as usize]);
                found.insert(rot13(&name).to_lowercase(), seconds);
            }
        }
        let _ = RegCloseKey(key);
    }
    found
}

/// Wpis ma 72 bajty: pod 12 leży czas pracy w milisekundach, pod 60 data ostatniego uruchomienia.
fn recent_seconds(data: &[u8], now: SystemTime) -> Option<u32> {
    if data.len() != 72 {
        return None;
    }
    let focus = u32::from_le_bytes(data[12..16].try_into().ok()?);
    let ticks = u64::from_le_bytes(data[60..68].try_into().ok()?);
    // Windows liczy setki nanosekund od 1601 roku.
    let last = UNIX_EPOCH + Duration::from_secs((ticks / 10_000_000).checked_sub(11_644_473_600)?);
    let fresh = now.duration_since(last).unwrap_or_default() < RECENT;
    (fresh && focus >= 1000).then_some(focus / 1000)
}

/// Tak Windows zapisuje nazwy w tym kluczu.
fn rot13(text: &str) -> String {
    let turn = |c: char, base: u8| ((c as u8 - base + 13) % 26 + base) as char;
    text.chars()
        .map(|c| match c {
            'a'..='z' => turn(c, b'a'),
            'A'..='Z' => turn(c, b'A'),
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(focus: u32, last: u64) -> Vec<u8> {
        let mut data = vec![0; 72];
        data[12..16].copy_from_slice(&focus.to_le_bytes());
        data[60..68].copy_from_slice(&((last + 11_644_473_600) * 10_000_000).to_le_bytes());
        data
    }

    #[test]
    fn names_are_readable() {
        assert_eq!(rot13("Zvpebfbsg.Jvaqbjf.Rkcybere"), "Microsoft.Windows.Explorer");
    }

    #[test]
    fn only_recent_real_use_counts() {
        let now = UNIX_EPOCH + Duration::from_secs(1_790_000_000);
        assert_eq!(recent_seconds(&entry(90_000, 1_789_999_000), now), Some(90));
        assert_eq!(recent_seconds(&entry(90_000, 1_780_000_000), now), None); // sprzed miesięcy
        assert_eq!(recent_seconds(&entry(300, 1_789_999_000), now), None); // mignął
        assert_eq!(recent_seconds(&entry(90_000, 0)[..40], now), None);
    }
}
