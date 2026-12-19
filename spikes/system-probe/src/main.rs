//! Uji provider HUD sistem. `--volume-test` menaikkan volume 2% lalu mengembalikannya.
//!
//! Pemakaian: `system-probe [--volume-test] [--watch <detik>]`

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use island_providers::audio::AudioLevels;
use island_providers::system::{SystemCommand, SystemProvider};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let volume_test = args.iter().any(|a| a == "--volume-test");
    // `--privacy <detik>`: cetak app yang memakai kamera/mic/layar + status Focus.
    if let Some(secs) = args
        .iter()
        .position(|a| a == "--privacy")
        .map(|i| args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(3u64))
    {
        let _p = island_providers::privacy::PrivacyProvider::spawn(|s| {
            println!(
                "[privasi] kamera={:?} mic={:?} layar={:?} → {:?}",
                s.camera,
                s.microphone,
                s.screen,
                s.strongest()
            )
        });
        let _f = island_providers::focus::FocusProvider::spawn(|on| println!("[focus] aktif={on}"));
        std::thread::sleep(std::time::Duration::from_secs(secs));
        return;
    }
    // `--audio`: jalankan capture loopback + FFT saja (untuk mengukur biaya CPU-nya).
    if args.iter().any(|a| a == "--audio") {
        let audio = AudioLevels::spawn();
        audio.set_enabled(true);
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(500));
            println!("live={} level={:.2?}", audio.is_live(), audio.levels());
        }
        return;
    }
    let watch = args
        .iter()
        .position(|a| a == "--watch")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(4);

    let (tx, rx) = channel();
    let t0 = Instant::now();
    let provider = SystemProvider::spawn(move |event| {
        let _ = tx.send((t0.elapsed().as_secs_f64(), event));
    });
    std::thread::sleep(Duration::from_millis(1200));
    if volume_test {
        println!("[{:5.2}s] perintah: volume +2%", t0.elapsed().as_secs_f64());
        provider.send(SystemCommand::VolumeStep(0.02));
        std::thread::sleep(Duration::from_millis(700));
        println!(
            "[{:5.2}s] perintah: volume -2% (kembali)",
            t0.elapsed().as_secs_f64()
        );
        provider.send(SystemCommand::VolumeStep(-0.02));
    }
    let end = Instant::now() + Duration::from_secs(watch);
    while let Ok((t, event)) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        println!("[{t:5.2}s] event: {event:?}");
    }
    println!("selesai");
}
