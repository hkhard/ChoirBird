# ConductorBird: conductor edition, choir sync and the clearinghouse

Started 2026-11-30. Requirements: COND-01..08 in the PRD.

## In one paragraph

ConductorBird is the same app built as a desktop edition (Mac first) for
the conductor. The conductor writes rehearsal notes and instructions, signs
a setlist bundle with a personal key and publishes it. Members' ChoirBird
(iPad, iPhone, Android) receives it, checks the signature and only then
shows the instructions and notes. Two ways to carry the bundle:

1. **The clearinghouse**: a small Cloudflare Worker (`server/clearinghouse`)
   with D1 (tables) and R2 (bundle files). It also handles invitations.
2. **A shared folder**: Dropbox, Google Drive or any folder their own apps
   sync. No server at all: members join from the choir card in the folder
   and compare a check code (see "Without a server" below).

```mermaid
flowchart LR
  C[ConductorBird<br/>desktop] -- signed .cantorset --> W[Clearinghouse<br/>Cloudflare Worker<br/>D1 + R2]
  C -- signed .cantorset --> F[Shared folder<br/>Dropbox / Google Drive]
  C -- email with link --> M[Member]
  M -- link + password or rehearsal code --> W
  W -- device key + conductor's public key --> CB[ChoirBird<br/>iOS / Android]
  W -- bundle --> CB
  F -- bundle --> CB
```

## Rules

- **Instructions and rehearsal notes are conductor content (COND-02).**
  ChoirBird has no editor for them and shows them only on a setlist whose
  bundle carried a valid signature by the key of a conductor the member has
  joined. A plain `.cantorset` from AirDrop still imports its scores and
  setlist, without instructions or notes. Instructions written by earlier
  ChoirBird versions stay in the store but are hidden.
- **The client makes no network calls until the member joins a choir.**
  After joining, ChoirBird talks only to the clearinghouse it joined (the
  URL is in the invite link). Nothing else changes for people who never
  join. The UI harness still blocks all outside traffic; it mocks the
  backend.
- **Held back (ROADMAP "What is held back"):** running the clearinghouse
  for anyone but the product owner's own test choir. Registration needs a
  code that only the operator has, so the deployed worker is private until
  the firm decision.

## Signatures (COND-03)

- The conductor's key is Ed25519, made by ConductorBird on first use and
  kept in its app data (`conductor.json`, later the Keychain).
- A signed bundle has one more zip entry, `signature.json`:
  `{ "alg": "ed25519", "key": "<public key, base64url>", "choir": "<choir id>",
  "set": "<set id>", "version": <n>, "manifest_sha256": "<hex>", "sig": "<base64url>" }`.
- The signature covers the UTF-8 bytes of
  `cantorset-sig-v1\n<choir>\n<set>\n<version>\n<manifest_sha256>`, the
  sha256 of the raw `manifest.json`. The manifest lists every file's sha256
  and holds the instructions and notes, and import checks every file
  against it, so changing any byte of the bundle is caught.
- ChoirBird keeps the conductor keys of the choirs it joined
  (`Documents/.choir/memberships.json`). Import checks the key is one of
  those and the signature is valid; then the setlist gets an `origin`
  (choir id, choir name, conductor name, version) and its instructions and
  notes are shown.

## Rehearsal notes (COND-01)

On a setlist: `rehearsal: [{ id, date: "YYYY-MM-DD", title, text, score?:
<score id>, parts: ["Tenor 1", ...] }]`. Text uses the SET-03 markup (bold,
links, "t. 12" bar references). Shown newest first. Travel in the bundle
manifest (`setlist.rehearsal`); older apps ignore the field.

## Joining (COND-05)

1. In ConductorBird the conductor adds a member: name, part, email, and the
   second factor: **password** (ConductorBird suggests three words) or
   **rehearsal code**.
2. The worker returns an **invitation code** (`KQ7M-2XPA`: 8 characters
   from an alphabet without 0/O/1/I/L, about 40 bits) and a link
   `https://<worker>/j/<invite id>#<token>`. ConductorBird opens the mail
   program (`mailto:`) with: where to get ChoirBird (App Store, Google
   Play), the code, and the link as a second way. The password is not in
   the email: the conductor tells it or sends it another way. The token is
   in the URL fragment, so it never reaches server logs; the code is
   stored as a SHA-256 hash.
3. The member opens ChoirBird, taps Choir and types the code (case, spaces
   and dashes do not matter) or pastes the link. A code is redeemed at the
   ChoirBird clearinghouse (`POST /v1/redeem`); a link names its own
   server. The link's web page tells people without ChoirBird to install it
   first (App Store, Google Play) and then type the code.
