//! Wycina postać ze zrzutu ekranu: jednolite tło dookoła znika, a reszta trafia na mały kwadrat.
//! Korzystają z tego twarze agentów OpenBota i znak asystenta.

use canvas::gfx::Picture;

pub const SIDE: u32 = 96;
/// Większy zrzut zmniejszamy przed liczeniem.
pub const WORK: u32 = 480;
/// Tyle może różnić się kolor, który uchodzi jeszcze za tło.
const SAME: f32 = 26.0;
/// Piksel przy krawędzi o takiej różnicy jest już w całości postacią.
const SOFT: f32 = 80.0;
/// Zdjęcie ma rogi zaokrąglone tak jak pozostałe twarze.
const BEND: f32 = 0.3;

/// Ramka postaci w pikselach.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// Zdejmuje tło w miejscu; `data` jest przemnożone przez przezroczystość. `None`, gdy tło nie jest jednolite.
fn clear(data: &mut [u8], w: usize, h: usize) -> Option<Frame> {
    let at = |x: usize, y: usize| (y * w + x) * 4;
    let corners = [at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
    if !corners.iter().all(|i| data[i + 3] < 12) {
        let back = [0, 1, 2].map(|c| corners.iter().map(|i| data[i + c] as f32).sum::<f32>() / 4.0);
        let far = |data: &[u8], i: usize| if data[i + 3] < 12 { 0.0 } else { (0..3).map(|c| (data[i + c] as f32 - back[c]).abs()).fold(0.0, f32::max) };
        if corners.iter().any(|i| data[i + 3] < 250 || far(data, *i) > SAME) {
            return None;
        }
        let mut gone = vec![false; w * h];
        let mut queue: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
        while let Some(spot) = queue.pop() {
            if gone[spot] {
                continue;
            }
            let away = far(data, spot * 4);
            gone[spot] = true;
            if away > SAME {
                // Krawędź postaci: tym mniej przezroczysta, im mniej w niej tła.
                let part = away.min(SOFT) / SOFT;
                data[spot * 4..spot * 4 + 4].iter_mut().for_each(|c| *c = (*c as f32 * part).round() as u8);
                continue;
            }
            data[spot * 4..spot * 4 + 4].fill(0);
            let (x, y) = (spot % w, spot / w);
            queue.extend([(x > 0).then(|| spot - 1), (x + 1 < w).then(|| spot + 1), (y > 0).then(|| spot - w), (y + 1 < h).then(|| spot + w)].into_iter().flatten());
        }
    }
    let (mut left, mut top, mut right, mut low) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if data[at(x, y) + 3] >= 40 {
                (left, top, right, low) = (left.min(x), top.min(y), right.max(x), low.max(y));
            }
        }
    }
    (left + 6 <= right + 1 && top + 6 <= low + 1).then(|| Frame { x: left, y: top, w: right - left + 1, h: low - top + 1 })
}

/// Fragment obrazka na przezroczystym kwadracie, cały i na środku. Każdy piksel to średnia miejsca, z którego pochodzi.
fn fit(data: &[u8], w: usize, from: Frame) -> Vec<u8> {
    let side = SIDE as f32;
    let k = from.w.max(from.h) as f32 / side;
    let (dx, dy) = ((side - from.w as f32 / k) / 2.0, (side - from.h as f32 / k) / 2.0);
    let mut out = vec![0; (SIDE * SIDE * 4) as usize];
    // Powiększany ma gładkie przejścia, a pomniejszany żadnego piksela nie gubi.
    let reach = k.max(1.0) / 2.0;
    for y in 0..SIDE as usize {
        for x in 0..SIDE as usize {
            let (cx, cy) = ((x as f32 + 0.5 - dx) * k, (y as f32 + 0.5 - dy) * k);
            if cx < 0.0 || cy < 0.0 || cx >= from.w as f32 || cy >= from.h as f32 {
                continue;
            }
            let (mut sum, mut all) = ([0.0f32; 4], 0.0);
            let span = |c: f32| ((c - reach - 0.5).floor() as i64, (c + reach + 0.5).ceil() as i64);
            for sy in span(cy).0..span(cy).1 {
                for sx in span(cx).0..span(cx).1 {
                    let near = |s: i64, c: f32| (reach + 0.5 - (s as f32 + 0.5 - c).abs()).clamp(0.0, 1.0);
                    let much = near(sx, cx) * near(sy, cy);
                    if much > 0.0 {
                        // Za brzegiem powtarza się skrajny piksel, żeby krawędź nie ciemniała.
                        let inside = |s: i64, most: usize| s.clamp(0, most as i64 - 1) as usize;
                        let i = ((from.y + inside(sy, from.h)) * w + from.x + inside(sx, from.w)) * 4;
                        all += much;
                        (0..4).for_each(|c| sum[c] += data[i + c] as f32 * much);
                    }
                }
            }
            if all > 0.0 {
                let i = (y * SIDE as usize + x) * 4;
                (0..4).for_each(|c| out[i + c] = (sum[c] / all).round() as u8);
            }
        }
    }
    out
}

