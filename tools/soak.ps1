<#
.SYNOPSIS
  Soak test Dynamic Island: menjalankan island lama dengan beban terus-menerus (aktivitas API,
  alert, hot reload config) sambil mencatat memori, handle, dan objek GDI/USER.

.EXAMPLE
  powershell -File tools\soak.ps1 -Minutes 1440        # 24 jam
  powershell -File tools\soak.ps1 -Minutes 10 -Out soak.csv

  Memakai config sementara (tidak menyentuh config Anda) dan mode --fake-media (boleh berjalan
  berdampingan dengan island biasa). Hasil: CSV + ringkasan kenaikan per jam.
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
$config = Join-Path $env:TEMP 'island-soak.toml'
Set-Content -Path $config -Value "[api]`nenabled = true`n" -Encoding utf8
$env:DYNAMIC_ISLAND_CONFIG = $config
$island = Start-Process -FilePath $Exe -ArgumentList '--fake-media' -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 3

# Beban: aktivitas API berganti terus, alert berkala, config berubah berkala.
$load = Start-Job -ArgumentList $Ctl, $config, $Minutes -ScriptBlock {
    param($ctl, $config, $minutes)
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
            Set-Content -Path $config -Value "[api]`nenabled = true`n[accessibility]`ntext_scale = $scale`n" -Encoding utf8
        }
    }
}

"menit,private_mb,ws_mb,handle,gdi,user" | Set-Content $Out
$start = Get-Date
while (((Get-Date) - $start).TotalMinutes -lt $Minutes -and -not $island.HasExited) {
    Start-Sleep -Seconds 10
    $island.Refresh()
    $m = ((Get-Date) - $start).TotalMinutes
    $gdi = [Gui]::GetGuiResources($island.Handle, 0); $user = [Gui]::GetGuiResources($island.Handle, 1)
    "{0:N2},{1:N1},{2:N1},{3},{4},{5}" -f $m, ($island.PrivateMemorySize64 / 1MB), ($island.WorkingSet64 / 1MB), $island.HandleCount, $gdi, $user | Add-Content $Out
}
$crashed = $island.HasExited
Stop-Job $load -ErrorAction SilentlyContinue; Remove-Job $load -Force -ErrorAction SilentlyContinue
if (-not $crashed) { Stop-Process -Id $island.Id }
Remove-Item $config -ErrorAction SilentlyContinue

$rows = Import-Csv $Out | ForEach-Object { [pscustomobject]@{ m = [double]$_.menit; p = [double]$_.private_mb; h = [double]$_.handle; g = [double]$_.gdi; u = [double]$_.user } }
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
"Soak {0:N0} menit, {1} sampel{2}" -f $Minutes, $rows.Count, $(if ($crashed) { ' — ISLAND BERHENTI!' } else { '' })
"private: {0:N1} → {1:N1} MB, tren {2:N2} MB/jam" -f $rows[0].p, $rows[-1].p, (Slope $x @($steady | ForEach-Object p))
"handle:  {0} → {1}, tren {2:N1}/jam" -f $rows[0].h, $rows[-1].h, (Slope $x @($steady | ForEach-Object h))
"GDI {0} → {1}, USER {2} → {3}" -f $rows[0].g, $rows[-1].g, $rows[0].u, $rows[-1].u
"CSV: $Out"
