// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at http://mozilla.org/MPL/2.0/.
// Copyright (C) LibreHardwareMonitor and Contributors.
// Partial Copyright (C) Michael Möller <mmoeller@openhardwaremonitor.org> and Contributors.
// All Rights Reserved.
//
// Przeniesione z LibreHardwareMonitor (c1b6a53): Hardware/Motherboard/Lpc/Nct677X.cs, rozpoznanie z LpcIO.cs
// i domyślne nazwy z Hardware/Motherboard/SuperIOHardware.cs.

//! Układy Nuvoton NCT610x, NCT6683D–NCT6687D i NCT677x–NCT679x.

use crate::{
    degrees,
    slot::{Access, Key, Registers, Slot, PAGE_LIMIT},
    speed, turns, Chip, Input, Maker, Origin, Spin, Values, FOREIGN, KEPT, NO_CONTROL, REFUSED, SILENT,
};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

const MONITOR: u8 = 0x0B;
const VENDOR: u16 = 0x5CA3;

// Numery czujników, którymi układ podpisuje swoje rejestry temperatury.
const SYSTIN: u8 = 1;
const CPUTIN: u8 = 2;
const AUXTIN0: u8 = 3;
const AUXTIN1: u8 = 4;
const AUXTIN2: u8 = 5;
const AUXTIN3: u8 = 6;
const AUXTIN4: u8 = 7;
const PECI: u8 = 16;

/// Rejestr temperatury. Część z nich BIOS przydziela dowolnym czujnikom, a numer czujnika zapisuje w drugim rejestrze.
#[derive(Clone, Copy)]
struct Route {
    register: u16,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    Fixed(u8),
    At(u16),
}

const fn at(register: u16, source: u16) -> Route {
    Route { register, source: Source::At(source) }
}

const fn fixed(register: u16, sensor: u8) -> Route {
    Route { register, source: Source::Fixed(sensor) }
}

const NCT6775: &[Route] = &[
    at(0x027, 0x621),
    at(0x073, 0x100),
    at(0x075, 0x200),
    at(0x077, 0x300),
    at(0x150, 0x622),
    at(0x250, 0x623),
    at(0x62B, 0x624),
    at(0x62C, 0x625),
    at(0x62D, 0x626),
];

const NCT6779: &[Route] = &[
    at(0x027, 0x621),
    at(0x073, 0x100),
    at(0x075, 0x200),
    at(0x077, 0x300),
    at(0x079, 0x800),
    at(0x07B, 0x900),
    at(0x150, 0x622),
];

const NCT6791: &[Route] = &[
    at(0x073, 0x100),
    at(0x075, 0x200),
    at(0x077, 0x300),
    at(0x079, 0x800),
    at(0x07B, 0x900),
    at(0x07D, 0xA00),
    at(0x4A0, 0xB00),
    at(0x027, 0x621),
    at(0x672, 0xC27),
    at(0x674, 0xC28),
    at(0x676, 0xC29),
    at(0x678, 0xC2A),
    at(0x67A, 0xC2B),
    at(0x150, 0x622),
    at(0x670, 0xC26),
];

const NCT6798: &[Route] = &[
    at(0x073, 0x100),
    at(0x075, 0x200),
    at(0x077, 0x300),
    at(0x079, 0x800),
    at(0x07B, 0x900),
    at(0x07D, 0xA00),
    at(0x4A0, 0xB00),
    at(0x027, 0x621),
    at(0x4A2, 0xC00),
    at(0x150, 0x622),
    at(0x670, 0xC26),
    at(0x672, 0xC27),
    at(0x674, 0xC28),
    at(0x676, 0xC29),
    at(0x678, 0xC2A),
    at(0x67A, 0xC2B),
];

const NCT6796DS: &[Route] = &[
    at(0x073, 0x100),
    at(0x075, 0x200),
    at(0x077, 0x300),
    at(0x079, 0x800),
    at(0x07B, 0x900),
    at(0x07D, 0xA00),
    at(0x027, 0xC16),
    at(0x449, 0x100),
    at(0x150, 0x622),
    fixed(0x720, PECI),
];

