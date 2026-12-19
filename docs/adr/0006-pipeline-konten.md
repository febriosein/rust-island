# ADR 0006 — Pipeline konten: tekstur Direct2D di-cache + bar visualizer di shader

- Status: **Diterima** (Fase 1–2), **angka CPU dikoreksi** di Fase 3
- Tanggal: 19 Desember 2026

## Konteks

Saat musik diputar, bar visualizer harus bergerak ±60 fps terus-menerus. Versi pertama
menggambar seluruh konten dengan Direct2D setiap frame.

## Keputusan

1. Direct2D menggambar konten (teks, album art, ikon, progress) ke **tekstur offscreen**,
   bukan langsung ke swapchain.
2. Tekstur hanya digambar ulang jika **sidik jari konten** berubah (key node, frame, presence,
   teks, warna, hover/press, offset marquee, skala konten). Saat diam, Direct2D tidak dipanggil.
3. Tiap frame D3D11 menggambar: bentuk SDF → tekstur konten (premultiplied) → **bar visualizer
   sebagai SDF di pixel shader** dari constant buffer.
4. Selama transisi (bentuk/scene beranimasi) bar ikut digambar Direct2D agar bisa di-blur
   bersama konten; geometri bar memakai fungsi yang sama (`bar_layout`) di kedua jalur.
5. Layer bermask (potong konten mengikuti bentuk pil) hanya dipakai selama transisi.
6. Timing vblank dari DWM di-cache 0,5 dtk (sebelumnya ditanya tiap frame).

## Pengukuran

`ID2D1DeviceContext::EndDraw` memakan ±400–600 µs CPU per frame, hampir tidak bergantung pada
isi. Keputusan di atas menghapusnya dari frame visualizer: saat diam, Direct2D 0 kali per detik.

### Koreksi (Fase 3)

Angka "0,31% CPU" yang sebelumnya tercatat di sini **salah**. Angka itu diukur dengan
`Process.TotalProcessorTime`, yang dihitung per tick timer 15,6 ms sehingga semburan kerja pendek
sering tidak tercatat. Pengukuran ulang dengan `QueryProcessCycleTime` (akurat per siklus):

| Kondisi (release, 144 Hz, CPU 2,2 GHz) | CPU proses |
|---|---|
| Diam (tidak ada animasi/konten hidup) | ±0% — loop tidur total |
| Visualizer berjalan (compact, ±60–72 fps) | **±6,5% satu core** |

Per frame ±2 juta siklus: `Present` 0,5–1,4 juta, perintah D3D11 0,2–0,8 juta (biaya driver),
Direct2D 0. Bug cadence juga ditemukan dan diperbaiki: visualizer sebelumnya hanya ±36 fps.

## Tindak lanjut

✅ Selesai di [ADR 0008](0008-bar-dcomp.md): bar visualizer kini visual DirectComposition yang
dianimasikan DWM. Total saat musik diputar ±0,8% satu core (dari ±7%).
