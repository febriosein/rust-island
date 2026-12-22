<#
.SYNOPSIS
  Membangun paket MSIX Island untuk Windows: target\msix\DynamicIsland-<versi>.msix (sideload),
  atau dist\store\IslandUntukWindows-<versi>.msix untuk Microsoft Store (-Store).

.DESCRIPTION
  1. cargo build --release (island, island-settings, islandctl)
  2. menyusun folder paket (exe, manifest, ikon yang digambar oleh skrip ini)
  3. makeappx pack (Windows SDK)
  4. opsional: tanda tangan dengan sertifikat .pfx (-Pfx). Paket tanpa tanda tangan tidak bisa
     di-install; lihat sign-msix.ps1 untuk sertifikat pengembangan.
  -Store: identitas paket dari packaging\store-identity.json (Partner Center > Product identity),
     tanpa tanda tangan; Microsoft Store yang menandatangani paket saat diterbitkan.
.EXAMPLE
  powershell -File packaging\build-msix.ps1
  powershell -File packaging\build-msix.ps1 -Pfx packaging\dev-cert.pfx -Publisher "CN=dynamicrust-dev"
  powershell -File packaging\build-msix.ps1 -Store
#>
param(
    [string]$Publisher = 'CN=dynamicrust-dev',
    [string]$IdentityName = 'Dynamicrust.DynamicIsland',
    [string]$PublisherDisplayName = 'dynamicrust',
    [string]$Pfx,
    [string]$PfxPassword = '',
    [switch]$Store,
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$kit = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64\makeappx.exe') } | Sort-Object Name | Select-Object -Last 1
if (-not $kit) { throw 'makeappx.exe tidak ditemukan; install Windows SDK.' }
$makeappx = Join-Path $kit.FullName 'x64\makeappx.exe'
$signtool = Join-Path $kit.FullName 'x64\signtool.exe'

if ($Store) {
    # Identitas dari Partner Center (Product identity). Parameter eksplisit menang atas file.
    $id = Get-Content (Join-Path $PSScriptRoot 'store-identity.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if (-not $PSBoundParameters.ContainsKey('IdentityName')) { $IdentityName = $id.IdentityName }
    if (-not $PSBoundParameters.ContainsKey('Publisher')) { $Publisher = $id.Publisher }
    if (-not $PSBoundParameters.ContainsKey('PublisherDisplayName')) { $PublisherDisplayName = $id.PublisherDisplayName }
    foreach ($v in $IdentityName, $Publisher, $PublisherDisplayName) {
        if (-not $v -or $v -like 'ISI-*') {
            throw 'Isi dulu packaging\store-identity.json dengan nilai Product identity dari Partner Center.'
        }
    }
    if ($Publisher -notmatch '^CN=') { throw "Publisher harus berbentuk CN=..., bukan '$Publisher'" }
    if ($Pfx) { throw 'Paket Store tidak ditandatangani sendiri (-Pfx tidak dipakai dengan -Store).' }
}

if (-not $NoBuild) {
    cargo build --release -p island-app -p island-settings -p island-sdk
    if ($LASTEXITCODE -ne 0) { throw 'cargo build gagal' }
}

# Versi paket = versi workspace (a.b.c → a.b.c.0).
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$msixVersion = "$version.0"
$out = Join-Path $root 'target\msix'
$layout = Join-Path $out 'layout'
Remove-Item $layout -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path (Join-Path $layout 'Assets') | Out-Null
foreach ($exe in 'island.exe', 'island-settings.exe', 'islandctl.exe') {
    Copy-Item (Join-Path $root "target\release\$exe") $layout
}
& (Join-Path $PSScriptRoot 'check-runtime.ps1') -Files (Get-ChildItem $layout -Filter *.exe).FullName
# Lisensi font Inter (SIL OFL 1.1) wajib ikut didistribusikan bersama font yang di-embed.
Copy-Item (Join-Path $root 'crates\island-app\assets\fonts\LICENSE-Inter.txt') $layout
(Get-Content (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw) `
    -replace '\{\{VERSION\}\}', $msixVersion `
    -replace '\{\{IDENTITY_NAME\}\}', [Security.SecurityElement]::Escape($IdentityName) `
    -replace '\{\{PUBLISHER_DISPLAY_NAME\}\}', [Security.SecurityElement]::Escape($PublisherDisplayName) `
    -replace '\{\{PUBLISHER\}\}', [Security.SecurityElement]::Escape($Publisher) |
    Set-Content (Join-Path $layout 'AppxManifest.xml') -Encoding utf8

# Ikon: ubin gelap membulat + pil putih + titik hijau (sama dengan ikon jendela Settings).
Add-Type -AssemblyName System.Drawing
function New-Logo([int]$size, [string]$path, [bool]$tile = $true) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = [double]$size
    function RoundRect($x, $y, $w, $h, $r) {
        $p = New-Object System.Drawing.Drawing2D.GraphicsPath
        $d = [float](2 * $r)
        $p.AddArc([float]$x, [float]$y, $d, $d, 180, 90); $p.AddArc([float]($x + $w - $d), [float]$y, $d, $d, 270, 90)
        $p.AddArc([float]($x + $w - $d), [float]($y + $h - $d), $d, $d, 0, 90); $p.AddArc([float]$x, [float]($y + $h - $d), $d, $d, 90, 90)
        $p.CloseFigure(); return $p
    }
    if ($tile) {
        $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 31, 35, 46))), (RoundRect 0 0 $s $s ($s * 0.22)))
    }
    $g.FillPath([System.Drawing.Brushes]::White, (RoundRect ($s * 0.13) ($s * 0.39) ($s * 0.62) ($s * 0.22) ($s * 0.11)))
    $g.FillEllipse((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 52, 199, 89))), [float]($s * 0.745), [float]($s * 0.445), [float]($s * 0.11), [float]($s * 0.11))
    $g.Dispose(); $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
$assets = Join-Path $layout 'Assets'
New-Logo 44 (Join-Path $assets 'Square44x44Logo.png')
New-Logo 150 (Join-Path $assets 'Square150x150Logo.png')
New-Logo 50 (Join-Path $assets 'StoreLogo.png')
# Ikon taskbar/Start tanpa latar (targetsize, unplated).
foreach ($n in 16, 24, 32, 48, 256) {
    New-Logo $n (Join-Path $assets "Square44x44Logo.targetsize-$n`_altform-unplated.png") $false
}

if ($Store) {
    $storeOut = Join-Path $root 'dist\store'
    New-Item -ItemType Directory -Force -Path $storeOut | Out-Null
    $msix = Join-Path $storeOut "IslandUntukWindows-$version.msix"
} else {
    $msix = Join-Path $out "DynamicIsland-$version.msix"
}
& $makeappx pack /d $layout /p $msix /o | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'makeappx gagal' }

if ($Store) {
    "Paket Microsoft Store (tanpa tanda tangan; Store yang menandatangani): $msix"
    'Unggah file ini di Partner Center > Submission > Packages.'
} elseif ($Pfx) {
    & $signtool sign /fd SHA256 /a /f $Pfx /p $PfxPassword $msix | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'signtool gagal (Publisher harus sama dengan subjek sertifikat)' }
    "Paket ditandatangani: $msix"
} else {
    "Paket (belum ditandatangani): $msix"
    'Tanda tangani & install: powershell -File packaging\sign-msix.ps1'
}
