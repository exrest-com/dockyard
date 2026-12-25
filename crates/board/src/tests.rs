//! Całość na udawanych układach: od rozpoznania po odczyt.

use super::*;
use crate::{
    fake::{lock_name, Engine, Fake},
    slot::{Access, Key},
};
use std::{thread, time::Instant};

const VERIFIED: Access = Access::Flat { verify: true };

fn board(first: &Fake, second: &Fake, maker: &str, name: &str) -> Result<Board, Trouble> {
    let maker = Maker { name: maker.into(), board: name.into() };
    let [isa, pci] = [(); 2].map(|_| Lock::open(&lock_name()).unwrap());
    Board::build(None, [Box::new(first.clone()), Box::new(second.clone())], &maker, isa, pci)
}

fn alone(fake: &Fake) -> Board {
    board(fake, &Fake::empty(), "", "").unwrap()
}

fn msi(fake: &Fake, name: &str) -> Board {
    board(fake, &Fake::empty(), "Micro-Star International Co., Ltd.", name).unwrap()
}

/// Układ z bankami, ze znakiem producenta.
fn banked(id: u16) -> Fake {
    let fake = Fake::new(0, id, Key::Nuvoton, Access::Banked);
    fake.set(&[(0x804F, 0x5C), (0x004F, 0xA3)]);
    fake
}

/// Układ z własnym kontrolerem, który prowadzi pomiary.
fn paged(id: u16) -> Fake {
    let fake = Fake::new(0, id, Key::Nuvoton, Access::Paged);
    fake.set(&[(0x180, 0x80)]);
    fake
}

fn ite(slot: u64, id: u16) -> Fake {
    let fake = Fake::new(slot, id, Key::Ite, if id == 0x8688 { Access::Flat { verify: false } } else { VERIFIED });
    fake.set(&[(0x58, 0x90), (0x00, 0x10)]);
    fake
}

impl Reading {
    fn heat(&self, key: &str) -> Option<u8> {
        self.sensors.iter().find(|sensor| sensor.id.ends_with(key)).unwrap_or_else(|| panic!("nie ma {key}")).heat
    }

    fn fan(&self, key: &str) -> (Option<u8>, Option<u32>) {
        let fan = self.fans.iter().find(|fan| fan.id.ends_with(key)).unwrap_or_else(|| panic!("nie ma {key}"));
        (fan.speed, fan.rpm)
    }
}

#[test]
fn recognizes_every_family() {
    let mut second = banked(0xC450);
    second.set(&[(0x80FE, 0x5C), (0x00FE, 0xA3)]);
    assert_eq!(alone(&second).chips[0].chip.name(), "nct610xd");
    for (id, name) in [
        (0xB470, "nct6771f"),
        (0xC333, "nct6776f"),
        (0xC562, "nct6779d"),
        (0xC803, "nct6791d"),
        (0xC911, "nct6792d"),
        (0xC913, "nct6792da"),
        (0xD121, "nct6793d"),
        (0xD352, "nct6795d"),
        (0xD423, "nct6796d"),
        (0xD42A, "nct6796dr"),
        (0xD451, "nct6797d"),
        (0xD42B, "nct6798d"),
        (0xD802, "nct6799d"),
        (0xD806, "nct6701d"),
    ] {
        assert_eq!(alone(&banked(id)).chips[0].chip.name(), name);
    }
    for (id, name) in [(0xC732, "nct6683d"), (0xD440, "nct6686d"), (0xD441, "nct6686d"), (0xD592, "nct6687d")] {
        assert_eq!(alone(&paged(id)).chips[0].chip.name(), name);
    }
    for id in [
        0x8613, 0x8620, 0x8625, 0x8628, 0x8631, 0x8638, 0x8655, 0x8665, 0x8686, 0x8688, 0x8689, 0x8696, 0x8705, 0x8712, 0x8716,
        0x8718, 0x8720, 0x8721, 0x8726, 0x8728, 0x8771, 0x8772, 0x8790,
    ] {
        second = ite(0, id);
        assert!(alone(&second).chips[0].chip.name().starts_with(&format!("it{id:x}")));
        assert!(!second.state().open);
    }
    assert_eq!(alone(&ite(0, 0x8733)).chips[0].chip.name(), "it8792e");
    assert_eq!(alone(&ite(0, 0x8695)).chips[0].chip.name(), "it87952e");
}

#[test]
fn the_board_decides_when_numbers_are_shared() {
    let name = |fake: Fake, maker, name| board(&fake, &Fake::empty(), maker, name).unwrap().chips[0].chip.name();
    let msi = "Micro-Star International Co., Ltd.";
    assert_eq!(name(paged(0xD592), msi, "MAG X870 TOMAHAWK WIFI (MS-7E51)"), "nct6687dr");
    assert_eq!(name(paged(0xD592), msi, "X670E GAMING PLUS WIFI (MS-7E16)"), "nct6687d");
    assert_eq!(name(paged(0xD592), "ASRock", "X870E Taichi"), "nct6687d");
    assert_eq!(name(banked(0xD42A), "ASRock", "X870E Nova WiFi"), "nct5585d");
    assert_eq!(name(banked(0xD802), "ASRock", "X870E Nova WiFi"), "nct6796ds");
    assert_eq!(name(banked(0xD802), "ASRock", "B650M-HDV/M.2"), "nct6796ds");
}

