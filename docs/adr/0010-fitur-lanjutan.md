# ADR 0010 — Fitur lanjutan: notifikasi, privasi, Focus, shelf, timer persisten

- Status: **Diterima** (Fase 5)
- Tanggal: 19 Desember 2026

## Keputusan

### Mirror notifikasi (banner)

- Sumber: `UserNotificationListener` tanpa package identity (ADR 0004). Event
  `NotificationChanged` tidak tersedia tanpa identity, jadi daftar notifikasi harus dibaca ulang.
- **Pengukuran:** satu `GetNotificationsAsync` memakan ±17 ms, dan biayanya hampir tetap
  walaupun isinya hanya 8 notifikasi. Polling tiap 1,5 dtk menaikkan CPU island dari 0,42% menjadi
  1,0–3,8% satu core. Ini ditolak.
- Percobaan yang gagal: memantau `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db*`
  dengan `ReadDirectoryChangesW` tidak menghasilkan event apa pun saat toast masuk (database
  ditulis lewat handle yang tetap terbuka). Hook `EVENT_OBJECT_SHOW` juga tidak terpicu.
- **Dipilih:** WinEvent hook out-of-context yang **dibatasi ke proses ShellExperienceHost**, hanya
  untuk `EVENT_OBJECT_UNCLOAKED` dan `EVENT_OBJECT_LOCATIONCHANGE` pada jendela
  `Windows.UI.Core.CoreWindow` "New notification" (keduanya terlihat saat toast muncul atau
  bertumpuk). Daftar hanya dibaca 250 ms setelah event itu. Hasilnya: CPU kembali **0,42%**, dan
  banner muncul ±0,3 dtk setelah toast.
- **Pelengkap (22 Desember 2026):** toast yang datang selagi toast lain masih tampil tidak memicu
  event apa pun. Windows mengantrekannya, dan toast pertama bisa bertahan 20–50 dtk saat pengguna
  tidak menyentuh PC, sehingga banner berikutnya hilang (lebih tua dari 15 dtk ketika akhirnya
  terbaca). Karena itu, **selama jendela toast terlihat** daftar dibaca tiap 1 dtk, lalu tiap 5 dtk
  setelah 30 dtk. Tanpa toast di layar tetap tidak ada polling.
- Hanya notifikasi yang belum pernah terlihat dan dibuat kurang dari 15 dtk lalu yang dijadikan
  banner. Notifikasi yang masuk diam-diam (banner app dimatikan, Do Not Disturb) tidak dibuat
  banner, sama seperti di Windows. Jika ShellExperienceHost tidak ada, provider polling tiap 3 dtk;
  host dicek ulang tiap 30 dtk (restart Explorer).
- Tampilan: banner 380×76 DIP berisi ikon app, nama app, judul, dan isi (elipsis). Ikonnya diambil
  dari daftar aplikasi Windows (`shell:AppsFolder\<AppUserModelId>`, sumber ikon menu Start) dan
  tepi transparannya dipotong. `AppDisplayInfo.GetLogo` hanya cadangan: untuk app biasa (Edge,
  Chrome, Telegram) hasilnya kosong, dan untuk app Store berupa ubin dengan ikon kecil di tengah.
  Bila keduanya tidak ada, dipakai lonceng. Durasinya 5 dtk, dan **bertahan selama kursor di
  atasnya**. Klik banner membuka app pengirim.
- Antrean: banner yang sedang tampil tidak disela banner lain; yang berikutnya mengantre (maksimal
  4, kedaluwarsa 30 dtk). HUD (volume, dll.) boleh menyela; banner yang tersela kembali ke depan
  antrean dengan waktu tampil awal dipertahankan, agar tidak berputar selamanya.
- **Panggilan masuk** dikenali dari teks toast ("incoming call", "is calling", "panggilan masuk",
  "memanggil", …), karena API tidak membedakannya. Banner panggilan memakai ikon telepon hijau
  dan tombol buka app, tampil 15 dtk, dan menyela banner biasa. Menolak/menjawab langsung tidak
  mungkin tanpa API app tersebut; tombol hanya membuka app.
- Privasi: isi notifikasi hanya ditampilkan, tidak disimpan atau ditulis ke log. Bisa dimatikan
  lewat menu ("Matikan banner notifikasi", tersimpan) atau `--no-notifications` (listener tidak
  dibuat sama sekali).

### Indikator kamera / mikrofon / perekaman layar

- Sumber: `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\
  {webcam, microphone, graphicsCaptureWithoutBorder, graphicsCaptureProgrammatic}`, termasuk
  subkey `NonPackaged` (app Win32). Satu app sedang memakai kemampuan itu jika
  `LastUsedTimeStart ≠ 0` dan `LastUsedTimeStop == 0`. Perubahan dipantau dengan
  `RegNotifyChangeKeyValue` (event, tanpa polling, ditunda 150 ms agar tulisan beruntun
  menyatu). Ini API tidak resmi; jika Windows mengubahnya, provider diam saja.
- Tampilan meniru iPhone: **titik di dalam pil**, hijau (kamera) > merah (layar) > oranye
  (mikrofon). Untuk pil satu baris (idle/compact/split), lebar pil bertambah 20 DIP dan konten
  compact memakai sisa lebarnya. Saat expanded atau alert, titik tidak ditampilkan. Saat sebuah
  kemampuan mulai dipakai, alert "Kamera dipakai · Zoom" tampil sekali. Status awal saat island
  dibuka hanya menjadi acuan (titik tampil, tanpa alert).
- Perekaman layar hanya terdeteksi untuk app yang memakai Windows.Graphics.Capture (Snipping Tool,
  Xbox Game Bar, OBS mode WGC). Perekaman lewat DXGI Desktop Duplication tidak tercatat di
  registry → tidak terdeteksi (riset: tidak ada sinyal sistem yang andal tanpa driver).

