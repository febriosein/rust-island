# Kebijakan privasi — Island untuk Windows

*Berlaku sejak 22 Desember 2026.* [English below](#privacy-policy--island-untuk-windows)

Island untuk Windows ("island") adalah aplikasi yang berjalan sepenuhnya di PC Anda. Aplikasi ini
tidak memakai akun, tidak menampilkan iklan, dan tidak mengumpulkan data analitik atau telemetri.

## Data yang dibaca, dan untuk apa

Semua data di bawah ini hanya diproses di PC Anda untuk ditampilkan di island. Tidak ada yang keluar
dari PC, kecuali file yang Anda sendiri [kirim ke HP](#mengirim-file-ke-hp).

| Data | Kegunaan |
|---|---|
| Lagu/video yang sedang diputar (judul, artis, sampul, posisi) dari kontrol media Windows | Menampilkan musik dan tombol kontrol |
| Level suara keluaran (5 angka, di memori) | Bar visualizer. Suara tidak pernah direkam atau disimpan |
| Notifikasi Windows (bila diizinkan) | Banner notifikasi dan panggilan. Isinya tidak disimpan atau dicatat |
| Catatan pemakaian kamera/mikrofon/perekam layar dari Windows | Indikator privasi. Island tidak pernah membuka kamera atau mikrofon |
| Status sistem: volume, brightness, baterai, jaringan, Bluetooth/Wi-Fi, mode pesawat, lampu malam, mode daya, hotspot, Caps/Num Lock | HUD status |
| File yang Anda seret ke island | Hanya lokasi file yang diingat untuk shelf. File baru dibaca bila Anda membagikannya |

Dari keyboard, hanya status Caps Lock dan Num Lock yang diperiksa.

## Mengirim file ke HP

Bila Anda mengklik tombol bagikan di shelf, island menampilkan kode QR dan melayani file-file itu
**langsung dari PC Anda** ke HP yang memindainya, lewat Wi-Fi atau jaringan lokal yang sama. File tidak
lewat internet dan tidak diunggah ke layanan mana pun.

- Hanya file yang ada di shelf saat tombol diklik yang bisa diunduh, dan hanya lewat alamat acak di
  kode QR itu.
- Alamat itu berhenti berlaku saat Anda menutup kartunya, 1 menit setelah semua file terkirim, atau
  setelah 10 menit tidak dipakai.
- Koneksinya tidak dienkripsi (HTTP biasa). Di Wi-Fi umum, orang lain di jaringan yang sama secara
  teknis dapat menyadapnya, dan siapa pun di jaringan itu yang memindai kodenya bisa mengunduh. Untuk
  file rahasia, pakai jaringan sendiri atau hotspot laptop.
- Island tidak menyimpan catatan tentang file yang dikirim atau HP yang mengunduhnya.

## Penyimpanan

- Pengaturan: `%APPDATA%\DynamicIsland\config.toml`.
- Log, status timer/stopwatch, dan catatan crash: `%LOCALAPPDATA%\DynamicIsland\`.

Semuanya tetap di PC Anda. Catatan crash hanya dibagikan bila Anda sendiri mengirimkannya.
Uninstaller versi GitHub dapat sekaligus menghapus folder ini. Pada versi Microsoft Store, folder
ini tidak terhapus otomatis saat aplikasi dihapus; hapus sendiri bila tidak diperlukan lagi.

## Koneksi internet

- **Versi Microsoft Store:** island tidak menghubungi internet sama sekali (mengirim file ke HP hanya
  memakai jaringan lokal). Pembaruan diurus oleh
  Microsoft Store.
- **Versi unduhan GitHub (installer/ZIP):** satu-satunya koneksi internet adalah pengecekan versi baru,
  paling sering sekali sehari, ke `api.github.com` milik GitHub. Permintaan ini tanpa akun, cookie,
  atau identitas, dan memakai User-Agent generik. GitHub tetap melihat alamat IP Anda, seperti saat
  membuka situs web biasa. Fitur ini bisa dimatikan di Pengaturan → Umum → Pembaruan.

## API lokal

App dan skrip lain dapat mengirim aktivitas ke island lewat pipe bernama yang hanya bisa diakses
akun Windows Anda sendiri di PC ini. API ini bisa dimatikan di Pengaturan.

## Anak-anak

Island tidak ditujukan khusus untuk anak-anak dan tidak mengumpulkan data pribadi dari siapa pun.

## Perubahan & kontak

Perubahan kebijakan ini dicatat di riwayat file ini di repositori. Pertanyaan dapat diajukan lewat
[GitHub Issues](https://github.com/febriosein/rust-island/issues).

---

# Privacy policy — Island untuk Windows

*Effective 22 December 2026.*

Island untuk Windows ("the island") runs entirely on your PC. It has no accounts and no ads, and
it collects no analytics or telemetry.

## What it reads, and why

Everything below is processed only on your PC, to show it in the island. Nothing leaves the PC except
files that you yourself [send to a phone](#sending-files-to-a-phone).

| Data | Purpose |
|---|---|
| Now playing (title, artist, artwork, position) from Windows media controls | Music view and controls |
| Output audio level (5 numbers, in memory) | Visualizer bars. Audio is never recorded or stored |
| Windows notifications (if you allow it) | Notification and call banners. Content is never stored or logged |
| Camera/microphone/screen-capture usage records from Windows | Privacy indicators. The island never opens the camera or microphone |
| System status: volume, brightness, battery, network, Bluetooth/Wi-Fi, airplane mode, night light, power mode, hotspot, Caps/Num Lock | Status HUDs |
| Files you drag onto the island | Only their location is remembered for the shelf. Files are read only if you share them |

From the keyboard, only the Caps Lock and Num Lock state is checked.

## Sending files to a phone

When you click the share button on the shelf, the island shows a QR code and serves those files
**directly from your PC** to the phone that scans it, over the same Wi-Fi or local network. Files do
not go through the internet and are not uploaded to any service.

- Only the files on the shelf when you clicked the button can be downloaded, and only through the
  random address in that QR code.
- The address stops working when you close the card, 1 minute after all files were sent, or after 10
  minutes without use.
- The connection is not encrypted (plain HTTP). On public Wi-Fi, others on the same network could
  technically intercept it, and anyone on that network who scans the code can download the files. For
  confidential files, use your own network or the laptop's hotspot.
- The island keeps no record of the files sent or the phone that downloaded them.

## Storage

- Settings: `%APPDATA%\DynamicIsland\config.toml`.
- Logs, timer/stopwatch state, and crash logs: `%LOCALAPPDATA%\DynamicIsland\`.

Everything stays on your PC. Crash logs are shared only if you send them yourself. The GitHub
version's uninstaller can delete these folders. The Microsoft Store version does not remove them
when the app is uninstalled; delete them yourself if you no longer need them.

## Internet

- **Microsoft Store version:** the island never connects to the internet (sending files to a phone
  uses only the local network). Updates come from the
  Microsoft Store.
- **GitHub download (installer/ZIP):** the only internet connection is an update check, at most once a day,
  to GitHub's `api.github.com`. It has no account, cookies, or identifiers, and uses a generic
  User-Agent. GitHub still sees your IP address, as with any website. You can turn it off in
  Settings → General → Updates.

## Local API

Other apps and scripts can send activities to the island through a named pipe that only your own
Windows account on this PC can open. You can turn the API off in Settings.

## Children

The island is not directed at children and collects no personal data from anyone.

## Changes & contact

Changes to this policy are recorded in this file's history in the repository. Questions:
[GitHub Issues](https://github.com/febriosein/rust-island/issues).