/// Najpierw stałe czujniki: rejestry z wybieranym źródłem służą sterowaniu i potrafią pokazywać co innego.
const NCT6701: &[Route] = &[
    fixed(0x491, CPUTIN),
    fixed(0x490, SYSTIN),
    fixed(0x492, AUXTIN0),
    fixed(0x493, AUXTIN1),
    fixed(0x494, AUXTIN2),
    fixed(0x495, AUXTIN3),
    at(0x073, 0x100),
    at(0x027, 0x621),
    at(0x672, 0xC27),
    at(0x674, 0xC28),
    at(0x676, 0xC29),
    at(0x678, 0xC2A),
    at(0x67A, 0xC2B),
    at(0x150, 0x622),
    at(0x670, 0xC26),
    at(0x07B, 0x900),
];

const NCT5585: &[Route] = &[at(0x720, 0x100), fixed(0x075, CPUTIN), at(0x07B, 0x900), at(0x4A0, 0xB00)];

/// Rejestry poszczególnych czujników na wypadek, gdy BIOS żadnemu z powyższych ich nie przydzielił.
const SPARE: &[(u8, u16)] =
    &[(CPUTIN, 0x491), (SYSTIN, 0x490), (AUXTIN0, 0x492), (AUXTIN1, 0x493), (AUXTIN2, 0x494), (AUXTIN3, 0x495)];
const SPARE_6796DS: &[(u8, u16)] =
    &[(CPUTIN, 0x491), (SYSTIN, 0x490), (AUXTIN0, 0x492), (AUXTIN1, 0x493), (AUXTIN2, 0x494), (AUXTIN3, 0x495), (AUXTIN4, 0x496)];
const SPARE_5585: &[(u8, u16)] = &[(CPUTIN, 0x073), (AUXTIN1, 0x493), (AUXTIN3, 0x495)];

const PWM: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0x017, 0x029];
const PWM_6797: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09];
/// Tryb i polecenie kolejnych gniazd w układach z bankami.
const CONTROLS: [(u16, u16); 7] =
    [(0x102, 0x109), (0x202, 0x209), (0x302, 0x309), (0x802, 0x809), (0x902, 0x909), (0xA02, 0xA09), (0xB02, 0xB09)];
const CONTROLS_610: [(u16, u16); 3] = [(0x113, 0x119), (0x123, 0x129), (0x133, 0x139)];
const COUNTERS: [u16; 7] = [0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC];

