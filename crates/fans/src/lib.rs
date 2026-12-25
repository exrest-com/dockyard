//! Sterowanie wentylatorami.
//!
//! Obroty zmienia tylko administrator, a Dockyard działa bez jego praw. Dlatego robi to osobna usługa
//! Windows: ten sam program z argumentem `--fans`. Rusza, gdy Dockyard ją o to poprosi, i kończy się
//! razem z nim, a wentylatory wracają wtedy do ustawień fabrycznych.
//!
//! `engine` decyduje, `nvidia` rozmawia z kartą, `server` i `client` to dwa końce potoku, a `service`
//! zakłada i usuwa usługę.

mod client;
mod curve;
mod engine;
mod journal;
mod nvidia;
mod server;
mod service;

pub use client::{Client, Lost};
pub use curve::Curve;
pub use nvidia::Nvidia;
pub use service::{helper, install_elevated, is_installed, remove_elevated, start};

use serde::{Deserialize, Serialize};

/// Wersja usługi. Podnieś ją przy każdej zmianie tego, co robi albo mówi: zainstalowana usługa nie zmienia się
/// razem z programem i dopiero inny numer każe człowiekowi ją odświeżyć.
pub const VERSION: u32 = 1;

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
    /// Jakiś program: my albo inny.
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
}

/// Pytanie do usługi. Zawsze niesie wszystkie krzywe, więc zgubiona wiadomość niczego nie psuje.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub rules: Vec<Rule>,
}

impl Ask {
    /// Usługa ma prawa systemu, więc nie wierzy w nic, co przyszło potokiem.
    fn is_sound(&self) -> bool {
        let short = |text: &String| !text.is_empty() && text.len() <= 128;
        self.rules.len() <= 32
            && self.rules.iter().all(|rule| {
                rule.curve.is_sound() && short(&rule.fan) && (1..=8).contains(&rule.sensors.len()) && rule.sensors.iter().all(short)
            })
    }
}
