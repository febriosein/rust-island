# ADR 0011 — Settings & integrasi OS: config, hot reload, tray, autostart, bahasa, aksesibilitas

- Status: **Diterima** (Fase 6)
- Tanggal: 19 Desember 2026

## Keputusan

### Config TOML (`island-config`, Rust murni)

- File: `%APPDATA%\DynamicIsland\config.toml`. Path bisa diganti dengan variabel lingkungan
  `DYNAMIC_ISLAND_CONFIG`, yang dipakai untuk pengujian agar config pengguna tidak tersentuh.
- Bagian: `general` (bahasa, autostart), `island` (mode klik, sembunyi saat fullscreen,
  auto-collapse, scroll volume, swipe), `media`, `hud` (10 sakelar), `notifications` (aktif,
  panggilan, tampilkan isi, durasi, app dibisukan), `privacy`, `focus`, `shelf`, `timer`
  (suara, pilihan menit), `hotkeys`, `accessibility`.
- Semua kolom punya default (`#[serde(default)]`). File boleh berisi sebagian saja; kolom yang
  tidak dikenal diabaikan; nilai di luar batas dirapikan (`sanitized`).
- File baru ditulis dari template berkomentar (bahasa Indonesia). Test memastikan template ==
  default dan setiap kolom tercantum.
- **Simpan tanpa merusak komentar**: `toml_edit`. Nilai baru disisipkan ke dokumen yang ada;
  dekorasi (komentar sebaris, spasi), urutan, dan kolom asing tetap utuh. File ditulis lewat file
  `.tmp` lalu di-rename.
- File rusak saat mulai → island memakai default dan menampilkan alert "Config tidak valid".
  Saat hot reload, config terakhir yang valid tetap dipakai.
- File yang tidak bisa dibaca bukan file kosong: file yang sedang dikunci app lain dicoba lagi (±10 dtk),
  dan file yang bukan UTF-8 dilaporkan tidak valid. Keduanya tidak mengembalikan pengaturan ke bawaan.
- Menyimpan di atas file yang tidak valid menyalinnya dulu ke `config.toml.bak`, supaya satu salah
  ketik tidak menghilangkan semua pengaturan.

### Hot reload

- Thread latar `FindFirstChangeNotificationW` pada folder config (tanpa polling). Setelah ada
  perubahan: tunggu 150 ms agar tulisan editor selesai, lalu baca ulang. Hanya diproses bila isi
  file berubah.
- Semua aspek berlaku langsung: bahasa, perilaku, hotkey (didaftarkan ulang hanya bila berubah),
  aksesibilitas, autostart, shelf. Menu klik kanan yang mengubah config (banner on/off,
  autostart) menulis ke file yang sama, sehingga Settings dan file selalu sinkron.

### Aplikasi Settings (`island-settings.exe`, egui 0.38)

- **Proses & exe terpisah**, bukan `island.exe --settings` seperti rencana awal: egui/glow
  menambah ±10 MB kode yang tidak perlu dimuat island yang selalu berjalan.
- 9 halaman: Umum, Media, HUD sistem, Notifikasi, Privasi & Fokus, Shelf & Timer, Hotkey,
  Aksesibilitas, Tentang. Teks dalam bahasa yang sama dengan island. Memakai font Segoe UI
  Variable dan tema terang/gelap mengikuti Windows.
- **Tanpa tombol Simpan**: perubahan ditulis 300 ms setelah sentuhan terakhir, dan island
  langsung menerapkannya. Perubahan file dari luar dimuat ulang tiap 1,5 dtk bila tidak ada
  editan lokal.
- Hotkey: ketik atau "Rekam" (kombinasi berikutnya yang ditekan), divalidasi langsung.
  Kombinasi yang sedang dipakai island sendiri tidak bisa direkam ulang, karena tombolnya
  ditangkap Windows untuk island.
- Dibuka dari: klik kiri ikon tray, menu tray / menu island "Pengaturan…", atau menjalankan
  `island.exe` lagi saat island sudah berjalan (instance kedua mengirim `WM_APP+4` ke instance
  pertama). Satu instance: Settings yang sudah terbuka dibawa ke depan; bila jendela pertama masih
  dibuka (mis. klik ganda di tray), proses kedua menunggunya paling lama 5 dtk. `--page <nama>`
  membuka halaman tertentu. Jika `island-settings.exe` tidak ada, `config.toml` dibuka di editor.

### Tray icon

- `Shell_NotifyIconW` (versi 4) pada jendela visual. Ikonnya digambar sendiri: pil + titik,
  putih di taskbar gelap, hitam di taskbar terang (`SystemUsesLightTheme`), dibuat ulang saat
  tema berubah. Ukurannya mengikuti DPI (`SM_CXSMICON`), dan dipasang lagi saat Explorer
  dimulai ulang (`TaskbarCreated`).
