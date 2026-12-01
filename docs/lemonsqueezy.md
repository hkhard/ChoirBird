# Selling conductor plans with Lemon Squeezy (COND-14)

Decision 2026-12-01: ConductorBird conductor plans are sold through
[Lemon Squeezy](https://www.lemonsqueezy.com), outside the App Store.

- **3 months free:** a new email gets a 90-day trial the first time it
  connects without a registration code. Once per email, never again.
- Then **€9.95 a month** or **€95 a year**.
- The owner's email (`hans.hard@gmail.com`, source `owner_free`) stays free
  forever. Webhooks never change it.

Lemon Squeezy is the **merchant of record**: it charges the customer,
collects and pays EU VAT and other sales taxes, and sends receipts and
invoices. We do not handle VAT ourselves.

ConductorBird is distributed **outside the Mac App Store** (and not as an iOS
IAP product), so linking to an outside purchase is allowed. See
`docs/monetization-feasibility.md` section 3.

## How it works

```mermaid
sequenceDiagram
  participant App as ConductorBird
  participant W as Clearinghouse Worker
  participant LS as Lemon Squeezy
  App->>W: GET /v1/checkout?plan=monthly&email=...
  W-->>App: { url: https://<store>.lemonsqueezy.com/checkout/buy/<variant>?checkout[email]=...&checkout[custom][email]=... }
  App->>LS: opens the URL in the system browser
  LS->>W: POST /v1/lemonsqueezy/webhook (X-Signature)
  W->>W: entitlements: source lemonsqueezy, expires, subscription id
  App->>W: GET /v1/plan (Refresh)
```

- `GET /v1/checkout?plan=monthly|yearly&email=` returns the hosted checkout
  URL (no API key needed). 503 `not_configured` until the vars below are set.
- `POST /v1/lemonsqueezy/webhook` checks `X-Signature` (HMAC-SHA256 of the raw
  body, hex) with `LEMONSQUEEZY_WEBHOOK_SECRET`. Bad or missing: 401.
  - The email is `meta.custom_data.email` (set by our checkout link), else the
    customer email.
  - `subscription_created / updated / resumed / unpaused`: the plan runs to
    `renews_at` plus 2 days of grace.
  - `subscription_cancelled`: runs to `ends_at`.
  - `subscription_expired`: ends now.
  - `subscription_payment_success`: keeps the plan at least one billing
    period from now (a safety net; `subscription_updated` brings the date).
  - Other events: 200 with `ignored`. The same event twice changes nothing.
  - A late "cancelled/expired" for an older subscription id does not end a
    newer running one.
- `GET /v1/plan` now also returns `period` (monthly/yearly), `status` (Lemon
  status), `portal_url` (customer portal, for "Manage subscription") and
  `simulation` (whether the test purchase works for this email).

## Setup steps for the owner (not done by the agent)

1. **Store.** Sign up at lemonsqueezy.com, create a store (for example
   subdomain `choirbird`, so the store is `choirbird.lemonsqueezy.com`),
   currency EUR, and finish the identity and payout checks so the store can
   take live payments.
2. **Product.** Products > New product: "ConductorBird conductor plan",
   pricing **Subscription**. Add two **variants**:
   - "Monthly": €9.95, billed every 1 month, no free trial (the trial is ours).
   - "Yearly": €95, billed every 1 year, no free trial.
   Publish it. Note each variant's **id** (Products > the product > the
   variant > "Share" shows `/checkout/buy/<id>`; use that id).
3. **Webhook.** Settings > Webhooks > add:
   - URL: `https://choirbird-clearinghouse.hans-hard.workers.dev/v1/lemonsqueezy/webhook`
   - Signing secret: a long random string (for example `openssl rand -hex 32`).
   - Events: `subscription_created`, `subscription_updated`,
     `subscription_cancelled`, `subscription_resumed`, `subscription_expired`,
     `subscription_paused`, `subscription_unpaused`,
     `subscription_payment_success`.
4. **Secret in the Worker** (never in git):
   ```sh
   cd server/clearinghouse
   npx wrangler secret put LEMONSQUEEZY_WEBHOOK_SECRET   # paste the same secret
   ```
5. **Vars.** In `server/clearinghouse/wrangler.jsonc` set
   `LEMONSQUEEZY_STORE` (the subdomain, for example `choirbird`),
   `LEMONSQUEEZY_VARIANT_MONTHLY` and `LEMONSQUEEZY_VARIANT_YEARLY` (the ids),
   then `npx wrangler deploy`.
6. **Test in test mode** first: Lemon Squeezy's test mode with card
   `4242 4242 4242 4242`. In ConductorBird: Settings > Account and plan >
   Subscribe monthly, pay, then Refresh. The plan should say "Monthly plan.
   Renews ...". Settings > Webhooks shows each delivery and its answer.
7. Optional: when real store sales work, remove emails from
   `SIMULATED_PURCHASES` so the "Renew for a year (test)" button disappears.
