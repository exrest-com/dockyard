//! Okna, które Dockyard rysuje sam. Widok to funkcja ze stanu i czasu na drzewo elementów (`node`), układ przypomina flexbox
//! (`layout`), a z drzewa powstaje lista poleceń rysowania podzielona na warstwy (`scene`). Rysuje je Direct2D (`gfx`), składa
//! DirectComposition (`host`), a w próbach te same polecenia trafiają na obrazek (`rig`).
//!
//! Nic tu nie chodzi samo: klatki są tylko wtedy, gdy coś się rusza, a maluje się tylko warstwę, która się zmieniła.

pub mod color;
pub mod curve;
mod drop;
pub mod field;
pub mod geom;
pub mod gfx;
pub mod host;
pub mod clip;
mod ime;
pub mod layout;
pub mod motion;
pub mod node;
pub mod scene;
pub mod stage;
pub mod svg;
pub mod text;
mod uia;
pub mod wall;

/// FNV-1a. Do rozpoznawania napisów i rysunków, nie do bezpieczeństwa.
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

pub fn mix(parts: &[u64]) -> u64 {
    parts.iter().fold(0x9e3779b97f4a7c15, |h, p| {
        let x = (h ^ p).wrapping_mul(0xff51afd7ed558ccd);
        x ^ x >> 32
    })
}
