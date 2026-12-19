# ADR 0012 — API eksternal: named pipe, protokol v1, SDK & CLI

- Status: **Diterima** (Fase 7)
- Tanggal: 19 Desember 2026
- Referensi protokol untuk pengguna: [docs/api.md](../api.md)

## Keputusan

### Transport & protokol (`island-ipc`, Rust murni)

- Named pipe `\\.\pipe\dynamic-island-<USERNAME>`, mode byte, JSON satu baris per pesan,
  `v: 1`, nomor `req` opsional yang dipantulkan kembali. Dipilih karena semua bahasa bisa
  membukanya tanpa pustaka (PowerShell `NamedPipeClientStream`, Python `open()`, Node
  `net.connect`) dan bersifat lokal saja (tidak membuka port jaringan).
- Operasi: `hello`, `activity.start|update|end|list`, `alert.show`, `subscribe`. Event:
  `action`, `tap`, `hidden`, `ended` (+ `reason`).
- Wilayah aktivitas meniru Live Activity iPhone: compact `leading/trailing`, `minimal`, expanded
  `leading/trailing/center/bottom` (progress + ≤ 3 tombol). Setiap *slot* berisi gambar, teks,
  cincin progress (+ ikon di dalamnya), atau salah satu dari 29 ikon bawaan.
- `activity.update` = gabungan per bagian di sisi server (spesifikasi terakhir per id disimpan),
  sehingga klien cukup mengirim progress baru.
- Validasi ketat dengan pesan berbahasa Indonesia: id `[A-Za-z0-9-_.:]{1,64}`, warna `#RGB` /
  `#RRGGBB`, ikon dari daftar, gambar PNG/JPEG ≤ 256 KB (base64 / data URL; decoder sendiri,
  tanpa dependensi), teks dibersihkan dari karakter kontrol dan dipotong dengan "…", progress
  dibatasi 0–1, aktivitas kosong ditolak.
- `ttl` (default 1 jam, 10 dtk – 24 jam sejak update terakhir) agar aktivitas dari skrip yang
  crash tidak menempel selamanya.
- Fuzz sederhana di test: 4000 mutasi/potongan pesan valid tidak pernah membuat panic.

### Server (island-app `ipc_server`)

- **Keamanan**: DACL `D:P(A;;GA;;;<SID user>)` (hanya user yang menjalankan island),
  `PIPE_REJECT_REMOTE_CLIENTS`, dan `FILE_FLAG_FIRST_PIPE_INSTANCE` pada instance pertama (bila
  proses lain sudah membuat nama itu, API dimatikan dan dicatat di log, bukan diam-diam
  tersambung ke pipe orang lain).
- **Batas**: 8 koneksi, 8 aktivitas, 512 KB per baris, rate limit token bucket 30 pesan/dtk
  (burst 60) per koneksi, jawaban UI maksimal 2 dtk (`busy`).
- **Threading**: thread accept + satu thread per koneksi dengan **overlapped I/O**, karena handle
  pipe sinkron menyerialkan baca & tulis: event `subscribe` tidak bisa dikirim selama `ReadFile`
  menunggu. Thread koneksi menunggu `[data masuk, antrean event]` sekaligus.
- Pekerjaan berat dilakukan di thread koneksi: gabung update, validasi, decode base64, dan decode
  gambar WIC (dengan cache per hash isi, sehingga update progress tidak men-decode ulang). UI
  thread hanya menerima `ExternalView` yang sudah jadi lewat kanal + `WM_APP_WAKE`, lalu menjawab
  diterima/ditolak. Saat diam, server tidak memakai CPU (thread terblokir).
- Mode `--demo` tidak membuka pipe. `[api] enabled = false` (Settings → Umum) menolak semua
  permintaan kecuali `hello`, dan mengakhiri aktivitas yang ada (`ended`, `disabled`).

### Island

- `ActivityKind::External { handle, buttons }`: ikut antrean & prioritas yang sama dengan
  aktivitas bawaan (low/normal/high; *critical* hanya untuk sistem), bisa split, bisa disembunyikan
  dengan swipe (event `hidden`). Tinggi tampilan terbuka 124 DIP, atau 160 DIP bila ada tombol.
- Alert API (`AlertKind::Custom`): HUD satu baris, atau banner bila ada `text`. Durasi 1–10 dtk,
  ikut sakelar API.
- Konten baru: `Content::Pill` (tombol kapsul dengan efek hover/tekan), ikon `Check` & `Warning`.

### SDK & CLI (`island-sdk`)

- `Client` (std saja: `OpenOptions` pada path pipe, coba ulang saat `ERROR_PIPE_BUSY`), event
  yang tiba di antara jawaban disimpan untuk `next_event()`. `ActivityBuilder` hanya mengisi
  bagian yang dipanggil, sehingga hasilnya juga pas untuk `update`.
- CLI bernama **`islandctl`**, bukan `island` seperti rencana awal, karena `island.exe` sudah
  menjadi nama aplikasinya. Perintah: `ping, start, update, end, list, alert, listen, send`. Kode
  keluar: 0 ok, 1 ditolak, 2 pemakaian salah, 3 island tidak berjalan.
- Contoh tanpa pustaka tambahan: `examples/api/unduh.ps1`, `unduh.js`, `unduh.py`.

## Pengujian

- `island-ipc` (11): parse + `req` + versi default, kode error, serialisasi jawaban/event, rate
  limit, fuzz, nama pipe, aturan validasi, PNG diterima, gabungan update, alert, base64.
- `island-core` (+1): tata letak aktivitas API (compact/expanded dengan & tanpa tombol, minimal di
  split) muat di pil; handle tak dikenal → kosong.
- `island-app` (+4): start/update (handle tetap, bentuk berubah)/batas 8/end tertunda/tidak
  ditemukan; klik tombol → `action`, swipe → `hidden`, TTL → `ended ttl`, API dimatikan →
  `ended disabled` + `disabled`; durasi alert API; setiap ikon protokol punya glyph.
- `island-sdk` (2): base64 bolak-balik, builder valid + update sebagian.
- **Nyata** (island `--fake-media` + config sementara): `islandctl ping/start/update/list/alert/
  end` berhasil. Id salah → `invalid`, update id tak dikenal → `not_found`, JSON rusak → `parse`.
  Klik tombol "Hentikan" (pesan mouse ke jendela hit) → `islandctl listen` menerima
  `{"event":"action","id":"build","button":"stop"}`, lalu `ended`. Contoh PowerShell (8,5 dtk)
  dan Node (8,2 dtk) berjalan sampai selesai tanpa aktivitas tersisa.
- Belum diuji: contoh Python (Python tidak terpasang di mesin pengembangan); klien dengan
  integritas rendah / AppContainer.

## Performa

| Skenario | Hasil |
|---|---|
| `--fake-media` CPU | 0,47% satu core (sama dengan Fase 6; server tidak memakai CPU saat diam) |
| RAM `--fake-media` | ±85 MB / 71 MB private (tidak berubah) |
| `--demo` | 5769 frame, 7 terlewat; terburuk 42 ms di waktu acak (pola sama dengan Fase 6) |
| `island.exe` / `islandctl.exe` | 2,4 MB / 358 KB |
