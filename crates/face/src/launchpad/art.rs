//! Duże ikony, ich miękkie cienie i napisy z cieniem, bo leżą wprost na tapecie.

use crate::find::icons::first;
use canvas::{
    color::{black, white},
    geom::pt,
    gfx::{Cmd, Picture},
    node::{blank, draw, picture, stack, text, Node},
    stage::Cx,
    text::{Text, Type},
};
use std::collections::{HashMap, HashSet};

/// Obrazek z programu.
enum Art {
    Asked,
    Here { picture: Picture, shade: Option<(u32, Picture)> },
    /// Ile razy się nie udało i od kiedy.
    Lost(usize, f64),
}

/// Po takim czasie pytamy o nieudaną ikonę jeszcze raz.
const AGAIN: [f64; 2] = [700.0, 3000.0];

#[derive(Default)]
pub struct Arts(HashMap<String, Art>);

impl Arts {
    pub fn put(&mut self, target: String, picture: Option<Picture>, now: f64) {
        let tries = match self.0.get(&target) {
            Some(Art::Lost(tries, _)) => *tries,
            _ => 0,
        };
        self.0.insert(target, picture.map_or(Art::Lost(tries, now), |picture| Art::Here { picture, shade: None }));
    }

    /// Schowane okno trzyma tylko te, które zobaczy się zaraz po otwarciu. O nieudane wolno zapytać od początku.
    pub fn keep(&mut self, near: &HashSet<&str>) {
        self.0.retain(|target, art| near.contains(target.as_str()) && !matches!(art, Art::Lost(..)));
    }

    /// Ikona albo litera, zanim obrazek nadejdzie. `ask` dostaje program, o którego ikonę trzeba poprosić; bez niego nikt nie pyta.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, target: &str, name: &str, side: f32, shaded: bool, ask: Option<&dyn Fn(String)>) -> Node<M> {
        match self.0.get_mut(target) {
            Some(Art::Here { picture: image, shade }) => {
                let image = picture(image.clone(), side, side);
                if !shaded {
                    return image;
                }
                let px = (side * cx.scale).round() as u32;
                if shade.as_ref().is_none_or(|(was, _)| *was != px) {
                    if let Some(Art::Here { picture, shade }) = self.0.get_mut(target) {
                        *shade = Some((px, soft(picture, side)));
                    }
                }
                let Some(Art::Here { shade: Some((_, shade)), .. }) = self.0.get(target) else { return image };
                let wide = side * shade.w as f32 / SMALL as f32;
                let away = (side - wide) / 2.0;
                return blank().size(side, side).kids([picture(shade.clone(), wide, wide).at(away, away + 5.0), image.at(0.0, 0.0)]);
            }
            Some(Art::Lost(tries, since)) => {
                if let (Some(wait), Some(ask)) = (AGAIN.get(*tries), ask) {
                    let left = *since + wait - cx.now;
                    if left > 0.0 {
                        cx.later(left);
                    } else {
                        (*tries, *since) = (*tries + 1, f64::INFINITY);
                        ask(target.into());
                    }
                }
            }
            Some(Art::Asked) => {}
            None => {
                if let Some(ask) = ask {
                    self.0.insert(target.into(), Art::Asked);
                    ask(target.into());
                }
            }
        }
        stack([text(first(name)).font(side * 0.42, 600)]).size(side, side).round(side * 0.25).fill(super::PLATE)
    }
}

/// Bok zmniejszonej ikony, z której powstaje cień: jest tak rozmyty, że więcej punktów nic by nie dało.
const SMALL: usize = 32;

