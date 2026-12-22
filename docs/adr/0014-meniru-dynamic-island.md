# ADR 0014 — Ukuran & animasi diukur dari Dynamic Island iPhone

- Status: **Diterima**
- Tanggal: 20 Desember 2026
- Menggantikan: nilai awal di PLAN §5 dan spring alert di ADR 0007

## Konteks

Ukuran dan spring sejak Fase 1 adalah perkiraan. Pengguna ingin animasi dan UI yang sama dengan
Dynamic Island iPhone. Rekaman 60 fps iPhone 14 Pro dianalisis frame per frame; hasil lengkapnya ada
di [`docs/analisis-dynamic-island.md`](../analisis-dynamic-island.md).

## Keputusan

- **Ukuran mengikuti iPhone dalam pt = DIP:**
  - Diam 126×37, 10 dari tepi atas.
  - Semua compact/alert setinggi 37.
  - Lebar terbuka 372, kartu musik 372×196, banner 372×78.
  - Radius kartu maks. 40.
- **Spring dari hasil fitting:**
  - `RESIZE` 0,75/0,79 ("spring island", dipakai juga untuk alert, menggantikan 0,42/0,7).
  - `EXPAND` 0,32/0,80.
  - `COLLAPSE` 0,62/0,86.
  - Baru: `SWAP_OUT` 0,40/0,92.
- **Koreografi iPhone:**
  - Isi baru menyusul bentuk (0,24 dtk dari diam, 0,02 dtk saat dibuka dengan klik).
  - Ganti aktivitas = mengecil ke ukuran diam, tahan 0,24 dtk, lalu melebar.
  - Isi lama keluar semua.
- **Gaya:**
  - Isi compact di tengah vertikal.
  - Alert mikrofon bergaya Silent (lencana kapsul merah).
  - Timer/stopwatch terbuka berupa kapsul lebar, bukan kartu.
- **Font & warna:**
  - Inter (SIL OFL) di-embed sebagai pengganti SF Pro. SF Pro tidak boleh dipakai di luar
    platform Apple.
  - Bobot dan ukuran optik diatur lewat sumbu variabel DirectWrite.
  - Tipografi mengikuti skala iOS (17/15/13 pt).
  - Warna memakai warna sistem iOS mode gelap.
  - Fallback ke Segoe UI Variable bila font gagal dimuat.

## Konsekuensi

- Animasi ganti isi lebih lama (±0,5 dtk sebelum isi baru terbaca) tetapi terasa seperti iPhone. Alert
  sejenis yang diperbarui (volume) tetap diperbarui di tempat tanpa animasi ulang.
- Kurva dikunci test (`iphone_fidelity`, `choreography_tests`): perubahan spring yang menjauh dari
  data iPhone akan gagal test.
- Animasi "menyerap" saat musik mulai belum ditiru (butuh posisi jendela sumber). *(Menyusul di
  [ADR 0020](0020-notch-menyerap-test-render.md).)*