4. ChoirBird asks for the password, or for the 6-digit rehearsal code that
   ConductorBird shows big on screen during rehearsal (TOTP, RFC 6238,
   SHA-1, 30 s, one step of drift allowed).
5. The worker checks token and factor, marks the invite used and returns a
   device key, the member's name and part, the choir name and the
   conductor's public key.

Limits: an invite (code or link) expires after 14 days, works once, and locks after 5
wrong answers (the conductor makes a new one). Tokens and device keys are 32
random bytes; the worker stores only their SHA-256. Passwords are stored as
PBKDF2-SHA256 (100,000 rounds, 16-byte salt). Comparisons are constant time.

## Clearinghouse API (v1)

JSON unless noted. `Authorization: Bearer <key>`: **C** = conductor key,
**M** = member device key. Errors: `{ "error": "<code>", "message": "..." }`
with 400, 401 (no or bad key), 403 (key of the wrong role or choir), 404,
409, 410 (expired/used invite), 423 (locked invite), 413 (too large).

| Method and path | Who | Body | Answer |
|---|---|---|---|
| `POST /v1/conductors` | registration code (tests and CI only since COND-16) | `{ registration_code, name, email, public_key }` | `{ conductor_id, key, device_id }`; 401 `sign_in_required` without a code |
| `POST /v1/choirs` | C | `{ name }` | `{ choir_id, name, rehearsal_secret }` (base32) |
| `GET /v1/choirs` | C | | `[{ choir_id, name }]` |
| `GET /v1/choirs/:choir/members` | C | | `{ members: [{ member_id, name, part, device_name, joined, revoked }], invites: [{ invite_id, name, part, email, method, expires, used, locked }] }` |
| `POST /v1/choirs/:choir/invites` | C | `{ name, part, email, method: "password" \| "code", password? }` | `{ invite_id, token, link, expires }` |
| `DELETE /v1/choirs/:choir/invites/:invite` | C | | `{ ok: true }` |
| `DELETE /v1/choirs/:choir/members/:member` | C | | `{ ok: true }` (revokes the device key) |
| `POST /v1/join` | none | `{ invite_id, token, secret, device_name }` | `{ choir_id, choir_name, conductor_name, conductor_key, conductor_keys, member_id, name, part, device_key }` |
| `GET /v1/me` | M | | `{ choir_id, choir_name, member_id, name, part }` |
| `PUT /v1/choirs/:choir/sets/:set` | C | the bundle bytes (`application/zip`); headers `X-Set-Name` (URI-encoded), `X-Set-Version` | `{ set_id, version, sha256, size }`; 409 if version is not higher |
| `GET /v1/choirs/:choir/sets` | C or M of the choir | | `[{ set_id, name, version, sha256, size, updated }]` |
| `GET /v1/choirs/:choir/sets/:set` | C or M of the choir | | the bundle bytes, `ETag: "<version>"` |
| `DELETE /v1/choirs/:choir/sets/:set` | C | | `{ ok: true }` |
| `GET /j/:invite` | anyone | | HTML page with the open-in-app link |
| `GET /v1/plan` | C | | `{ email, plan, source, expires, period, status, cancel_at_period_end, manage, simulation }` (COND-09/14/15) |
| `POST /v1/checkout` | none or C | `{ plan: monthly\|yearly, email }` | `{ url }` of a fresh Stripe Checkout Session (Managed Payments); 503 `not_configured` (COND-15, `docs/stripe.md`) |
| `POST /v1/billing-portal` | C | | `{ url }` Stripe customer portal; 404 `no_subscription` (COND-15) |
| `POST /v1/stripe/webhook` | Stripe (`Stripe-Signature`) | the event JSON | `{ ok }`; 400 `bad_signature` (COND-15) |
| `GET /checkout/done\|cancel\|return` | anyone | | sv/en thank-you / cancelled page (COND-15); `done?session_id=` reads the session from Stripe and, for a buyer without an account, shows "Open in ConductorBird" with a one-time sign-in token (COND-16) |
| `POST /v1/auth/start` | none | `{ email, device_pubkey, device_name?, lang? }` | 202 `{ ok, expires_in }` the same for every address; mails a link `/a#<token>` and a 6-digit code (15 min, single use, hashed); 429 `rate_limited` after 5 per email or per IP per hour (COND-16) |
| `POST /v1/auth/finish` | none | `{ token }` or `{ email, code }`, plus `device_pubkey`, `device_name?` | `{ conductor_id, key, device_id, email, account_email, name, role }`; 401 `bad_token`/`bad_code`, 403 `wrong_device`, 410 `used`/`expired`, 423 `locked` (5 wrong codes), 409 `seats_full` (COND-16) |
| `POST /v1/auth/sign-out` | C | | `{ ok }`; this device's key stops working (COND-16) |
| `GET /v1/devices`, `DELETE /v1/devices/:id` | C | | the account's signed-in Macs (`current` marks the caller); the owner signs out any, a score admin only their own (COND-16) |
| `GET /v1/admins`, `POST /v1/admins`, `DELETE /v1/admins/:email` | C (owner for changes) | `{ email }` | `{ owner, role, seats, used, admins }`; 3 seats (owner's Macs + score admins), `seats` null for the owner's free plan and code accounts; 409 `seats_full`; removing an admin signs out their Macs (COND-16) |
| `GET /v1/choirs/:choir/keys` | C or M of the choir | | `{ keys }`: Ed25519 keys of the conductor's signed-in Macs; members trust a set signed by any of them (COND-16) |
| `GET /a` | anyone | | sv/en page behind the sign-in link; opens `conductorbird://signin?server=…&t=…` (COND-16) |

Bundles up to 100 MB. Storage: R2 key `choirs/<choir>/sets/<set>.cantorset`
(latest version only). The worker does not check signatures: members do.

## Shared folder (COND-07)

ConductorBird writes `<set name>.cantorset` (signed) into a folder the
conductor chooses, typically inside Dropbox or Google Drive, and shares
that folder with the choir in those services. Members choose the same
folder in ChoirBird (on iOS through Files, where Dropbox and Google Drive
appear; on Android through the system folder picker). On each sync
ChoirBird imports bundles whose signature it trusts and whose version is
newer than the one it has. Unsigned or unknown-key bundles are ignored.

### Without a server (folder-only choirs)

A conductor can run a choir with no clearinghouse at all (added
2026-11-30, because no server is deployed yet):

1. ConductorBird: My choir, write your name, "New choir through a shared
   folder": a choir name and a folder. The choir gets a random id
   (`local-...`) and ConductorBird writes `ChoirBird choir.json` into the
   folder: choir id and name, conductor name and the conductor's public
   key (no secrets).
2. The conductor shares the folder with the choir in Dropbox or Google
   Drive. "Send to the choir" writes the signed set there; nothing is
   uploaded.
3. ChoirBird: My choir, "Join through a shared folder": the folder, name
   and part. ChoirBird reads the card and from then on trusts that key
   for that choir.
4. **Check code.** Anyone who can write to the folder could swap the card
   before a member joins. So both apps show a check code (the first 40
   bits of SHA-256 of the key, base32, `K7QM-2XPA`); the conductor reads
   theirs aloud at rehearsal and members compare. This is trust on first
   use plus a fingerprint, the same idea as SSH host keys.

What folder-only choirs cannot do: invitations by email, the rehearsal
code, the member list and removing a member (anyone with the folder can
read the sets; stop sharing the folder to remove someone). A choir can
later move to a server by creating a server choir.

Direct Dropbox and Google Drive API access (OAuth) is not built: it needs
app registrations with those companies, which wait for the firm.

## One conductor, several computers (COND-19)

Mac and Windows alike. Do this once per extra computer:

1. **Sign in** with the same email (Settings > Account). The account's
   server choirs, members, invitations and published sets are there at
   once. A sign-in uses one of the account's 3 seats.
2. **Library**: Settings > Library on your computers > Choose folder,
   the same folder in OneDrive, Dropbox, Google Drive or iCloud Drive on
   every computer (DATA-02). Scores, setlists, rehearsal notes and
   instructions then converge; sync runs at start and with Sync now.
   This folder is private. It has its own Settings pane, apart from the
   choirs, and it may not be, hold or sit inside a choir's shared folder
   (the app refuses both ways), since every member can read a choir's
   folder.
3. **Folder choirs** (no server) only: on the old computer, Settings >
   Choirs > Folder choirs > Copy transfer code; on the new one, Paste
   transfer code, then choose each choir's folder there. The code carries the key the
   choir card holds, so members notice nothing. It is secret: move it by
   hand (USB stick), not by email.

Publishing from any computer works: a set's version is at least the
publish time (unix seconds), so the latest publish wins for members and
the clearinghouse. Members' phones must have the COND-16 release to trust
a second computer's key for server choirs.

## Menus (COND-22, COND-23)

ConductorBird's tools are in the menu bar, not as buttons in the window:

- **Conductor**: Edit Notes (Cmd+E), Staves and Arrangement, Instructions
  (Cmd+I), New Rehearsal Note; then the choir actions (COND-23, product
  owner 2026-12-09/10: choir actions in the menu, in the Conductor menu):
  Choir and Members (Cmd+Shift+K), Member Register (Cmd+Shift+M), Send to
  the Choir (Cmd+Shift+S), Show Rehearsal Code, Manage Choirs; then
  Conductor Settings. The conductor row on a setlist and in the reader
  keeps the score and setlist tools in view. ConductorBird has no Choir button in the library header
  and no Send or Choir button on the conductor row. ChoirBird keeps its
  Choir button: members join there.

Items that do not apply where the user is are greyed out
(`conductor_menu`). A chosen item reaches the page as a `conductor-action`
event.

## Member register (COND-23)

The conductor's register of the people in the choirs (name, part such as
S1 or B2, phone, email, address and more): `docs/plans/cond-23-member-register.md`.
It is one file per person in the library's `Members/` folder, so it lives
only on the conductor's computers, their private library folder and their
backups. It never goes to the clearinghouse or to members.

