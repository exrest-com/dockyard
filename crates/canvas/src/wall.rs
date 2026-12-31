//! Szkło: pomniejszona i rozmyta tapeta, którą każde okno kładzie pod sobą w tym samym miejscu, co pulpit.

use crate::{geom::Size, gfx::Picture};

const WIDTH: usize = 480;
const SPREAD: f32 = 9.0; // odchylenie rozmycia, w pikselach pomniejszonej tapety
const SATURATE: f32 = 1.35;
const DIM: f32 = 0.94;

/// Rozmyta tapeta jednego monitora i jego rozmiar w pikselach logicznych.
#[derive(Clone, PartialEq, Debug)]
pub struct Wall {
    pub picture: Picture,
    pub screen: Size,
}

/// `stretch`: tapeta jest rozciągnięta, a nie przycięta do proporcji monitora.
pub fn blurred(wall: &Picture, screen: Size, stretch: bool) -> Wall {
    Wall { picture: soft(wall, screen, stretch, (SPREAD, SATURATE, DIM)), screen }
}

/// Obrazek o szerokości 480 pikseli i proporcjach `screen`, rozmyty o `spread` jego pikseli, z nasyceniem i jasnością jak w filtrach
/// z CSS. Przydaje się, gdy szkło ma leżeć na czymś innym niż pulpit.
pub fn soft(wall: &Picture, screen: Size, stretch: bool, (spread, saturate, dim): (f32, f32, f32)) -> Picture {
    let (w, h) = (WIDTH, (WIDTH as f32 * screen.h / screen.w).round().max(1.0) as usize);
    // Zapas za krawędzią, bo rozmycie rozjaśniłoby brzegi.
    let (far_w, far_h) = (w as f32 + 40.0, h as f32 + 40.0);
    let fill = (far_w / wall.w as f32).max(far_h / wall.h as f32);
    let (dw, dh) = if stretch { (far_w, far_h) } else { (wall.w as f32 * fill, wall.h as f32 * fill) };
    let (left, top) = ((w as f32 - dw) / 2.0, (h as f32 - dh) / 2.0);

    let pad = 20usize;
    let (bw, bh) = (w + 2 * pad, h + 2 * pad);
    let mut rows = vec![[0f32; 3]; bw * bh];
    let take = |x: i64, y: i64| {
        let (x, y) = (x.clamp(0, wall.w as i64 - 1) as usize, y.clamp(0, wall.h as i64 - 1) as usize);
        let p = &wall.data[(y * wall.w as usize + x) * 4..][..3];
        [p[2] as f32, p[1] as f32, p[0] as f32]
    };
    for y in 0..bh {
        for x in 0..bw {
            let sx = (x as f32 - pad as f32 + 0.5 - left) / dw * wall.w as f32 - 0.5;
            let sy = (y as f32 - pad as f32 + 0.5 - top) / dh * wall.h as f32 - 0.5;
            let (x0, y0) = (sx.floor(), sy.floor());
            let (fx, fy) = (sx - x0, sy - y0);
            let corner = [take(x0 as i64, y0 as i64), take(x0 as i64 + 1, y0 as i64), take(x0 as i64, y0 as i64 + 1), take(x0 as i64 + 1, y0 as i64 + 1)];
            rows[y * bw + x] = std::array::from_fn(|c| (corner[0][c] * (1.0 - fx) + corner[1][c] * fx) * (1.0 - fy) + (corner[2][c] * (1.0 - fx) + corner[3][c] * fx) * fy);
        }
    }
    let kernel = kernel(spread);
    let columns = pass(&rows, bw, bh, &kernel);
    let done = pass(&columns, bh, bw, &kernel);

    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = done[(y + pad) * bw + x + pad];
            let grey = 0.213 * r + 0.715 * g + 0.072 * b;
            let one = |c: f32| ((grey + (c - grey) * saturate).clamp(0.0, 255.0) * dim + 0.5) as u8;
            data.extend([one(b), one(g), one(r), 255]);
        }
    }
    Picture::new(w as u32, h as u32, data)
}

/// Połówka krzywej dzwonowej, od środka na zewnątrz, z sumą równą jeden.
pub fn kernel(sigma: f32) -> Vec<f32> {
    if sigma <= 0.0 {
        return vec![1.0];
    }
    let mut half: Vec<f32> = (0..=(sigma * 3.0).ceil() as usize).map(|i| (-(i as f32).powi(2) / (2.0 * sigma * sigma)).exp()).collect();
    let sum = half[0] + 2.0 * half[1..].iter().sum::<f32>();
    half.iter_mut().for_each(|v| *v /= sum);
    half
}

/// Rozmywa wiersze i oddaje obraz obrócony, więc drugie przejście robi kolumny i obraca go z powrotem.
fn pass(from: &[[f32; 3]], w: usize, h: usize, kernel: &[f32]) -> Vec<[f32; 3]> {
    let mut to = vec![[0f32; 3]; w * h];
    for y in 0..h {
        let row = &from[y * w..][..w];
        for x in 0..w {
            let mut sum = row[x].map(|v| v * kernel[0]);
            for (i, k) in kernel.iter().enumerate().skip(1) {
                let (a, b) = (&row[x.saturating_sub(i)], &row[(x + i).min(w - 1)]);
                for c in 0..3 {
                    sum[c] += (a[c] + b[c]) * k;
                }
            }
            to[x * h + y] = sum;
        }
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_wallpaper_stays_plain_up_to_its_edges() {
        let plain = Picture::new(8, 4, [90u8, 60, 30, 255].repeat(32));
        let wall = blurred(&plain, Size { w: 2560.0, h: 1440.0 }, false);
        assert_eq!((wall.picture.w, wall.picture.h), (480, 270));
        let first = &wall.picture.data[..4];
        assert!(wall.picture.data.chunks(4).all(|p| p == first), "brzegi nie jaśnieją");
        assert!(first[0] > first[1] && first[1] > first[2]);
    }

    #[test]
    fn a_soft_picture_keeps_its_colour_when_asked_to() {
        let plain = Picture::new(8, 4, [90u8, 60, 30, 255].repeat(32));
        let soft = soft(&plain, Size { w: 8.0, h: 4.0 }, false, (5.0, 1.0, 1.0));
        assert_eq!((soft.w, soft.h), (480, 240));
        assert!(soft.data.chunks(4).all(|p| p == [90, 60, 30, 255]), "{:?}", &soft.data[..4]);
    }

    #[test]
    fn a_line_melts_but_keeps_its_place() {
        let mut data = [0u8, 0, 0, 255].repeat(480 * 270);
        for y in 0..270 {
            data[(y * 480 + 240) * 4..][..3].fill(255);
        }
        let wall = blurred(&Picture::new(480, 270, data), Size { w: 2560.0, h: 1440.0 }, false);
        let row: Vec<u8> = wall.picture.data[135 * 480 * 4..][..480 * 4].chunks(4).map(|p| p[0]).collect();
        let top = row.iter().enumerate().max_by_key(|(_, v)| **v).unwrap().0;
        assert!((top as i32 - 240).abs() <= 2, "{top}");
        assert!(row[100] == 0 && row[top] < 40);
    }
}
