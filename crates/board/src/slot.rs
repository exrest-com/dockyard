// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// Partial Copyright (C) Michael Möller <mmoeller@openhardwaremonitor.org> and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): KernelDriver/PawnIo/LpcPort.cs, KernelDriver/RawSuperIoRegister.cs
// i wspólne części Hardware/Motherboard/Lpc/LpcIO.cs.

//! Gniazdo Super I/O przez moduł `LpcIO`. Wszystkie zapisy do portów są w tym pliku: wejście w tryb konfiguracji,
//! wybór urządzenia, rejestru i banku oraz otwarcie portów pomiarowych (`unlock`). Obroty zmienia tylko
//! `Registers::write`; przy samym odczycie nikt go nie woła.

use crate::Module;
use std::{
    cell::Cell,
    thread::sleep,
    time::{Duration, Instant},
};

const CHIP_ID: u8 = 0x20;
const DEVICE_SELECT: u8 = 0x07;
/// Od tego adresu, licząc od bazy układu, idą port numeru rejestru i port wartości.
const INDEX: u16 = 5;
const DATA: u16 = 6;
/// Numer banku w układach z bankami i strony w układach z własnym kontrolerem.
const BANK_SELECT: u8 = 0x4E;
const PAGE: u16 = 4;
const PAGE_FREE: u8 = 0xFF;
/// Tyle razem czekamy na stronę przy odczycie całego układu.
pub const PAGE_LIMIT: Duration = Duration::from_millis(500);

/// Hasło, które otwiera konfigurację układu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Nuvoton,
    Ite,
}

pub struct Slot {
    module: Box<dyn Module>,
    index: u16,
}

impl Slot {
    /// `number`: 0 to porty 0x2E i 0x2F, 1 to 0x4E i 0x4F.
    pub fn select(module: Box<dyn Module>, number: u64) -> Option<Slot> {
        module.run("ioctl_select_slot", &[number], &mut [])?;
        Some(Slot { module, index: if number == 0 { 0x2E } else { 0x4E } })
    }

    pub fn second(&self) -> bool {
        self.index == 0x4E
    }

    pub fn enter(&self, key: Key) -> Option<()> {
        let last = if self.second() { 0xAA } else { 0x55 };
        let word: &[u8] = match key {
            Key::Nuvoton => &[0x87, 0x87],
            Key::Ite => &[0x87, 0x01, 0x55, last],
        };
        word.iter().try_for_each(|byte| self.put(self.index, *byte))
    }

    pub fn leave(&self, key: Key) -> Option<()> {
        match key {
            Key::Nuvoton => self.put(self.index, 0xAA),
            // Drugi układ ITE po wyjściu przedstawia się potem błędnie, więc zostaje otwarty.
            Key::Ite if self.second() => Some(()),
            Key::Ite => self.set_config(0x02, 0x02),
        }
    }

    /// Numer układu razem z wersją.
    pub fn id(&self) -> Option<u16> {
        self.config_word(CHIP_ID)
    }

    /// Moduł sam szuka adresów układu i dopiero potem wpuszcza do jego portów.
    pub fn find_ports(&self) -> Option<()> {
        self.module.run("ioctl_find_bars", &[], &mut [])
    }

    pub fn device(&self, number: u8) -> Option<()> {
        self.set_config(DEVICE_SELECT, number)
    }

    /// Adres portów z podanego rejestru. Pusty, gdy dwa odczyty się różnią albo adres jest niemożliwy.
    /// Najniższe trzy bity nie należą do adresu (tak samo liczy moduł `LpcIO`), a niektóre BIOS-y coś w nich zostawiają.
    pub fn base(&self, register: u8) -> Option<u16> {
        let first = self.config_word(register)?;
        sleep(Duration::from_millis(1));
        let base = first & !7;
        (self.config_word(register)? == first && base >= 0x100 && base & 0xF000 == 0).then_some(base)
    }

    pub fn config(&self, register: u8) -> Option<u8> {
        self.ask("ioctl_superio_inb", register.into()).map(|value| value as u8)
    }

    /// Układy Nuvoton od NCT6791D potrafią zamknąć porty pomiarowe, a BIOS robi to także po każdym wybudzeniu.
    /// Bez zdjęcia tej jednej flagi (rejestr 0x28, bit 4) nie da się z nich nic odczytać.
    pub fn unlock(&self, id: u16) -> Option<()> {
        const OPTIONS: u8 = 0x28;
        const CLOSED: u8 = 0x10;
        if self.id()? != id {
            return None;
        }
        let options = self.config(OPTIONS)?;
        if options & CLOSED != 0 {
            self.set_config(OPTIONS, options & !CLOSED)?;
        }
        Some(())
    }

    fn config_word(&self, register: u8) -> Option<u16> {
        self.ask("ioctl_superio_inw", register.into()).map(|value| value as u16)
    }

