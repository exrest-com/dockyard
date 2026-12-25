// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): Hardware/Mutexes.cs.

//! Blokady wspólne z innymi programami do monitorowania. Magistrala jest jedna, a wybór rejestru
//! i odczyt to osobne kroki, więc dwa programy naraz czytałyby sobie nawzajem cudze wartości.

use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    time::Duration,
};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL, WAIT_ABANDONED, WAIT_OBJECT_0},
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        System::Threading::{
            CreateMutexW, OpenMutexW, ReleaseMutex, WaitForSingleObject, MUTEX_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
        },
    },
};

pub const ISA: &str = "Global\\Access_ISABUS.HTP.Method";
pub const PCI: &str = "Global\\Access_PCI";

/// `SDDL_REVISION_1` z nagłówków Windows.
const REVISION: u32 = 1;

pub struct Lock(OwnedHandle);

/// Zajęta blokada. Zwalnia się sama, ale musi to zrobić ten sam wątek, który ją zajął.
pub struct Held<'a>(&'a Lock);

impl Lock {
    /// Tworzy blokadę albo dołącza do istniejącej. Pełny dostęp dla wszystkich, tak jak w LibreHardwareMonitor:
    /// z domyślnym zabezpieczeniem usługi programy zwykłego użytkownika nie mogłyby z niej korzystać.
    pub fn open(name: &str) -> Option<Lock> {
        let name = HSTRING::from(name);
        let mut everyone = PSECURITY_DESCRIPTOR::default();
        let handle = unsafe {
            let text = w!("D:(A;;0x1f0001;;;WD)");
            ConvertStringSecurityDescriptorToSecurityDescriptorW(text, REVISION, &mut everyone, None).ok()?;
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: everyone.0,
                ..Default::default()
            };
            let created = CreateMutexW(Some(&security), false, &name);
            LocalFree(Some(HLOCAL(everyone.0)));
            // Inny program mógł utworzyć ją z węższymi prawami; do czekania wystarczą te dwa.
            created.or_else(|_| OpenMutexW(MUTEX_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE, false, &name)).ok()?
        };
        Some(Lock(unsafe { OwnedHandle::from_raw_handle(handle.0) }))
    }

    pub fn take(&self, limit: Duration) -> Option<Held<'_>> {
        let result = unsafe { WaitForSingleObject(self.handle(), limit.as_millis() as u32) };
        // Porzucona należy już do nas: poprzedni program zakończył się, nie zwalniając jej.
        (result == WAIT_OBJECT_0 || result == WAIT_ABANDONED).then_some(Held(self))
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let _ = unsafe { ReleaseMutex(self.0.handle()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn waits_only_for_a_while() {
        let name = crate::fake::lock_name();
        let (ours, theirs) = (Lock::open(&name).unwrap(), Lock::open(&name).unwrap());
        let held = theirs.take(SHORT).unwrap();
        // Wątek, który już ją ma, dostałby ją drugi raz, więc pyta inny.
        thread::scope(|scope| assert!(scope.spawn(|| ours.take(SHORT).is_none()).join().unwrap()));
        drop(held);
        thread::scope(|scope| assert!(scope.spawn(|| ours.take(SHORT).is_some()).join().unwrap()));
    }

    #[test]
    fn takes_over_after_a_program_that_died() {
        let name = crate::fake::lock_name();
        let (ours, theirs) = (Lock::open(&name).unwrap(), Lock::open(&name).unwrap());
        thread::scope(|scope| scope.spawn(|| std::mem::forget(theirs.take(SHORT).unwrap())).join().unwrap());
        assert!(ours.take(SHORT).is_some());
    }
}
