# CATATAN: skrip ini untuk build Fase 0 (argumen --hit/--state dihapus di Fase 1). Lihat ADR 0002.
# Spike S1/S2: jalankan island di state tertentu, ambil screenshot kanvasnya, dan cek
# jendela mana yang menerima klik di titik dalam pil, di sudut membulat, dan di luar pil.
#
# Contoh: powershell -ExecutionPolicy Bypass -File tools\spike\hit-capture.ps1 -Hit overlay -State expanded -Out C:\tmp\shot.png
param(
    [ValidateSet('region', 'overlay')] [string] $Hit = 'region',
    [ValidateSet('idle', 'compact', 'expanded', 'split')] [string] $State = 'expanded',
    [Parameter(Mandatory)] [string] $Out,
    [string] $Exe = ''
)
if (-not $Exe) { $Exe = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '..\..\target\debug\island.exe' }

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class HitProbe {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    public static string ClassAt(int x, int y) {
        var p = new POINT { X = x, Y = y };
        var h = WindowFromPoint(p);
        var sb = new StringBuilder(256);
        GetClassName(h, sb, 256);
        return sb.ToString();
    }
}
'@
# Wajib: tanpa ini Windows menskalakan koordinat (mis. 125%) dan uji klik meleset.
[void][HitProbe]::SetProcessDpiAwarenessContext([IntPtr]::new(-4)) # PER_MONITOR_AWARE_V2

$log =Join-Path $env:TEMP "island-hit-$PID.log"
$proc = Start-Process -FilePath $Exe -ArgumentList @('--hit', $Hit, '--state', $State, '--exit-after', '6') `
    -RedirectStandardOutput $log -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 1500

$info = Get-Content $log | Where-Object { $_ -like 'INFO adapter*' } | Select-Object -First 1
if (-not $info) { Write-Error "island tidak mencetak INFO"; exit 1 }
$m = [regex]::Match($info, 'kanvas=(-?\d+),(-?\d+),(\d+)x(\d+) pil=\(\((-?\d+), (-?\d+)\), \((-?\d+), (-?\d+)\)\) titik_dalam=(-?\d+),(-?\d+) titik_luar=(-?\d+),(-?\d+)')
$cx, $cy, $cw, $ch, $pl, $pt, $pr, $pb, $ix, $iy, $ox, $oy = (1..12 | ForEach-Object { [int]$m.Groups[$_].Value })

# Titik di pojok bounding box pil, di luar sudut membulat.
$cornerX = $pl + 2; $cornerY = $pb - 2

"state=$State hit=$Hit"
"dalam pil   ($ix,$iy)        -> " + [HitProbe]::ClassAt($ix, $iy)
"pojok bulat ($cornerX,$cornerY) -> " + [HitProbe]::ClassAt($cornerX, $cornerY)
"luar pil    ($ox,$oy)       -> " + [HitProbe]::ClassAt($ox, $oy)

$bmp = New-Object System.Drawing.Bitmap $cw, $ch
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($cx, $cy, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"screenshot -> $Out"

$proc.WaitForExit(10000) | Out-Null
Remove-Item $log -ErrorAction SilentlyContinue
