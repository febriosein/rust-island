//! Level audio untuk visualizer bar, dari WASAPI loopback (suara yang sedang diputar PC).
//!
//! Privasi: audio hanya dianalisis di memori menjadi 5 angka level; tidak pernah disimpan
//! atau dikirim. Capture hanya berjalan saat media diputar dan island terlihat.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::Thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::GUID;

pub const BANDS: usize = 5;
const FFT_N: usize = 1024;
/// Bar visualizer menerima keyframe 20×/dtk (DWM menginterpolasi di antaranya), jadi analisis
/// lebih sering hanya membuang CPU.
const ANALYSES_PER_SEC: f32 = 20.0;
/// Buffer loopback 100 ms, jadi polling tiap 25 ms aman.
const POLL_MS: u64 = 25;
/// Batas pita frekuensi (Hz): bass → treble.
const EDGES_HZ: [f32; BANDS + 1] = [45.0, 160.0, 450.0, 1100.0, 2800.0, 7000.0];
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

struct Shared {
    bands: [AtomicU32; BANDS],
    enabled: AtomicBool,
    live: AtomicBool,
    thread: std::sync::OnceLock<Thread>,
}

#[derive(Clone)]
pub struct AudioLevels {
    shared: Arc<Shared>,
}

impl AudioLevels {
    pub fn spawn() -> Self {
        let shared = Arc::new(Shared {
            bands: Default::default(),
            enabled: AtomicBool::new(false),
            live: AtomicBool::new(false),
            thread: Default::default(),
        });
        let s = shared.clone();
        let handle = std::thread::Builder::new()
            .name("island-audio".into())
            .spawn(move || thread_main(&s))
            .expect("thread audio");
        let _ = shared.thread.set(handle.thread().clone());
        Self { shared }
    }

    /// Nyalakan/matikan capture (hemat daya saat tidak ada musik).
    pub fn set_enabled(&self, on: bool) {
        if self.shared.enabled.swap(on, Ordering::AcqRel) != on
            && on
            && let Some(t) = self.shared.thread.get()
        {
            t.unpark();
        }
    }

    /// Level 0..1 per pita.
    pub fn levels(&self) -> [f32; BANDS] {
        std::array::from_fn(|i| f32::from_bits(self.shared.bands[i].load(Ordering::Relaxed)))
    }

    /// `true` jika capture benar-benar berjalan (false → UI memakai animasi pengganti).
    pub fn is_live(&self) -> bool {
        self.shared.live.load(Ordering::Relaxed)
    }
}

fn thread_main(shared: &Shared) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut reported = false;
    loop {
        if !shared.enabled.load(Ordering::Acquire) {
            for b in &shared.bands {
                b.store(0, Ordering::Relaxed);
            }
            std::thread::park_timeout(Duration::from_secs(5));
            continue;
        }
        match capture(shared) {
            Ok(()) => reported = false,
            Err(e) => {
                shared.live.store(false, Ordering::Relaxed);
                if !reported {
                    eprintln!("[audio] loopback gagal, visualizer memakai animasi pengganti: {e:#}");
                    reported = true;
                }
                std::thread::park_timeout(Duration::from_secs(3));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum SampleKind {
    F32,
    I16,
    I32,
}

fn default_device_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let id = device.GetId().ok()?;
        let s = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        s
    }
}

fn capture(shared: &Shared) -> Result<()> {
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let device_id = default_device_id(&enumerator);
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

        let fmt_ptr = client.GetMixFormat()?;
        let fmt: WAVEFORMATEX = fmt_ptr.read_unaligned();
        let (tag, bits, channels, rate) = (
            fmt.wFormatTag,
            fmt.wBitsPerSample,
            fmt.nChannels,
            fmt.nSamplesPerSec,
        );
        let kind = match (tag, bits) {
            (WAVE_FORMAT_IEEE_FLOAT, 32) => SampleKind::F32,
            (WAVE_FORMAT_PCM, 16) => SampleKind::I16,
            (WAVE_FORMAT_EXTENSIBLE, 32) => {
                let ext = fmt_ptr as *const WAVEFORMATEXTENSIBLE;
                let sub = std::ptr::addr_of!((*ext).SubFormat).read_unaligned();
                if sub == SUBTYPE_IEEE_FLOAT {
                    SampleKind::F32
                } else {
                    SampleKind::I32
                }
            }
            (WAVE_FORMAT_EXTENSIBLE, 16) => SampleKind::I16,
            _ => {
                CoTaskMemFree(Some(fmt_ptr as *const _));
                bail!("format audio tidak didukung: tag {tag:#x}, {bits} bit");
            }
        };
        let init = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            1_000_000,
            0,
            fmt_ptr,
            None,
        );
        CoTaskMemFree(Some(fmt_ptr as *const _));
        init?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        shared.live.store(true, Ordering::Relaxed);

        let mut analyzer = Analyzer::new(rate as f32);
        let mut last_device_check = Instant::now();
        let result = (|| -> Result<()> {
            while shared.enabled.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(POLL_MS));
                loop {
                    let packet = capture.GetNextPacketSize()?;
                    if packet == 0 {
                        break;
                    }
                    let mut data = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        analyzer.push_silence(frames as usize);
                    } else {
                        analyzer.push(data, frames as usize, channels as usize, kind);
                    }
                    capture.ReleaseBuffer(frames)?;
                }
                analyzer.publish(&shared.bands);
                // Perangkat output default diganti (mis. speaker → headset)? Mulai ulang.
                if last_device_check.elapsed() > Duration::from_secs(2) {
                    last_device_check = Instant::now();
                    if default_device_id(&enumerator) != device_id {
                        break;
                    }
                }
            }
            Ok(())
        })();
        let _ = client.Stop();
        shared.live.store(false, Ordering::Relaxed);
        result
    }
}

