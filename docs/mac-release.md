# ConductorBird for Mac: release and self-update (COND-25)

ConductorBird for Mac is given out from nikielhard.se, not the Mac App
Store. It updates itself, but only after the user says yes.

```mermaid
sequenceDiagram
  participant App as ConductorBird (Mac)
  participant CH as Clearinghouse (Cloudflare)
  participant Site as nikielhard.se
  App->>CH: GET /v1/update/conductorbird/darwin/aarch64/1.2.7?lang=sv
  CH-->>App: 204, or {version, notes, url, signature}
  App->>App: ask: Later / Skip this version / Update now
  App->>Site: (only after Update now) download .app.tar.gz
  App->>App: check minisign signature + version, replace the app, restart
```

## What the app does

- **When it checks:** 3 seconds after start, at most once a day
  (`update.json` in the app's local data folder keeps the day and a skipped
  version), and from ConductorBird > Check for Updates… (Sök efter
  uppdateringar…), which always checks.
- **What it sends:** the request above: app, `darwin`, the Mac's
  architecture, the running version and the UI language. Nothing else.
- **What it asks:** "ConductorBird X is available. You have Y. Download and
  install it now? ConductorBird restarts when it is done." with the release
  notes below, and the buttons Later, Skip this version and Update now.
  - Later: nothing happens; it asks again tomorrow.
  - Skip this version: not asked again at start for that version; a newer
    one is asked about. The menu still offers it.
  - Update now: downloads with progress in the status line, checks the
    signature, replaces `/Applications/ConductorBird.app` and restarts.
- **Where it is off:** ChoirBird, debug builds (`cargo tauri dev`), Windows
  (the Microsoft Store updates it), iOS and Android. There the commands
  answer "nothing" without going on the network. On a debug ConductorBird
  for Mac, `CONDUCTORBIRD_UPDATE_DEBUG=1` turns it on for testing.

Code: `app/src-tauri/src/update.rs`, `app/ui/src/lib/update.svelte.ts`, the
menu item in `lib.rs`, the endpoint `latestRelease` in
`server/clearinghouse/src/index.ts`, table `releases`
(`migrations/0013_releases.sql`).

## Safety

- The update file is signed with our own update key (minisign, through
  Tauri's updater). The public key is in `update.rs` and
  `tauri.conductor.conf.json`; the app refuses a file whose signature does
  not match.
- `requireSignedVersion`: the signature carries the version it was made
  for, so an old, validly signed build cannot be passed off as a new one.
- The clearinghouse only offers URLs that start with
  `https://nikielhard.se/`.
- The release script tells the clearinghouse only after the site serves
  the file at its full size.

## One-time setup on the release Mac

1. **Developer ID Application certificate.** Only the Apple Developer
   account holder can make it: developer.apple.com > Certificates > `+` >
   Developer ID Application. Install it in the login Keychain. Today the
   Keychain has only Apple Development and Apple Distribution, so
   `tools/release_mac.sh` stops (a build signed otherwise does not open on
   other Macs).
2. **Notarization credentials.** Make an app-specific password at
   account.apple.com, then:
   `xcrun notarytool store-credentials conductorbird-notary --apple-id <id> --team-id 33ZQ6Q226L`
   (it asks for the password and keeps it in the Keychain).
3. **The update key** (done 2026-12-14): `~/.tauri/conductorbird-updater.key`,
   its password in the Keychain item `conductorbird-updater-key`. **Back
   both up** (for example in the password manager). If the key is lost,
   installed copies can no longer be updated and every user has to
   download the app again by hand. Never commit it.
4. **wrangler** logged in to the Cloudflare account (as for deploys), and
   the site repo at `~/dev/nikielhard` (or `SITE_DIR`).

## Releasing

```sh
tools/release_mac.sh --notes-en "Faster note editing. Fixes in the register." \
                     --notes-sv "Snabbare notredigering. Rättningar i registret."
```

It builds (at `tauri.conf.json`'s version, NFR-14; HEAD must be tagged
`v<version>`, so a Mac release needs a version bump like any other),
notarizes and
staples, packs and signs `ConductorBird_<version>_<arch>.app.tar.gz` and
puts it, with `latest.json`, in the site repo's `downloads/conductorbird/`
(removing the older build there). That folder is in the site's
`.gitignore`: builds are stored in the site repo but never in git. Then
upload the folder to `/downloads/conductorbird/` on nikielhard.se, and run

```sh
tools/release_mac.sh --publish
```

which waits until the site serves the file at full size and only then
adds the row to D1. With `SITE_UPLOAD=<command>` the script runs that
command on the folder itself and goes straight on to publish.
`--dry-run` stops before anything leaves the Mac.

The same file is the website download: Finder opens a `.tar.gz` with a
double-click. Notarized and stapled, the app inside opens without a
warning.

To take a bad release back, delete its row (the app then offers the
previous one only to Macs older than it):

```sh
cd server/clearinghouse
npx wrangler d1 execute choirbird-clearinghouse --remote \
  --command "DELETE FROM releases WHERE app='conductorbird' AND version='1.2.8'"
```

## Not done yet

- **Intel Macs:** a release covers the Mac it was built on (`aarch64` on
  this one). A universal build (`--target universal-apple-darwin`, with
  ONNX Runtime for both) would serve both; the clearinghouse already
  offers a `universal` row to either.
- **The upload itself:** how the ignored `downloads/` folder reaches the
  server is not scripted yet (git push does not carry it). Set
  `SITE_UPLOAD` once that is settled. Not checked either: that a Plesk git
  deploy leaves files outside git in place on the server.
- **The download button** on the ConductorBird page still says the Mac
  version is coming soon. `downloads/conductorbird/latest.json` names the
  newest file for it.