- Klik kiri (`NIN_SELECT`; `WM_LBUTTONUP` dari klik yang sama diabaikan) = Settings. Klik kanan = menu: Pengaturan…, Jeda island (island disembunyikan,
  alert & banner berhenti; diganti "Sembunyikan island" di [ADR 0022](0022-sembunyi-tampil.md)), Buka file config, Mulai bersama Windows (✓), Keluar.

### Autostart

- `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, nilai `DynamicIsland` =
  `"<path>\island.exe"`. Sumber kebenarannya `general.autostart` di config; registry hanya
  ditulis bila berbeda. Mode `--demo` / `--fake-media` dan config lewat `DYNAMIC_ISLAND_CONFIG`
  tidak menyentuh registry. Test memakai
  kunci uji sendiri (`HKCU\Software\dynamicrust-test`), bukan kunci Run sungguhan. Versi MSIX
  nanti memakai StartupTask (Fase 8).

### Bahasa ID/EN

- Teks island ada di `island_core::i18n` (tabel `Strings` + fungsi berformat untuk jumlah file,
  menit, dll.). Bahasa aktif disimpan per thread: UI thread mengaturnya, dan test di thread lain
  tidak terpengaruh.
- **Otomatis** = Indonesia bila bahasa tampilan Windows Indonesia **atau region Windows
  Indonesia** (`GetUserDefaultGeoName` = "ID"), selain itu Inggris. Region ikut diperhitungkan
  karena banyak pengguna di Indonesia memakai Windows berbahasa Inggris. Mesin pengembangan:
  UI en-US, region ID → Indonesia.

### Aksesibilitas

- Kurangi gerakan: config `system|on|off`. `system` mengikuti "Animation effects" Windows.
- **Kontras tinggi**: `system` mengikuti tema kontras Windows (`SPI_GETHIGHCONTRAST`). Saat
  aktif, shader menggambar garis tepi putih 1,5 DIP di sisi dalam pil (SDF yang sama, tanpa
  geometri tambahan), dan teks/ikon redup dibuat ≥ 95% opak.
- **Ukuran teks**: faktor "Text size" Windows (`UISettings.TextScaleFactor`) × pengali config,
  dibatasi 0,85–1,3×. Lebih dari itu, tata letak pil yang ukurannya tetap mulai terpotong. Format
  DirectWrite dibuat ulang hanya saat skalanya berubah.
- Semua dibaca ulang saat `WM_SETTINGCHANGE` dan saat renderer dibuat ulang.

### Output & log

- Rilis memakai `windows_subsystem = "windows"`, jadi tidak ada jendela konsol saat autostart.
  Bila dijalankan dari terminal, output diarahkan ke konsol induk (`AttachConsole`); selain itu
  ke `%LOCALAPPDATA%\DynamicIsland\island.log` (dipotong pada 512 KB).

## Pengujian

- `island-config` (11): template == default & lengkap, file sebagian + kolom asing, batas nilai,
  simpan mempertahankan komentar, nama app dibisukan, buat-dari-template/simpan/muat/rusak,
  hotkey parse/format/error, bahasa otomatis.
- `island-app` (+6 test config, +2 sistem): sakelar HUD; app dibisukan, isi disembunyikan,
  durasi banner, panggilan dimatikan; mode klik `open_app` (klik = buka app, tahan = expand);
  scroll/swipe/visualizer/fullscreen; jeda island & menu dalam bahasa Inggris; menu menulis
  config; validasi hotkey; preset timer dari config; ikon tray; autostart pada kunci uji.
- Nyata (config sementara via `DYNAMIC_ISLAND_CONFIG`): Settings berjalan, tampilannya sudah
  diperiksa lewat tangkapan layar (4 halaman, ID & EN), dan file config dibuat dari template.
  Island + hot reload: bahasa → EN, kontras tinggi (garis tepi muncul), teks 1,3×, visualizer
  mati diterapkan tanpa restart. File dirusak → alert "Invalid config", island tetap jalan.
  Menu tray tampil.
- Belum diuji dengan aksi nyata: tray icon di taskbar pengguna, autostart sungguhan setelah login,
  tema kontras tinggi Windows, "Text size" Windows, instance kedua membuka Settings.

## Performa

| Skenario | Hasil |
|---|---|
| `--fake-media` CPU | 0,47% satu core (Fase 5: 0,42%; selisihnya dalam batas variasi) |
| RAM `--fake-media` | ±85 MB working set / 71 MB private (tidak berubah; Settings proses terpisah) |
| `--demo` | ±5750 frame, 2–14 terlewat; frame terburuk 28–42 ms di waktu acak (t=21, t=71), bukan di titik tetap, jadi kemungkinan besar beban sistem lain |
| `island.exe` / `island-settings.exe` | 2,1 MB / 12 MB |
