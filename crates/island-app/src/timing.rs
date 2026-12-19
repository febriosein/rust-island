//! Jam presisi tinggi (dengan opsi gerak lambat), prediksi vblank, dan statistik frame.

use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

pub struct Clock {
    freq: f64,
    origin: i64,
    slowmo: f64,
    /// Cache timing DWM: (kapan ditanya, vblank acuan, periode) — semua detik nyata.
    vsync: std::cell::Cell<Option<(f64, f64, f64)>>,
}

fn qpc() -> i64 {
    let mut v = 0;
    unsafe {
        let _ = QueryPerformanceCounter(&mut v);
    }
    v
}

impl Clock {
    pub fn new(slowmo: f64) -> Self {
        let mut freq = 0;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq);
        }
        Self {
            freq: freq as f64,
            origin: qpc(),
            slowmo,
            vsync: Default::default(),
        }
    }

    fn real(&self, ticks: i64) -> f64 {
        (ticks - self.origin) as f64 / self.freq
    }

    /// Detik nyata sejak aplikasi mulai.
    pub fn real_now(&self) -> f64 {
        self.real(qpc())
    }

    /// Jam animasi (diperlambat jika `--slowmo`).
    pub fn now(&self) -> f64 {
        self.real_now() * self.slowmo
    }

    /// Ubah selisih jam animasi menjadi milidetik nyata (untuk timeout tidur).
    pub fn to_real_ms(&self, app_secs: f64) -> u32 {
        ((app_secs / self.slowmo).max(0.0) * 1000.0)
            .ceil()
            .min(u32::MAX as f64 - 1.0) as u32
    }

    /// Prediksi waktu vblank berikutnya (jam animasi) dan periode refresh (detik nyata).
    /// DWM hanya ditanya tiap 0,5 dtk; di antaranya vblank diekstrapolasi dari periode.
    pub fn next_vblank(&self) -> Option<(f64, f64)> {
        let now = self.real_now();
        let (base, period) = match self.vsync.get() {
            Some((asked, base, period)) if now - asked < 0.5 => (base, period),
            _ => {
                let (base, period) = self.query_vblank()?;
                self.vsync.set(Some((now, base, period)));
                (base, period)
            }
        };
        let mut next = base;
        if next <= now {
            next += ((now - next) / period).floor() * period + period;
        }
        Some((next * self.slowmo, period))
    }

    fn query_vblank(&self) -> Option<(f64, f64)> {
        let mut info = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        unsafe { DwmGetCompositionTimingInfo(Default::default(), &mut info) }.ok()?;
        if info.qpcRefreshPeriod == 0 {
            return None;
        }
        let period = info.qpcRefreshPeriod as f64 / self.freq;
        Some((self.real(info.qpcVBlank as i64), period))
    }
}

/// Statistik interval frame selama animasi.
pub struct FrameStats {
    last: Option<f64>,
    period: f64,
    frames: usize,
    missed: usize,
    worst_ms: f64,
    /// Waktu (jam nyata) frame terburuk, untuk mencari penyebabnya.
    worst_at: f64,
    /// Waktu CPU frame sebelum jeda terburuk (besar = kerja island sendiri; kecil = sistem/GPU).
    worst_prev_cpu: f64,
    last_cpu: f64,
    cpu_ms_total: f64,
}

impl FrameStats {
    pub fn new() -> Self {
        Self {
            last: None,
            period: 1.0 / 60.0,
            frames: 0,
            missed: 0,
            worst_ms: 0.0,
            worst_at: 0.0,
            worst_prev_cpu: 0.0,
            last_cpu: 0.0,
            cpu_ms_total: 0.0,
        }
    }

    /// Catat frame animasi (`animating = false` memutus rangkaian interval).
    pub fn record(&mut self, real_start: f64, period: Option<f64>, cpu_ms: f64, animating: bool) {
        if let Some(p) = period {
            self.period = p;
        }
        if animating {
            // Jeda panjang = rangkaian animasi baru (island diam di antaranya), bukan frame terlewat.
            if let Some(prev) = self.last.filter(|p| real_start - p < 0.25) {
                let ms = (real_start - prev) * 1000.0;
                if ms > self.worst_ms {
                    self.worst_ms = ms;
                    self.worst_at = real_start;
                    self.worst_prev_cpu = self.last_cpu;
                }
                if ms > self.period * 1000.0 * 1.5 {
                    self.missed += 1;
                }
            }
            self.frames += 1;
            self.cpu_ms_total += cpu_ms;
            self.last_cpu = cpu_ms;
            self.last = Some(real_start);
        } else {
            self.last = None;
        }
    }

    pub fn summary(&self) {
        println!(
            "[stats] {} frame animasi, {} terlewat, interval terburuk {:.2} ms (t={:.2}, CPU frame sebelumnya {:.2} ms), CPU render rata2 {:.2} ms (refresh {:.0} Hz)",
            self.frames,
            self.missed,
            self.worst_ms,
            self.worst_at,
            self.worst_prev_cpu,
            self.cpu_ms_total / self.frames.max(1) as f64,
            1.0 / self.period
        );
    }
}

/// FPS & waktu CPU render untuk overlay debug.
pub struct FpsMeter {
    window_start: f64,
    frames: u32,
    cpu_ms: f64,
    pub text: String,
}

impl FpsMeter {
    pub fn new() -> Self {
        Self {
            window_start: 0.0,
            frames: 0,
            cpu_ms: 0.0,
            text: String::from("…"),
        }
    }

    pub fn frame(&mut self, real_now: f64, cpu_ms: f64) {
        self.frames += 1;
        self.cpu_ms += cpu_ms;
        let elapsed = real_now - self.window_start;
        if elapsed >= 0.5 {
            self.text = format!(
                "{:.0} fps · {:.2} ms CPU/frame",
                self.frames as f64 / elapsed,
                self.cpu_ms / self.frames.max(1) as f64
            );
            self.window_start = real_now;
            self.frames = 0;
            self.cpu_ms = 0.0;
        }
    }
}
