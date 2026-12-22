# Analisis Dynamic Island iPhone — ukuran, animasi, gaya UI

Sumber: rekaman *"iPhone Dynamic Island vs Notch | Standard UI"* (1920×1080, 60 fps, 4:42) yang
memperlihatkan iPhone 14 Pro (Dynamic Island, kanan) di samping iPhone ber-notch (kiri). File video
tidak disimpan di repo (`*.mp4` di `.gitignore`).

Tujuannya: island Windows meniru **ukuran, kurva gerak, urutan animasi, dan gaya visual** Dynamic
Island seakurat mungkin. Semua angka di bawah diukur dari frame video, bukan perkiraan.

## 1. Metode

1. **Peta adegan.** Contact sheet tiap 2 detik untuk seluruh video, lalu filmstrip 60 fps pada
   setiap transisi.
2. **Skala.** Island diam = 193 px di video. Ukuran island diam iPhone 14 Pro adalah 126 pt →
   **1,532 px/pt**. Semua ukuran ditulis dalam pt, yang dipakai 1:1 sebagai DIP di Windows.
3. **Ukuran per frame.** Flood fill piksel hitam dari tengah island pada setiap frame (ffmpeg →
   RGB mentah → Node.js). Masker horizontal dipasang agar tidak bocor ke bezel. Kartu besar di
   atas wallpaper gelap (musik) diukur manual dari frame yang dicerahkan (gamma) dan diberi grid.
4. **Fitting spring.** Kurva lebar/tinggi per frame dicocokkan dengan spring teredam dari diam
   (grid search `response`, `damping`, waktu mulai). Dilaporkan sebagai RMSE dalam pt.
5. **Verifikasi.** Island kita direkam dengan mode `--demo` dan dijajarkan dengan frame iPhone pada
   skala yang sama.

## 2. Adegan satu per satu

| Waktu | Adegan iPhone | Bentuk | Padanan di island Windows |
|---|---|---|---|
| 0:13 | Panggilan masuk | Banner kapsul ±376×79, avatar, 2 baris teks, tombol merah/hijau 52 pt | Notifikasi panggilan (toast kategori panggilan) |
| 0:27–0:39 | Panggilan berlangsung | Compact 242–257, ikon hijau + durasi/gelombang | — (Windows tidak punya API panggilan umum) |
| 0:43–0:49 | Ring / Silent | Compact 208 (Ring) / 260 (Silent); lencana kapsul merah + teks merah | Alert mikrofon dimatikan, gaya Silent |
| 0:53–0:57 | Slider volume dering | Compact 305 | HUD volume (alert + bar level) |
| 1:01 | Focus | Compact 191, bulan indigo + "On" indigo | Alert Jangan Ganggu / Focus Windows |
| 1:07–1:13 | Mengisi daya | Compact 326–328, teks putih + persen & baterai hijau | Alert daya |
| 1:17 | Face ID buka kunci | 208×53,5 (lebih tinggi dari compact) | Alert Windows Hello "Terbuka" |
| 1:23–1:27 | Face ID di aplikasi | Persegi besar | — |
| 1:31 | AirPods tersambung | Compact 203 | Alert perangkat audio (headphone) |
| 1:37–1:41 | AirPods berpindah | Banner kapsul 334×66 | Alert perangkat audio |
| 1:45–1:49 | Screen mirroring | Compact 186 | — |
| 1:53–2:05 | SharePlay | Compact 196–202; banner 369,5×62 | — |
| 2:09–2:13 | AirDrop | Compact 190 | Shelf (seret file ke island) |
| 2:17–2:21 | Personal Hotspot | Compact 199 | Hotspot seluler: cincin hijau + jumlah perangkat (ADR 0015) |
| 2:25–2:29 | Data seluler mati | Kartu 376×182, sudut ±37–40 | Kartu notifikasi dengan tombol (API eksternal) |
| 2:33–2:43 | Voice Memos | Compact 237–252, titik merah + waktu | Indikator privasi mikrofon |
| 2:47–2:59 | Rekam layar | Compact 175–185, titik merah | Indikator privasi |
| 3:03–3:13 | Find My | Compact | — |
| 3:17–3:25 | Shortcuts | Alert compact | Alert dari API eksternal (`islandctl`) |
| 3:29–3:33 | Maps | Compact 191 | Live activity dari API eksternal |
| 3:37–3:49 | Timer | Compact 258; terbuka = kapsul lebar | Timer (compact cincin + kapsul terbuka) |
| 3:51–4:03 | Musik | Compact 200–207; terbuka 372×196 | Media (GSMTC: Spotify, browser, dll.) |
| 4:07–4:27 | Ekstra: aturan status bar | — | Tidak relevan (Windows tidak punya status bar di samping island) |

