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
          LEMONSQUEEZY_WEBHOOK_SECRET: "test-ls-secret",
          LEMONSQUEEZY_STORE: "choirbird",
          LEMONSQUEEZY_VARIANT_MONTHLY: "111",
          LEMONSQUEEZY_VARIANT_YEARLY: "222",
          MAX_BUNDLE_BYTES: "1024",
          TEST_MIGRATIONS: await readD1Migrations("./migrations"),
        },
      },
    })),
  ],
  test: { setupFiles: ["./test/apply-migrations.ts"] },
});