/// `drop-shadow(0 5px 8px rgb(0 0 0 / 28%))`: rozmyty kształt ikony o boku `side`.
fn soft(picture: &Picture, side: f32) -> Picture {
    let spread = 8.0 * SMALL as f32 / side;
    let far = (spread * 2.5).ceil() as usize;
    let whole = SMALL + 2 * far;
    let (w, h) = (picture.w as usize, picture.h as usize);
    let mut ink = vec![0.0f32; whole * whole];
    for y in 0..SMALL {
        for x in 0..SMALL {
            let (x0, x1) = (x * w / SMALL, ((x + 1) * w / SMALL).max(x * w / SMALL + 1).min(w));
            let (y0, y1) = (y * h / SMALL, ((y + 1) * h / SMALL).max(y * h / SMALL + 1).min(h));
            let sum: u32 = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (y * w + x) * 4 + 3)).map(|at| picture.data[at] as u32).sum();
            ink[(y + far) * whole + x + far] = sum as f32 / (((x1 - x0) * (y1 - y0)).max(1) as f32 * 255.0);
        }
    }
    let bell: Vec<f32> = (0..=2 * far).map(|i| (-((i as f32 - far as f32) / spread).powi(2) / 2.0).exp()).collect();
    let sum: f32 = bell.iter().sum();
    for (near, step) in [(1, whole), (whole, 1)] {
        let old = ink.clone();
        for line in 0..whole {
            for i in 0..whole {
                let from = i.saturating_sub(far);
                ink[line * step + i * near] = (from..(i + far + 1).min(whole)).map(|j| old[line * step + j * near] * bell[j + far - i]).sum::<f32>() / sum;
            }
        }
    }
    Picture::new(whole as u32, whole as u32, ink.iter().flat_map(|a| [0, 0, 0, (a * 0.28 * 255.0).round() as u8]).collect())
}

/// `text-shadow: 0 1px 3px rgb(0 0 0 / 50%)` pod napisem: ten sam napis kilka razy, za każdym razem słabo i trochę obok.
pub fn shadow<M: 'static>(cx: &Cx, words: &str, look: Type, w: f32) -> Node<M> {
    const SPOTS: [(f32, f32, f32); 13] = [
        (0.0, 0.0, 0.13), (1.6, 0.0, 0.095), (0.8, 1.4, 0.095), (-0.8, 1.4, 0.095), (-1.6, 0.0, 0.095), (-0.8, -1.4, 0.095), (0.8, -1.4, 0.095), (2.6, 1.5, 0.05), (0.0, 3.0, 0.05), (-2.6, 1.5, 0.05), (-2.6, -1.5, 0.05),
        (0.0, -3.0, 0.05), (2.6, -1.5, 0.05),
    ];
    let block = cx.words().block(&Text { words: words.into(), look, ..Text::default() }, Some(w));
    draw(w, look.height(), move |r, _| SPOTS.iter().map(|(x, y, k)| Cmd::Text(block.clone(), pt(r.x + x, r.y + 1.0 + y), black(0.5 * k))).collect())
}

pub fn label<M: 'static>(cx: &Cx, words: &str, look: Type, w: f32) -> Node<M> {
    blank().size(w, look.height()).kids([shadow(cx, words, look, w).at(0.0, 0.0), text(words).typed(look).ink(white(1.0)).at(0.0, 0.0).w(w)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_follows_the_shape_of_the_icon() {
        // Koło, a nie kwadrat: w rogu cienia prawie nie ma.
        let side = 64i32;
        let data = (0..side * side).flat_map(|i| { let (x, y) = ((i % side - 32) as f32, (i / side - 32) as f32); [0, 0, 0, if x.hypot(y) < 32.0 { 255 } else { 0 }] }).collect();
        let shade = soft(&Picture::new(64, 64, data), 128.0);
        let at = |x: usize, y: usize| shade.data[(y * shade.w as usize + x) * 4 + 3];
        let (far, middle) = ((shade.w as usize - SMALL) / 2, shade.w as usize / 2);
        assert!(at(middle, middle) > 60 && at(far, far) < 12 && at(0, middle) < 4, "{} {} {}", at(middle, middle), at(far, far), at(0, middle));
        assert!(at(far, middle).abs_diff(at(middle, far)) <= 1);
    }
}
