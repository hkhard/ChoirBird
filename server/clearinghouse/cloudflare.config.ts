import { bindings, defineConfig } from "cf/config";

// ChoirBird clearinghouse (docs/conductorbird.md). Deployed 2026-11-30 on
// the product owner's Cloudflare account (free plan). Bundles live in KV
// because R2 is not enabled on the account (src/store.ts); add an R2
// binding named BUNDLES to move them to R2.
//
// tools/release_mac.sh reads PUBLIC_URL and the D1 id from this file: keep
// each on one line.
export default defineConfig({
  worker: {
    name: "choirbird-clearinghouse",
    entrypoint: "src/index.ts",
    compatibilityDate: "2025-09-01",
    workersDev: true,
    env: {
      PUBLIC_URL: bindings.text("https://choirbird-clearinghouse.hans-hard.workers.dev"),
      SIMULATED_PURCHASES: bindings.text("hans.hard@gmail.com"),
      // COND-15 (docs/stripe.md): Stripe Managed Payments. Price ids of the
      // product "ConductorBird plan" (EUR 9.95/month, 95/year).
      // Secrets are never here. They are not declared either, because most
      // are optional; a deploy keeps the ones already set on the Worker:
      //   npx cf workers secrets update STRIPE_SECRET_KEY --worker choirbird-clearinghouse --type secret_text
      //   npx cf workers secrets update STRIPE_WEBHOOK_SECRET --worker choirbird-clearinghouse --type secret_text
      // Without the key POST /v1/checkout answers 503 not_configured.
      STRIPE_PRICE_MONTHLY: bindings.text("price_1UmA623vrCG677sNcdtJccBw"),
      STRIPE_PRICE_YEARLY: bindings.text("price_1UmA613vrCG677sNLbpXzXrF"),
      // Migrations are in ./migrations, the default of `cf d1 migrations`.
      DB: bindings.d1({ name: "choirbird-clearinghouse", id: "2a608421-06f6-4109-96ff-53476e824cdb" }),
      BUNDLES_KV: bindings.kv({ id: "2054269125594c778352121ea4490cc6" }),
      // COND-16: sign-in mail with Cloudflare Email Service. nikielhard.se was
      // onboarded to Email Sending on 2026-12-01 (DKIM selector cf-bounce,
      // return path cf-bounce.nikielhard.se). Only this sender is allowed.
      EMAIL: bindings.sendEmail({ allowedSenderAddresses: ["no-reply@nikielhard.se"] }),
    },
    observability: { logs: { enabled: true } },
  },
});
