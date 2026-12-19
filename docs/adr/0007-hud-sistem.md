# ADR 0007 — HUD sistem (alert)

- Status: **Diterima** (Fase 3)
- Tanggal: 19 Desember 2026

## Keputusan

### Presentasi

- Alert adalah presentasi sementara `Presentation::Alert(AlertSize)` dengan tinggi 40 DIP dan
  lebar Small 176 / Medium 250 / Large 310. Masuk dengan spring sedikit memantul
  (`response 0.42, damping 0.7`), lalu kembali ke presentasi sebelumnya.
  *(Diperbarui ADR 0014: ukuran 192/260/328 × 37 dan spring island yang sama dengan compact.)*
- Alert **tidak menyela** saat island expanded (pengguna sedang berinteraksi) atau saat ada
  app fullscreen. Klik pada alert = tutup alert.
- Alert sejenis (mis. volume yang terus diubah) **diperbarui di tempat** dan diperpanjang;
  key node tetap sehingga tidak ada animasi ulang.
- Durasi: volume/brightness 1,6 dtk, unlock 1,8 dtk, lainnya 2,6 dtk.
- Nilai awal saat startup tidak pernah memicu alert — hanya perubahan.

### Sumber event (semua event-driven, tanpa polling)

| HUD | Sumber |
|---|---|
| Volume & mute | `IAudioEndpointVolumeCallback` di endpoint render default |
| Mute mikrofon | `IAudioEndpointVolumeCallback` di endpoint capture default |
| Perangkat output (headset) | `IMMNotificationClient::OnDefaultDeviceChanged` (peran console) + `PKEY_AudioEndpoint_FormFactor` |
| Wi-Fi / Ethernet | `NetworkInformation::NetworkStatusChanged`, ditunggu stabil 1,2 dtk |
| Charger, baterai lemah (20/10/5%), penghemat energi | `RegisterPowerSettingNotification` → `WM_POWERBROADCAST` + `GetSystemPowerStatus` |
| Brightness | Power setting `GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS` |
| Unlock (animasi gembok ala Face ID) | `WTSRegisterSessionNotification` → `WTS_SESSION_UNLOCK` |
| Caps / Num Lock | Raw Input keyboard (`RIDEV_INPUTSINK`) |
| Scroll di pil → volume | `WM_MOUSEWHEEL` → `SetMasterVolumeLevelScalar` (±2% per notch) |

## Yang ditolak

- **WMI `WmiMonitorBrightnessEvent`**: langganan event ditolak `0x80041003` (access denied)
  tanpa `CoInitializeSecurity` di level proses — rawan bentrok dengan COM lain (D3D, WIC,
  MMDevice). Diganti power setting brightness yang terbukti mengirim event saat brightness
  diubah (uji: 100 → 90 → 100).
- **`GetKeyState` untuk Caps Lock**: tidak andal dari thread latar; status dilacak sendiri dari
  event Raw Input (nilai awal dari `GetKeyState` saat startup).

## Privasi

Raw Input hanya memeriksa kode tombol Caps Lock dan Num Lock; event tombol lain langsung
diabaikan dan tidak pernah disimpan.

## Pengujian

- Unit test: kategori & perpanjangan alert, alert tidak menyela expanded/fullscreen, acuan
  status daya, ambang baterai lemah, peta roda mouse → volume, semua tata letak HUD di dalam pil.
- Event nyata: callback volume (+2% → event 50 ms kemudian → dikembalikan), brightness.
- `--demo` menampilkan semua jenis HUD; 2685 frame @144 Hz, 2 terlewat.

## Belum dikerjakan

- Baterai headset Bluetooth (tidak ada API seragam).
- Menyembunyikan flyout volume bawaan Windows (tidak ada cara resmi/andal; dibiarkan).
- Brightness dari *adaptive brightness* juga memicu alert; opsi mematikannya di Settings (Fase 6).