#[test]
fn reports_what_it_cannot_read() {
    let nothing = |fake: Fake| board(&fake, &Fake::empty(), "", "").err();
    assert_eq!(nothing(Fake::empty()), Some(Trouble::Unknown));
    assert_eq!(nothing(banked(0x1234)), Some(Trouble::Unknown));
    // Numer się zgadza, ale układ nie podpisuje się jako Nuvoton albo ITE.
    assert_eq!(nothing(Fake::new(0, 0xC562, Key::Nuvoton, Access::Banked)), Some(Trouble::Unknown));
    assert_eq!(nothing(Fake::new(0, 0x8688, Key::Ite, VERIFIED)), Some(Trouble::Unknown));
    // Kontroler nie prowadzi pomiarów, a my go nie włączamy.
    let off = paged(0xD592);
    off.set(&[(0x180, 0)]);
    assert_eq!(nothing(off.clone()), Some(Trouble::Unknown));
    assert!(off.state().changes.is_empty());
    for base in [0x0000, 0x0080, 0xFFFF, 0x1A20] {
        let odd = banked(0xD802);
        odd.state().config.extend([((0x0B, 0x60), (base >> 8) as u8), ((0x0B, 0x61), base as u8)]);
        assert_eq!(nothing(odd), Some(Trouble::Unknown), "{base:#x}");
    }
}

#[test]
fn accepts_an_address_with_leftover_bits() {
    let fake = banked(0xD802);
    fake.state().config.insert((0x0B, 0x61), 0x27);
    assert_eq!(alone(&fake).chips.len(), 1);
}

#[test]
fn finds_the_address_in_the_other_pair() {
    let fake = banked(0xD806);
    fake.state().config.extend([((0x0B, 0x60), 0), ((0x0B, 0x61), 0), ((0x0B, 0x64), 0x0A), ((0x0B, 0x65), 0x20)]);
    assert_eq!(alone(&fake).chips.len(), 1);
    fake.state().config.extend([((0, 0x20), 0xD8), ((0, 0x21), 0x02)]);
    assert!(board(&fake, &Fake::empty(), "", "").is_err());
}

#[test]
fn reads_an_msi_board() {
    let fake = paged(0xD592);
    fake.set(&[(0x100, 61), (0x101, 0x80), (0x102, 38), (0x104, 47), (0x106, 0x80), (0x160, 0x80), (0x161, 0xFF), (0x162, 77)]);
    fake.set_pair(0x140, 1210);
    fake.set_pair(0x142, 2985);
    fake.set_pair(0x144, 0);
    fake.set_pair(0x150, 640); // wejście bez odczytu wypełnienia
    fake.set(&[(0xA00, 0b100), (0xA28, 0x40), (0xA2A, 77)]); // trzecie trzyma jakiś program
    let now = msi(&fake, "X670E GAMING PLUS WIFI (MS-7E16)").read();

    let sensors: Vec<_> = now.sensors.iter().map(|sensor| (sensor.id.as_str(), sensor.name.as_str(), sensor.heat)).collect();
    assert_eq!(
        sensors,
        [
            ("board/nct6687d/heat0", "Procesor według płyty", Some(61)),
            ("board/nct6687d/heat1", "Płyta główna", Some(38)),
            ("board/nct6687d/heat2", "Sekcja zasilania", Some(47)),
        ]
    );
    let fan = |id: &str, name: &str, pump, speed, rpm, manual, target| Fan {
        id: id.into(),
        name: name.into(),
        pump,
        known: true,
        speed,
        rpm: Some(rpm),
        can: true,
        manual: Some(manual),
        target: Some(target),
    };
    assert_eq!(now.fans[0], fan("board/nct6687d/fan0", "Wentylator procesora", false, Some(50), 1210, false, 25));
    assert_eq!(now.fans[1], fan("board/nct6687d/fan1", "Pompka", true, Some(100), 2985, false, 0));
    assert_eq!(now.fans[2], fan("board/nct6687d/fan2", "Obudowa 1", false, Some(30), 0, true, 30));
    assert_eq!(now.fans[7].name, "Obudowa 6");
    // Osiem wejść z wypełnieniem i to jedno, na którym coś się kręci.
    let ninth = fan("board/nct6687d/fan8", "Wentylator 9", false, None, 640, false, 0);
    assert_eq!(now.fans[8..], [Fan { known: false, can: false, manual: None, target: None, ..ninth }]);

    // Na płycie innego producenta te same wejścia znaczą co innego.
    let other = board(&fake, &Fake::empty(), "ASRock", "X870E Taichi").unwrap().read();
    assert_eq!((other.sensors[0].name.as_str(), other.fans[1].name.as_str()), ("Czujnik 1", "Wentylator 2"));
    assert!(other.fans.iter().all(|fan| !fan.pump && !fan.known && !fan.can && fan.manual.is_none() && fan.target.is_none()));
}

#[test]
fn reads_the_newer_msi_variant() {
    let fake = paged(0xD592);
    fake.set_pair(0x15E, 900);
    fake.set_pair(0x14A, 1234); // pod tym wejściem nic nie ma
    fake.set(&[(0xE05, 0x66), (0x100, 50), (0x108, 40)]);
    let now = msi(&fake, "MPG X870E CARBON WIFI (MS-7E49)").read();
    assert_eq!(now.fan("nct6687dr/fan10"), (Some(40), Some(900)));
    let names: Vec<_> = now.fans.iter().map(|fan| fan.name.as_str()).collect();
    assert_eq!(names[..5], ["Wentylator procesora", "Pompka", "Wentylator chipsetu", "Złącze EZ-Connect", "Obudowa 1"]);
    assert_eq!((names.len(), names[10]), (11, "Obudowa 7"));
    assert_eq!(now.fans.iter().filter(|fan| fan.pump).count(), 1);
    assert!(now.fans.iter().all(|fan| fan.can && fan.manual == Some(false)));
    assert_eq!((now.sensors[1].id.as_str(), now.sensors[1].name.as_str()), ("board/nct6687dr/heat4", "Czujnik 5"));
}

#[test]
fn counts_the_seventeenth_input_by_time() {
    let fake = paged(0xD592);
    let mut board = msi(&fake, "MEG Z790 GODLIKE MAX (MS-7D85)");
    fake.set_pair(0x852, 0x2A0C); // 1356 = 0x2A << 5 | 0x0C
    assert_eq!(board.read().fan("fan16"), (None, Some(996)));
    fake.set_pair(0x852, 0xFFF8);
    assert_eq!(board.read().fan("fan16"), (None, Some(0)));
}

