# dynamicrust

**Island untuk Windows**: pil hidup di tengah atas layar Windows 11 untuk musik, timer, notifikasi,
dan status sistem. Terinspirasi Dynamic Island iPhone, ditulis dengan Rust.

<p align="center">
  <img src="docs/img/transisi-musik.gif" alt="Island berubah dari pil diam menjadi musik compact, terbuka menjadi kartu musik, berganti lagu, lalu kembali compact">
  <br>
  <sub>Pil diam → musik compact → kartu musik terbuka → ganti lagu → kembali compact</sub>
</p>

<table align="center">
  <tr>
    <td align="center"><img src="docs/img/musik-compact.png" width="253" alt="Pil musik compact dengan sampul album di kiri dan visualizer di kanan"><br><sub>Musik compact: sampul album dan visualizer</sub></td>
    <td align="center"><img src="docs/img/musik-terbuka.png" width="424" alt="Kartu musik terbuka berisi judul lagu, artis, progress bar, dan tombol mundur, jeda, maju"><br><sub>Kartu musik terbuka: progress dan kontrol media</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/img/hud-mikrofon.png" width="312" alt="HUD mikrofon dimatikan dengan ikon mikrofon merah dan teks Mikrofon dimatikan"><br><sub>HUD mikrofon dimatikan, bergaya Silent iPhone</sub></td>
    <td align="center"><img src="docs/img/panggilan.png" width="424" alt="Banner panggilan WhatsApp dari Andi dengan tombol tolak merah dan angkat hijau"><br><sub>Banner panggilan masuk: tolak atau angkat</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/img/timer-stopwatch.png" width="309" alt="Kapsul timer oranye 0:03 dengan gelembung stopwatch 0:02 di sebelahnya"><br><sub>Timer dan stopwatch berjalan bersamaan (split)</sub></td>
    <td align="center"><img src="docs/img/hotspot.png" width="424" alt="Island terbuka menampilkan Hotspot seluler, 2 perangkat terhubung"><br><sub>Hotspot seluler: jumlah perangkat tersambung</sub></td>
  </tr>
</table>

<p align="center"><sub>Semua gambar diambil dari mode <code>island.exe --demo</code> (data contoh, bukan isi PC sungguhan).</sub></p>

Panduan pemakaian: [docs/panduan.md](docs/panduan.md). Rencana lengkap ada di [PLAN.md](PLAN.md),
keputusan arsitektur di [docs/adr](docs/adr), API untuk app & skrip di [docs/api.md](docs/api.md), checklist uji
rilis di [docs/uji-rilis-1.0.md](docs/uji-rilis-1.0.md), dan analisis frame per frame Dynamic Island iPhone
(ukuran, spring, koreografi) di [docs/analisis-dynamic-island.md](docs/analisis-dynamic-island.md).

Status: **versi 0.9.2 (kandidat rilis), Fase 0–8 selesai** — engine island, Now Playing (Spotify, YouTube di browser, dan app
lain yang mendukung kontrol media Windows), HUD sistem, multi-aktivitas (timer, stopwatch,
antrean, swipe), banner notifikasi & panggilan, indikator kamera/mikrofon, Focus, file shelf,
serta aplikasi Settings, tray icon, autostart, bahasa Indonesia/Inggris, aksesibilitas, dan API
untuk app & skrip lain (named pipe + `islandctl`).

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

