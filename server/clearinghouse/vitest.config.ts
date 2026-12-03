import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-pool-workers";
import { defineConfig } from "vitest/config";

// COND-20: throwaway push signing keys, made per test run (never real ones).
async function pem(alg: Parameters<SubtleCrypto["generateKey"]>[0]): Promise<string> {
  const k = (await crypto.subtle.generateKey(alg, true, ["sign", "verify"])) as CryptoKeyPair;
  const der = new Uint8Array((await crypto.subtle.exportKey("pkcs8", k.privateKey)) as ArrayBuffer);
  return `-----BEGIN PRIVATE KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PRIVATE KEY-----\n`;
}
const apnsKey = await pem({ name: "ECDSA", namedCurve: "P-256" });
const fcmKey = await pem({ name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" });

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
          APNS_KEY: apnsKey,
          APNS_KEY_ID: "TESTKEY123",
          APNS_TEAM_ID: "33ZQ6Q226L",
          FCM_SERVICE_ACCOUNT: JSON.stringify({ project_id: "choirbird-test", client_email: "push@choirbird-test.iam.gserviceaccount.com", private_key: fcmKey }),
          TEST_MIGRATIONS: await readD1Migrations("./migrations"),
        },
      },
    })),
  ],
  test: { setupFiles: ["./test/apply-migrations.ts"] },
});
