use crate::Spring;

/// Nilai `f32` yang bergerak menuju target memakai [`Spring`].
///
/// Bisa diinterupsi: memanggil [`Animated::animate_to`] di tengah animasi mempertahankan
/// posisi dan kecepatan saat itu, sehingga gerakan tidak pernah melompat.
#[derive(Clone, Debug)]
pub struct Animated {
    target: f32,
    /// Jarak ke target saat `t0`.
    x0: f32,
    /// Kecepatan saat `t0`.
    v0: f32,
    /// Waktu mulai gerakan (detik, jam aplikasi). Bisa di masa depan jika ada delay.
    t0: f64,
    spring: Spring,
    /// Ambang posisi untuk dianggap selesai (ambang kecepatan = 10x).
    epsilon: f32,
    settled: bool,
}

impl Animated {
    pub fn new(value: f32) -> Self {
        Self {
            target: value,
            x0: 0.0,
            v0: 0.0,
            t0: 0.0,
            spring: Spring::FADE,
            epsilon: 0.005,
            settled: true,
        }
    }

    /// Mengatur ambang "sudah diam". Default `0.005` cocok untuk satuan piksel/DIP;
    /// untuk nilai 0..1 (opacity, skala) pakai sekitar `0.0005`.
    pub fn with_epsilon(mut self, epsilon: f32) -> Self {
        self.epsilon = epsilon;
        self
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    fn state(&self, now: f64) -> (f32, f32) {
        if self.settled {
            return (0.0, 0.0);
        }
        let t = (now - self.t0).max(0.0) as f32;
        let (x, v) = self.spring.eval(self.x0, self.v0, t);
        // Selama masa delay nilai ditahan di tempat.
        if now < self.t0 { (x, 0.0) } else { (x, v) }
    }

    /// Nilai saat `now`.
    pub fn value(&self, now: f64) -> f32 {
        self.target + self.state(now).0
    }

    /// Kecepatan (satuan per detik) saat `now`.
    pub fn velocity(&self, now: f64) -> f32 {
        self.state(now).1
    }

    /// Bergerak ke `target` mulai sekarang.
    pub fn animate_to(&mut self, target: f32, spring: Spring, now: f64) {
        self.animate_to_after(target, spring, now, 0.0);
    }

    /// Bergerak ke `target` setelah `delay` detik (nilai ditahan selama delay).
    pub fn animate_to_after(&mut self, target: f32, spring: Spring, now: f64, delay: f64) {
        let current = self.value(now);
        let velocity = if delay > 0.0 { 0.0 } else { self.velocity(now) };
        self.x0 = current - target;
        self.v0 = velocity;
        self.t0 = now + delay.max(0.0);
        self.target = target;
        self.spring = spring;
        self.settled = self.x0.abs() < self.epsilon && self.v0.abs() < self.epsilon * 10.0;
    }

    /// Lompat langsung ke nilai tanpa animasi.
    pub fn set(&mut self, value: f32) {
        self.target = value;
        self.x0 = 0.0;
        self.v0 = 0.0;
        self.settled = true;
    }

    /// `true` jika masih bergerak (atau masih menunggu delay) pada `now`.
    pub fn is_animating(&self, now: f64) -> bool {
        if self.settled {
            return false;
        }
        if now < self.t0 {
            return true;
        }
        let (x, v) = self.state(now);
        x.abs() >= self.epsilon || v.abs() >= self.epsilon * 10.0
    }

    /// Jika sudah diam pada `now`, kunci nilainya tepat di target. Mengembalikan `true`
    /// jika nilai sudah diam.
    pub fn settle(&mut self, now: f64) -> bool {
        if !self.settled && !self.is_animating(now) {
            self.set(self.target);
        }
        self.settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retarget_preserves_position_and_velocity() {
        let mut a = Animated::new(0.0);
        a.animate_to(100.0, Spring::EXPAND, 0.0);
        let t = 0.12;
        let (before_x, before_v) = (a.value(t), a.velocity(t));
        a.animate_to(40.0, Spring::COLLAPSE, t);
        assert!((a.value(t) - before_x).abs() < 1e-4);
        assert!((a.velocity(t) - before_v).abs() < 1e-3);
        assert_eq!(a.target(), 40.0);
    }

    #[test]
    fn same_result_at_any_refresh_rate() {
        // Simulasikan loop frame sungguhan (dengan settle tiap frame), ambil sampel
        // di t = 0, 0.25, 0.5 detik.
        let sample = |hz: u32| {
            let mut a = Animated::new(0.0);
            a.animate_to(400.0, Spring::EXPAND, 0.0);
            let mut out = Vec::new();
            for frame in 0..=hz / 2 {
                let t = frame as f64 / hz as f64;
                a.settle(t);
                if frame % (hz / 4) == 0 {
                    out.push(a.value(t));
                }
            }
            out
        };
        // Sampel di t = 0, 0.25, 0.5 harus sama persis di 60 Hz dan 240 Hz.
        let a = sample(60);
        let b = sample(240);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-3, "{x} != {y}");
        }
    }

    #[test]
    fn settles_exactly_on_target() {
        let mut a = Animated::new(34.0);
        a.animate_to(180.0, Spring::EXPAND, 1.0);
        assert!(a.is_animating(1.1));
        assert!(!a.settle(1.1));
        assert!(a.settle(5.0));
        assert_eq!(a.value(5.0), 180.0);
        assert!(!a.is_animating(5.0));
    }

    #[test]
    fn delay_holds_value_then_moves() {
        let mut a = Animated::new(0.0).with_epsilon(0.0005);
        a.animate_to_after(1.0, Spring::FADE, 0.0, 0.08);
        assert_eq!(a.value(0.05), 0.0);
        assert!(a.is_animating(0.05));
        assert!(a.value(0.2) > 0.0);
    }

    #[test]
    fn animating_to_current_value_is_a_no_op() {
        let mut a = Animated::new(10.0);
        a.animate_to(10.0, Spring::EXPAND, 0.0);
        assert!(!a.is_animating(0.0));
    }
}