enum Heats {
    /// Kolejne rejestry, każdy ze swoim czujnikiem.
    Plain(&'static [u16]),
    /// Numer czujnika pod maską, spis rejestrów i spis zapasowy.
    Routed(u8, &'static [Route], &'static [(u8, u16)]),
}

#[derive(Clone, Copy)]
enum Tach {
    /// Trzynastobitowy czas obrotu: im szybciej, tym mniej.
    Count(u16),
    /// Gotowe obroty na minutę. Do podanej wartości włącznie wentylator stoi, bo licznik się przepełnił.
    Rpm(u16, u16),
}

/// Jak układ przyjmuje zmianę obrotów.
#[derive(Clone, Copy, PartialEq)]
enum Drive {
    /// Od razu. Każde gniazdo ma własny rejestr trybu, a ręczny to zera w starszej połowie.
    Direct,
    /// Między prośbą a zakończeniem, z krótkim czekaniem. Tryb to jeden bit wspólnego rejestru, ręczny to jedynka.
    Timed,
    /// Tak samo, ale kontroler sam mówi, kiedy wolno zmieniać i czy przyjął zmianę.
    Guarded,
}

/// Rejestry, którymi steruje się jednym gniazdem.
struct Control {
    mode: u16,
    /// Bity trybu, które należą do tego gniazda.
    mask: u8,
    command: u16,
}

struct Fan {
    input: Input,
    tach: Tach,
    pwm: Option<u16>,
    /// Puste, gdy nie wiadomo, jak sterować tym gniazdem.
    control: Option<Control>,
}

struct Layout {
    name: &'static str,
    access: Access,
    /// Gdzie układ podaje znak producenta. Puste, gdy go nie podaje.
    vendor: Option<[u16; 2]>,
    /// Czy może zamykać porty pomiarowe.
    locks: bool,
    /// Czujniki, które pokazujemy: numer (przy `Plain` kolejność) i opis.
    sensors: Vec<(u8, Input)>,
    heats: Heats,
    fans: Vec<Fan>,
    drive: Drive,
}

pub struct Nuvoton {
    id: u16,
    layout: Layout,
    registers: Registers,
}

/// Rozpoznaje układ po numerze. Kilka numerów noszą dwa różne układy, a rozróżnia je dopiero płyta.
fn layout(id: u16, maker: &Maker) -> Option<Layout> {
    let nova = maker.board.eq_ignore_ascii_case("X870E Nova WiFi");
    Some(match id {
        0xB470..=0xB47F => old("nct6771f", 5, 4, 20),
        0xC330..=0xC33F => old("nct6776f", 12, 5, 164),
        0xC450..=0xC45F => nct610x(),
        0xC560..=0xC56F => new("nct6779d", false, 0xFF, NCT6779, 5, PWM),
        0xC803 => new("nct6791d", true, 0xFF, NCT6791, 6, PWM),
        0xC911 => new("nct6792d", true, 0xFF, NCT6791, 6, PWM),
        0xC913 => new("nct6792da", true, 0xFF, NCT6779, 6, PWM),
        0xD121 => new("nct6793d", true, 0xFF, NCT6791, 6, PWM),
        0xD352 => new("nct6795d", true, 0xFF, NCT6791, 6, PWM),
        0xD423 => new("nct6796d", true, 0x1F, NCT6791, 6, PWM),
        0xD42A if nova => nct5585(),
        0xD42A => new("nct6796dr", true, 0x1F, NCT6791, 7, PWM),
        0xD451 => new("nct6797d", true, 0x1F, NCT6791, 7, PWM_6797),
        0xD42B => new("nct6798d", true, 0x1F, NCT6798, 7, PWM_6797),
        0xD802 if nova || maker.board.to_ascii_uppercase().starts_with("B650M-HDV/M.2") => {
            Layout { heats: Heats::Routed(0x1F, NCT6796DS, SPARE_6796DS), ..new("nct6796ds", true, 0x1F, NCT6796DS, 7, PWM_6797) }
        }
        0xD802 => new("nct6799d", true, 0x1F, NCT6798, 7, PWM_6797),
        0xD806 => Layout { vendor: None, ..new("nct6701d", true, 0xFF, NCT6701, 7, PWM) },
        0xC732 => paged("nct6683d", false),
        0xD440 | 0xD441 => paged("nct6686d", maker.msi()),
        0xD592 if maker.msi() && maker.has(&["B840", "B850", "B860", "X870", "Z890"]) => nct6687dr(),
        0xD592 => paged("nct6687d", maker.msi()),
        _ => return None,
    })
}

fn sensors(peci: u8) -> Vec<(u8, Input)> {
    let named =
        [(peci, "peci0", "Procesor według płyty"), (CPUTIN, "cputin", "Gniazdo procesora"), (SYSTIN, "systin", "Płyta główna")]; // bez tłumaczenia
    let others = [(AUXTIN0, "auxtin0"), (AUXTIN1, "auxtin1"), (AUXTIN2, "auxtin2"), (AUXTIN3, "auxtin3"), (AUXTIN4, "auxtin4")];
    let named = named.map(|(number, key, name)| (number, Input::named(key, name)));
    named.into_iter().chain(others.map(|(number, key)| (number, Input::plain(key)))).collect()
}

fn fans(tachs: impl Iterator<Item = Tach>, pwm: &[u16], controls: &[(u16, u16)]) -> Vec<Fan> {
    let control = |i| controls.get(i).map(|(mode, command)| Control { mode: *mode, mask: 0xF0, command: *command });
    let fan = |(i, tach)| Fan { input: Input::plain(format!("fan{i}")), tach, pwm: pwm.get(i).copied(), control: control(i) };
    tachs.enumerate().map(fan).collect()
}

/// NCT6775F i NCT6776F podają gotowe obroty i mają cztery czujniki.
fn old(name: &'static str, peci: u8, count: u16, least: u16) -> Layout {
    let mut sensors = sensors(peci);
    sensors.truncate(4);
    Layout {
        name,
        access: Access::Banked,
        vendor: Some([0x804F, 0x004F]),
        locks: false,
        sensors,
        heats: Heats::Routed(0xFF, NCT6775, &[]),
        fans: fans((0..count).map(|i| Tach::Rpm(0x656 + 2 * i, least)), &PWM[..3], &CONTROLS[..3]),
        drive: Drive::Direct,
    }
}

fn new(name: &'static str, locks: bool, mask: u8, routes: &'static [Route], count: usize, pwm: [u16; 7]) -> Layout {
    Layout {
        name,
        access: Access::Banked,
        vendor: Some([0x804F, 0x004F]),
        locks,
        sensors: sensors(PECI),
        heats: Heats::Routed(mask, routes, SPARE),
        fans: fans(COUNTERS[..count].iter().map(|register| Tach::Count(*register)), &pwm, &CONTROLS),
        drive: Drive::Direct,
    }
}

fn nct610x() -> Layout {
    let sensors = [
        Input::named("peci0", "Procesor według płyty"), // bez tłumaczenia
        Input::plain("auxtin"),
        Input::named("cputin", "Gniazdo procesora"), // bez tłumaczenia
        Input::named("systin0", "Płyta główna"), // bez tłumaczenia
        Input::plain("systin1"),
        Input::plain("systin2"),
        Input::plain("systin3"),
    ];
    Layout {
        name: "nct610xd",
        access: Access::Banked,
        vendor: Some([0x80FE, 0x00FE]),
        locks: false,
        sensors: (0..).zip(sensors).collect(),
        heats: Heats::Plain(&[0x06B, 0x010, 0x011, 0x012, 0x013, 0x014, 0x015]),
        fans: fans((0..3).map(|i| Tach::Rpm(0x030 + 2 * i, 164)), &[0x04A, 0x04B, 0x04C], &CONTROLS_610),
        drive: Drive::Direct,
    }
}

/// Drugi układ na jednej płycie ASRock; obsługuje na niej tylko wentylator sekcji zasilania.
fn nct5585() -> Layout {
    let all = new("nct5585d", true, 0x1F, NCT5585, 7, PWM_6797);
    let sensors = vec![
        (CPUTIN, Input::named("cputin", "Sekcja zasilania")), // bez tłumaczenia
        (AUXTIN1, Input::plain("auxtin1")),
        (AUXTIN3, Input::plain("auxtin3")),
    ];
    let mut fans = all.fans;
    fans.swap(0, 1);
    fans.truncate(1);
    fans[0].input.name = Some("Wentylator sekcji zasilania"); // bez tłumaczenia
    Layout { heats: Heats::Routed(0x1F, NCT5585, SPARE_5585), sensors, fans, ..all }
}

const PAGED_HEATS: &[u16] = &[0x100, 0x102, 0x104, 0x106, 0x108, 0x10A, 0x10C];
const CPU_FAN: &str = "Wentylator procesora"; // bez tłumaczenia

/// NCT6683D, NCT6686D i NCT6687D. Co jest gdzie podłączone, wiadomo tylko na płytach MSI: ASRock ma na tych
/// samych układach inne kolejności, na przykład pompkę na pierwszym wejściu.
fn paged(name: &'static str, known: bool) -> Layout {
    let heats =
        ["Procesor według płyty", "Płyta główna", "Sekcja zasilania", "Chipset", "Gniazdo procesora", "Gniazdo PCIe", "Dysk M.2"]; // bez tłumaczenia
    let cases = ["Obudowa 1", "Obudowa 2", "Obudowa 3", "Obudowa 4", "Obudowa 5", "Obudowa 6"]; // bez tłumaczenia
    // Ostatnie, siedemnaste wejście jest gdzie indziej i liczy czas obrotu.
    let tachs = (0..16).map(|i| Tach::Rpm(0x140 + 2 * i, 0)).chain([Tach::Count(0x852)]);
    let mut fans = fans(tachs, &[0x160, 0x161, 0x162, 0x163, 0x164, 0x165, 0x166, 0x167], &[]);
    if known {
        for (i, fan) in (0..).zip(&mut fans[..8]) {
            fan.control = Some(Control { mode: 0xA00, mask: 1 << i, command: 0xA28 + i });
        }
        fans[0].input.name = Some(CPU_FAN);
        fans[1].input = Input::pump("fan1");
        for (fan, name) in fans[2..].iter_mut().zip(cases) {
            fan.input.name = Some(name);
        }
    }
    Layout {
        name,
        access: Access::Paged,
        vendor: None,
        locks: false,
        sensors: (0..7).map(|i| (i, Input::new(format!("heat{i}"), known.then(|| heats[i as usize])))).collect(),
        heats: Heats::Plain(PAGED_HEATS),
        fans,
        drive: Drive::Timed,
    }
}

/// Odmiana na płytach MSI z serii 800. Numery wejść zostają takie jak w LibreHardwareMonitor.
fn nct6687dr() -> Layout {
    // Obroty, wypełnienie, tryb z numerem bitu i polecenie.
    let fans = [
        (0, 0x140, 0x160, (0xA00, 0), 0xA28, CPU_FAN),
        (1, 0x142, 0x161, (0xA00, 1), 0xA29, "Pompka"), // bez tłumaczenia
        (2, 0x144, 0x162, (0xA00, 2), 0xA2A, "Wentylator chipsetu"), // bez tłumaczenia
        (3, 0x146, 0x163, (0xA00, 3), 0xA2B, "Złącze EZ-Connect"), // bez tłumaczenia
        (10, 0x15E, 0xE05, (0x80F, 7), 0x265, "Obudowa 1"), // bez tłumaczenia
        (11, 0x15C, 0xE04, (0x80F, 6), 0x264, "Obudowa 2"), // bez tłumaczenia
        (12, 0x15A, 0xE03, (0x80F, 5), 0x263, "Obudowa 3"), // bez tłumaczenia
        (13, 0x158, 0xE02, (0x80F, 4), 0x262, "Obudowa 4"), // bez tłumaczenia
        (14, 0x156, 0xE01, (0x80F, 3), 0x261, "Obudowa 5"), // bez tłumaczenia
        (15, 0x154, 0xE00, (0x80F, 2), 0x260, "Obudowa 6"), // bez tłumaczenia
        (9, 0x152, 0xC93, (0x80F, 1), 0x8E9, "Obudowa 7"), // bez tłumaczenia
    ];
    let mut layout = Layout { drive: Drive::Guarded, ..paged("nct6687dr", true) };
    // Dalsze trzy na każdej płycie mierzą co innego.
    for (_, input) in &mut layout.sensors[4..] {
        input.name = None;
    }
    layout.fans = fans
        .map(|(i, tach, pwm, (mode, bit), command, name)| {
            let input = Input { pump: i == 1, ..Input::named(format!("fan{i}"), name) };
            let control = Some(Control { mode, mask: 1 << bit, command });
            Fan { input, tach: Tach::Rpm(tach, 0), pwm: Some(pwm), control }
        })
        .into();
    layout
}

/// Najwyższy bit mówi, że kontroler NCT668x prowadzi pomiary. LibreHardwareMonitor też go ustawia.
const MONITORING: u16 = 0x180;

/// Prośba o zmianę obrotów i jej zakończenie, bity rejestru `REQUEST`.
const REQUEST: u16 = 0xA01;
const BEGIN: u8 = 0x80;
const FINISH: u8 = 0x40;
/// Tyle układ `Timed` potrzebuje po każdym z nich.
const SETTLE: Duration = Duration::from_millis(50);

/// Stan kontrolera w układzie `Guarded`.
const STATUS: u16 = 0xCF8;
const LOCKED: u8 = 1 << 6;
const OPEN: u8 = 1 << 3;
const INVALID: u8 = 1 << 4;
const CHECKED: u8 = 1 << 5;
/// Po prośbie i po zakończeniu kontroler potrzebuje chwili, zanim jego stan coś znaczy.
const PAUSE: Duration = Duration::from_millis(10);
/// Tyle najwyżej czekamy na każdą zmianę jego stanu i tyle razy próbujemy.
const ENGINE_LIMIT: Duration = Duration::from_secs(1);
const TRIES: u32 = 2;

/// Tyle razem czekamy na stronę przy zmianie obrotów.
const SHORT: Duration = Duration::from_millis(100);

impl Nuvoton {
    /// Oddaje gniazdo, gdy siedzi w nim inny układ.
    pub fn find(slot: Slot, maker: &Maker) -> Result<Nuvoton, Slot> {
        match Self::recognize(&slot, maker) {
            Some((id, layout, base)) => {
                let chip = Nuvoton { id, registers: Registers::new(slot, base, layout.access), layout };
                chip.registers.begin(PAGE_LIMIT);
                if chip.ready().is_some() {
                    Ok(chip)
                } else {
                    Err(chip.registers.slot)
                }
            }
            None => Err(slot),
        }
    }

