# Checklist uji nyata — rilis 1.0

Hal-hal yang **tidak bisa** dibuktikan oleh test otomatis atau mode `--demo`, karena butuh perangkat,
app, dan pemakaian sungguhan. Centang `[x]` yang lolos. Bila gagal, catat ID-nya (mis. `C4`) beserta
apa yang terjadi (lihat [Melaporkan masalah](#melaporkan-masalah)).

**Wajib** = harus lolos untuk 1.0. **Opsional** = tergantung perangkat/app yang Anda punya; tidak
memblokir rilis bila tidak bisa diuji, tetapi memblokir bila diuji dan gagal.

**Item bertanda `[x]` sudah lolos (22 Des 2026)** di satu laptop: Windows 11 build 26300, skala 125%,
144 Hz. Diuji dengan skrip yang memakai mouse, keyboard, notifikasi, browser, dan file sungguhan, serta
config dan data terpisah. Yang belum dicentang butuh perangkat, app, akun, atau pengaturan Windows Anda;
bagian yang sudah terbukti ditulis di bawah itemnya sebagai *Sebagian:*.

> **Pakai build dari kode terbaru, bukan 0.9.2 yang sudah dirilis.** Pengujian ini menemukan masalah di
> 0.9.2 yang baru diperbaiki setelahnya: E1 (ikon app), E3 (notifikasi beruntun hilang), D2 (alarm masih
> berbunyi ±3 dtk setelah dihentikan), G5 (tombol bagikan tidak bereaksi), H1 (klik tray membuka dua
> jendela Pengaturan), dan I7 (app semula tidak aktif lagi setelah menu ditutup).

## 0. Persiapan

- [ ] Tutup island lama: `Ctrl+Alt+Q` (atau klik kanan tray → Keluar).
- [ ] Build terbaru: `cargo build --release`, lalu jalankan `.\target\release\islandctl.exe ping`
      setelah island berjalan → versi yang sama dengan `Cargo.toml`.
- [ ] Uji bagian A–L dengan versi **portable** (`target\release\island.exe`), lalu bagian M dengan
      **MSIX**.

## A. Startup & dasar — wajib

- [ ] **A1** Jalankan `island.exe` dari Explorer (klik dua kali): pil muncul < 1 dtk, **tanpa** jendela
      konsol hitam.
      *Sebagian:* muncul 0,57–0,66 dtk tanpa jendela konsol; tinggal klik dua kali dari Explorer.
- [x] **A2** Ikon pil kecil ada di tray (bila tersembunyi, buka panah `^` di taskbar).
- [x] **A3** Jalankan `island.exe` sekali lagi → tidak ada island kedua; jendela Pengaturan terbuka.
- [x] **A4** `Ctrl+Alt+Q` menutup island; ikon tray ikut hilang.
- [ ] **A5** Sleep → bangun, lalu lock → unlock: island tetap ada di tengah atas, bentuknya benar.

## B. Now Playing — wajib

- [ ] **B1** Spotify: putar lagu → album art + bar visualizer bergerak mengikuti musik (diam saat
      lagunya hening).
- [x] **B2** YouTube di Chrome/Edge: putar video → island menampilkan judul video.
- [ ] **B3** Ganti lagu (Next di Spotify / video berikutnya) → judul & art berganti dengan animasi.
- [x] **B4** Klik island → tampilan terbuka: judul berjalan (marquee) bila panjang, progress bergerak,
      tombol ⏮ ⏯ ⏭ berfungsi, menggeser progress bar melompat ke posisi itu.
- [x] **B5** Klik album art di tampilan terbuka → Spotify/browser dibawa ke depan.
- [x] **B6** Klik tengah pada pil → putar/jeda.
- [x] **B7** Jeda → island tetap tampil ±1 menit, lalu kembali ke pil kecil.
- [ ] **B8** Tutup Spotify saat memutar → media hilang dari island dalam ±2 dtk.
      *Sebagian:* menutup browser → hilang; tinggal Spotify.
- [x] **B9** Island diam, jendela Spotify / browser terlihat, lalu putar lagu → sampulnya terbang dari jendela
      itu ke island, pil membengkak sebentar lalu melebar. Jendela diminimalkan → langsung melebar biasa.

## C. HUD sistem

- [x] **C1** (wajib) Tombol volume / mute di keyboard → HUD volume dengan level yang benar.
- [x] **C2** (wajib) Scroll di atas island → volume naik/turun.
- [x] **C3** (wajib) Caps Lock dan Num Lock → HUD "aktif/mati" sesuai lampu keyboard.
- [ ] **C4** (wajib) `Win+L` lalu masuk lagi → animasi gembok terbuka.
- [ ] **C5** (wajib) Matikan Wi-Fi → HUD "Terputus"; nyalakan → nama jaringan "Tersambung".
- [ ] **C6** (wajib, laptop) Cabut charger → "Tidak mengisi daya" + persen; colok → "Mengisi daya".
- [ ] **C7** (wajib, laptop) Tombol brightness → HUD brightness dengan level yang benar.
- [ ] **C8** (wajib) Mute mikrofon (Pengaturan Windows → Suara, atau tombol mic di keyboard) → HUD
      mikrofon dimatikan/aktif.
- [ ] **C9** (opsional) Colok/sambungkan headset (kabel/Bluetooth) → HUD nama perangkat + "Terhubung".
- [ ] **C10** (opsional) Penghemat energi (Pengaturan → Daya) dinyalakan/dimatikan → HUD daun.
- [ ] **C11** (opsional) Baterai turun ke 20% → HUD "Baterai lemah" (sekali, tidak berulang).

## D. Timer, stopwatch, multi-aktivitas — wajib

- [x] **D1** `Ctrl+Alt+S` saat musik diputar → island terbagi: musik di pil, stopwatch di lingkaran
      (efek menyatu/membelah halus).
- [x] **D2** Klik kanan → Timer 1 menit → cincin oranye berkurang; saat habis **alarm berbunyi**,
      island terbuka sendiri, tombol ulangi & hentikan berfungsi.
- [x] **D3** Scroll di atas timer → sisa waktu ±1 menit per putaran roda.
- [x] **D4** Seret pil ke kiri/kanan dengan mouse sungguhan → pil mengikuti seperti karet; lepas jauh
      → aktivitas tersembunyi; menu "Tampilkan aktivitas tersembunyi" memunculkannya lagi.
- [x] **D5** Timer 5 menit berjalan → keluar island → jalankan lagi → timer melanjutkan dengan sisa
      waktu yang benar (begitu juga stopwatch).

## E. Notifikasi & panggilan

- [ ] **E1** (wajib) Notifikasi sungguhan (WhatsApp Desktop, Telegram, email, …) → banner dengan
      ikon app, judul, isi, dalam ±1 dtk setelah toast Windows muncul.
      *Sebagian:* notifikasi uji dari Edge, PowerShell, dan tiga app Windows → banner dalam 0,3–0,7 dtk
      dengan ikon yang benar; tinggal app pesan sungguhan.
- [x] **E2** (wajib) Kursor di atas banner → banner tidak hilang; klik banner → app pengirim terbuka.
- [x] **E3** (wajib) Beberapa notifikasi beruntun → tampil bergiliran, tidak ada yang hilang.
- [ ] **E4** (wajib) Nyalakan "Jangan Ganggu" Windows → notifikasi baru **tidak** jadi banner.
- [x] **E5** (wajib) Pengaturan → Notifikasi → matikan "Tampilkan isi pesan" → banner hanya
      "Notifikasi baru" + nama app.
- [x] **E6** (wajib) Tambahkan app ke "App yang dibisukan" → notifikasinya tidak jadi banner.
- [ ] **E7** (opsional) Panggilan masuk dari WhatsApp Desktop / Teams / Discord → banner hijau
      "Panggilan · …" 15 dtk; tombol telepon membuka app. *(Catat app & bahasa notifikasinya bila
      tidak dikenali sebagai panggilan.)*
      *Sebagian:* notifikasi uji berteks "Panggilan masuk" → banner 15 dtk, tombol hijau membuka app;
      tinggal panggilan sungguhan.

## F. Privasi & Focus

- [ ] **F1** (wajib, bila ada kamera) Buka app Kamera → titik **hijau** di pil + alert "Kamera
      dipakai"; tutup app → titik hilang.
- [ ] **F2** (wajib) Rekam suara (Perekam Suara / rapat Teams/Zoom/Meet) → titik **oranye** + alert;
      berhenti → hilang.
- [ ] **F3** (opsional) Rekam layar dengan Snipping Tool → titik **merah**.
- [ ] **F4** (wajib) Jam → Sesi fokus → mulai → alert "Fokus dimulai"; notifikasi biasa tidak jadi
      banner (panggilan tetap); selesaikan sesi → alert "Fokus selesai".

## G. File shelf

- [x] **G1** (wajib) Seret 1 file dari Explorer ke island → island membuka "Lepas file di sini";
      lepas → file masuk shelf dengan thumbnail/ikon yang benar.
- [x] **G2** (wajib) Seret 7 file sekaligus (campur gambar, PDF, folder) → 5 ubin + "+N lagi".
- [x] **G3** (wajib) Klik ubin → file terbuka di app bawaannya.
- [ ] **G4** (wajib) Seret ubin keluar ke Desktop/folder Explorer → file tersalin; ke jendela chat
      atau email → terlampir.
      *Sebagian:* ke folder Explorer (tersalin) dan ke jendela app lain lolos; tinggal chat atau email.
- [x] **G5** (wajib) Tombol bagikan → kode QR; **Cara lain** → panel Bagikan Windows terbuka dengan
      file-file shelf.
- [ ] **G6** (opsional, perlu HP/PC lain) Kirim lewat Nearby Share → file sampai.
- [x] **G7** (wajib) Pengaturan → Shelf dimatikan → menyeret file ke island ditolak (kursor
      "tidak boleh").

- [ ] **G8** (wajib, perlu iPhone) Bagikan pertama kali → Windows Firewall bertanya, pilih **Izinkan** →
      pindai QR dengan Kamera iPhone di Wi-Fi yang sama → ketuk **Unduh** → file ada di app File →
      Unduhan, isinya utuh; island menampilkan kemajuan, lalu "Terkirim".
      *Sebagian:* seret, klik, QR terbaca dari foto layar, unduhan utuh, dan kartu menutup sendiri lolos
      di PC ini (HP ditiru dengan `curl`); tinggal iPhone dan Firewall.
- [ ] **G9** (wajib, perlu iPhone) Bagikan foto + PDF + folder sekaligus → daftar di Safari; unduh satu
      per satu dan lewat **Unduh semua (ZIP)** berhasil.
- [ ] **G10** (opsional, perlu iPhone) File besar (≥ 1 GB): unduhan selesai, kemajuan di island bergerak
      halus, dan membatalkan di HP tidak membuat island macet.
- [ ] **G11** (opsional) Wi-Fi tamu/kampus tidak bisa → nyalakan hotspot laptop, sambungkan HP, bagikan
      lagi → berhasil.

## H. Pengaturan & config — wajib

- [x] **H1** Klik ikon tray → Pengaturan terbuka; klik lagi saat sudah terbuka → jendela yang sama
      dibawa ke depan.
- [x] **H2** Ganti bahasa ke English → teks island & menu berganti tanpa restart; kembalikan.
- [x] **H3** Mode klik "seperti iPhone" → klik pil saat musik diputar membuka app musik; tahan
      membuka island.
- [x] **H4** Hotkey → ganti stopwatch ke kombinasi lain (ketik dan via Rekam) → kombinasi baru bekerja,
      yang lama tidak.
- [x] **H5** Klik kanan tray → Buka file config → ubah `duration = 9.0` di `[notifications]`, simpan
      → banner berikutnya tampil 9 dtk (tanpa restart).
- [x] **H6** Tulis isi rusak di config.toml, simpan → alert "Config tidak valid"; island tetap
      berjalan; perbaiki → normal lagi.
- [x] **H7** Tentang → Kembalikan ke bawaan → semua pengaturan kembali.
- [ ] **H8** Pembaruan: ±2 menit setelah island berjalan ada `%LOCALAPPDATA%\DynamicIsland\update-check.txt`;
      keluar lalu jalankan lagi → isinya tidak berubah (paling sering sekali sehari). Bila release
      Latest di GitHub lebih baru daripada versi yang diuji → alert "Versi baru X tersedia"; klik →
      halaman release terbuka di browser. Pengaturan → Umum → Pembaruan dimatikan → tidak ada cek.
      *Sebagian:* file dibuat setelah 91 dtk dan tidak berubah saat dijalankan lagi; tinggal alert versi baru
      (butuh release yang lebih baru).

## I. Tray & autostart — wajib

- [ ] **I1** Ganti tema Windows terang ↔ gelap → ikon tray berganti warna (hitam/putih) dan tetap
      terlihat.
- [ ] **I2** Menu tray → Sembunyikan island → tinggal garis tipis, ikon tray meredup; klik ikon tray → island
      kembali; klik sekali lagi → Pengaturan. *(Menggantikan "Jeda island".)*
- [ ] **I3** Menu tray → centang "Mulai bersama Windows" → sign out / restart → island berjalan sendiri
      setelah login (tanpa jendela konsol).
- [ ] **I4** Hapus centangnya → restart → island **tidak** berjalan sendiri.
- [ ] **I5** Explorer di-restart (Task Manager → Windows Explorer → Restart) → ikon tray muncul lagi.
- [x] **I6** Timer berjalan, lalu menu tray → Mulai ulang island → island hilang sebentar, muncul lagi, dan
      timernya tetap berjalan.
- [x] **I7** Sedang mengetik di sebuah app, klik kanan pil, lalu tutup menunya dengan `Esc` → app itu aktif
      lagi dan bisa langsung diketik. Sama setelah panel Bagikan (G5) ditutup.

## J. Aksesibilitas — wajib

- [ ] **J1** Pengaturan Windows → Aksesibilitas → Tema kontras → aktifkan → island bergaris tepi
      putih, teks sekunder lebih terang; matikan → normal.
- [ ] **J2** Aksesibilitas → Ukuran teks → 125% → teks island membesar (tidak terpotong parah).
- [ ] **J3** Aksesibilitas → Efek visual → matikan Efek animasi → animasi island lebih singkat tanpa
      pantulan.

## K. Layar penuh, monitor, DPI

- [ ] **K1** (wajib) Video YouTube layar penuh (F11 / tombol fullscreen) dan game → island
      bersembunyi; keluar → muncul lagi.
      *Sebagian:* YouTube layar penuh dan F11 lolos (sembunyi ±0,5 dtk, muncul lagi 0,1 dtk); tinggal game.
- [ ] **K2** (wajib) Ganti Scale tampilan (100% → 150% → kembali) → island tetap di tengah atas, tajam,
      ukuran benar.
- [ ] **K3** (opsional) Sambungkan monitor eksternal / ganti monitor utama → island pindah ke tengah
      monitor utama.
- [ ] **K4** (opsional) Taskbar di atas / disembunyikan otomatis → island tetap bisa dipakai.
- [ ] **K5** (opsional, butuh dua monitor) Pengaturan → Umum → Tampilkan island di → monitor kedua →
      island langsung pindah dan tetap tajam walau skalanya berbeda; cabut kabelnya → pindah ke monitor
      utama; sambungkan lagi → kembali.
- [ ] **K6** (opsional, butuh dua monitor) Pilih **Ikuti app aktif** → klik app di monitor lain → island
      pindah ke sana. Video layar penuh di monitor island sementara Anda bekerja di monitor lain →
      island tetap bersembunyi.
- [ ] **K7** (opsional, butuh layar sentuh atau pena) Ketuk pil saat musik → app musik terbuka; tahan →
      island terbuka dan menutup sendiri ±5 dtk setelah jari diangkat; geser ke samping →
      tersembunyi; geser ke atas → menutup; geser progress bar → lagu berpindah posisi.
- [x] **K8** (wajib) `Shift`+scroll di atas pil saat Spotify / YouTube diputar → HUD posisi lagu muncul
      dan lagu benar-benar berpindah setelah roda berhenti.
- [x] **K9** (opsional) Pengaturan → Umum → Gaya → Notch → island menempel ke tepi atas tanpa celah; klik
      dengan kursor mentok di tepi atas tetap membuka island; kembalikan ke pil.

### Sembunyi & tampil

- [ ] **K10** (wajib) Buka browser selebar layar dengan banyak tab, putar musik, lalu geser pil ke atas →
      menjadi garis tipis; tab di belakangnya langsung bisa diklik.
- [ ] **K11** (wajib) Dengan island tersembunyi, pindah-pindah tab seperti biasa selama beberapa menit →
      tidak ada klik yang hilang, island tidak muncul tanpa diminta.
- [ ] **K12** (wajib) Diamkan kursor di garis → pil muncul; jauhkan kursor → hilang lagi. Munculkan lagi, geser
      ke bawah → menetap.
- [ ] **K13** (wajib) `Ctrl+Alt+H` dua kali → sembunyi, lalu tampil. Pil diam yang kosong juga bisa digeser.
- [ ] **K14** (wajib) Selagi tersembunyi: ubah volume dan ganti lagu → tidak muncul apa pun; timer 1 menit habis
      → alarm muncul, dan setelah dihentikan island tersembunyi lagi.
- [ ] **K15** (wajib) Selagi tersembunyi: seret file dari Explorer ke garis → shelf terbuka dan menerima file.
- [ ] **K16** (wajib) Buka kamera selagi tersembunyi → garis menjadi hijau.
- [ ] **K17** (opsional, butuh layar sentuh atau pena) Geser pil ke atas dengan jari → sembunyi; ketuk garis di
      tepi atas → muncul ±5 dtk; geser ke bawah selagi tampil → menetap.
- [ ] **K18** (opsional, butuh dua monitor, satu di atas yang lain) Island di monitor bawah, tersembunyi → kursor
      yang berhenti di garis tetap memunculkannya; kursor yang lewat ke monitor atas tidak.
- [ ] **K19** Gaya notch: ulangi K10 dan K12.

## L. API untuk app & skrip

- [x] **L1** (wajib) `islandctl start build --icon download --title "Build" --progress 0.4 --button
      stop:Stop`, lalu `islandctl listen` di terminal lain, klik tombol Stop → event `action`.
- [x] **L2** (wajib) `powershell -File examples\api\unduh.ps1` dan `node examples\api\unduh.js` →
      progress jalan sampai selesai, alert "Unduhan selesai".
- [ ] **L3** (opsional) `python examples\api\unduh.py` (bila Python terpasang).
- [x] **L4** (wajib) Pengaturan → matikan API → `islandctl ping` masih menjawab, tapi `islandctl start …`
      ditolak "API dimatikan".

## M. Paket MSIX — wajib bila 1.0 dirilis sebagai MSIX

- [ ] **M1** Tutup versi portable; matikan centang autostart-nya dulu.
- [ ] **M2** PowerShell **Administrator**: `powershell -ExecutionPolicy Bypass -File
      packaging\sign-msix.ps1 -Install` → berhasil tanpa error.
- [ ] **M3** Start menampilkan **Island untuk Windows** dan **Island untuk Windows — Pengaturan** dengan
      ikon pil.
- [ ] **M4** Buka Island untuk Windows dari Start → berfungsi seperti portable (cek ulang B1, C1, E1, G1
      singkat).
- [ ] **M5** Terminal baru: `islandctl ping` (tanpa path) → menjawab.
- [ ] **M6** Pengaturan island → "Mulai bersama Windows" → restart → berjalan sendiri. Juga muncul di
      Pengaturan Windows → Aplikasi → Startup.
- [ ] **M7** config.toml tetap di `%APPDATA%\DynamicIsland\` (pengaturan dari versi portable terbawa).
- [ ] **M8** Pengaturan Windows → Aplikasi → Island untuk Windows → Uninstall → hilang dari Start & Startup;
      island tidak lagi berjalan setelah restart.

## N. Stabilitas & performa — wajib

- [ ] **N1** Soak 24 jam: `powershell -File tools\soak.ps1 -Minutes 1440` → island tidak berhenti; tren
      private memory **< 1 MB/jam** setelah pemanasan; handle/GDI/USER tidak terus naik.
      *Sebagian:* percobaan 3 menit: tidak berhenti, memori datar di 78,9 MB, GDI/USER tetap.
- [ ] **N2** Pemakaian normal 1 hari penuh → Task Manager → Detail: island ≤ 60 MB, CPU ±0% saat tidak
      ada musik.
      *Sebagian:* diam 22 dtk → CPU 0,000%, memori pribadi 38 MB (55 MB saat kartu musik terbuka).
- [ ] **N3** Setelah seminggu pemakaian: folder `%LOCALAPPDATA%\DynamicIsland\crashes` kosong (atau
      kirimkan isinya).
- [ ] **N4** Animasi terasa halus di monitor Anda (buka/tutup, split, HUD); `Ctrl+Alt+F` menampilkan
      FPS. Catat refresh rate monitor dan GPU bila ada patah-patah.
- [ ] **N5** Gerak seperti iPhone (lihat `docs/analisis-dynamic-island.md`): saat musik compact lalu
      HUD muncul (mis. mute mic), pil mengecil dulu ke ukuran diam, lalu melebar dan isi baru muncul
      dari buram; volume yang diubah terus tidak mengulang animasi; tidak ada isi lama yang "muncul
      lagi" atau bergeser selama transisi.
- [ ] **N6** Gerak halus: saat island melebar/membuka, isi bergerak bersama tepi bentuk (tidak muncul
      di posisi akhir lebih dulu); angka waktu musik & timer bergulir per digit; tidak ada teks yang
      bergetar saat bergerak.
- [ ] **N7** Pengaturan cepat (tanpa harus semua): nyalakan/matikan mode pesawat, Bluetooth, lampu
      malam, ganti mode daya (Pengaturan → Sistem → Daya), cas sampai 100%, nyalakan hotspot seluler
      & sambungkan HP → masing-masing muncul sekali dengan ikon & status yang benar; mode pesawat
      tidak diikuti alert Wi-Fi/Bluetooth/jaringan tambahan; hotspot tampil sebagai cincin hijau +
      jumlah perangkat dan hilang saat dimatikan.
- [ ] **N8** Installer: jalankan `dist\DynamicIsland-<versi>-Setup.exe` → tidak ada UAC; dialog
      berbahasa sesuai Windows; island ada di Start (dengan ikon) dan di Aplikasi terpasang; pilih
      "Mulai bersama Windows" → island berjalan setelah restart; jalankan setup lagi saat island
      berjalan → ditutup lalu diperbarui; uninstall dari Pengaturan → file, shortcut, entri, dan
      autostart hilang (data hanya bila dipilih).
- [ ] **N9** ZIP portable: ekstrak ke folder lain → `island.exe` berjalan; BACA-SAYA.txt terbaca.
      *Sebagian:* berjalan dari folder lain dan BACA-SAYA.txt terbaca; tinggal klik dua kali dari Explorer.
- [ ] **N10** PC lain **tanpa** Visual C++ Runtime (Windows yang baru dipasang): Setup dan ZIP portable
      terbuka tanpa pesan "VCRUNTIME140.dll was not found". Rilis 0.9.1 ke bawah gagal di sini.

## Kriteria rilis 1.0

1. Semua item **wajib** lolos. Item opsional yang diuji tidak boleh gagal.
2. N1 (soak 24 jam) tanpa kebocoran dan N3 tanpa crash.
3. Tidak ada masalah terbuka yang membuat island hilang, macet, atau mengganggu app lain.
4. Lalu: naikkan versi ke `1.0.0` di `Cargo.toml`, perbarui PLAN/README, commit, tag `v1.0.0`,
   build MSIX (dengan sertifikat resmi bila dibagikan ke orang lain).

## Melaporkan masalah

Sertakan:
- ID item (mis. `E7`) dan apa yang terjadi vs yang diharapkan;
- isi `%LOCALAPPDATA%\DynamicIsland\island.log` (bagian akhir) dan file di
  `%LOCALAPPDATA%\DynamicIsland\crashes` bila ada;
- tangkapan layar / rekaman singkat untuk masalah tampilan atau animasi;
- versi Windows (`winver`), skala tampilan, refresh rate monitor, dan app yang terlibat (mis. versi
  WhatsApp Desktop).
