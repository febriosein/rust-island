# Contoh API Dynamic Island (PowerShell 5.1+): aktivitas unduhan dengan progress, tombol Batal,
# lalu alert selesai. Jalankan saat island berjalan:  powershell -File examples\api\unduh.ps1
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding $false
$pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "dynamic-island-$env:USERNAME", [System.IO.Pipes.PipeDirection]::InOut)
$pipe.Connect(2000)
$reader = New-Object System.IO.StreamReader($pipe, $utf8)
$writer = New-Object System.IO.StreamWriter($pipe, $utf8)
$writer.AutoFlush = $true
$script:events = New-Object System.Collections.ArrayList

# Kirim satu permintaan, tunggu jawabannya; event yang datang di antaranya disimpan.
function Send-Island($request) {
    $request.v = 1
    $writer.Write(($request | ConvertTo-Json -Depth 10 -Compress) + "`n")
    while ($true) {
        $reply = $reader.ReadLine() | ConvertFrom-Json
        if ($reply.PSObject.Properties.Name -contains 'event') { [void]$script:events.Add($reply); continue }
        if (-not $reply.ok) { throw "island menolak: $($reply.error.code) - $($reply.error.message)" }
        return $reply
    }
}

Send-Island @{ op = 'subscribe' } | Out-Null
Send-Island @{
    op = 'activity.start'; id = 'unduh-contoh'; tint = '#0A84FF'; priority = 'high'
    compact = @{ leading = @{ icon = 'download' }; trailing = @{ progress = 0 } }
    expanded = @{
        leading = @{ icon = 'download' }
        center = @{ text = 'Mengunduh'; subtitle = 'contoh.zip' }
        bottom = @{ progress = 0; text = '0 MB / 40 MB'; buttons = @(@{ id = 'batal'; label = 'Batal' }) }
    }
} | Out-Null

for ($i = 1; $i -le 20; $i++) {
    Start-Sleep -Milliseconds 400
    if ($script:events | Where-Object { $_.event -eq 'action' -and $_.button -eq 'batal' }) {
        Send-Island @{ op = 'activity.end'; id = 'unduh-contoh' } | Out-Null
        Send-Island @{ op = 'alert.show'; title = 'Unduhan dibatalkan'; icon = 'close'; tint = '#FF453A' } | Out-Null
        return
    }
    $p = $i / 20
    Send-Island @{
        op = 'activity.update'; id = 'unduh-contoh'
        compact = @{ trailing = @{ progress = $p } }
        expanded = @{ bottom = @{ progress = $p; text = "$($i * 2) MB / 40 MB" } }
    } | Out-Null
}
Send-Island @{ op = 'activity.end'; id = 'unduh-contoh'; dismiss_after = 1 } | Out-Null
Send-Island @{ op = 'alert.show'; title = 'Unduhan selesai'; text = 'contoh.zip (40 MB)'; icon = 'check'; tint = '#34C759' } | Out-Null
$pipe.Dispose()
