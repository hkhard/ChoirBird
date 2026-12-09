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
  # The models (an Android release build clears them).
  bash ../../tools/bundle_homr_models.sh >/dev/null
fi

identity() {
  if [ -n "${CONDUCTOR_SIGN:-}" ]; then echo "$CONDUCTOR_SIGN"; return; fi
  local ids
  ids=$(security find-identity -v -p codesigning 2>/dev/null || true)
  for kind in "Developer ID Application" "Apple Development"; do
    local id
    id=$(printf '%s\n' "$ids" | grep "\"$kind:" | head -1 | awk '{print $2}')
    if [ -n "$id" ]; then echo "$id"; return; fi
  done
  echo -
}

build() {
  cargo tauri build --features "$features" "${configs[@]}" --bundles app
  local app=target/release/bundle/macos/ConductorBird.app
  # HELP-03: the Help Book (Help > ConductorBird Help, Help menu search),
  # made from the in-app help text, named in Info.plist.
  node ../../tools/helpbook.mjs "$app/Contents/Resources"
  local plist="$app/Contents/Info.plist"
  /usr/libexec/PlistBuddy -c "Delete :CFBundleHelpBookFolder" "$plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Delete :CFBundleHelpBookName" "$plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleHelpBookFolder string ConductorBird.help" "$plist"
  /usr/libexec/PlistBuddy -c "Add :CFBundleHelpBookName string se.nikielhard.conductorbird.help" "$plist"
  local id
  id=$(identity)
  echo "signing with: $id ($(security find-identity -v -p codesigning | grep -F "$id" | sed 's/.*"\(.*\)"/\1/' | head -1))"
  # Hardened runtime only where notarization needs it (Developer ID).
  local opts=(--timestamp=none)
  if security find-identity -v -p codesigning | grep -F "$id" | grep -q "Developer ID Application"; then
    opts=(--options runtime --timestamp)
  fi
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
