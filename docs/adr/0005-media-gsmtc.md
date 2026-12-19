# ADR 0005 — Now Playing lewat GSMTC

- Status: **Diterima** (Fase 0, spike S5)
- Tanggal: 19 Desember 2026

## Hasil (`spikes/media-probe`, exe biasa tanpa identity, video YouTube di Chrome)

| Uji | Hasil |
|---|---|
| `GlobalSystemMediaTransportControlsSessionManager::RequestAsync` | ✅ siap dalam 16–22 ms |
| Daftar sesi / sesi aktif | ✅ Chrome terdeteksi |
| Metadata (judul, artis/channel) | ✅ (album kosong untuk YouTube) |
| Status putar | ✅ `Playing` (4) / `Paused` (5) |
| Durasi & kemampuan kontrol | ✅ play/pause & seek tersedia; next/prev tidak (video tunggal) |
| Album art → WIC decode → warna dominan | ✅ PNG 150×83 (thumbnail YouTube, **tidak persegi**), 8–14 ms, `#D38B4E` |
| `TryTogglePlayPauseAsync` | ✅ ±1 ms |
| Event `PlaybackInfoChanged` / `TimelinePropertiesChanged` | ✅ langsung setelah aksi |
| Event `MediaPropertiesChanged` (ganti lagu) | ⏳ belum dipicu (butuh ganti video/lagu) |

## Temuan

1. **Posisi timeline jarang diperbarui.** Chrome hanya melaporkan posisi saat status berubah
   (dan sesekali sesudahnya). Island harus mengekstrapolasi sendiri:
   `posisi + (sekarang − LastUpdatedTime) × PlaybackRate` saat `Playing`.
   `LastUpdatedTime` berupa FILETIME (100 ns sejak 1601).
2. **Event terkirim ganda.** `PlaybackInfoChanged` datang dua kali untuk satu perubahan →
   provider harus melakukan dedupe (bandingkan dengan state terakhir) sebelum mengirim ke UI.
3. **Album art tidak selalu persegi.** Thumbnail video 16:9 harus di-crop tengah (aspect-fill)
   ke sudut membulat persegi seperti iPhone.
4. Next/prev bisa tidak tersedia → tombol di tampilan expanded harus mengikuti
   `PlaybackInfo.Controls` (redup/disembunyikan).

## Keputusan

GSMTC menjadi sumber utama Now Playing (Fase 2), tanpa package identity. Provider:
event-driven + dedupe + ekstrapolasi posisi lokal + kontrol mengikuti kapabilitas sesi.
