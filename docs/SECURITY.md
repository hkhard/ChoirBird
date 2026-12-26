# Security: what we protect

Draft, 2026-12-26. Lines marked **CHECK** are guesses for the product owner
to confirm. To report a vulnerability, see [../SECURITY.md](../SECURITY.md).

## What we protect, most important first

1. **The conductor's signing key.** With it, someone could send a choir false
   sets. It lives in the system key store on the conductor's computer.
2. **People's details.** The member register (names, phones, addresses) stays
   on the conductor's computers, their private library folder and backups. The
   clearinghouse holds names, parts, emails, device names and set titles.
3. **Accounts and plans:** device keys, sign-in codes, Stripe state.
4. **The user's library:** scores, annotations and setlists must not be lost
   or damaged. Many scores are under copyright and must never become public.
5. **Release keys:** Apple, Google and Mac update signing keys, and the
   server's secrets.

## From whom

| Who | What stops them |
|---|---|
| Someone who sends a damaged or hostile file | Checked names inside archives, size limits, a panic guard, atomic saves |
| Someone who changes a set on the way | Ed25519 signature and a sha256 for every file |
| Someone who guesses or finds an invitation | A second factor, 14-day expiry, single use, a lock after 5 wrong answers |
| Someone who reads the server's database | Keys, tokens and codes stored as hashes, passwords with PBKDF2. The rehearsal secret is stored readable, because the server must check codes |
| A removed member | Their device key stops working. Sets already on their device stay there |
| Someone who can write to a shared choir folder | The check code that members compare at rehearsal |
| A stranger's pull request | CI does not run forks (`tools/ci/runner_guard.sh`) |

## When the app uses the network

Never for reading, playing, annotating or importing. Only for joining or
running a choir (including peer-to-peer sharing, its relay and push),
ConductorBird's account and plan, and the Mac apps' update check. There is no
telemetry.

## Fine to ignore

**CHECK** each of these.

- Someone who already controls the user's unlocked device or computer.
- A member who copies or photographs a score they were given.
- A shared folder choir's lack of member removal: stop sharing the folder.
- Heavy denial-of-service attacks beyond what Cloudflare handles.

## Rules

- Secrets live in the system key store, the CLIs' own logins or Worker
  secrets. Never in git, logs, chat or documents.
- Changes to the server, billing, sync, signing or keys go through a reviewed
  pull request.
- **CHECK:** how long the server keeps used invitations, removed members and
  sign-in requests. No retention time is written down.
- **CHECK:** a restore of the live database has not been recorded as tried.
