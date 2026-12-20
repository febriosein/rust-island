# Screenshot Microsoft Store (1920x1080 PNG, Indonesia & Inggris) dari gambar island di docs\img:
# island di tengah atas layar gelap, dengan judul & keterangan di bawahnya. Latar memakai warna
# latar gambar itu sendiri (43,43,48) agar menyatu. Gambar panggilan tidak dipakai karena memuat
# nama app pihak ketiga dari data demo.
#
#   powershell -ExecutionPolicy Bypass -File packaging\store-screenshots.ps1
#
# Hasil: dist\store\screenshots\id\*.png dan dist\store\screenshots\en\*.png
param([string]$Out = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\store\screenshots'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$img = Join-Path (Split-Path $PSScriptRoot -Parent) 'docs\img'

# file gambar, judul ID, keterangan ID, judul EN, keterangan EN
$shots = @(
    @('musik-compact.png', 'Musik sekilas pandang', 'Sampul album dan visualizer langsung di pil.',
      'Music at a glance', 'Album art and a live visualizer right in the pill.'),
    @('musik-terbuka.png', 'Kontrol musik lengkap', 'Klik pil untuk progress, putar/jeda, dan lewati.',
      'Full music controls', 'Click the pill for progress, play/pause and skip.'),
    @('timer-stopwatch.png', 'Timer dan stopwatch', 'Berjalan berdampingan, dan tetap ada setelah restart.',
      'Timers and stopwatch', 'Side by side, and they survive a restart.'),
    @('hud-mikrofon.png', 'Status sistem sekilas', 'Volume, mikrofon, baterai, jaringan, mode pesawat, dan lainnya.',
      'System status at a glance', 'Volume, microphone, battery, network, airplane mode and more.'),
    @('hotspot.png', 'Hotspot seluler', 'Tampil selama menyala, lengkap dengan jumlah perangkat.',
      'Mobile hotspot', 'Shown while it is on, with the number of connected devices.')
)

$W = 1920; $H = 1080
foreach ($lang in 'id', 'en') {
    $dir = Join-Path $Out $lang
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    for ($i = 0; $i -lt $shots.Count; $i++) {
        $s = $shots[$i]
        $title = if ($lang -eq 'id') { $s[1] } else { $s[3] }
        $sub = if ($lang -eq 'id') { $s[2] } else { $s[4] }
        $bmp = New-Object System.Drawing.Bitmap $W, $H
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'; $g.InterpolationMode = 'HighQualityBicubic'
        # Latar: warna latar gambar island (43,43,48) di bagian atas, menggelap perlahan ke bawah.
        $rect = New-Object System.Drawing.Rectangle 0, 0, $W, $H
        $g.Clear([System.Drawing.Color]::FromArgb(255, 43, 43, 48))
        # Gradasi mulai di bawah gambar terbesar (kartu musik, ±490 px) agar tidak ada sambungan.
        $fade = New-Object System.Drawing.Rectangle 0, 520, $W, ($H - 520)
        # Brush sedikit lebih besar dari area isi: GDI+ mengulang warna ujung di baris pertama.
        $brushRect = New-Object System.Drawing.Rectangle 0, ($fade.Y - 2), $W, ($fade.Height + 4)
        $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush($brushRect, [System.Drawing.Color]::FromArgb(255, 43, 43, 48), [System.Drawing.Color]::FromArgb(255, 18, 18, 22), 90.0)
        $g.FillRectangle($bg, $fade)
        # Island di tengah atas, seperti di layar sungguhan (diperbesar 1,5x agar terbaca).
        $pic = [System.Drawing.Image]::FromFile((Join-Path $img $s[0]))
        $scale = 1.5
        $pw = [int]($pic.Width * $scale); $ph = [int]($pic.Height * $scale)
        # TileFlipXY: tepi gambar yang diperbesar tidak bercampur warna kosong (tanpa bingkai samar).
        $attr = New-Object System.Drawing.Imaging.ImageAttributes
        $attr.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
        $dest = New-Object System.Drawing.Rectangle ([int](($W - $pw) / 2)), 24, $pw, $ph
        $g.DrawImage($pic, $dest, 0, 0, $pic.Width, $pic.Height, [System.Drawing.GraphicsUnit]::Pixel, $attr)
        $pic.Dispose()
        # Judul & keterangan.
        $center = New-Object System.Drawing.StringFormat
        $center.Alignment = 'Center'
        $fTitle = New-Object System.Drawing.Font 'Segoe UI Semibold', 60, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
        $fSub = New-Object System.Drawing.Font 'Segoe UI', 34, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
        $top = [math]::Max(560, 24 + $ph + 140)
        $g.DrawString($title, $fTitle, [System.Drawing.Brushes]::White, (New-Object System.Drawing.RectangleF 0, $top, $W, 80), $center)
        $gray = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 160, 164, 176))
        $g.DrawString($sub, $fSub, $gray, (New-Object System.Drawing.RectangleF 0, ($top + 96), $W, 50), $center)
        $g.Dispose()
        $name = '{0:D2}-{1}' -f ($i + 1), $s[0]
        $bmp.Save((Join-Path $dir $name), [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    }
}
"Screenshot Store: $Out (id, en; $($shots.Count) gambar per bahasa, 1920x1080)"
