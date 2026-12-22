# Panduan pengguna Dynamic Island untuk Windows

Island adalah pil hitam di tengah atas layar yang berubah bentuk mengikuti apa yang sedang
terjadi di PC: lagu yang diputar, timer, volume, notifikasi, panggilan, dan lainnya, seperti
Dynamic Island di iPhone.

## Memasang

**Microsoft Store** (setelah tersedia di Store): cari **Island untuk Windows**. Tanpa peringatan
keamanan, dan pembaruan dipasang otomatis oleh Store.

**Installer**: jalankan `DynamicIsland-<versi>-Setup.exe`.

1. Dipasang untuk pengguna ini saja, di `%LOCALAPPDATA%\Programs\Dynamic Island`. Tidak perlu hak
   administrator.
2. Installer bertanya apakah island dijalankan otomatis saat Windows dimulai (bisa diubah
   kapan saja di Settings → Umum), lalu menawarkan menjalankannya.
3. Island muncul di Start ("Island untuk Windows" dan "Island untuk Windows — Pengaturan"). Hapus
   lewat Pengaturan Windows → Aplikasi → Aplikasi terpasang → Island untuk Windows. Uninstaller
   bertanya apakah pengaturan & data juga dihapus.
4. Menjalankan installer versi baru di atas yang lama = memperbarui; island yang sedang
   berjalan ditutup dulu.

Windows SmartScreen bisa memperingatkan karena installer tidak ditandatangani: pilih **More
info** → **Run anyway**.

**ZIP portable** (tanpa instalasi): ekstrak `DynamicIsland-<versi>-Portable-x64.zip` ke folder mana
saja, lalu jalankan `island.exe`. Agar berjalan otomatis saat masuk Windows: klik kanan ikon tray →
**Mulai bersama Windows** (jangan pindahkan foldernya setelah itu). Untuk menghapus: keluar dari
island, lalu hapus foldernya.

**Dari kode sumber**: `cargo build --release`, lalu jalankan `target\release\island.exe` (butuh
Rust & Visual Studio Build Tools, lihat [panduan pengembangan](pengembangan.md)).

**Paket MSIX** (muncul di Start, bisa di-uninstall dari Pengaturan → Aplikasi):

1. Buka PowerShell **sebagai Administrator** di folder proyek.
2. `powershell -ExecutionPolicy Bypass -File packaging\sign-msix.ps1 -Install`
   Skrip ini membuat sertifikat pengembangan, menandatangani paket, membuat Windows
   memercayai sertifikat itu (hanya di PC ini), lalu memasang paketnya.
3. Buka **Island untuk Windows** dari Start. Perintah `islandctl` juga tersedia di terminal.

Jangan menjalankan dua versi (installer, portable, MSIX, atau hasil build) bersamaan. Yang kedua
hanya akan membuka Pengaturan milik yang pertama.

## Memperbarui

Bila ada versi baru, island memberi tahu dengan pesan **"Versi baru X tersedia"** (paling sering
sekali sehari, saat island sedang tidak dipakai untuk hal lain). Klik pesan itu untuk membuka
halaman release di browser. Island tidak mengunduh atau memasang apa pun sendiri:

- **Installer**: unduh `DynamicIsland-<versi>-Setup.exe` dari halaman itu dan jalankan. Versi lama
  diperbarui di tempat; pengaturan tetap.
- **ZIP portable**: keluar dari island, ekstrak ZIP baru ke folder yang sama (timpa file lama),
  lalu jalankan `island.exe` lagi.

Tidak ingin diberi tahu? Matikan **Pengaturan → Umum → Pembaruan → Beri tahu bila ada versi baru**.

## Sehari-hari

