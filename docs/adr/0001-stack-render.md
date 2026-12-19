# ADR 0001 — Stack render: DirectComposition + D3D11 (SDF) + Direct2D

- Status: **Diterima** (Fase 0, spike S1)
- Tanggal: 19 Desember 2026

## Konteks

Island harus berupa jendela transparan per-piksel, selalu di atas, tidak mencuri fokus, dan
bisa dianimasikan di refresh rate monitor penuh tanpa patah.

## Keputusan

- Jendela Win32 `WS_POPUP` + `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP`.
- Swapchain `CreateSwapChainForComposition` (flip sequential, BGRA8, alpha premultiplied) dipasang
  ke visual DirectComposition.
- Bentuk island digambar oleh pixel shader SDF (D3D11) dalam satu segitiga layar penuh.
- Konten (teks, progress) digambar Direct2D/DirectWrite di device dan back buffer yang sama.
- Kanvas jendela berukuran tetap (480×240 DIP); hanya bentuk di dalamnya yang dianimasikan.
- Crate `windows` **0.101** (API sama dengan seri 0.6x; `HSTRING` tidak lagi `Display` → pakai
  `to_string_lossy()`, field `TimeSpan.duration` / `DateTime.universal_time` kini snake_case).

## Hasil spike (mesin dev: 1920×1080 @ 144 Hz, skala 125%, GPU hardware)

| Pengukuran | Hasil |
|---|---|
| Transparansi per-piksel di atas app lain | ✅ (lihat screenshot di catatan uji) |
| Teks DirectWrite grayscale AA di atas permukaan transparan | ✅ tajam |
| Pil, kapsul, sudut membulat besar, lingkaran split + efek gooey | ✅ |
| CPU saat diam | **0,0 ms / 5 dtk** (loop tidur total) |
| RAM (release) | ±57 MB working set (didominasi driver D3D/D2D) |
| Ukuran exe release | 242 KB |

## Temuan

1. **DrawText pertama memakan ±40 ms** (DirectWrite memuat font + glyph cache) → expand pertama
   patah 1 frame. Solusi: `Renderer::warm_up()` menggambar teks tak terlihat saat startup.
   Setelahnya: 0 frame terlewat.
2. **Start pertama setelah build baru** memakai ±0,8 dtk CPU di thread driver GPU (kompilasi
   shader cache driver), sekali saja. Run berikutnya 0 ms. Di Fase 1 shader dikompilasi saat build
   (`fxc`) agar `D3DCompile` runtime juga hilang.
3. RAM ±57 MB sudah dekat target 60 MB. Dipantau di Fase 1 (hindari resource yang tidak perlu,
   satu device untuk semua).