### Installer & ZIP portable

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-dist.ps1
```

Hasilnya di `dist\`:

- `DynamicIsland-<versi>-Setup.exe`: installer per pengguna (tanpa admin, `crates/island-setup`).
  Membuat shortcut Start Menu, mendaftar di Aplikasi terpasang, menyediakan uninstaller, dan
  bisa menyetel "Mulai bersama Windows". Untuk otomasi: `--quiet [--dir <folder>] [--autostart]
  [--launch]`, dan `uninstall.exe --uninstall --quiet [--purge]`.
- `DynamicIsland-<versi>-Portable-x64.zip`: ekstrak lalu jalankan `island.exe`.
- `SHA256SUMS.txt`.

Tidak butuh alat pihak ketiga (Inno Setup/NSIS/WiX): installernya program Rust yang membawa
file terkompresi. Ikon exe dibuat dari `packaging\island.ico` (`packaging\make-icon.ps1`) dan
disematkan lewat `packaging\winres.rs`. Exe belum ditandatangani; untuk dibagikan luas, tanda
tangani dengan sertifikat code signing agar SmartScreen tidak memperingatkan.

#### Rilis lewat tag

GitHub Release dibuat oleh workflow [`.github/workflows/release.yml`](.github/workflows/release.yml).
Naikkan `version` di `[workspace.package]` pada `Cargo.toml`, commit, lalu push tag dengan versi
yang sama dan awalan `v`:

```powershell
git tag v1.0.0
```

```powershell
git push origin v1.0.0
```

Workflow menjalankan `build-dist.ps1` di runner `windows-latest`, lalu mengunggah Setup.exe, ZIP
portable, dan `SHA256SUMS.txt` ke release tag itu:

- **Release belum ada**: dibuat dengan judul "Dynamic Island <versi>" dan catatan berisi tabel
  unduhan serta checksum. Pesan tag beranotasi (`git tag -a --cleanup=verbatim v1.0.0 -F catatan.md`) menjadi
  pembuka catatan. Tag berakhiran seperti `-rc.1` ditandai prerelease.
- **Release sudah ada**: asetnya diganti (`--clobber`), dan baris checksum `<sha256>  <file>` di
  catatan rilis disamakan dengan aset baru. Bagian lain catatan tidak diubah.
- **Versi di `Cargo.toml` tidak sama dengan tag**: workflow gagal sebelum build, dengan pesan
  yang menyebut kedua versi.

Tag memicu workflow hanya bila commit-nya sudah memuat `release.yml`. Untuk membangun ulang aset
tag yang sudah ada (mis. `v0.9.0`), buka **Actions → Release → Run workflow** dan isi `tag`, atau:

```powershell
gh workflow run release.yml -f tag=v0.9.0
```

Kode selalu dibangun dari commit tag itu, bukan dari branch tempat workflow dijalankan.

### Microsoft Store

Versi Store bernama **Island untuk Windows**. Store yang menandatangani paketnya (tanpa sertifikat
sendiri dan tanpa peringatan SmartScreen) dan mengurus pembaruan. Pengecekan versi ke GitHub
otomatis mati di versi ini. Langkah Partner Center, teks listing ID/EN, dan catatan sertifikasi
ada di [docs/store/listing.md](docs/store/listing.md); kebijakan privasi di
[docs/privasi.md](docs/privasi.md).

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 -Store
```

```powershell
powershell -ExecutionPolicy Bypass -File packaging\store-screenshots.ps1
```

Paket (`dist\store\IslandUntukWindows-<versi>.msix`) memakai identitas dari
`packaging\store-identity.json`, yang diisi dari Partner Center → Product identity.

### Paket MSIX (opsional)

