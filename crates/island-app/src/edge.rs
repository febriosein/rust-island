//! Sensor tepi atas layar: memunculkan island yang disembunyikan tanpa pernah mengambil klik.
//!
//! Jendela kecil di tepi atas hanya menunggu gerakan kursor pertama; begitu kursor masuk, jendelanya
//! dilepas (klik sampai ke app di belakangnya) dan posisi kursor diperiksa berkala selama ia masih di
//! sana. Saat kursor di tempat lain tidak ada pekerjaan sama sekali.

/// Kursor harus diam selama ini: lemparan ke tab browser lalu klik tidak memunculkan island.
const DWELL: f64 = 0.2;
const POLL: f64 = 0.03;
/// Menunggu kursor pergi: tidak perlu cepat.
const POLL_SLOW: f64 = 0.12;
/// Bergeser sejauh ini (DIP) berarti kursor masih bergerak.
const STILL: f32 = 8.0;

/// Keadaan kursor sekarang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// Di dalam zona tepi atas.
    pub inside: bool,
    pub x: f32,
    /// Ada tombol yang ditekan, sekarang atau sejak pemeriksaan sebelumnya.
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Island tampil: sensor tidak dipakai.
    Off,
    /// Sensor terpasang, menunggu kursor.
    Armed,
    /// Kursor di tepi, sejak kapan dan di mana ia diam.
    Watching { x: f32, since: f64 },
    /// Kursor harus pergi dulu: island baru saja disembunyikan, atau ada yang diklik di sana.
    Wait,
}

pub struct Edge {
    state: State,
    next: f64,
}

impl Edge {
    pub fn new() -> Self {
        Self {
            state: State::Off,
            next: 0.0,
        }
    }

    pub fn set_active(&mut self, on: bool, now: f64) {
        match (on, self.state) {
            (false, _) => self.state = State::Off,
            (true, State::Off) => {
                self.state = State::Wait;
                self.next = now;
            }
            _ => {}
        }
    }

    pub fn active(&self) -> bool {
        self.state != State::Off
    }

    /// Jendela sensor harus terpasang.
    pub fn armed(&self) -> bool {
        self.state == State::Armed
    }

    /// Kursor menyentuh jendela sensor. `true` = sensor perlu dilepas.
    pub fn enter(&mut self, x: f32, now: f64) -> bool {
        let first = self.armed();
        if first {
            self.state = State::Watching { x, since: now };
            self.next = now + POLL;
        }
        first
    }

    /// Kapan [`Self::poll`] perlu dipanggil (jam aplikasi).
    pub fn deadline(&self) -> Option<f64> {
        matches!(self.state, State::Watching { .. } | State::Wait).then_some(self.next)
    }

    /// Periksa kursor. `true` = munculkan island.
    pub fn poll(&mut self, p: Pointer, now: f64) -> bool {
        let State::Watching { x, since } = self.state else {
            if self.state == State::Wait {
                if p.inside {
                    self.next = now + POLL_SLOW;
                } else {
                    self.state = State::Armed;
                }
            }
            return false;
        };
        self.next = now + POLL;
        if !p.inside {
            self.state = State::Armed;
        } else if p.pressed {
            self.state = State::Wait;
        } else if (p.x - x).abs() > STILL {
            self.state = State::Watching { x: p.x, since: now };
        } else if now - since >= DWELL {
            self.state = State::Wait;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: Pointer = Pointer {
        inside: false,
        x: 0.0,
        pressed: false,
    };

    fn at(x: f32) -> Pointer {
        Pointer {
            inside: true,
            x,
            pressed: false,
        }
    }

    /// Jalankan jadwalnya sendiri sampai `until`; kapan island muncul.
    fn run(e: &mut Edge, until: f64, pointer: impl Fn(f64) -> Pointer) -> Option<f64> {
        while let Some(t) = e.deadline().filter(|t| *t <= until) {
            if e.poll(pointer(t), t) {
                return Some(t);
            }
        }
        None
    }

    fn armed() -> Edge {
        let mut e = Edge::new();
        e.set_active(true, 0.0);
        run(&mut e, 0.0, |_| OUT);
        assert!(e.armed() && e.deadline().is_none(), "diam: tanpa jadwal");
        e
    }

    #[test]
    fn resting_at_the_edge_reveals_quickly() {
        let mut e = armed();
        assert!(e.enter(100.0, 1.0));
        assert!(!e.armed(), "klik langsung tembus");
        let t = run(&mut e, 5.0, |_| at(102.0)).unwrap();
        assert!((1.2..1.26).contains(&t), "{t}");
    }

    #[test]
    fn flinging_to_a_tab_and_clicking_does_not() {
        let mut e = armed();
        e.enter(100.0, 1.0);
        // Klik 90 ms setelah sampai, lalu kursor tetap di tab itu.
        let p = |t: f64| Pointer {
            pressed: (1.09..1.15).contains(&t),
            ..at(100.0)
        };
        assert_eq!(run(&mut e, 30.0, p), None);
        // Setelah kursor pergi, tepi atas berfungsi lagi.
        assert_eq!(run(&mut e, 31.0, |_| OUT), None);
        assert!(e.armed());
        e.enter(100.0, 40.0);
        assert!(run(&mut e, 41.0, |_| at(100.0)).is_some());
    }

    #[test]
    fn passing_through_does_not() {
        let mut e = armed();
        e.enter(0.0, 1.0);
        // Meluncur di sepanjang tepi: 96 DIP dalam 0,35 dtk.
        let slide = |t: f64| {
            let x = (t - 1.0) as f32 * 274.0;
            if x < 96.0 { at(x) } else { OUT }
        };
        assert_eq!(run(&mut e, 3.0, slide), None);
        assert!(e.armed());
    }

    #[test]
    fn hiding_with_the_cursor_at_the_edge_does_not_bring_it_right_back() {
        let mut e = Edge::new();
        e.set_active(true, 0.0);
        assert_eq!(run(&mut e, 60.0, |_| at(100.0)), None);
        assert!(!e.armed());
        run(&mut e, 61.0, |_| OUT);
        assert!(e.armed());
        e.set_active(false, 62.0);
        assert!(!e.active() && e.deadline().is_none() && !e.enter(1.0, 62.0));
    }
}
