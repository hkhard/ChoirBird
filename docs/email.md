# Sign-in mail (COND-16)

ConductorBird signs in by email: the clearinghouse Worker mails a link and a
6-digit code from `no-reply@nikielhard.se` with **Cloudflare Email Service**
(Email Sending, `send_email` binding `EMAIL` in `server/clearinghouse/cloudflare.config.ts`).
No API key or secret: the binding is the credential. Design and decisions:
`docs/plans/cond-16-sign-in.md`; API: `docs/conductorbird.md`.

## What was set up (2026-12-01)

- `npx wrangler@latest email sending enable nikielhard.se` (before
  the move to `cf`). Cloudflare
  added these DNS records to the nikielhard.se zone itself:
  - `cf-bounce.nikielhard.se` MX `route1/2/3.mx.cloudflare.net` and TXT
    `v=spf1 include:_spf.mx.cloudflare.net ~all` (return path, SPF),
  - `cf-bounce._domainkey.nikielhard.se` TXT (DKIM, selector `cf-bounce`).
- The domain's own mail is untouched: MX stays iCloud, the root SPF
  (`redirect=icloud.com`) and the existing DMARC record
  (`p=quarantine; rua=mailto:hans.hard@icloud.com`) were not changed.
  Cloudflare's suggested DMARC (`p=reject`) was **not** applied; the existing
  one already passes with the aligned DKIM signature.
- The binding only allows the sender `no-reply@nikielhard.se`.

Check the state at any time:

```sh
npx cf email-sending subdomains list --zone nikielhard.se
npx cf email-sending subdomains dns get <subdomain-id> --zone nikielhard.se   # id from the list
```

## Owner steps

None are required: no dashboard click was needed. Optional:

1. Send yourself a sign-in mail: ConductorBird > Settings > Account, type
   `hans.hard+test1@gmail.com`, **Send sign-in link**. Check that it arrives
   in the inbox (not spam), that the sender shows "ConductorBird
   <no-reply@nikielhard.se>", and that Gmail's "Show original" says
   `SPF: PASS`, `DKIM: PASS`, `DMARC: PASS`.
2. If mails do not arrive: `npx cf observability tail --worker choirbird-clearinghouse` and
   ask for a link again; a line `mail: E_...` names the reason
   (`E_SENDER_NOT_VERIFIED`, `E_RECIPIENT_NOT_ALLOWED`: sending is not
   enabled for the domain; `E_RATE_LIMIT_EXCEEDED`: wait). The app always
   answers the same, so the log is the only place errors show.
3. Email Sending is in beta and has sending limits on the account's plan;
   look at Cloudflare dashboard > Email > Email Sending if many choirs sign
   up at once.

## Behaviour

- Link and code: single use, 15 minutes, stored only as SHA-256 hashes,
  bound to the Mac that asked (its signing key); 5 wrong codes lock the
  request.
- At most 5 mails per email and per IP (hashed) an hour (429), and the
  same answer whether the address has an account or not.
- Swedish or English after the app's language.
- Tests never send: `MAIL_TEST` puts the message in KV (`vitest.config.ts`).

## Plan limit (checked 2026-12-02)

On the Cloudflare Workers Free plan, Email Sending only delivers to verified
destination addresses (Email Routing → Destination addresses). Other
recipients fail with `E_RECIPIENT_PLAN_RESTRICTED`, visible only in
`npx cf observability tail --worker choirbird-clearinghouse` (the API still answers ok). Real customers need Workers
Paid ($5/month, 3,000 mails included) or another provider.