Agar terpasang seperti aplikasi biasa (Start, uninstall, autostart resmi, perintah `islandctl` di
terminal mana pun), jalankan di PowerShell **sebagai Administrator**:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\sign-msix.ps1 -Install
```

Skrip ini memakai sertifikat pengembangan (self-signed) yang hanya dipercaya di PC ini. Untuk
membagikan paket ke orang lain, tanda tangani dengan sertifikat code signing resmi
(`packaging\build-msix.ps1 -Pfx <file> -Publisher "CN=..."`).

| Aksi | Hasil |
|---|---|
| Klik pil / tahan sebentar | Expand / collapse |
| Klik album art (expanded) | Buka aplikasi sumber |
| Tombol ⏮ ⏯ ⏭ (expanded) | Kontrol media |
| Geser progress bar | Seek |
| Klik tengah | Putar / jeda |
| Scroll di atas island | Volume naik / turun (di atas timer: sisa waktu ±1 menit) |
| `Shift` + scroll | Maju / mundur 5 detik per langkah dalam lagu |
| Seret pil ke kiri/kanan | Sembunyikan aktivitas sementara (muncul lagi saat berubah, atau lewat menu) |
| Seret pil ke atas, atau `Ctrl+Alt+H` | [Sembunyikan island](docs/panduan.md#menyembunyikan-island): tinggal garis tipis yang tembus klik. Kursor diam di tepi atas = muncul sebentar; seret ke bawah = menetap |
| Seret file dari Explorer ke island | Masuk shelf; klik ubin = buka, seret ubin keluar = salin ke folder/app lain, tombol ⇪ = kode QR untuk [mengirim ke HP](docs/panduan.md#mengirim-file-ke-hp) lewat Wi-Fi yang sama, atau panel Bagikan Windows |
| Klik banner notifikasi | Buka app pengirim (kursor di atas banner menahannya) |
| Klik kanan | Menu (buka app, putar/jeda, stopwatch, timer, sembunyikan/tampilkan aktivitas, kosongkan shelf, banner notifikasi on/off, Pengaturan, keluar) |
| Ikon tray: klik / klik kanan | Settings, atau tampilkan island bila sedang disembunyikan / menu (Sembunyikan island, Pengaturan, Buka file config, Mulai bersama Windows, Keluar) |
| Kursor keluar dari island | Collapse otomatis setelah 1,6 detik |
| Sentuh / pena: ketuk | Buka app musik; saat terbuka, tekan tombol atau tutup |
| Sentuh / pena: tahan | Expand (pil kosong: menu); menutup sendiri 5 detik setelah sentuhan terakhir |
| Sentuh / pena: geser | Ke samping = sembunyikan aktivitas, ke atas = tutup kartu / banner, atau sembunyikan island |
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
  Windows, monitor (utama, ikuti app aktif, atau satu monitor pilihan), mode klik (buka/tutup island, atau seperti iPhone: klik = buka app musik, tahan =
  buka island), sembunyikan saat layar penuh, waktu auto-collapse, scroll volume, swipe, yang tetap muncul saat disembunyikan,
  pemberitahuan versi baru.
- **Media**, **HUD sistem** (15 sakelar), **Notifikasi** (panggilan, sembunyikan isi pesan,
  durasi banner, app yang dibisukan), **Privasi & Fokus**, **Shelf & Timer** (pilihan menit).
- **Aksesibilitas**: kurangi gerakan, kontras tinggi (garis tepi putih), ukuran teks — masing-
  masing bisa mengikuti Windows.

Semua pengaturan tersimpan di `%APPDATA%\DynamicIsland\config.toml` (berkomentar, bisa diedit
tangan; island memuat ulang saat file disimpan, dan file rusak tidak menghentikan island). Log
ada di `%LOCALAPPDATA%\DynamicIsland\island.log`.

### Pemberitahuan versi baru

Paling sering sekali sehari island menanyakan release terbaru ke GitHub. Bila ada versi yang lebih
baru, island menampilkan "Versi baru X tersedia"; klik untuk membuka halaman release di browser.
Island tidak mengunduh atau memasang apa pun sendiri: unduh Setup.exe atau ZIP dari halaman itu.
Pemberitahuan menunggu island senggang (tidak menyela alert lain, island yang terbuka, atau app
layar penuh). Matikan di Settings → Umum → Pembaruan (`general.check_updates = false`).

### API untuk app & skrip

Program milik Anda bisa menampilkan aktivitas sendiri (progress unduhan, build, skor, ojek, …) dan
alert di island, lengkap dengan tombol yang mengirim event balik. Contoh dengan CLI:

```powershell
.\target\release\islandctl.exe start build --icon download --title "Build proyek" --progress 0.3 --text 30% --button stop:Hentikan
```

```powershell
.\target\release\islandctl.exe update build --progress 0.8 --text 80%
```

```powershell
.\target\release\islandctl.exe end build
```

Protokol lengkap (JSON per baris lewat named pipe `\\.\pipe\dynamic-island-<USERNAME>`, hanya bisa
dibuka user yang sama) ada di [docs/api.md](docs/api.md); contoh PowerShell, Node.js, dan Python di
[examples/api](examples/api). Bisa dimatikan di Settings → Umum.

### HUD sistem

Island berubah sebentar menjadi HUD saat: volume atau mute berubah, mikrofon di-mute,
headset/perangkat audio tersambung, charger dicolok/dicabut, baterai lemah (20/10/5%), penghemat
energi aktif, Wi-Fi/Ethernet tersambung atau putus, brightness layar laptop berubah, Windows
dibuka dari lock screen (animasi gembok), Caps/Num Lock ditekan, mode pesawat menyala/mati,
Bluetooth atau Wi-Fi dinyalakan/dimatikan, lampu malam (Night light) menyala/mati, mode daya
berganti (hemat daya / seimbang / performa), dan baterai terisi penuh. HUD tidak menyela saat
island sedang dibuka atau saat ada app fullscreen; klik HUD untuk menutupnya.

**Hotspot seluler** tampil seperti Personal Hotspot iPhone selama menyala: cincin hijau di pil
plus jumlah perangkat yang tersambung; buka island untuk melihat detail, ketuk untuk membuka
pengaturan hotspot Windows.

### Notifikasi, privasi, Focus

- **Banner notifikasi**: notifikasi Windows baru tampil di island (ikon app, judul, isi) selama
  5 detik; banyak notifikasi mengantre. Panggilan masuk (Teams, WhatsApp, Discord, …) tampil
  sebagai banner dengan avatar inisial penelepon, tombol tolak (merah) dan angkat (hijau) seperti
  iPhone. Notifikasi yang Windows sendiri tidak tampilkan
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
cargo run --release -p island-app -- --demo --notch  # skenario yang sama dengan gaya notch
cargo run --release -p island-app -- --fake-media    # media palsu terus diputar (uji performa)
cargo run --release -p island-app -- --slowmo 0.2    # gerak lambat untuk menyetel animasi
cargo run --release -p island-app -- --no-notifications  # jangan baca notifikasi Windows
cargo run --release -p island-settings                    # aplikasi Settings
```