/// Postać bez tła na kwadracie o boku `SIDE`. Zdjęcie, w którym tła nie widać, zostaje przycięte do środka i zaokrąglone.
pub fn cut(from: &Picture) -> Picture {
    let (w, h) = (from.w as usize, from.h as usize);
    let mut data = from.data.to_vec();
    let square = match clear(&mut data, w, h) {
        Some(frame) => fit(&data, w, frame),
        None => {
            let side = w.min(h);
            let mut out = fit(&from.data, w, Frame { x: (w - side) / 2, y: (h - side) / 2, w: side, h: side });
            let (side, bend) = (SIDE as f32, SIDE as f32 * BEND);
            for (i, p) in out.chunks_exact_mut(4).enumerate() {
                let (x, y) = ((i as u32 % SIDE) as f32 + 0.5, (i as u32 / SIDE) as f32 + 0.5);
                let past = |c: f32| (bend - c).max(c - (side - bend)).max(0.0);
                let part = (bend + 0.5 - past(x).hypot(past(y))).clamp(0.0, 1.0);
                p.iter_mut().for_each(|c| *c = (*c as f32 * part).round() as u8);
            }
            out
        }
    };
    Picture::new(SIDE, SIDE, square)
}

/// Obrazek jako adres `data:`, bo takiego chcą polecenia programu.
pub fn address(picture: &Picture) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("data:image/png;base64,");
    for three in picture.png().chunks(3) {
        let bits = three.iter().enumerate().fold(0u32, |sum, (i, byte)| sum | (*byte as u32) << (16 - 8 * i));
        out.extend((0..4).map(|i| if i <= three.len() { LETTERS[(bits >> (18 - 6 * i) & 63) as usize] as char } else { '=' }));
    }
    out
}

/// Czyta plik i wycina z niego postać. To potrwa, więc nie na wątku okien.
pub fn read(bytes: &[u8]) -> Option<Picture> {
    let head = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let drawn = head.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'<');
    let whole = if drawn { canvas::gfx::Gfx::new().ok()?.vector(bytes, WORK) } else { Picture::decode(bytes, WORK) }?;
    Some(cut(&whole))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kwadrat w kolorze `ink` na tle `back`, BGRA.
    fn scene(back: [u8; 4], ink: [u8; 4]) -> Picture {
        let data = (0..100 * 60).flat_map(|i| if (30..70).contains(&(i % 100)) && (10..50).contains(&(i / 100)) { ink } else { back }).collect();
        Picture::new(100, 60, data)
    }
    fn pixel(p: &Picture, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * p.w + x) * 4) as usize;
        p.data[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn a_plain_background_goes_away_and_the_figure_fills_the_square() {
        let cut = cut(&scene([240, 240, 240, 255], [200, 40, 20, 255]));
        assert_eq!((cut.w, cut.h), (SIDE, SIDE));
        assert_eq!(pixel(&cut, 48, 48), [200, 40, 20, 255]);
        assert_eq!(pixel(&cut, 3, 48), [200, 40, 20, 255], "postać sięga brzegu");
        let clear = super::cut(&scene([0; 4], [200, 40, 20, 255]));
        assert_eq!(pixel(&clear, 48, 48), [200, 40, 20, 255]);
    }

    #[test]
    fn a_photo_is_cropped_to_its_middle_with_round_corners() {
        let data = (0..100 * 60u32).flat_map(|i| [(i % 100 * 2) as u8, (i / 100 * 4) as u8, 90, 255]).collect();
        let cut = cut(&Picture::new(100, 60, data));
        assert_eq!(pixel(&cut, 0, 0)[3], 0);
        assert_eq!(pixel(&cut, 48, 48)[3], 255);
        assert!(pixel(&cut, 0, 48)[0].abs_diff(40) < 4, "z lewej ucięte 20 pikseli");
    }

    #[test]
    fn a_picture_comes_back_from_its_address() {
        let from = cut(&scene([240, 240, 240, 255], [200, 40, 20, 255]));
        let album = crate::openbot::faces::Album::default().read(&serde_json::json!({ "a": address(&from) }));
        assert!(matches!(album.get("a"), Some(crate::openbot::faces::Look::Plain(back)) if *back.data == *from.data));
    }
}