## 3. Geometri (pt)

| Bentuk | iPhone (terukur) | Island kita (baru) | Sebelumnya |
|---|---|---|---|
| Diam | 126 × 37, kapsul penuh | 126 × 37 | 120 × 34 |
| Jarak dari tepi atas | 10–11 | 10 | 6 |
| Tinggi compact | 37 | 37 | 34 |
| Compact musik | 200–207 | 200 | 280 |
| Compact timer / stopwatch | 258 | 250 | 220 |
| Pil utama saat split | — | 210 | 236 |
| Alert kecil / sedang / besar | 191–208 / 260 / 305–328 | 192 / 260 / 328 | 176 / 250 / 310, tinggi 40 |
| Banner | 334–378 × 62–80 | 372 × 78 | 380 × 76 |
| Lebar kartu terbuka | ±372 | 372 | 400 |
| Kartu musik | 372 × 196 | 372 × 196 | 400 × 178 |
| Timer / stopwatch terbuka | kapsul ±374 × 80 | 372 × 80 (kapsul) | 400 × 116 (kartu) |
| Radius sudut kartu | 37–40 | maks. 40 | maks. 42 |

Catatan bentuk:

- Island diam dan semua compact/banner adalah **kapsul penuh** (radius = setengah tinggi). Hal ini
  dicek dari luas piksel, yang sama dengan rumus luas kapsul.
- Kartu tetap **persegi panjang bersudut bulat** selama mengecil. Pil tidak berubah menjadi elips;
  radius mengikuti `min(setengah tinggi, setengah lebar, 40)`.
- Isi compact selalu **di tengah vertikal**: elemen utama di kiri, status di kanan, tengah kosong
  (kamera ada di sana pada iPhone).

## 4. Kurva gerak (spring)

Model spring SwiftUI: `response` = periode osilasi (detik), `damping` = rasio redaman.

| Gerakan | Contoh adegan | Hasil fitting | Preset kita |
|---|---|---|---|
| Diam → compact | Hotspot | 0,76 / 0,77 (RMSE 0,96 pt) | `RESIZE` 0,75 / 0,79 |
| Diam → compact | AirDrop, Focus, slider dering | 0,73–0,84 / 0,76–0,81 | `RESIZE` |
| Compact → diam | beberapa | 0,73–0,82 / 0,74–0,80 | `RESIZE` |
| Diam → banner (panggilan) | lebar | 0,735 / 0,82; lewat +3,5 pt | `RESIZE` |
| Kartu menutup | data seluler (lebar & tinggi) | 0,62 / 0,86 | `COLLAPSE` 0,62 / 0,86 |
| Tekan → terbuka | musik | ±78% dalam 67 ms, selesai ±0,2 dtk | `EXPAND` 0,32 / 0,80 |
| Mengecil sebelum ganti isi | Ring → Silent | 175 → 137 dalam ±0,27 dtk | `SWAP_OUT` 0,40 / 0,92 |

Kurva `RESIZE` kita dibandingkan dengan 16 titik ukur adegan Hotspot: selisih terbesar **2,5 pt**
dari jarak 73 pt. Hal ini dikunci oleh test `iphone_fidelity` di `island-core/src/shape.rs`.

## 5. Koreografi (urutan animasi)