`DYNAMIC_ISLAND_CONFIG=<path>` memakai file config lain (pengujian); entri autostart Windows tidak
disentuh. Mode `--demo` memakai config bawaan dan tidak menyentuh file maupun registry.

Alat pengujian:

- `powershell -File tools\soak.ps1 -Minutes 1440`: soak test 24 jam (beban API + hot reload),
  mencatat memori, handle, dan objek GDI/USER ke CSV beserta trennya per jam. Boleh berjalan
  berdampingan dengan island biasa.
- `island.exe --fake-media --stats` dengan `ISLAND_PROFILE_STARTUP=1`: waktu tiap tahap startup.
- `island.exe --crash-test panic|seh`: menguji crash log (`%LOCALAPPDATA%\DynamicIsland\crashes`).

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
- Kirim ke HP memakai HTTP biasa di jaringan lokal (tidak dienkripsi) dan perlu izin Windows Firewall
  sekali. Wi-Fi yang mengisolasi perangkatnya (tamu, kampus) tidak bisa dipakai; gunakan hotspot laptop.
- Pengecekan versi baru hanya mengirim `GET` tanpa autentikasi ke
  `api.github.com/repos/febriosein/rust-island/releases/latest` dengan User-Agent generik
  `DynamicIsland` (tanpa versi, cookie, atau kredensial Windows), paling sering sekali sehari.
  Waktu cek terakhir disimpan di `%LOCALAPPDATA%\DynamicIsland\update-check.txt`. Mode `--demo`
  dan `--fake-media` tidak pernah mengecek.

## Struktur

```text
crates/island-anim       mesin spring analitik (Rust murni)
crates/island-core       aktivitas, scheduler, bentuk, tampilan, scene, teks ID/EN, versi semver (Rust murni)
crates/island-config     skema config.toml, template, simpan tanpa merusak komentar, hotkey (Rust murni)
crates/island-display    daftar monitor & pilihan monitor (dipakai island & Settings)
crates/island-ipc        protokol API: tipe, validasi, batas (Rust murni)
crates/island-providers  GSMTC (media), album art (WIC), level audio (WASAPI + FFT), HUD sistem,
                         notifikasi, privasi (ConsentStore), Focus, thumbnail file
crates/island-share      kirim file ke HP: QR, server HTTP di jaringan lokal, ZIP, halaman unduh
crates/island-app        jendela, renderer D3D11 + Direct2D, input, drag-and-drop & Bagikan,
                         penyimpanan status, config + hot reload, tray, autostart, server API,
                         cek versi baru (WinHTTP), main loop
crates/island-settings   aplikasi Settings (egui), exe terpisah
crates/island-sdk        klien Rust untuk API + CLI islandctl
crates/island-setup      installer per pengguna + uninstaller (packaging\build-dist.ps1)
examples/api/            contoh klien PowerShell, Node.js, Python
spikes/                  probe (media, notifikasi, system-probe untuk HUD)
docs/adr/                keputusan arsitektur & hasil pengukuran
```

## Test

```powershell
cargo test --workspace
```

Termasuk test render (dibandingkan dengan gambar acuan di `crates/island-app/tests/golden`) dan
fuzzing. Bila tampilan memang sengaja diubah, perbarui acuannya lalu periksa gambarnya:

```powershell
$env:ISLAND_UPDATE_GOLDEN = 1; cargo test -p island-app render_tests; Remove-Item Env:ISLAND_UPDATE_GOLDEN
```

## Font & pihak ketiga

Teks island memakai **Inter** (© The Inter Project Authors, lisensi SIL Open Font License 1.1),
di-embed ke `island.exe` dari `crates/island-app/assets/fonts/InterVariable.ttf`. Lisensinya ada di
[`crates/island-app/assets/fonts/LICENSE-Inter.txt`](crates/island-app/assets/fonts/LICENSE-Inter.txt)
dan ikut masuk paket MSIX. Inter dipilih karena paling mirip SF Pro (font iPhone). SF Pro sendiri
tidak dipakai: lisensi Apple hanya mengizinkannya untuk mockup UI di platform Apple. Bila Inter gagal
dimuat, island kembali ke Segoe UI Variable.

Kode QR dibuat dengan [`qrcodegen`](https://www.nayuki.io/page/qr-code-generator-library) (© Project
Nayuki, lisensi MIT).
