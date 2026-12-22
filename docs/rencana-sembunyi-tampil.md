# Rencana — island mudah disembunyikan dan mudah ditampilkan lagi

- Status: **Tahap A dikerjakan** ([ADR 0022](adr/0022-sembunyi-tampil.md)). Tahap B dan C belum.
- Tanggal: 22 Desember 2026
- Ringkasnya di [PLAN.md](../PLAN.md) Fase 9

## 1. Masalah

Island selalu berada di atas jendela lain, tepat di tengah atas layar. Di sana biasanya ada sesuatu.

Diukur di laptop 1536 × 960 DIP (1920 × 1200, skala 125%), jendela Edge selebar layar dengan 8 tab:

| Bagian | Dari atas layar | Akibatnya |
|---|---|---|
| Pil diam (126 × 37) | 10–47 DIP | |
| Baris tab browser | 0–42 DIP | Judul satu tab tertutup seluruhnya |
| Kolom alamat | 48–72 DIP | Aman, hanya bersentuhan |
| Pil dengan musik (200 × 37) atau timer (250 × 37) | 10–47 DIP | Menutupi lebih dari satu tab |

App yang menaruh kotak pencarian di tengah judul (VS Code, Office, Teams) terkena lebih parah.

**Yang ada sekarang belum cukup:**

| Cara | Kekurangan |
|---|---|
| Geser pil ke samping | Hanya menyembunyikan satu aktivitas; pil hitamnya tetap di sana |
| Klik kanan tray → **Jeda island** | Jauh dari pil, sulit ditemukan, dan panggilan serta alarm ikut hilang |
| Sembunyi saat layar penuh | Tidak berlaku untuk jendela maksimal biasa |
| Keluar (`Ctrl+Alt+Q`) | Timer berhenti tampil, harus dijalankan lagi |

## 2. Tujuan

1. **Satu gerakan** untuk menyembunyikan, **satu gerakan** untuk menampilkan.
2. Gerakannya **berpasangan**, jadi cukup diingat sekali: ke atas = pergi, ke bawah = kembali.
3. **Tidak pernah hilang tanpa jejak.** Selalu ada tanda di mana island berada.
4. Saat tersembunyi, **semua klik sampai ke app di belakangnya**.
5. Hal penting (panggilan, alarm) tetap sampai.

## 3. Solusi

### Tiga keadaan

```text
 TAMPIL                    TERSEMBUNYI                 MENGINTIP
 ───────────────────       ─────── ▬▬▬▬ ───────        ───────────────────
      (  pil  )            garis tipis di tepi              (  pil  )
                           atas; klik tembus           muncul sementara

 geser ke atas ──────────▶      dorong kursor ─────────▶
                                ke tepi atas
 ◀──────────────────────────────────────────── geser ke bawah (menetap)
                                ◀───────────── kursor pergi (sembunyi lagi)
```

**Garis tipis** (64 × 3 DIP) menempel di tepi atas, di tempat island berada. Ia menandai "island di sini"
tanpa menutupi apa pun. Bila kamera, mikrofon, atau perekam layar sedang dipakai, garisnya berwarna hijau,
oranye, atau merah, sehingga indikator privasi tidak ikut hilang.

### Menyembunyikan

| Cara | Untuk siapa |
|---|---|
| **Geser pil ke atas** (mouse, jari, pena) | Paling cepat; seperti melempar pil keluar layar |
| **`Ctrl+Alt+H`** | Tangan sedang di keyboard |
| Klik kanan pil → **Sembunyikan island** (baris pertama) | Yang belum tahu gerakannya; pintasannya tertulis di sana |

### Menampilkan

| Cara | Hasil |
|---|---|
| **Dorong kursor ke tepi atas**, di garis, ±0,2 dtk | Mengintip; sembunyi lagi setelah kursor pergi |
| **Geser pil ke bawah** saat mengintip | Menetap |
| **`Ctrl+Alt+H`** | Menetap |
| **Klik ikon tray** | Menetap (saat island tampil, klik tray tetap membuka Pengaturan) |
| Seret file ke garis | Shelf terbuka, seperti biasa |

