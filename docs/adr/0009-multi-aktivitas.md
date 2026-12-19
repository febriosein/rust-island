# ADR 0009 — Multi-aktivitas: antrean, prioritas, timer, swipe

- Status: **Diterima** (Fase 4)
- Tanggal: 19 Desember 2026

## Keputusan

### Antrean & prioritas

- Paling banyak **2 aktivitas tampil** (pil + lingkaran, efek gooey); sisanya mengantre.
- Urutan: prioritas tertinggi dulu; jika sama, yang **lebih dulu mulai tetap primer** agar
  island tidak "melompat" setiap ada aktivitas baru. Saat satu aktivitas selesai, yang mengantre
  naik dengan animasi membelah/menyatu.
- Alert (HUD) menggantikan presentasi sementara lalu kembali ke split/compact semula.

### Timer hitung mundur (aktivitas ketiga)

- Compact: cincin progress oranye + sisa waktu; minimal (lingkaran): cincin; expanded: waktu besar
  + tombol jeda/lanjut (oranye) & batal (abu-abu).
- Teks & cincin diperbarui 4×/dtk lewat deadline — tidak memakai frame penuh terus-menerus.
- Saat habis: **berdering** → prioritas *Critical* (menyerobot antrean), island **terbuka sendiri**,
  label merah "Timer selesai", tombol ulangi ↻ / hentikan ✕, suara `Alarm01.wav` diulang tiap
  2,5 dtk, berhenti sendiri setelah 60 dtk. Kursor keluar tidak menutupnya.
- Kontrol: `Ctrl+Alt+T` (mulai 5 menit / jeda / hentikan alarm), menu klik kanan (1/5/10/25 menit,
  jeda, batal), tombol di tampilan expanded.

### Sembunyikan sementara (swipe, seperti iPhone)

- Seret pil compact/split ke kiri/kanan: pil mengikuti kursor dengan efek karet
  (`46·tanh(dx/46)` DIP) dan kontennya ikut bergeser; lepas > 40 DIP → aktivitas utama
  disembunyikan, lalu pil kembali ke tengah dengan spring memantul. Seretan < 40 DIP kembali saja.
- Media tersembunyi muncul lagi saat lagu berganti atau status putar/jeda berubah; stopwatch/timer
  setelah 10 menit; timer yang berdering selalu muncul. Menu: "Tampilkan aktivitas tersembunyi".
- Seretan dilepas aman juga saat kursor keluar atau tombol dilepas di luar.

## Pengujian

- Unit test: antrean 3 aktivitas & promosi, timer berdering menyerobot + suara berulang + tidak
  tertutup saat kursor keluar + berhenti sendiri, swipe menyembunyikan sampai lagu berganti,
  seretan pendek bukan swipe, alert di atas split kembali ke split, offset seret kembali ke 0,
  tata letak timer muat di pil.
- `--demo` (bagian Fase 4): split media+timer → stopwatch mengantre → swipe media → timer
  berdering (expanded) → batal → tampilkan lagi. Release: ±3556 frame @144 Hz, 1–4 terlewat.

## Catatan investigasi

Beberapa screenshot GDI (`CopyFromScreen`) sempat menunjukkan pil bergeser setelah swipe. Isi back
buffer swapchain (di-dump langsung dari GPU), `PrintWindow(PW_RENDERFULLCONTENT)`, dan empat run
ulang semuanya menunjukkan gambar yang benar, sehingga dianggap artefak tangkapan. Bug nyata yang
ditemukan & diperbaiki saat itu: konten tidak ikut bergeser selama seretan.
