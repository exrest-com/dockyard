//! Kolory z przezroczystością, liczone jak w CSS.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// `rgb(0x4fb0fe)`
pub const fn rgb(hex: u32) -> Color {
    Color { r: (hex >> 16 & 255) as f32 / 255.0, g: (hex >> 8 & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

pub const fn white(a: f32) -> Color {
    Color { r: 1.0, g: 1.0, b: 1.0, a }
}

pub const fn black(a: f32) -> Color {
    Color { r: 0.0, g: 0.0, b: 0.0, a }
}

pub const CLEAR: Color = black(0.0);

impl Color {
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    /// Ten sam kolor, tyle razy słabszy.
    pub fn fade(self, k: f32) -> Color {
        Color { a: self.a * k, ..self }
    }
    /// Przejście do drugiego koloru; przezroczystość waży, jak w `color-mix`.
    pub fn mix(self, to: Color, t: f32) -> Color {
        let a = self.a + (to.a - self.a) * t;
        if a <= 0.0 {
            return Color { a: 0.0, ..to };
        }
        let one = |x: f32, y: f32| (x * self.a * (1.0 - t) + y * to.a * t) / a;
        Color { r: one(self.r, to.r), g: one(self.g, to.g), b: one(self.b, to.b), a }
    }
    /// `#rrggbb` albo `#rgb`; nic innego.
    pub fn parse(text: &str) -> Option<Color> {
        let hex = text.trim().strip_prefix('#')?;
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(rgb(value)),
            3 => Some(rgb((value >> 8 & 15) * 0x110000 | (value >> 4 & 15) * 0x1100 | (value & 15) * 0x11)),
            _ => None,
        }
    }
    /// Czy czytelniejszy jest na nim ciemny napis.
    pub fn is_bright(self) -> bool {
        let line = |v: f32| ((v + 0.055) / 1.055).powf(2.4);
        0.2126 * line(self.r) + 0.7152 * line(self.g) + 0.0722 * line(self.b) > 0.3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_styles_give() {
        assert_eq!(Color::parse("#4fb0fe"), Some(rgb(0x4fb0fe)));
        assert_eq!(Color::parse("#fa0"), Some(rgb(0xffaa00)));
        for bad in ["4fb0fe", "#12345", "#gggggg", "red", ""] {
            assert_eq!(Color::parse(bad), None, "{bad}");
        }
        assert!(rgb(0x4fb0fe).is_bright() && !rgb(0x0f6fd0).is_bright());
    }

    #[test]
    fn a_clear_color_does_not_darken_the_way() {
        let half = CLEAR.mix(white(1.0), 0.5);
        assert_eq!((half.r, half.a), (1.0, 0.5));
    }
}
