# Island untuk Windows

[![CI](https://github.com/febriosein/rust-island/actions/workflows/ci.yml/badge.svg)](https://github.com/febriosein/rust-island/actions/workflows/ci.yml)

Pil hitam di tengah atas layar Windows 11 yang berubah bentuk mengikuti apa yang sedang terjadi di PC: lagu
yang diputar, timer, volume, notifikasi, panggilan, dan file yang sedang Anda pindahkan. Terinspirasi Dynamic
Island di iPhone, ditulis dengan Rust.

<p align="center">
  <img src="docs/img/transisi-musik.gif" alt="Island berubah dari pil diam menjadi musik ringkas, terbuka menjadi kartu musik, berganti lagu, lalu kembali ringkas">
  <br>
  <sub>Pil diam → musik → kartu musik terbuka → ganti lagu → kembali ringkas</sub>
</p>

**Isi:** [Memasang](#memasang) · [Fitur](#fitur) · [Cara memakai](#cara-memakai) · [Pengaturan](#pengaturan) ·
[Privasi](#privasi) · [Bila ada masalah](#bila-ada-masalah) · [Untuk pengembang](#untuk-pengembang) ·
[Status proyek](#status-proyek)

## Memasang

Butuh Windows 11 64-bit (x64). Unduh dari halaman
[rilis terbaru](https://github.com/febriosein/rust-island/releases/latest):

| File | Cocok untuk |
|---|---|
| `DynamicIsland-<versi>-Setup.exe` | Kebanyakan orang. Terpasang untuk akun Anda saja, tanpa hak administrator, lengkap dengan uninstaller |
| `DynamicIsland-<versi>-Portable-x64.zip` | Tanpa instalasi. Ekstrak ke folder mana saja, lalu jalankan `island.exe` |

Windows SmartScreen bisa memperingatkan karena file ini belum ditandatangani: pilih **More info** → **Run
anyway**. Checksum-nya ada di `SHA256SUMS.txt`.

Setelah dijalankan, pil hitam muncul di tengah atas layar dan ikon kecil muncul di tray. Putar lagu untuk
mencobanya. Cara memperbarui dan menghapus ada di [panduan pengguna](docs/panduan.md#memasang).

> **Belum ada di 0.9.2:** [kirim file ke HP](#shelf-dan-kirim-file-ke-hp) dan
> [sembunyikan island](#sembunyikan-dan-tampilkan) dibuat setelah versi itu dirilis. Untuk memakainya
> sekarang, [bangun dari kode sumber](#untuk-pengembang).

## Fitur

### Musik dan video

<table align="center">
  <tr>
    <td align="center"><img src="docs/img/musik-compact.png" width="253" alt="Pil musik dengan sampul album di kiri dan visualizer di kanan"><br><sub>Ringkas: sampul album dan visualizer</sub></td>
    <td align="center"><img src="docs/img/musik-terbuka.png" width="424" alt="Kartu musik berisi judul lagu, artis, bar kemajuan, dan tombol mundur, jeda, maju"><br><sub>Terbuka: kemajuan lagu dan tombol kontrol</sub></td>
  </tr>
</table>

- Bekerja dengan Spotify, YouTube di browser, dan app lain yang mendukung kontrol media Windows.
- Putar, jeda, lagu sebelumnya dan berikutnya, serta geser bar untuk pindah posisi.
- Bar visualizer mengikuti suara yang sedang keluar, dengan warna dari sampul album.
- Saat lagu mulai, sampulnya terbang dari jendela app ke island.
- Klik sampul di kartu untuk membuka app-nya. Media yang dijeda tetap tampil 60 detik.

### Timer dan stopwatch

<p align="center">
  <img src="docs/img/timer-stopwatch.png" width="309" alt="Kapsul timer oranye 0:03 dengan gelembung stopwatch 0:02 di sebelahnya">
  <br>
  <sub>Dua aktivitas sekaligus: timer di pil, stopwatch di gelembung</sub>
</p>

- Timer dari menu klik kanan (1, 5, 10, atau 25 menit; pilihannya bisa diganti) atau `Ctrl+Alt+T`. Scroll di
  atasnya untuk menambah atau mengurangi 1 menit.
- Alarm berbunyi dan island terbuka sendiri sampai Anda menghentikannya.
- Timer dan stopwatch tetap berjalan setelah island ditutup atau PC dimulai ulang.
- Saat dua hal berjalan bersamaan, island terbelah menjadi pil dan gelembung. Yang ketiga mengantre. Geser pil
  ke samping untuk menyembunyikan satu aktivitas.

### Status sistem

<p align="center">
  <img src="docs/img/hud-sistem.png" width="704" alt="Delapan pil status: volume 60%, mengisi daya 76%, mode pesawat aktif, headphone terhubung, Bluetooth aktif, lampu malam aktif, mode daya performa, dan baterai lemah 10%">
</p>

Island melebar sebentar saat salah satu dari ini berubah:

| Kelompok | Yang ditampilkan |
|---|---|
| Suara | Volume, mute, mikrofon dimatikan, headset atau perangkat audio baru |
| Layar | Brightness, lampu malam |
| Daya | Charger dicolok atau dicabut, baterai lemah (20, 10, 5%), baterai penuh, penghemat energi, mode daya |
| Koneksi | Wi-Fi dan Ethernet tersambung atau putus, Bluetooth, mode pesawat |
| Lainnya | Caps Lock, Num Lock, Windows dibuka dari layar kunci |

**Hotspot seluler** tampil selama menyala, lengkap dengan jumlah perangkat yang tersambung. Setiap jenis bisa
dimatikan sendiri-sendiri di Pengaturan.

<p align="center">
  <img src="docs/img/hotspot.png" width="424" alt="Island terbuka menampilkan Hotspot seluler, 2 perangkat terhubung">
</p>

### Notifikasi dan panggilan

<table align="center">
  <tr>
    <td align="center"><img src="docs/img/notifikasi.png" width="380" alt="Banner notifikasi dari app Pesan: Budi, Sudah sampai? Aku tunggu di depan stasiun"><br><sub>Banner notifikasi Windows</sub></td>
    <td align="center"><img src="docs/img/panggilan.png" width="380" alt="Banner panggilan dari Andi dengan tombol merah dan hijau"><br><sub>Panggilan masuk</sub></td>
  </tr>
</table>

- Notifikasi Windows tampil 5 detik dengan ikon app, judul, dan isinya. Klik untuk membuka app-nya, dan
  arahkan kursor ke banner untuk menahannya. Yang datang beruntun tampil bergiliran.
- Panggilan masuk (Teams, WhatsApp, Discord, dan sejenisnya) memakai banner sendiri. Tombol **hijau membuka
  app-nya** supaya Anda bisa menjawab di sana; tombol **merah hanya menutup banner**, panggilannya tidak
  ditolak.
- Isi pesan bisa disembunyikan (berguna saat berbagi layar), dan app tertentu bisa dibisukan.
- Notifikasi yang tidak ditampilkan Windows, misalnya saat Jangan Ganggu, juga tidak muncul di island.

### Indikator privasi dan Focus

<p align="center">
  <img src="docs/img/privasi.png" width="253" alt="Pil musik dengan titik hijau di kanan, tanda kamera sedang dipakai">
</p>

- Titik di pil menyala selama dipakai: **hijau** untuk kamera, **oranye** untuk mikrofon, **merah** untuk
  perekaman layar. Pesan singkat muncul saat mulai.
- Saat sesi Focus Windows berjalan, banner notifikasi dibisukan, kecuali panggilan.

### Shelf dan kirim file ke HP

<table align="center">
  <tr>
    <td align="center"><img src="docs/img/shelf.png" width="380" alt="Kartu shelf berisi empat file dengan tombol bagikan dan kosongkan"><br><sub>Shelf: tempat singgah file</sub></td>
    <td align="center"><img src="docs/img/kirim-qr.png" width="380" alt="Kartu kirim dengan kode QR, nama file, ukuran, dan nama Wi-Fi"><br><sub>Pindai kode untuk mengunduhnya di HP</sub></td>
  </tr>
</table>

- Seret file atau folder ke island untuk menyimpannya sementara, lalu seret keluar ke folder atau app lain.
  Klik ubinnya untuk membuka file.
- Klik ikon bagikan, lalu pindai kode QR dengan kamera iPhone atau Android. File diunduh **langsung dari
  laptop** lewat Wi-Fi yang sama: tanpa internet, akun, atau app tambahan di HP.
- Beberapa file bisa diunduh satu per satu atau sekaligus sebagai ZIP. Folder dikirim sebagai ZIP, paling
  besar 4 GB.
- **Cara lain** membuka panel Bagikan Windows (Nearby Share, email, dan lainnya).

Saat pertama kali dipakai, Windows Firewall meminta izin: pilih **Izinkan**. Langkah lengkapnya ada di
[panduan](docs/panduan.md#mengirim-file-ke-hp).

### Sembunyikan dan tampilkan

<p align="center">
  <img src="docs/img/sembunyi-tampil.gif" width="600" alt="Pil digeser ke atas menjadi garis tipis, tab di belakangnya diklik, lalu pil muncul lagi saat kursor diam di tepi atas">
  <br>
  <sub>Geser ke atas untuk menyingkirkan island, diamkan kursor di tepi atas untuk memunculkannya</sub>
</p>

- Island menutupi tab yang ingin Anda klik? Geser pilnya ke atas. Yang tersisa hanya garis tipis, dan semua
  klik di sana sampai ke app di belakangnya.
- Diamkan kursor di garis itu untuk melihat island sebentar. Geser pil ke bawah agar ia menetap.
- `Ctrl+Alt+H` menyembunyikan dan menampilkan. Klik ikon tray juga menampilkannya lagi.
- Panggilan, alarm timer, dan baterai lemah tetap muncul sebentar. Ini bisa diubah menjadi semua atau tidak
  ada.
- Saat ada game atau video layar penuh, island bersembunyi sendiri.

### Tampilan dan aksesibilitas

<p align="center">
  <img src="docs/img/notch.png" width="424" alt="Kartu musik bergaya notch yang menempel ke tepi atas layar">
  <br>
  <sub>Gaya notch</sub>
</p>

- Dua gaya: **pil** yang mengambang, atau **notch** yang menempel ke tepi atas layar.
- Bisa tampil di monitor utama, di satu monitor pilihan, atau mengikuti app yang sedang aktif.
- Bahasa Indonesia dan Inggris, otomatis mengikuti Windows.
- Kurangi gerakan, kontras tinggi, dan ukuran teks. Ketiganya bisa mengikuti Windows.

### API untuk app dan skrip

<p align="center">
  <img src="docs/img/api.png" width="424" alt="Aktivitas dari skrip: Build proyek 62 persen, bar kemajuan, dan tombol Hentikan">
</p>

Program Anda bisa menampilkan aktivitasnya sendiri di island (unduhan, build, skor, dan lainnya), lengkap
dengan bar kemajuan dan sampai tiga tombol. Paling mudah lewat `islandctl`, yang ikut dalam installer dan ZIP:

```powershell
.\islandctl.exe start build --icon download --title "Build proyek" --progress 0.3 --text 30% --button stop:Hentikan
```

```powershell
.\islandctl.exe update build --progress 0.8 --text 80%
```

```powershell
.\islandctl.exe end build
```

Jalankan perintah itu dari folder tempat island terpasang. Protokolnya JSON lewat
named pipe yang hanya bisa dibuka akun Windows Anda: lihat [docs/api.md](docs/api.md), dan contoh PowerShell,
Node.js, serta Python di [examples/api](examples/api).

## Cara memakai

### Mouse

| Yang dilakukan | Hasilnya |
|---|---|
| Klik pil, atau tahan sebentar | Buka atau tutup island |
| Klik tengah | Putar atau jeda |
| Klik kanan | Menu: timer, stopwatch, sembunyikan, shelf, banner, Pengaturan, Keluar |
| Scroll | Volume (di atas timer: ±1 menit) |
| `Shift` + scroll | Maju atau mundur 5 detik dalam lagu |
| Geser pil ke kiri atau kanan | Sembunyikan aktivitas itu sementara |
| Geser pil ke atas | Sembunyikan island |
| Seret file ke pil | Simpan di shelf |
| Kursor meninggalkan island | Menutup sendiri setelah 1,6 detik |

Ingin seperti iPhone, klik membuka app musik dan tahan membuka island? Pilih di **Pengaturan → Umum**.

### Layar sentuh dan pena

| Gerakan | Hasilnya |
|---|---|
| Ketuk | Buka app musiknya; untuk timer dan lainnya, buka island |
| Tahan | Buka island; pada pil kosong, buka menu |
| Geser ke samping | Sembunyikan aktivitas itu sementara |
| Geser ke atas | Tutup kartu atau banner; pada pil, sembunyikan island |
| Ketuk garis di tepi atas | Munculkan island selama 5 detik |

### Pintasan keyboard

| Pintasan | Fungsi |
|---|---|
| `Ctrl+Alt+H` | Sembunyikan atau tampilkan island |
| `Ctrl+Alt+I` | Buka atau tutup island |
| `Ctrl+Alt+S` | Mulai atau hentikan stopwatch |
| `Ctrl+Alt+T` | Mulai atau jeda timer, hentikan alarm |
| `Ctrl+Alt+F` | Tampilkan angka FPS |
| `Ctrl+Alt+Q` | Keluar |

Semuanya bisa diganti atau dimatikan di **Pengaturan → Hotkey**.

### Ikon tray

Klik membuka Pengaturan, atau menampilkan island bila sedang disembunyikan. Klik kanan membuka menu:
Pengaturan, Sembunyikan island, Buka file config, Mulai bersama Windows, Mulai ulang island, dan Keluar.

## Pengaturan

<p align="center">
  <img src="docs/img/pengaturan.png" width="560" alt="Jendela Pengaturan, halaman Umum: bahasa, mulai bersama Windows, pembaruan, monitor, dan gaya">
</p>

Buka lewat ikon tray, menu klik kanan, atau dengan menjalankan island sekali lagi. Perubahan langsung berlaku.

| Halaman | Isinya |
|---|---|
| Umum | Bahasa, mulai bersama Windows, pembaruan, monitor, gaya, perilaku klik, waktu menutup, yang tetap muncul saat disembunyikan, API |
| Media | Visualizer, sampul yang terbang, lama media dijeda tetap tampil |
| HUD sistem | 15 sakelar, satu untuk tiap jenis status |
| Notifikasi | Banner, panggilan, isi pesan, lama tampil, app yang dibisukan |
| Privasi & Fokus | Titik indikator, pesan saat kamera atau mikrofon dipakai, bisukan banner saat Focus |
| Shelf & Timer | Shelf, bunyi alarm, pilihan menit |
| Hotkey | Ganti atau matikan pintasan |
| Aksesibilitas | Kurangi gerakan, kontras tinggi, ukuran teks |
| Tentang | Versi dan kembalikan ke bawaan |

Semuanya tersimpan di `%APPDATA%\DynamicIsland\config.toml`. File itu berisi penjelasan dan bisa diedit
langsung; island memuat ulang begitu disimpan.

## Privasi

Tanpa akun, iklan, atau telemetri.

- **Internet:** hanya untuk mengecek versi baru ke GitHub, paling sering sekali sehari, tanpa data pribadi.
  Island tidak mengunduh atau memasang apa pun sendiri. Bisa dimatikan di Pengaturan → Umum.
- **Suara:** visualizer hanya membaca tingkat suara di memori. Tidak ada yang direkam.
- **Kamera dan mikrofon:** island membaca catatan pemakaian dari Windows dan tidak pernah membukanya.
- **Notifikasi:** isinya hanya ditampilkan, tidak disimpan atau dicatat.
- **Keyboard:** hanya Caps Lock dan Num Lock yang diperiksa.
- **File:** hanya keluar dari PC bila Anda membagikannya. Kirim ke HP memakai koneksi lokal yang **tidak
  dienkripsi**, jadi hindari Wi-Fi umum untuk file rahasia.

Selengkapnya di [kebijakan privasi](docs/privasi.md).

## Bila ada masalah

| Masalah | Coba |
|---|---|
| Island tidak terlihat | Klik ikon tray; island mungkin sedang disembunyikan, atau ada app layar penuh |
| Lagu tidak muncul | App harus mendukung kontrol media Windows (tombol media di keyboard berfungsi) |
| Banner notifikasi tidak muncul | Notifikasinya harus tampil juga sebagai pop-up Windows, bukan saat Jangan Ganggu |
| HP tidak bisa membuka kode QR | Pakai Wi-Fi yang sama, izinkan *island* di Windows Firewall, matikan VPN di HP |
| Island macet | Klik kanan ikon tray → **Mulai ulang island** |

Masalah lain ada di [panduan pengguna](docs/panduan.md#bila-ada-masalah). Log tersimpan di
`%LOCALAPPDATA%\DynamicIsland\island.log`. Laporkan bug di
[GitHub Issues](https://github.com/febriosein/rust-island/issues).

## Untuk pengembang

Butuh [Rust](https://rustup.rs) stable terbaru (toolchain MSVC) dan Visual Studio Build Tools dengan komponen
C++.

```powershell
cargo build --release
```

```powershell
.\target\release\island.exe
```

```powershell
cargo test --workspace
```

Untuk melihat semua tampilan tanpa menunggu kejadian sungguhan, jalankan skenario otomatisnya:

```powershell
.\target\release\island.exe --demo
```

Island digambar dengan Direct3D 11, Direct2D, dan DirectComposition, dan animasinya memakai pegas (spring).
Di laptop uji, island memakai 41–49 MB memori dan CPU 0% saat diam
([pengukurannya](docs/adr/0013-polish-rilis.md)).

| Crate | Isi |
|---|---|
| `island-app` | Jendela, renderer, input, shelf, tray, hot reload, server API |
| `island-core` | Aktivitas, antrean, bentuk, tata letak, dan teks ID/EN (Rust murni) |
| `island-anim` | Mesin spring (Rust murni) |
| `island-config` | Skema `config.toml` dan penyimpanannya (Rust murni) |
| `island-providers` | Media, level suara, status sistem, notifikasi, privasi, Focus |
| `island-share` | Kirim ke HP: QR, server HTTP lokal, ZIP, halaman unduh |
| `island-display` | Daftar dan pilihan monitor |
| `island-ipc`, `island-sdk` | Protokol API, klien Rust, dan `islandctl` |
| `island-settings` | Aplikasi Pengaturan (egui) |
| `island-setup` | Installer dan uninstaller |

Dokumen lain:

- [Panduan pengembangan](docs/pengembangan.md): opsi uji, installer, rilis lewat tag, Microsoft Store, MSIX
- [API](docs/api.md) dan [keputusan arsitektur](docs/adr)
- [Rencana proyek](PLAN.md) dan [checklist uji rilis](docs/uji-rilis-1.0.md)
- [Analisis gerak Dynamic Island iPhone](docs/analisis-dynamic-island.md), dasar ukuran dan animasinya

## Status proyek

Versi **0.9.2**, kandidat rilis menuju 1.0. Semua fitur di atas sudah dibuat dan lolos test otomatis. Yang
masih perlu dicoba dengan perangkat sungguhan antara lain kirim file ke iPhone, panggilan masuk, layar sentuh
dan pena, serta dua monitor. Daftarnya ada di [checklist uji rilis](docs/uji-rilis-1.0.md).

Berikutnya: island yang menyingkir sendiri, misalnya hanya tampil saat ada aktivitas atau diatur per app
([rencananya](docs/rencana-sembunyi-tampil.md)).

## Lisensi dan pihak ketiga

Repositori ini belum memuat lisensi, jadi izin untuk memakai ulang kodenya belum diberikan.

- Font **Inter** (© The Inter Project Authors),
  [SIL Open Font License 1.1](crates/island-app/assets/fonts/LICENSE-Inter.txt).
- Kode QR dibuat dengan [`qrcodegen`](https://www.nayuki.io/page/qr-code-generator-library) (© Project Nayuki),
  lisensi MIT.

Proyek ini tidak berafiliasi dengan Apple atau Microsoft. Dynamic Island dan iPhone adalah merek dagang Apple
Inc.; Windows adalah merek dagang Microsoft. Semua gambar di halaman ini memakai data contoh.
