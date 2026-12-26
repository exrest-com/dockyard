//! Płyta główna i procesor: temperatury, obroty wentylatorów i pompek oraz ich bieżące wypełnienie.
//! Wszystko przez sterownik PawnIO. Obroty zmieniają tylko `Board::set` i `Board::release`, na razie na układach Nuvoton.
//!
//! Moduły sterownika leżą w `modules` i mają własną licencję.

mod cpu;
#[cfg(test)]
mod fake;
mod ite;
mod locks;
mod nuvoton;
pub mod pawnio;
mod slot;

use cpu::Cpu;
use ite::Ite;
use locks::Lock;
use nuvoton::Nuvoton;
use serde::{Deserialize, Serialize};
use slot::Slot;
use std::{collections::HashSet, fmt, time::Duration};
use windows_registry::LOCAL_MACHINE;

/// Tyle czekamy, aż inny program skończy swój odczyt. Potem pomijamy ten raz.
const LIMIT: Duration = Duration::from_millis(100);
const NO_CONTROL: &str = "Obrotów w tym gnieździe nie umiemy zmieniać."; // bez tłumaczenia
const FOREIGN: &str = "Tym gniazdem steruje inny program."; // bez tłumaczenia
const SILENT: &str = "Płyta główna nie odpowiada."; // bez tłumaczenia
const REFUSED: &str = "Płyta główna nie przyjęła zmiany obrotów."; // bez tłumaczenia
const KEPT: &str = "Płyta główna nie wróciła do poprzednich ustawień tego wentylatora."; // bez tłumaczenia
/// Tylu obrotów nie osiągają nawet najszybsze wentylatory serwerowe.
const FASTEST: f32 = 30_000.0;

/// Dlaczego nie ma odczytu.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// Sterownik PawnIO nie jest zainstalowany albo nie działa.
    NoDriver,
    /// Sterownik wpuszcza tylko administratora i system.
    NoAccess,
    /// Wersja sprzed 2.2.0. Pusta, gdy nie da się jej ustalić.
    Old(Option<String>),
    /// Sterownik odmówił załadowania modułu o tej nazwie.
    Rejected(&'static str),
    /// Inny program za długo trzyma magistralę. Warto spróbować później.
    Busy,
    /// Ani płyty, ani procesora nie umiemy odczytać.
    Unknown,
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Trouble::NoDriver => f.write_str("Nie ma sterownika PawnIO."), // bez tłumaczenia
            Trouble::NoAccess => f.write_str("Sterownik PawnIO wymaga uprawnień administratora."), // bez tłumaczenia
            Trouble::Old(Some(version)) => write!(f, "PawnIO {version} jest za stary, potrzebna jest wersja 2.2.0 lub nowsza."), // bez tłumaczenia
            Trouble::Old(None) => f.write_str("Nie wiadomo, jaka to wersja PawnIO, a potrzebna jest 2.2.0 lub nowsza."), // bez tłumaczenia
            Trouble::Rejected(module) => write!(f, "PawnIO nie przyjął modułu {module}."), // bez tłumaczenia
            Trouble::Busy => f.write_str("Inny program właśnie czyta z płyty głównej."), // bez tłumaczenia
            Trouble::Unknown => f.write_str("Tej płyty głównej i tego procesora jeszcze nie obsługujemy."), // bez tłumaczenia
        }
    }
}

impl std::error::Error for Trouble {}

/// Czy jest sterownik, z którym umiemy rozmawiać. Pyta tylko Windows, więc nie przeszkadza grom.
pub fn ready() -> Result<(), Trouble> {
    pawnio::installed()
}

/// Treść plików z modułami. Procesorowy ładuje się tylko ten, który pasuje.
#[derive(Clone, Copy)]
pub struct Modules<'a> {
    pub lpc_io: &'a [u8],
    pub amd_family_17: &'a [u8],
    pub intel_msr: &'a [u8],
}

impl Modules<'static> {
    /// Te, które przyszły razem z programem.
    pub const OURS: Self = Self {
        lpc_io: include_bytes!("../modules/LpcIO.bin"),
        amd_family_17: include_bytes!("../modules/AMDFamily17.bin"),
        intel_msr: include_bytes!("../modules/IntelMSR.bin"),
    };
}

