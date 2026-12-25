// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// Partial Copyright (C) Michael Möller <mmoeller@openhardwaremonitor.org> and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): Hardware/Motherboard/Lpc/IT87XX.cs i rozpoznanie z LpcIO.cs.

//! Układy ITE IT86xx i IT87xx. Co jest gdzie podłączone, zależy od płyty, więc wejścia mają same numery.

use crate::{
    degrees,
    slot::{Access, Key, Registers, Slot},
    speed, turns, Chip, Input, Spin, Values,
};

const ENVIRONMENT: u8 = 0x04;
const HEAT: u16 = 0x29;
const TACH: [u16; 6] = [0x0D, 0x0E, 0x0F, 0x80, 0x82, 0x4C];
const TACH_HIGH: [u16; 6] = [0x18, 0x19, 0x1A, 0x81, 0x83, 0x4D];
const PWM: [u16; 6] = [0x15, 0x16, 0x17, 0x7F, 0xA7, 0xAF];
const PWM_8665: [u16; 6] = [0x15, 0x16, 0x17, 0x1E, 0x1F, 0x92];
const PWM_VALUE: [u16; 6] = [0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB];

pub struct Ite {
    id: u16,
    version: u8,
    layout: Layout,
    registers: Registers,
}

struct Layout {
    name: &'static str,
    heats: u16,
    fans: usize,
    pwms: usize,
    /// Wypełnienie w osobnym rejestrze, ośmiobitowe; w starszych siedem bitów w rejestrze sterującym.
    wide: bool,
}

fn layout(id: u16) -> Option<Layout> {
    let (name, heats, fans, pwms, wide) = match id {
        0x8613 => ("it8613e", 4, 5, 4, true),
        0x8620 => ("it8620e", 3, 5, 5, true),
        0x8625 => ("it8625e", 3, 6, 6, true),
        0x8628 => ("it8628e", 6, 6, 6, true),
        0x8631 => ("it8631e", 2, 2, 2, true),
        0x8638 => ("it8638e", 2, 2, 2, true),
        0x8655 => ("it8655e", 6, 3, 3, true),
        0x8665 => ("it8665e", 6, 6, 6, true),
        0x8686 => ("it8686e", 7, 6, 5, true),
        0x8688 => ("it8688e", 6, 6, 5, true),
        0x8689 => ("it8689e", 6, 6, 6, true),
        0x8695 => ("it87952e", 3, 3, 3, true),
        0x8696 => ("it8696e", 6, 6, 6, true),
        0x8705 => ("it8705f", 3, 3, 3, false),
        0x8712 => ("it8712f", 3, 5, 3, false),
        0x8716 => ("it8716f", 3, 5, 3, false),
        0x8718 => ("it8718f", 3, 5, 3, false),
        0x8720 => ("it8720f", 3, 5, 3, false),
        0x8721 => ("it8721f", 3, 5, 3, true),
        0x8726 => ("it8726f", 3, 5, 3, false),
        0x8728 => ("it8728f", 3, 5, 3, true),
        0x8733 => ("it8792e", 3, 3, 3, true),
        0x8771 => ("it8771e", 3, 5, 3, false),
        0x8772 => ("it8772e", 3, 5, 3, true),
        0x8790 => ("it8790e", 3, 5, 3, false),
        _ => return None,
    };
    Some(Layout { name, heats, fans, pwms, wide })
}

impl Ite {
    pub fn find(slot: Slot) -> Option<Ite> {
        // Drugi układ bywa już otwarty. Ponowne hasło psuje wtedy jego numer, więc najpierw samo pytanie.
        let open = slot.second().then(|| slot.id()).flatten().filter(|id| *id != 0xFFFF);
        let id = match open {
            Some(id) => id,
            None => {
                slot.enter(Key::Ite)?;
                slot.id()?
            }
        };
        let Some(layout) = layout(id) else {
            if !matches!(id, 0 | 0xFFFF) {
                slot.leave(Key::Ite)?;
            }
            return None;
        };
        let place = Self::place(&slot);
        slot.leave(Key::Ite)?;
        let (base, version) = place?;
        // IT8688E nie oddaje numeru wybranego rejestru, więc nie ma czego sprawdzać.
        let access = Access::Flat { verify: id != 0x8688 };
        let chip = Ite { id, version, layout, registers: Registers::new(slot, base, access) };
        chip.ready()?;
        Some(chip)
    }