    fn recognize(slot: &Slot, maker: &Maker) -> Option<(u16, Layout, u16)> {
        slot.enter(Key::Nuvoton)?;
        let id = slot.id()?;
        let Some(layout) = layout(id, maker) else {
            if !matches!(id >> 8, 0 | 0xFF) {
                slot.leave(Key::Nuvoton)?;
            }
            return None;
        };
        let base = Self::base(slot, id, &layout);
        slot.leave(Key::Nuvoton)?;
        Some((id, layout, base?))
    }

    fn base(slot: &Slot, id: u16, layout: &Layout) -> Option<u16> {
        const NCT6701D: u16 = 0xD806;
        slot.find_ports()?;
        slot.device(MONITOR)?;
        // Ten jeden układ potrafi trzymać adres w drugiej parze rejestrów.
        let base = slot.base(0x60).or_else(|| (id == NCT6701D).then(|| slot.base(0x64)).flatten())?;
        if layout.locks {
            slot.unlock(id)?;
        }
        Some(base)
    }

    /// Czy układ się przedstawia, a kontroler mierzy.
    fn signed(&self) -> Option<()> {
        if self.layout.access == Access::Paged {
            return (self.registers.read(MONITORING)? & 0x80 != 0).then_some(());
        }
        let Some([high, low]) = self.layout.vendor else {
            // Bez znaku producenta zamknięte porty widać po trybie z samych jedynek, jakiego nie ma.
            let mode = self.layout.fans.iter().find_map(|fan| fan.control.as_ref())?.mode;
            return (self.registers.read(mode)? != 0xFF).then_some(());
        };
        let vendor = u16::from_be_bytes([self.registers.read(high)?, self.registers.read(low)?]);
        (vendor == VENDOR).then_some(())
    }

