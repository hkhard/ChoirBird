#!/usr/bin/env bash
# LIB-10 / COND-18: fetch ONNX Runtime 1.31.1 for Windows (Microsoft's NuGet
# package Microsoft.ML.OnnxRuntime, MIT; the same package and SHA-512 as
# fetch_ort_ios.sh) into vendor/onnxruntime-windows/<x64|arm64>/
# (git-ignored): onnxruntime.dll and its import library. Build machines
# only: the app makes no network calls. Runs in Git Bash on Windows too.
#
#   ORT_NUPKG_FROM=path/to/ort.nupkg  use a local copy instead of the network
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
DEST="$ROOT/vendor/onnxruntime-windows"
VER=1.31.1
SHA512="$(sed -n 's/^SHA512=//p' "$ROOT/tools/omr/homr_port/fetch_ort_ios.sh")"
if [ -f "$DEST/x64/onnxruntime.dll" ] && [ -f "$DEST/arm64/onnxruntime.dll" ]; then
  echo "ready: $DEST"
  exit 0
fi
# Git Bash on GitHub's Windows machines has 7-Zip but no unzip.
unpack() {
  if command -v unzip >/dev/null; then unzip -q -o "$1" -d "$2"
  else (cd "$2" && 7z x -y "$(cygpath -w "$1")" >/dev/null); fi
}
tmp="$(mktemp -d)"
pkg="${ORT_NUPKG_FROM:-}"
if [ -z "$pkg" ]; then
  pkg="$tmp/ort.nupkg"
  curl -fsSL "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime/$VER" -o "$pkg"
fi
got="$( (sha512sum "$pkg" 2>/dev/null || shasum -a 512 "$pkg") | cut -d' ' -f1)"
[ "$got" = "$SHA512" ] || { echo "SHA-512 mismatch: $got" >&2; exit 1; }
mkdir "$tmp/x"
unpack "$pkg" "$tmp/x"
for a in x64 arm64; do
  mkdir -p "$DEST/$a"
  for f in onnxruntime.dll onnxruntime.lib; do
    cp "$tmp/x/runtimes/win-$a/native/$f" "$DEST/$a/"
  done
done
rm -r "$tmp"
echo "ready: $DEST"
