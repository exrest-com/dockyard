// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// Partial Copyright (C) Michael Möller <mmoeller@openhardwaremonitor.org> and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): Hardware/Cpu/Amd17Cpu.cs, Hardware/Cpu/IntelCpu.cs
// i rozpoznanie z Hardware/Cpu/CpuId.cs.

//! Temperatura całego procesora: AMD Zen przez `AMDFamily17`, Intel przez `IntelMSR`.

use crate::{degrees, Module};
use std::arch::x86_64::__cpuid;
use windows::Win32::System::{
    SystemInformation::GROUP_AFFINITY,
    Threading::{GetCurrentThread, SetThreadGroupAffinity},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// O ile stopni układ zawyża odczyt; dotyczy kilku pierwszych Ryzenów i Threadripperów.
    Amd {
        above: u32,
    },
    Intel,
}

/// To, co procesor mówi o sobie.
struct Identity {
    vendor: String,
    family: u32,
    model: u32,
    name: String,
    /// Czy ma jeden wspólny czujnik dla całego procesora (Intel od Sandy Bridge).
    package: bool,
}

pub struct Cpu {
    pub kind: Kind,
    pub module: Box<dyn Module>,
}

impl Identity {
    fn read() -> Identity {
        let text = |registers: &[u32]| {
            let bytes: Vec<u8> = registers.iter().flat_map(|register| register.to_le_bytes()).collect();
            String::from_utf8_lossy(&bytes).trim_matches(['\0', ' ']).to_owned()
        };
        let ask = |leaf| __cpuid(leaf);
        let (basic, extended) = (ask(0), ask(0x8000_0000).eax);
        let signature = ask(1).eax;
        let name = if extended >= 0x8000_0004 {
            text(&[0x8000_0002, 0x8000_0003, 0x8000_0004].map(ask).map(|part| [part.eax, part.ebx, part.ecx, part.edx]).concat())
        } else {
            String::new()
        };
        Identity {
            vendor: text(&[basic.ebx, basic.edx, basic.ecx]),
            family: (signature >> 20 & 0xFF) + (signature >> 8 & 0xF),
            model: (signature >> 12 & 0xF0) + (signature >> 4 & 0xF),
            name,
            package: basic.eax >= 6 && ask(6).eax & 0x40 != 0,
        }
    }

    fn kind(&self) -> Option<Kind> {
        match (self.vendor.as_str(), self.family) {
            ("AuthenticAMD", 0x17 | 0x19 | 0x1A) => {
                let named = |parts: &[&str]| parts.iter().any(|part| self.name.contains(part));
                let above = if named(&["1600X", "1700X", "1800X"]) {
                    20
                } else if named(&["Threadripper 19", "Threadripper 29"]) {
                    27
                } else if named(&["2700X"]) {
                    10
                } else {
                    0
                };
                Some(Kind::Amd { above })
            }
            ("GenuineIntel", 6) if self.package && INTEL.contains(&self.model) => Some(Kind::Intel),
            _ => None,
        }
    }
}

/// Modele, w których LibreHardwareMonitor bierze temperaturę graniczną z rejestru procesora.
const INTEL: &[u32] = &[
    0x1A, 0x1E, 0x1F, 0x25, 0x2C, 0x2E, 0x2F, // Nehalem
    0x2A, 0x2D, 0x3A, 0x3E, // Sandy Bridge, Ivy Bridge
    0x3C, 0x3F, 0x45, 0x46, 0x3D, 0x47, 0x4F, 0x56, // Haswell, Broadwell
    0x36, 0x37, 0x4A, 0x4D, 0x5A, 0x5D, 0x4C, 0x5C, 0x5F, 0x7A, 0x86, 0x96, 0x9C, // Atom i pokrewne
    0x4E, 0x5E, 0x55, 0x8E, 0x9E, 0x66, 0xA5, 0xA6, // Skylake do Comet Lake
    0x7D, 0x7E, 0x6A, 0x6C, 0x8C, 0x8D, 0xA7, 0x8F, // Ice Lake, Tiger Lake, Rocket Lake, Sapphire Rapids
    0x97, 0x9A, 0xBE, 0xB7, 0xBA, 0xBF, // Alder Lake, Raptor Lake
    0xAA, 0xAC, 0xB5, 0xC5, 0xC6, 0xBD, 0xCC, // Meteor Lake, Arrow Lake, Lunar Lake, Panther Lake
];

impl Kind {
    /// Procesor tego komputera. Pusty, gdy nie umiemy go odczytać.
    pub fn here() -> Option<Kind> {
        Identity::read().kind()
    }
}

impl Cpu {
    /// Przy AMD trzeba przedtem zająć `locks::PCI`.
    pub fn heat(&self) -> Option<u8> {
        match self.kind {
            Kind::Amd { above } => self.amd(above),
            Kind::Intel => self.intel(),
        }
    }

    fn amd(&self, above: u32) -> Option<u8> {
        const CURRENT: u64 = 0x0005_9800;
        const RANGE: u32 = 0x8_0000;
        const JUNCTION: u32 = 0x3_0000;
        let raw = self.ask("ioctl_read_smn", CURRENT)? as u32;
        // Ósme części stopnia. Jedna z dwóch flag znaczy, że skala zaczyna się od -49 °C.
        let shifted = raw & RANGE != 0 || raw & JUNCTION == JUNCTION;
        let below = if shifted { 49 } else { 0 } + above as i32;
        let heat = ((raw >> 21) as f32 / 8.0).round() as i32 - below;
        u8::try_from(heat).ok().and_then(degrees)
    }

