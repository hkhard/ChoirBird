# COND-21: a conductor's rename and delete reach the members

Status: plan (2026-12-05). Follows COND-20 (`cond-20-p2p-sharing.md`).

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

## Decisions for the owner

1. **When the conductor deletes, are members' copies removed?** Proposed:
   ask the conductor each time, with "remove from devices" as the default
   for a published set.
2. **What does a member lose?** Proposed: the setlist goes, and its scores
   stay in the library, together with the member's annotations and
   practice settings. Alternative: also delete the received scores that no
   other setlist uses and that have no annotations.
3. **A member renamed a received set themselves.** Proposed: their name
   stays until the conductor renames again.

## Tests (named by requirement)

- `cond_21_a_signed_rename_renames_the_members_setlist`
- `cond_21_a_signed_delete_removes_the_members_setlist_and_keeps_the_scores`
- `cond_21_a_change_signed_by_another_key_is_ignored`
- `cond_21_an_older_change_never_undoes_a_newer_publish` (and the reverse)
- `cond_21_an_offline_member_gets_the_delete_from_the_tombstone`
- `cond_21_a_deleted_set_is_no_longer_served_peer_to_peer`
- `cond_21_folder_choir_rename_and_delete_travel_as_signed_change_files`
- vitest: the change route checks the version, is conductor only, keeps
  tombstones, and `peers` drops the hash.
- UI harness: `step('COND-21 deleting a published setlist asks about the
  choir')`, and an a11y check with 0 findings.

## Not covered

- A member asking to fetch again a set they deleted themselves
  ("Hämta igen"). That is a separate item.
- Undo of a conductor delete. Publishing again creates a new set.