    /// To samo, a gdy trzeba, najpierw włącza pomiary albo otwiera ich porty. Potrafią zgasnąć po uśpieniu,
    /// a wtedy nie dałoby się ani zmienić, ani oddać żadnego gniazda.
    fn ready(&self) -> Option<()> {
        self.signed().or_else(|| {
            // Na płytach, na których niczym nie sterujemy, niczego też nie włączamy.
            if self.layout.access == Access::Paged && self.layout.fans.iter().any(|fan| fan.control.is_some()) {
                self.registers.write(MONITORING, self.registers.read(MONITORING)? | 0x80)?;
                return self.signed();
            }
            if !self.layout.locks {
                return None;
            }
            let slot = &self.registers.slot;
            slot.enter(Key::Nuvoton)?;
            let unlocked = slot.unlock(self.id);
            slot.leave(Key::Nuvoton)?;
            unlocked?;
            self.signed()
        })
    }

    /// Połówki stopnia pomijamy, bo na zewnątrz i tak wychodzą całe stopnie.
    fn heats(&self) -> Vec<Option<u8>> {
        let read = |register| self.registers.read(register).and_then(degrees);
        let (mask, routes, spare) = match self.layout.heats {
            Heats::Plain(list) => return list.iter().map(|register| read(*register)).collect(),
            Heats::Routed(mask, routes, spare) => (mask, routes, spare),
        };
        let mut found = [None; 256];
        for route in routes {
            let Some(heat) = read(route.register) else { continue };
            let source = match route.source {
                Source::Fixed(sensor) => Some(sensor),
                Source::At(register) => self.registers.read(register).map(|source| source & mask),
            };
            // Ten sam czujnik bywa przydzielony kilku rejestrom; liczy się pierwszy.
            if let Some(source) = source {
                found[source as usize].get_or_insert(heat);
            }
        }
        for (sensor, register) in spare {
            let place = &mut found[*sensor as usize];
            *place = place.or_else(|| read(*register));
        }
        self.layout.sensors.iter().map(|(sensor, _)| found[*sensor as usize]).collect()
    }

