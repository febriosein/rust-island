/// Persegi panjang dalam DIP, koordinat kanvas island.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }

    pub fn inflate(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
}

/// Warna linear 0..1 (alpha lurus, bukan premultiplied).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Garis tipis island yang disembunyikan: abu-abu yang terbaca di atas terang maupun gelap.
    pub const LINE: Color = Color::new(0.48, 0.48, 0.5, 1.0);
    pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);
    // Warna sistem iOS mode gelap (UIColor), sama dengan yang dipakai Dynamic Island.
    /// Teks sekunder di atas hitam (secondaryLabel).
    pub const DIM: Color = Color::new(0.922, 0.922, 0.961, 0.6);
    /// Tombol yang tidak tersedia (tertiaryLabel).
    pub const DISABLED: Color = Color::new(0.922, 0.922, 0.961, 0.3);
    /// systemOrange #FF9F0A.
    pub const ORANGE: Color = Color::new(1.0, 0.624, 0.039, 1.0);
    /// systemRed #FF453A.
    pub const RED: Color = Color::new(1.0, 0.271, 0.227, 1.0);
    /// systemGreen #30D158.
    pub const GREEN: Color = Color::new(0.188, 0.820, 0.345, 1.0);
    /// systemBlue #0A84FF.
    pub const BLUE: Color = Color::new(0.039, 0.518, 1.0, 1.0);
    /// systemIndigo #5E5CE6 (Focus).
    pub const INDIGO: Color = Color::new(0.369, 0.361, 0.902, 1.0);
    /// Latar tombol bulat abu-abu (secondarySystemFill), mis. tombol X timer.
    pub const FILL: Color = Color::new(0.471, 0.471, 0.502, 0.32);

    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Color { a, ..self }
    }

    pub fn fade(self, factor: f32) -> Self {
        Color {
            a: self.a * factor,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_covers_both() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, -5.0, 20.0, 5.0);
        assert_eq!(a.union(&b), Rect::new(0.0, -5.0, 25.0, 15.0));
    }

    #[test]
    fn contains_edges() {
        let r = Rect::new(10.0, 10.0, 5.0, 5.0);
        assert!(r.contains(10.0, 15.0));
        assert!(!r.contains(9.9, 12.0));
    }
}