    fn set_config(&self, register: u8, value: u8) -> Option<()> {
        self.module.run("ioctl_superio_outb", &[register.into(), value.into()], &mut [])
    }

    fn get(&self, port: u16) -> Option<u8> {
        self.ask("ioctl_pio_inb", port.into()).map(|value| value as u8)
    }

    fn put(&self, port: u16, value: u8) -> Option<()> {
        self.module.run("ioctl_pio_outb", &[port.into(), value.into()], &mut [])
    }

    fn ask(&self, name: &str, about: u64) -> Option<u64> {
        let mut answer = [0];
        self.module.run(name, &[about], &mut answer)?;
        Some(answer[0])
    }
}

/// Jak dochodzi się do rejestru pomiarowego.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    /// Starszy bajt adresu to bank wybierany rejestrem 0x4E.
    Banked,
    /// Starszy bajt to strona. Port strony jest wspólny z kontrolerem płyty, więc trzeba go zająć i oddać.
    Paged,
    /// Jeden bank. Zwykle da się przy tym sprawdzić, czy numer rejestru nadal jest nasz.
    Flat { verify: bool },
}

/// Rejestry rozpoznanego układu.
pub struct Registers {
    pub slot: Slot,
    base: u16,
    access: Access,
    /// Ile jeszcze wolno czekać na stronę.
    patience: Cell<Duration>,
}

impl Registers {
    pub fn new(slot: Slot, base: u16, access: Access) -> Self {
        Registers { slot, base, access, patience: Cell::new(Duration::ZERO) }
    }

    /// Zaczyna nową serię: czekanie na wolną stronę ma jeden limit na całą serię, a nie na rejestr.
    pub fn begin(&self, patience: Duration) {
        self.patience.set(patience);
    }

    pub fn read(&self, address: u16) -> Option<u8> {
        let [high, low] = address.to_be_bytes();
        match self.access {
            Access::Banked => {
                self.place(BANK_SELECT, high)?;
                self.pick(low)
            }
            Access::Paged => self.on_page(high, || self.pick(low)),
            Access::Flat { verify } => {
                let value = self.pick(low)?;
                (!verify || self.slot.get(self.base + INDEX)? == low).then_some(value)
            }
        }
    }

    /// Zmienia ustawienie układu, czyli to, jak kręcą się wentylatory. Czy układ je przyjął, widać dopiero po odczycie.
    pub fn write(&self, address: u16, value: u8) -> Option<()> {
        let [high, low] = address.to_be_bytes();
        match self.access {
            Access::Banked => {
                self.place(BANK_SELECT, high)?;
                self.place(low, value)
            }
            Access::Paged => self.on_page(high, || self.place(low, value)),
            // Tymi układami jeszcze nie sterujemy.
            Access::Flat { .. } => None,
        }
    }

    /// Dwa kolejne rejestry, starszy bajt pierwszy.
    pub fn pair(&self, address: u16) -> Option<u16> {
        Some(u16::from_be_bytes([self.read(address)?, self.read(address + 1)?]))
    }

    /// W niektórych układach ITE pomiary są tylko w banku 0, a uśpienie komputera przestawia wybór.
    pub fn first_bank(&self) -> Option<()> {
        const BANK: u16 = 0x06;
        const CHOICE: u8 = 0x60;
        let now = self.read(BANK)?;
        if now & CHOICE != 0 {
            self.place(BANK as u8, now & !CHOICE)?;
        }
        Some(())
    }

    fn pick(&self, register: u8) -> Option<u8> {
        self.slot.put(self.base + INDEX, register)?;
        self.slot.get(self.base + DATA)
    }

    fn place(&self, register: u8, value: u8) -> Option<()> {
        self.slot.put(self.base + INDEX, register)?;
        self.slot.put(self.base + DATA, value)
    }

    /// Zajmuje stronę na czas `work` i oddaje ją także wtedy, gdy coś się nie udało.
    fn on_page<T>(&self, number: u8, work: impl FnOnce() -> Option<T>) -> Option<T> {
        self.wait_for_page()?;
        let result = self.slot.put(self.base + PAGE, number).and_then(|()| work());
        self.slot.put(self.base + PAGE, PAGE_FREE)?;
        result
    }

    fn wait_for_page(&self) -> Option<()> {
        let page = self.base + PAGE;
        if self.slot.get(page)? == PAGE_FREE {
            return Some(());
        }
        let (start, patience) = (Instant::now(), self.patience.get());
        loop {
            let left = patience.saturating_sub(start.elapsed());
            self.patience.set(left);
            if left.is_zero() {
                // Ktoś zostawił po sobie zajętą stronę. Tak samo robi LibreHardwareMonitor.
                self.slot.put(page, PAGE_FREE)?;
                return (self.slot.get(page)? == PAGE_FREE).then_some(());
            }
            sleep(Duration::from_millis(1));
            if self.slot.get(page)? == PAGE_FREE {
                return Some(());
            }
        }
    }
}
