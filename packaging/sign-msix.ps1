<#
.SYNOPSIS
  Sertifikat pengembangan (self-signed) untuk paket MSIX Dynamic Island: buat, tanda tangani
  paket, lalu (opsional) install.

.DESCRIPTION
  Untuk pemakaian pribadi. Sertifikat self-signed harus DIPERCAYA dulu oleh Windows sebelum paket
  bisa di-install: langkah -Install mengimpor sertifikat ke "Trusted People" milik komputer
  (butuh PowerShell sebagai Administrator) lalu memanggil Add-AppxPackage.
  Untuk dibagikan ke orang lain, pakai sertifikat code signing resmi (tanpa langkah trust).

.EXAMPLE
  powershell -File packaging\sign-msix.ps1                 # buat sertifikat + build + tanda tangan
  powershell -File packaging\sign-msix.ps1 -Install        # (Administrator) + percayai + install
#>
param(
    [string]$Subject = 'CN=dynamicrust-dev',
    [switch]$Install
)
$ErrorActionPreference = 'Stop'
$pfx = Join-Path $PSScriptRoot 'dev-cert.pfx'
$cer = Join-Path $PSScriptRoot 'dev-cert.cer'
$password = 'dynamicrust'

if (-not (Test-Path $pfx)) {
    # Sertifikat code signing (EKU 1.3.6.1.5.5.7.3.3), berlaku 2 tahun, di store CurrentUser\My.
    $cert = New-SelfSignedCertificate -Type Custom -Subject $Subject -KeyUsage DigitalSignature `
        -FriendlyName 'Dynamic Island (pengembangan)' -CertStoreLocation 'Cert:\CurrentUser\My' `
        -NotAfter (Get-Date).AddYears(2) `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    Export-PfxCertificate -Cert $cert -FilePath $pfx -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    "Sertifikat dibuat: $pfx (file .pfx/.cer diabaikan git)"
}

& (Join-Path $PSScriptRoot 'build-msix.ps1') -Publisher $Subject -Pfx $pfx -PfxPassword $password

if ($Install) {
    Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople' | Out-Null
    $msix = Get-ChildItem (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\msix') -Filter '*.msix' |
        Sort-Object LastWriteTime | Select-Object -Last 1
    Add-AppxPackage -Path $msix.FullName -ForceApplicationShutdown
    "Terpasang: $($msix.Name). Jalankan 'Dynamic Island' dari Start."
}
