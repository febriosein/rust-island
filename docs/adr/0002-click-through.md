# ADR 0002 — Click-through: jendela visual tembus klik + jendela hit tak terlihat

- Status: **Diterima** (Fase 0, spike S2)
- Tanggal: 19 Desember 2026

## Konteks

Kanvas island lebih besar dari pil (untuk ruang animasi dan bayangan). Area transparan di
sekitar pil harus meneruskan klik ke aplikasi di belakangnya; area pil harus menerima klik.

## Opsi yang diuji

- **A. `region`** — satu jendela, `SetWindowRgn` mengikuti bentuk pil (+ lingkaran) tiap frame.
- **B. `overlay`** — jendela visual `WS_EX_LAYERED | WS_EX_TRANSPARENT` (tembus klik total,
  `SetLayeredWindowAttributes(255)`), plus jendela "hit" `WS_EX_NOREDIRECTIONBITMAP` tanpa konten
  (tak terlihat) yang dipindah & diberi region sesuai bentuk pil.

## Hasil

Uji otomatis `tools/spike/hit-capture.ps1` (`WindowFromPoint`, proses DPI-aware) di 4 state:

| Titik uji | region | overlay |
|---|---|---|
| Tengah pil (idle/compact/split/expanded) | ✅ island | ✅ island |
| Pojok bounding box, di luar sudut membulat | ✅ tembus | ✅ tembus |
| Kanvas di luar pil | ✅ tembus | ✅ tembus |
| Lingkaran split / celah pil–lingkaran | — | ✅ island / ✅ tembus |
| **Bayangan di bawah pil** | ❌ **terpotong** | ✅ tampil |
| Biaya update per frame (debug) | 140–540 µs | 180–1165 µs |
| Frame terlewat (956 frame @144 Hz) | 0 | 0 |

`SetWindowRgn` ikut memotong konten DirectComposition, sehingga bayangan (dan apa pun di luar
bentuk) hilang. DirectComposition terbukti berfungsi pada jendela `WS_EX_LAYERED`.

## Keputusan

Pakai **overlay** (B).

## Tindak lanjut (Fase 1)

- Jendela hit tidak terlihat, jadi tidak perlu diperbarui tiap frame: set ke gabungan
  bentuk awal ∪ akhir saat animasi mulai, lalu ke bentuk persis saat animasi selesai.
  Ini menghapus biaya 0,2–1,1 ms/frame dari UI thread.
- Hover di tepi pil bisa memicu osilasi enter/leave karena pil membesar saat hover → beri
  histeresis (region hit sedikit lebih besar selama hover).

## Catatan pengujian

Proses penguji **wajib DPI-aware** (`SetProcessDpiAwarenessContext(-4)`); tanpa itu Windows
menskalakan koordinat 125% dan hasil uji menyesatkan.
