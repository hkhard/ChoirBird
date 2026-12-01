import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-pool-workers";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    cloudflareTest(async () => ({
      main: "./src/index.ts",
      wrangler: { configPath: "./wrangler.jsonc" },
      miniflare: {
        // The live Worker has no R2 (KV only); tests cover both stores.
        r2Buckets: ["BUNDLES"],
        kvNamespaces: ["BUNDLES_KV"],
        bindings: {
          REGISTRATION_CODE: "test-registration-code",
          PUBLIC_URL: "https://ch.example",
          SIMULATED_PURCHASES: "buyer@example.org, hans.hard@gmail.com",
          STRIPE_SECRET_KEY: "sk_test_unit",
          STRIPE_WEBHOOK_SECRET: "whsec_unit",
          STRIPE_PRICE_MONTHLY: "price_month1",
          STRIPE_PRICE_YEARLY: "price_year1",
          MAX_BUNDLE_BYTES: "1024",
          // COND-16: sign-in mails go to KV ("test-mail:<to>"), not out.
          MAIL_TEST: "1",
          TEST_MIGRATIONS: await readD1Migrations("./migrations"),
        },
      },
    })),
  ],
  test: { setupFiles: ["./test/apply-migrations.ts"] },
});
