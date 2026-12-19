//! Warna aksen dari album art, seperti tint waveform di iPhone.

use crate::Color;

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

/// Ubah warna dominan album art menjadi aksen yang terbaca di atas hitam:
/// cukup terang dan cukup jenuh; warna yang hampir abu-abu menjadi putih lembut.
pub fn vivid_tint(rgb: [u8; 3]) -> Color {
    let (r, g, b) = (
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    );
    let (h, s, v) = rgb_to_hsv(r, g, b);
    if s < 0.12 || v < 0.08 {
        return Color::new(0.88, 0.88, 0.9, 1.0);
    }
    let (r, g, b) = hsv_to_rgb(h, s.clamp(0.35, 0.8), v.max(0.92));
    Color::new(r, g, b, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    #[test]
    fn gray_becomes_soft_white() {
        let c = vivid_tint([90, 92, 95]);
        assert!(c.r > 0.8 && c.g > 0.8 && c.b > 0.8);
    }

    #[test]
    fn dark_color_is_brightened_but_keeps_hue() {
        let c = vivid_tint([120, 20, 20]);
        assert!(c.r > 0.9, "{c:?}");
        assert!(c.r > c.g && c.r > c.b);
        assert!(luminance(c) > 0.3);
    }

    #[test]
    fn hsv_round_trip() {
        for &(r, g, b) in &[(0.2, 0.4, 0.9), (0.9, 0.1, 0.5), (0.3, 0.8, 0.2)] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let (r2, g2, b2) = hsv_to_rgb(h, s, v);
            assert!((r - r2).abs() < 1e-4 && (g - g2).abs() < 1e-4 && (b - b2).abs() < 1e-4);
        }
    }
}
