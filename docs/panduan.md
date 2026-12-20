# Panduan pengguna Dynamic Island untuk Windows

Island adalah pil hitam di tengah atas layar yang berubah bentuk mengikuti apa yang sedang
terjadi di PC: lagu yang diputar, timer, volume, notifikasi, panggilan, dan lainnya, seperti
Dynamic Island di iPhone.

## Memasang

**Versi portable** (tanpa instalasi):

1. Build sekali: `cargo build --release` (butuh Rust & Visual Studio Build Tools, lihat README).
2. Jalankan `target\release\island.exe`. Ikon pil kecil muncul di tray.
3. Agar berjalan otomatis saat masuk Windows: klik kanan ikon tray → **Mulai bersama Windows**.

**Paket MSIX** (muncul di Start, bisa di-uninstall dari Pengaturan → Aplikasi):

1. Buka PowerShell **sebagai Administrator** di folder proyek.
2. `powershell -ExecutionPolicy Bypass -File packaging\sign-msix.ps1 -Install`
   Skrip ini membuat sertifikat pengembangan, menandatangani paket, membuat Windows
   memercayai sertifikat itu (hanya di PC ini), lalu memasang paketnya.
3. Buka **Dynamic Island** dari Start. Perintah `islandctl` juga tersedia di terminal.

Jangan menjalankan versi portable dan versi MSIX bersamaan. Yang kedua hanya akan membuka
Pengaturan milik yang pertama.

## Sehari-hari

| Yang Anda lakukan | Yang terjadi |
|---|---|
| Putar lagu / video (Spotify, YouTube di browser, …) | Album art + bar visualizer; klik untuk kontrol lengkap |
| Klik pil | Buka / tutup island (atau buka app musik, bila memilih mode iPhone) |
| Tahan pil sebentar | Buka island |
| Geser pil ke kiri/kanan | Sembunyikan aktivitas itu sementara |
| Scroll di atas island | Ubah volume (di atas timer: ±1 menit) |
| Klik tengah | Putar / jeda |
| Klik kanan pil | Menu: stopwatch, timer, sembunyikan, shelf, banner, Pengaturan, Keluar |
| Seret file ke island | Disimpan sementara di **shelf**; seret keluar lagi, buka, atau bagikan (Nearby Share) |
| `Ctrl+Alt+S` / `Ctrl+Alt+T` | Stopwatch / timer (pintasan bisa diganti) |
| `Ctrl+Alt+Q` | Keluar |

Island juga muncul sendiri sebentar saat volume, brightness, mikrofon, headset, charger,
baterai, Wi-Fi, Bluetooth, mode pesawat, lampu malam, mode daya, atau Caps Lock berubah, saat
Windows dibuka dari layar kunci, saat ada notifikasi atau panggilan masuk, dan saat
kamera/mikrofon/perekam layar mulai dipakai (titik hijau, oranye, atau merah di pil). Selama
hotspot seluler menyala, cincin hijau dan jumlah perangkat tampil di island. Saat ada game atau
video layar penuh, island bersembunyi.

## Pengaturan

Buka dengan klik ikon tray, menu klik kanan → **Pengaturan…**, atau menjalankan island lagi.
Semua perubahan langsung berlaku. Hal yang sering diubah:

- **Umum**: bahasa, mulai bersama Windows, perilaku klik, waktu menutup otomatis.
- **Notifikasi**: matikan banner, sembunyikan isi pesan (berguna saat berbagi layar), bisukan
  app tertentu.
- **Hotkey**: ganti atau matikan pintasan.
- **Aksesibilitas**: kurangi gerakan, kontras tinggi, ukuran teks.

Pengaturan disimpan di `%APPDATA%\DynamicIsland\config.toml`. File ini bisa diedit dengan editor
teks apa pun (berisi penjelasan), dan island memuat ulang saat file disimpan. Hapus file itu untuk
kembali ke pengaturan bawaan.

## Privasi

- Island tidak mengirim apa pun ke internet.
- Suara untuk visualizer hanya dibaca di memori sebagai 5 angka, tidak pernah direkam.
- Isi notifikasi hanya ditampilkan, tidak disimpan atau dicatat.
- Indikator kamera/mikrofon hanya membaca catatan pemakaian dari Windows; island tidak pernah
  membuka kamera atau mikrofon.
- Dari keyboard, hanya Caps Lock & Num Lock yang diperiksa.
- API untuk app & skrip hanya bisa dipakai program milik Anda di PC ini (bisa dimatikan).

## Bila ada masalah

| Masalah | Coba |
|---|---|
| Lagu tidak muncul | App harus mendukung kontrol media Windows (tombol media di keyboard berfungsi). Di browser, pastikan tab memutar suara. |
| Banner notifikasi tidak muncul | Notifikasi itu harus muncul juga sebagai pop-up Windows (bukan saat Jangan Ganggu / Focus). Cek Pengaturan → Notifikasi. |
| Hotkey tidak bekerja | Mungkin dipakai app lain (island menampilkan pesan); ganti di Pengaturan → Hotkey. |
| Island tidak terlihat | Cek tray: mungkin sedang **dijeda**, atau ada app layar penuh. |
| Island berhenti sendiri | Saat dijalankan lagi island memberi tahu; laporannya ada di `%LOCALAPPDATA%\DynamicIsland\crashes`. Log umum: `%LOCALAPPDATA%\DynamicIsland\island.log`. |
| Config rusak setelah diedit | Island menampilkan "Config tidak valid" dan tetap memakai pengaturan terakhir; perbaiki atau hapus filenya. |

## Menghapus

- Portable: klik kanan ikon tray → matikan **Mulai bersama Windows** → Keluar, lalu hapus folder.
- MSIX: Pengaturan → Aplikasi → Dynamic Island → Uninstall.
- Sisa data (opsional): hapus `%APPDATA%\DynamicIsland` dan `%LOCALAPPDATA%\DynamicIsland`.
