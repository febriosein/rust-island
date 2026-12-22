use anyhow::{Result, bail};

use crate::system;

#[derive(Debug, Default)]
pub struct Args {
    /// Skenario otomatis dengan media palsu, lalu keluar dan cetak statistik frame.
    pub demo: bool,
    /// Media palsu yang terus diputar (untuk mengukur CPU visualizer tanpa musik).
    pub fake_media: bool,
    /// Skenario `--demo` dengan gaya notch (mode demo tidak membaca config).
    pub notch: bool,
    /// Cetak statistik frame saat keluar.
    pub stats: bool,
    /// Tampilkan overlay FPS sejak awal.
    pub debug: bool,
    /// Faktor gerak lambat (mis. 0.2) untuk menyetel animasi.
    pub slowmo: f64,
    pub exit_after: Option<f64>,
    /// Jangan baca notifikasi Windows sama sekali.
    pub no_notifications: bool,
    /// Pengembangan: picu crash (`panic` / `seh`) untuk menguji crash log.
    pub crash_test: Option<String>,
    /// Dijalankan oleh menu "Mulai ulang": tunggu proses island lama (PID) selesai dulu.
    pub restart_from: Option<u32>,
}

const USAGE: &str = "\
Pemakaian: island [opsi]
  --demo                 skenario otomatis (media palsu, stopwatch, split) lalu keluar
  --notch                bersama --demo: gaya notch (menempel tepi atas)
  --fake-media           media palsu yang terus diputar (uji performa)
  --stats                cetak statistik frame saat keluar
  --debug                tampilkan overlay FPS (juga: Ctrl+Alt+F)
  --slowmo <faktor>      gerak lambat untuk menyetel animasi, mis. 0.2
  --exit-after <detik>   keluar otomatis
  --no-notifications     jangan membaca notifikasi Windows (tanpa banner)

Kontrol: klik = expand/collapse, tahan = expand, klik kanan = menu, klik tengah = putar/jeda,
geser progress bar = seek. Ctrl+Alt+S stopwatch, Ctrl+Alt+I expand, Ctrl+Alt+Q keluar.";

impl Args {
    pub fn parse() -> Result<Self> {
        let mut args = Args {
            slowmo: 1.0,
            ..Default::default()
        };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            let mut value = || it.next().ok_or_else(|| anyhow::anyhow!("{arg} butuh nilai"));
            match arg.as_str() {
                "--demo" => args.demo = true,
                "--fake-media" => args.fake_media = true,
                "--notch" => args.notch = true,
                "--stats" => args.stats = true,
                "--debug" => args.debug = true,
                "--slowmo" => args.slowmo = value()?.parse::<f64>()?.clamp(0.02, 4.0),
                "--exit-after" => args.exit_after = Some(value()?.parse()?),
                "--no-notifications" => args.no_notifications = true,
                "--crash-test" => args.crash_test = Some(value()?),
                system::RESTART_ARG => args.restart_from = Some(value()?.parse()?),
                "-h" | "--help" => {
                    println!("{USAGE}");
                    std::process::exit(0);
                }
                other => bail!("argumen tidak dikenal: {other}\n\n{USAGE}"),
            }
        }
        Ok(args)
    }
}
