# ADR 0016 — Installer sendiri & ZIP portable

- Status: **Diterima**
- Tanggal: 20 Desember 2026
- Melengkapi: ADR 0013 (paket MSIX)

## Konteks

Paket MSIX (ADR 0013) butuh sertifikat yang dipercaya. Untuk dibagikan, itu berarti sertifikat
code signing berbayar, atau pengguna harus memasang sertifikat pengembangan sebagai Administrator.
Dibutuhkan paket yang bisa langsung dipakai siapa saja: installer biasa dan ZIP portable. Mesin
build tidak punya Inno Setup, NSIS, atau WiX.

## Keputusan

- **Installer = program Rust** (`crates/island-setup`), tanpa alat pihak ketiga:
  - File island dikompres DEFLATE oleh `packaging\build-dist.ps1` lalu disematkan
    (`include_bytes!`), dan dibuka dengan `flate2` (sudah ada di dependensi).
  - Dipasang per pengguna (`%LOCALAPPDATA%\Programs\Dynamic Island`), tanpa admin. Manifest
    `asInvoker` mencegah Windows meminta UAC untuk exe bernama "Setup".
  - Membuat shortcut Start Menu (island & Settings), entri HKCU di Aplikasi terpasang, dan
    `uninstall.exe` (salinan installer). Uninstall berjalan dari salinan di `%TEMP%` agar folder
    instalasi bisa dihapus seluruhnya, lalu salinan itu menghapus dirinya sendiri.
  - "Mulai bersama Windows" ditulis ke config island dan ke kunci Run dengan format yang sama
    dengan island, sehingga keduanya tidak saling melawan.
  - Memperbarui: island yang berjalan dari folder instalasi ditutup dulu (setelah bertanya).
  - Dialog memakai `MessageBox` dalam bahasa Indonesia atau Inggris, mengikuti bahasa Windows.
  - Mode senyap untuk otomasi dan uji: `--quiet`, `--dir`, `--no-system`, `--autostart`,
    `--launch`, `--purge`.
- **ZIP portable**: tiga exe, lisensi font, dan `BACA-SAYA.txt`. Data tetap di `%APPDATA%` dan
  `%LOCALAPPDATA%`.
- **Ikon exe**: `packaging\island.ico` (dibuat `make-icon.ps1`; DIB 32-bit untuk ukuran kecil,
  PNG untuk 256 px) disematkan ke island.exe, island-settings.exe, dan setup lewat file `.res`
  yang ditulis `build.rs` (`packaging\winres.rs`) dan diterima langsung oleh linker MSVC.
- **Runtime Visual C++ ditautkan ke dalam exe** (`crt-static` di `.cargo/config.toml`, sejak 0.9.2).
  Sampai 0.9.1 semua exe, termasuk Setup, mengimpor `VCRUNTIME140.dll`, yang tidak ada di Windows
  yang masih bersih; di mesin pengembang tidak terlihat karena runtime-nya sudah terpasang.
  `build-dist.ps1` dan `build-msix.ps1` sekarang gagal bila ada exe yang masih membutuhkannya
  (`check-runtime.ps1`).
- Build workspace biasa membuat installer dengan payload kosong, sehingga test dan clippy tetap
  cepat. Installer berisi hanya dibuat oleh `build-dist.ps1`.
- **Rilis lewat tag** (`.github/workflows/release.yml`): push tag `v<versi>`, atau jalankan
  workflow secara manual dengan input `tag` untuk tag yang sudah ada.
  - Runner `windows-latest` menjalankan `build-dist.ps1` dengan Windows PowerShell 5.1, sama
    seperti di mesin pengembang. Kode diambil dari commit tag.
  - Sebelum build, versi `[workspace.package]` di `Cargo.toml` (dibaca dengan cara yang sama
    seperti `build-dist.ps1`) harus sama dengan tag tanpa awalan `v`. Kalau tidak, workflow gagal.
  - Aset diunggah dengan `gh release` dan `GITHUB_TOKEN` (`contents: write`). Release baru diberi
    judul "Dynamic Island <versi>" dan catatan berisi tabel unduhan dan checksum, diawali pesan
    tag bila tagnya beranotasi. Tag dengan akhiran `-...` menjadi prerelease.
  - Bila release sudah ada, aset diganti (`--clobber`) dan hanya baris checksum di catatan yang
    diperbarui, karena hasil build ulang belum tentu identik byte demi byte.

## Konsekuensi

- Exe belum ditandatangani, jadi SmartScreen memperingatkan di PC lain sampai ada sertifikat code
  signing.
- Installer ±7,7 MB (payload 15,5 MB → 6,8 MB), ZIP ±6,8 MB.
- Diuji: instal senyap ke folder sementara (semua file identik dengan hasil build), uninstall
  (folder & salinan sementara terhapus). Dialog interaktif, shortcut, dan entri registry perlu
  diuji di PC sungguhan (lihat checklist rilis).
- Rilis tidak lagi bergantung pada mesin pengembang: aset dan `SHA256SUMS.txt` dibuat di runner
  GitHub dari commit tag. Langkah-langkah workflow diuji lokal (Windows PowerShell 5.1 dan Git
  Bash dengan output dialihkan seperti di runner, `gh` tiruan). Workflow-nya sendiri baru teruji
  di GitHub pada tag pertama yang memakainya.