    /// Procesor podaje, ile stopni brakuje mu do temperatury granicznej.
    fn intel(&self) -> Option<u8> {
        const TARGET: u64 = 0x1A2;
        const PACKAGE: u64 = 0x1B1;
        const VALID: u64 = 0x8000_0000;
        let _pin = Pin::first();
        let limit = (self.ask("ioctl_read_msr", TARGET)? >> 16) as u8;
        let status = self.ask("ioctl_read_msr", PACKAGE)?;
        if status & VALID == 0 {
            return None;
        }
        limit.checked_sub((status >> 16 & 0x7F) as u8).and_then(degrees)
    }

    fn ask(&self, name: &str, about: u64) -> Option<u64> {
        let mut answer = [0];
        self.module.run(name, &[about], &mut answer)?;
        Some(answer[0])
    }
}

/// Trzyma wątek na pierwszym rdzeniu, bo każdy rdzeń ma własne rejestry.
struct Pin(GROUP_AFFINITY);

impl Pin {
    fn first() -> Option<Pin> {
        let mut before = GROUP_AFFINITY::default();
        let first = GROUP_AFFINITY { Mask: 1, ..Default::default() };
        unsafe { SetThreadGroupAffinity(GetCurrentThread(), &first, Some(&mut before)) }.as_bool().then_some(Pin(before))
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        let _ = unsafe { SetThreadGroupAffinity(GetCurrentThread(), &self.0, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Registers(HashMap<(&'static str, u64), u64>);

    impl Module for Registers {
        fn run(&self, name: &str, input: &[u64], output: &mut [u64]) -> Option<()> {
            let ([about], [answer]) = (input, output) else { return None };
            *answer = *self.0.iter().find(|((known, number), _)| *known == name && number == about)?.1;
            Some(())
        }
    }

    fn amd(name: &str, raw: u32) -> Option<u8> {
        let ryzen = Identity { vendor: "AuthenticAMD".into(), family: 0x1A, model: 0x44, name: name.into(), package: false };
        let module = Box::new(Registers([(("ioctl_read_smn", 0x59800), raw as u64)].into()));
        Cpu { kind: ryzen.kind().unwrap(), module }.heat()
    }

    fn intel(target: u64, status: u64) -> Option<u8> {
        let answers = [(("ioctl_read_msr", 0x1A2), target), (("ioctl_read_msr", 0x1B1), status)];
        Cpu { kind: Kind::Intel, module: Box::new(Registers(answers.into())) }.heat()
    }

    /// Tyle stopni wpisuje układ, licząc od zera swojej skali.
    fn raw(degrees: f32) -> u32 {
        ((degrees * 8.0) as u32) << 21
    }

    #[test]
    fn reads_a_ryzen() {
        let new = "AMD Ryzen 7 9800X3D 8-Core Processor";
        assert_eq!(amd(new, raw(61.0)), Some(61));
        assert_eq!(amd(new, raw(61.0 + 49.0) | 0x8_0000), Some(61));
        assert_eq!(amd(new, raw(61.0 + 49.0) | 0x3_0000), Some(61));
        assert_eq!(amd(new, raw(61.0) | 0x1_0000), Some(61)); // jeden z dwóch bitów to jeszcze nie przesunięcie
        assert_eq!(amd("AMD Ryzen 7 1700X Eight-Core Processor", raw(75.0)), Some(55));
        assert_eq!(amd("AMD Ryzen 7 2700X Eight-Core Processor", raw(75.0)), Some(65));
        assert_eq!(amd("AMD Ryzen Threadripper 1950X 16-Core Processor", raw(75.0)), Some(48));
    }

    #[test]
    fn rejects_impossible_heat() {
        assert_eq!(amd("", 0), None);
        assert_eq!(amd("", u32::MAX), None);
        assert_eq!(amd("", raw(20.0) | 0x8_0000), None);
        assert_eq!(intel(100 << 16, 0), None); // brak bitu ważności
        assert_eq!(intel(0, 0x8000_0000), None);
        assert_eq!(intel(100 << 16, 0x8000_0000 | 100 << 16), None);
        assert_eq!(Cpu { kind: Kind::Intel, module: Box::new(Registers(HashMap::new())) }.heat(), None);
    }

    #[test]
    fn reads_an_intel() {
        assert_eq!(intel(100 << 16, 0x8000_0000 | 45 << 16), Some(55));
        assert_eq!(intel(0x0564_0000, 0x8842_0000), Some(34)); // sąsiednie bity to inne ustawienia
        assert_eq!(intel(115 << 16, 0x8000_0000), Some(115));
    }

    #[test]
    fn knows_which_processors_it_can_read() {
        let kind = |vendor: &str, family, model, package| {
            Identity { vendor: vendor.into(), family, model, name: String::new(), package }.kind()
        };
        for family in [0x17, 0x19, 0x1A] {
            assert_eq!(kind("AuthenticAMD", family, 0x44, false), Some(Kind::Amd { above: 0 }));
        }
        assert_eq!(kind("AuthenticAMD", 0x15, 0x02, false), None);
        assert_eq!(kind("GenuineIntel", 6, 0xB7, true), Some(Kind::Intel));
        assert_eq!(kind("GenuineIntel", 6, 0xB7, false), None);
        assert_eq!(kind("GenuineIntel", 6, 0x17, true), None);
        assert_eq!(kind("HygonGenuine", 0x18, 0, false), None);
    }

    #[test]
    fn reads_this_processor() {
        let this = Identity::read();
        assert!(!this.vendor.is_empty() && this.family > 0);
        println!("{} {:#x} {:#x} {:?} {:?}", this.vendor, this.family, this.model, this.name, this.kind());
    }
}
