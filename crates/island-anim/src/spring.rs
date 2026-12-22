use core::f32::consts::TAU;

/// Spring analitik dengan parameter seperti SwiftUI.
///
/// Dihitung dengan rumus tertutup (bukan integrasi Euler), sehingga hasilnya identik
/// berapa pun refresh rate layarnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Kira-kira lama satu osilasi, dalam detik. Makin kecil makin cepat.
    pub response: f32,
    /// `1.0` = teredam kritis (tanpa pantulan), `< 1.0` = memantul.
    /// Nilai di atas `1.0` diperlakukan sebagai `1.0`.
    pub damping: f32,
}

impl Spring {
    pub const fn new(response: f32, damping: f32) -> Self {
        Self { response, damping }
    }

    // Nilai di bawah diukur dari rekaman Dynamic Island iPhone 14 Pro (60 fps, ukuran per
    // frame + fitting spring; lihat docs/analisis-dynamic-island.md).

    /// Membuka island karena diklik/ditekan: sangat cepat (iPhone: penuh dalam ±0,2 dtk).
    pub const EXPAND: Spring = Spring::new(0.32, 0.80);
    /// Kartu terbuka menutup: hampir tanpa pantulan (iPhone: 0,62 / 0,86).
    pub const COLLAPSE: Spring = Spring::new(0.62, 0.86);
    /// "Spring island": diam ⇄ compact, alert, banner (iPhone: 0,73–0,76 / 0,77–0,82,
    /// pantulan ±1–3%).
    pub const RESIZE: Spring = Spring::new(0.75, 0.79);
    /// Mengecil ke ukuran diam sebelum berganti isi (iPhone: ±0,27 dtk).
    pub const SWAP_OUT: Spring = Spring::new(0.40, 0.92);
    /// Melebar setelah "menyerap" sampul lagu: lewat ±15% lalu kembali (iPhone, §5.5).
    pub const ABSORB: Spring = Spring::new(0.60, 0.52);
    /// Membelah / menyatu (efek gooey).
    pub const SPLIT: Spring = Spring::new(0.60, 0.78);
    /// Membesar saat kursor di atas island.
    pub const HOVER: Spring = Spring::new(0.25, 0.85);
    /// Mengempis saat ditekan.
    pub const PRESS: Spring = Spring::new(0.20, 1.00);
    /// Pantulan alert / lepas tekan.
    pub const BOUNCE: Spring = Spring::new(0.35, 0.65);
    /// Pil menjadi garis tipis di tepi atas: cepat dan tanpa pantulan, supaya yang di belakangnya
    /// segera terlihat.
    pub const TUCK: Spring = Spring::new(0.34, 1.00);
    /// Garis tipis kembali menjadi pil.
    pub const UNTUCK: Spring = Spring::new(0.40, 0.80);
    /// Fade konten tanpa pantulan.
    pub const FADE: Spring = Spring::new(0.30, 1.00);

    /// Menghitung `(displacement, velocity)` pada waktu `t` (detik) dari kondisi awal
    /// `x0` (jarak ke target) dan `v0` (kecepatan).
    pub fn eval(&self, x0: f32, v0: f32, t: f32) -> (f32, f32) {
        if t <= 0.0 {
            return (x0, v0);
        }
        if self.response <= 0.0 {
            return (0.0, 0.0);
        }

        let w0 = TAU / self.response;
        let z = self.damping.clamp(0.0, 1.0);

        if z < 1.0 {
            // Teredam kurang: osilasi yang meluruh.
            let wd = w0 * (1.0 - z * z).sqrt();
            let a = x0;
            let b = (v0 + z * w0 * x0) / wd;
            let e = (-z * w0 * t).exp();
            let (s, c) = (wd * t).sin_cos();
            let x = e * (a * c + b * s);
            let v = e * ((b * wd - z * w0 * a) * c - (a * wd + z * w0 * b) * s);
            (x, v)
        } else {
            // Teredam kritis: secepat mungkin tanpa melewati target.
            let a = x0;
            let b = v0 + w0 * x0;
            let e = (-w0 * t).exp();
            ((a + b * t) * e, (b - w0 * (a + b * t)) * e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate_max(spring: Spring, from: f32, to: f32, secs: f32) -> f32 {
        let mut max = f32::MIN;
        let mut t = 0.0;
        while t < secs {
            let (x, _) = spring.eval(from - to, 0.0, t);
            max = max.max(to + x);
            t += 1.0 / 240.0;
        }
        max
    }

    #[test]
    fn initial_conditions_are_respected() {
        for spring in [Spring::EXPAND, Spring::COLLAPSE, Spring::PRESS] {
            let (x, v) = spring.eval(-80.0, 12.0, 0.0);
            assert_eq!((x, v), (-80.0, 12.0));
        }
    }

    #[test]
    fn velocity_is_derivative_of_position() {
        for spring in [Spring::EXPAND, Spring::SPLIT, Spring::PRESS] {
            for &t in &[0.01_f32, 0.1, 0.25, 0.6] {
                let h = 1e-3;
                let (x1, _) = spring.eval(-100.0, 30.0, t - h);
                let (x2, _) = spring.eval(-100.0, 30.0, t + h);
                let numeric = (x2 - x1) / (2.0 * h);
                let (_, v) = spring.eval(-100.0, 30.0, t);
                assert!(
                    (numeric - v).abs() < 2.0,
                    "{spring:?} t={t}: numerik {numeric}, analitik {v}"
                );
            }
        }
    }

    #[test]
    fn underdamped_overshoots_then_converges() {
        let max = simulate_max(Spring::EXPAND, 0.0, 100.0, 2.0);
        assert!(
            max > 100.5,
            "spring EXPAND seharusnya sedikit memantul, max={max}"
        );
        assert!(max < 115.0, "pantulan terlalu besar, max={max}");
        let (x, v) = Spring::EXPAND.eval(-100.0, 0.0, 3.0);
        assert!(x.abs() < 0.01 && v.abs() < 0.1, "belum konvergen: x={x} v={v}");
    }

    #[test]
    fn critically_damped_never_overshoots() {
        let max = simulate_max(Spring::PRESS, 0.0, 100.0, 2.0);
        assert!(max <= 100.0 + 1e-3, "spring kritis melewati target: {max}");
    }

    #[test]
    fn zero_response_is_instant() {
        assert_eq!(Spring::new(0.0, 1.0).eval(-50.0, 3.0, 0.016), (0.0, 0.0));
    }
}
