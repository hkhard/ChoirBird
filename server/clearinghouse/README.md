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

Node 22 or newer (Wrangler 4 and the Vitest pool need it).

```sh
cd server/clearinghouse
npm ci
cp .dev.vars.example .dev.vars   # local secrets; .dev.vars is git-ignored
npm run dev                      # applies migrations locally, then wrangler dev --local
npm test                         # Vitest in workerd with Miniflare D1 + R2
npx tsc --noEmit
```

`npm run dev` serves on <http://localhost:8787>. Register a conductor with the
code from `.dev.vars`:

```sh
curl -X POST localhost:8787/v1/conductors -H 'content-type: application/json' \
  -d '{"registration_code":"change-me-local-only","name":"Anna","email":"anna@example.org","public_key":"<43-char base64url Ed25519 key>"}'
```

## Deploy (operator only)

```sh
npx wrangler login
npx wrangler d1 create choirbird-clearinghouse    # put the printed database_id in wrangler.jsonc
npx wrangler r2 bucket create choirbird-bundles
npx wrangler d1 migrations apply DB --remote
npx wrangler secret put REGISTRATION_CODE         # a long random string
# set vars.PUBLIC_URL in wrangler.jsonc to the worker URL, e.g. https://choirbird-clearinghouse.<account>.workers.dev
npx wrangler deploy
```

`PUBLIC_URL` builds the invite links `${PUBLIC_URL}/j/<invite>#<token>` and the
`choirbird://join?server=...` link on the join page.

## Tests

`test/api.test.ts` covers every endpoint and the error codes 400, 401, 403,
404, 409, 410, 413 and 423. Tests are named by requirement
(`cond_04 ...`, `cond_05 ...`) so `tools/trace.sh` counts them. The size
limit is lowered to 1 KB in tests through the `MAX_BUNDLE_BYTES` binding.

## Licence

AGPL-3.0-only, like the rest of the project (`LICENSE`). Runtime code has
no npm dependencies. Dev dependencies (Wrangler, Vitest, the Workers pool,
TypeScript) are MIT, Apache-2.0, ISC, BSD or CC0, except
`@img/sharp-libvips-*` (LGPL-3.0-or-later), which Wrangler's local
simulator (Miniflare, through `sharp`) pulls in. It is a build tool only
and never part of the deployed worker or the client app.
