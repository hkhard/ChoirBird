# ChoirBird and ConductorBird on the desktop (DESK-01)

## Two apps, not an unlock

ChoirBird and ConductorBird are **two separate apps** built from one
codebase. They are never one app with an unlock.

| | ChoirBird | ConductorBird |
|---|---|---|
| For | singers (and anyone practising) | the conductor and score admins |
| Price | free, no in-app purchase | free download; the conductor plan (choirs through the server, invitations, sending sets) is a Stripe subscription after a 90-day trial (COND-14/15); folder choirs and the member register work without a plan |
| Platforms | iPhone, iPad, Android, Mac, Windows | Mac, Windows |
| Build | default features, `tauri.conf.json` | `conductor` feature + `tauri.conductor.conf.json` |
| Bundle id / data folder | `se.nikielhard.choirbird` | `se.nikielhard.conductorbird` |
| Link scheme | `choirbird://` (join a choir) | `conductorbird://` |
| Store (Windows) | own Microsoft Store product | Store ID 9NSSPNNBM9WR |
| Mac distribution | nikielhard.se, updates itself after asking (`self-update` feature, `docs/mac-release.md`) | the same, its own releases |

Why separate apps rather than "ChoirBird unlocks ConductorBird":

- **Different people.** A choir has one conductor and forty singers. The
  singers' app stays simple, with no conductor menus, plans or register.
- **Store rules.** An unlock inside an App Store app counts as in-app
  purchase (App Store 3.1.1), so Apple would take its share of the
  conductor plan. A separate free ConductorBird that signs in to a plan
  bought on the web stays outside that, and Microsoft's policy 10.8.1
  allows the same on Windows.
- **AGPL.** The client is open source, so a locked feature in the app can
  be rebuilt unlocked. What the plan pays for lives on the clearinghouse
  (server choirs, invitations, publishing), which the app cannot unlock by
  itself. ConductorBird's own editors are free to download anyway.
- **Side by side.** Different bundle ids and data folders, so a conductor
  who also sings can have both, each with its own library.

## Building

Mac (this repo, `tools/desktop.sh`):

```sh
bash tools/desktop.sh choir install       # /Applications/ChoirBird.app
bash tools/desktop.sh conductor install   # /Applications/ConductorBird.app (= tools/conductor.sh install)
```

Both get note recognition (homr), the Help Book (`tools/helpbook.mjs <dir>
choir|conductor`) and a menu bar in the UI's language (`menu_lang.rs`).
ChoirBird's menu bar is the standard one plus Help > ChoirBird Help and
Show Introduction; it has no Settings item and no Conductor menu.

Windows: `.github/workflows/windows.yml` builds both editions for x64 and
Arm64, as NSIS installers and as MSIX bundles for the Store
(`docs/microsoft-store.md`). ConductorBird has note recognition there
(`tools/windows_homr.sh`); ChoirBird for Windows does not yet.

## Distribution on the Mac (open)

- This Mac has no Developer ID certificate, so the Mac builds run here
  only. Giving them to other Macs needs either a Developer ID certificate
  plus notarization (a download from our site), or the Mac App Store
  (App Sandbox, which the app does not use yet: folder sync and the
  library folder need security-scoped bookmarks on the Mac too).
- ChoirBird's bundle id is the iOS app's. If the iPad app is offered on
  Apple silicon Macs in App Store Connect, a native Mac ChoirBird in the Mac
  App Store would be the same product (universal purchase) and replace it.
