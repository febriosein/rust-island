//! Aktivitas yang bisa tampil di island.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ActivityKind {
    Media,
    Stopwatch,
    Timer,
    /// Rak file sementara (drag file ke island).
    Shelf,
    /// Kirim file ke HP lewat QR (seperti AirDrop di iPhone).
    Send,
    /// Hotspot seluler Windows menyala (seperti Personal Hotspot iPhone).
    Hotspot,
    /// Aktivitas dari app/skrip lain lewat API (`handle` = nomor internal island).
    External {
        handle: u16,
        buttons: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActivityEntry {
    pub kind: ActivityKind,
    pub priority: Priority,
    /// Waktu aktivitas mulai (jam aplikasi) — yang lebih dulu tetap jadi primer.
    pub since: f64,
}

/// Stopwatch bawaan island.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stopwatch {
    running_since: Option<f64>,
    accumulated: f64,
}

impl Stopwatch {
    pub fn started(now: f64) -> Self {
        Self {
            running_since: Some(now),
            accumulated: 0.0,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn elapsed(&self, now: f64) -> f64 {
        self.accumulated + self.running_since.map_or(0.0, |s| (now - s).max(0.0))
    }

    pub fn toggle(&mut self, now: f64) {
        match self.running_since.take() {
            Some(s) => self.accumulated += (now - s).max(0.0),
            None => self.running_since = Some(now),
        }
    }

    /// Lanjutkan stopwatch yang disimpan sebelum island ditutup.
    pub fn restored(elapsed: f64, running: bool, now: f64) -> Self {
        Self {
            running_since: running.then_some(now),
            accumulated: elapsed.max(0.0),
        }
    }
}

/// Timer hitung mundur bawaan island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Countdown {
    pub duration: f64,
    /// Sisa waktu saat terakhir dijeda / dimulai.
    remaining: f64,
    /// Jam aplikasi saat terakhir dilanjutkan (None = dijeda).
    running_since: Option<f64>,
}

impl Countdown {
    pub fn started(duration: f64, now: f64) -> Self {
        Self {
            duration,
            remaining: duration,
            running_since: Some(now),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn remaining(&self, now: f64) -> f64 {
        let r = self.remaining - self.running_since.map_or(0.0, |s| (now - s).max(0.0));
        r.max(0.0)
    }

    /// Sisa waktu sebagai fraksi 0..1 (1 = baru mulai).
    pub fn fraction(&self, now: f64) -> f32 {
        if self.duration <= 0.0 {
            0.0
        } else {
            (self.remaining(now) / self.duration) as f32
        }
    }

    /// Waktu (jam aplikasi) saat timer habis jika terus berjalan.
    pub fn ends_at(&self) -> Option<f64> {
        self.running_since.map(|s| s + self.remaining)
    }

    pub fn is_done(&self, now: f64) -> bool {
        self.is_running() && self.remaining(now) <= 0.0
    }

    pub fn toggle(&mut self, now: f64) {
        if self.is_running() {
            self.remaining = self.remaining(now);
            self.running_since = None;
        } else {
            self.running_since = Some(now);
        }
    }

    /// Lanjutkan timer yang disimpan sebelum island ditutup.
    pub fn restored(duration: f64, remaining: f64, running: bool, now: f64) -> Self {
        Self {
            duration: duration.max(remaining),
            remaining: remaining.max(0.0),
            running_since: running.then_some(now),
        }
    }

    /// Tambah/kurangi sisa waktu (roda mouse). Sisa minimal 10 dtk, maksimal 24 jam.
    pub fn adjust(&mut self, delta: f64, now: f64) {
        let remaining = (self.remaining(now) + delta).clamp(10.0, 24.0 * 3600.0);
        self.duration = (self.duration + delta).max(remaining);
        self.remaining = remaining;
        if self.running_since.is_some() {
            self.running_since = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopwatch_pause_resume() {
        let mut s = Stopwatch::started(10.0);
        assert_eq!(s.elapsed(12.0), 2.0);
        s.toggle(12.0);
        assert!(!s.is_running());
        assert_eq!(s.elapsed(20.0), 2.0);
        s.toggle(20.0);
        assert_eq!(s.elapsed(21.5), 3.5);
    }
}

#[cfg(test)]
mod countdown_tests {
    use super::*;

    #[test]
    fn countdown_runs_pauses_and_finishes() {
        let mut c = Countdown::started(60.0, 100.0);
        assert_eq!(c.remaining(110.0), 50.0);
        assert!((c.fraction(130.0) - 0.5).abs() < 1e-6);
        c.toggle(130.0);
        assert!(!c.is_running());
        assert_eq!(c.remaining(500.0), 30.0);
        assert_eq!(c.ends_at(), None);
        c.toggle(500.0);
        assert_eq!(c.ends_at(), Some(530.0));
        assert!(!c.is_done(529.9));
        assert!(c.is_done(530.0));
        assert_eq!(c.remaining(600.0), 0.0);
    }
}

#[cfg(test)]
mod phase5_tests {
    use super::*;

    #[test]
    fn countdown_adjust_and_restore() {
        let mut t = Countdown::started(300.0, 0.0);
        t.adjust(60.0, 100.0);
        assert!((t.remaining(100.0) - 260.0).abs() < 1e-9);
        assert_eq!(t.duration, 360.0);
        t.adjust(-1000.0, 100.0);
        assert_eq!(t.remaining(100.0), 10.0);
        let r = Countdown::restored(300.0, 120.0, true, 50.0);
        assert!((r.remaining(60.0) - 110.0).abs() < 1e-9);
        let s = Stopwatch::restored(42.0, false, 7.0);
        assert_eq!(s.elapsed(100.0), 42.0);
    }
}
