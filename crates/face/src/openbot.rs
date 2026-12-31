//! OpenBot: agenci na pasku (`bar`), okienko z listą (`card`) i rozmową (`talk`), karteczki (`notice`), twarze (`faces`), życie
//! (`life`) i słowa (`words`). Okienko i Centrum biorą stąd to samo: `life::Crew::face` rysuje twarz dowolnej wielkości, a `words` mówi, co kto robi.

pub mod bar;
pub mod card;
pub mod faces;
pub mod life;
pub mod notice;
pub mod talk;
pub mod words;

pub use bar::{Act, Msg, Widget};

use serde::Deserialize;

/// Co widać z OpenBota: zdarzenie `openbot`, w Ruście `View` z `src/openbot.rs`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Bot {
    pub installed: bool,
    pub version: Option<String>,
    pub running: bool,
    pub scripts: bool,
    /// `None`: nie wiadomo.
    pub agents: Option<Vec<Agent>>,
    pub trouble: Option<Trouble>,
    /// Agenci są z serwera, więc `running` i `scripts` nic o nich nie mówią.
    pub server: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Agent {
    pub id: String,
    pub name: Option<String>,
    pub status: Option<Status>,
    /// Od kiedy pracuje, w sekundach od 1970 roku.
    pub since: Option<i64>,
    pub routines: Vec<Routine>,
    /// Ma działające zadania, ale nie wiadomo, kiedy ruszą.
    pub unsure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    NeedsPerson,
    Working,
    Queued,
    Ready,
    /// Właśnie skończył. Program tego nie mówi, tak ma się czuć twarz na karteczce.
    #[serde(skip)]
    Finished,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Routine {
    pub name: Option<String>,
    pub active: bool,
    pub next: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    NoNode,
    Closed,
    NotAllowed,
    Silent,
    Refused,
    Away,
    Unclear,
}

impl Bot {
    pub fn agents(&self) -> &[Agent] {
        self.agents.as_deref().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_program_says() {
        let bot: Bot = serde_json::from_str(r#"{ "installed": true, "version": "0.96.6", "running": true, "scripts": true, "trouble": "notAllowed", "server": false,
            "agents": [{ "id": "a", "name": null, "status": "needsPerson", "since": null, "unsure": false, "routines": [{ "name": "Raport", "active": true, "next": 1798000000 }] }] }"#).unwrap();
        let agent = &bot.agents()[0];
        assert_eq!((bot.trouble, agent.status, agent.routines[0].next), (Some(Trouble::NotAllowed), Some(Status::NeedsPerson), Some(1798000000)));
        assert!(serde_json::from_str::<Bot>(r#"{ "agents": null }"#).unwrap().agents().is_empty());
    }
}