### Aturan kecil yang membuatnya nyaman

- **Penting tetap lewat.** Panggilan, alarm timer, dan baterai lemah muncul sebentar lalu sembunyi lagi.
  Volume, lagu baru, dan lainnya tidak. Bisa diubah: *penting saja* / *semua* / *tidak ada*.
- **Klik cepat ke tab tidak terganggu.** Melempar kursor ke tepi atas lalu langsung mengklik tab tidak
  memunculkan island, karena harus diam 0,2 dtk tanpa tombol ditekan.
- **Petunjuk 3 kali pertama.** Saat disembunyikan, muncul tulisan singkat "Muncul lagi: kursor ke tepi
  atas" selama 2 dtk. Klik tetap tembus selama itu.
- **Setelah PC dinyalakan ulang, island tampil lagi.** Tidak ada yang mengira aplikasinya rusak.
- Bila kartu sedang terbuka, geser ke atas menutup kartunya dulu, baru menyembunyikan pilnya.
- **"Jeda island" dihapus** dan digantikan ini. Pilihan *tidak ada* di atas sama dengan Jeda, jadi
  cukup satu istilah.

### Otomatis, supaya jarang perlu digeser

Satu pilihan di Pengaturan → Umum, **Kapan island tampil**:

| Pilihan | Perilaku |
|---|---|
| **Selalu** (bawaan) | Seperti sekarang |
| **Hanya saat ada aktivitas** | Pil diam menjadi garis; muncul saat ada musik, timer, atau notifikasi |
| **Menghindar** | Menjadi garis bila ada jendela di bawahnya; tampil di desktop kosong |

Ditambah dua hal tanpa pengaturan rumit:

- **Per app:** saat disembunyikan, menu klik kanan dan Pengaturan menawarkan **Selalu sembunyikan di
  VS Code**. Pindah ke app lain, island kembali sendiri.
- **Saat jendela digeser**, island menepi sampai dilepas, karena Windows 11 menampilkan pilihan tata letak
  jendela (Snap) di tempat yang sama.

## 4. Pilihan yang tidak dipakai

| Ide | Alasan |
|---|---|
| Pil memudar saat kursor mendekat | Bertabrakan dengan klik dan hover pil; sulit dipercaya kapan bisa diklik |
| Tahan `Ctrl` agar klik tembus | `Ctrl`+klik di tab dan tautan punya arti lain (pilih banyak, buka tab baru) |
| Tombol ✕ di pil | Pil terlalu kecil; mudah tertekan tanpa sengaja |
| Klik garis untuk memunculkan | Garisnya akan mencuri klik di tepi atas tab |
| Pil dikecilkan saja | Tetap menutupi, dan isinya tidak terbaca |
| Pindah ke kiri/kanan | Memindahkan masalah, bukan menghilangkannya. Bisa ditambah nanti bila masih perlu |

## 5. Tahapan

### Tahap A — Sembunyi & tampil dengan tangan (M)

Sudah berguna sendiri dan bisa langsung dirilis.

- `island-core`: bentuk baru `Tucked` (garis 64 × 3 di tepi atas) untuk gaya pil dan notch, dengan animasi
  pegas naik dan turun; warna indikator privasi; versi *kurangi gerakan* (memudar saja).
- `island-app`: modul baru `app/tuck.rs` berisi tiga keadaan di atas; geser tegak pada mouse (sekarang
  hanya jari); saringan alert; menu; pintasan `hide` (`Ctrl+Alt+H` bebas di PC ini).
- `window.rs` dan `edge.rs`: **sensor tepi** setinggi garisnya. Begitu kursor masuk, sensor menjadi tembus klik dan posisi
  kursor diperiksa hanya selama ia masih di tepi. Saat kursor di tempat lain tidak ada kerja sama sekali.