    fn spin(&self, fan: &Fan) -> Spin {
        let raw = match fan.tach {
            Tach::Count(register) | Tach::Rpm(register, _) => self.registers.pair(register),
        };
        // Same jedynki to brak odpowiedzi, więc i wypełnienie byłoby zmyślone.
        if matches!((fan.tach, raw), (Tach::Rpm(..), Some(0xFFFF) | None)) {
            return Spin::default();
        }
        let rpm = raw.and_then(|raw| match fan.tach {
            Tach::Rpm(_, least) => turns(if raw > least { raw as f32 } else { 0.0 }),
            Tach::Count(_) if raw == 0xFFF8 && self.layout.access == Access::Paged => Some(0),
            Tach::Count(_) => match (raw >> 8) << 5 | raw & 0x1F {
                0x1FFF => Some(0),
                count @ 0x15.. => turns(1.35e6 / count as f32),
                _ => None,
            },
        });
        let percent = |register| self.registers.read(register).map(|value| speed(value, 0xFF));
        let held = fan.control.as_ref().and_then(|control| Some((control, self.mode(control)?)));
        Spin {
            speed: fan.pwm.and_then(percent),
            rpm,
            manual: held.map(|(control, mode)| self.is_manual(control, mode)),
            target: held.and_then(|(control, _)| percent(control.command)),
        }
    }

