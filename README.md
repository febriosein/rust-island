# dynamicrust

Island bergaya Dynamic Island iPhone untuk Windows 11, ditulis dengan Rust.
Rencana lengkap ada di [PLAN.md](PLAN.md), keputusan arsitektur di [docs/adr](docs/adr).

Status: **Fase 0–6 selesai** — engine island, Now Playing (Spotify, YouTube di browser, dan app
lain yang mendukung kontrol media Windows), HUD sistem, multi-aktivitas (timer, stopwatch,
antrean, swipe), banner notifikasi & panggilan, indikator kamera/mikrofon, Focus, file shelf,
serta aplikasi Settings, tray icon, autostart, bahasa Indonesia/Inggris, dan aksesibilitas.

## Menjalankan

```powershell
cargo build --release
```

```powershell
.\target\release\island.exe
```

Pil hitam muncul di tengah atas layar utama dan ikon pil kecil muncul di tray. Putar lagu/video →
island berubah menjadi album art + bar visualizer. Hanya satu island yang bisa berjalan
sekaligus; menjalankan `island.exe` lagi membuka Settings.

| Aksi | Hasil |
|---|---|
| Klik pil / tahan sebentar | Expand / collapse |
| Klik album art (expanded) | Buka aplikasi sumber |
| Tombol ⏮ ⏯ ⏭ (expanded) | Kontrol media |
| Geser progress bar | Seek |
| Klik tengah | Putar / jeda |
| Scroll di atas island | Volume naik / turun (di atas timer: sisa waktu ±1 menit) |
| Seret pil ke kiri/kanan | Sembunyikan aktivitas sementara (muncul lagi saat berubah, atau lewat menu) |
| Seret file dari Explorer ke island | Masuk shelf; klik ubin = buka, seret ubin keluar = salin ke folder/app lain, tombol ⇪ = panel Bagikan (Nearby Share) |
| Klik banner notifikasi | Buka app pengirim (kursor di atas banner menahannya) |
| Klik kanan | Menu (buka app, putar/jeda, stopwatch, timer, sembunyikan/tampilkan aktivitas, kosongkan shelf, banner notifikasi on/off, Pengaturan, keluar) |
| Ikon tray: klik / klik kanan | Settings / menu (Pengaturan, Jeda island, Buka file config, Mulai bersama Windows, Keluar) |
| Kursor keluar dari island | Collapse otomatis setelah 1,6 detik |
| `Ctrl+Alt+S` | Mulai / hentikan stopwatch (tampil split bersama musik) |
| `Ctrl+Alt+T` | Timer (durasi terakhir, awalnya 5 menit) / jeda / hentikan alarm |
| `Ctrl+Alt+I` | Expand / collapse |
| `Ctrl+Alt+F` | Overlay FPS |
| `Ctrl+Alt+Q` | Keluar |

Hotkey di atas adalah bawaan; semuanya bisa diganti atau dimatikan di Settings → Hotkey.

### Pengaturan

Buka lewat ikon tray, menu klik kanan → Pengaturan, atau jalankan `island.exe` lagi. Setiap
perubahan langsung berlaku tanpa tombol Simpan.

- **Umum**: bahasa (otomatis dari bahasa/region Windows, Indonesia, Inggris), mulai bersama
  Windows, mode klik (buka/tutup island, atau seperti iPhone: klik = buka app musik, tahan =
  buka island), sembunyikan saat layar penuh, waktu auto-collapse, scroll volume, swipe.
- **Media**, **HUD sistem** (10 sakelar), **Notifikasi** (panggilan, sembunyikan isi pesan,
  durasi banner, app yang dibisukan), **Privasi & Fokus**, **Shelf & Timer** (pilihan menit).
- **Aksesibilitas**: kurangi gerakan, kontras tinggi (garis tepi putih), ukuran teks — masing-
  masing bisa mengikuti Windows.

Semua pengaturan tersimpan di `%APPDATA%\DynamicIsland\config.toml` (berkomentar, bisa diedit
tangan; island memuat ulang saat file disimpan, dan file rusak tidak menghentikan island). Log
ada di `%LOCALAPPDATA%\DynamicIsland\island.log`.

