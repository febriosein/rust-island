# Kebijakan privasi — Island untuk Windows

*Berlaku sejak 20 Desember 2026.* [English below](#privacy-policy--island-untuk-windows)

Island untuk Windows ("island") adalah aplikasi yang berjalan sepenuhnya di PC Anda. Aplikasi ini
tidak memakai akun, tidak menampilkan iklan, dan tidak mengumpulkan data analitik atau telemetri.

## Data yang dibaca, dan untuk apa

Semua data di bawah ini hanya diproses di PC Anda untuk ditampilkan di island, dan tidak pernah
dikirim ke mana pun.

| Data | Kegunaan |
|---|---|
| Lagu/video yang sedang diputar (judul, artis, sampul, posisi) dari kontrol media Windows | Menampilkan musik dan tombol kontrol |
| Level suara keluaran (5 angka, di memori) | Bar visualizer. Suara tidak pernah direkam atau disimpan |
| Notifikasi Windows (bila diizinkan) | Banner notifikasi dan panggilan. Isinya tidak disimpan atau dicatat |
| Catatan pemakaian kamera/mikrofon/perekam layar dari Windows | Indikator privasi. Island tidak pernah membuka kamera atau mikrofon |
| Status sistem: volume, brightness, baterai, jaringan, Bluetooth/Wi-Fi, mode pesawat, lampu malam, mode daya, hotspot, Caps/Num Lock | HUD status |
| File yang Anda seret ke island | Hanya lokasi file yang diingat untuk shelf; file tidak disalin atau diunggah |

Dari keyboard, hanya status Caps Lock dan Num Lock yang diperiksa.

## Penyimpanan

- Pengaturan: `%APPDATA%\DynamicIsland\config.toml`.
- Log, status timer/stopwatch, dan catatan crash: `%LOCALAPPDATA%\DynamicIsland\`.

Semuanya tetap di PC Anda. Catatan crash hanya dibagikan bila Anda sendiri mengirimkannya.
Uninstaller versi GitHub dapat sekaligus menghapus folder ini. Pada versi Microsoft Store, folder
ini tidak terhapus otomatis saat aplikasi dihapus; hapus sendiri bila tidak diperlukan lagi.

## Koneksi internet

- **Versi Microsoft Store:** island tidak menghubungi internet sama sekali. Pembaruan diurus oleh
  Microsoft Store.
- **Versi unduhan GitHub (installer/ZIP):** satu-satunya koneksi adalah pengecekan versi baru,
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

*Effective 20 December 2026.*

Island untuk Windows ("the island") runs entirely on your PC. It has no accounts and no ads, and
it collects no analytics or telemetry.

## What it reads, and why

Everything below is processed only on your PC, to show it in the island, and is never sent anywhere.

| Data | Purpose |
|---|---|
| Now playing (title, artist, artwork, position) from Windows media controls | Music view and controls |
| Output audio level (5 numbers, in memory) | Visualizer bars. Audio is never recorded or stored |
| Windows notifications (if you allow it) | Notification and call banners. Content is never stored or logged |
| Camera/microphone/screen-capture usage records from Windows | Privacy indicators. The island never opens the camera or microphone |
| System status: volume, brightness, battery, network, Bluetooth/Wi-Fi, airplane mode, night light, power mode, hotspot, Caps/Num Lock | Status HUDs |
| Files you drag onto the island | Only their location is remembered for the shelf; files are not copied or uploaded |

From the keyboard, only the Caps Lock and Num Lock state is checked.

## Storage

- Settings: `%APPDATA%\DynamicIsland\config.toml`.
- Logs, timer/stopwatch state, and crash logs: `%LOCALAPPDATA%\DynamicIsland\`.

Everything stays on your PC. Crash logs are shared only if you send them yourself. The GitHub
version's uninstaller can delete these folders. The Microsoft Store version does not remove them
when the app is uninstalled; delete them yourself if you no longer need them.

## Internet

- **Microsoft Store version:** the island never connects to the internet. Updates come from the
  Microsoft Store.
- **GitHub download (installer/ZIP):** the only connection is an update check, at most once a day,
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
