# ADR 0017 — Pemberitahuan versi baru

- Status: **Diterima**
- Tanggal: 20 Desember 2026
- Melengkapi: ADR 0016 (installer & ZIP portable)

## Konteks

Sejak 0.9.0 island dibagikan lewat GitHub Releases (Setup.exe per pengguna dan ZIP portable).
Pengguna tidak punya cara mengetahui ada versi baru selain membuka halaman GitHub sendiri. Island
juga belum pernah berhubungan dengan internet, dan itu dijanjikan di panduan bagian Privasi, jadi
fitur ini harus sekecil dan setransparan mungkin.

## Keputusan

### Hanya pemberitahuan

- Island **tidak** mengunduh atau memasang apa pun. Bila ada versi lebih baru, tampil alert
  bergaya `Notice` (`AlertKind::Update`): lonceng biru + "Versi baru X tersedia" / "Version X
  available". Klik di mana saja pada pil membuka halaman release di browser bawaan
  (`Effect::OpenUrl(String)`; `Effect::OpenUri` tetap `&'static str` untuk halaman Pengaturan
  Windows).
- Pembaruan otomatis tidak dibuat: butuh verifikasi tanda tangan (exe belum ditandatangani,
  ADR 0016), penggantian exe yang sedang berjalan, dan rollback. Installer yang ada sudah bisa
  memperbarui di tempat, jadi satu klik ke halaman release cukup.
- Alert tampil 6 dtk (Notice 4 dtk) dan bertahan selama kursor di atasnya, seperti banner
  notifikasi, karena alert ini memang untuk diklik.
- Alert menunggu island **senggang**: tidak menyela alert lain, island yang terbuka, app layar
  penuh, atau island yang dijeda (`App::pending_update`, dicoba lagi di setiap `tick`). Hanya satu
  yang terbaru disimpan.

### Permintaan

- `GET https://api.github.com/repos/febriosein/rust-island/releases/latest`. Endpoint ini tidak
  pernah mengembalikan draft atau prerelease; jawaban yang tetap ditandai `draft`/`prerelease`
  diabaikan.
- **WinHTTP** lewat crate `windows` yang sudah dipakai (fitur `Win32_Networking_WinHttp`), tanpa
  crate baru dan tanpa perubahan `Cargo.lock`. JSON dibaca dengan `serde_json` yang sudah menjadi
  dependensi `island-app`. `Windows.Web.Http` (WinRT) tidak dipilih karena butuh apartment COM dan
  async di thread latar, sedangkan WinHTTP sinkron cukup untuk satu permintaan per hari.
- Tanpa identitas: tanpa autentikasi, User-Agent generik `DynamicIsland` (tanpa versi island,
  versi Windows, atau nama pengguna; GitHub menolak permintaan tanpa User-Agent), cookie
  dimatikan (`WINHTTP_DISABLE_COOKIES`), dan kebijakan autologon `HIGH` sehingga kredensial
  Windows tidak pernah dikirim otomatis, juga ke proxy. Proxy sistem diikuti
  (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`). Alamat IP tetap terlihat oleh GitHub; itu disebut di
  panduan.
- Timeout 15 dtk per tahap; jawaban dibatasi 2 MB.
- Alamat yang dibuka **tidak** diambil dari `html_url` jawaban, melainkan dibentuk dari
  `tag_name` (`update::release_page`) bila tag hanya berisi `[A-Za-z0-9.+_-]`, selain itu halaman
  daftar release. Island tidak pernah membuka URL sembarang dari jaringan.

### Versi

- `island_core::update::Version`: semver `MAJOR.MINOR.PATCH[-pre][+build]`, awalan `v`/`V` pada
  tag diabaikan, metadata build tidak memengaruhi urutan, prerelease lebih lama daripada rilis
  finalnya, identitas prerelease dibandingkan sesuai semver 2.0.0 §11 (angka < teks, angka secara
  numerik). Tag yang bukan semver tiga angka tidak pernah dianggap lebih baru.
- Dibandingkan dengan `CARGO_PKG_VERSION` `island-app` (= `[workspace.package] version`; tag
  rilis memakai versi yang sama dengan awalan `v`).

### Jadwal

- Paling sering **sekali sehari**: waktu cek terakhir (detik Unix) disimpan di
  `%LOCALAPPDATA%\DynamicIsland\update-check.txt` (`last_check=...`), file terpisah dari
  `state.txt` agar thread latar tidak berebut tulis dengan UI thread. Restart island atau PC tidak
  memicu cek tambahan.
- `update::due_in(last, now)`: 0 bila belum pernah, sudah ≥ 24 jam, atau catatan lebih dari sehari
  di masa depan (jam pernah salah / file rusak, agar tidak tertahan selamanya). Jam yang mundur
  sedikit (NTP) berarti menunggu sehari penuh, bukan cek lagi.
- Cek pertama paling cepat 90 dtk setelah island mulai: saat masuk Windows jaringan sering belum
  siap, dan startup tidak perlu bersaing.
- **Setiap jawaban HTTP** (200, 403 rate limit, 404, 5xx) dicatat sebagai cek hari itu. Hanya
  kegagalan jaringan (offline, DNS, timeout, TLS) yang dicoba lagi setelah 1 jam, karena
  permintaannya tidak sampai ke GitHub. Batas 60 permintaan/jam per IP tanpa autentikasi jauh dari
  tercapai.
- Thread `update-check` tidur dengan `recv_timeout` sampai jadwal berikutnya (paling lama 1 jam
  sekali bangun untuk menilai ulang terhadap jam dinding setelah sleep/hibernate), atau tidur
  total selama sakelar mati. Tidak ada polling.

### Config & mode

- `general.check_updates` (bawaan `true`) di `island-config`, `template.toml`, dan Settings →
  Umum → Pembaruan. Hot reload mengirim nilai baru ke thread (`UpdateChecker::set_enabled`);
  mematikannya juga membuang alert yang menunggu atau sedang tampil.
- Tidak ada cek sama sekali di `--demo` maupun `--fake-media` (mode dev yang boleh berjalan
  berdampingan dengan island asli); thread tidak dibuat. `--demo` hanya menampilkan contoh alert
  "Versi baru 1.0.0 tersedia" dari skrip, tanpa jaringan.

## Konsekuensi

- Pengguna yang memasang lewat installer atau ZIP tahu ada versi baru paling lambat sehari
  setelah rilis, tanpa island pernah mengubah dirinya sendiri.
- Janji "island tidak mengirim apa pun ke internet" di panduan diganti dengan penjelasan satu
  permintaan harian ini, cara mematikannya, dan apa yang terlihat oleh GitHub.
- Pengingat muncul lagi setiap hari selama versi lebih baru belum dipasang. Bila terasa
  mengganggu, langkah berikutnya: ingat versi yang sudah diberitahukan dan hanya beri tahu sekali
  per versi.
- Paket MSIX ikut diberi tahu walau pembaruannya lewat paket MSIX baru; halaman release tetap
  tempat yang benar.
- Test: perbandingan & urutan semver, jadwal sekali sehari (termasuk jam mundur / masa depan),
  file catatan, URL release dari tag aneh (`island-core`); evaluasi jawaban GitHub dan alert di
  `App` (klik membuka URL, hover menahan, menunggu senggang, sakelar mati) (`island-app`); default
  & simpan `check_updates` (`island-config`). Permintaan sungguhan diuji manual:
  `cargo test -p island-app update::tests::live -- --ignored --nocapture` → HTTP 200,
  `tag_name = v0.9.0` (sama dengan versi berjalan, tidak ada pemberitahuan).
