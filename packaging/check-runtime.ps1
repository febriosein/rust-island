# Gagal bila ada exe yang masih butuh Visual C++ Runtime (tidak ada di Windows yang masih bersih).
# Runtime itu seharusnya ditautkan ke dalam exe lewat .cargo\config.toml (crt-static).
param([Parameter(Mandatory)][string[]]$Files)
$ErrorActionPreference = 'Stop'
foreach ($file in $Files) {
    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($file))
    if ($text -match '(?i)(vcruntime\d+(_\d)?|msvcp\d+)\.dll') {
        throw "$file butuh $($Matches[0]). Periksa .cargo\config.toml dan variabel RUSTFLAGS."
    }
}
