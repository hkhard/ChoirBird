# ChoirBird and ConductorBird for Mac: release and self-update (COND-25, DESK-01)

Both Mac apps are given out from nikielhard.se, not the Mac App Store.
They update themselves, but only after the user says yes. They work the
same way; each has its own releases (`choirbird` and `conductorbird` at
the clearinghouse, `downloads/choirbird/` and `downloads/conductorbird/` on
the site). Below, ConductorBird stands for either.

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
- **Where it is off:** debug builds (`cargo tauri dev`), builds without
  the `self-update` feature (`tools/desktop.sh` sets it for both Mac
  apps), Windows (the Microsoft Store updates it), iOS and Android. There
  the commands answer "nothing" without going on the network. On a debug
  Mac build with `self-update`, `CONDUCTORBIRD_UPDATE_DEBUG=1` turns it on
  for testing (either app).

Code: `app/src-tauri/src/update.rs`, `app/ui/src/lib/update.svelte.ts`, the
menu item in `lib.rs`, the endpoint `latestRelease` in
`server/clearinghouse/src/index.ts`, table `releases`
(`migrations/0013_releases.sql`).

## Safety

- The update file is signed with our own update key (minisign, through
  Tauri's updater). The public key is in `update.rs` and
  `tauri.macos.conf.json`; the app refuses a file whose signature does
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
4. **cf** logged in to the Cloudflare account (`npx cf auth login` in
   `server/clearinghouse`, as for deploys), and
   the site repo at `~/dev/nikielhard` (or `SITE_DIR`).

## Releasing

```sh
tools/release_mac.sh --app conductor --notes-en "Faster note editing. Fixes in the register." \
                     --notes-sv "Snabbare notredigering. Rättningar i registret."
tools/release_mac.sh --app choir --notes-en "…" --notes-sv "…"
```

Both apps share the update key and the notarization profile. The
signing key's public half is in `tauri.macos.conf.json` (merged into every
Mac build of both apps).

It builds (at `tauri.conf.json`'s version, NFR-14; HEAD must be tagged
`v<version>`, so a Mac release needs a version bump like any other),
notarizes and
staples, packs and signs `<App>_<version>_<arch>.app.tar.gz` and
puts it, with `latest.json`, in the site repo's `downloads/<app>/`,
in git, as the only build there: the older build is `git rm`'d in the same
commit, and the script stops if git tracks anything but one build. It
pushes the site (Plesk deploys on push), waits until the site serves the
file at full size and only then adds the row to D1. If that wait is cut
short, `tools/release_mac.sh --publish` redoes just the wait and the D1
row. `--dry-run` stops before anything leaves the Mac.

Git history still keeps every earlier build (about 160 MB each), only the
current tree holds one.

The same file is the website download: Finder opens a `.tar.gz` with a
double-click. Notarized and stapled, the app inside opens without a
warning.

To take a bad release back, delete its row (the app then offers the
previous one only to Macs older than it):

```sh
cd server/clearinghouse
npx cf d1 query 2a608421-06f6-4109-96ff-53476e824cdb \
  --sql "DELETE FROM releases WHERE app='conductorbird' AND version='1.2.8'"
```

## Not done yet

- **Intel Macs:** a release covers the Mac it was built on (`aarch64` on
  this one). A universal build (`--target universal-apple-darwin`, with
  ONNX Runtime for both) would serve both; the clearinghouse already
  offers a `universal` row to either.
- **Page text changes need a new cache prefix:** the site's page cache
  (Grav `advanced-pagecache`) keeps a page for a week and skips only
  addresses with a query. On 2026-12-31 the plain addresses still showed
  the old ConductorBird page (no Mac download) two days after the push.
  After changing a page, raise `cache.prefix` in the site's
  `user/config/system.yaml` (g10 to g11 that day) and push. Check the live
  page on its plain address, without `?v=...`.
- **Plesk and large files:** the Plesk git remote first refused the push
  (2026-12-29, ConductorBird 1.2.12, 171 MB: `HTTP 413`, before anything
  reached the site). The owner then raised the limit in Plesk (Domains >
  nikielhard.se > Apache & nginx Settings > Additional nginx directives:
  `client_max_body_size 512m;`; it took effect within 30 minutes) and the
  push went through. Key based SSH to the site is denied. After a refused
  push, take the commit back in the site repo (`git reset --soft HEAD~1`,
  unstage and remove the two files), or the site's next push fails the
  same way.
- **`cf` login:** `cf` was not logged in on 2026-12-29 and needs Node
  22.19 or newer (`/opt/homebrew/bin/node` is). The stored `wrangler` login
  can read and write the same table:
  `npx --no-install wrangler d1 execute choirbird-clearinghouse --remote --command "..."`.
- **The download buttons:** the ConductorBird page has "Download for Mac"
  (en and se, site commit `202dab6`, 2026-12-29). It points at the 1.2.12
  file and a small script moves it to whatever
  `downloads/conductorbird/latest.json` names, so it follows the next
  release by itself.
- **ChoirBird for Mac, first release (1.2.12, 2027-01-01):** built from a
  worktree at the tag `v1.2.12` (HEAD of `main` was past the tag) with only
  the public demo score bundled (`tools/bundle_demo_scores.sh`), notarized
  and stapled, pushed to `downloads/choirbird/` (site commit `07a11f7`,
  170574401 bytes). `cf` was still not logged in, so the `releases` row was
  written with `wrangler` as above. Checked: the update server answers 200
  with 1.2.12 to version 0.0.1 and 204 to 1.2.12. The ChoirBird page (en
  and se) has the same "Download for Mac" button, following
  `downloads/choirbird/latest.json` (site commit `f7525be`, cache prefix
  g12, checked on the plain addresses). Not verified: the download opened
  on another Mac, and an installed copy updating itself.
