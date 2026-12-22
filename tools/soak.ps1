<#
.SYNOPSIS
  Soak test Dynamic Island: menjalankan island lama dengan beban terus-menerus (aktivitas API,
  alert, hot reload config) sambil mencatat memori, handle, dan objek GDI/USER.

.EXAMPLE
  powershell -File tools\soak.ps1 -Minutes 1440        # 24 jam
  powershell -File tools\soak.ps1 -Minutes 10 -Out soak.csv

  Memakai config, data, dan nama pipe sementara (config dan island Anda tidak tersentuh) serta mode
  --fake-media, jadi boleh berjalan berdampingan dengan island biasa. Hasil: CSV + ringkasan
  kenaikan per jam.
#>
param(
    [double]$Minutes = 10,
    [string]$Out = (Join-Path $env:TEMP 'island-soak.csv'),
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\island.exe'),
    [string]$Ctl = (Join-Path $PSScriptRoot '..\target\release\islandctl.exe')
)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Gui { [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr h, uint flags); }
'@
$data = Join-Path $env:TEMP "island-soak-$PID"
New-Item -ItemType Directory -Force $data | Out-Null
$config = Join-Path $data 'config.toml'
# Tanpa hotkey: Ctrl+Alt+Q yang ditekan untuk island Anda tidak ikut menutup island uji.
$dasar = "[api]`nenabled = true`n[hotkeys]`n" + (('quit', 'stopwatch', 'timer', 'expand', 'debug' | ForEach-Object { "$_ = `"`"" }) -join "`n") + "`n"
Set-Content -Path $config -Value $dasar -Encoding utf8
# Nama pipe API berasal dari USERNAME: dengan nama sendiri, beban di bawah tidak nyasar ke island Anda.
$asal = @{ LOCALAPPDATA = $env:LOCALAPPDATA; USERNAME = $env:USERNAME; DYNAMIC_ISLAND_CONFIG = $env:DYNAMIC_ISLAND_CONFIG }
$env:DYNAMIC_ISLAND_CONFIG = $config
$env:LOCALAPPDATA = $data
$env:USERNAME = "soak-$PID"
# Log ke file: tanpa ini island menulis ke konsol skrip dan alasan berhentinya hilang bersama terminal.
$log = Join-Path $data 'island.log'
$err = Join-Path $data 'island-err.log'
$island = Start-Process -FilePath $Exe -ArgumentList '--fake-media' -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError $err
Start-Sleep -Seconds 3

# Beban: aktivitas API berganti terus, alert berkala, config berubah berkala.
$load = Start-Job -ArgumentList $Ctl, $config, $Minutes, $dasar -ScriptBlock {
    param($ctl, $config, $minutes, $dasar)
    $end = (Get-Date).AddMinutes($minutes); $i = 0
    while ((Get-Date) -lt $end) {
        $i++
        $id = "soak-$($i % 5)"
        & $ctl start $id --icon download --title "Soak $i" --progress (($i % 100) / 100) --button "stop:Stop" --tint '#0A84FF' 2>$null | Out-Null
        for ($k = 0; $k -lt 5; $k++) { & $ctl update $id --progress ((($i + $k) % 100) / 100) --text "$k" 2>$null | Out-Null; Start-Sleep -Milliseconds 150 }
        if ($i % 3 -eq 0) { & $ctl end $id 2>$null | Out-Null }
        if ($i % 20 -eq 0) { & $ctl alert "Soak $i" --text 'uji ketahanan' --icon bell 2>$null | Out-Null }
        if ($i % 40 -eq 0) {
            $scale = @('1.0', '1.2')[($i / 40) % 2]
            Set-Content -Path $config -Value "$dasar[accessibility]`ntext_scale = $scale`n" -Encoding utf8
        }
    }
}

"menit,private_mb,ws_mb,handle,gdi,user" | Set-Content $Out
$start = Get-Date
while (((Get-Date) - $start).TotalMinutes -lt $Minutes -and -not $island.HasExited) {
    Start-Sleep -Seconds 10
    $island.Refresh()
    if ($island.HasExited) { break }
    $m = ((Get-Date) - $start).TotalMinutes
    $gdi = [Gui]::GetGuiResources($island.Handle, 0); $user = [Gui]::GetGuiResources($island.Handle, 1)
    "{0:N2},{1:N1},{2:N1},{3},{4},{5}" -f $m, ($island.PrivateMemorySize64 / 1MB), ($island.WorkingSet64 / 1MB), $island.HandleCount, $gdi, $user | Add-Content $Out
}
$crashed = $island.HasExited
Stop-Job $load -ErrorAction SilentlyContinue; Remove-Job $load -Force -ErrorAction SilentlyContinue
if ($crashed) {
    "Log dan laporan crash: $data"
    Get-Content $log, $err -Tail 15 -ErrorAction SilentlyContinue
} else {
    Stop-Process -Id $island.Id; [void]$island.WaitForExit(3000)
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($k in $asal.Keys) { Set-Item "Env:$k" $asal[$k] }

$rows = @(Import-Csv $Out | ForEach-Object { [pscustomobject]@{ m = [double]$_.menit; p = [double]$_.private_mb; h = [double]$_.handle; g = [double]$_.gdi; u = [double]$_.user } })
if ($rows.Count -eq 0) { 'ISLAND BERHENTI sebelum sampel pertama.'; exit 1 }
# Abaikan 2 menit pertama (cache & pemanasan), lalu hitung kemiringan per jam (regresi linear).
$steady = @($rows | Where-Object { $_.m -ge [Math]::Min(2, $Minutes / 3) })
function Slope($xs, $ys) {
    $n = $xs.Count; if ($n -lt 2) { return 0 }
    $mx = ($xs | Measure-Object -Average).Average; $my = ($ys | Measure-Object -Average).Average
    $num = 0; $den = 0
    for ($i = 0; $i -lt $n; $i++) { $num += ($xs[$i] - $mx) * ($ys[$i] - $my); $den += ($xs[$i] - $mx) * ($xs[$i] - $mx) }
    if ($den -eq 0) { return 0 } else { return $num / $den * 60 }
}
$x = @($steady | ForEach-Object m)
"Soak {0:N0} menit, {1} sampel{2}" -f $Minutes, $rows.Count, $(if ($crashed) { ' - ISLAND BERHENTI!' } else { '' })
"private: {0:N1} -> {1:N1} MB, tren {2:N2} MB/jam" -f $rows[0].p, $rows[-1].p, (Slope $x @($steady | ForEach-Object p))
"handle:  {0} -> {1}, tren {2:N1}/jam" -f $rows[0].h, $rows[-1].h, (Slope $x @($steady | ForEach-Object h))
"GDI {0} -> {1}, USER {2} -> {3}" -f $rows[0].g, $rows[-1].g, $rows[0].u, $rows[-1].u
"CSV: $Out"
