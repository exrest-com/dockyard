//! Udawany układ na płycie: odpowiada na funkcje modułu `LpcIO` tak, jak zrobiłby to prawdziwy, port po porcie.

use crate::{
    slot::{Access, Key},
    Module,
};
use std::{
    collections::{HashMap, HashSet},
    process,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, MutexGuard,
    },
};

/// Nazwa blokady tylko dla jednego testu.
pub fn lock_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("Local\\dockyard-board-{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone)]
pub struct Fake(Arc<Mutex<State>>);

pub struct State {
    /// Gniazdo, w którym siedzi układ. Puste, gdy nie ma żadnego.
    slot: Option<u64>,
    key: Key,
    access: Access,
    base: u16,
    /// Konfiguracja: urządzenie i rejestr. Rejestry poniżej 0x30 są wspólne, czyli w urządzeniu 0.
    pub config: HashMap<(u8, u8), u8>,
    /// Rejestry pomiarowe. Bank i strona to starszy bajt adresu.
    pub values: HashMap<u16, u8>,
    /// Zapisy, które coś w układzie zmieniły.
    pub changes: Vec<String>,
    /// Układ przestał odpowiadać.
    pub dead: bool,
    /// Po tylu zapisach rejestrów przestanie odpowiadać.
    pub life: Option<usize>,
    /// Rejestry, które nie przyjmują zapisu.
    pub deaf: HashSet<u16>,
    /// Rejestry, do których sterownik odmawia zapisu.
    pub refused: HashSet<u16>,
    /// Układ ze stronami przyjmuje zmianę obrotów tylko między prośbą a zakończeniem.
    pub open_phase: bool,
    /// Kontroler NCT6687DR, który sam zgłasza stan zmiany.
    pub engine: Option<Engine>,
    /// Zajęta strona, której nikt nie odda, albo 0xFF.
    pub page: u8,
    selected: Option<u64>,
    found: bool,
    typed: Vec<u8>,
    pub open: bool,
    index: u8,
    device: u8,
    pointer: u8,
    bank: u8,
}

#[derive(Clone, Copy)]
pub struct Engine {
    /// Czy zgadza się na zmianę.
    pub agrees: bool,
    /// Tyle pierwszych zmian odrzuci.
    pub rejects: u32,
}

const BASE: u16 = 0xA20;
const REQUEST: u16 = 0xA01;
const STATUS: u16 = 0xCF8;

impl Fake {
    pub fn new(slot: u64, id: u16, key: Key, access: Access) -> Fake {
        let device = if key == Key::Nuvoton { 0x0B } else { 0x04 };
        let [high, low] = id.to_be_bytes();
        let config = [((0, 0x20), high), ((0, 0x21), low), ((device, 0x60), (BASE >> 8) as u8), ((device, 0x61), BASE as u8)];
        Fake(Arc::new(Mutex::new(State {
            slot: Some(slot),
            key,
            access,
            base: BASE,
            config: config.into(),
            values: HashMap::new(),
            changes: Vec::new(),
            dead: false,
            life: None,
            deaf: HashSet::new(),
            refused: HashSet::new(),
            open_phase: false,
            engine: None,
            page: 0xFF,
            selected: None,
            found: false,
            typed: Vec::new(),
            open: false,
            index: 0,
            device: 0,
            pointer: 0,
            bank: 0,
        })))
    }

    pub fn empty() -> Fake {
        let fake = Fake::new(0, 0, Key::Nuvoton, Access::Banked);
        fake.state().slot = None;
        fake
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    pub fn set(&self, values: &[(u16, u8)]) {
        self.state().values.extend(values.iter().copied());
    }

    /// Dwa rejestry naraz, starszy bajt pierwszy.
    pub fn set_pair(&self, address: u16, value: u16) {
        let [high, low] = value.to_be_bytes();
        self.set(&[(address, high), (address + 1, low)]);
    }
}

impl State {
    fn closed(&self) -> bool {
        self.key == Key::Nuvoton && self.config.get(&(0, 0x28)).is_some_and(|options| options & 0x10 != 0)
    }

    fn config_place(&self) -> (u8, u8) {
        (if self.index < 0x30 { 0 } else { self.device }, self.index)
    }

    /// Tak samo jak moduł: porty układu są dostępne dopiero po ich znalezieniu.
    fn allowed(&self, port: u16) -> Option<u16> {
        let index = [0x2E, 0x4E][self.selected? as usize];
        (port == index || port == index + 1 || self.found && port & !7 == self.base & !7).then_some(index)
    }

    fn write(&mut self, port: u16, value: u8) -> Option<()> {
        let index = self.allowed(port)?;
        if self.slot != self.selected || self.dead {
            return Some(());
        }
        if port == index {
            self.typed.push(value);
            let word: &[u8] = match self.key {
                Key::Nuvoton => &[0x87, 0x87],
                Key::Ite if index == 0x4E => &[0x87, 0x01, 0x55, 0xAA],
                Key::Ite => &[0x87, 0x01, 0x55, 0x55],
            };
            if self.typed.ends_with(word) {
                self.open = true;
            } else if self.key == Key::Nuvoton && value == 0xAA {
                self.open = false;
            }
            self.index = value;
        } else if port == index + 1 {
            match self.index {
                _ if !self.open => {}
                0x07 => self.device = value,
                0x02 if self.key == Key::Ite && value == 0x02 => self.open = false,
                _ => {
                    let place = self.config_place();
                    self.config.insert(place, value);
                    self.changes.push(format!("konfiguracja {:#04x} = {value:#04x}", self.index));
                }
            }
        } else if !self.closed() {
            match (port - (self.base & !7), self.access) {
                (4, Access::Paged) => self.page = value,
                (5, _) => self.pointer = value,
                (6, Access::Banked) if self.pointer == 0x4E => self.bank = value,
                (6, _) => self.store(self.address(), value)?,
                _ => {}
            }
        }
        Some(())
    }

    fn store(&mut self, address: u16, value: u8) -> Option<()> {
        if self.refused.contains(&address) {
            return None;
        }
        self.changes.push(format!("rejestr {address:#05x} = {value:#04x}"));
        let paged = self.access == Access::Paged;
        let guarded = paged && matches!(address, 0xA00 | 0xA28..=0xA2F | 0x80F | 0x8E9 | 0x260..=0x265);
        if paged && address == REQUEST {
            self.request(value);
        } else if !self.deaf.contains(&address) && (!guarded || self.open_phase) {
            self.values.insert(address, value);
        }
        if let Some(left) = &mut self.life {
            *left -= 1;
            self.dead = *left == 0;
        }
        Some(())
    }

    fn request(&mut self, value: u8) {
        let finish = value & 0x40 != 0;
        let Some(engine) = &mut self.engine else {
            self.open_phase = !finish;
            self.values.insert(REQUEST, value);
            return;
        };
        if finish {
            if self.open_phase {
                let rejected = engine.rejects > 0;
                engine.rejects -= rejected as u32;
                self.values.insert(STATUS, if rejected { 0x30 } else { 0x20 });
            }
            self.open_phase = false;
            self.values.insert(REQUEST, 0);
        } else {
            self.open_phase = engine.agrees;
            self.values.insert(REQUEST, value);
            if engine.agrees {
                self.values.insert(STATUS, 0x08);
            }
        }
    }

    fn read(&self, port: u16) -> Option<u8> {
        let index = self.allowed(port)?;
        if self.slot != self.selected || self.dead {
            return Some(0xFF);
        }
        Some(if port == index {
            self.index
        } else if port == index + 1 {
            if self.open && self.index == 0x07 {
                self.device
            } else if self.open {
                self.config.get(&self.config_place()).copied().unwrap_or(0)
            } else {
                0xFF
            }
        } else if self.closed() {
            0xFF
        } else {
            match (port - (self.base & !7), self.access) {
                (4, Access::Paged) => self.page,
                (5, _) => self.pointer,
                (6, Access::Paged) if self.page == 0xFF => 0xFF,
                (6, _) => self.values.get(&self.address()).copied().unwrap_or(0),
                _ => 0xFF,
            }
        })
    }

    fn address(&self) -> u16 {
        let high = match self.access {
            Access::Banked => self.bank,
            Access::Paged => self.page,
            Access::Flat { .. } => 0,
        };
        u16::from_be_bytes([high, self.pointer])
    }

    fn config(&mut self, register: u8) -> Option<u8> {
        let index = [0x2E, 0x4E][self.selected? as usize];
        self.write(index, register)?;
        self.read(index + 1)
    }
}

impl Module for Fake {
    fn run(&self, name: &str, input: &[u64], output: &mut [u64]) -> Option<()> {
        let mut state = self.state();
        match (name, input, output) {
            ("ioctl_select_slot", [slot @ (0 | 1)], []) => {
                state.selected = Some(*slot);
                state.found = false;
            }
            ("ioctl_find_bars", [], []) => {
                state.found = !matches!(state.config(0x20)?, 0 | 0xFF);
                return state.found.then_some(());
            }
            ("ioctl_pio_inb", [port], [answer]) => *answer = state.read(*port as u16)?.into(),
            ("ioctl_pio_outb", [port, value], []) => state.write(*port as u16, *value as u8)?,
            ("ioctl_superio_inb", [register], [answer]) => *answer = state.config(*register as u8)?.into(),
            ("ioctl_superio_inw", [register], [answer]) => {
                let high = state.config(*register as u8)?;
                *answer = u16::from_be_bytes([high, state.config(*register as u8 + 1)?]).into();
            }
            ("ioctl_superio_outb", [register, value], []) => {
                let index = [0x2E, 0x4E][state.selected? as usize];
                state.write(index, *register as u8)?;
                state.write(index + 1, *value as u8)?;
            }
            _ => panic!("moduł LpcIO nie zna takiego wywołania: {name}"),
        }
        Some(())
    }
}
