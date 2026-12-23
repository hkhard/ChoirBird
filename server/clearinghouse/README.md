# ChoirBird clearinghouse

A small Cloudflare Worker that lets a conductor (ConductorBird) invite choir
members and publish signed setlist bundles that members' ChoirBird pulls.
The API contract is in [`docs/conductorbird.md`](../../docs/conductorbird.md)
(requirements COND-04, COND-05, COND-06 and COND-08 in the PRD).

- D1 holds conductors, choirs, invites, members and set metadata
  (`migrations/0001_init.sql`).
- R2 (binding `BUNDLES`) holds the latest bundle of each set at
  `choirs/<choir>/sets/<set>.cantorset`.
- Keys, tokens and device keys are 32 random bytes; only their SHA-256 is
  stored. Passwords are PBKDF2-SHA256 (100,000 rounds, 16-byte salt).
  Rehearsal codes are TOTP (RFC 6238, SHA-1, 30 s, 6 digits, one step of
  drift). Only Web Crypto is used.
- The worker does not check bundle signatures: members' apps do.

> **Private deployment.** Running this worker for anyone but the product
> owner's own test choir is held back until the firm decision (see
> `docs/ROADMAP.md`, "What is held back"). Registration needs
> `REGISTRATION_CODE`, which only the operator knows, so a deployed worker
> stays private. Do not publish the code.

## Setup

Node 22.19 or newer (`cf`, Wrangler and the Vitest plugin need it). The
Cloudflare CLI is `cf`, configured in `cloudflare.config.ts`. Wrangler stays
a dev dependency only because `cf dev`, `cf build` and `cf deploy` use it as
the bundler; do not call it directly.

```sh
cd server/clearinghouse
npm ci
cp .dev.vars.example .dev.vars   # local secrets; .dev.vars is git-ignored
npm run dev                      # applies migrations locally, then cf dev
npm test                         # Vitest in workerd with Miniflare D1 + R2
npx tsc --noEmit
```

`npm run dev` serves on <http://localhost:8787>. Register a conductor with the
code from `.dev.vars`:

```sh
curl -X POST localhost:8787/v1/conductors -H 'content-type: application/json' \
  -d '{"registration_code":"change-me-local-only","name":"Anna","email":"anna@example.org","public_key":"<43-char base64url Ed25519 key>"}'
```

## Deployed

Live since 2026-11-30 at <https://choirbird-clearinghouse.hans-hard.workers.dev>
on the product owner's Cloudflare account (free plan). D1
`choirbird-clearinghouse`; bundles in the KV namespace `choirbird-bundles`
because R2 is not enabled on the account (`src/store.ts` uses R2 instead
when a `BUNDLES` R2 binding exists). The registration code is a Worker
secret; the product owner's copy is in `~/.choirbird/registration-code`
(never in git).

## Deploy (operator only)

```sh
npx cf auth login
npx cf d1 create --name choirbird-clearinghouse      # id into cloudflare.config.ts, package.json and tools/choir_e2e.sh
npx cf kv namespaces create --title choirbird-bundles # id into cloudflare.config.ts (or an R2 bucket bound as BUNDLES)
npx cf d1 migrations apply 2a608421-06f6-4109-96ff-53476e824cdb   # the live database; add --local for the local one
npx cf deploy --dry-run                               # builds and lists the bindings, uploads nothing
npx cf deploy
npx cf workers secrets update REGISTRATION_CODE --worker choirbird-clearinghouse --type secret_text # a long random string
```

`PUBLIC_URL` (in `cloudflare.config.ts`) builds the invite links
`${PUBLIC_URL}/j/<invite>#<token>`. The join page there tells people without
ChoirBird where to get it (App Store, Google Play) and how to type the code.
ChoirBird redeems invitation codes at this server (`DEFAULT_SERVER` in
`crates/choir/src/client.rs`).

## Tests

`test/api.test.ts` covers every endpoint and the error codes 400, 401, 403,
404, 409, 410, 413 and 423. Tests are named by requirement
(`cond_04 ...`, `cond_05 ...`) so `tools/trace.sh` counts them. The size
limit is lowered to 1 KB in tests through the `MAX_BUNDLE_BYTES` binding.

## Licence

AGPL-3.0-only, like the rest of the project (`LICENSE`). Runtime code has
no npm dependencies. Dev dependencies (cf, Wrangler, Vitest, its Workers plugin,
TypeScript) are MIT, Apache-2.0, ISC, BSD or CC0, except
`@img/sharp-libvips-*` (LGPL-3.0-or-later), which Wrangler's local
simulator (Miniflare, through `sharp`) pulls in. It is a build tool only
and never part of the deployed worker or the client app.
