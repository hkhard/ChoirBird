#!/usr/bin/env bash
# ConductorBird, the conductor's desktop edition (docs/conductorbird.md).
#   tools/conductor.sh dev     run it on this Mac (hot reload)
#   tools/conductor.sh build   build ConductorBird.app (unsigned bundle)
# Same code as ChoirBird with the `conductor` feature and its own name and
# bundle id (tauri.conductor.conf.json), so both can be installed side by side.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$(dirname "$0")/../app/src-tauri"
case "${1:-dev}" in
  dev) cargo tauri dev --features conductor --config tauri.conductor.conf.json ;;
  build) cargo tauri build --features conductor --config tauri.conductor.conf.json --bundles app ;;
  *) echo "usage: $0 dev|build" >&2; exit 2 ;;
esac
