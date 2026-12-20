# ADR 0018 — Distribusi lewat Microsoft Store & nama "Island untuk Windows"

- Status: **Diterima**
- Tanggal: 20 Desember 2026
- Melengkapi: ADR 0013 (MSIX), 0016 (installer), 0017 (pemberitahuan versi baru)

## Konteks

Setup.exe dan ZIP dari GitHub tidak bertanda tangan, sehingga SmartScreen memperingatkan. Riset
(Desember 2026):

- Sejak 2024 sertifikat EV tidak lagi memberi reputasi SmartScreen instan. Sertifikat apa pun
  (OV/EV, Azure Artifact Signing) harus membangun reputasi lewat jumlah unduhan.
- Azure Artifact Signing untuk perorangan hanya tersedia di AS dan Kanada.
- SignPath Foundation gratis untuk open source, tetapi butuh lisensi OSI, sedangkan repo ini belum
  berlisensi.
- Paket MSIX yang dikirim ke Microsoft Store tidak perlu sertifikat sendiri, dan pendaftaran akun
  individu di Partner Center gratis. Instalasi dari Store tidak memunculkan peringatan.

"Dynamic Island" dan "iPhone" adalah merek Apple, dan memakainya di nama atau listing Store berisiko
ditolak saat sertifikasi.

## Keputusan

- Jalur utama untuk pengguna biasa adalah **Microsoft Store**, dengan nama tampilan **"Island untuk
  Windows"** (satu nama untuk kedua bahasa listing).
- Nama yang terlihat pengguna diganti: tray, judul & halaman Tentang di Settings, dialog,
  shortcut, dan entri uninstall installer, manifest MSIX, serta README. Nama internal **tidak**
  berubah demi kompatibilitas: folder data `DynamicIsland`, kunci Run, pipe, kelas jendela, folder
  instalasi `Programs\Dynamic Island`, dan nama file rilis GitHub. Installer membersihkan shortcut
  bernama lama saat memperbarui.
- `packaging\build-msix.ps1 -Store` membuat MSIX tanpa tanda tangan dengan identitas dari
  `packaging\store-identity.json` (Product identity Partner Center). Build ditolak bila identitas
  masih placeholder.
- Pengecekan versi ke GitHub (ADR 0017) **mati otomatis** saat island berjalan sebagai paket
  MSIX. Store mengurus pembaruan, dan kebijakan Store melarang mengarahkan pembaruan ke luar Store.
  Settings menampilkan keterangan sebagai ganti sakelarnya.
- Bahan submission: `docs/privasi.md` (kebijakan privasi ID/EN), `docs/store/listing.md` (langkah,
  listing ID/EN, catatan sertifikasi untuk `runFullTrust` & `unvirtualizedResources`), dan
  `packaging\store-screenshots.ps1` (screenshot 1920×1080 dari `docs/img`, tanpa nama app pihak
  ketiga).

## Konsekuensi

- Unduhan GitHub tetap tanpa tanda tangan. Bila nanti dibutuhkan, SignPath bisa ditambahkan
  setelah repo diberi lisensi open source.
- Akun Partner Center, pemesanan nama, dan pengiriman submission dilakukan pemilik akun.
  Sertifikasi Store bisa meminta perubahan, mis. pada capability terbatas.
- Versi Store tidak menghubungi internet sama sekali.