/// Czujniki i wentylatory, zawsze w tej samej kolejności. Wejście, które raz się odezwało, zostaje na liście
/// także wtedy, gdy zniknie jego odczyt; ma wtedy puste wartości.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    /// Stałe między uruchomieniami, np. `cpu/package` albo `board/nct6687d/heat0`.
    pub id: String,
    pub name: String,
    pub heat: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fan {
    /// Stałe między uruchomieniami, np. `board/nct6687d/fan0`.
    pub id: String,
    pub name: String,
    /// Na pewno pompka. Fałsz znaczy tylko, że o tym nie wiemy: na większości płyt układ wejść nie jest znany.
    pub pump: bool,
    /// Czy z opisu płyty wiadomo, co to za gniazdo. Inaczej może to być także pompka.
    pub known: bool,
    /// Wypełnienie w procentach. Puste także wtedy, gdy układ go nie zdradza.
    pub speed: Option<u8>,
    /// Zero znaczy, że płyta nie dostaje z tego gniazda sygnału obrotów. Wentylator może tu mimo to być,
    /// np. na rozdzielaczu.
    pub rpm: Option<u32>,
    /// Czy umiemy zmieniać obroty tego gniazda.
    pub can: bool,
    /// Czy gniazdo jest w trybie ręcznym: trzyma je jakiś program albo tak zostawił je BIOS. Puste, gdy nie wiadomo.
    pub manual: Option<bool>,
    /// Wypełnienie, o które ktoś ostatnio poprosił układ, w procentach. Puste, gdy nie wiadomo.
    pub target: Option<u8>,
}

/// Ustawienia gniazda sprzed zmiany. Trzeba je zapisać, zanim się je ruszy, żeby dało się je oddać także po awarii.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub mode: u8,
    pub command: u8,
}

/// Otwarty dostęp do płyty i procesora. Upuszczenie zamyka uchwyty sterownika.
pub struct Board {
    cpu: Option<Cpu>,
    chips: Vec<Part>,
    isa: Lock,
    pci: Lock,
    /// Wejścia, które już się odezwały.
    seen: HashSet<String>,
}

struct Part {
    chip: Box<dyn Chip>,
    /// Spis wejść z pustymi wartościami.
    inputs: Reading,
}

/// Moduł załadowany do sterownika. W testach zastępuje go udawany układ.
pub(crate) trait Module: Send {
    /// Wykonuje funkcję modułu. Pusty wynik to odmowa albo inna liczba odpowiedzi, niż oczekujemy.
    fn run(&self, name: &str, input: &[u64], output: &mut [u64]) -> Option<()>;
}

/// Rozpoznany układ na płycie.
pub(crate) trait Chip: Send {
    fn name(&self) -> &'static str;
    fn sensors(&self) -> Vec<Input>;
    fn fans(&self) -> Vec<Input>;
    /// Wartości w kolejności obu spisów. Puste, gdy układ nie odpowiada. Przedtem trzeba zająć `locks::ISA`.
    fn measure(&self) -> Option<Values>;

    // Poniższe cztery też wymagają zajęcia `locks::ISA`. Numer to miejsce w spisie `fans`.
    fn origin(&self, _fan: usize) -> Result<Origin, String> {
        Err(NO_CONTROL.into())
    }
    fn current(&self, _fan: usize) -> Result<Origin, String> {
        Err(NO_CONTROL.into())
    }
    fn set(&self, _fan: usize, _speed: u8) -> Result<(), String> {
        Err(NO_CONTROL.into())
    }
    fn release(&self, _fan: usize, _origin: Origin) -> Result<(), String> {
        Err(NO_CONTROL.into())
    }
}

#[derive(Clone)]
pub(crate) struct Input {
    key: String,
    /// Puste, gdy nie wiadomo, co jest podłączone.
    name: Option<&'static str>,
    pump: bool,
    /// Czy umiemy zmieniać obroty.
    can: bool,
}

impl Input {
    fn new(key: impl Into<String>, name: Option<&'static str>) -> Self {
        Input { key: key.into(), name, pump: false, can: false }
    }

    fn named(key: impl Into<String>, name: &'static str) -> Self {
        Self::new(key, Some(name))
    }

    fn plain(key: impl Into<String>) -> Self {
        Self::new(key, None)
    }

    fn pump(key: impl Into<String>) -> Self {
        Input { pump: true, ..Self::named(key, "Pompka") } // bez tłumaczenia
    }
}

