//! Cetak status pengaturan cepat Windows yang dibaca island (mode pesawat, Bluetooth, Wi-Fi,
//! lampu malam, hotspot, mode daya), lalu setiap perubahannya.
//!
//! `cargo run -p island-providers --example quick_probe -- [detik]` (default 6 detik).

use std::time::Duration;

use island_providers::quick::QuickProvider;

fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(6);
    let start = std::time::Instant::now();
    let _p = QuickProvider::spawn(move |e| {
        println!("[{:6.2}] {e:?}", start.elapsed().as_secs_f64());
    });
    std::thread::sleep(Duration::from_secs(secs));
}
