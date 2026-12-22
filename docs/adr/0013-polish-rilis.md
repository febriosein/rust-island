# ADR 0013 — Polish & rilis: crash, performa, soak test, MSIX

- Status: **Diterima** (Fase 8) — versi **0.9.0** (kandidat rilis)
- Tanggal: 19 Desember 2026

## Keputusan

### Penanganan crash

- Hook panic menulis `%LOCALAPPDATA%\DynamicIsland\crashes\crash-<unix>.log` (versi, argumen,
  pesan, lokasi, thread, backtrace) sebelum proses berhenti (`panic = "abort"` di rilis).
- `SetUnhandledExceptionFilter` untuk exception native (access violation di driver/COM): log
  dengan kode & alamat + **minidump** (`MiniDumpNormal | MiniDumpWithThreadInfo`, ±90 KB). Proses
  berhenti tanpa dialog "berhenti bekerja".
- Saat island dijalankan lagi (mode normal), crash yang belum dilihat ditampilkan sekali sebagai
  alert "Island sempat berhenti tak terduga". Maksimal 5 crash disimpan.
- `--crash-test panic|seh` untuk menguji. Hasil uji: log panic dengan backtrace, log + minidump
  89 KB untuk `0xC0000005`. File uji dihapus lagi.
- Restart otomatis setelah crash **tidak** dibuat. Island yang langsung muncul lagi bisa crash
  berulang tanpa henti; sebaliknya pengguna diberi tahu di startup berikutnya.

### Performa (pass)

| Target (§9 PLAN) | Hasil | Catatan |
|---|---|---|
| RAM (working set) < 60 MB | **41–49 MB** private working set (angka Task Manager) | Working set total ±80 MB termasuk ±40 MB halaman DLL bersama (driver grafis, sistem) |
| Startup < 300 ms | **103–138 ms** sampai frame pertama (file di cache) | Saat dingin tepat setelah build: 293–524 ms. Tahap terbesar: renderer D3D11/DComp/D2D 70–90 ms |
| CPU musik + visualizer < 1% | 0,47% | – |
| CPU idle 0% | 0% (semua thread terblokir) | – |
| CPU per frame < 2 ms | rata-rata 0,73–1,0 ms | – |
| Frame drop 0 | 2–7 dari ±5800 (≤ 0,1%) | Frame sebelum jeda terburuk hanya memakai 0,5–0,75 ms CPU island → jeda 32–42 ms berasal dari luar (penjadwalan OS / DWM / GPU dipakai proses lain) |

- Statistik frame kini mencatat waktu dan CPU frame sebelum jeda terburuk. Startup bisa diprofil
  per tahap dengan `ISLAND_PROFILE_STARTUP=1` + `--stats`.
- Pemangkasan working set saat idle (`EmptyWorkingSet`) **tidak** dipakai: target sudah
  terpenuhi, dan page fault saat animasi berikutnya bisa membuat frame terlambat.

### Soak test

- `tools/soak.ps1 -Minutes N`: island `--fake-media` dengan beban terus-menerus (start/update/end
  aktivitas API tiap ±150 ms dengan tombol, alert berkala, hot reload config berkala), sambil
  mencatat private bytes, working set, handle, dan objek GDI/USER tiap 10 dtk ke CSV. Ringkasan
  berisi tren per jam (regresi linear setelah 2 menit pemanasan).
- Island uji punya config, folder data, dan nama pipe sendiri serta tanpa hotkey, jadi aman
  berdampingan dengan island biasa: bebannya tidak nyasar ke sana, dan `Ctrl+Alt+Q` tidak ikut
  menutup island uji. Bila island uji berhenti sendiri, folder datanya disimpan dan ekor log-nya
  (alasan keluar) ditampilkan.
- Hasil: lihat tabel di bawah. Soak 24 jam dijalankan pengguna dengan `-Minutes 1440`.

### Paket MSIX

