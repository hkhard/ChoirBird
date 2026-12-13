# Selling conductor plans with Stripe Managed Payments (COND-15)

Lemon Squeezy (COND-14, decided 2026-12-01) shuts down on 2027-03-31: Stripe
bought it and moved its merchants to **Stripe Managed Payments**. From
COND-15 conductor plans are sold that way. The product is unchanged:

- **3 months free:** a new email gets a 90-day trial the first time it
  connects without a registration code. Once per email. The trial is ours:
  no card at signup and **no Stripe trial**.
- Then **€9.95 a month** or **€95 a year**.
- The owner's email (`hans.hard@gmail.com`, source `owner_free`) stays free
  forever. Webhooks never change it.
- When a plan has ended, publishing and inviting answer 402 `plan_ended`;
  members keep reading. Accounts made with the registration code have no
  plan and are not limited. `SIMULATED_PURCHASES` works as before.

With Managed Payments, **Stripe is the merchant of record**. The purchase is
"sold through Link": Stripe charges the customer, collects and pays VAT and
other sales taxes, handles fraud and disputes, and sends receipts. Customers
get support and can manage the subscription in their Link account
(link.com). We do not handle VAT ourselves. Docs:
<https://docs.stripe.com/payments/managed-payments>.

ConductorBird is distributed outside the Mac App Store (not as an iOS IAP
product), so linking to an outside purchase is allowed
(`docs/monetization-feasibility.md` section 3).

## How it works

```mermaid
sequenceDiagram
  participant App as ConductorBird
  participant W as Clearinghouse Worker
  participant S as Stripe
  App->>W: POST /v1/checkout {plan, email} (conductor key)
  W->>S: POST /v1/checkout/sessions (mode=subscription, managed_payments[enabled]=true)
  S-->>W: { url } (short lived)
  W-->>App: { url }
  App->>S: opens the URL in the system browser, buyer pays
  S-->>App: browser lands on /checkout/done (thank-you page, sv/en)
  S->>W: POST /v1/stripe/webhook (Stripe-Signature)
  W->>W: entitlements: source stripe, expires, customer + subscription ids
  App->>W: GET /v1/plan (Refresh)
  App->>W: POST /v1/billing-portal -> Stripe customer portal URL
```

Code: `server/clearinghouse/src/stripe.ts` (plain `fetch` and WebCrypto, no
SDK), routes in `src/index.ts`, migration `0006_stripe.sql`.

- `POST /v1/checkout` body `{ "plan": "monthly"|"yearly", "email": "..." }`,
  optional conductor key (`Authorization: Bearer`). Creates a Checkout
  Session on every call (never cached) with `mode=subscription`,
  `managed_payments[enabled]=true`, the price from `STRIPE_PRICE_MONTHLY` /
  `STRIPE_PRICE_YEARLY`, `customer_email` (or the stored `customer` when the
  email bought before), `client_reference_id` (conductor id, or the email
  without a key), the email in `metadata` and `subscription_data[metadata]`,
  and success/cancel URLs `PUBLIC_URL/checkout/done|cancel`. Returns
  `{ url }`. 503 `not_configured` without the key or the price ids. A Stripe
  error becomes 502 `payment_provider` (the detail goes only to the log).
- `POST /v1/stripe/webhook` checks `Stripe-Signature` (`t=`, `v1=`:
  HMAC-SHA256 of `t.body` with `STRIPE_WEBHOOK_SECRET`, constant time,
  5 minutes tolerance; any one of several `v1` values may match). Bad or
  missing: 400 `bad_signature`. Each event id is handled once
  (`stripe_events` table); a repeat answers `{ duplicate }`.
  - `checkout.session.completed`: stores the customer and subscription ids
    on the email's plan (found by metadata email, conductor id or customer
    id) and keeps the plan running at least 2 days until the subscription
    event brings the dates. A registration-code conductor that buys gets a
    plan connected to it.
  - `customer.subscription.created / updated`: price id -> period;
    `active`, `trialing`, `past_due` run to `current_period_end` (on the
    item in new API versions) plus 2 days grace; with
    `cancel_at_period_end` (or `cancel_at`) they run to that date, no grace.
    `incomplete` and `paused` grant nothing.
  - `customer.subscription.deleted`, or status `canceled`, `unpaid`,
    `incomplete_expired`: the plan ends now.
  - Older events than the last applied one for the same subscription are
    dropped; a late "ended" of an older subscription does not end a newer
    running one. Other events: 200 `{ ignored }`.
- `POST /v1/billing-portal` (conductor key): a Stripe customer portal
  session for the stored customer, `return_url` `PUBLIC_URL/checkout/return`.
  404 `no_subscription` without a Stripe customer.
- `POST /v1/cancel {choice}` (conductor key, COND-17). Inside the 30-day
  grace after the first purchase (`grace_until`, set once per email):
  `offer` refunds 25% of the latest payment and keeps the plan (once,
  `retention_used`); `cancel` refunds the rest and cancels now. After the
  grace: `cancel` sets `cancel_at_period_end`, and `offer` is 409
  `offer_unavailable`. `GET /v1/plan` adds `grace_until` and `offer`.
- `GET /v1/plan` returns `period`, `status` (Stripe status, or the old Lemon
  Squeezy status for old rows), `cancel_at_period_end`, `manage` (a Stripe
  customer exists, so "Manage subscription" works) and `simulation`.
- The app opens only `https://checkout.stripe.com`, `billing.stripe.com`,
  `link.com` and `app.link.com` (`cantor_choir::client::is_checkout_url`).

## Test mode (done 2026-12-01)

In the Stripe sandbox "NikielHard sandbox" (test mode, never live):

