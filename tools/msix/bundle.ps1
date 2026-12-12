<#
COND-24 / DESK-01: bundle the per-architecture MSIX files of one edition
into one .msixbundle for Partner Center, and make a test-signed copy for
installing by hand.

  pwsh tools/msix/bundle.ps1 -Edition conductor -In out/msix -Out out/store

Writes (<App> is ConductorBird, or ChoirBird for -Edition choir):
  <App>.msixbundle              unsigned: upload this to Partner Center
                                (the Store signs it).
  <App>-test-signed.msixbundle  signed with a throwaway certificate
  <App>-test.cer                that certificate; trust it (Local Machine >
                                Trusted People) before installing the
                                test copy.
#>
param(
  [ValidateSet('conductor', 'choir')][string]$Edition = 'conductor',
  [Parameter(Mandatory)][string]$In,
  [Parameter(Mandatory)][string]$Out,
  [string]$Publisher = 'CN=089E6FE2-A728-4499-AA57-1C2585F2247A'
)
$ErrorActionPreference = 'Stop'
$App = if ($Edition -eq 'choir') { 'ChoirBird' } else { 'ConductorBird' }
$bin = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName | Select-Object -Last 1
if (-not $bin) { throw 'makeappx.exe not found (install the Windows SDK)' }
$makeappx = $bin.FullName
$signtool = Join-Path $bin.DirectoryName 'signtool.exe'

$files = @(Get-ChildItem $In -Filter "$($App)_*.msix")
if ($files.Count -lt 2) { throw "expected the x64 and arm64 .msix in $In, found $($files.Count)" }
# The bundle version is the packages' version (both come from one run).
$ver = ([regex]'_(\d+\.\d+\.\d+\.\d+)_').Match($files[0].Name).Groups[1].Value
New-Item -ItemType Directory -Force $Out | Out-Null
$bundle = Join-Path $Out "$App.msixbundle"
# Only this edition's packages: makeappx bundles a whole folder.
$only = Join-Path ([IO.Path]::GetTempPath()) "msix-$App-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $only | Out-Null
$files | ForEach-Object { Copy-Item $_.FullName $only }
& $makeappx bundle /o /d $only /p $bundle /bv $ver
if ($LASTEXITCODE -ne 0) { throw "makeappx bundle failed ($LASTEXITCODE)" }
Remove-Item -Recurse -Force $only

$test = Join-Path $Out "$App-test-signed.msixbundle"
Copy-Item $bundle $test
$cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
  -FriendlyName "$App test signing" -CertStoreLocation 'Cert:\CurrentUser\My' `
  -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$pw = ConvertTo-SecureString -String ([guid]::NewGuid().ToString()) -Force -AsPlainText
$pfx = Join-Path ([IO.Path]::GetTempPath()) "$App-test.pfx"
Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $pw | Out-Null
Export-Certificate -Cert $cert -FilePath (Join-Path $Out "$App-test.cer") | Out-Null
$plain = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($pw))
& $signtool sign /fd SHA256 /f $pfx /p $plain $test
if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
Remove-Item $pfx
Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"
Write-Output "bundled $bundle ($ver) and $test"