    /// Cały rejestr trybu, z bitami innych gniazd. Układy z bankami nie mają trybu z samych jedynek,
    /// więc to znak, że nikt nie odpowiada.
    fn mode(&self, control: &Control) -> Option<u8> {
        self.registers.read(control.mode).filter(|mode| self.layout.drive != Drive::Direct || *mode != 0xFF)
    }

    /// Czy gniazdem kieruje program, a nie sam układ.
    fn is_manual(&self, control: &Control, mode: u8) -> bool {
        (mode & control.mask != 0) != (self.layout.drive == Drive::Direct)
    }

    /// Ta część rejestru trybu, która należy do gniazda.
    fn own(&self, control: &Control, mode: u8) -> u8 {
        match self.layout.drive {
            Drive::Direct => mode,
            Drive::Timed | Drive::Guarded => mode & control.mask,
        }
    }

    /// Obecne ustawienia gniazda, z całym rejestrem trybu. Na końcu upewnia się, że układ nie zamilkł w trakcie:
    /// wtedy wszystko czyta się jako same jedynki, czyli jako tryb ręczny i 100%.
    fn state(&self, fan: usize) -> Result<(&Control, Origin), String> {
        let fan = &self.layout.fans[fan];
        let control = fan.control.as_ref().ok_or(NO_CONTROL)?;
        let read = || {
            self.ready()?;
            let now = Origin { mode: self.mode(control)?, command: self.registers.read(control.command)? };
            self.signed()?;
            match fan.tach {
                Tach::Rpm(register, _) if self.registers.pair(register)? == 0xFFFF => None,
                _ => Some(now),
            }
        };
        Ok((control, read().ok_or(SILENT)?))
    }

    /// Czy nikt nie zostawił zaczętej zmiany. Bez zakończenia układ mógł jej jeszcze nie wziąć pod uwagę.
    fn is_settled(&self) -> bool {
        self.layout.drive == Drive::Direct || self.registers.read(REQUEST).is_some_and(|request| request & BEGIN == 0)
    }

    /// Wpisuje tryb i polecenie tak, jak chce tego układ. `now` to rejestr trybu sprzed zmiany, a `mode` nowa część gniazda.
    fn apply(&self, control: &Control, now: u8, mode: u8, command: u8) -> Option<()> {
        match self.layout.drive {
            Drive::Direct => self.swap(control, now, mode, command),
            Drive::Timed => {
                let done = self.registers.write(REQUEST, BEGIN).and_then(|()| {
                    sleep(SETTLE);
                    self.swap(control, now, mode, command)
                });
                // Zakończenie idzie zawsze, także gdy coś się po drodze nie udało.
                let finished = self.registers.write(REQUEST, FINISH);
                sleep(SETTLE);
                done.and(finished)
            }
            Drive::Guarded => {
                for _ in 0..TRIES {
                    self.open()?;
                    // Czekanie mogło trwać, a rejestr trybu jest wspólny dla kilku gniazd.
                    let done = self.registers.read(control.mode).and_then(|now| self.swap(control, now, mode, command));
                    let accepted = self.close();
                    done?;
                    if accepted.is_some() {
                        return Some(());
                    }
                }
                None
            }
        }
    }

    fn swap(&self, control: &Control, now: u8, mode: u8, command: u8) -> Option<()> {
        let next = now & !self.own(control, 0xFF) | mode;
        let done = self.registers.write(control.mode, next).and_then(|()| self.registers.write(control.command, command));
        if done.is_none() && self.is_manual(control, next) {
            // Ręczne gniazdo z przypadkowym poleceniem mogłoby stanąć.
            self.registers.write(control.mode, now);
        }
        done
    }

    /// Prosi kontroler o wstrzymanie się na czas zmiany i czeka, aż się zgodzi.
    fn open(&self) -> Option<()> {
        let is_open = |status: u8| status & LOCKED == 0 && status & OPEN != 0;
        if is_open(self.registers.read(STATUS)?) {
            return Some(());
        }
        let free = self.wait(|| Some(self.registers.read(STATUS)? & OPEN == 0 && self.registers.read(REQUEST)? & BEGIN == 0));
        if free.is_none() {
            // Wisi czyjaś niedokończona prośba. Bez odwołania nikt już niczego by nie zmienił ani nie oddał.
            self.registers.write(REQUEST, FINISH);
            return None;
        }
        let opened = self.request(BEGIN).and_then(|()| {
            sleep(PAUSE);
            self.wait(|| self.registers.read(STATUS).map(is_open))
        });
        if opened.is_none() {
            self.request(FINISH);
        }
        opened
    }

