# COND-21: a conductor's rename and delete reach the members

Status: built (2026-12-05), released in 1.2.4 (TestFlight 321, Play internal
321). Checked on devices (owner, 2026-12-05): a rename and a delete in
ConductorBird (Mac) both reached the iPhone. Not yet tried: the S10,
shared-folder choirs, the setting without asking, a member's own name
surviving a new version. Follows
COND-20 (`cond-20-p2p-sharing.md`). PRD row COND-21 added.

Owner's decisions (2026-12-05):

1. Deleting a published setlist asks, and a setting (Settings > General:
   Ask, Remove from the choir, Only here) decides instead when chosen.
2. Members lose only the setlist. Scores and annotations stay.
3. A member's own name stays until the conductor renames the set.

## Today

- **Rename:** the conductor renames a setlist only locally. Members see the
  new name only after the set is published again. Then the whole bundle
  travels again, although only the name changed.
- **Delete:** the conductor's `delete_setlist` removes the setlist locally.
  It leaves `published` in `conductor.json` and the set row on the server.
  - Members keep the set.
  - Their devices keep serving it peer to peer.
  - New members still fetch it.
  - `Client::delete_set` and the server's `DELETE .../sets/:s` exist, but
    the app never calls them.
- **Folder choirs:** a renamed set gets a second file (`New name.cantorset`)
  beside the old one. A deleted set's file stays in the folder.

## Requirement (proposed COND-21, P0)

Renaming or deleting a published setlist reaches every member's device at
their next sync. This works for server choirs and folder choirs, offline
members included. Only the conductor can cause it: a signed change, so the
server cannot forge or alter one.

## Design

**One mechanism: a signed set change.** It has the same trust as a bundle:
an Ed25519 signature by a conductor key the member already trusts
(`Memberships::trusted`). It has the form
`choirbird-set-change\n{choir}\n{set}\n{version}\n{op}\n{name}`.

- `op` is `rename` or `delete`.
- `version` follows the COND-19 rule: at least the current time, and higher
  than the set's last version. So it orders correctly against publishes
  from any of the conductor's computers.
- A member applies a change only if `version > seen(choir, set)` and then
  records that version. An old change can therefore never undo a newer
  publish, and the reverse holds too.

**Server (clearinghouse):**

- Migration 0012: `sets` gains `deleted INTEGER DEFAULT 0` and
  `change_sig TEXT`.
- New route `POST .../sets/:s/change {op, name, version, sig}`, conductor
  only.
  - It checks the version rule and stores the signature.
  - `rename` sets `name`.
  - `delete` sets `deleted = 1` and clears `blake3`, `size` and
    `set_providers`.
  - The server does not verify the signature. The members do.
- `GET .../sets` also returns deleted sets as tombstones
  (`deleted: true`, `change_sig`), so a member who was offline still learns
  of the delete. Tombstones stay as long as the choir exists (a few bytes
  each).
- `GET .../peers` drops the hash of a deleted set. All devices then stop
  serving it, because the COND-20 access policy refuses unknown hashes.
- The old `DELETE .../sets/:s` stays for the uploaded-copy path.

**Conductor app:**

- **Renaming a published setlist** sends a `rename` change to each choir it
  was published to.
- **Deleting a published setlist** asks first, through `confirmBox`: "Also
  remove it from the choir's devices?"
  - Yes: send `delete` changes and drop `published`.
  - No: delete it only here. It stays with the members.
- **Folder choirs:** the same signed change goes in a small file
  `<set_id>.cantorchange` beside the bundles, and `scan_folder` reads it.
  - A rename also moves the bundle file to the new name. The name inside
    the bundle stays signed and unchanged, so the change file is what
    renames.
  - A delete removes the bundle file.

**Member app (`choir_sync_peers`):**

- For each entry from `GET sets` that carries a change:
  1. Verify the signature against the choir's trusted keys.
  2. Skip it unless its version is newer than the one seen.
  3. Find the local setlist by `origin` (choir_id, set_id). Rename it, or
     delete it (see decision 2), then record the version.
- **Name conflict:** the member's own rename of a received set is kept
  until the conductor renames it again. A rename change compares with the
  last conductor name, which is stored per set in memberships.
- The sync report gains "Removed by the conductor: X" and
  "Renamed: X → Y" (sv/en, `i18n.svelte.ts`).
- The p2p node removes blobs for sets it no longer has from its store.

## What was built

- `cantor-choir`:
  - `SetChange` and `ChangeOp` with `sign_change` and `verify`.
  - `pull_all`, which returns the new, verified changes and skips
    tombstones.
  - `write_change_to_folder` and `scan_folder_changes` for folder choirs.
  - `Membership::names`, the conductor's last name for each set.
  - `ConductorSettings::on_delete`.
- Clearinghouse:
  - Migration 0012, applied and deployed 2026-12-05.
  - `POST .../sets/:s/change`.
  - `GET .../sets?changes=1` lists tombstones and changes. Without the
    parameter (apps up to 1.2.3) it lists neither.
  - A publish must beat the last change and clears it.
- App:
  - `choir_sync_peers` applies the changes after importing new versions.
  - `import_received_bundle` keeps the member's own name.
  - The commands `conductor_is_published`, `conductor_set_renamed` and
    `conductor_unpublish`.
  - `ChoirSyncReport` gains `removed` and `renamed`.
- UI:
  - Library: the delete question, and the rename is sent.
  - The setting in ConductorSettings > General.
  - Sync notices (sv/en).
- Done 2026-12-09: a deleted or replaced set's bundle leaves the device.
  Every sync asks `GET .../peers` of each choir (`peers::current_hashes`;
  if any choir cannot be asked, nothing is let go) and the node keeps only
  those sets plus the ones it shared or fetched in the last 15 minutes
  (`Node::keep_only`); the blob store's garbage collection (every 5
  minutes) then deletes the bytes. Found on the way: `share` also left an
  automatic tag on every shared set, so even a forgotten set could never
  be collected; `share` now keeps only its own tag and `keep_only` removes
  the automatic tags older versions left. Tests:
  `cond_21_a_deleted_set_leaves_the_device` (p2p, real GC),
  `cond_21_the_sets_to_keep_are_the_current_sets_of_every_choir`
  (choir), and `cond_21_a_conductors_rename_and_delete_reach_the_member`
  now checks the member serves only the new version after a re-publish
  and nothing after the delete. Not tried on devices.

## Tests (named by requirement)

Written and passing:

- `cond_21_a_change_signed_by_another_key_or_altered_is_refused` (sign.rs).
- `cond_21_pull_returns_new_signed_changes_and_skips_tombstones`. This
  covers a forged change, an old change and an offline member's tombstone.
- `cond_21_a_conductors_rename_and_delete_reach_the_member` (app, end to
  end over real p2p nodes). It covers:
  - the rename;
  - the member's own name surviving a new version;
  - the delete, which keeps the score;
  - nothing happening twice.
- `cond_21_folder_choir_rename_and_delete_travel_as_signed_change_files`
- vitest (3): `cond_21 a rename keeps the bundle version and lists the
  signed change`, `cond_21 a delete leaves a tombstone, drops providers and
  the hash, and old apps no longer see it`, `cond_21 only the conductor
  changes a set, only newer, only about this set`.
- UI harness (2): `cond_21 a published setlist: its rename reaches the
  choir, and deleting it asks whether to remove it from the singers`, and
  `cond_21 a member hears of the conductor's rename and delete at the next
  fetch`.

## Not covered

- A member asking to fetch again a set they deleted themselves
  ("Hämta igen"). That is a separate item.
- Undo of a conductor delete. Publishing again creates a new set.