    fn place(slot: &Slot) -> Option<(u16, u8)> {
        slot.find_ports()?;
        slot.device(ENVIRONMENT)?;
        Some((slot.base(0x60)?, slot.config(0x22)? & 0x0F))
    }

    fn banked(&self) -> bool {
        matches!(self.id, 0x8655 | 0x8665)
    }

    fn ready(&self) -> Option<()> {
        if self.banked() {
            self.registers.first_bank()?;
        }
        let ours = matches!(self.registers.read(0x58)?, 0x90 | 0x7F);
        // Ten bit konfiguracji jest zawsze ustawiony, poza dwoma układami z bankami.
        (ours && (self.banked() || self.registers.read(0x00)? & 0x10 != 0)).then_some(())
    }

    fn rpm(&self, i: usize) -> Option<u32> {
        // Dwa najstarsze układy we wczesnych wersjach mają licznik ośmiobitowy z dzielnikiem.
        if matches!((self.id, self.version), (0x8705, ..=2) | (0x8712, ..=7)) {
            let count = self.registers.read(TACH[i])?;
            let divisor = if i < 2 { 1 << (self.registers.read(0x0B)? >> (3 * i) & 7) } else { 2 };
            return match count {
                0 => None,
                0xFF => Some(0),
                _ => turns(1.35e6 / (count as f32 * divisor as f32)),
            };
        }
        // Dalsze wejścia trzeba włączyć, zanim zaczną liczyć.
        let (switch, bit) = match i {
            3 => (0x0C, 4),
            4 => (0x0C, 5),
            5 if self.id == 0x8665 => (0x0B, 3),
            5 => (0x0C, 2),
            _ => (0, 0),
        };
        if switch != 0 && self.registers.read(switch)? & 1 << bit == 0 {
            return None;
        }
        let (low, high) = if i == 5 && self.is_8665() { (0x93, 0x94) } else { (TACH[i], TACH_HIGH[i]) };
        match u16::from_le_bytes([self.registers.read(low)?, self.registers.read(high)?]) {
            0..=0x3F => None,
            0xFFFF => Some(0),
            count => turns(1.35e6 / (count as f32 * 2.0)),
        }
    }

    /// Wypełnienie. Gdy wentylatorem kieruje sam układ, nie da się go odczytać.
    fn speed(&self, i: usize) -> Option<u8> {
        let control = self.registers.read(if self.is_8665() { PWM_8665[i] } else { PWM[i] })?;
        if control & 0x80 != 0 {
            None
        } else if self.layout.wide {
            Some(speed(self.registers.read(PWM_VALUE[i])?, 0xFF))
        } else {
            Some(speed(control, 0x7F))
        }
    }

    /// IT8665E i IT8625E mają kilka rejestrów w innych miejscach.
    fn is_8665(&self) -> bool {
        matches!(self.id, 0x8665 | 0x8625)
    }
}

impl Chip for Ite {
    fn name(&self) -> &'static str {
        self.layout.name
    }

    fn sensors(&self) -> Vec<Input> {
        (0..self.layout.heats).map(|i| Input::plain(format!("heat{i}"))).collect()
    }

    fn fans(&self) -> Vec<Input> {
        (0..self.layout.fans).map(|i| Input::plain(format!("fan{i}"))).collect()
    }

    fn measure(&self) -> Option<Values> {
        self.ready()?;
        let heats = (0..self.layout.heats).map(|i| self.registers.read(HEAT + i).and_then(degrees)).collect();
        let fan =
            |i| Spin { speed: if i < self.layout.pwms { self.speed(i) } else { None }, rpm: self.rpm(i), ..Spin::default() };
        Some(Values { heats, fans: (0..self.layout.fans).map(fan).collect() })
    }
}