    /// Kończy zmianę. Pusty wynik, gdy kontroler jej nie przyjął.
    fn close(&self) -> Option<()> {
        // Sam już skończył, więc zmiana mogła trafić za późno.
        if self.registers.read(STATUS).is_some_and(|status| status & OPEN == 0) {
            return None;
        }
        self.request(FINISH)?;
        sleep(PAUSE);
        let mut status = 0;
        self.wait(|| {
            status = self.registers.read(STATUS)?;
            Some(status & CHECKED != 0)
        })?;
        (status & INVALID == 0).then_some(())
    }

    /// Dostawia jeden bit prośby. Gdy nie da się odczytać poprzednich, wystarczy on sam.
    fn request(&self, bit: u8) -> Option<()> {
        self.registers.write(REQUEST, self.registers.read(REQUEST).unwrap_or(0) | bit)
    }

    fn wait(&self, mut done: impl FnMut() -> Option<bool>) -> Option<()> {
        let start = Instant::now();
        loop {
            self.registers.begin(SHORT);
            if done()? {
                return Some(());
            }
            if start.elapsed() >= ENGINE_LIMIT {
                return None;
            }
            sleep(Duration::from_millis(1));
        }
    }
}

impl Chip for Nuvoton {
    fn name(&self) -> &'static str {
        self.layout.name
    }

    fn sensors(&self) -> Vec<Input> {
        self.layout.sensors.iter().map(|(_, input)| input.clone()).collect()
    }

    fn fans(&self) -> Vec<Input> {
        self.layout.fans.iter().map(|fan| Input { can: fan.control.is_some(), ..fan.input.clone() }).collect()
    }

    fn measure(&self) -> Option<Values> {
        self.registers.begin(PAGE_LIMIT);
        self.ready()?;
        Some(Values { heats: self.heats(), fans: self.layout.fans.iter().map(|fan| self.spin(fan)).collect() })
    }

    fn origin(&self, fan: usize) -> Result<Origin, String> {
        self.registers.begin(SHORT);
        let (control, now) = self.state(fan)?;
        match self.is_manual(control, now.mode) {
            false => Ok(Origin { mode: self.own(control, now.mode), ..now }),
            true if self.layout.drive == Drive::Direct => Err(FOREIGN.into()),
            true => Ok(Origin { mode: 0, ..now }), // tryb to jeden bit, więc zgaszony znaczy automat
        }
    }

    fn current(&self, fan: usize) -> Result<Origin, String> {
        self.registers.begin(SHORT);
        let (control, now) = self.state(fan)?;
        Ok(Origin { mode: self.own(control, now.mode), ..now })
    }

    fn set(&self, fan: usize, speed: u8) -> Result<(), String> {
        self.registers.begin(SHORT);
        let (control, now) = self.state(fan)?;
        let command = ((speed.min(100) as u32 * 0xFF + 50) / 100) as u8;
        let there = |now: Origin| self.is_manual(control, now.mode) && now.command == command;
        if there(now) && self.is_settled() {
            return Ok(());
        }
        let manual = if self.layout.drive == Drive::Direct { 0 } else { control.mask };
        self.apply(control, now.mode, manual, command).ok_or(REFUSED)?;
        let after = self.state(fan)?.1;
        if there(after) {
            return Ok(());
        }
        // Połowa zmiany jest gorsza niż żadna: gniazdo mogło zostać ręczne z przypadkowym poleceniem.
        let _ = self.apply(control, after.mode, self.own(control, now.mode), now.command);
        Err(REFUSED.into())
    }

    fn release(&self, fan: usize, origin: Origin) -> Result<(), String> {
        self.registers.begin(SHORT);
        let (control, now) = self.state(fan)?;
        let mode = self.own(control, origin.mode);
        self.apply(control, now.mode, mode, origin.command).ok_or(KEPT)?;
        let after = self.state(fan)?.1;
        // Układ, który znów kieruje wentylatorem, może zmienić polecenie. Ręczne gniazdo ma wrócić z tym samym.
        let back = self.own(control, after.mode) == mode && (!self.is_manual(control, mode) || after.command == origin.command);
        back.then_some(()).ok_or(KEPT.into())
    }
}