1. **Bentuk dulu, isi menyusul.** Saat island melebar dari diam, isi baru muncul ketika bentuk sudah
   ±80% (Focus: bentuk mulai 1:00.04, isi tajam 1:00.48). Isi muncul dari **buram + transparan +
   sedikit kecil** menjadi tajam dalam ±0,15 dtk.
   → `CONTENT_LAG` 0,24 dtk dari diam; muncul dengan spring `APPEAR` 0,30. *(ADR 0015: kini 0,14 dtk,
   karena isi menempel ke tepi bentuk sehingga bisa muncul lebih awal tanpa melompat.)*
2. **Dibuka dengan tekan:** isi langsung tampil di posisi akhirnya dalam keadaan buram, lalu menajam
   bersamaan dengan bentuk yang melebar sangat cepat. → jeda isi 0,02 dtk.
3. **Ganti aktivitas lewat ukuran diam.** iPhone tidak memorf langsung dari satu isi ke isi lain
   (Ring → Silent, daya, panggilan). Pil mengecil hampir ke ukuran diam, lalu melebar lagi dengan
   spring island.
   → `SWAP_OUT` ke 126×37, tahan `SWAP_HOLD` 0,24 dtk *(ADR 0015: 0,20 dtk)*, lalu `RESIZE` ke
   ukuran baru. Isi lama keluar semua (walau key-nya sama) dan isi baru muncul setelah pil mulai
   melebar. Alert sejenis yang terus diperbarui (volume) **tidak** memicu ini; aktivitas kedua yang
   masuk di samping aktivitas yang sama (split) juga tidak.
4. **Menutup:** isi memudar, memburam, dan mengecil bersama bentuk. Kartu tetap bersudut bulat sampai
   menjadi kapsul.
5. **Musik mulai ("menyerap").** Artwork app terbang ke island, island membengkak vertikal 37 → 51 pt
   selama ±0,1–0,15 dtk, kembali diam, lalu melebar ke compact dengan lewat ±15%.
   → sampul terbang dari jendela app, `SWELL`, lalu `Spring::ABSORB`
   ([ADR 0020](adr/0020-notch-menyerap-test-render.md)). Tanpa jendela yang terlihat: transisi biasa.

## 6. Gaya UI

- Latar **hitam pekat**. Satu warna aksen per aktivitas: hijau (panggilan, daya), merah (Silent,
  rekam), oranye (timer), indigo (Focus), warna album (musik).
- **Silent:** lencana kapsul merah ±53×23 pt berisi ikon putih, 9 pt dari kiri, plus teks status
  merah di kanan. Dipakai untuk "Mikrofon dimatikan".
- **Mengisi daya:** teks "Charging" putih tanpa ikon petir, lalu persen dan baterai hijau di kanan.
- **Focus:** bulan indigo di kiri, status ("Aktif"/"Mati") indigo di kanan.
- **Timer terbuka:** kapsul lebar, bukan kartu. Tombol bulat 48 pt di kiri (jeda: oranye redup;
  tutup: abu-abu). Label "Timer" dan angka besar tipis oranye di kanan. Stopwatch memakai tata letak
  yang sama dengan angka putih.
- **Kartu musik 372×196:**
  - Padding 21, artwork 66.
  - Judul (semibold) dan artis (abu-abu) rata tengah terhadap artwork; visualizer berwarna album
    sejajar judul.
  - Bar progress tebal ±7 pt di y≈116, waktu di kedua sisi.
  - Kontrol di 36 pt dari bawah dengan jarak 72 pt antar pusat. Ikon jeda ±31 pt tingginya.
- **Banner:** avatar ±48 pt di tengah vertikal, label abu-abu kecil di atas, nama/judul besar putih.
  Panggilan memakai tombol bulat 50 pt.

## 6b. Tipografi & warna

- **Font:** iPhone memakai SF Pro, yang lisensinya hanya untuk mockup UI di platform Apple, jadi
  tidak boleh dipakai di app Windows. Penggantinya **Inter** (SIL OFL), yang proporsi huruf dan
  angkanya dirancang mirip SF Pro. Font di-embed ke exe dan dimuat lewat DirectWrite dengan sumbu
  variabel: bobot (`wght`) persis, dan ukuran optik (`opsz`) mengikuti ukuran huruf, seperti
  SF Pro Text → Display. Jarak huruf memakai rumus dinamis Inter (setara tracking SF).