- Tray: klik menampilkan island yang tersembunyi; ikon meredup; **Jeda** dihapus.
- `[island] alerts_when_hidden` beserta pilihannya di Pengaturan → Umum. Dimajukan dari Tahap B: tanpa
  *tidak ada*, menghapus Jeda menghilangkan kemampuan yang sudah ada.
- Teks ID/EN, panduan, dan checklist.

**Selesai jika:**

| Ukuran | Target |
|---|---|
| Dari gerakan selesai sampai area di belakang bisa diklik | ≤ 0,3 dtk |
| Dari kursor sampai di tepi hingga island bisa dipakai | ≤ 0,5 dtk |
| Klik di baris tab saat tersembunyi yang sampai ke app | 100% dari 50 klik |
| Lempar kursor ke tepi lalu langsung klik, island ikut muncul | 0 dari 50 kali |
| CPU saat diam | Tidak naik |

### Tahap B — Otomatis (M)

- `[island] visible = "always" | "activity" | "dodge"` dan `hide_in_apps = []`.
- Bagian **Sembunyikan** di Pengaturan: pilihan kapan tampil dan daftar app.
- Menepi saat jendela digeser (`EVENT_SYSTEM_MOVESIZESTART`; akhir gesernya sudah dipantau).
- `islandctl hide`, `show`, `toggle` untuk skrip dan tombol makro.

**Selesai jika:** pindah app 50 kali bolak-balik selalu benar; tidak berkedip saat jendela kecil lewat
(ada jeda ±0,3 dtk); config lama tetap terbaca.

### Tahap C — Hanya bila masih terasa kurang (S)

- **Tembus sesaat:** satu tekanan pintasan membuat pil bening dan tembus klik sampai kursor meninggalkannya,
  untuk satu klik saja.
- **Posisi** kiri / tengah / kanan.

Diputuskan setelah Tahap A dan B dipakai beberapa hari.

## 6. Pengujian

- **Unit & fuzzing:** semua urutan sembunyi, mengintip, alert, layar penuh, ganti monitor. Syarat baru:
  selama tersembunyi, area klik tidak pernah lebih besar dari sensornya.
- **Gambar acuan:** garis (biasa dan berwarna), pil dan notch, 100% dan 125%.
- **Uji nyata** dengan mouse sungguhan di atas jendela browser: tabel target Tahap A di atas.
- **Bagian baru di [checklist](uji-rilis-1.0.md)** untuk jari, pena, dan dua monitor.

## 7. Risiko

| Risiko | Penanganan |
|---|---|
| Monitor lain dipasang di atas: tepi atas bukan dinding, kursor lewat begitu saja | Zona tunggu 6 DIP di sana; pintasan dan tray selalu bisa |
| Island muncul tanpa diminta saat kursor berhenti di tepi | Jeda 0,2 dtk disetel dari uji nyata; hanya selebar garis, bukan selebar layar |
| Geser ke atas tertukar dengan geser ke samping | Arah dikunci dari gerakan pertama yang jelas |
| Jari: tepi atas layar sudah dipakai gerakan Windows | Usapan dari tepi memang kadang ditelan Windows, tetapi ketukan pada garis selalu sampai |
| Lupa cara memunculkan | Garis, petunjuk 3 kali, ikon tray yang meredup |
| Nama app Microsoft Store sulit dikenali | Pakai pencarian yang sudah ada untuk animasi sampul ([ADR 0020](adr/0020-notch-menyerap-test-render.md)) |

## 8. Yang sudah diputuskan

| Pertanyaan | Keputusan |
|---|---|
| Saat tersembunyi, apa yang tetap muncul? | Penting saja: panggilan, alarm, baterai lemah |
| Perilaku bawaan setelah dipasang? | **Selalu tampil**, sembunyi bila diminta |
| Pintasan? | `Ctrl+Alt+H` |
| **Jeda island** digabung ke fitur ini? | Ya |