#[test]
fn follows_sensors_to_their_registers() {
    let fake = banked(0xD802);
    // BIOS przydzielił pierwszy rejestr czujnikowi płyty, drugi gniazdu, a trzeci znowu płycie.
    fake.set(&[(0x073, 36), (0x100, 0x01), (0x075, 52), (0x200, 0xE2), (0x077, 99), (0x300, 0x01)]);
    fake.set(&[(0x670, 63), (0xC26, 16)]);
    // Zapasowe rejestry: jeden zbędny, jeden potrzebny, jeden z bzdurą.
    fake.set(&[(0x490, 88), (0x492, 41), (0x493, 0x81)]);
    let now = alone(&fake).read();
    let sensors: Vec<_> = now.sensors.iter().map(|sensor| (sensor.id.as_str(), sensor.name.as_str(), sensor.heat)).collect();
    assert_eq!(
        sensors,
        [
            ("board/nct6799d/peci0", "Procesor według płyty", Some(63)),
            ("board/nct6799d/cputin", "Gniazdo procesora", Some(52)),
            ("board/nct6799d/systin", "Płyta główna", Some(36)),
            ("board/nct6799d/auxtin0", "Czujnik 4", Some(41)),
        ]
    );
}

#[test]
fn trusts_fixed_registers_first_on_nct6701d() {
    let fake = banked(0xD806);
    fake.set(&[(0x490, 35), (0x491, 48), (0x073, 70), (0x100, 2), (0x027, 58), (0x621, 16), (0x492, 0xA0)]);
    let now = alone(&fake).read();
    assert_eq!((now.heat("systin"), now.heat("cputin"), now.heat("peci0")), (Some(35), Some(48), Some(58)));
    assert_eq!(now.sensors.len(), 3);
}

#[test]
fn turns_counts_into_speed() {
    let fake = banked(0xD42B);
    let mut board = alone(&fake);
    let count = |count: u16| (count >> 5) << 8 | count & 0x1F;
    fake.set_pair(0x4B0, count(1000));
    fake.set_pair(0x4B2, count(0x1FFF)); // stoi
    fake.set_pair(0x4B4, count(0x14)); // za szybko, żeby to był wentylator
    fake.set_pair(0x4B6, count(0x15)); // mieści się w liczniku, ale daje 64 tysiące obrotów
    fake.set_pair(0x4CC, count(675));
    fake.set(&[(0x001, 0xFF), (0x003, 0x80), (0xB09, 0x40), (0x029, 0xFF)]);
    let now = board.read();
    assert_eq!(now.fan("fan0"), (Some(100), Some(1350)));
    assert_eq!(now.fan("fan1"), (Some(50), Some(0)));
    assert_eq!((now.fan("fan2").1, now.fan("fan3").1), (None, None));
    assert_eq!(now.fan("fan6"), (Some(25), Some(2000)));
    // Ta sama rodzina, starszy układ: siódme wypełnienie jest gdzie indziej.
    let older = banked(0xD42A);
    older.set(&[(0x029, 0xFF)]);
    assert_eq!(alone(&older).read().fan("fan6").0, Some(100));
}

#[test]
fn reads_ready_made_speed_on_old_nuvotons() {
    let fake = banked(0xC333);
    fake.set_pair(0x656, 1400);
    fake.set_pair(0x658, 164); // przepełniony licznik
    fake.set_pair(0x65E, 700);
    fake.set(&[(0x073, 44), (0x100, 2), (0x027, 57), (0x621, 12)]);
    let now = alone(&fake).read();
    assert_eq!((now.fan("fan0").1, now.fan("fan1").1, now.fan("fan4")), (Some(1400), Some(0), (None, Some(700))));
    assert_eq!((now.heat("cputin"), now.heat("peci0")), (Some(44), Some(57)));
    assert_eq!(now.fans.len(), 4); // czwarte wejście jest puste

    let small = Fake::new(0, 0xC452, Key::Nuvoton, Access::Banked);
    small.set(&[(0x80FE, 0x5C), (0x00FE, 0xA3), (0x011, 49), (0x04B, 0x33)]);
    small.set_pair(0x032, 820);
    let now = alone(&small).read();
    assert_eq!((now.heat("cputin"), now.fan("fan1")), (Some(49), (Some(20), Some(820))));
}

#[test]
fn shows_only_the_working_part_of_nct5585d() {
    let fake = banked(0xD42A);
    fake.set(&[(0x075, 55), (0x003, 0x80)]);
    fake.set_pair(0x4B2, 0x1F08); // 1000
    let now = board(&fake, &Fake::empty(), "ASRock", "X870E Nova WiFi").unwrap().read();
    assert_eq!(now.fans.len(), 1);
    assert_eq!((now.fans[0].id.as_str(), now.fans[0].name.as_str()), ("board/nct5585d/fan1", "Wentylator sekcji zasilania"));
    assert_eq!((now.fan("fan1"), now.heat("cputin")), ((Some(50), Some(1350)), Some(55)));
}

#[test]
fn opens_measurements_closed_by_the_bios() {
    let fake = banked(0xD802);
    fake.set(&[(0x490, 40)]);
    fake.state().config.insert((0, 0x28), 0x5F);
    let mut board = alone(&fake);
    assert_eq!(board.read().heat("systin"), Some(40));
    // Uśpienie komputera zamyka je z powrotem.
    fake.state().config.insert((0, 0x28), 0x5F);
    assert_eq!(board.read().heat("systin"), Some(40));
    // To samo przed zmianą obrotów.
    fake.set(&[(0x102, 0x40)]);
    fake.state().config.insert((0, 0x28), 0x5F);
    board.origin("board/nct6799d/fan0").unwrap();
    let state = fake.state();
    assert_eq!(state.config[&(0, 0x28)], 0x4F);
    assert_eq!(state.changes, ["konfiguracja 0x28 = 0x4f"; 3]);
    assert!(!state.open);
}

