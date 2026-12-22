# ADR 0021 — Kirim file ke HP lewat kode QR

- Status: **Diterima**
- Tanggal: 22 Desember 2026
- Mengubah: tombol bagikan di shelf (PLAN §3 no. 13); panel Bagikan Windows pindah ke **Cara lain**

## Konteks

Nearby Share tidak ada di iPhone, dan AirDrop tidak ada di Windows. Yang diminta: seret file ke island,
klik bagikan, pindai QR dengan iPhone, lalu file masuk ke folder Unduhan.

## Pilihan

| Cara | Alasan |
|---|---|
| **Server HTTP di laptop, jaringan yang sama** (dipilih) | Tanpa internet, akun, atau app di HP; secepat Wi-Fi-nya; file tidak singgah di mana pun |
| Unggah ke layanan awan | File keluar dari PC ke pihak ketiga, memakai kuota, dan butuh server |
| HTTPS lokal | Butuh sertifikat yang dipercaya HP. Sertifikat buatan sendiri memunculkan peringatan yang menakutkan |
| Bluetooth | iPhone tidak menerima file lewat Bluetooth biasa |

## Keputusan

### Server (`crates/island-share`)

- Hidup hanya selama kartu dipakai: berhenti saat **✕**, shelf dikosongkan atau dimatikan, island
  disembunyikan, 1 menit setelah semua terkirim, atau 10 menit tidak dipakai. Jeda 1 menit perlu karena
  browser bisa meminta ulang file sesudah pemilik HP mengetuk "Unduh".
- Terikat ke **satu alamat** (Wi-Fi, kabel, atau hotspot laptop), port acak. Bila ada perangkat di hotspot,
  alamat hotspot didahulukan. Laptop pindah jaringan → kartu berkata gagal, bukan QR yang mati diam-diam.
- Alamat memuat teks acak 96 bit; selain itu 404. File dipilih lewat **nomor**, bukan nama atau path,
  jadi tidak ada cara meminta file lain. Hanya `GET`/`HEAD`; paling banyak 16 koneksi.
- HTTP ditulis sendiri (±300 baris) karena yang dibutuhkan sedikit: `Range` (melanjutkan unduhan),
  nama file Unicode, dan kepala keamanan. HTML dan SVG dikirim sebagai data biasa agar tidak dijalankan.
- Folder dan "Unduh semua" dikirim sebagai ZIP tanpa kompresi yang dibuat sambil jalan: tidak ada file
  sementara dan ukurannya diketahui di awal, sehingga kemajuannya tepat. Batasnya 4 GB (tanpa ZIP64).
- Selama mengirim, laptop dicegah tertidur.

### Windows Firewall

- Island **tidak mengubah** firewall dan tidak meminta admin. Windows bertanya sendiri saat server
  pertama kali dibuka; pengguna memilih Izinkan.
- Bila aturannya menolak, kartu berkata begitu dan memberi tombol **Buka Firewall**. Statusnya dibaca
  dari daftar aturan (`INetFwPolicy2`), karena `INetFwMgr::IsPortAllowed` selalu menjawab tidak.
- **Versi Store:** folder paketnya berganti di setiap versi, jadi Windows kemungkinan bertanya lagi
  setelah pembaruan. Ekstensi `windows.firewallRules` di manifest bisa menghindarinya; belum dipasang
  karena belum bisa diuji tanpa paket yang ditandatangani.

### Kartu di island

- Aktivitas baru `Send`. Kartunya **tidak menutup sendiri** selama menunggu HP. Diklik → mengecil
  menjadi pil dengan cincin kemajuan. Shelf disembunyikan selama itu karena filenya sama.
- QR selalu 37 modul termasuk tepi putih, digambar 148 DIP (4 piksel per modul di 100%). Tepi putih dan
  sudutnya dijaga agar kamera bisa membacanya di latar hitam.
- Kemajuan dikejar halus dari kabar 10×/dtk. Unduhan di bawah 0,35 dtk tidak menampilkan cincin.
- Geser untuk menyembunyikan menghentikan QR yang belum dipakai, tetapi membiarkan unduhan yang sedang
  berjalan selesai: tidak ada server yang jalan tanpa terlihat.

## Batasan

- **iPhone selalu minta satu ketukan "Unduh"**; Safari tidak mengizinkan unduhan diam-diam.
- Tidak dienkripsi: orang di Wi-Fi yang sama secara teknis bisa menyadap. Ditulis di panduan dan
  kebijakan privasi.
- Wi-Fi tamu atau kampus sering mengisolasi perangkat. Jalan keluarnya hotspot laptop.
- "Terkirim" berarti HP sudah menerima semua byte, bukan bahwa pemiliknya sudah mengetuk "Unduh".

## Hasil uji

- `island-share`: server sungguhan di 127.0.0.1 (satu file, beberapa file, folder, `Range`, token
  salah, batal di tengah, permintaan rusak); ZIP dibuka dengan `tar.exe` Windows.
- QR **dibaca kembali dari piksel island** yang dirender, di skala 100–200%, pil dan notch.
- Fuzzing: kabar server datang acak, juga dari pengiriman yang sudah ditutup.
- Program rilis dengan mouse sungguhan (server di 127.0.0.1, HP ditiru `curl`): seret 1 file → klik
  bagikan → QR terbaca dari foto layar → unduhan 24 MB utuh → kartu menutup sendiri; 7 item termasuk
  folder → daftar dan ZIP; **✕** di tengah unduhan memutus unduhan dan menutup port; **Cara lain**
  membuka panel Bagikan Windows.
- **Belum diuji:** iPhone sungguhan, dialog Windows Firewall, hotspot, dan file di atas 1 GB.
