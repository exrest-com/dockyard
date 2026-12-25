// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): KernelDriver/PawnIo/PawnIo.cs.

//! Rozmowa ze sterownikiem PawnIO. Wykonuje on tylko podpisane moduły, a każdy moduł ma własny uchwyt.

use crate::{Module, Trouble};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::{
    core::w,
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_READ_DATA, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_DATA, OPEN_EXISTING,
        },
        System::{
            Services::{
                CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
                SERVICE_STATUS,
            },
            IO::DeviceIoControl,
        },
    },
};
use windows_registry::LOCAL_MACHINE;

const DEVICE: u32 = 41394 << 16;
const LOAD: u32 = DEVICE | 0x821 << 2;
const RUN: u32 = DEVICE | 0x841 << 2;
/// Tyle bajtów zajmuje nazwa funkcji, razem z zerem na końcu.
const NAME: usize = 32;
/// Starsze wersje blokował FACEIT; zob. `docs/wentylatory.md`.
const OLDEST: [u32; 3] = [2, 2, 0];

/// Załadowany moduł. Upuszczenie zamyka uchwyt, a razem z nim znika moduł w sterowniku.
pub(crate) struct Driver(OwnedHandle);

/// Wersja zainstalowanego sterownika. Bywa, że wpis został po odinstalowaniu, więc nie dowodzi, że sterownik działa.
pub fn version() -> Option<String> {
    LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO").ok()?.get_string("DisplayVersion").ok()
}

/// Czy sterownik jest, wpuszcza nas i nie jest za stary.
pub(crate) fn check() -> Result<(), Trouble> {
    judge(device().map(drop), version())
}

/// To samo według Windows, bez otwierania sterownika. Uprawnień więc nie sprawdza.
pub(crate) fn installed() -> Result<(), Trouble> {
    judge(if runs() { Ok(()) } else { Err(Trouble::NoDriver) }, version())
}

fn runs() -> bool {
    let mut now = SERVICE_STATUS::default();
    unsafe {
        let Ok(manager) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else { return false };
        if let Ok(driver) = OpenServiceW(manager, w!("PawnIO"), SERVICE_QUERY_STATUS) {
            let _ = QueryServiceStatus(driver, &mut now);
            let _ = CloseServiceHandle(driver);
        }
        let _ = CloseServiceHandle(manager);
    }
    now.dwCurrentState == SERVICE_RUNNING
}

/// Za stary sterownik ma pierwszeństwo przed brakiem uprawnień, bo te i tak by nie pomogły.
fn judge(device: Result<(), Trouble>, version: Option<String>) -> Result<(), Trouble> {
    match device {
        Err(Trouble::NoDriver) => device,
        _ if !version.as_deref().is_some_and(fresh) => Err(Trouble::Old(version)),
        _ => device,
    }
}

fn fresh(version: &str) -> bool {
    let numbers: Option<Vec<u32>> = version.trim().split('.').map(|part| part.parse().ok()).collect();
    numbers.is_some_and(|numbers| numbers.len() >= 2 && numbers.as_slice() >= &OLDEST[..numbers.len().min(3)])
}

fn device() -> Result<OwnedHandle, Trouble> {
    let opened = unsafe {
        CreateFileW(
            w!(r"\\?\GLOBALROOT\Device\PawnIO"),
            (FILE_READ_DATA | FILE_WRITE_DATA).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    match opened {
        Ok(handle) => Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) }),
        Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => Err(Trouble::NoAccess),
        Err(_) => Err(Trouble::NoDriver),
    }
}

impl Driver {
    /// Ładuje moduł z treści pliku `.bin`. Nazwa służy tylko do opisu kłopotu.
    pub fn load(name: &'static str, module: &[u8]) -> Result<Driver, Trouble> {
        let driver = Driver(device()?);
        driver.control(LOAD, module, &mut []).ok_or(Trouble::Rejected(name))?;
        Ok(driver)
    }

    /// Ile bajtów odpowiedzi przyszło.
    fn control(&self, code: u32, input: &[u8], output: &mut [u8]) -> Option<usize> {
        let mut got = 0;
        let handle = HANDLE(self.0.as_raw_handle());
        let (from, to) = (input.as_ptr().cast(), output.as_mut_ptr().cast());
        unsafe {
            DeviceIoControl(handle, code, Some(from), input.len() as u32, Some(to), output.len() as u32, Some(&mut got), None)
        }
        .ok()?;
        Some(got as usize)
    }
}

impl Module for Driver {
    fn run(&self, name: &str, input: &[u64], output: &mut [u64]) -> Option<()> {
        let mut answer = vec![0; size_of_val(output)];
        let got = self.control(RUN, &message(name, input), &mut answer)?;
        // LibreHardwareMonitor bierze w takim razie zera. My wolimy brak odczytu niż zmyślony.
        if got != answer.len() {
            return None;
        }
        for (number, bytes) in output.iter_mut().zip(answer.as_chunks().0) {
            *number = u64::from_le_bytes(*bytes);
        }
        Some(())
    }
}

fn message(name: &str, input: &[u64]) -> Vec<u8> {
    let mut message = name.as_bytes()[..name.len().min(NAME - 1)].to_vec();
    message.resize(NAME, 0);
    message.extend(input.iter().flat_map(|number| number.to_le_bytes()));
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_an_outdated_driver() {
        for version in ["2.2.0", "2.2", "2.2.0.0", "2.2.1", "2.10.0", "3.0", "10.0.0"] {
            assert!(fresh(version), "{version}");
        }
        for version in ["2.1.9", "2.1", "1.9.0", "1.99.99.99", "2", "", "nowa", "2.2.0-beta"] {
            assert!(!fresh(version), "{version}");
        }
    }

    #[test]
    fn tells_troubles_apart() {
        let new = || Some("2.2.0".to_string());
        assert_eq!(judge(Ok(()), new()), Ok(()));
        assert_eq!(judge(Err(Trouble::NoAccess), new()), Err(Trouble::NoAccess));
        // Wpis w rejestrze zostaje po odinstalowaniu; liczy się samo urządzenie.
        assert_eq!(judge(Err(Trouble::NoDriver), new()), Err(Trouble::NoDriver));
        let old = Some("2.1.0".to_string());
        assert_eq!(judge(Ok(()), old.clone()), Err(Trouble::Old(old.clone())));
        assert_eq!(judge(Err(Trouble::NoAccess), old.clone()), Err(Trouble::Old(old)));
        assert_eq!(judge(Ok(()), None), Err(Trouble::Old(None)));
    }

    #[test]
    fn packs_the_name_and_numbers() {
        let message = message("ioctl_pio_outb", &[0x2E, 0x87]);
        assert_eq!(message.len(), 48);
        assert_eq!(&message[..15], b"ioctl_pio_outb\0");
        assert_eq!((message[32], message[40]), (0x2E, 0x87));
        assert_eq!((LOAD, RUN), (0xA1B2_2084, 0xA1B2_2104));
    }
}