- Product `prod_VjKgvgvto2fVTX` "ConductorBird plan", tax code
  `txcd_10103000` (Software as a service, personal use; eligible for Managed
  Payments).
- Prices (tax inclusive, EUR): monthly `price_1Uhs1XKPtdNrwG5CKoP3efaZ`
  (€9.95/month), yearly `price_1Uhs1YKPtdNrwG5C3KQFbdN3` (€95/year). They are
  the vars in `server/clearinghouse/wrangler.jsonc`.

Local end-to-end run:

```sh
cd server/clearinghouse
# .dev.vars (git-ignored): STRIPE_SECRET_KEY=sk_test_... and the whsec_ that
# `stripe listen` prints as STRIPE_WEBHOOK_SECRET.
stripe listen --forward-to localhost:8787/v1/stripe/webhook \
  --events checkout.session.completed,customer.subscription.created,customer.subscription.updated,customer.subscription.deleted
npm run dev
# then Subscribe in ConductorBird (server http://localhost:8787), card 4242 4242 4242 4242
```

## Setup steps for the owner

1. **Activate Managed Payments** in the Stripe Dashboard (Settings >
   Managed Payments, or <https://dashboard.stripe.com/settings/managed-payments>),
   accept its terms, and finish the account and payout checks.
2. **Customer portal.** Settings > Billing > Customer portal: turn
   cancelling **off** (COND-17: the app cancels, so the 30-day refund and
   the 25% offer apply), allow switching between the monthly and yearly price, and updating
   the payment method. Save (activates the portal for the API).
3. **Webhook endpoint.** Developers > Webhooks > Add endpoint:
   - URL: `https://choirbird-clearinghouse.hans-hard.workers.dev/v1/stripe/webhook`
   - Events: `checkout.session.completed`, `customer.subscription.created`,
     `customer.subscription.updated`, `customer.subscription.deleted`.
   - Copy its signing secret (`whsec_...`).
4. **Secrets in the Worker** (never in git, never in chat):
   ```sh
   cd server/clearinghouse
   npx wrangler secret put STRIPE_SECRET_KEY      # sk_test_... now, sk_live_... later
   npx wrangler secret put STRIPE_WEBHOOK_SECRET  # whsec_... of step 3
   ```
   Prefer a restricted key with write access to Checkout Sessions and
   Customer portal sessions only.
5. **Test** with the test keys: Settings > Account and plan > Subscribe
   monthly in ConductorBird, pay with `4242 4242 4242 4242`, then Refresh.
   The plan should say "Monthly plan. Renews ...". Developers > Webhooks
   shows each delivery and our answer.
6. **Switch to live:** recreate the product and the two prices in live mode
   (same tax code), put the live price ids in `wrangler.jsonc`, add the live
   webhook endpoint (step 3 in live mode), `wrangler secret put` the live
   `STRIPE_SECRET_KEY` and `STRIPE_WEBHOOK_SECRET`, then `npx wrangler deploy`.
   **Done 2026-12-13:** live prices `price_1UmA623vrCG677sNcdtJccBw` (monthly)
   and `price_1UmA613vrCG677sNLbpXzXrF` (yearly) are deployed, and
   `POST /v1/checkout` returns a `cs_live_` Checkout link for both plans.
   Not yet seen: a live webhook delivery (check Developers > Webhooks after
   the first real subscription).
   Status 2026-12-13: not done. The Stripe CLI on the Mac is logged in to
   the sandbox only (`NikielHard sandbox`), so live mode needs the owner in
   the Dashboard. In order:
   1. Dashboard, top left: leave the sandbox for the live account. Finish
      **Activate payments** (business details, bank account, ID). Then
      Settings > Managed Payments: accept the terms (step 1 above, live).
   2. Product catalogue > Add product: "ConductorBird plan", tax code
      `txcd_10103000`, two recurring prices in EUR, **tax inclusive**:
      9.95 monthly and 95.00 yearly. Copy both `price_...` ids.
      (Or with a live key in the CLI: `stripe login` and choose the live
      account, then `stripe products create --live ...` and
      `stripe prices create --live --product prod_... --currency eur
      --unit-amount 995 --tax-behavior inclusive -d "recurring[interval]=month"`,
      and the same with `9500` and `year`.)
   3. Settings > Billing > Customer portal, in live mode: as step 2 above.
   4. Developers > Webhooks > Add endpoint, in live mode: as step 3 above.
      Copy the live `whsec_...`.
   5. Developers > API keys > Create restricted key (live): write access to
      Checkout Sessions, Customer portal, Refunds and Subscriptions, read
      access to Invoices (invoice payments); that is every call in
      `src/stripe.ts` and `src/index.ts`. Or use the live secret key.
   6. In `server/clearinghouse`: `npx wrangler secret put STRIPE_SECRET_KEY`
      (the live `rk_live_...`) and `npx wrangler secret put
      STRIPE_WEBHOOK_SECRET` (the live `whsec_...`); put the two live price
      ids in `wrangler.jsonc` (`STRIPE_PRICE_MONTHLY`, `STRIPE_PRICE_YEARLY`),
      `npm test`, `npx wrangler deploy`, commit `wrangler.jsonc`.
   7. Buy one monthly plan with a real card from ConductorBird, check the
      webhook delivery and that the plan shows, then cancel within 30 days
      in the app to check the refund.
7. Optional: once real sales work, remove emails from
   `SIMULATED_PURCHASES` so the "Renew for a year (test)" button disappears.

Old Lemon Squeezy rows: migration 0005 and its columns stay (readable, no
longer written). Lemon Squeezy subscriptions cannot be moved onto Managed
Payments; there were none live.
