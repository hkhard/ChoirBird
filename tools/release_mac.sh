#!/usr/bin/env bash
# COND-25 / DESK-01: publish ConductorBird or ChoirBird for Mac outside the
# App Store (docs/mac-release.md).
#
#   tools/release_mac.sh --app conductor|choir --notes-en "What is new" --notes-sv "Vad som är nytt" [--dry-run]
#   tools/release_mac.sh --app conductor|choir --publish      (only if the wait for the site was cut short)
#
# Both apps share the update key and the notarization profile; each has its
# own files (downloads/<app>/) and its own releases at the clearinghouse.
#
# 1. Builds the app with tools/desktop.sh, at tauri.conf.json's
#    version (NFR-14: the same number as TestFlight; HEAD must be tagged
#    v<version>), signed with the Developer ID identity.
# 2. Notarizes and staples it (keychain profile NOTARY_PROFILE, default
#    "conductorbird-notary"; make it once with `xcrun notarytool
#    store-credentials`).
# 3. Packs <App>_<version>_<arch>.app.tar.gz (the one file both the
#    website download and the in-app updater use) and signs it with the
#    update key (~/.tauri/conductorbird-updater.key, password in the
#    Keychain item "conductorbird-updater-key"), bound to the version.
# 4. Puts it in the site repo (SITE_DIR, default ~/dev/nikielhard) under
#    downloads/<app>/, in git, as the only build there: the older
#    one is git rm'd in the same commit. Commits by path and pushes (Plesk
#    deploys on push).
# 5. Waits until nikielhard.se serves the file at full size, and only then
#    tells the clearinghouse: a row in D1 `releases` (`cf d1 query`),
#    so no Mac is offered a file that is not there yet.
#    `--publish` redoes just this step.
#
# --dry-run builds, signs and packs, but uploads nothing and changes no
# server. ALLOW_DEV_SIGN=1 lets a build without a Developer ID through, for
# a dry run only (such a build is not notarized and other Macs refuse it).
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

notes_en=""
notes_sv=""
dry=0
publish=0
edition=""
while [ $# -gt 0 ]; do
  case "$1" in
    --app) edition="$2"; shift 2 ;;
    --notes-en) notes_en="$2"; shift 2 ;;
    --notes-sv) notes_sv="$2"; shift 2 ;;
    --dry-run) dry=1; shift ;;
    --publish) publish=1; shift ;;
    *) echo "usage: $0 --app conductor|choir --notes-en TEXT --notes-sv TEXT [--dry-run] | $0 --app conductor|choir --publish" >&2; exit 2 ;;
  esac
done
case "$edition" in
  conductor) App=ConductorBird ;;
  choir) App=ChoirBird ;;
  *) echo "say which app: --app conductor or --app choir" >&2; exit 2 ;;
esac
slug=$(echo "$App" | tr 'A-Z' 'a-z')
if [ "$dry" = 0 ] && [ "$publish" = 0 ] && { [ -z "$notes_en" ] || [ -z "$notes_sv" ]; }; then
  echo "give the release notes in both languages: --notes-en and --notes-sv" >&2
  exit 2
fi

site="${SITE_DIR:-$HOME/dev/nikielhard}"
profile="${NOTARY_PROFILE:-conductorbird-notary}"
key="$HOME/.tauri/conductorbird-updater.key"
base_url="https://nikielhard.se/downloads/$slug"

case "$(uname -m)" in
  arm64) arch=aarch64 ;;
  x86_64) arch=x86_64 ;;
  *) echo "unknown Mac: $(uname -m)" >&2; exit 1 ;;
esac

version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' app/src-tauri/tauri.conf.json | head -1)
out="$root/app/src-tauri/target/release/mac-release/$slug"

if [ "$publish" = 1 ]; then
  # After the upload: what the packing step wrote.
  [ -f "$out/release.env" ] || { echo "nothing packed: run $0 --notes-en ... --notes-sv ... first" >&2; exit 1; }
  # shellcheck disable=SC1091
  . "$out/release.env"
  sig=$(cat "$out/$name.sig")
else
echo "$App $version for $arch"

# Checks before the long build.
# NFR-14 / AGPL 6(d): a release is a tagged commit, the tag is the version.
if [ "$dry" = 0 ] && [ "$(git describe --tags --exact-match --match 'v[0-9]*' 2>/dev/null || true)" != "v$version" ]; then
  echo "HEAD must be tagged v$version (bump tauri.conf.json's version, commit, tag)" >&2
  exit 1
fi
[ -f "$key" ] || { echo "no update key at $key (docs/mac-release.md)" >&2; exit 1; }
security find-generic-password -s conductorbird-updater-key >/dev/null 2>&1 ||
  { echo "no Keychain item conductorbird-updater-key (the update key's password)" >&2; exit 1; }
devid=$(security find-identity -v -p codesigning | grep '"Developer ID Application:' | head -1 | awk '{print $2}' || true)
if [ -z "$devid" ]; then
  if [ "$dry" = 1 ] && [ "${ALLOW_DEV_SIGN:-}" = 1 ]; then
    echo "warning: no Developer ID Application certificate; this build only runs on this Mac" >&2
  else
    echo "no Developer ID Application certificate in the Keychain (docs/mac-release.md)" >&2
    exit 1
  fi