Feeding it (2026-12-10): import an Excel workbook (`.xlsx`, read by
`crates/choir/src/xlsx.rs`, no spreadsheet dependency) or a CSV; save the
**Excel template** (headings, an example row that is never imported, and a
"How to fill it in" sheet; `.csv` when that name is chosen); or **Add the
ones who have the app**, which puts the choir's ChoirBird members (the
roster) into the register with name, part and the member link, once.
Groups and roles (2026-12-10): besides the voice parts, each choir can
have groups the conductor sets up (board, party committee, section leaders
...; "Add the usual groups" gives a Swedish or English starting set, shown
in the register only while the choir has no groups, and afterwards in
Conductor Settings > Choirs, "Create the usual groups ..."), each
with its own ordered roles (Chairman, Secretary ...). A person has one role
per group (or is a plain member). One file per group in `Members/Groups/`,
so groups sync and merge like people. Choosing a group lists its people by
role; "Email those shown" then mails just them. The Excel column "Groups
and roles" ("Styrelse (Ordförande), Festkommitté") is exported and, on
import, makes missing groups and roles.

A person opens in a native window of their own (`register_open_window`,
label `person-<id>`, the app at `index.html?person=<id>`), free of the main
window: several side by side, or on another screen. Two columns: details
beside groups, notes and dates. Opening someone already open brings their
window forward. Save, Delete, Cancel or Escape closes it; every save or
delete emits `register-changed`, and the register (and other person
windows' group lists) reload. Where there is only one window (iPad), the
person opens in a movable card over the register instead.

The register has two views (switch at the top, or Conductor > Groups and
Roles… opens it at Groups):
- **Members**: the list with Edit and Delete on every row, + Add person,
  import, export, template, email.
- **Groups**: a card per group with Edit (name and roles), Email and
  Delete; its roles in order with who holds each (or "Vacant", which picks
  that role in the card's Add row), the plain members, a role picker and
  "take out" per person, and an Add row (person + role).
The same templates are in `docs/templates/` (made by
`cargo run -p cantor-choir --example register_templates -- docs/templates`).

## Setlists by choir (COND-23)

A setlist that was sent to a choir (ConductorBird) or came from one
(ChoirBird) carries `origin.choir_name`. The setlist list shows a heading per
choir (tabs, lists and columns layouts), with "Not sent to a choir" (or "Your
own setlists" in ChoirBird) last; with no choir setlists there are no
headings. An open setlist shows its choir above its name.

## Code map

| Part | Where |
|---|---|
| Signing, TOTP, memberships, client logic over a `Transport` trait | `crates/choir` (`cantor-choir`) |
| Rehearsal notes, setlist origin, signature entry in the bundle | `crates/library` (`store.rs`, `bundle.rs`) |
| HTTP transport (ureq), commands, edition | `app/src-tauri/src/choir.rs` |
| ConductorBird panels, member join, gating | `app/ui/src/lib/Choir*.svelte` |
| Member register (COND-23) | `crates/choir/src/register.rs`, `app/src-tauri/src/register.rs`, `app/ui/src/lib/Members.svelte` |
| Worker | `server/clearinghouse` (TypeScript, Wrangler, D1, R2, Vitest) |

## Editions

One code base. `CHOIRBIRD_EDITION=conductor` at build time (Rust
`cfg(feature = "conductor")`, UI `edition()` from the backend) gives
ConductorBird: product name and bundle id `se.nikielhard.conductorbird`
from `tauri.conductor.conf.json`, the conductor panels and editors. The
default build is ChoirBird.
