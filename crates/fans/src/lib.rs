//! Sterowanie wentylatorami.
//!
//! Obroty zmienia tylko administrator, a Dockyard działa bez jego praw. Dlatego robi to osobna usługa
//! Windows: ten sam program z argumentem `--fans`. Rusza, gdy Dockyard ją o to poprosi, i kończy się
//! razem z nim, a wentylatory wracają wtedy do ustawień fabrycznych.
//!
//! `engine` decyduje, `nvidia` rozmawia z kartą, `server` i `client` to dwa końce potoku, a `service`
//! zakłada i usuwa usługę. `machine` zajmuje się płytą główną i procesorem.

mod client;
mod curve;
mod engine;
mod journal;
mod lazy;
mod machine;
mod nvidia;
mod server;
mod service;

pub use board;
pub use client::{Client, Lost};
pub use curve::Curve;
pub use machine::{Machine, Socket, CPU, PUMP};
pub use nvidia::Nvidia;
pub use service::{helper, holds_sockets, install_elevated, is_installed, remove_elevated, start};

use serde::{Deserialize, Serialize};

/// Wersja usługi. Podnieś ją przy każdej zmianie tego, co robi albo mówi: zainstalowana usługa nie zmienia się
/// razem z programem i dopiero inny numer każe człowiekowi ją odświeżyć.
pub const VERSION: u32 = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    /// °C; puste, gdy czujnik nie odpowiada.
    pub heat: Option<u8>,
    /// Od tylu stopni wentylatory tego urządzenia idą na całość, bez względu na krzywą.
    pub hot: u8,
}

/// Kto trzyma wentylator, według samego sprzętu.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hands {
    /// Fabryczny automat.
    Auto,
    /// Jakiś program, my albo inny, a na niektórych płytach także BIOS, który tak je zostawił.
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fan {
    pub id: String,
    pub name: String,
    pub device: String,
    pub pump: bool,
    /// Najniższe i najwyższe obroty, jakie da się ustawić, w procentach.
    pub min: u8,
    pub max: u8,
    /// Poniżej `min` wolno oddać wentylator automatowi. Pompka nigdy tego nie robi.
    pub rest: bool,
    /// Czujnik urządzenia, które ten wentylator chłodzi.
    pub own: Option<String>,
    pub speed: Option<u8>,
    pub rpm: Option<u32>,
    pub hands: Option<Hands>,
    /// Obroty, o które ktoś ostatnio poprosił sprzęt.
    pub target: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
}

/// Urządzenie, które ma czujniki i wentylatory.
pub trait Source {
    fn read(&mut self) -> Reading;
    fn set(&mut self, fan: &str, speed: u8) -> Result<(), String>;
    /// Oddaje wentylator automatowi i upewnia się, że ten go wziął.
    fn release(&mut self, fan: &str) -> Result<(), String>;
    /// Oddaje wentylator innemu programowi, z obrotami, które on ustawił.
    fn restore(&mut self, fan: &str, speed: u8) -> Result<(), String> {
        self.set(fan, speed)
    }
    /// Czy odczyt na pewno powtarza ustawione obroty. Inne znaczą wtedy, że ktoś je zmienił.
    fn echoes(&self) -> bool {
        false
    }
    /// Czy ręczny wentylator, którego nie trzymamy, trzyma inny program. `false` znaczy, że nikt go nie pilnuje
    /// i można go wziąć, a puste, że jeszcze nie wiadomo.
    fn stranger(&self, _fan: &str) -> Option<bool> {
        Some(true)
    }
    /// Nikt tego urządzenia teraz nie potrzebuje, więc można je zamknąć. Następny odczyt otworzy je znowu.
    fn rest(&mut self) {}
    /// Czemu nie ma odczytu.
    fn trouble(&self) -> Option<String> {
        None
    }
}

/// Czego chce człowiek od jednego wentylatora.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub fan: String,
    pub curve: Curve,
    /// Liczy się najcieplejszy z tych czujników.
    pub sensors: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driven {
    Curve,
    /// Krzywa jest poniżej tego, co da się ustawić, więc rządzi automat.
    Auto,
    /// Za gorąco albo nie ma odczytu.
    Full,
    /// Steruje inny program i nie wchodzimy mu w drogę.
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    #[serde(flatten)]
    pub fan: Fan,
    pub driven: Option<Driven>,
    /// Ile obrotów daje krzywa.
    pub wish: Option<u8>,
}

/// Odpowiedź usługi.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Shown>,
    pub trouble: Option<String>,
    /// Płyta główna i procesor; puste, gdy nikt o nie nie prosi.
    pub machine: Option<Machine>,
}

/// Pytanie do usługi. Zawsze niesie wszystko, więc zgubiona wiadomość niczego nie psuje.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)] // program z innej wersji też ma dostać odpowiedź, bo jest w niej numer
pub struct Ask {
    /// Czy sterować kartą graficzną.
    pub card: bool,
    /// Czy czytać płytę główną i procesor. Bez tego sterownik PawnIO jest zamknięty.
    pub machine: bool,
    /// Wentylatory karty.
    pub rules: Vec<Rule>,
    /// Gniazda płyty. Tych, których tu nie ma, nie ruszamy.
    pub sockets: Vec<Rule>,
    /// Działa inny program od wentylatorów, więc ręczne gniazda są jego.
    pub rival: bool,
}

impl Ask {
    /// Usługa ma prawa systemu, więc nie wierzy w nic, co przyszło potokiem.
    fn is_sound(&self) -> bool {
        let short = |text: &String| !text.is_empty() && text.len() <= 128;
        let sound = |rule: &Rule| {
            rule.curve.is_sound() && short(&rule.fan) && (1..=8).contains(&rule.sensors.len()) && rule.sensors.iter().all(short)
        };
        (self.card || self.rules.is_empty())
            && (self.machine || self.sockets.is_empty())
            && [&self.rules, &self.sockets].iter().all(|rules| rules.len() <= 32 && rules.iter().all(sound))
    }
}