#[test]
fn changes_nothing_else() {
    let mut fakes: Vec<Fake> = [0xB470, 0xC333, 0xC562, 0xC803, 0xD42B, 0xD802, 0xD806].map(banked).into();
    fakes.extend([0xC732, 0xD440, 0xD592].map(paged));
    fakes.extend([0x8613, 0x8628, 0x8655, 0x8665, 0x8688, 0x8689, 0x8712, 0x8728].map(|id| ite(0, id)));
    for fake in fakes {
        let before = fake.state().values.clone();
        let mut board = alone(&fake);
        let now = board.read();
        board.read();
        for fan in &now.fans {
            assert_eq!(board.origin(&fan.id).is_ok(), fan.can && fan.manual == Some(false));
        }
        let state = fake.state();
        assert_eq!(state.changes, [""; 0], "{}", board.chips[0].chip.name());
        assert!(state.values == before && state.page == 0xFF);
    }
}

#[test]
fn reads_ite() {
    let fake = ite(0, 0x8689);
    fake.set(&[(0x29, 45), (0x2A, 0x80), (0x2B, 127), (0x2C, 33)]);
    fake.set(&[(0x0D, 0xE8), (0x18, 0x03)]); // 1000
    fake.set(&[(0x0E, 0xFF), (0x19, 0xFF)]); // stoi
    fake.set(&[(0x0F, 0x20), (0x1A, 0x00)]); // za szybko
    fake.set(&[(0x80, 0xE8), (0x81, 0x03), (0x82, 0xE8), (0x83, 0x03), (0x0C, 0x10)]); // czwarte włączone, piąte nie
    fake.set(&[(0x15, 0x03), (0x63, 0x80), (0x16, 0x83), (0x6B, 0x80)]); // drugim kieruje sam układ
    let now = alone(&fake).read();
    assert_eq!((now.heat("heat0"), now.heat("heat3"), now.sensors.len()), (Some(45), Some(33), 2));
    assert_eq!(now.fan("fan0"), (Some(50), Some(675)));
    assert_eq!(now.fan("fan2").1, None);
    assert_eq!((now.fan("fan3").1, now.fan("fan4").1), (Some(675), None));
    assert_eq!(now.fans[0].name, "Wentylator 1");
    // Stoi, a wypełnienia nie znamy: to samo widać na pustym złączu, więc go nie pokazujemy.
    assert!(now.fans.iter().all(|fan| !fan.id.ends_with("fan1")));
}

#[test]
fn reads_old_ite_with_a_short_counter() {
    let fake = ite(0, 0x8712);
    fake.state().config.insert((0, 0x22), 0x07);
    // Dzielnik pierwszego 8, drugiego 2, trzeciego zawsze 2.
    fake.set(&[(0x0B, 0b00_001_011), (0x0D, 150), (0x0E, 0xFF), (0x0F, 225), (0x15, 0x40), (0x17, 0x7F)]);
    let now = alone(&fake).read();
    assert_eq!((now.fan("fan0"), now.fan("fan2")), ((Some(50), Some(1125)), (Some(100), Some(3000))));
    fake.state().config.insert((0, 0x22), 0x08);
    fake.set(&[(0x18, 0x01)]);
    assert_eq!(alone(&fake).read().fan("fan0").1, Some(1663)); // 0x196
}

#[test]
fn returns_to_the_first_bank() {
    let fake = ite(0, 0x8665);
    fake.set(&[(0x00, 0), (0x29, 41), (0x0B, 0x08), (0x93, 0xE8), (0x94, 0x03), (0x92, 0x01), (0xAB, 0x33)]);
    let mut board = alone(&fake);
    fake.set(&[(0x06, 0x45)]);
    let now = board.read();
    assert_eq!((now.heat("heat0"), now.fan("fan5")), (Some(41), (Some(20), Some(675))));
    assert_eq!(fake.state().values[&0x06], 0x05);
}

#[test]
fn numbers_two_chips_without_repeating() {
    let (first, second) = (ite(0, 0x8688), ite(1, 0x8733));
    first.set(&[(0x29, 40)]);
    second.set(&[(0x29, 50), (0x15, 0x01)]);
    let now = board(&first, &second, "Gigabyte Technology Co., Ltd.", "X570 AORUS MASTER").unwrap().read();
    let names: Vec<_> = now.sensors.iter().map(|sensor| (sensor.id.as_str(), sensor.name.as_str())).collect();
    assert_eq!(names, [("board/it8688e/heat0", "Czujnik 1"), ("board/it8792e/heat0", "Czujnik 7")]);
    let fan = now.fans.iter().find(|fan| fan.id == "board/it8792e/fan0").unwrap();
    assert_eq!((fan.name.as_str(), fan.speed), ("Wentylator 7", Some(0)));
    // Drugi zostaje otwarty, a ponowne rozpoznanie nie podaje mu hasła jeszcze raz.
    assert!(second.state().open);
    assert_eq!(alone(&first).chips.len(), 1);
    assert_eq!(board(&first, &second, "", "").unwrap().chips.len(), 2);

    let twins = (paged(0xD592), Fake::new(1, 0xD592, Key::Nuvoton, Access::Paged));
    twins.1.set(&[(0x180, 0x80), (0x100, 30)]);
    assert_eq!(board(&twins.0, &twins.1, "", "").unwrap().read().sensors[0].id, "board/nct6687d-2/heat0");
}

