#!/usr/bin/env bash
# ConductorBird, the conductor's desktop edition (docs/conductorbird.md).
#   tools/conductor.sh dev       run it on this Mac (hot reload)
#   tools/conductor.sh build     build ConductorBird.app with note recognition
#                                (homr), signed for this Mac
#   tools/conductor.sh install   build, then replace /Applications/ConductorBird.app
# Same code as ChoirBird with the `conductor` feature and its own name and
# bundle id (tauri.conductor.conf.json), so both can be installed side by side.
#
# Signing: CONDUCTOR_SIGN names the identity (default: the first "Developer
# ID Application", else "Apple Development", else ad hoc "-"). Only a
# Developer ID build can be notarized and given to other Macs; the others
# run on this Mac only. HOMR=0 builds without note recognition.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/../app/src-tauri"

features=conductor
configs=(--config tauri.conductor.conf.json)
if [ "${HOMR:-1}" != 0 ]; then
  features="$features,homr-host"
  configs+=(--config tauri.homr.conf.json)
fi

identity() {
  if [ -n "${CONDUCTOR_SIGN:-}" ]; then echo "$CONDUCTOR_SIGN"; return; fi
  local ids
  ids=$(security find-identity -v -p codesigning 2>/dev/null || true)
  for kind in "Developer ID Application" "Apple Development"; do
    local id
    id=$(printf '%s\n' "$ids" | sed -n "s/.*\"\($kind:[^\"]*\)\".*/\1/p" | head -1)
    if [ -n "$id" ]; then echo "$id"; return; fi
  done
  echo -
}

build() {
  cargo tauri build --features "$features" "${configs[@]}" --bundles app
  local app=target/release/bundle/macos/ConductorBird.app
  local id
  id=$(identity)
  echo "signing with: $id"
  # Hardened runtime only where notarization needs it (Developer ID).
  local opts=()
  case "$id" in "Developer ID"*) opts=(--options runtime --timestamp) ;; *) opts=(--timestamp=none) ;; esac
  codesign --force --deep "${opts[@]}" --sign "$id" "$app"
  codesign --verify --deep --strict "$app"
  echo "built $PWD/$app"
}

case "${1:-dev}" in
  dev) cargo tauri dev --features "$features" "${configs[@]}" ;;
  build) build ;;
  install)
    build
    osascript -e 'quit app "ConductorBird"' 2>/dev/null || true
    rm -rf /Applications/ConductorBird.app
    ditto target/release/bundle/macos/ConductorBird.app /Applications/ConductorBird.app
    echo "installed /Applications/ConductorBird.app"
    ;;
  *) echo "usage: $0 dev|build|install" >&2; exit 2 ;;
esac