pub(crate) struct Values {
    heats: Vec<Option<u8>>,
    fans: Vec<Spin>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Spin {
    speed: Option<u8>,
    rpm: Option<u32>,
    manual: Option<bool>,
    target: Option<u8>,
}

/// Od tego, kto zrobił płytę, zależy znaczenie wejść, a czasem i sam układ.
#[derive(Default)]
pub(crate) struct Maker {
    name: String,
    board: String,
}

impl Maker {
    fn here() -> Maker {
        let bios = LOCAL_MACHINE.open(r"HARDWARE\DESCRIPTION\System\BIOS");
        let text = |name| bios.as_ref().ok().and_then(|key| key.get_string(name).ok()).unwrap_or_default().trim().to_owned();
        Maker { name: text("BaseBoardManufacturer"), board: text("BaseBoardProduct") }
    }

    fn msi(&self) -> bool {
        let name = self.name.to_ascii_lowercase();
        name == "msi" || name.starts_with("micro-star international")
    }

    fn has(&self, parts: &[&str]) -> bool {
        let board = self.board.to_ascii_uppercase();
        parts.iter().any(|part| board.contains(part))
    }
}

/// Odrzuca odczyty, które nie mogą być temperaturą działającego komputera; ujemne wypadają powyżej 127.
pub(crate) fn degrees(raw: u8) -> Option<u8> {
    (1..=125).contains(&raw).then_some(raw)
}

pub(crate) fn turns(rpm: f32) -> Option<u32> {
    (rpm <= FASTEST).then_some(rpm.round() as u32)
}

pub(crate) fn speed(value: u8, full: u8) -> u8 {
    (value as f32 * 100.0 / full as f32).round() as u8
}

impl Board {
    /// Łączy się ze sterownikiem i rozpoznaje układy. Trwa krótko, ale nie na tyle, by robić to przy każdym odczycie.
    pub fn open(modules: Modules) -> Result<Board, Trouble> {
        pawnio::check()?;
        let load = |name, bytes| pawnio::Driver::load(name, bytes).map(|driver| Box::new(driver) as Box<dyn Module>);
        let cpu = match cpu::Kind::here() {
            Some(kind @ cpu::Kind::Amd { .. }) => Some(Cpu { kind, module: load("AMDFamily17", modules.amd_family_17)? }),
            Some(kind @ cpu::Kind::Intel) => Some(Cpu { kind, module: load("IntelMSR", modules.intel_msr)? }),
            None => None,
        };
        let slots = [load("LpcIO", modules.lpc_io)?, load("LpcIO", modules.lpc_io)?];
        let isa = Lock::open(locks::ISA).ok_or(Trouble::Busy)?;
        let pci = Lock::open(locks::PCI).ok_or(Trouble::Busy)?;
        Self::build(cpu, slots, &Maker::here(), isa, pci)
    }

    fn build(cpu: Option<Cpu>, slots: [Box<dyn Module>; 2], maker: &Maker, isa: Lock, pci: Lock) -> Result<Board, Trouble> {
        let mut chips = Vec::new();
        {
            let _held = isa.take(LIMIT).ok_or(Trouble::Busy)?;
            for (number, module) in (0..).zip(slots) {
                let Some(slot) = Slot::select(module, number) else { continue };
                let chip: Option<Box<dyn Chip>> = match Nuvoton::find(slot, maker) {
                    Ok(chip) => Some(Box::new(chip)),
                    Err(slot) => Ite::find(slot).map(|chip| Box::new(chip) as _),
                };
                if let Some(chip) = chip {
                    let inputs = list(chip.as_ref(), &chips);
                    chips.push(Part { chip, inputs });
                }
            }
        }
        if cpu.is_none() && chips.is_empty() {
            return Err(Trouble::Unknown);
        }
        Ok(Board { cpu, chips, isa, pci, seen: HashSet::new() })
    }

    /// Zamyka uchwyty sterownika, np. na czas gry z ochroną przed oszustami. Potem trzeba otworzyć wszystko od nowa.
    pub fn close(self) {}

    /// Ustawienia, do których gniazdo ma potem wrócić. Zawsze z automatem płyty: gdy trzyma je ręcznie ktoś inny,
    /// wracamy do automatu, a jeśli układ nie zdradza, jaki to był automat, kończy się to błędem.
    pub fn origin(&self, fan: &str) -> Result<Origin, String> {
        self.control(fan, |chip, number| chip.origin(number))
    }

    /// Ustawienia takie, jakie są teraz, także ręczne. Dla gniazda, które zostawił ręcznym sam BIOS: innych nie miało.
    pub fn current(&self, fan: &str) -> Result<Origin, String> {
        self.control(fan, |chip, number| chip.current(number))
    }

    /// Przejmuje gniazdo i ustawia wypełnienie w procentach. Udaje się dopiero, gdy układ to potwierdzi.
    /// Po błędzie nie wiadomo, ile z tego układ przyjął, więc gniazdo trzeba ustawić jeszcze raz albo oddać.
    pub fn set(&self, fan: &str, speed: u8) -> Result<(), String> {
        self.control(fan, |chip, number| chip.set(number, speed))
    }

