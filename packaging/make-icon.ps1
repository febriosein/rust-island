# Buat packaging\island.ico (16–256 px, entri PNG) dari logo yang sama dengan paket MSIX:
# ubin gelap membulat + pil putih + titik hijau. Hasilnya disimpan di repo; jalankan lagi hanya
# bila desain logo berubah.
#
#   powershell -ExecutionPolicy Bypass -File packaging\make-icon.ps1
param([string]$Out = (Join-Path $PSScriptRoot 'island.ico'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-LogoPng([int]$size) {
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
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 31, 35, 46))), (RoundRect 0 0 $s $s ($s * 0.22)))
    $g.FillPath([System.Drawing.Brushes]::White, (RoundRect ($s * 0.13) ($s * 0.39) ($s * 0.62) ($s * 0.22) ($s * 0.11)))
    $g.FillEllipse((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 48, 209, 88))), [float]($s * 0.745), [float]($s * 0.445), [float]($s * 0.11), [float]($s * 0.11))
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    if ($size -ge 256) {
        # 256 px: PNG (format ikon Vista+).
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
        return , $ms.ToArray()
    }
    # Ukuran lain: DIB 32-bit klasik (BITMAPINFOHEADER + piksel BGRA dari bawah + mask AND kosong),
    # agar terbaca juga oleh API lama / GDI+.
    $bw = New-Object System.IO.BinaryWriter $ms
    $maskStride = [int]([math]::Ceiling($size / 32.0) * 4)
    $bw.Write([uint32]40); $bw.Write([int32]$size); $bw.Write([int32](2 * $size))
    $bw.Write([uint16]1); $bw.Write([uint16]32); $bw.Write([uint32]0)
    $bw.Write([uint32]($size * $size * 4 + $maskStride * $size))
    $bw.Write([int32]0); $bw.Write([int32]0); $bw.Write([uint32]0); $bw.Write([uint32]0)
    for ($y = $size - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $size; $x++) {
            $c = $bmp.GetPixel($x, $y)
            $bw.Write([byte]$c.B); $bw.Write([byte]$c.G); $bw.Write([byte]$c.R); $bw.Write([byte]$c.A)
        }
    }
    $bw.Write((New-Object byte[] ($maskStride * $size)))
    $bw.Flush(); $bmp.Dispose()
    return , $ms.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($s in $sizes) { , (New-LogoPng $s) }
$fs = [System.IO.File]::Create($Out)
$w = New-Object System.IO.BinaryWriter $fs
# ICONDIR
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]; $len = $images[$i].Length
    $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256))   # 256 ditulis 0
    $w.Write([byte]0); $w.Write([byte]0)                     # palet, cadangan
    $w.Write([uint16]1); $w.Write([uint16]32)                # bidang, bit per piksel
    $w.Write([uint32]$len); $w.Write([uint32]$offset)
    $offset += $len
}
foreach ($img in $images) { $w.Write($img) }
$w.Dispose(); $fs.Dispose()
"Ikon: $Out ($((Get-Item $Out).Length) byte, $($sizes.Count) ukuran)"
