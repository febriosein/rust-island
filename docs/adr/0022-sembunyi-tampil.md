# ADR 0022 — Island bisa disembunyikan dan ditampilkan dengan satu gerakan

- Status: **Diterima**
- Tanggal: 22 Desember 2026
- Rencana lengkap: [rencana-sembunyi-tampil.md](../rencana-sembunyi-tampil.md) (ini Tahap A)
- Mengubah: **Jeda island** di menu tray ([ADR 0011](0011-settings-integrasi-os.md)) digantikan fitur ini

## Konteks

Island menutupi tab browser atau kotak pencarian di tengah atas layar. Satu-satunya jalan adalah Jeda di
menu tray: jauh dari pil, dan panggilan serta alarm ikut hilang.

## Keputusan

### Tiga keadaan (`app/tuck.rs`)

| Keadaan | Di layar | Berpindah |
|---|---|---|
| Tampil | Seperti biasa | Geser pil ke atas, `Ctrl+Alt+H`, menu → Tersembunyi |
| Tersembunyi | Garis 64 × 3 DIP di tepi atas, tembus klik | Kursor diam di garis, atau disentuh → Mengintip |
| Mengintip | Seperti biasa | Kursor pergi → Tersembunyi; geser ke bawah → Tampil |

- `scheduler::present` hanya mengenal tampil / tersembunyi / layar penuh. Kartu dan alert yang lolos tetap
  digambar seperti biasa selagi tersembunyi, jadi alarm, QR, dan shelf tidak butuh jalur sendiri.
- Yang lolos diatur `[island] alerts_when_hidden`: `important` (panggilan, alarm, baterai lemah), `all`, atau
  `none`. Semula direncanakan untuk Tahap B; dimajukan karena tanpa `none`, menghapus Jeda berarti
  menghilangkan kemampuan yang sudah ada.
- Tidak disimpan saat island ditutup: setelah dimulai ulang, island selalu tampil.
- Bila `Ctrl+Alt+H` sudah dipakai pengguna untuk aksi island yang lain, aksi itu yang menang.

### Garis tipis

Bentuk yang sama dengan pil, hanya lebih kecil dan dinaikkan (`ShapeAnim::lift`), sehingga pegasnya menyambung
dan bisa dibalik di tengah jalan. Warnanya abu-abu agar terbaca di atas app terang maupun gelap, dan
memakai warna titik privasi bila kamera, mikrofon, atau perekam layar dipakai. Gerak dikurangi: memudar
di tempat, tanpa meluncur.

### Klik selalu sampai ke app di belakangnya

Area klik menyusut menjadi sensor 96 × 3 DIP di tepi atas **sejak** pil dilepas, tidak menunggu animasinya.
Sensornya pun tidak boleh mencuri klik, karena tab browser bisa diklik di baris piksel pertama:

1. Gerakan kursor pertama di sensor → jendela sensornya dilepas, jadi klik berikutnya tembus.
2. Selama kursor di tepi, posisinya diperiksa tiap 30 ms (`edge.rs`). Diam 0,2 dtk tanpa tombol ditekan →
   island muncul. Bergeser lebih dari 8 DIP mengulang hitungannya.
3. Ada yang diklik, atau island baru saja disembunyikan → tunggu sampai kursor pergi dulu.
4. Kursor pergi → sensor dipasang lagi, dan tidak ada pekerjaan sama sekali.

Ditolak: hook mouse global (`WH_MOUSE_LL`) dan raw input, karena keduanya membangunkan island di setiap
gerakan mouse di mana pun; dan `WS_EX_TRANSPARENT` permanen, karena berarti memeriksa kursor terus-menerus.

Bila ada monitor lain tepat di atasnya, kursor tidak berhenti di tepi. Di sana sensornya 6 DIP.

### Seretan

- Mouse ditangkap (`SetCapture`) sejak ditekan, bukan sejak menyeret: lemparan cepat sudah di luar pil
  sebelum gerakan berikutnya tercatat. Akibatnya, melepas tombol di luar pil bukan lagi klik.
- Arah dikunci dari gerakan pertama yang jelas: tegak = sembunyi / menetap, mendatar = sembunyikan aktivitas.
- Kartu terbuka: geser ke atas menutup kartunya dulu. Alarm yang berdering tidak bisa digeser pergi.

### Tray

Ikon meredup selagi tersembunyi, dan klik pertama menampilkan island; klik berikutnya membuka Pengaturan.

## Hasil uji

Mouse sungguhan (`SendInput`) di atas jendela uji, laptop 1920 × 1200 skala 125%, musik diputar:

| Ukuran | Target | Pil | Notch |
|---|---|---|---|
| Pil dilepas → klik di belakangnya tembus | ≤ 0,3 dtk | 0,01 dtk | 0,01 dtk |
| Pil dilepas → yang di belakangnya terlihat | ≤ 0,3 dtk | 0,11 dtk | 0,17 dtk |
| Kursor diam di tepi → island bisa dipakai | ≤ 0,5 dtk | 0,21 dtk | 0,21 dtk |
| Lempar ke tepi lalu klik (jeda 20–150 ms) yang sampai ke app | 50 dari 50 | 50 | 50 |
| Island ikut muncul saat itu | 0 dari 50 | 0 | 0 |
| Klik 1–7 ms setelah kursor sampai | – | 20 dari 20 | 20 dari 20 |
| Klik di deretan tab yang sampai ke app | 50 dari 50 | 50 | 50 |
| CPU selama tersembunyi, juga dengan kursor diam di tepi | tidak naik | 0,00% | – |

Uji ini menemukan satu bug yang lolos dari tes otomatis: di gaya notch sensornya jatuh di atas layar, sehingga
island tidak bisa dimunculkan dengan kursor. Sekarang fuzzing juga memeriksa letak sensor di kedua gaya.

Dengan sentuhan tiruan, mengetuk garis selalu memunculkan island, dan geser ke bawah membuatnya menetap. Mengusap dari luar layar ke bawah kadang
ditelan gestur tepi Windows, jadi panduan hanya menyebut "ketuk".

**Belum diuji:** jari dan pena sungguhan, dua monitor, serta menyeret file ke garis dan keluar dari shelf
dengan mouse sungguhan. Yang terakhir perlu dicoba (checklist G dan K15), karena mouse sekarang ditangkap
sejak ditekan.
