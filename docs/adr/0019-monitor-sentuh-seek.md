# ADR 0019 — Pilihan monitor, gestur sentuh & pena, Shift+scroll

- Status: **Diterima**
- Tanggal: 22 Desember 2026
- Melengkapi: ADR 0002 (dua jendela), ADR 0011 (Settings & config)

## Konteks

Tiga interaksi di PLAN §5–§6 belum ada setelah 0.9.1: island selalu di monitor utama, sentuhan hanya
bekerja sebagai klik mouse tiruan Windows, dan `Shift`+scroll tidak melakukan apa pun.

## Keputusan

### Pilihan monitor

- `[island] monitor`: `"primary"` (bawaan), `"active"` (ikuti monitor app aktif), atau id satu
  monitor. Dipilih dari Settings → Umum → Island, berlaku langsung.
- **Id = device path monitor** (`GSM5B09#5&2f1a&0&UID4352`: model + port), bukan nama GDI
  `\\.\DISPLAY2`, karena nomor GDI bisa tertukar setelah restart atau saat kabel dicabut-pasang.
  Urutan pencarian: id persis → nama GDI atau nama model (agar mudah ditulis tangan) → model yang
  sama di port lain, hanya bila tepat satu. Dua monitor kembar tidak ditebak.
- Monitor pilihan tidak tersambung → monitor utama. Config tidak diubah, jadi island kembali sendiri
  saat monitornya tersambung lagi (`WM_DISPLAYCHANGE`).
- Crate baru `island-display` (daftar monitor lewat `EnumDisplayMonitors` + `QueryDisplayConfig`,
  dan pencarian di atas) dipakai island dan Settings supaya keduanya selalu sepakat.
- Mode `active` digerakkan event: hook `EVENT_SYSTEM_FOREGROUND` yang sudah ada, ditambah
  `EVENT_SYSTEM_MOVESIZEEND` untuk jendela yang diseret ke monitor lain. Desktop, taskbar, dan Start
  tidak memindahkan island.
- **"Ikuti kursor" tidak dibuat.** Itu butuh memantau setiap gerakan mouse, padahal island harus
  tidur total saat diam.
- Pindah ke monitor dengan skala berbeda membuat ulang renderer (jalur yang sama dengan perubahan
  DPI); skala sama hanya memindahkan jendela.
- Deteksi layar penuh mengikuti monitor island. Game Direct3D eksklusif di monitor lain tidak lagi
  menyembunyikan island. Sebaliknya, bila app aktif ada di monitor lain, jendela teratas di monitor
  island yang diperiksa, sehingga video layar penuh di sana tetap tidak tertutup island.

### Gestur sentuh & pena

- Jendela hit menangani `WM_POINTERDOWN/UPDATE/UP` untuk jari dan pena, tidak meneruskannya ke
  `DefWindowProc`. Klik tiruan Windows baru datang setelah jari diangkat, dan menahan jari menjadi
  klik kanan, jadi "tahan untuk membuka" tidak mungkin dibuat di atasnya. Animasi tekan-tahan bawaan
  Windows dimatikan untuk jendela itu.
- Hanya satu jari yang dilacak; jari berikutnya ditelan. Pena yang melayang dan tombol samping pena
  tetap lewat jalur mouse (hover dan klik kanan).
- Seperti iPhone, tanpa bergantung pada pengaturan klik mouse: **ketuk** = buka app, **tahan**
  (0,45 dtk) = buka island, **geser samping** = sembunyikan aktivitas, **geser ke atas** = tutup
  island atau banner. Tambahan untuk Windows: tahan pil yang kosong = menu, karena tidak ada klik
  kanan.
- Jarak sebelum dianggap geseran 10 DIP (mouse 6), karena jari lebih goyang.
- Jari tidak punya "kursor keluar": island terbuka menutup sendiri 5 dtk setelah sentuhan terakhir
  (atau `auto_collapse` bila lebih lama).
- Seret file keluar shelf tetap hanya dengan mouse; `DoDragDrop` butuh tombol mouse.

### Shift+scroll

- Satu langkah roda = 5 dtk, ke atas = maju, dibatasi awal dan akhir lagu. Berlaku untuk lagu yang
  sedang ada walau pil menampilkan timer.
- Posisi di layar langsung berubah; perintah ke pemutar dikirim **sekali**, 0,15 dtk setelah roda
  diam, agar touchpad tidak mengirim puluhan seek.
- Posisi lama yang masih dilaporkan pemutar sampai 0,6 dtk sesudahnya diabaikan supaya bar tidak
  melompat balik. Ganti lagu membatalkan seek yang tertunda.
- HUD baru `AlertKind::Seek` (ikon maju/mundur, bar, waktu) karena pil compact tidak menampilkan
  posisi lagu.

### Area klik setelah menutup

Selama transisi, area klik adalah gabungan bentuk lama dan baru. Itu bertahan sampai pegas
benar-benar diam, kira-kira satu detik setelah island *terlihat* menutup, dan menahan klik untuk app
di bawahnya. Sekarang area menyusut begitu bentuknya sampai (selisih ≤ 4 DIP).

## Konsekuensi

- Sudah dibuktikan: test otomatis untuk pencarian monitor, semua gestur, seek, dan area klik;
  sentuhan yang disuntikkan lewat `InjectTouchInput` ke island yang berjalan (tahan, geser atas,
  geser samping, menu, menutup sendiri); ganti `monitor` di config saat berjalan pada satu monitor.
- **Belum dibuktikan:** pindah antar dua monitor fisik, skala campuran, jari dan pena sungguhan, dan
  seek pada Spotify/YouTube. Langkahnya ada di checklist K5–K8.
- Mode `active` membuat ulang renderer setiap kali pindah antar monitor yang berbeda skala. Bila
  terasa patah, langkah berikutnya: ubah ukuran swapchain di tempat.
