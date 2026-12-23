#!/usr/bin/env bash
# COND-04..08 end to end: start the clearinghouse locally (cf dev) and
# run the app's real HTTP client against it (choir.rs, cond_e2e).
# Needs Node 22+ and `npm ci` in server/clearinghouse.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CH="$ROOT/server/clearinghouse"
PORT="${PORT:-8799}"
CODE="e2e-$(date +%s)-$RANDOM"
STATE="$(mktemp -d)"
cd "$CH"
printf 'REGISTRATION_CODE=%s\n' "$CODE" > "$STATE/.dev.vars"
npx cf d1 migrations apply 2a608421-06f6-4109-96ff-53476e824cdb --local --persist-to "$STATE" >/dev/null
# Not through npx: killing npx leaves the server running.
node_modules/.bin/cf dev -- --port "$PORT" --persist-to "$STATE" --env-file "$STATE/.dev.vars" \
  --var "PUBLIC_URL:http://localhost:$PORT" >"$STATE/dev.log" 2>&1 &
WP=$!
trap 'kill $WP 2>/dev/null || true; rm -rf "$STATE"' EXIT
up=0
for _ in $(seq 1 90); do
  if curl -s "http://localhost:$PORT/" >/dev/null 2>&1; then up=1; break; fi
  kill -0 $WP 2>/dev/null || break
  sleep 1
done
if [ "$up" != 1 ]; then echo "cf dev did not start:"; cat "$STATE/dev.log"; exit 1; fi
cd "$ROOT/app/src-tauri"
CHOIRBIRD_E2E_SERVER="http://localhost:$PORT" CHOIRBIRD_E2E_CODE="$CODE" \
  cargo test --lib --features conductor cond_e2e -- --nocapture