| Yang Anda lakukan | Yang terjadi |
|---|---|
| Putar lagu / video (Spotify, YouTube di browser, …) | Sampul lagu terbang dari jendela app ke island, lalu album art + bar visualizer; klik untuk kontrol lengkap |
| Klik pil | Buka / tutup island (atau buka app musik, bila memilih mode iPhone) |
| Tahan pil sebentar | Buka island |
| Geser pil ke kiri/kanan | Sembunyikan aktivitas itu sementara |
| Geser pil ke atas, atau `Ctrl+Alt+H` | [Sembunyikan island](#menyembunyikan-island) |
| Scroll di atas island | Ubah volume (di atas timer: ±1 menit) |
| `Shift` + scroll di atas island | Maju / mundur dalam lagu, 5 detik per langkah |
| Klik tengah | Putar / jeda |
| Klik kanan pil | Menu: stopwatch, timer, sembunyikan, shelf, banner, Pengaturan, Keluar |
| Seret file ke island | Disimpan sementara di **shelf**; seret keluar lagi, buka, atau [kirim ke HP](#mengirim-file-ke-hp) |
| Klik "Versi baru X tersedia" | Buka halaman release di browser |
| `Ctrl+Alt+S` / `Ctrl+Alt+T` | Stopwatch / timer (pintasan bisa diganti) |
| `Ctrl+Alt+Q` | Keluar |

**Dengan layar sentuh atau pena**, island bekerja seperti di iPhone:

| Gerakan | Yang terjadi |
|---|---|
| Ketuk pil | Buka app musiknya (timer, stopwatch, dan lainnya: buka island) |
| Tahan | Buka island; menutup sendiri 5 detik setelah sentuhan terakhir |
| Geser ke samping | Sembunyikan aktivitas itu sementara |
| Geser ke atas | Tutup kartu atau banner; pada pil: [sembunyikan island](#menyembunyikan-island) |
| Tahan pil yang kosong | Menu: stopwatch, timer, Pengaturan, … |

Island juga muncul sendiri sebentar saat volume, brightness, mikrofon, headset, charger,
baterai, Wi-Fi, Bluetooth, mode pesawat, lampu malam, mode daya, atau Caps Lock berubah, saat
Windows dibuka dari layar kunci, saat ada notifikasi atau panggilan masuk, dan saat
kamera/mikrofon/perekam layar mulai dipakai (titik hijau, oranye, atau merah di pil). Selama
hotspot seluler menyala, cincin hijau dan jumlah perangkat tampil di island. Saat ada game atau
video layar penuh, island bersembunyi.

## Menyembunyikan island

Island menutupi tab atau tombol yang ingin Anda klik? **Geser pilnya ke atas**, seperti melemparnya keluar
layar. Yang tersisa hanya garis tipis di tepi atas, dan semua klik di sana sampai ke app di belakangnya.

| Untuk | Caranya |
|---|---|
| Menyembunyikan | Geser pil ke atas, `Ctrl+Alt+H`, atau klik kanan pil → **Sembunyikan island** |
| Melihat sebentar | Diamkan kursor di garis itu, di tepi paling atas layar. Island pergi lagi setelah kursor pergi |
| Menampilkan seterusnya | Geser pilnya ke bawah saat ia muncul, `Ctrl+Alt+H`, atau klik ikon tray |

- **Panggilan, alarm timer, dan baterai lemah tetap muncul** sebentar, lalu island tersembunyi lagi. Yang lain
  tidak. Bisa diubah menjadi semua atau tidak ada di Pengaturan → Umum.
- Mengklik tab dengan cepat tidak memunculkan island: kursor harus diam sebentar tanpa mengklik.
- Garisnya berwarna hijau, oranye, atau merah selama kamera, mikrofon, atau perekam layar dipakai.
- Menyeret file ke garis membuka shelf, seperti menyeretnya ke pil.
- Dengan jari, ketuk garisnya untuk memunculkan island selama 5 detik.
- Setelah island atau Windows dimulai ulang, island selalu tampil lagi.

## Mengirim file ke HP

1. Seret file (atau beberapa file dan folder) ke island, lalu lepas.
2. Klik ikon **bagikan** di kartu shelf. Kode QR muncul.
3. Buka **Kamera** di iPhone, arahkan ke kode itu, lalu ketuk tautannya. Di Android, pakai kamera atau
   pemindai QR.
4. Ketuk **Unduh** saat Safari bertanya. File masuk ke app **File → Unduhan** (Downloads).

HP harus tersambung ke **Wi-Fi yang sama** dengan laptop; namanya tertulis di kartu. File dikirim
langsung dari laptop ke HP, tidak lewat internet, jadi kuota tidak terpakai.

- **Pertama kali dipakai**, Windows bertanya apakah island boleh menerima koneksi. Pilih **Izinkan**
  (Allow). Tanpa izin itu HP tidak bisa membuka tautannya; kartu akan menampilkan tombol **Buka
  Firewall**.
- Satu file langsung diunduh. Beberapa file tampil sebagai daftar, dengan tombol **Unduh semua (ZIP)**.
  Folder dikirim sebagai ZIP (paling besar 4 GB).
- iPhone selalu meminta satu ketukan **Unduh**; ini aturan Safari dan tidak bisa dilewati.
- Kartu tetap terbuka sampai selesai. Klik kartunya untuk mengecilkannya menjadi pil, atau **✕** untuk
  berhenti berbagi. Kode berhenti berlaku 1 menit setelah selesai atau setelah 10 menit tidak dipakai.
- **Cara lain** membuka panel Bagikan Windows (Nearby Share, email, dan lainnya).
- Koneksinya tidak dienkripsi. Untuk file rahasia, hindari Wi-Fi umum.

## Pengaturan

Buka dengan klik ikon tray (bila island sedang disembunyikan, klik pertama menampilkannya dulu), menu klik kanan → **Pengaturan…**, atau menjalankan island lagi.
Semua perubahan langsung berlaku. Hal yang sering diubah:

- **Umum**: bahasa, mulai bersama Windows, pemberitahuan versi baru, monitor tempat island tampil,
  gaya, perilaku klik, waktu menutup otomatis, yang tetap muncul saat island disembunyikan. Bila monitor pilihan dicabut, island pindah ke monitor
  utama dan kembali saat monitornya tersambung lagi.
- **Umum → Gaya**: **pil mengambang** (seperti iPhone) atau **notch** yang menempel ke tepi atas layar.
- **Media**: bar visualizer, sampul lagu yang terbang ke island, lama media yang dijeda tetap tampil.
- **Notifikasi**: matikan banner, sembunyikan isi pesan (berguna saat berbagi layar), bisukan
  app tertentu.
- **Hotkey**: ganti atau matikan pintasan.
- **Aksesibilitas**: kurangi gerakan, kontras tinggi, ukuran teks.

Pengaturan disimpan di `%APPDATA%\DynamicIsland\config.toml`. File ini bisa diedit dengan editor
teks apa pun (berisi penjelasan), dan island memuat ulang saat file disimpan. Hapus file itu untuk
kembali ke pengaturan bawaan.

## Privasi

- Satu-satunya hubungan ke internet adalah pengecekan versi baru: paling sering sekali sehari
  island menanyakan nomor versi terbaru ke GitHub, tanpa akun, cookie, nama, atau versi island
  (GitHub tetap melihat alamat IP, seperti saat membuka situs web biasa). Matikan di Pengaturan →
  Umum → Pembaruan; selain itu island tidak mengirim apa pun ke internet.
- File hanya keluar dari PC bila Anda mengirimnya ke HP, dan itu pun lewat jaringan lokal saja.
- Suara untuk visualizer hanya dibaca di memori sebagai 5 angka, tidak pernah direkam.
- Isi notifikasi hanya ditampilkan, tidak disimpan atau dicatat.
- Indikator kamera/mikrofon hanya membaca catatan pemakaian dari Windows; island tidak pernah
  membuka kamera atau mikrofon.
- Dari keyboard, hanya Caps Lock & Num Lock yang diperiksa.
- API untuk app & skrip hanya bisa dipakai program milik Anda di PC ini (bisa dimatikan).

## Bila ada masalah

| Masalah | Coba |
|---|---|
| Lagu tidak muncul | App harus mendukung kontrol media Windows (tombol media di keyboard berfungsi). Di browser, pastikan tab memutar suara. |
| Banner notifikasi tidak muncul | Notifikasi itu harus muncul juga sebagai pop-up Windows (bukan saat Jangan Ganggu / Focus). Cek Pengaturan → Notifikasi. |
| QR sudah dipindai tetapi halaman tidak terbuka di HP | Pastikan HP memakai Wi-Fi yang sama, bukan data seluler, dan VPN di HP mati. Bila muncul **Buka Firewall** di kartu, izinkan *island* di sana (Izinkan aplikasi melalui firewall). Wi-Fi tamu, kampus, atau hotel sering melarang perangkat saling terhubung: nyalakan **hotspot seluler** di laptop, sambungkan HP ke sana, lalu bagikan lagi. |
| Hotkey tidak bekerja | Mungkin dipakai app lain (island menampilkan pesan); ganti di Pengaturan → Hotkey. |
| Island tidak terlihat | Klik ikon tray: island mungkin sedang [disembunyikan](#menyembunyikan-island). Island juga bersembunyi saat ada app layar penuh. |
| Island macet atau tampil aneh | Klik kanan ikon tray → **Mulai ulang island**. Timer dan stopwatch tetap berjalan. |
| Island berhenti sendiri | Saat dijalankan lagi island memberi tahu; laporannya ada di `%LOCALAPPDATA%\DynamicIsland\crashes`. Log umum: `%LOCALAPPDATA%\DynamicIsland\island.log`. |
| Config rusak setelah diedit | Island menampilkan "Config tidak valid" dan tetap memakai pengaturan terakhir; perbaiki atau hapus filenya. Bila pengaturan lalu diubah lewat Settings atau menu, file lama disimpan sebagai `config.toml.bak`. |

## Menghapus

- Portable: klik kanan ikon tray → matikan **Mulai bersama Windows** → Keluar, lalu hapus folder.
- MSIX: Pengaturan → Aplikasi → Island untuk Windows → Uninstall.
- Sisa data (opsional): hapus `%APPDATA%\DynamicIsland` dan `%LOCALAPPDATA%\DynamicIsland`.