#[test]
fn skips_a_reading_when_the_bus_is_taken() {
    let fake = paged(0xD592);
    fake.set(&[(0x100, 60), (0x160, 0x80)]);
    fake.set_pair(0x140, 1000);
    let mut board = alone(&fake);
    let before = board.read();
    let name = lock_name();
    board.isa = Lock::open(&name).unwrap();
    let theirs = Lock::open(&name).unwrap();
    let held = theirs.take(LIMIT).unwrap();
    // Zajmuje ją ten wątek, więc czytać musi inny; dla Windows to dwa osobne programy.
    let (board, during, waited) = thread::spawn(move || {
        let start = Instant::now();
        let during = board.read();
        (board, during, start.elapsed())
    })
    .join()
    .unwrap();
    drop(held);
    assert!(waited >= LIMIT / 2 && waited < LIMIT * 10);
    assert_eq!((during.heat("heat0"), during.fan("fan0")), (None, (None, None)));
    assert_eq!((during.sensors.len(), during.fans.len()), (before.sensors.len(), before.fans.len()));
    let mut board = board;
    assert_eq!(board.read(), before);
}

#[test]
fn gives_up_opening_when_the_bus_is_taken() {
    let name = lock_name();
    let theirs = Lock::open(&name).unwrap();
    let _held = theirs.take(LIMIT).unwrap();
    let result = thread::spawn(move || {
        let [isa, pci] = [name, lock_name()].map(|name| Lock::open(&name).unwrap());
        let fake = || Box::new(paged(0xD592)) as Box<dyn Module>;
        Board::build(None, [fake(), fake()], &Maker::default(), isa, pci).err()
    });
    assert_eq!(result.join().unwrap(), Some(Trouble::Busy));
}

#[test]
fn keeps_inputs_that_went_silent() {
    for fake in [paged(0xD592), banked(0xD802), banked(0xC562), ite(0, 0x8628)] {
        fake.set(&[(0x100, 60), (0x490, 60), (0x29, 60), (0x160, 0x80), (0x001, 0x80), (0x15, 0x01), (0x63, 0x80)]);
        let mut board = alone(&fake);
        let before = board.read();
        assert!(before.sensors.iter().any(|sensor| sensor.heat == Some(60)));
        fake.state().dead = true;
        let after = board.read();
        assert_eq!((after.sensors.len(), after.fans.len()), (before.sensors.len(), before.fans.len()));
        assert!(after.sensors.iter().all(|sensor| sensor.heat.is_none()));
        assert!(after.fans.iter().all(|fan| fan.speed.is_none() && fan.rpm.is_none()), "{after:?}");
        fake.state().dead = false;
        assert_eq!(board.read(), before);
    }
}

#[test]
fn rejects_nonsense() {
    let fake = paged(0xD592);
    fake.set(&[(0x100, 0), (0x102, 126), (0x104, 0xFF), (0x106, 125), (0x108, 1)]);
    fake.set_pair(0x140, 0xFFFF);
    fake.set_pair(0x142, 45_000);
    fake.set(&[(0x160, 0xFF), (0x161, 0x80)]);
    let now = alone(&fake).read();
    let heats: Vec<_> = now.sensors.iter().map(|sensor| sensor.heat).collect();
    assert_eq!(heats, [Some(125), Some(1)]);
    assert!(now.fans.iter().all(|fan| fan.id != "board/nct6687d/fan0"));
    assert_eq!(now.fan("fan1"), (Some(50), None));
}

#[test]
fn takes_over_a_page_left_by_someone() {
    let fake = paged(0xD592);
    fake.set(&[(0x100, 60)]);
    let mut board = alone(&fake);
    fake.state().page = 0x04;
    let start = Instant::now();
    assert_eq!(board.read().heat("heat0"), Some(60));
    let waited = start.elapsed();
    assert!(waited >= Duration::from_millis(400) && waited < Duration::from_secs(3), "{waited:?}");
}

const OWNER: &str = "X670E GAMING PLUS WIFI (MS-7E16)";
const NEWER: &str = "MAG X870 TOMAHAWK WIFI (MS-7E51)";
const PUMP: &str = "board/nct6687d/fan1";

/// Układ NCT6687DR ze zgodnym kontrolerem.
fn guarded() -> Fake {
    let fake = paged(0xD592);
    fake.state().engine = Some(Engine { agrees: true, rejects: 0 });
    fake
}

impl Fake {
    /// Zapisy rejestrów od ostatniego pytania.
    fn writes(&self) -> Vec<(u16, u8)> {
        let hex = |text: &str| u16::from_str_radix(text.trim_start_matches("0x"), 16).unwrap();
        let change = |line: String| {
            let (register, value) = line.strip_prefix("rejestr ").unwrap().split_once(" = ").unwrap();
            (hex(register), hex(value) as u8)
        };
        std::mem::take(&mut self.state().changes).into_iter().map(change).collect()
    }

    fn value(&self, address: u16) -> u8 {
        self.state().values.get(&address).copied().unwrap_or(0)
    }

    /// Nie zostały ani zajęta strona, ani zaczęta zmiana.
    fn is_tidy(&self) -> bool {
        let state = self.state();
        state.page == 0xFF && !state.open_phase
    }
}

