use island_anim::Spring;

/// Preferensi gerak. Jika "Animation effects" Windows dimatikan, semua spring menjadi cepat
/// tanpa pantulan dan transisi blur dimatikan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub reduced: bool,
}

impl Motion {
    pub fn spring(&self, s: Spring) -> Spring {
        if self.reduced {
            Spring::new(s.response.min(0.22), 1.0)
        } else {
            s
        }
    }

    pub fn blur(&self) -> bool {
        !self.reduced
    }
}
