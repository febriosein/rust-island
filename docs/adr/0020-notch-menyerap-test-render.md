# ADR 0020 — Mode notch, animasi "menyerap", mulai ulang, test render & fuzzing

- Status: **Diterima**
- Tanggal: 22 Desember 2026
- Melengkapi: ADR 0002 (dua jendela), ADR 0008 (bar DirectComposition), ADR 0014 (meniru iPhone)

## Konteks

Empat hal di PLAN belum dibuat: "Restart" di tray (§4.9), notch mode (§5), koreografi musik mulai
(analisis §5.5), serta test render dan fuzzing (§10).

## Keputusan

### Mode notch

- `[island] style`: `"pill"` (bawaan) atau `"notch"`. Dipilih di Settings → Umum → Island, berlaku
  langsung.
- **Kanvas yang digeser, bukan tata letaknya.** Jendela naik `floor(TOP × skala)` piksel sehingga
  garis atas pil jatuh di tepi layar. Posisi isi, animasi, dan hit-test tidak berubah sama sekali.
  Dibulatkan ke bawah karena di skala 125% garis itu jatuh di setengah piksel; kotaknya
  diperpanjang ke atas, jadi tidak ada celah.
- Shader: sisi atas lurus dan bertemu tepi layar lewat "bahu" cekung 8 DIP (gabungan membulat antara
  bentuk dan garis tepi). Lingkaran kedua ikut memanjang ke atas; perekat gooey dikecilkan 14 → 6
  karena sisinya sejajar dan celahnya akan tertutup.
- Baris di atas tepi layar selalu kosong, jadi tidak ada yang tampak di monitor yang dipasang di
  atasnya.
- Area klik mulai dari baris pertama layar: kursor yang dibenturkan ke tepi atas pasti mengenai island.

### Animasi "menyerap"

- Saat musik mulai dan island diam, sampul terbang dari tengah jendela app ke island (0,45 dtk), pil
  membengkak 37 → ±51 pt selama 0,13 dtk, lalu melebar dengan lewat ±15% (`Spring::ABSORB`).
- **DWM yang menggerakkan sampulnya.** Jendela sementara yang tembus klik, tepat di belakang island,
  berisi satu visual DirectComposition dengan animasi posisi, skala, dan opacity. Proses tidak
  mengerjakan apa pun per frame, dan sampul hilang sendiri di balik pil hitam.
- Jendela sumber dicari dari id app media: nama exe, id di jendelanya (PWA, app Store), atau id paket
  prosesnya. Island hanya memakai posisi jendela itu.
- **Bila ragu, pakai transisi biasa**: app diminimalkan, tersembunyi, atau di monitor lain; lagu tanpa
  sampul; island sedang menampilkan hal lain; gerakan dikurangi; lagu yang sudah berjalan sebelum
  island dibuka. Membuka island di tengah penerbangan langsung membukanya.
- Bisa dimatikan: `[media] absorb = false`.

### Mulai ulang

- Menu tray → **Mulai ulang island**. Proses baru dijalankan dengan argumen yang sama ditambah
  `--restart-from <pid>`, lalu menunggu proses lama selesai (paling lama 10 dtk) sebelum mengambil
  pengunci satu-instance. Timer dan stopwatch disimpan proses lama seperti saat keluar biasa.
- Restart otomatis setelah crash tetap tidak dibuat (ADR 0013).

### Test render

- `Renderer` bisa menggambar ke tekstur tanpa jendela (`Renderer::offscreen`, hanya di test) memakai
  WARP, rasterizer perangkat lunak Windows. Shader, mask, dan Direct2D-nya sama dengan aplikasi.
- 20 gambar acuan di `crates/island-app/tests/golden`: 9 adegan (diam, transisi, compact, split, kartu,
  HUD) untuk pil di 100% dan notch di 125%, ditambah kontras tinggi.
- Toleransi: paling banyak 0,2% piksel berbeda lebih dari 40/255, dan selisih rata-rata paling banyak
  0,6/255. Mengubah bayangan dari 0,28 menjadi 0,18 sudah membuatnya gagal.
- Gagal → hasilnya disimpan di `target/render-diff` (di CI diunggah sebagai artefak). Bila perubahan
  memang disengaja: `ISLAND_UPDATE_GOLDEN=1 cargo test -p island-app render_tests`, lalu periksa
  gambarnya sebelum commit.
- **Yang tidak tercakup:** DirectComposition (bar visualizer yang dianimasikan DWM, sampul terbang)
  dan perilaku jendela. Itu tetap diuji langsung.

### Fuzzing

- **Di test biasa, bukan `cargo-fuzz`**, yang butuh toolchain nightly dan tidak ikut `cargo test`.
  Benihnya tetap, jadi kegagalan bisa diulang persis dan berjalan di setiap CI.
- `fuzz_tests`: urutan acak ±30 jenis kejadian ke `App` (musik, alert, mouse, sentuhan, menu, config,
  API) dengan jeda 0 dtk sampai menit. Setelah tiap langkah: bentuk selalu di dalam kanvas, semua
  angka wajar, node tidak menumpuk. Di akhir, island harus bisa diam tepat di ukurannya.
- Config: 3000 mutasi template menghasilkan error atau nilai yang masih di dalam batas. Protokol
  API sudah punya test serupa (ADR 0012).
- Lebih lama: `ISLAND_FUZZ_RUNS=1500 ISLAND_FUZZ_SEED=7 cargo test -p island-app --release fuzz_tests`.

## Hasil uji

- 193 test lulus. Fuzzing 6.000 putaran (1,5 juta langkah, 4 benih) lulus setelah satu perbaikan: pil
  yang diseret tepat saat kartu terbuka bisa mendorong pantulannya 0,5 DIP keluar kanvas; geseran
  sekarang dibatasi.
- Aplikasi berjalan (1 monitor, 125%, 144 Hz): penerbangan sampul, pembengkakan, dan pelebaran di mode
  demo; ganti pil ⇄ notch lewat config selagi berjalan, dengan area klik dari baris 0; mulai ulang
  lewat menu tray (proses lama selesai, yang baru jalan dengan argumen yang sama).
- Pencarian jendela sumber: app biasa (Chrome) dan app terpaket ditemukan, < 1 ms; jendela yang
  diminimalkan atau ditangguhkan dilewati.
- **Belum diuji:** penerbangan dari Spotify atau browser sungguhan, app UWP seperti Media Player,
  mulai ulang dari paket Store, monitor di atas monitor island, dan test render di runner CI.