- **Ukuran (gaya iOS):**

  | Gaya | Ukuran / bobot | Dipakai untuk |
  |---|---|---|
  | Title (Headline) | 17 / 600 | judul lagu, nama penelepon, judul notifikasi |
  | BodyLarge (Body) | 17 / 400 | artis lagu (abu-abu) |
  | Subtitle (Subheadline) | 15 / 400 | label kedua, isi notifikasi, label "Timer"/"Stopwatch" |
  | Label | 15 / 600 | teks status compact ("Mikrofon dimatikan", "Mengisi daya") |
  | BigTime | 36 / 300 | angka besar timer/stopwatch (tinggi kapital ±26 pt seperti iPhone) |
  | Counter | 16 / 600 | teks kanan compact ("62%") |
  | Time | 12 / 500 | waktu progress, nama file shelf |
  | Body (Footnote) | 13 / 400 | teks kecil di bawah |
  | Mini | 11 / 600 | angka di lingkaran kecil |

- **Warna:** warna sistem iOS mode gelap (`systemRed` #FF453A, `systemGreen` #30D158,
  `systemOrange` #FF9F0A, `systemIndigo` #5E5CE6, `secondaryLabel`). Dicek dengan sampel piksel
  video:
  - latar tombol X = `secondarySystemFill`;
  - latar tombol jeda = oranye 18%;
  - isi bar progress = putih 60% (abu-abu, bukan putih), jalurnya putih ±12%. Bar menjadi putih
    penuh saat disentuh atau digeser.
- **Ikon & tombol:**
  - Kontrol musik besar (ikon jeda ±30 pt).
  - Banner panggilan punya tombol tolak merah (gagang mendatar) di samping tombol angkat hijau.

## 7. Yang diterapkan

| Berkas | Perubahan |
|---|---|
| `island-anim/src/spring.rs` | Preset `EXPAND`, `COLLAPSE`, `RESIZE`, `SPLIT` dari hasil fitting; preset baru `SWAP_OUT` |
| `island-core/src/shape.rs` | Semua ukuran di §3. Spring alert khusus (0,42/0,7) dihapus: alert memakai spring island yang sama seperti iPhone. `retarget_with` untuk spring pilihan |
| `island-core/src/scene.rs` | Mode `replace` (isi lama keluar semua). `APPEAR` 0,30 |
| `island-core/src/view.rs` | Isi compact di tengah vertikal; gaya Silent, Charging, Focus; timer/stopwatch kapsul; proporsi kartu musik; hierarki teks banner |
| `island-app/src/app.rs` | Koreografi ganti isi lewat ukuran diam, jeda isi per konteks, identitas isi (presentasi + jenis alert) |
| `island-app/src/render/content.rs` | Bar progress lebih tebal (6,5 / hover 8 / geser 10) |

Test baru:

- `iphone_fidelity::compact_expansion_follows_iphone_curve` mengunci kurva terhadap data iPhone.
- `choreography_tests` mengunci urutan ganti isi dan jeda isi.

Dengan **Reduce motion** aktif, langkah lewat ukuran diam dilewati dan island langsung berubah ke
bentuk akhirnya.

## 8. Belum ditiru, dan alasannya

- **Panggilan berlangsung, SharePlay, Find My, screen mirroring, Face ID di aplikasi.**
  Windows tidak menyediakan sumber data umum untuk fitur-fitur ini. App pihak ketiga bisa
  menampilkannya lewat API eksternal (`docs/api.md`).
- **Halo abu-abu tipis di sekitar kartu saat menutup.** Pada iPhone ini efek dari latar terang di
  belakang kartu. Shader kita sudah punya bayangan lembut, tetapi efek halo ini tidak ditambah.
- **Ikon AirPlay di kartu musik.** Windows tidak punya padanan langsung untuk memilih output dari
  island. Logo AirPlay sendiri milik Apple, begitu pula SF Symbols. Ikon island digambar sendiri
  dengan bentuk yang mirip.
