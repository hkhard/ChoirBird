#!/usr/bin/env bash
# The desktop apps on a Mac (DESK-01, docs/desktop.md):
#   tools/desktop.sh choir      dev|build|install   ChoirBird, free, for singers
#   tools/desktop.sh conductor  dev|build|install   ConductorBird (docs/conductorbird.md)
#
#   dev       run it on this Mac (hot reload)
#   build     build <App>.app with note recognition (homr), its Help Book,
#             signed for this Mac
#   install   build, then replace /Applications/<App>.app
#
# Same code; ConductorBird adds the `conductor` feature and its own name and
# bundle id (tauri.conductor.conf.json), so both can be installed side by side.
# tools/conductor.sh is `tools/desktop.sh conductor`.
#
# Signing: CONDUCTOR_SIGN (or DESKTOP_SIGN) names the identity (default: the
# first "Developer ID Application", else "Apple Development", else ad hoc
# "-"). Only a Developer ID build can be notarized and given to other Macs;
# the others run on this Mac only. HOMR=0 builds without note recognition.
#
# The bundled scores are whatever app/src-tauri/resources/scores holds; run
# tools/bundle_demo_scores.sh first for a build that leaves this Mac (it puts
# exactly the public demo scores there).
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/../app/src-tauri"

edition="${1:-}"
case "$edition" in
  choir)
    app_name=ChoirBird
    features=""
    configs=()
    ;;
  conductor)
    app_name=ConductorBird
    features=conductor
    configs=(--config tauri.conductor.conf.json)
    ;;
  *) echo "usage: $0 choir|conductor dev|build|install" >&2; exit 2 ;;
esac
shift
# COND-25 / DESK-01: both Mac apps come from nikielhard.se and update
# themselves (only release builds check; docs/mac-release.md).
features="${features:+$features,}self-update"
if [ "${HOMR:-1}" != 0 ]; then
  features="${features:+$features,}homr-host"
  configs+=(--config tauri.homr.conf.json)
  # The models (an Android release build clears them).
  bash ../../tools/bundle_homr_models.sh >/dev/null
fi
feature_args=()
[ -n "$features" ] && feature_args=(--features "$features")
lower=$(echo "$app_name" | tr 'A-Z' 'a-z')
# NFR-14: the version is tauri.conf.json's (the TestFlight number); the build
# number is the commit count, as on iPad and Android. The Mac's About box
# shows "Version 1.2.7 (376)".
APP_VERSION=$(sed -n 's/^  "version": "\(.*\)",/\1/p' tauri.conf.json | head -1)
configs+=(--config "{\"bundle\":{\"macOS\":{\"bundleVersion\":\"$(git rev-list --count HEAD)\"}}}")

identity() {
  local want="${DESKTOP_SIGN:-${CONDUCTOR_SIGN:-}}"
  if [ -n "$want" ]; then echo "$want"; return; fi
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
  cargo tauri build ${feature_args[@]+"${feature_args[@]}"} ${configs[@]+"${configs[@]}"} --bundles app
  local app="target/release/bundle/macos/$app_name.app"
  # HELP-03: the Help Book (Help > <App> Help, Help menu search), made from
  # the in-app help text, named in Info.plist.
  node ../../tools/helpbook.mjs "$app/Contents/Resources" "$edition"
  local plist="$app/Contents/Info.plist"
  /usr/libexec/PlistBuddy -c "Delete :CFBundleHelpBookFolder" "$plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Delete :CFBundleHelpBookName" "$plist" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Add :CFBundleHelpBookFolder string $app_name.help" "$plist"
  /usr/libexec/PlistBuddy -c "Add :CFBundleHelpBookName string se.nikielhard.$lower.help" "$plist"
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
  echo "built $PWD/$app ($APP_VERSION)"
}

case "${1:-dev}" in
  dev) cargo tauri dev ${feature_args[@]+"${feature_args[@]}"} ${configs[@]+"${configs[@]}"} ;;
  build) build ;;
  install)
    build
    osascript -e "quit app \"$app_name\"" 2>/dev/null || true
    rm -rf "/Applications/$app_name.app"
    ditto "target/release/bundle/macos/$app_name.app" "/Applications/$app_name.app"
    echo "installed /Applications/$app_name.app"
    ;;
  *) echo "usage: $0 choir|conductor dev|build|install" >&2; exit 2 ;;
esac
