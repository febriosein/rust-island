# Panduan pengembangan

Cara membangun, menguji, dan merilis Island untuk Windows. Untuk pemakaian sehari-hari lihat
[panduan pengguna](panduan.md); untuk alasan di balik keputusan teknis lihat [docs/adr](adr).

- [Membangun dan menjalankan](#membangun-dan-menjalankan)
- [Opsi baris perintah](#opsi-baris-perintah)
- [Test](#test)
- [Installer dan ZIP portable](#installer-dan-zip-portable)
- [Merilis lewat tag](#merilis-lewat-tag)
- [Microsoft Store](#microsoft-store)
- [Paket MSIX](#paket-msix)

## Membangun dan menjalankan

Yang dibutuhkan: Windows 11, [Rust](https://rustup.rs) stable terbaru (toolchain MSVC), dan Visual Studio
Build Tools dengan komponen C++.

```powershell
cargo build --release
```

```powershell
.\target\release\island.exe
```

Hanya satu island yang bisa berjalan sekaligus; menjalankan `island.exe` lagi membuka Pengaturan. Tutup dulu
island yang terpasang (`Ctrl+Alt+Q`) sebelum mencoba hasil build.

## Opsi baris perintah

```powershell
cargo run --release -p island-app -- --demo              # skenario otomatis (media, split, semua HUD) + statistik
cargo run --release -p island-app -- --demo --notch      # skenario yang sama dengan gaya notch
cargo run --release -p island-app -- --fake-media        # media palsu terus diputar (uji performa)
cargo run --release -p island-app -- --slowmo 0.2        # gerak lambat untuk menyetel animasi
cargo run --release -p island-app -- --no-notifications  # jangan baca notifikasi Windows
cargo run --release -p island-settings                   # aplikasi Pengaturan
```

- `DYNAMIC_ISLAND_CONFIG=<path>` memakai file config lain, dan entri autostart Windows tidak disentuh.
- `--demo` memakai config bawaan dan tidak menyentuh file maupun registry.
- `--demo` dan `--fake-media` tidak pernah mengecek versi baru.

## Test

```powershell
cargo test --workspace
```

Termasuk test render (dibandingkan dengan gambar acuan di `crates/island-app/tests/golden`) dan fuzzing. CI
menjalankan format, clippy, dan test yang sama untuk setiap push dan pull request.

Bila tampilan memang sengaja diubah, perbarui acuannya lalu periksa gambarnya:

```powershell
$env:ISLAND_UPDATE_GOLDEN = 1; cargo test -p island-app render_tests; Remove-Item Env:ISLAND_UPDATE_GOLDEN
```

Alat pengujian lain:

- `powershell -File tools\soak.ps1 -Minutes 1440`: soak test 24 jam (beban API + hot reload), mencatat memori,
  handle, dan objek GDI/USER ke CSV beserta trennya per jam. Boleh berjalan berdampingan dengan island biasa.
- `island.exe --fake-media --stats` dengan `ISLAND_PROFILE_STARTUP=1`: waktu tiap tahap startup.
- `island.exe --crash-test panic|seh`: menguji crash log (`%LOCALAPPDATA%\DynamicIsland\crashes`).
- `ISLAND_FUZZ_RUNS` dan `ISLAND_FUZZ_SEED`: jumlah putaran dan benih fuzzing.
- [Checklist uji nyata](uji-rilis-1.0.md): hal yang butuh perangkat sungguhan.

## Installer dan ZIP portable

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-dist.ps1
```

Hasilnya di `dist\`:

- `DynamicIsland-<versi>-Setup.exe`: installer per pengguna, tanpa admin (`crates/island-setup`). Membuat
  shortcut Start Menu, mendaftar di Aplikasi terpasang, menyediakan uninstaller, dan bisa menyetel "Mulai
  bersama Windows".
- `DynamicIsland-<versi>-Portable-x64.zip`: ekstrak lalu jalankan `island.exe`.
- `SHA256SUMS.txt`.

Untuk otomasi:

```text
DynamicIsland-<versi>-Setup.exe --quiet [--dir <folder>] [--autostart] [--launch]
uninstall.exe --uninstall --quiet [--purge]
```

Tidak butuh alat pihak ketiga (Inno Setup, NSIS, WiX): installernya program Rust yang membawa file
terkompresi. Ikon exe dibuat dari `packaging\island.ico` (`packaging\make-icon.ps1`) dan disematkan lewat
`packaging\winres.rs`. Exe belum ditandatangani, jadi SmartScreen bisa memperingatkan.

## Merilis lewat tag

GitHub Release dibuat oleh workflow [`release.yml`](../.github/workflows/release.yml). Naikkan `version` di
`[workspace.package]` pada `Cargo.toml`, commit, lalu push tag dengan versi yang sama dan awalan `v`:

```powershell
git tag v1.0.0
```

```powershell
git push origin v1.0.0
```

Workflow menjalankan `build-dist.ps1` di runner `windows-latest`, lalu mengunggah Setup.exe, ZIP portable, dan
`SHA256SUMS.txt` ke release tag itu:

- **Release belum ada**: dibuat dengan catatan berisi tabel unduhan serta checksum. Pesan tag beranotasi
  (`git tag -a --cleanup=verbatim v1.0.0 -F catatan.md`) menjadi pembuka catatan. Tag berakhiran seperti
  `-rc.1` ditandai prerelease.
- **Release sudah ada**: asetnya diganti (`--clobber`), dan baris checksum `<sha256>  <file>` di catatan
  rilis disamakan dengan aset baru. Bagian lain catatan tidak diubah.
- **Versi di `Cargo.toml` tidak sama dengan tag**: workflow gagal sebelum build, dengan pesan yang menyebut
  kedua versi.

Tag memicu workflow hanya bila commit-nya sudah memuat `release.yml`. Untuk membangun ulang aset tag yang
sudah ada, buka **Actions → Release → Run workflow** dan isi `tag`, atau:

```powershell
gh workflow run release.yml -f tag=v0.9.0
```

Kode selalu dibangun dari commit tag itu, bukan dari branch tempat workflow dijalankan.

## Microsoft Store

Versi Store bernama **Island untuk Windows**. Store yang menandatangani paketnya (tanpa sertifikat sendiri
dan tanpa peringatan SmartScreen) dan mengurus pembaruan. Pengecekan versi ke GitHub otomatis mati di versi
ini. Langkah Partner Center, teks listing ID/EN, dan catatan sertifikasi ada di
[store/listing.md](store/listing.md); kebijakan privasi di [privasi.md](privasi.md).

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 -Store
```

```powershell
powershell -ExecutionPolicy Bypass -File packaging\store-screenshots.ps1
```

Paket (`dist\store\IslandUntukWindows-<versi>.msix`) memakai identitas dari `packaging\store-identity.json`,
yang diisi dari Partner Center → Product identity.

## Paket MSIX

Agar terpasang seperti aplikasi biasa (Start, uninstall, autostart resmi, perintah `islandctl` di terminal
mana pun), jalankan di PowerShell **sebagai Administrator**:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\sign-msix.ps1 -Install
```

Skrip ini memakai sertifikat pengembangan (self-signed) yang hanya dipercaya di PC ini. Untuk membagikan
paket ke orang lain, tanda tangani dengan sertifikat code signing resmi
(`packaging\build-msix.ps1 -Pfx <file> -Publisher "CN=..."`).
