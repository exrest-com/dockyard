//! Twarze agentów OpenBota. OpenBot nie mówi, jak wyglądają u niego, więc rysujemy własne: kształt, kolor i oczy wynikają z numeru
//! agenta, dlatego ten sam agent wygląda wszędzie i zawsze tak samo. Człowiek może wkleić obrazek agenta albo wskazać folder
//! z obrazkami i wtedy widać obrazek (`src/openbot/faces.rs`).
//!
//! Obrazki przychodzą z programu jako adresy `data:`. `Album::read` rozpakowuje je i pomniejsza do `MOST` pikseli; może to robić dowolny
//! wątek. Gotowy album kładzie się raz, w wątku okien, przez `show`, i biorą z niego wszystkie okna. Pamięć trzyma tylko obecny album:
//! ten sam obrazek jest w nim jeden raz, a przy następnym odczycie nic, co już było, nie rozpakowuje się od nowa.

use canvas::{
    color::{rgb, Color},
    gfx::Picture,
};
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

/// Największa twarz ma 44 punkty, więc wystarcza to także na ekranie z podwójną skalą.
const MOST: u32 = 96;

macro_rules! drawn {
    ($($inside:literal),* $(,)?) => { [$(concat!(r#"<svg viewBox="0 0 24 24">"#, $inside, "</svg>")),*] };
}
const BODIES: [&str; 6] = drawn![
    r#"<circle cx="12" cy="12" r="10"/>"#,
    r#"<rect x="2.5" y="2.5" width="19" height="19" rx="6.5"/>"#,
    r#"<path d="M2.500 12a9.500 9.500 0 0 1 19 0v6.500a3 3 0 0 1-3 3h-13a3 3 0 0 1-3-3z"/>"#,
    r#"<path d="M10 3.200a4 4 0 0 1 4 0l5 2.900a4 4 0 0 1 2 3.500v4.800a4 4 0 0 1-2 3.500l-5 2.900a4 4 0 0 1-4 0l-5-2.900a4 4 0 0 1-2-3.500V9.600a4 4 0 0 1 2-3.500z"/>"#,
    r#"<rect x="1.500" y="4.500" width="21" height="15" rx="7.500"/>"#,
    r#"<path d="M9.200 3.200a4 4 0 0 1 5.600 0l6 6a4 4 0 0 1 0 5.600l-6 6a4 4 0 0 1-5.600 0l-6-6a4 4 0 0 1 0-5.600z"/>"#,
];
const EYES: [&str; 4] = drawn![
    r#"<path d="M9 10.600v2.800M15 10.600v2.800"/>"#,
    r#"<path d="M9 12h.01M15 12h.01"/>"#,
    r#"<path d="M7.900 12.800q1.100-2 2.200 0M13.900 12.800q1.100-2 2.200 0"/>"#,
    r#"<path d="M8.200 12h1.600M14.200 12h1.600"/>"#,
];
const COLORS: [u32; 8] = [0x6ea8fe, 0x4fc7b4, 0xb08cf0, 0xef8fb7, 0x7ccf7a, 0x5cc3e8, 0x8f97f5, 0xd29be0];

/// Numer w liście z numeru agenta. `salt` sprawia, że kształt, kolor i oczy nie idą w parze.
fn pick(count: usize, id: &str, salt: u64) -> usize {
    id.chars().fold(salt, |sum, letter| (sum * 31 + letter as u64) % 1_000_003) as usize % count
}

/// Własny rysunek agenta: ciało, oczy i kolor.
pub fn drawn(id: &str) -> (&'static str, &'static str, Color) {
    (BODIES[pick(BODIES.len(), id, 7)], EYES[pick(EYES.len(), id, 101)], rgb(COLORS[pick(COLORS.len(), id, 53)]))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mood {
    #[default]
    Usual,
    Working,
    Waiting,
    Happy,
}

const MOODS: [(Mood, &str); 4] = [(Mood::Usual, "usual"), (Mood::Working, "working"), (Mood::Waiting, "waiting"), (Mood::Happy, "happy")];

/// Obrazek agenta.
#[derive(Clone, PartialEq, Debug)]
pub enum Look {
    Plain(Picture),
    /// Oczy osobno, więc postać mruga i patrzy. `at` to ich środek w częściach obrazka; powieki zamykają się do niego.
    Living { body: Picture, eyes: Vec<(Mood, Picture)>, at: (f32, f32) },
}

impl Look {
    /// Mina, a gdy ktoś jej nie narysował, zwykłe oczy.
    pub fn eyes(&self, mood: Mood) -> Option<&Picture> {
        let Look::Living { eyes, .. } = self else { return None };
        let of = |mood| eyes.iter().find(|(one, _)| *one == mood).map(|(_, picture)| picture);
        of(mood).or_else(|| of(Mood::Usual))
    }
}

/// Obrazki wszystkich agentów, według numeru.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Album {
    looks: HashMap<String, Look>,
    images: HashMap<u64, Picture>,
}

impl Album {
    /// Czyta odpowiedź polecenia `openbot_faces`. Zepsuty wpis nie zabiera ze sobą pozostałych.
    pub fn read(&self, from: &Value) -> Album {
        let mut new = Album::default();
        for (id, look) in from.as_object().into_iter().flatten() {
            if let Some(look) = new.look(look, self) {
                new.looks.insert(id.clone(), look);
            }
        }
        new
    }

    fn look(&mut self, from: &Value, before: &Album) -> Option<Look> {
        if from.is_string() {
            return self.image(from, before).map(Look::Plain);
        }
        let body = self.image(&from["body"], before)?;
        let eyes: Vec<_> = MOODS.iter().filter_map(|(mood, name)| Some((*mood, self.image(&from["eyes"][name], before)?))).collect();
        let at = |i: usize| from["at"][i].as_f64().map_or(0.5, |part| part.clamp(0.0, 100.0) as f32 / 100.0);
        let whole = eyes.first().is_some_and(|(mood, _)| *mood == Mood::Usual);
        Some(if whole { Look::Living { body, eyes, at: (at(0), at(1)) } } else { Look::Plain(body) })
    }

    fn image(&mut self, from: &Value, before: &Album) -> Option<Picture> {
        let address = from.as_str()?;
        let mark = canvas::hash(address.as_bytes());
        let known = self.images.get(&mark).or_else(|| before.images.get(&mark)).cloned();
        let picture = known.or_else(|| Picture::decode(&unpack(address.strip_prefix("data:image/")?.split_once(";base64,")?.1)?, MOST))?;
        self.images.insert(mark, picture.clone());
        Some(picture)
    }

    pub fn get(&self, id: &str) -> Option<&Look> {
        self.looks.get(id)
    }
}

/// Base64 z adresu `data:`.
pub(crate) fn unpack(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut have) = (Vec::with_capacity(text.len() / 4 * 3), 0u32, 0);
    for letter in text.trim_end_matches('=').bytes() {
        let six = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, have) = (bits << 6 | six as u32, have + 6);
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}

thread_local! {
    static NOW: RefCell<Arc<Album>> = RefCell::default();
}

/// Obecne obrazki; tylko w wątku okien.
pub fn now() -> Arc<Album> {
    NOW.with_borrow(Arc::clone)
}

/// Kładzie nowe obrazki. Okna, które je pokazują, trzeba potem narysować (`Cx::redraw`).
pub fn show(album: Album) {
    NOW.set(Arc::new(album));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pack(bytes: &[u8]) -> String {
        const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        bytes.chunks(3).flat_map(|three| {
            let bits = three.iter().enumerate().fold(0u32, |sum, (i, byte)| sum | (*byte as u32) << (16 - 8 * i));
            (0..4).map(move |i| if i <= three.len() { LETTERS[(bits >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        }).collect()
    }
    fn image(side: u32, shade: u8) -> String {
        format!("data:image/png;base64,{}", pack(&Picture::new(side, side, vec![shade; (side * side * 4) as usize]).png()))
    }

    #[test]
    fn letters_turn_back_into_bytes() {
        assert_eq!((unpack("TQ=="), unpack("TWE="), unpack("TWFu"), unpack("T!")), (Some(b"M".to_vec()), Some(b"Ma".to_vec()), Some(b"Man".to_vec()), None));
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(unpack(&pack(&all)), Some(all));
    }

    #[test]
    fn an_agent_always_looks_the_same() {
        // Policzone przez poprzednią wersję.
        let seen = ["id-Ada", "id-Bruno", "id-Celina", "żółw 🐢"].map(|id| (pick(6, id, 7), pick(4, id, 101), pick(8, id, 53)));
        assert_eq!(seen, OLD);
    }
    const OLD: [(usize, usize, usize); 4] = [(3, 2, 6), (1, 0, 1), (0, 1, 1), (2, 1, 1)];

    #[test]
    fn pictures_are_read_once_and_kept_small() {
        let (big, eyes, glad) = (image(300, 255), image(20, 90), image(20, 200));
        let from = json!({ "a": big, "b": big, "c": { "body": big, "eyes": { "usual": eyes, "happy": glad, "sad": eyes }, "at": [50, 40] }, "d": 7, "e": "https://example.org/a.png", "f": { "body": big, "eyes": {}, "at": [1, 1] } });
        let first = Album::default().read(&from);
        assert_eq!((first.looks.len(), first.images.len()), (4, 3), "zepsute znikają, a powtórzone są raz");
        let Some(Look::Plain(a)) = first.get("a") else { panic!() };
        assert_eq!((a.w, first.get("a") == first.get("b")), (MOST, true));
        let c = first.get("c").unwrap();
        assert!(matches!(c, Look::Living { at: (0.5, 0.4), .. }) && c.eyes(Mood::Happy) != c.eyes(Mood::Usual) && c.eyes(Mood::Working) == c.eyes(Mood::Usual));
        assert_eq!(first.read(&from), first, "drugi raz nic się nie rozpakowuje");
        assert!(first.read(&json!({ "a": eyes })).images.len() == 1, "stare odchodzą");
    }
}