#[test]
fn drives_an_msi_board() {
    let fake = paged(0xD592);
    fake.set(&[(0xA00, 0b1000_0001), (0xA29, 90), (0xA28, 11), (0xA2A, 22)]);
    let mut board = msi(&fake, OWNER);
    let origin = board.origin(PUMP).unwrap();
    assert_eq!((origin, fake.writes()), (Origin { mode: 0, command: 90 }, vec![]));

    let start = Instant::now();
    board.set(PUMP, 50).unwrap();
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(100) && took < Duration::from_millis(300), "układ potrzebuje dwóch przerw: {took:?}");
    assert_eq!(fake.writes(), [(0xA01, 0x80), (0xA00, 0b1000_0011), (0xA29, 128), (0xA01, 0x40)]);
    let now = board.read();
    assert_eq!((now.fans[1].manual, now.fans[1].target), (Some(true), Some(50)));
    assert_eq!((now.fans[2].manual, now.fans[2].target), (Some(false), Some(9)));

    // Ta sama wartość drugi raz nic nie zapisuje, ale zaczęta i porzucona zmiana już tak.
    board.set(PUMP, 50).unwrap();
    assert_eq!(fake.writes(), []);
    fake.set(&[(0xA01, 0x80)]);
    board.set(PUMP, 50).unwrap();
    assert_eq!(fake.writes().last(), Some(&(0xA01, 0x40)));

    board.release(PUMP, origin).unwrap();
    assert_eq!(fake.writes(), [(0xA01, 0x80), (0xA00, 0b1000_0001), (0xA29, 90), (0xA01, 0x40)]);
    assert_eq!((fake.value(0xA28), fake.value(0xA2A), fake.is_tidy()), (11, 22, true));

    // Ósme gniazdo trzyma ręcznie ktoś inny. Wraca do automatu, nie do cudzej wartości. Więcej niż 100% nie ma.
    let last = "board/nct6687d/fan7";
    let origin = board.origin(last).unwrap();
    assert_eq!(origin, Origin { mode: 0, command: 0 });
    board.set(last, 200).unwrap();
    assert_eq!((fake.value(0xA2F), fake.value(0xA00)), (0xFF, 0b1000_0001));
    board.release(last, origin).unwrap();
    assert_eq!((fake.value(0xA2F), fake.value(0xA00)), (0, 0b0000_0001));

    // Pierwsze zostawił ręcznym BIOS, więc takie ma wrócić.
    let cpu = "board/nct6687d/fan0";
    fake.writes();
    let left = board.current(cpu).unwrap();
    assert_eq!((left, fake.writes()), (Origin { mode: 1, command: 11 }, vec![]));
    board.set(cpu, 80).unwrap();
    assert_eq!((fake.value(0xA28), fake.value(0xA00)), (204, 1));
    board.release(cpu, left).unwrap();
    assert_eq!((fake.value(0xA28), fake.value(0xA00), fake.is_tidy()), (11, 1, true));
    // Zostaje przy naszych obrotach, więc to nie jest powrót, choć tryb się zgadza.
    board.set(cpu, 30).unwrap();
    fake.state().deaf = [0xA28].into();
    assert_eq!(board.release(cpu, left), Err(KEPT.into()));
}

#[test]
fn drives_the_newer_msi_variant() {
    let fake = guarded();
    fake.set(&[(0x80F, 0b0100_0001), (0xA00, 0b10), (0x265, 70)]);
    let board = msi(&fake, NEWER);
    let first = "board/nct6687dr/fan10";
    let origin = board.origin(first).unwrap();
    assert_eq!((origin, fake.writes()), (Origin { mode: 0, command: 70 }, vec![]));
    board.set(first, 40).unwrap();
    assert_eq!(fake.writes(), [(0xA01, 0x80), (0x80F, 0b1100_0001), (0x265, 102), (0xA01, 0xC0)]);
    board.set(first, 40).unwrap();
    assert_eq!(fake.writes(), []);
    board.release(first, origin).unwrap();
    assert_eq!(fake.writes(), [(0xA01, 0x80), (0x80F, 0b0100_0001), (0x265, 70), (0xA01, 0xC0)]);
    // Każde gniazdo ma swój bit i swoje polecenie.
    for (number, mode, bit, command) in [
        (0, 0xA00, 0, 0xA28),
        (1, 0xA00, 1, 0xA29),
        (2, 0xA00, 2, 0xA2A),
        (3, 0xA00, 3, 0xA2B),
        (9, 0x80F, 1, 0x8E9),
        (11, 0x80F, 6, 0x264),
        (12, 0x80F, 5, 0x263),
        (13, 0x80F, 4, 0x262),
        (14, 0x80F, 3, 0x261),
        (15, 0x80F, 2, 0x260),
    ] {
        let before = fake.value(mode);
        board.set(&format!("board/nct6687dr/fan{number}"), 100).unwrap();
        assert_eq!(fake.writes()[1..3], [(mode, before | 1 << bit), (command, 0xFF)], "{number}");
    }
    assert!(fake.is_tidy());
}

#[test]
fn asks_the_newer_variant_again_when_it_rejects() {
    let fake = guarded();
    let board = msi(&fake, NEWER);
    let fan = "board/nct6687dr/fan0";
    fake.state().engine = Some(Engine { agrees: true, rejects: 1 });
    board.set(fan, 60).unwrap();
    assert_eq!(fake.writes().len(), 8);
    fake.state().engine = Some(Engine { agrees: true, rejects: 9 });
    assert_eq!(board.set(fan, 70), Err(REFUSED.into()));
    assert_eq!(fake.writes().len(), 8);
    // Nie zgadza się na zmianę: prośba zostaje odwołana, a gniazdo nietknięte.
    fake.state().engine = Some(Engine { agrees: false, rejects: 0 });
    let start = Instant::now();
    assert_eq!(board.set(fan, 80), Err(REFUSED.into()));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(fake.writes(), [(0xA01, 0x80), (0xA01, 0xC0)]);
    assert!(fake.is_tidy());
}