else
  export CONDUCTOR_SIGN="$devid"
fi
if [ -n "$(git status --porcelain -- app crates tools)" ]; then
  echo "warning: uncommitted changes in app/, crates/ or tools/ go into this build" >&2
fi

# 1. Build (Help Book, signature, hardened runtime for Developer ID).
bash tools/desktop.sh "$edition" build
app="$root/app/src-tauri/target/release/bundle/macos/$App.app"
built=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$app/Contents/Info.plist")
[ "$built" = "$version" ] || { echo "built $built, expected $version" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out"

# 2. Notarize and staple, so Gatekeeper lets a downloaded copy open.
if [ -n "$devid" ]; then
  ditto -c -k --keepParent "$app" "$out/notarize.zip"
  xcrun notarytool submit "$out/notarize.zip" --keychain-profile "$profile" --wait
  xcrun stapler staple "$app"
  rm "$out/notarize.zip"
  spctl --assess --type execute --verbose "$app"
fi

# 3. The update file and its signature, bound to the version.
name="${App}_${version}_${arch}.app.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$out/$name" -C "$(dirname "$app")" "$App.app"
pw=$(security find-generic-password -s conductorbird-updater-key -w)
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$pw" cargo tauri signer sign -f "$key" --app-version "$version" "$out/$name" >/dev/null
unset pw
sig=$(cat "$out/$name.sig")
size=$(stat -f %z "$out/$name")
echo "packed $out/$name ($((size / 1048576)) MB), signed"

if [ "$dry" = 1 ]; then
  echo "dry run: nothing uploaded, no server changed"
  exit 0
fi

# 4. On the website, in git: the site repo (SITE_DIR, default
#    ~/dev/nikielhard) holds exactly one build in downloads/<app>/.
#    The older one is removed in the same commit, then the site is pushed
#    (Plesk deploys on push).
dest="$site/downloads/$slug"
mkdir -p "$dest"
(
  cd "$site"
  for old in "downloads/$slug/${App}_"*.app.tar.gz; do
    [ -e "$old" ] || continue
    [ "$(basename "$old")" = "$name" ] && continue
    git rm -q --ignore-unmatch -- "$old"
    rm -f -- "$old"
  done
)
cp "$out/$name" "$dest/$name"
# The download page links to this file (always the newest).
printf '{"version":"%s","file":"%s","arch":"%s"}\n' "$version" "$name" "$arch" >"$dest/latest.json"
# What --publish needs if the wait below is cut short.
{
  printf 'version=%q\narch=%q\nname=%q\nsize=%q\n' "$version" "$arch" "$name" "$size"
  printf 'notes_en=%q\nnotes_sv=%q\n' "$notes_en" "$notes_sv"
} >"$out/release.env"
(
  cd "$site"
  git add -- "downloads/$slug/$name" "downloads/$slug/latest.json"
  git commit -q -m "$App $version for Mac ($arch), the only build kept (COND-25)" -- "downloads/$slug"
  # Exactly one build is tracked.
  n=$(git ls-files "downloads/$slug/${App}_*.app.tar.gz" | wc -l | tr -d ' ')
  [ "$n" = 1 ] || { echo "site repo tracks $n builds, expected 1" >&2; exit 1; }
  git pull -q --rebase --autostash
  git push -q
)
fi
url="$base_url/$name"
echo "waiting for $url"
for _ in $(seq 1 60); do
  got=$(curl -sfI "$url" | tr -d '\r' | awk 'tolower($1)=="content-length:"{print $2}' || true)
  [ "$got" = "$size" ] && break
  sleep 10
done
[ "${got:-}" = "$size" ] || { echo "the site does not serve $url at $size bytes (got ${got:-nothing})" >&2; exit 1; }

# 5. Tell the clearinghouse (only now that the file is there).
q() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/''/g")"; }
IFS=. read -r maj min pat <<<"$version"
sql="INSERT OR REPLACE INTO releases (app, target, arch, version, major, minor, patch, url, signature, notes_en, notes_sv, pub_date) VALUES ($(q "$slug"), 'darwin', $(q "$arch"), $(q "$version"), $maj, $min, $pat, $(q "$url"), $(q "$sig"), $(q "$notes_en"), $(q "$notes_sv"), $(q "$(date -u +%Y-%m-%dT%H:%M:%SZ)"));"
conf=server/clearinghouse/cloudflare.config.ts
db=$(sed -n 's/.*bindings\.d1(.*id: "\([^"]*\)".*/\1/p' "$conf")
[ -n "$db" ] || { echo "no D1 id in $conf" >&2; exit 1; }
(cd server/clearinghouse && npx cf d1 query "$db" --sql "$sql" >/dev/null)
server=$(sed -n 's/.*PUBLIC_URL: bindings\.text("\([^"]*\)").*/\1/p' "$conf")
code=$(curl -s -o /dev/null -w '%{http_code}' "$server/v1/update/$slug/darwin/$arch/0.0.1")
echo "published $App $version: $url (clearinghouse answers $code to an old version)"
