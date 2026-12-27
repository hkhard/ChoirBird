#!/usr/bin/env bash
# LIB-10 / COND-18: what a Windows build with note recognition needs, put
# where tauri.homr.conf.json and tauri.homr.windows.conf.json (and
# tools/msix/pack.ps1 -Homr) look. Runs in Git Bash on a Windows build
# machine with Visual Studio (.github/workflows/windows.yml).
#
#   tools/windows_homr.sh x64|arm64
#
# - the models, into app/src-tauri/resources/homr;
# - into app/src-tauri/resources/win: Microsoft's onnxruntime.dll and the
#   Visual C++ runtime it needs, which a clean Windows does not have. They
#   go beside the exe: Windows looks there first, before the older
#   onnxruntime.dll in its own System32.
# Both folders are git-ignored.
set -euo pipefail
arch="${1:?usage: windows_homr.sh x64|arm64}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
bash "$ROOT/tools/bundle_homr_models.sh"
bash "$ROOT/tools/omr/homr_port/fetch_ort_windows.sh"
OUT="$ROOT/app/src-tauri/resources/win"
mkdir -p "$OUT"
cp "$ROOT/vendor/onnxruntime-windows/$arch/onnxruntime.dll" "$OUT/"
vs="$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -property installationPath | tr -d '\r')"
crt="$(ls -d "$(cygpath -u "$vs")"/VC/Redist/MSVC/*/"$arch"/Microsoft.VC*.CRT | sort | tail -1)"
for f in msvcp140.dll msvcp140_1.dll vcruntime140.dll vcruntime140_1.dll; do
  cp "$crt/$f" "$OUT/"
done
ls -la "$OUT"
