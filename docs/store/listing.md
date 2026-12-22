# Microsoft Store — Island untuk Windows

Bahan untuk submission di [Partner Center](https://partner.microsoft.com/dashboard): langkah,
teks listing (Indonesia & Inggris), dan catatan untuk tim sertifikasi. Paket mendeklarasikan
bahasa `id-ID` dan `en-US`, jadi Partner Center meminta listing untuk **keduanya**.

> Jangan memakai nama atau merek pihak lain (mis. "Dynamic Island", "iPhone", "Apple") di nama,
> deskripsi, kata kunci, atau screenshot. Kebijakan Store melarangnya dan submission bisa ditolak.

## Langkah

1. **Akun:** daftar di <https://developer.microsoft.com/microsoft-store/register> sebagai
   *Individual developer* (gratis, memakai akun Microsoft pribadi).
2. **Pesan nama:** Partner Center → Apps and games → New product → MSIX or PWA app → nama
   **Island untuk Windows**.
3. **Identitas paket:** buka app itu → Product management → **Product identity**. Salin nilai
   `Package/Identity/Name`, `Package/Identity/Publisher`, dan
   `Package/Properties/PublisherDisplayName` ke `packaging\store-identity.json`.
4. **Buat paket** (tanpa tanda tangan; Store yang menandatangani):

   ```powershell
   powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 -Store
   ```

   Hasilnya: `dist\store\IslandUntukWindows-<versi>.msix`.
5. **Screenshot** 1920×1080 untuk kedua bahasa:

   ```powershell
   powershell -ExecutionPolicy Bypass -File packaging\store-screenshots.ps1
   ```

   Hasilnya ada di `dist\store\screenshots\id` dan `...\en` (5 gambar per bahasa). Island di
   gambar berbahasa Indonesia, sesuai data demo di `docs\img`. Gambar panggilan sengaja tidak
   dipakai karena memuat nama app pihak ketiga.
6. **Submission:** isi bagian-bagian di bawah, unggah paket di *Packages*, lalu Submit.
   Sertifikasi biasanya selesai dalam beberapa hari kerja.

## Pengaturan submission

| Bagian | Isi |
|---|---|
| Pricing and availability | Gratis; semua pasar |
| Properties → Category | Personalization (alternatif: Utilities & tools) |
| Properties → Privacy policy URL | `https://github.com/febriosein/rust-island/blob/main/docs/privasi.md` |
| Properties → Support contact | `https://github.com/febriosein/rust-island/issues` |
| Properties → System requirements | Windows 11 (paket: minimal 10.0.22000), x64 |
| Age ratings | Isi kuesioner: tanpa konten buatan pengguna yang dibagikan, tanpa pembelian, tanpa komunikasi antarpengguna, tidak mengumpulkan data pribadi. File hanya dikirim ke perangkat milik pengguna sendiri di jaringan lokal (bukan konten yang dipublikasikan). Hasil yang diharapkan: semua umur (3+) |

### Catatan untuk sertifikasi (Submission options → Notes for certification)

> The app is a desktop utility that shows a pill-shaped status overlay at the top of the screen:
> now-playing media, timers, notifications and system status.
>
> Restricted capabilities:
> - **runFullTrust**: Win32 desktop app (Rust, Direct2D/DirectComposition). It needs a
>   topmost layered window, global hotkeys, Core Audio volume and level APIs, the Windows
>   notification listener, and power/network status notifications.
> - **unvirtualizedResources** (with file system and registry write virtualization off): settings
>   are stored in `%APPDATA%\DynamicIsland\config.toml`. Users open and edit this file in their
>   own text editor from the app's tray menu, and the separate settings app (in the same package)
>   reads the same file. Virtualized writes would hide the file from the editor.
>
> No account or sign-in is needed. To test: launch "Island untuk Windows" and play music in any
> media app; the pill appears at the top center. Right-click the pill or the tray icon for the
> menu, and choose "Pengaturan/Settings" for the settings window. The Store version
> never connects to the internet.
>
> Local network use: when the user drops files on the pill and clicks the share button, the app shows
> a QR code and serves only those files over HTTP on the local network, so the user's phone can
> download them. The server listens only while the code is in use, on a random port and a random
> address. Windows Firewall asks for permission the first time. To test: drop a file on the pill,
> click the share icon, and scan the code with a phone on the same Wi-Fi.

## Listing — Bahasa Indonesia (id-ID)

**Nama:** Island untuk Windows

**Deskripsi singkat:**
Pil hitam di tengah atas layar yang berubah bentuk mengikuti musik, timer, notifikasi, dan status
Windows Anda.

**Deskripsi:**

Island untuk Windows menambahkan pil hitam kecil di tengah atas layar. Pil ini hidup: ia melebar,
membuka, dan berganti isi dengan animasi pegas yang halus, mengikuti apa yang sedang terjadi di
PC Anda.

• Musik: sampul album dan visualizer saat lagu diputar di Spotify, browser, atau app lain. Klik
untuk membuka kartu musik dengan progress dan tombol putar/jeda/lewati.
• Timer & stopwatch: langsung dari pil, dan tetap berjalan setelah PC restart.
• Status sistem: volume, brightness, mikrofon, headset, charger & baterai, mode daya, jaringan,
Bluetooth & Wi-Fi, mode pesawat, lampu malam, Caps Lock, dan Focus muncul sebentar di pil.
• Hotspot seluler: tampil selama menyala, lengkap dengan jumlah perangkat.
• Notifikasi & panggilan: banner di pil; untuk panggilan ada tombol buka app dan tutup.
• Indikator privasi saat kamera, mikrofon, atau perekam layar dipakai.
• Shelf: seret file ke pil untuk disimpan sementara, lalu buka atau seret keluar lagi.
• Kirim ke HP: klik bagikan, pindai kode QR dengan kamera HP, dan file terunduh langsung lewat Wi-Fi
yang sama. Tanpa kabel, tanpa app tambahan di HP.
• Bisa diatur sepenuhnya: hotkey, perilaku klik, ukuran teks, kurangi gerakan, kontras tinggi.
Bahasa Indonesia dan Inggris.
• API lokal untuk app & skrip Anda sendiri (progres unduhan, build, dan lainnya).

Ringan (sekitar 40–50 MB RAM, CPU ±0% saat diam) dan menyembunyikan diri saat ada game atau video
layar penuh. Tanpa akun, tanpa iklan, tanpa telemetri; versi Store tidak terhubung ke internet
(kirim ke HP hanya memakai jaringan lokal).

**Fitur produk** (satu per baris di Partner Center):
- Musik dengan sampul album, visualizer, dan kontrol
- Timer dan stopwatch langsung dari pil
- Status volume, baterai, jaringan, Bluetooth, mode pesawat, dan lainnya
- Banner notifikasi dan panggilan
- Indikator privasi kamera dan mikrofon
- Shelf file dengan drag & drop
- Kirim file ke HP lewat kode QR
- Animasi pegas yang halus, bisa dikurangi
- Bahasa Indonesia dan Inggris

**Kata kunci:** pil, notch, status bar, musik, timer, notifikasi, widget

**Yang baru (0.9.x):** Rilis pertama di Microsoft Store.

## Listing — English (en-US)

**Name:** Island untuk Windows

**Short description:**
A black pill at the top center of your screen that changes shape with your music, timers,
notifications and Windows status.

**Description:**

Island untuk Windows adds a small black pill to the top center of your screen. It is alive: it
widens, opens and swaps content with smooth spring animations, following what is happening on
your PC.

• Music: album art and a visualizer while Spotify, your browser or another app plays. Click to
open the music card with progress and play/pause/skip.
• Timers & stopwatch: right from the pill, and they keep running after a restart.
• System status: volume, brightness, microphone, headset, charger & battery, power mode, network,
Bluetooth & Wi-Fi, airplane mode, night light, Caps Lock and Focus appear briefly in the pill.
• Mobile hotspot: shown while it is on, with the number of connected devices.
• Notifications & calls: banners in the pill; calls get buttons to open the app or dismiss.
• Privacy indicators while the camera, microphone or screen capture is in use.
• Shelf: drop files on the pill to keep them handy, then open or drag them out again.
• Send to your phone: click share, scan the QR code with the phone's camera, and the files download
directly over the same Wi-Fi. No cable and no extra app on the phone.
• Fully configurable: hotkeys, click behavior, text size, reduced motion, high contrast.
Indonesian and English.
• Local API for your own apps and scripts (download progress, builds and more).

Light (about 40–50 MB of RAM, ~0% CPU when idle) and it hides itself during full-screen games and
videos. No account, no ads, no telemetry; the Store version never connects to the internet
(sending to a phone uses only your local network).

**Product features:**
- Music with album art, visualizer and controls
- Timers and stopwatch right from the pill
- Volume, battery, network, Bluetooth, airplane mode and more
- Notification and call banners
- Camera and microphone privacy indicators
- File shelf with drag and drop
- Send files to your phone with a QR code
- Smooth spring animations, with reduced motion
- Indonesian and English

**Search terms:** pill, notch, status bar, music, timer, notifications, widget

**What's new (0.9.x):** First release on the Microsoft Store.
