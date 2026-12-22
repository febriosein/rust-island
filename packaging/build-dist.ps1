# Build rilis lalu buat paket distribusi di folder dist\:
#   - DynamicIsland-<versi>-Setup.exe          installer per pengguna (tanpa admin) + uninstaller
#   - DynamicIsland-<versi>-Portable-x64.zip   tinggal ekstrak & jalankan island.exe
#   - SHA256SUMS.txt
#
#   powershell -ExecutionPolicy Bypass -File packaging\build-dist.ps1 [-SkipBuild]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$release = Join-Path $root 'target\release'
$work = Join-Path $root 'target\dist'
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $work, $dist | Out-Null

function Invoke-Cargo([string[]]$CargoArgs) {
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo $($CargoArgs -join ' ') gagal ($LASTEXITCODE)" }
}

# 1. Program island (installer dibuat terpisah, setelah semua exe ini jadi).
if (-not $SkipBuild) {
    Invoke-Cargo @('build', '--release', '--workspace', '--exclude', 'island-setup')
}
$files = [ordered]@{
    'island.exe'          = Join-Path $release 'island.exe'
    'island-settings.exe' = Join-Path $release 'island-settings.exe'
    'islandctl.exe'       = Join-Path $release 'islandctl.exe'
    'island.ico'          = Join-Path $PSScriptRoot 'island.ico'
    'LICENSE-Inter.txt'   = Join-Path $root 'crates\island-app\assets\fonts\LICENSE-Inter.txt'
}
foreach ($f in $files.Values) { if (-not (Test-Path $f)) { throw "Tidak ditemukan: $f" } }

# 2. Payload installer: [jumlah u32] lalu per file [panjang nama u16][nama UTF-8][ukuran u64][isi],
#    dikompres DEFLATE (dibaca flate2::read::DeflateDecoder di island-setup).
$raw = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter $raw
$bw.Write([uint32]$files.Count)
foreach ($name in $files.Keys) {
    $nameBytes = [System.Text.Encoding]::UTF8.GetBytes($name)
    $data = [System.IO.File]::ReadAllBytes($files[$name])
    $bw.Write([uint16]$nameBytes.Length); $bw.Write($nameBytes)
    $bw.Write([uint64]$data.Length); $bw.Write($data)
}
$bw.Flush()
$rawLength = $raw.Length
$payload = Join-Path $work 'payload.bin'
$out = [System.IO.File]::Create($payload)
$deflate = New-Object System.IO.Compression.DeflateStream($out, [System.IO.Compression.CompressionLevel]::Optimal)
$raw.Position = 0; $raw.CopyTo($deflate)
$deflate.Dispose(); $out.Dispose(); $bw.Dispose()
"Payload: {0:N1} MB -> {1:N1} MB" -f ($rawLength / 1MB), ((Get-Item $payload).Length / 1MB)

# 3. Installer.
$env:ISLAND_SETUP_PAYLOAD = $payload
try { Invoke-Cargo @('build', '--release', '-p', 'island-setup') } finally { Remove-Item Env:ISLAND_SETUP_PAYLOAD }
$setup = Join-Path $dist "DynamicIsland-$version-Setup.exe"
Copy-Item (Join-Path $release 'island-setup.exe') $setup -Force
& (Join-Path $PSScriptRoot 'check-runtime.ps1') -Files (@($files.Values | Where-Object { $_ -like '*.exe' }) + $setup)

# 4. ZIP portable.
$name = "DynamicIsland-$version"
$stage = Join-Path $work "portable\$name"
Remove-Item (Join-Path $work 'portable') -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage | Out-Null
foreach ($f in 'island.exe', 'island-settings.exe', 'islandctl.exe', 'LICENSE-Inter.txt') { Copy-Item $files[$f] $stage }
@"
Dynamic Island $version (portable)
==================================

Menjalankan
  Jalankan island.exe. Pil hitam muncul di tengah atas layar dan ikon di tray.
  Klik kanan pil / ikon tray untuk menu; island-settings.exe membuka Pengaturan.
  "Mulai bersama Windows" bisa dinyalakan di Pengaturan > Umum (menunjuk ke folder ini,
  jadi jangan pindahkan folder setelah menyalakannya).

Data
  Pengaturan : %APPDATA%\DynamicIsland\config.toml
  Log, status: %LOCALAPPDATA%\DynamicIsland\

Menghapus
  Keluar dari island (Ctrl+Alt+Q atau menu > Keluar), matikan "Mulai bersama Windows" bila
  dinyalakan, lalu hapus folder ini (dan folder data di atas bila tidak diperlukan lagi).

Windows SmartScreen bisa memperingatkan karena exe ini tidak ditandatangani: pilih
"More info" > "Run anyway".

Font Inter: SIL Open Font License 1.1 (LICENSE-Inter.txt).

---

Running: start island.exe. Settings: island-settings.exe. Data lives in %APPDATA%\DynamicIsland
and %LOCALAPPDATA%\DynamicIsland. To remove: quit the island, turn off "Start with Windows",
then delete this folder.
"@ | Set-Content -Path (Join-Path $stage 'BACA-SAYA.txt') -Encoding UTF8
$zip = Join-Path $dist "$name-Portable-x64.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal

# 5. Checksum.
$sums = Get-ChildItem $dist -File | Where-Object { $_.Name -like "DynamicIsland-$version-*" } | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
}
$sums | Set-Content -Path (Join-Path $dist 'SHA256SUMS.txt') -Encoding ASCII

""
"Selesai (versi $version):"
Get-ChildItem $dist -File | ForEach-Object { "  {0,-42} {1,8:N1} MB" -f $_.Name, ($_.Length / 1MB) }