    /// Przywraca ustawienia sprzed zmiany i sprawdza, czy układ je przyjął.
    pub fn release(&self, fan: &str, origin: Origin) -> Result<(), String> {
        self.control(fan, |chip, number| chip.release(number, origin))
    }

    fn control<T>(&self, fan: &str, work: impl FnOnce(&dyn Chip, usize) -> Result<T, String>) -> Result<T, String> {
        let place = |part: &Part| part.inputs.fans.iter().position(|input| input.id == fan);
        let (part, number) =
            self.chips.iter().find_map(|part| Some((part, place(part)?))).ok_or("Nie ma takiego gniazda na płycie głównej.")?; // bez tłumaczenia
        if !part.inputs.fans[number].can {
            return Err(NO_CONTROL.into());
        }
        let _held = self.isa.take(LIMIT).ok_or("Z płyty głównej korzysta teraz inny program.")?; // bez tłumaczenia
        work(part.chip.as_ref(), number)
    }

    /// Bieżące wartości. Gdy inny program trzyma magistralę, tym razem są puste, a nie poprzednie.
    pub fn read(&mut self) -> Reading {
        let mut now = Reading::default();
        if let Some(cpu) = &self.cpu {
            let heat = match cpu.kind {
                cpu::Kind::Amd { .. } => self.pci.take(LIMIT).and_then(|_held| cpu.heat()),
                cpu::Kind::Intel => cpu.heat(),
            };
            now.sensors.push(Sensor { id: "cpu/package".into(), name: "Procesor".into(), heat }); // bez tłumaczenia
        }
        let held = if self.chips.is_empty() { None } else { self.isa.take(LIMIT) };
        for part in &self.chips {
            let mut inputs = part.inputs.clone();
            if let Some(values) = held.as_ref().and_then(|_| part.chip.measure()) {
                for (sensor, heat) in inputs.sensors.iter_mut().zip(values.heats) {
                    sensor.heat = heat;
                }
                for (fan, spin) in inputs.fans.iter_mut().zip(values.fans) {
                    (fan.speed, fan.rpm, fan.manual, fan.target) = (spin.speed, spin.rpm, spin.manual, spin.target);
                }
            }
            now.sensors.append(&mut inputs.sensors);
            now.fans.append(&mut inputs.fans);
        }
        drop(held);
        // Układ ma więcej wejść, niż płyta wyprowadza. Bez wypełnienia i bez obrotów to puste miejsce.
        // Gniazdo, którym da się sterować, widać zawsze: wentylator może nie podawać obrotów.
        let mut keep = |id: &String, alive: bool| self.seen.contains(id) || alive && self.seen.insert(id.clone());
        now.sensors.retain(|sensor| keep(&sensor.id, sensor.heat.is_some()));
        now.fans.retain(|fan| keep(&fan.id, fan.can || fan.speed.is_some() || fan.rpm.is_some_and(|rpm| rpm > 0)));
        now
    }
}

/// Opisuje wejścia układu. Numery bez nazw idą przez wszystkie układy na płycie, żeby się nie powtarzały.
fn list(chip: &dyn Chip, before: &[Part]) -> Reading {
    let twins = before.iter().filter(|part| part.chip.name() == chip.name()).count();
    let place = match twins {
        0 => format!("board/{}", chip.name()),
        _ => format!("board/{}-{}", chip.name(), twins + 1),
    };
    let name = |input: &Input, what: &str, number: usize| match input.name {
        Some(name) => name.to_owned(),
        None => format!("{what} {number}"),
    };
    let sensors: usize = before.iter().map(|part| part.inputs.sensors.len()).sum();
    let fans: usize = before.iter().map(|part| part.inputs.fans.len()).sum();
    Reading {
        sensors: (sensors + 1..)
            .zip(chip.sensors())
            .map(|(number, input)| Sensor {
                id: format!("{place}/{}", input.key),
                name: name(&input, "Czujnik", number), // bez tłumaczenia
                heat: None,
            })
            .collect(),
        fans: (fans + 1..)
            .zip(chip.fans())
            .map(|(number, input)| Fan {
                id: format!("{place}/{}", input.key),
                name: name(&input, "Wentylator", number), // bez tłumaczenia
                pump: input.pump,
                known: input.name.is_some(),
                speed: None,
                rpm: None,
                can: input.can,
                manual: None,
                target: None,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