struct Analyzer {
    ring: Vec<f32>,
    pos: usize,
    fresh: usize,
    hop: usize,
    fft: Arc<dyn Fft<f32>>,
    buf: Vec<Complex<f32>>,
    window: Vec<f32>,
    bins: [(usize, usize); BANDS],
    level: [f32; BANDS],
    peak: [f32; BANDS],
    last_analysis: Instant,
}

impl Analyzer {
    fn new(rate: f32) -> Self {
        let window = (0..FFT_N)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (FFT_N - 1) as f32).cos())
            .collect();
        let bin = |hz: f32| ((hz * FFT_N as f32 / rate).round() as usize).clamp(1, FFT_N / 2 - 1);
        let bins = std::array::from_fn(|i| {
            let (a, b) = (bin(EDGES_HZ[i]), bin(EDGES_HZ[i + 1]));
            (a, b.max(a + 1))
        });
        Self {
            ring: vec![0.0; FFT_N],
            pos: 0,
            fresh: 0,
            hop: (rate / ANALYSES_PER_SEC) as usize,
            fft: FftPlanner::new().plan_fft_forward(FFT_N),
            buf: vec![Complex::default(); FFT_N],
            window,
            bins,
            level: [0.0; BANDS],
            peak: [0.35; BANDS],
            last_analysis: Instant::now(),
        }
    }

    fn push_sample(&mut self, v: f32) {
        self.ring[self.pos] = v;
        self.pos = (self.pos + 1) % FFT_N;
        self.fresh += 1;
    }

    fn push_silence(&mut self, frames: usize) {
        for _ in 0..frames {
            self.push_sample(0.0);
        }
    }

    unsafe fn push(&mut self, data: *const u8, frames: usize, channels: usize, kind: SampleKind) {
        let channels = channels.max(1);
        for f in 0..frames {
            let mut sum = 0.0;
            for c in 0..channels {
                let i = f * channels + c;
                sum += unsafe {
                    match kind {
                        SampleKind::F32 => (data as *const f32).add(i).read_unaligned(),
                        SampleKind::I16 => (data as *const i16).add(i).read_unaligned() as f32 / 32768.0,
                        SampleKind::I32 => {
                            (data as *const i32).add(i).read_unaligned() as f32 / 2_147_483_648.0
                        }
                    }
                };
            }
            self.push_sample(sum / channels as f32);
        }
    }

    fn analyze(&mut self) {
        for i in 0..FFT_N {
            let v = self.ring[(self.pos + i) % FFT_N];
            self.buf[i] = Complex::new(v * self.window[i], 0.0);
        }
        self.fft.process(&mut self.buf);
        for (b, &(lo, hi)) in self.bins.iter().enumerate() {
            let energy = self.buf[lo..hi].iter().map(|c| c.norm_sqr()).sum::<f32>() / (hi - lo) as f32;
            let amplitude = energy.sqrt() / (FFT_N as f32 / 4.0);
            let db = 20.0 * (amplitude + 1e-9).log10();
            let norm = ((db + 72.0) / 52.0).clamp(0.0, 1.0);
            // AGC ringan agar bar tetap hidup di volume rendah maupun tinggi.
            self.peak[b] = (self.peak[b] * 0.997).max(norm).max(0.35);
            let target = (norm / self.peak[b]).clamp(0.0, 1.0);
            let k = if target > self.level[b] { 0.9 } else { 0.4 };
            self.level[b] += (target - self.level[b]) * k;
        }
        self.last_analysis = Instant::now();
    }

    fn publish(&mut self, out: &[AtomicU32; BANDS]) {
        if self.fresh >= self.hop {
            self.fresh = 0;
            self.analyze();
        } else if self.last_analysis.elapsed() > Duration::from_millis(150) {
            // Tidak ada audio (loopback diam) → bar turun pelan.
            for l in &mut self.level {
                *l *= 0.6;
            }
        }
        for (o, l) in out.iter().zip(self.level) {
            o.store(l.to_bits(), Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_lights_up_matching_band() {
        let rate = 48_000.0;
        let mut a = Analyzer::new(rate);
        // 300 Hz → pita ke-2 (160–450 Hz).
        for i in 0..FFT_N * 4 {
            a.push_sample(0.5 * (std::f32::consts::TAU * 300.0 * i as f32 / rate).sin());
            if a.fresh >= a.hop {
                a.fresh = 0;
                a.analyze();
            }
        }
        let loudest = (0..BANDS)
            .max_by(|&x, &y| a.level[x].total_cmp(&a.level[y]))
            .unwrap();
        assert_eq!(loudest, 1, "{:?}", a.level);
    }

    #[test]
    fn silence_stays_low() {
        let mut a = Analyzer::new(48_000.0);
        a.push_silence(FFT_N * 2);
        a.analyze();
        assert!(a.level.iter().all(|&l| l < 0.05), "{:?}", a.level);
    }
}
