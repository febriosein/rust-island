# ADR 0004 — Notifikasi: baca tanpa package identity, polling sebagai jalur utama

- Status: **Diterima sebagian** (Fase 0, spike S4) — uji dengan identity ditunda ke fase packaging
- Tanggal: 19 Desember 2026

## Konteks

Plan awal berasumsi `UserNotificationListener` butuh package identity (MSIX/sparse package).

## Hasil (`spikes/notif-probe`, exe biasa tanpa identity)

| Uji | Hasil |
|---|---|
| `GetCurrentPackageFullName` | `APPMODEL_ERROR_NO_PACKAGE` (memang tanpa identity) |
| `UserNotificationListener::Current()` | ✅ |
| `GetAccessStatus()` | ✅ `Allowed` |
| `GetNotificationsAsync(Toast)` | ✅ membaca semua notifikasi aktif + nama app |
| Notifikasi uji baru (toast PowerShell) | ✅ terbaca lewat pemanggilan ulang |
| Event `NotificationChanged` | ❌ `0x80070490` (Element not found) |

## Keputusan

- Mirror notifikasi **tidak mewajibkan MSIX**. Versi portable bisa membacanya.
- Tanpa identity, perubahan dideteksi dengan **polling** `GetNotificationsAsync` (±1 detik,
  diff berdasarkan ID). Polling hanya aktif jika fitur notifikasi dinyalakan user.
- Dengan identity (MSIX/sparse package), uji ulang event `NotificationChanged` agar bisa
  real-time tanpa polling.

## Tindak lanjut

Uji identity butuh **Developer Mode** (registrasi manifest loose) atau paket bertanda tangan
dengan sertifikat tepercaya. Developer Mode di mesin dev saat ini mati, jadi uji ini
dijadwalkan bersama pekerjaan packaging.
