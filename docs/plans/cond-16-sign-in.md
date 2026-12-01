# COND-16: sign in and sign out in ConductorBird (plan, 2026-12-01)

Status: decided 2026-12-01 (product owner), being built. Decisions:

- **Mail:** Cloudflare Email Service from the Worker (nikielhard.se DNS is
  on Cloudflare), from `no-reply@nikielhard.se`.
- **Signing key across Macs:** the easiest secure option. Each signed-in Mac
  has its own Ed25519 key; the account's list of active device keys is
  served by the clearinghouse (TLS), and a member accepts a set signed by
  any active key of that conductor. Sign-out or revoke removes the key.
- **Seats:** 3 per account at the same price. A seat is a signed-in Mac,
  either the owner's or an invited **score admin** (another email the owner
  adds in Settings; they sign in with their own link and work on the same
  choirs). Minimum fuss: no roles beyond owner and admin, no extra billing.

Original proposal below; where it disagrees, the decisions above win.

## Today

- "Connect" sends name + email + a new Ed25519 public key to
  `POST /v1/conductors`. The server gives back an API key; both keys live in
  `.conductor/conductor.json`.
- The email is **never verified**. Anyone can type any email and take its
  trial or its paid plan.
- The plan is bound to one conductor id. A second connect with the same email
  gets `409 plan_used`, so there is no way back in after a disconnect, a new
  Mac or a reinstall, and no way to switch to a test account.
- Choirs, sets and the signing key belong to that conductor id.

## Goal

An account is an email address. Signing in proves you own it. A Mac signs
in, signs out, and can switch accounts. No passwords, no Google/Apple login.

## Design: magic link (passwordless email)

1. **Sign in** (Settings > Account): type email, press "Send sign-in link".
   `POST /v1/auth/start {email, device_name, device_pubkey}` stores a
   one-time token hash (15 min, single use) and mails a link
   `https://…/a#<token>`, plus the same 6-digit code in the mail for when the
   link opens on another device (phone).
2. **The link page** opens `conductorbird://signin?t=<token>`. The app (or the
   code typed in Settings) calls `POST /v1/auth/finish {token|code, device_pubkey}`.
   The server checks that the token belongs to the same pending request and
   device key, then returns a **device session key** for that account.
3. **Account vs device.** New table `devices (id, conductor_id, name,
   pubkey, key_hash, created, last_seen, revoked)`. The API key becomes per
   device. Existing conductors get one device row from their current key, so
   nobody is logged out by the migration.
4. **Signing key for sets** (Ed25519, members trust it). It must be the same
   on every Mac of an account, or members reject new sets.
   **(decide)** (a) wrap it with a key derived from the session and store the
   encrypted blob on the server, unwrapped on sign-in (server never sees it in
   clear, needs a secret only the owner has, i.e. a recovery phrase), or
   (b) rotate: the account publishes a new key signed by the old one, and
   members accept keys in that chain; a lost old key means members re-join.
   Recommendation: (b) key chain with the server as witness, simplest for
   one person with one Mac now; (a) later if needed.
5. **Sign out**: deletes the device's keys locally and revokes the device
   server side. Choirs stay on the account. Folder choirs are local and stay.
6. **Switch account** = sign out + sign in. Settings shows the signed-in
   email, plan, and "Sign out". Account and plan section gets "Devices" with
   revoke.
7. **Trial and plans move to the verified email.** A trial starts only after
   the link is used. `plan_used` goes away: a plan is per account, and any
   number of signed-in Macs share it **(decide: limit to e.g. 3 devices?)**.

### Magic link at purchase

Stripe Checkout already verified a working email (the receipt goes there).
`success_url` gets `{CHECKOUT_SESSION_ID}`; the thank-you page reads the
session server side and, for a buyer not yet signed in, shows "Open in
ConductorBird" with a one-time sign-in token for that email (and mails the
same link). So buying from the website (no app account yet) signs you in.
Buying from inside the app keeps using the signed-in account
(`client_reference_id`).

### Sending mail **(decide)**

The Worker must send mail; it does not today.
- **Cloudflare Email Service** (send from the Worker, same account): no new
  vendor; needs the nikielhard.se domain on Cloudflare DNS with SPF/DKIM.
- **Resend** or **Postmark**: an API key as a Worker secret, a verified
  sending domain (DNS records on nikielhard.se), free tier is enough.
Either way: sv/en text mail, from `no-reply@nikielhard.se`, rate limit 5
links per email per hour and per IP, no account enumeration (same answer
whether the email exists or not).

### Owner and testing

- `hans.hard@gmail.com` stays owner_free; signing in with it gives the free
  plan on any Mac.
- Test accounts: sign in as `hans.hard+stripe1@gmail.com`; the link lands in
  the same inbox.
- Optional dev shortcut, test mode only: `REGISTRATION_CODE` may still sign
  in without mail (kept for CI and the harness).

## Tests first (names)

- Worker: `cond_16_link_is_single_use_and_expires`, `…_wrong_device_key_refused`,
  `…_trial_starts_only_after_link`, `…_owner_free_on_any_device`,
  `…_sign_out_revokes_device`, `…_rate_limit_per_email_and_ip`,
  `…_no_enumeration`, `…_checkout_success_signs_in_buyer`,
  `…_existing_conductor_migrates_to_one_device`.
- Rust: `cond_16_sign_out_clears_keys_keeps_folder_choirs`,
  `cond_16_signing_key_chain_accepted_by_member`.
- Harness: `cond_16 sign in by code, sign out, switch account`.

## Order

1. Mail sender + `/v1/auth/start|finish`, devices table, migration (server).
2. Settings: Sign in / Sign out / Switch, deep link handler, code entry.
3. Purchase link on the success page.
4. Signing key across Macs (after decision).

Not covered: VoiceOver, real mail deliverability (spam folders), iOS.
