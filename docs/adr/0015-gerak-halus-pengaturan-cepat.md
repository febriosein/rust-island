# ADR 0015 — Gerak lebih halus & HUD pengaturan cepat

- Status: **Diterima**
- Tanggal: 20 Desember 2026
- Melanjutkan: ADR 0014 (meniru Dynamic Island)

## Konteks

Setelah ukuran dan spring disamakan dengan iPhone (ADR 0014), pengguna meminta gerak yang lebih
halus lagi dari iPhone, UI yang lebih mirip, dan HUD untuk pengaturan Windows lain: mode pesawat,
daya, lampu malam, hotspot seluler.

## Keputusan

### Gerak

- **Konten menempel ke tepi bentuk.** Selama transisi, node yang muncul atau keluar dipetakan
  secara proporsional dari area tata letak akhir ke bentuk yang sedang bergerak
  (`scene::Area::map`, `Scene::placed_in`). Akibatnya:
  - ikon kiri ikut tepi kiri, teks kanan ikut tepi kanan, dan kontrol bawah ikut tepi bawah kartu;
  - isi lama "tertarik" ke dalam saat pil mengecil.

  Node yang dipindah dengan matched geometry tidak dipetakan, dan serah terimanya tanpa lompatan.
- Karena isi tidak lagi bisa "melompat", jeda kemunculan isi dipercepat dari 0,24 ke **0,14 dtk**
  (iPhone ±0,25 dtk) dan jeda ganti isi dari 0,24 ke 0,20 dtk.
- **Angka bergulir** seperti `numericText` iOS:
  - Hanya digit yang berubah yang bergulir (0,38 dtk, kurva spring teredam kritis).
  - Arah gulir mengikuti nilai keseluruhan: naik atau turun, seperti odometer.
  - Digit yang berubah lebih cepat dari 0,3 dtk (perseratus detik stopwatch) diganti langsung.
  - Berlaku untuk waktu musik, timer, stopwatch, persen, dan jumlah perangkat hotspot.
- **Bulge cair:** saat pil melebar atau menyempit cepat, tingginya bertambah sebanding kecepatan
  (maks. 1,8 pt) lalu kembali persis saat diam. Hanya untuk pil, bukan kartu.
- Teks digambar tanpa snap piksel (`D2D1_DRAW_TEXT_OPTIONS_NO_SNAP`), sehingga isi yang bergerak
  meluncur subpiksel dan tidak bergetar.

### UI

- Panggilan masuk memakai avatar inisial bergaya kontak iOS (gradasi #A5ABB8 → #858994), atau ikon
  telepon bila penelepon hanya berupa nomor.

### Pengaturan cepat (`island-providers::quick`)

| Fitur | Sumber | Tampilan |
|---|---|---|
| Mode pesawat | registry `RadioManagement\SystemRadioState` + `RegNotifyChangeKeyValue` | alert, pesawat jingga |
| Bluetooth / Wi-Fi | `Windows.Devices.Radios` (`StateChanged`) | alert, ikon biru |
| Lampu malam | blob `bluelightreductionstate` (byte ke-18: 0x15 nyala) + notifikasi registry | alert, matahari terbenam jingga |
| Mode daya | `PowerRegisterForEffectivePowerModeNotifications` | alert "Mode daya · Hemat daya/Seimbang/Performa" |
| Baterai penuh | status daya yang sudah ada | alert "Terisi penuh 100%" |
| Hotspot seluler | `NetworkOperatorTetheringManager` + `NetworkStatusChanged`; cek 4 dtk selama menyala, 60 dtk saat mati | **aktivitas** berprioritas rendah (seperti Personal Hotspot iPhone): cincin hijau + jumlah perangkat; kartu membuka pengaturan hotspot |

Aturan perilaku:

- Nilai pertama dari tiap sumber hanya menjadi acuan (tanpa alert).
- Perubahan radio dan jaringan dalam 3 dtk setelah mode pesawat atau radio berubah tidak
  memunculkan alert kedua.
- Masuk atau keluar penghemat energi dan mode game tidak memunculkan alert mode daya (penghemat
  energi punya alert sendiri).
- Semuanya bisa dimatikan di Settings → HUD sistem (5 sakelar baru) atau di `[hud]` config.

## Konsekuensi

- Thread provider pengaturan cepat bangun paling sering tiap 60 dtk saat hotspot mati, untuk cek
  cadangan bila `NetworkStatusChanged` tidak terpicu. Biayanya sangat kecil, tetapi berarti
  "semua thread terblokir" saat idle tidak lagi berlaku mutlak.
- Format blob lampu malam tidak terdokumentasi Microsoft. Bila suatu saat berubah, alert lampu
  malam bisa salah atau tidak muncul. Island tidak bergantung padanya untuk hal lain.
- `cargo run -p island-providers --example quick_probe` mencetak status yang dibaca, untuk
  diagnosis.
