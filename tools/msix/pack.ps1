<#
COND-24 / DESK-01: pack ConductorBird (or the free ChoirBird) into an MSIX
for one architecture.

  pwsh tools/msix/pack.ps1 -Edition conductor -Arch x64 -Exe app/src-tauri/target/release/cantor-app.exe -OutDir out/msix

writes out/msix/ConductorBird_<version>_<arch>.msix (ChoirBird_... for
-Edition choir). The manifest and logos are app/src-tauri/msix/<edition>.

Needs the Windows SDK (makeappx.exe), present on GitHub's windows runners.
The identity defaults to the Partner Center product identity of the
edition: ConductorBird is Store ID 9NSSPNNBM9WR, ChoirBird 9NVN3WZWJFBQ
(both HansKstelHrd.<App>, same publisher; docs/microsoft-store.md). None of
it is secret.
NFR-14: the version is tauri.conf.json's version with a revision of 0
(1.2.7 -> 1.2.7.0), the same number as on iPad, Mac and Android. The Store
needs a higher version for every submission: bump tauri.conf.json first.
#>
param(
  [ValidateSet('conductor', 'choir')][string]$Edition = 'conductor',
  [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$OutDir,
  [string]$IdentityName = '',
  [string]$Publisher = 'CN=089E6FE2-A728-4499-AA57-1C2585F2247A',
  # The display name has a-umlaut and a-ring, spelled with char codes so
  # this file stays ASCII (Windows PowerShell 5 reads it as ANSI).
  [string]$PublisherDisplayName = "Hans K$([char]0xE4)stel H$([char]0xE5)rd",
  [string]$Version = '',
  # LIB-10: with note recognition (run tools/windows_homr.sh <arch> first).
  [switch]$Homr
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$tauri = Join-Path $root 'app/src-tauri'
$App = if ($Edition -eq 'choir') { 'ChoirBird' } else { 'ConductorBird' }
if (-not $IdentityName) { $IdentityName = "HansKstelHrd.$App" }
$msix = Join-Path $tauri "msix/$Edition"

if (-not $Version) {
  $v = (Get-Content (Join-Path $tauri 'tauri.conf.json') -Raw | ConvertFrom-Json).version.Split('.')
  $Version = "$($v[0]).$($v[1]).$($v[2]).0"
}

$stage = Join-Path ([IO.Path]::GetTempPath()) "msix-$Arch-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $Exe (Join-Path $stage 'cantor-app.exe')
# Same layout as the NSIS install: resource_dir() is the exe's folder.
New-Item -ItemType Directory -Force (Join-Path $stage 'resources/scores') | Out-Null
Copy-Item (Join-Path $root 'assets/sf2/GeneralUser-GS.sf2') (Join-Path $stage 'resources/')
Copy-Item (Join-Path $root 'assets/sf2/GeneralUser-GS.LICENSE.txt') (Join-Path $stage 'resources/')
if ($Homr) {
  Copy-Item (Join-Path $tauri 'resources/homr') (Join-Path $stage 'resources/homr') -Recurse
  Copy-Item (Join-Path $tauri 'resources/win/*.dll') $stage
}
# Never the private scores in app/src-tauri/resources/scores: an empty folder.
Copy-Item (Join-Path $msix 'Assets') (Join-Path $stage 'Assets') -Recurse

# XML-escape the values; the display name has non-ASCII letters (UTF-8).
function Esc([string]$s) { [Security.SecurityElement]::Escape($s) }
$m = Get-Content (Join-Path $msix 'AppxManifest.xml') -Raw -Encoding utf8
$m = $m.Replace('@IDENTITY_NAME@', (Esc $IdentityName)).Replace('@PUBLISHER@', (Esc $Publisher)).
  Replace('@PUBLISHER_DISPLAY_NAME@', (Esc $PublisherDisplayName)).Replace('@VERSION@', $Version).Replace('@ARCH@', $Arch)
if ($m -match '@[A-Z_]+@') { throw "unfilled manifest field: $($Matches[0])" }
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $m, (New-Object Text.UTF8Encoding $false))

$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName | Select-Object -Last 1
if (-not $makeappx) { throw 'makeappx.exe not found (install the Windows SDK)' }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$Out = Join-Path $OutDir "$($App)_$($Version)_$Arch.msix"
& $makeappx.FullName pack /o /d $stage /p $Out
if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed ($LASTEXITCODE)" }
Remove-Item -Recurse -Force $stage
Write-Output "packed $Out ($Version, $Arch)"