- `packaging/AppxManifest.xml` + `build-msix.ps1` (build rilis, susun paket, ikon digambar skrip,
  `makeappx pack`) + `sign-msix.ps1` (sertifikat self-signed untuk pemakaian pribadi, tanda tangan,
  `-Install`: percayai di TrustedPeople + `Add-AppxPackage`, butuh Administrator).
- Isi paket: `island.exe` (+ StartupTask), `island-settings.exe` (entri Start sendiri), dan
  `islandctl.exe` (alias `islandctl` di terminal).
- `FileSystemWriteVirtualization` & `RegistryWriteVirtualization` dimatikan
  (`unvirtualizedResources`) agar `config.toml`, log, dan crash tetap di folder asli yang bisa
  dibuka editor lain.
- Mode terpaket dideteksi dengan `GetCurrentPackageFamilyName`. **Autostart** memakai
  `StartupTask` (entri Run tidak bisa menjalankan exe di WindowsApps), dan entri Run versi portable
  dihapus agar island tidak dimulai dua kali.
- Notifikasi **tidak** diubah ke event `NotificationChanged` meski paket punya identity: pemicu
  toast (ADR 0010) sudah real-time dan sudah teruji. Capability `userNotificationListener` tetap
  dideklarasikan.
- Sertifikat: self-signed untuk pemakaian sendiri. Membagikan paket ke orang lain butuh sertifikat
  code signing resmi (keputusan & biaya pengguna).
- Paket 0.9.0 berhasil dibuat (6,5 MB, skema manifest lolos validasi `makeappx`). **Belum**
  ditandatangani/di-install di mesin pengembangan: proses itu mengubah penyimpanan sertifikat
  komputer, sehingga dijalankan oleh pengguna.

### Fidelitas animasi

- Preset spring island (respons 0,20–0,55 dtk, damping 0,65–1,0) sudah dalam rentang default
  SwiftUI (`.spring` 0,55/0,825, `.bouncy`, `.snappy`). Penyetelan frame-demi-frame terhadap iPhone
  sungguhan **butuh rekaman layar iPhone** sebagai acuan; ditunda sampai rekaman tersedia
  (`--slowmo` sudah ada untuk membandingkan).

### Dokumentasi pengguna

- `docs/panduan.md`: memasang (portable & MSIX), pemakaian sehari-hari, Pengaturan, privasi,
  pemecahan masalah, uninstall.

### Rilis

- Versi workspace dinaikkan ke **0.9.0**. Rilis **1.0** setelah uji nyata pengguna atas daftar
  "belum diuji" di ADR 0007–0012 (hardware, panggilan, drag-drop, tray/autostart, MSIX
  terpasang).

## Hasil soak test

Soak 12 menit (72 sampel, beban API + alert + hot reload ukuran teks), mesin pengembangan:

| Metrik | Awal → akhir | Pola |
|---|---|---|
| Private bytes | 72,7 → 80,8 MB | datar 76,4 MB pada menit 1–5, naik bertahap ke 81,1, lalu **turun** ke 78,8 (menit 11) |
| Handle | 699 → 711 | naik-turun 681–711 (thread & pipe koneksi `islandctl` datang dan pergi) |
| GDI / USER | 7 → 7 / 15 → 16 | stabil |
| Island berhenti | tidak | – |

Regresi linear 12 menit memberi +30 MB/jam untuk private bytes, tetapi deretnya tidak monoton
(sempat turun 2,3 MB). Kenaikan bertahap bertepatan dengan hot reload ukuran teks, yang membuat
format DirectWrite baru (cache font per ukuran). Kesimpulan: **belum ada bukti kebocoran, tetapi
12 menit terlalu pendek untuk memastikannya**. Soak 24 jam (`tools/soak.ps1 -Minutes 1440`) perlu
dijalankan sebelum rilis 1.0; bila trennya tetap naik, periksa cache format/glyph DirectWrite
dan cache gambar API lebih dulu.