#[test]
fn drives_chips_with_banks() {
    let fake = banked(0xD42B);
    fake.set(&[(0x202, 0x43), (0x209, 77), (0x102, 0x40), (0x109, 33)]);
    let mut board = alone(&fake);
    let fan = "board/nct6798d/fan1";
    let origin = board.origin(fan).unwrap();
    assert_eq!((origin, fake.writes()), (Origin { mode: 0x43, command: 77 }, vec![]));
    board.set(fan, 50).unwrap();
    assert_eq!(fake.writes(), [(0x202, 0), (0x209, 128)]);
    board.set(fan, 50).unwrap();
    assert_eq!(fake.writes(), []);
    let now = board.read();
    assert_eq!((now.fans[0].manual, now.fans[0].target), (Some(false), Some(13)));
    assert_eq!((now.fans[1].manual, now.fans[1].target), (Some(true), Some(50)));
    board.release(fan, origin).unwrap();
    assert_eq!(fake.writes(), [(0x202, 0x43), (0x209, 77)]);

    for (id, count) in [(0xB470, 3), (0xC333, 3), (0xC562, 5), (0xC803, 6), (0xC913, 6), (0xD451, 7), (0xD802, 7), (0xD806, 7)] {
        let fake = banked(id);
        let mut board = alone(&fake);
        let fans = board.read().fans;
        assert_eq!(fans.iter().filter(|fan| fan.can).count(), count, "{id:#x}");
        let last = &fans[count - 1].id;
        board.set(last, 100).unwrap();
        let place = [0x100, 0x200, 0x300, 0x800, 0x900, 0xA00, 0xB00][count - 1];
        assert_eq!(fake.writes(), [(place + 2, 0), (place + 9, 0xFF)]);
    }

    let small = Fake::new(0, 0xC452, Key::Nuvoton, Access::Banked);
    small.set(&[(0x80FE, 0x5C), (0x00FE, 0xA3), (0x123, 0x40)]);
    alone(&small).set("board/nct610xd/fan1", 20).unwrap();
    assert_eq!(small.writes(), [(0x123, 0), (0x129, 51)]);

    let single = banked(0xD42A);
    let board = self::board(&single, &Fake::empty(), "ASRock", "X870E Nova WiFi").unwrap();
    board.set("board/nct5585d/fan1", 20).unwrap();
    assert_eq!(single.writes(), [(0x202, 0), (0x209, 51)]);
}

#[test]
fn repeats_every_percent_exactly() {
    let fake = banked(0xC562);
    let mut board = alone(&fake);
    for percent in 0..=100 {
        board.set("board/nct6779d/fan0", percent).unwrap();
        assert_eq!(board.read().fans[0].target, Some(percent));
    }
}

#[test]
fn drives_only_known_inputs() {
    let fake = paged(0xD592);
    fake.set_pair(0x150, 640);
    let board = msi(&fake, OWNER);
    let origin = Origin { mode: 0, command: 0 };
    let stranger = self::board(&fake, &Fake::empty(), "ASRock", "X870E Taichi").unwrap();
    let ite = ite(0, 0x8689);
    let other = alone(&ite);
    for (board, fan) in [
        (&board, "board/nct6687d/fan8"),
        (&board, "board/nct6687d/fan16"),
        (&board, "board/nct6687d/fan17"),
        (&board, "cpu/package"),
        (&board, ""),
        (&stranger, "board/nct6687d/fan0"),
        (&other, "board/it8689e/fan0"),
    ] {
        assert!(board.origin(fan).is_err() && board.set(fan, 50).is_err() && board.release(fan, origin).is_err(), "{fan}");
    }
    assert!(fake.writes().is_empty() && ite.writes().is_empty());
}

#[test]
fn notices_a_change_that_was_not_taken() {
    let origin = Origin { mode: 0, command: 0 };
    for (fake, name, mode, command) in [(paged(0xD592), OWNER, 0xA00, 0xA28), (guarded(), NEWER, 0xA00, 0xA28)] {
        let board = msi(&fake, name);
        let fan = &format!("board/{}/fan0", board.chips[0].chip.name());
        for (register, speed) in [(mode, 50), (command, 70)] {
            fake.state().deaf = [register].into();
            assert_eq!(board.set(fan, speed), Err(REFUSED.into()));
        }
        fake.state().deaf.clear();
        board.set(fan, 60).unwrap();
        fake.state().deaf = [mode].into();
        assert_eq!(board.release(fan, origin), Err(KEPT.into()));
        assert!(fake.is_tidy());
    }
    let fake = banked(0xD42B);
    fake.set(&[(0x102, 0x40)]);
    let board = alone(&fake);
    let fan = "board/nct6798d/fan0";
    for (register, speed) in [(0x102, 50), (0x109, 70)] {
        fake.state().deaf = [register].into();
        assert_eq!(board.set(fan, speed), Err(REFUSED.into()));
    }
    assert_eq!(board.release(fan, Origin { mode: 0x40, command: 0 }), Ok(()));
    fake.state().deaf = [0x102].into();
    assert_eq!(board.release(fan, Origin { mode: 0x10, command: 0 }), Err(KEPT.into()));
}

#[test]
fn takes_back_a_change_that_got_through_halfway() {
    for (fake, name, before) in [(paged(0xD592), OWNER, 0), (guarded(), NEWER, 0), (banked(0xD42B), "", 0x40)] {
        let board = msi(&fake, name);
        let fan = &format!("board/{}/fan0", board.chips[0].chip.name());
        let (mode, command) = if name.is_empty() { (0x102, 0x109) } else { (0xA00, 0xA28) };
        fake.set(&[(mode, before)]);
        fake.state().deaf = [command].into(); // tryb wchodzi, a polecenie nie
        assert_eq!(board.set(fan, 50), Err(REFUSED.into()));
        assert_eq!(fake.value(mode), before, "nie zostaje ręczne z przypadkową wartością");
        assert!(name.is_empty() || fake.is_tidy());
    }
}

#[test]
fn a_socket_comes_back_even_when_sleep_turned_measurements_off() {
    let fake = paged(0xD592);
    let board = msi(&fake, OWNER);
    let origin = board.origin(PUMP).unwrap();
    board.set(PUMP, 60).unwrap();
    fake.set(&[(0x180, 0x01)]);
    board.release(PUMP, origin).unwrap();
    assert_eq!((fake.value(0xA00), fake.value(0x180)), (0, 0x81));

    let fake = banked(0xD806);
    fake.set(&[(0x102, 0x40)]);
    let mut board = alone(&fake);
    let fan = "board/nct6701d/fan0";
    let origin = board.origin(fan).unwrap();
    board.set(fan, 60).unwrap();
    fake.state().config.insert((0, 0x28), 0x5F);
    board.release(fan, origin).unwrap();
    assert_eq!(fake.value(0x102), 0x40);
    fake.state().config.insert((0, 0x28), 0x5F);
    assert_eq!(board.read().fans[0].manual, Some(false));
}

