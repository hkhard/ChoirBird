<#
LIB-10 / COND-18: install ConductorBird from its installer, as a user does,
and let the installed app read the notes of the public Lacrymosa PDF. Proves
that the models, onnxruntime.dll and the C++ runtime are in the installer
and that the app finds them. Build machines only (it writes to the app's
library folder).

  pwsh tools/ci/windows_installed_check.ps1 -Installer path\to\ConductorBird_x64-setup.exe
#>
param([Parameter(Mandatory)][string]$Installer, [int]$Minutes = 30)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$p = Start-Process -FilePath (Resolve-Path $Installer) -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "installer exit $($p.ExitCode)" }
$dir = Join-Path $env:LOCALAPPDATA 'ConductorBird'
foreach ($f in 'cantor-app.exe', 'onnxruntime.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
  if (-not (Test-Path (Join-Path $dir $f))) { throw "not installed: $f" }
}
if (@(Get-ChildItem (Join-Path $dir 'resources/homr') -Filter *.onnx).Count -ne 3) { throw 'the three models are not installed' }
$lib = Join-Path $env:APPDATA 'se.nikielhard.conductorbird/library'
New-Item -ItemType Directory -Force $lib | Out-Null
$pdf = 'mozart-lacrymosa-from-requiem-satb-with-piano.pdf'
Copy-Item (Join-Path $root "fixtures/scores/mozart-lacrymosa/$pdf") (Join-Path $lib 'selftest.pdf')
$env:CHOIRBIRD_CONVERT_SELFTEST = 'pdf-only'
$app = Start-Process -FilePath (Join-Path $dir 'cantor-app.exe') -PassThru
$xml = Join-Path $lib 'selftest.musicxml'
$log = Join-Path $lib 'convert-selftest.log'
$end = (Get-Date).AddMinutes($Minutes)
while (-not (Test-Path $xml)) {
  if ($app.HasExited) { throw "the app stopped (exit $($app.ExitCode))" }
  if ((Get-Date) -gt $end) { if (Test-Path $log) { Get-Content $log -Tail 5 }; throw 'no notes in time' }
  Start-Sleep 5
}
Start-Sleep 3
Get-Content $log -Tail 3
$loaded = ($app.Modules | Where-Object ModuleName -eq 'onnxruntime.dll').FileName
Write-Output "onnxruntime.dll loaded from $loaded"
if ($loaded -ne (Join-Path $dir 'onnxruntime.dll')) { throw 'the wrong onnxruntime.dll was loaded' }
$bars = ([regex]::Matches((Get-Content $xml -Raw), '<measure ')).Count
Write-Output "read $bars staff bars"
if ($bars -lt 100) { throw "only $bars staff bars" }
Stop-Process -Id $app.Id -Force
