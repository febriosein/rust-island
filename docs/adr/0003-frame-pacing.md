# ADR 0003 — Frame pacing: waitable swapchain + sampling di vblank berikutnya

- Status: **Diterima** (Fase 0, spike S3)
- Tanggal: 19 Desember 2026

## Konteks

Animasi harus sinkron dengan refresh monitor (60–240 Hz) tanpa judder, tetapi loop harus tidur
total saat tidak ada animasi.

## Opsi yang diuji

- **waitable** — swapchain dengan `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`,
  `SetMaximumFrameLatency(1)`, ditunggu lewat `MsgWaitForMultipleObjectsEx` bersama pesan Win32.
- **compositor** — `DCompositionWaitForCompositorClock` (Windows 11).

Keduanya men-sample spring pada **prediksi vblank berikutnya** (`DwmGetCompositionTimingInfo`),
bukan pada "sekarang".

## Hasil (`island --demo`, 8 transisi termasuk satu interupsi, 144 Hz)

| Kombinasi | Frame | Terlewat | Interval terburuk |
|---|---|---|---|
| waitable / region (debug) | 957 | 0 | 8,33 ms |
| waitable / overlay (debug) | 958 | 0 | 8,28 ms |
| compositor / region (debug) | 943 | 0 | 8,17 ms |
| compositor / overlay (debug) | 941 | 2 | 13,95 ms |
| **waitable / overlay (release)** | **956** | **0** | 9,94 ms |

Periode refresh 6,94 ms; rata-rata interval 6,86–6,95 ms di semua kombinasi.

## Keputusan

- Default **waitable**: 0 frame terlewat dan tetap responsif terhadap input (pesan Win32 ikut
  dibangunkan oleh `MsgWaitForMultipleObjectsEx`).
- `compositor` dipertahankan sebagai opsi (`--pacing compositor`) untuk skenario multi-monitor
  dengan refresh berbeda; kekurangannya: tidak bisa menunggu pesan Win32 sekaligus.
- Mesin spring analitik (`island-anim`) memberi hasil identik di semua refresh rate (diuji unit).

## Tindak lanjut

Verifikasi dengan PresentMon (waktu tampil sebenarnya dari DWM) dan di monitor 60 Hz.