### HUD sistem

Island berubah sebentar menjadi HUD saat: volume atau mute berubah, mikrofon di-mute,
headset/perangkat audio tersambung, charger dicolok/dicabut, baterai lemah (20/10/5%), penghemat
energi aktif, Wi-Fi/Ethernet tersambung atau putus, brightness layar laptop berubah, Windows
dibuka dari lock screen (animasi gembok), dan Caps/Num Lock ditekan. HUD tidak menyela saat island
sedang dibuka atau saat ada app fullscreen; klik HUD untuk menutupnya.

### Notifikasi, privasi, Focus

- **Banner notifikasi**: notifikasi Windows baru tampil di island (ikon app, judul, isi) selama
  5 detik; banyak notifikasi mengantre. Panggilan masuk (Teams, WhatsApp, Discord, …) tampil
  sebagai banner hijau dengan tombol buka app. Notifikasi yang Windows sendiri tidak tampilkan
  (banner app dimatikan, Do Not Disturb) juga tidak ditampilkan.
- **Indikator privasi**: titik hijau (kamera), oranye (mikrofon), atau merah (layar direkam) di
  dalam pil selama dipakai, plus alert singkat saat mulai.
- **Focus**: sesi Focus Windows (Jam → Sesi fokus) memunculkan alert, dan selama Focus banner
  notifikasi dibisukan kecuali panggilan.
- Timer & stopwatch yang berjalan tetap ada setelah island ditutup atau PC restart
  (`%LOCALAPPDATA%\DynamicIsland\state.txt`).

Island otomatis bersembunyi saat ada aplikasi fullscreen (game, video F11) dan mengikuti
pengaturan "Animation effects", kontras tinggi, dan ukuran teks Windows (semuanya bisa diubah di
Settings).

### Opsi pengembangan

```powershell
cargo run --release -p island-app -- --demo          # skenario otomatis (media, split, semua HUD) + statistik
cargo run --release -p island-app -- --fake-media    # media palsu terus diputar (uji performa)
cargo run --release -p island-app -- --slowmo 0.2    # gerak lambat untuk menyetel animasi
cargo run --release -p island-app -- --no-notifications  # jangan baca notifikasi Windows
cargo run --release -p island-settings                    # aplikasi Settings
```

`DYNAMIC_ISLAND_CONFIG=<path>` memakai file config lain (pengujian). Mode `--demo` memakai config
bawaan dan tidak menyentuh file maupun registry.

Privasi:

- Visualizer membaca level suara yang sedang diputar PC (WASAPI loopback) hanya di memori menjadi
  5 angka; audio tidak pernah disimpan atau dikirim.
- Deteksi Caps/Num Lock hanya memeriksa dua tombol itu (Raw Input); tombol lain langsung diabaikan
  dan tidak disimpan.
- Isi notifikasi hanya ditampilkan di island; tidak disimpan atau ditulis ke log. Matikan lewat
  menu klik kanan atau `--no-notifications`.
- Indikator kamera/mikrofon hanya membaca catatan pemakaian Windows di registry (siapa yang sedang
  memakai); island tidak pernah membuka kamera atau mikrofon.
- File di shelf hanya dirujuk (tidak disalin) dan hilang saat island ditutup.

## Struktur

```text
crates/island-anim       mesin spring analitik (Rust murni)
crates/island-core       aktivitas, scheduler, bentuk, tampilan, scene, teks ID/EN (Rust murni)
crates/island-config     skema config.toml, template, simpan tanpa merusak komentar, hotkey (Rust murni)
crates/island-providers  GSMTC (media), album art (WIC), level audio (WASAPI + FFT), HUD sistem,
                         notifikasi, privasi (ConsentStore), Focus, thumbnail file
crates/island-app        jendela, renderer D3D11 + Direct2D, input, drag-and-drop & Bagikan,
                         penyimpanan status, config + hot reload, tray, autostart, main loop
crates/island-settings   aplikasi Settings (egui), exe terpisah
spikes/                  probe (media, notifikasi, system-probe untuk HUD)
docs/adr/                keputusan arsitektur & hasil pengukuran
```

## Test

```powershell
cargo test --workspace
```
