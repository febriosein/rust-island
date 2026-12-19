# API Dynamic Island (protokol v1)

App dan skrip milik Anda bisa menampilkan **aktivitas** (seperti Live Activity iPhone: unduhan,
build, ojek, skor, timer rapat, …) dan **alert** di island, lalu menerima tombol yang ditekan.

- Transport: named pipe `\\.\pipe\dynamic-island-<USERNAME>` (`%USERNAME%` user yang
  menjalankan island). Hanya proses milik user yang sama di PC ini yang bisa membukanya.
- Format: satu pesan = satu baris JSON UTF-8 diakhiri `\n`. Setiap permintaan dijawab satu baris.
- Bisa dimatikan di Settings → Umum → "API untuk app & skrip" (`[api] enabled` di config).

Cara paling cepat: CLI `islandctl` (dibangun bersama island, `target\release\islandctl.exe`):

```powershell
islandctl start build --icon download --title "Build proyek" --progress 0.3 --text 30% --button stop:Hentikan --tint "#34C759"
islandctl update build --progress 0.8 --text 80%
islandctl end build --after 2
islandctl alert "Build selesai" --text "0 error" --icon check
islandctl listen
```

Contoh lengkap tanpa pustaka tambahan: [PowerShell](../examples/api/unduh.ps1),
[Node.js](../examples/api/unduh.js), [Python](../examples/api/unduh.py). Untuk Rust: crate
`island-sdk` (`Client`, `ActivityBuilder`).

## Pesan

```text
→ {"v":1,"req":1,"op":"activity.start","id":"build","compact":{"trailing":{"text":"30%"}}}
← {"v":1,"req":1,"ok":true}
← {"v":1,"req":2,"ok":false,"error":{"code":"not_found","message":"aktivitas x tidak ada"}}
← {"v":1,"event":"action","id":"build","button":"stop"}          (setelah subscribe)
```

- `v`: versi protokol, saat ini `1` (boleh dihilangkan; versi lain ditolak dengan `version`).
- `req`: opsional, angka/teks apa pun; dikembalikan apa adanya di jawaban.

| `op` | Isi | Hasil |
|---|---|---|
| `hello` | – | `server`, `version`, `protocol`, `enabled`, `icons`, `limits` |
| `activity.start` | aktivitas lengkap (lihat di bawah) | mulai, atau ganti seluruhnya bila `id` sudah ada |
| `activity.update` | `id` + bagian yang berubah | bagian yang dikirim menggantikan bagian lama |
| `activity.end` | `id`, `dismiss_after` (0–10 dtk) | hilang (setelah menampilkan keadaan akhir) |
| `activity.list` | – | `{"ids": [...]}` |
| `alert.show` | `title`, `text?`, `icon?`, `image?`, `tint?`, `duration?` (1–10 dtk) | alert singkat; banner bila ada `text` |
| `subscribe` | – | koneksi ini mulai menerima event |

## Aktivitas

Wilayahnya mengikuti Live Activity iPhone:

```text
compact (pil satu baris):      [leading]  ………………  [trailing]
minimal (lingkaran saat split):   (minimal, default = compact.leading)
expanded (island terbuka):     [leading]  center.text            [trailing]
                                          center.subtitle
                               [bottom.progress ███████░░░]   bottom.text
                               [ tombol 1 ] [ tombol 2 ] [ tombol 3 ]
```

```json
{
  "v": 1, "op": "activity.start",
  "id": "build-42",
  "priority": "normal",
  "tint": "#34C759",
  "ttl": 3600,
  "compact": { "leading": { "icon": "download" }, "trailing": { "text": "62%" } },
  "minimal": { "progress": 0.62 },
  "expanded": {
    "leading": { "icon": "download" },
    "trailing": { "text": "62%" },
    "center": { "text": "Build proyek", "subtitle": "cargo build --release" },
    "bottom": { "progress": 0.62, "text": "2 menit lagi",
                "buttons": [ { "id": "stop", "label": "Hentikan" } ] }
  }
}
```

**Slot** (`compact.leading`, `compact.trailing`, `minimal`, `expanded.leading`,
`expanded.trailing`) berisi salah satu dari ini, diurutkan menurut prioritas tampil:

| Kolom | Arti |
|---|---|
| `image` | PNG/JPEG base64 (boleh `data:image/png;base64,…`), maks 256 KB |
| `text` | teks (compact kiri ≤ 4, kanan ≤ 12 karakter; lebih panjang dipotong "…") |
| `progress` | 0–1 → cincin; bila ada `icon` juga, ikon tampil di dalam cincin |
| `icon` | ikon bawaan (lihat daftar) |
| `color` | `#RRGGBB` untuk ikon/teks/cincin slot ini (default `tint`) |

Aturan lain:
- `id` dan id tombol: 1–64 karakter `A-Z a-z 0-9 - _ . :`.
- `priority`: `low` | `normal` | `high`. Aktivitas sistem (timer berdering) tetap di atas.
- `ttl`: aktivitas berakhir sendiri bila tidak di-update selama ini (10–86400 dtk, default 3600),
  sehingga aktivitas dari skrip yang crash tidak menempel selamanya.
- Maksimal 3 tombol (label ≤ 16 karakter); judul ≤ 60, subjudul & teks bawah ≤ 80 karakter.
- Aktivitas kosong (tanpa compact dan tanpa judul) ditolak.

**Ikon bawaan:** `music play pause next previous stop timer stopwatch bell phone download share
camera mic screen moon bolt leaf wifi lock unlock document close repeat sun headphones check
warning dot`.

## Event (setelah `subscribe`)

| `event` | Kolom | Kapan |
|---|---|---|
| `action` | `id`, `button` | tombol ditekan |
| `tap` | `id` | pengguna mengetuk ikon/judul aktivitas yang terbuka |
| `hidden` | `id` | pengguna menyembunyikan aktivitas (geser pil) |
| `ended` | `id`, `reason` | `ended` (klien), `ttl`, `disabled` (API dimatikan) |

## Kesalahan

| `code` | Arti |
|---|---|
| `parse` | bukan JSON / tidak cocok skema |
| `version` | versi protokol tidak didukung |
| `invalid` | nilai tidak valid (id, warna, ikon, gambar, tombol, …) |
| `not_found` | `id` tidak ada |
| `limit` | batas tercapai (8 aktivitas, 8 koneksi, 512 KB per pesan) |
| `rate_limited` | lebih dari 30 pesan/dtk (burst 60) per koneksi |
| `disabled` | API dimatikan di Settings |
| `busy` | island tidak menjawab dalam 2 dtk |

## Keamanan

- Pipe dibuat dengan DACL yang hanya mengizinkan SID user yang menjalankan island, menolak klien
  jaringan (`PIPE_REJECT_REMOTE_CLIENTS`), dan memakai `FILE_FLAG_FIRST_PIPE_INSTANCE` agar
  proses lain tidak bisa membuat pipe bernama sama lebih dulu.
- Semua masukan divalidasi dan dibatasi (ukuran pesan, ukuran & format gambar, panjang teks,
  jumlah aktivitas/tombol/koneksi, laju pesan). Teks dibersihkan dari karakter kontrol.
- Konten dari API tidak bisa meniru elemen sistem yang sensitif: tidak ada akses ke prioritas
  *critical*, dan alert API memakai tata letak sendiri.
