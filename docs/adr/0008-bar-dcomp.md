# ADR 0008 — Bar visualizer dianimasikan DirectComposition (tanpa Present)

- Status: **Diterima** (optimasi setelah Fase 3)
- Tanggal: 19 Desember 2026

## Konteks

Pengukuran akurat (ADR 0006, koreksi) menunjukkan visualizer memakan ±6,5% satu core karena
setiap frame butuh `Present` + perintah D3D11 (±2 juta siklus/frame, biaya driver), walau
yang bergerak hanya 5 bar kecil. Target plan: < 1% saat musik diputar.

## Keputusan

1. Bar menjadi **5 visual DirectComposition** di bawah visual root (di atas swapchain), dalam
   satu visual kontainer:
   - konten: satu surface DComp berwarna solid (diisi ulang hanya jika warna/ukuran berubah);
   - clip: `IDCompositionRectangleClip` dengan sudut membulat (radius = setengah lebar bar);
   - `SetBorderMode(SOFT)` agar tepi clip & posisi sub-piksel ter-anti-alias;
   - transform kontainer = skala hover/tekan berporos di tengah-atas pil (sama dengan konten).
2. Tinggi bar = `top`/`bottom` clip yang dianimasikan `IDCompositionAnimation` (dipakai ulang
   dengan `Reset`). Proses mengirim **keyframe 20×/dtk**: segmen linear 45 ms dari tinggi
   sebelumnya ke tinggi baru; DWM menginterpolasi di refresh rate penuh.
3. Lapisan DComp hanya dipakai saat island **diam** (bentuk & scene tidak beranimasi). Selama
   transisi, bar digambar Direct2D bersama konten agar ikut blur/fade/berpindah; geometrinya dari
   fungsi yang sama (`bar_layout`). Bar SDF di shader tetap sebagai fallback jika DComp gagal.
4. Main loop memisahkan `live_frames` (marquee/progress expanded, stopwatch expanded → frame
   penuh) dari `bars_live` (hanya keyframe bar, tanpa Present).
5. Capture audio disesuaikan: analisis FFT 20×/dtk (bukan 60), polling 25 ms (bukan 10).

## Hasil (release, 144 Hz, CPU 2,2 GHz, diukur dengan `QueryProcessCycleTime`)

| Kondisi | Sebelum | Sesudah |
|---|---|---|
| Compact + visualizer (render) | 6,5% | **0,56–0,59%** |
| Capture audio loopback + FFT | 0,50% | **0,19–0,24%** |
| Total saat musik diputar | ±7% | **±0,8%** |
| Demo (±2680 frame animasi @144 Hz) | 2–9 terlewat | 0–2 terlewat |

Uji visual: tinggi bar berubah antar-screenshot (mis. 12/11/11/12/15 → 12/11/12/10/5 px),
ujung membulat ter-anti-alias, tidak ada bar ganda saat berpindah antara jalur DComp dan
Direct2D (compact ↔ expanded ↔ split).

## Catatan

- Statistik frame kini memisahkan rangkaian animasi yang dipisah island diam (jeda > 250 ms);
  sebelumnya jeda itu salah terhitung sebagai frame terlewat.
- Bar memperlihatkan level audio dengan latensi ±50 ms (satu keyframe) — tidak terasa untuk
  visualizer.