#[test]
fn clears_a_request_someone_left_hanging() {
    let fake = guarded();
    let board = msi(&fake, NEWER);
    fake.set(&[(0xA01, 0x80)]);
    let fan = "board/nct6687dr/fan0";
    assert_eq!(board.set(fan, 60), Err(REFUSED.into()));
    board.set(fan, 60).unwrap();
}

#[test]
fn always_ends_a_change_it_has_started() {
    // Sterownik odmawia zapisu polecenia. Gniazdo nie może zostać ręczne z tym, co akurat w nim było.
    for (fake, name, finish) in [(paged(0xD592), OWNER, 0x40), (guarded(), NEWER, 0xC0)] {
        let board = msi(&fake, name);
        let fan = &format!("board/{}/fan1", board.chips[0].chip.name());
        fake.set(&[(0xA00, 0b100)]);
        fake.state().refused = [0xA29].into();
        assert_eq!(board.set(fan, 50), Err(REFUSED.into()));
        assert_eq!(fake.writes(), [(0xA01, 0x80), (0xA00, 0b110), (0xA00, 0b100), (0xA01, finish)]);
        assert!(fake.is_tidy());
        fake.state().refused = [0xA00].into();
        assert_eq!(board.set(fan, 50), Err(REFUSED.into()));
        assert_eq!(fake.writes(), [(0xA01, 0x80), (0xA01, finish)]);
        assert!(fake.is_tidy());
    }
    let fake = banked(0xD42B);
    fake.set(&[(0x102, 0x40)]);
    fake.state().refused = [0x109].into();
    assert_eq!(alone(&fake).set("board/nct6798d/fan0", 50), Err(REFUSED.into()));
    assert_eq!(fake.writes(), [(0x102, 0), (0x102, 0x40)]);
}

#[test]
fn does_not_believe_a_chip_that_went_silent() {
    // Milczący układ odpowiada samymi jedynkami, czyli tak, jakby przyjął tryb ręczny i 100%.
    let origin = Origin { mode: 0, command: 0 };
    let cases = [
        (paged(0xD592), OWNER, "board/nct6687d/fan0"),
        (guarded(), NEWER, "board/nct6687dr/fan0"),
        (banked(0xD42B), "", "board/nct6798d/fan0"),
        (banked(0xD806), "", "board/nct6701d/fan0"),
    ];
    for (fake, name, fan) in cases {
        let mut board = msi(&fake, name);
        for life in 1..=if name.is_empty() { 2 } else { 4 } {
            fake.state().life = Some(life);
            assert!(board.set(fan, 100).is_err(), "{fan} {life}");
            assert_eq!(board.origin(fan), Err(SILENT.into()));
            assert_eq!(board.set(fan, 100), Err(SILENT.into()));
            assert_eq!(board.release(fan, origin), Err(SILENT.into()));
            let silent = board.read();
            assert!(silent.fans[0].can && silent.fans[0].target.is_none() && silent.fans[0].manual.is_none());
            // Układ wraca do siebie, jak po zaniku zasilania.
            let mut state = fake.state();
            (state.dead, state.life, state.page, state.open_phase) = (false, None, 0xFF, false);
            state.values.extend([(0xA00, 0), (0xA01, 0), (0xCF8, 0), (0x102, 0x40)]);
        }
        board.set(fan, 100).unwrap();
    }
}

#[test]
fn changes_nothing_when_the_bus_is_taken() {
    let fake = paged(0xD592);
    let mut board = msi(&fake, OWNER);
    let name = lock_name();
    board.isa = Lock::open(&name).unwrap();
    let theirs = Lock::open(&name).unwrap();
    let held = theirs.take(LIMIT).unwrap();
    let origin = Origin { mode: 0, command: 0 };
    let board = thread::spawn(move || {
        let start = Instant::now();
        assert!(board.origin(PUMP).unwrap_err().contains("inny program"));
        assert!(board.set(PUMP, 50).unwrap_err().contains("inny program"));
        assert!(board.release(PUMP, origin).unwrap_err().contains("inny program"));
        assert!(start.elapsed() < LIMIT * 10);
        board
    })
    .join()
    .unwrap();
    assert_eq!(fake.writes(), []);
    drop(held);
    // Blokadę oddają też po błędzie, więc inny wątek może ją zająć.
    board.set(PUMP, 50).unwrap();
    fake.state().deaf = [0xA00].into();
    assert!(board.release(PUMP, origin).is_err());
    thread::spawn(move || assert!(theirs.take(LIMIT).is_some())).join().unwrap();
}

#[test]
fn takes_over_a_forgotten_page_before_a_change() {
    let fake = paged(0xD592);
    let board = msi(&fake, OWNER);
    fake.state().page = 0x04;
    let start = Instant::now();
    board.set(PUMP, 50).unwrap();
    assert!(start.elapsed() < Duration::from_millis(400), "{:?}", start.elapsed());
    assert!(fake.is_tidy());
}

#[test]
fn says_what_is_wrong_on_this_computer() {
    let junk = Modules { lpc_io: b"nic", amd_family_17: b"nic", intel_msr: b"nic" };
    let trouble = Board::open(junk).err().unwrap();
    println!("{trouble} ({:?}, {:?})", trouble, pawnio::version());
    if pawnio::version().is_none() {
        assert!(matches!(trouble, Trouble::NoDriver | Trouble::Old(None)));
    } else {
        assert!(!matches!(trouble, Trouble::Busy | Trouble::Unknown));
    }
    let maker = Maker::here();
    println!("{} / {}", maker.name, maker.board);
}
