//! Tapeta na niby, wspólna wszystkim obrazkom.

use canvas::{
    geom::Size,
    gfx::Picture,
    wall::{blurred, Wall},
};
use std::rc::Rc;

pub fn wall() -> Rc<Wall> {
    Rc::new(blurred(&wallpaper(), Size { w: 2560.0, h: 1440.0 }, false))
}

pub fn wallpaper() -> Picture {
    let (w, h) = (640u32, 360u32);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let glow = |cx: f32, cy: f32, r: f32| (1.0 - ((u - cx).powi(2) + (v - cy).powi(2)).sqrt() / r).clamp(0.0, 1.0);
            let (a, b, c) = (glow(0.2, 0.3, 0.6), glow(0.8, 0.2, 0.5), glow(0.6, 0.9, 0.7));
            let one = |base: f32, ka: f32, kb: f32, kc: f32| (base + a * ka + b * kb + c * kc).clamp(0.0, 255.0) as u8;
            data.extend([one(60.0, 120.0, 60.0, 110.0), one(38.0, 60.0, 90.0, 40.0), one(30.0, 40.0, 150.0, 120.0), 255]);
        }
    }
    Picture::new(w, h, data)
}