### Focus session (riset → diterapkan)

- `Windows.UI.Shell.FocusSessionManager` **bisa dipakai** app Win32 tanpa identity
  (`IsSupported = True` di Windows 11 26300). Event `IsFocusActiveChanged` dipakai; jika
  pendaftaran event gagal, status dicek tiap 2 dtk.
- Alert "Fokus dimulai / selesai" (ikon bulan). Selama Focus, **banner notifikasi tidak
  ditampilkan kecuali panggilan**, seperti Focus di iPhone. Status awal hanya acuan.

### File shelf + Nearby Share

- Jendela hit (tak terlihat) didaftarkan sebagai drop target OLE (`RegisterDragDrop`, menerima
  `CF_HDROP`). File diseret di atas island → island terbuka "Lepas file di sini" (prioritas High).
  Setelah dilepas: aktivitas **Shelf** (compact: ikon rak + jumlah file; expanded 400×150: sampai 5
  ubin, dengan ubin terakhir "+N lagi"). Island menutup sendiri setelah 2,5 dtk.
- Thumbnail/ikon memakai `IShellItemImageFactory` (sama dengan Explorer), dibaca di **thread
  latar** dan menyusul. Membacanya di UI thread sempat menyebabkan frame 25 ms tepat saat animasi
  expand berjalan.
- Klik ubin = buka file. Ubin diseret = **drag file keluar** (`SHCreateShellItemArrayFromIDLists`
  → `BHID_DataObject` → `SHDoDragDrop`, salin/tautan, dengan gambar drag bawaan shell); ubin "+N"
  menyeret semua sisanya. Selama drag, loop OLE memblok UI thread. Island diam, tetapi bar DComp
  tetap beranimasi.
- Panel Bagikan hanya muncul untuk **jendela aktif**; permintaan dari jendela lain diabaikan tanpa
  galat. Jendela island memakai `WS_EX_NOACTIVATE`, jadi ia mengaktifkan diri dulu (`prepare_share`),
  lalu mengembalikan fokus ke app semula setelah panel ditutup. Menu klik kanan memakai cara yang
  sama; tanpa itu ketikan pengguna masuk ke jendela island yang tak terlihat.
- Tombol bagikan memakai `IDataTransferManagerInterop::ShowShareUIForWindow` → panel Bagikan
  Windows (Nearby Share, email, app lain). `StorageFile` dibuat saat panel meminta data
  (`DataRequested`). Tombol ✕ / menu mengosongkan shelf (maksimal 24 file; file hanya dirujuk,
  tidak disalin).

### Timer & stopwatch persisten

- Status disimpan di `%LOCALAPPDATA%\DynamicIsland\state.txt` (teks `kunci=nilai`, tulis ke `.tmp`
  lalu rename). Isinya: timer (durasi, sisa, berjalan), stopwatch (berlalu, berjalan), durasi timer
  terakhir, dan preferensi banner. File ditulis setiap kali statusnya berubah, bukan tiap detik,
  karena cap waktu Unix cukup untuk menghitung ulang.
- Saat dibuka lagi: waktu berjalan dikurangi lamanya island mati. Timer yang habis < 30 dtk lalu
  langsung berdering, yang lebih lama dibuang. Stopwatch berjalan terus.
- Durasi bebas: **roda mouse di atas timer** (compact/expanded) menambah/mengurangi 1 menit per
  notch (10 dtk – 24 jam). `Ctrl+Alt+T` memakai durasi terakhir.
- Mode `--demo` dan `--fake-media` tidak membaca atau menulis file ini.

## Pengujian

- Unit test core: layout banner/panggilan/privasi/Focus muat di pil; shelf membatasi 5 ubin + "+N";
  titik privasi berada di dalam pil dan tidak tertimpa konten; `Countdown::adjust/restored`.
- Unit test app: antrean banner & panggilan menyela; kursor menahan banner + klik membuka app;
  Focus membisukan banner kecuali panggilan; indikator melebarkan pil dan alert hanya sekali;
  alur drop hover → lepas → peek → compact → drag keluar; roda timer + simpan/pulihkan (termasuk
  timer kedaluwarsa & langsung berdering); encode/decode `state.txt`; seluruh skrip demo.
- Nyata: toast PowerShell → banner "Windows PowerShell / Tes Dynamic Island" ±0,3 dtk kemudian
  (versi polling: ±0,7 dtk). Registry ConsentStore terbaca (6 entri riwayat webcam/mic, tidak ada
  yang aktif). Focus terbaca `false`. Drop target, provider, dan hook terdaftar tanpa error.
- **Belum diuji dengan aksi nyata:** kamera/mic benar-benar dipakai, Focus dimulai, pengiriman lewat
  Nearby Share, panggilan Teams/WhatsApp sungguhan. Seret masuk/keluar dan panel Bagikan sudah diuji
  dengan mouse sungguhan (22 Desember 2026, lihat `docs/uji-rilis-1.0.md`).

## Performa (release, 144 Hz)

| Skenario | Hasil |
|---|---|
| `--fake-media` dengan notifikasi berbasis polling 1,5 dtk | 1,04–3,77% satu core ❌ |
| `--fake-media` dengan pemicu toast (dipakai) | **0,42%** (sama dengan tanpa notifikasi) |
| `--demo` 86 dtk (termasuk Fase 5) | ±5800 frame, 7–8 terlewat, terburuk 14–21 ms |
| RAM `--fake-media` | ±84 MB working set (70 MB private), naik ±7 MB dari Fase 4, target 60 MB ditunda ke Fase 8 |
