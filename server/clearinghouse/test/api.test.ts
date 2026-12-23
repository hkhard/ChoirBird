// Clearinghouse API tests (docs/conductorbird.md). Named by PRD requirement: COND-04, COND-05, COND-06, COND-08.
import { SELF } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { describe, expect, it } from "vitest";
import { bundleStore, KV_LIMIT } from "../src/store";
import { b64url, base32Decode, hotp, sha256Hex, totp, verifyTotp } from "../src/crypto";
import { checkoutForm, planChange, signatureOk } from "../src/stripe";
import { vi } from "vitest";

const BASE = "https://ch.example";
const PUBKEY = b64url(new Uint8Array(32).fill(7));

type Json = Record<string, any>;

async function call(method: string, path: string, opts: { key?: string; body?: unknown; headers?: Record<string, string>; raw?: BodyInit } = {}) {
  const headers: Record<string, string> = { ...(opts.headers ?? {}) };
  if (opts.key) headers.authorization = `Bearer ${opts.key}`;
  let body: BodyInit | undefined = opts.raw;
  if (opts.body !== undefined) {
    headers["content-type"] = "application/json";
    body = typeof opts.body === "string" ? opts.body : JSON.stringify(opts.body);
  }
  return SELF.fetch(BASE + path, { method, headers, body });
}

async function expectError(res: Response, status: number, code?: string) {
  expect(res.status).toBe(status);
  const j = (await res.json()) as Json;
  expect(typeof j.error).toBe("string");
  expect(typeof j.message).toBe("string");
  if (code) expect(j.error).toBe(code);
}

async function register(name = "Anna Dirigent") {
  const res = await call("POST", "/v1/conductors", {
    body: { registration_code: "test-registration-code", name, email: "anna@example.org", public_key: PUBKEY },
  });
  expect(res.status).toBe(201);
  return (await res.json()) as { conductor_id: string; key: string };
}

// COND-16: sign in by email. Mails land in KV (MAIL_TEST); each start
// comes from its own IP unless one is given.
let ipSeq = 0;
const newPubkey = () => b64url(crypto.getRandomValues(new Uint8Array(32)));

function startSignIn(email: string, pubkey: string, ip = `10.0.${++ipSeq >> 8}.${ipSeq & 255}`, lang = "en") {
  return call("POST", "/v1/auth/start", { body: { email, device_pubkey: pubkey, device_name: "MacBook", lang }, headers: { "cf-connecting-ip": ip } });
}

async function lastMail(email: string) {
  const m = await env.BUNDLES_KV!.get(`test-mail:${email.toLowerCase()}`);
  if (!m) return null;
  const j = JSON.parse(m) as { to: string; subject: string; text: string; html: string };
  return { ...j, token: /\/a#([A-Za-z0-9_-]+)/.exec(j.text)![1], code: /(\d{6})$/.exec(j.subject)![1] };
}

function finishSignIn(body: Json) {
  return call("POST", "/v1/auth/finish", { body });
}

/** Mail a link to `email` and use its code on a new Mac: the finish response. */
async function connect(email: string, pubkey = newPubkey()) {
  expect((await startSignIn(email, pubkey)).status).toBe(202);
  const mail = await lastMail(email);
  return finishSignIn({ email, code: mail!.code, device_pubkey: pubkey });
}

async function signedIn(email: string, pubkey = newPubkey()) {
  const res = await connect(email, pubkey);
  expect(res.status).toBe(200);
  return { ...((await res.json()) as { conductor_id: string; key: string; device_id: string; role: string; account_email: string }), pubkey };
}

async function choir(key: string, name = "Kammarkören") {
  const res = await call("POST", "/v1/choirs", { key, body: { name } });
  expect(res.status).toBe(201);
  return (await res.json()) as { choir_id: string; name: string; rehearsal_secret: string };
}

async function invite(key: string, choirId: string, extra: Json = { method: "password", password: "blue river stone" }) {
  const res = await call("POST", `/v1/choirs/${choirId}/invites`, {
    key,
    body: { name: "Bertil", part: "Tenor 1", email: "bertil@example.org", ...extra },
  });
  expect(res.status).toBe(201);
  return (await res.json()) as { invite_id: string; token: string; code: string; link: string; expires: number };
}

function join(inv: { invite_id: string; token: string }, secret: string) {
  return call("POST", "/v1/join", { body: { invite_id: inv.invite_id, token: inv.token, secret, device_name: "iPad" } });
}

/** Conductor, choir and a joined member. */
async function setup() {
  const c = await register();
  const ch = await choir(c.key);
  const inv = await invite(c.key, ch.choir_id);
  const res = await join(inv, "blue river stone");
  expect(res.status).toBe(200);
  const m = (await res.json()) as Json;
  return { c, ch, inv, m };
}

function publish(key: string, choirId: string, setId: string, bytes: Uint8Array, version: number, name = "Vårkonsert") {
  return call("PUT", `/v1/choirs/${choirId}/sets/${setId}`, {
    key,
    raw: bytes,
    headers: { "content-type": "application/zip", "x-set-version": String(version), "x-set-name": encodeURIComponent(name) },
  });
}

const bundle = (n = 300) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + 7) & 255);

describe("COND-04 conductors and choirs", () => {
  it("cond_04 conductor registers with the code", async () => {
    const c = await register();
    expect(c.conductor_id).toMatch(/^[A-Za-z0-9_-]+$/);
    expect(c.key).toMatch(/^[A-Za-z0-9_-]{43}$/);
    // COND-16: the key is the device's; only its hash is stored.
    const row = await env.DB.prepare("SELECT key_hash FROM devices WHERE conductor_id = ?").bind(c.conductor_id).first<Json>();
    expect(row!.key_hash).toBe(await sha256Hex(c.key));
  });

  it("cond_04 wrong or missing registration code gets 401", async () => {
    const body = { name: "X", email: "x@example.org", public_key: PUBKEY };
    await expectError(await call("POST", "/v1/conductors", { body: { ...body, registration_code: "nope" } }), 401);
    // COND-16: no code: the email must be proven by signing in.
    await expectError(await call("POST", "/v1/conductors", { body }), 401, "sign_in_required");
  });

  it("cond_09 the owner's email connects without a code, once, and its plan never ends", async () => {
    const { key, conductor_id } = await signedIn("Hans.Hard@gmail.com");
    expect((await call("POST", "/v1/choirs", { key, body: { name: "Kör" } })).status).toBe(201);
    // COND-16: the plan made one account; signing in again finds it.
    expect((await signedIn("hans.hard@gmail.com")).conductor_id).toBe(conductor_id);
    // Not simulated for him: purchases need SIMULATED_PURCHASES.
    const row = await env.DB.prepare("SELECT source, expires FROM entitlements WHERE email = ?")
      .bind("hans.hard@gmail.com")
      .first<{ source: string; expires: number | null }>();
    expect(row).toEqual({ source: "owner_free", expires: null });
  });

  it("cond_09 a simulated purchase makes a plan only for allowed emails, then connects", async () => {
    const buy = (email: string, receipt = "simulated") =>
      call("POST", "/v1/purchases", { body: { email, product: "conductor_year", receipt } });
    await expectError(await buy("stranger@example.org"), 402, "purchase_unverified");
    await expectError(await buy("buyer@example.org", "fake-receipt"), 402, "purchase_unverified");
    await expectError(
      await call("POST", "/v1/purchases", { body: { email: "buyer@example.org", product: "x", receipt: "simulated" } }),
      400,
    );
    const r = await buy("Buyer@Example.org");
    expect(r.status).toBe(201);
    const plan = (await r.json()) as { source: string; expires: number };
    expect(plan.source).toBe("simulated");
    expect(plan.expires).toBeGreaterThan(Date.now() / 1000 + 364 * 86400);
    // A second purchase adds a year.
    const again = (await (await buy("buyer@example.org")).json()) as { expires: number };
    expect(again.expires - plan.expires).toBe(365 * 86400);
    const a = await signedIn("buyer@example.org");
    expect(await entRow("buyer@example.org")).toMatchObject({ source: "simulated", conductor_id: a.conductor_id });
  });

  it("cond_09 a purchase never shortens the owner's free plan; an expired plan still signs in, ended", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const r = await call("POST", "/v1/purchases", {
      body: { email: "hans.hard@gmail.com", product: "conductor_year", receipt: "simulated" },
    });
    expect(r.status).toBe(201);
    expect(((await r.json()) as { expires: number | null }).expires).toBeNull();
    await env.DB.prepare(
      "INSERT INTO entitlements (email, plan, source, expires, conductor_id, created) VALUES ('old@example.org', 'conductor', 'simulated', 1, NULL, 1)",
    ).run();
    // COND-16: signing in works; the plan shows as ended and gives no trial.
    const o = await signedIn("old@example.org");
    expect(((await (await call("GET", "/v1/plan", { key: o.key })).json()) as Json).expires).toBe(1);
  });

  it("cond_09 a conductor sees its plan: from the email's plan, or none when connected by code", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const { key } = await signedIn("hans.hard@gmail.com");
    const mine = await call("GET", "/v1/plan", { key });
    expect(mine.status).toBe(200);
    expect(await mine.json()).toMatchObject({
      email: "hans.hard@gmail.com",
      plan: "conductor",
      source: "owner_free",
      expires: null,
    });
    const c = await register();
    const coded = (await (await call("GET", "/v1/plan", { key: c.key })).json()) as Record<string, unknown>;
    expect(coded.plan).toBeNull();
    expect(coded.source).toBe("code");
    await expectError(await call("GET", "/v1/plan"), 401);
  });

  it("cond_04 registration validates input with 400", async () => {
    const ok = { registration_code: "test-registration-code", name: "X", email: "x@example.org", public_key: PUBKEY };
    await expectError(await call("POST", "/v1/conductors", { body: "{not json" }), 400, "bad_json");
    await expectError(await call("POST", "/v1/conductors", { body: { ...ok, name: "" } }), 400);
    await expectError(await call("POST", "/v1/conductors", { body: { ...ok, email: "nope" } }), 400);
    await expectError(await call("POST", "/v1/conductors", { body: { ...ok, public_key: "short" } }), 400);
  });

  it("cond_04 conductor creates and lists choirs", async () => {
    const c = await register();
    const ch = await choir(c.key, "Motettkören");
    expect(ch.name).toBe("Motettkören");
    expect(base32Decode(ch.rehearsal_secret).length).toBe(20);
    const list = (await (await call("GET", "/v1/choirs", { key: c.key })).json()) as Json[];
    expect(list).toEqual([{ choir_id: ch.choir_id, name: "Motettkören", code_step: 30, rehearsal_secret: ch.rehearsal_secret }]);
    const other = await register("Other");
    expect(await (await call("GET", "/v1/choirs", { key: other.key })).json()).toEqual([]);
  });

  it("cond_04 missing or bad key gets 401", async () => {
    await expectError(await call("GET", "/v1/choirs"), 401);
    await expectError(await call("GET", "/v1/choirs", { key: "x".repeat(43) }), 401);
    await expectError(await call("POST", "/v1/choirs", { body: { name: "A" } }), 401);
    await expectError(await call("GET", "/v1/me"), 401);
  });

  it("cond_04 member key or another conductor gets 403", async () => {
    const { c, ch, m } = await setup();
    await expectError(await call("GET", "/v1/choirs", { key: m.device_key }), 403);
    await expectError(await call("POST", "/v1/choirs", { key: m.device_key, body: { name: "A" } }), 403);
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: m.device_key }), 403);
    await expectError(await call("POST", `/v1/choirs/${ch.choir_id}/invites`, { key: m.device_key, body: {} }), 403);
    const other = await register("Other");
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: other.key }), 403);
    await expectError(
      await call("POST", `/v1/choirs/${ch.choir_id}/invites`, { key: other.key, body: { name: "x", method: "code" } }),
      403,
    );
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: other.key }), 403);
    await expectError(await call("GET", "/v1/me", { key: c.key }), 403);
  });

  it("cond_04 conductor invites a member and gets a link", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    expect(inv.token).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(inv.link).toBe(`https://ch.example/j/${inv.invite_id}#${inv.token}`);
    const days = (inv.expires - Date.now() / 1000) / 86400;
    expect(days).toBeGreaterThan(13.99);
    expect(days).toBeLessThanOrEqual(14);
    const row = await env.DB.prepare("SELECT * FROM invites WHERE id = ?").bind(inv.invite_id).first<Json>();
    expect(row!.token_hash).toBe(await sha256Hex(inv.token));
    expect(row!.password_hash).not.toContain("blue");
    expect(row!.password_salt).toMatch(/^[0-9a-f]{32}$/);
  });

  it("cond_04 invite validates input with 400 and unknown choir 404", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const p = `/v1/choirs/${ch.choir_id}/invites`;
    await expectError(await call("POST", p, { key: c.key, body: { name: "x", method: "sms" } }), 400);
    await expectError(await call("POST", p, { key: c.key, body: { name: "x", method: "password" } }), 400);
    await expectError(await call("POST", p, { key: c.key, body: { method: "code" } }), 400);
    await expectError(await call("POST", "/v1/choirs/nochoir/invites", { key: c.key, body: { name: "x", method: "code" } }), 404);
    await expectError(await call("POST", "/v1/choirs/bad$id/invites", { key: c.key, body: { name: "x", method: "code" } }), 400);
  });

  it("cond_04 unknown route gets 404 json", async () => {
    await expectError(await call("GET", "/v1/nothing"), 404, "not_found");
    await expectError(await call("GET", "/"), 404);
  });
});

describe("COND-05 joining", () => {
  it("cond_05 right password joins once and returns a device key", async () => {
    const { c, ch, inv, m } = await setup();
    expect(m).toMatchObject({
      choir_id: ch.choir_id,
      choir_name: "Kammarkören",
      conductor_name: "Anna Dirigent",
      conductor_key: PUBKEY,
      name: "Bertil",
      part: "Tenor 1",
    });
    expect(m.device_key).toMatch(/^[A-Za-z0-9_-]{43}$/);
    const me = (await (await call("GET", "/v1/me", { key: m.device_key })).json()) as Json;
    expect(me).toEqual({ choir_id: ch.choir_id, choir_name: "Kammarkören", member_id: m.member_id, name: "Bertil", part: "Tenor 1" });
    await expectError(await join(inv, "blue river stone"), 410, "used");
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: c.key })).json()) as Json;
    expect(list.invites[0]).toMatchObject({ invite_id: inv.invite_id, used: true, locked: false, method: "password" });
    expect(list.members[0]).toMatchObject({ member_id: m.member_id, name: "Bertil", device_name: "iPad", revoked: false });
  });

  it("cond_05 wrong password fails with 401", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    await expectError(await join(inv, "red river stone"), 401, "bad_secret");
    expect((await join(inv, "blue river stone")).status).toBe(200);
  });

  it("cond_05 wrong password five times locks the invite", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    for (let i = 0; i < 4; i++) await expectError(await join(inv, `wrong ${i}`), 401);
    await expectError(await join(inv, "wrong 5"), 423, "locked");
    await expectError(await join(inv, "blue river stone"), 423, "locked");
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: c.key })).json()) as Json;
    expect(list.invites[0].locked).toBe(true);
  });

  it("cond_05 current rehearsal code joins", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id, { method: "code" });
    const code = await totp(base32Decode(ch.rehearsal_secret), Math.floor(Date.now() / 1000));
    expect((await join(inv, code)).status).toBe(200);
  });

  it("cond_05 wrong rehearsal code fails", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id, { method: "code" });
    const secret = base32Decode(ch.rehearsal_secret);
    const t = Math.floor(Date.now() / 1000);
    const valid = new Set([await totp(secret, t - 30), await totp(secret, t), await totp(secret, t + 30), await totp(secret, t + 60)]);
    let wrong = "000000";
    while (valid.has(wrong)) wrong = String(Number(wrong) + 1).padStart(6, "0");
    await expectError(await join(inv, wrong), 401, "bad_secret");
    await expectError(await join(inv, "abc"), 401);
  });

  it("cond_05 totp allows one step of drift", async () => {
    const secret = new TextEncoder().encode("12345678901234567890");
    const t = 1_700_000_015;
    expect(await verifyTotp(secret, await totp(secret, t - 30), t)).toBe(true);
    expect(await verifyTotp(secret, await totp(secret, t + 30), t)).toBe(true);
    expect(await verifyTotp(secret, await totp(secret, t), t)).toBe(true);
    const far = await totp(secret, t - 90);
    const near = new Set([await totp(secret, t - 30), await totp(secret, t), await totp(secret, t + 30)]);
    if (!near.has(far)) expect(await verifyTotp(secret, far, t)).toBe(false);
  });

  it("cond_05 totp matches rfc 6238 vectors", async () => {
    const secret = new TextEncoder().encode("12345678901234567890");
    const vectors: [number, string][] = [
      [59, "94287082"],
      [1111111109, "07081804"],
      [1111111111, "14050471"],
      [1234567890, "89005924"],
      [2000000000, "69279037"],
      [20000000000, "65353130"],
    ];
    for (const [t, want] of vectors) {
      expect(await totp(secret, t, 8)).toBe(want);
      expect(await totp(secret, t, 6)).toBe(want.slice(2));
    }
    expect(await hotp(secret, 1, 6)).toBe("287082");
  });

  it("cond_05 expired invite fails with 410", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    await env.DB.prepare("UPDATE invites SET expires = ? WHERE id = ?").bind(Math.floor(Date.now() / 1000) - 1, inv.invite_id).run();
    await expectError(await join(inv, "blue river stone"), 410, "expired");
  });

  it("cond_05 wrong token fails with 401 and unknown invite 404", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    await expectError(await join({ ...inv, token: "y".repeat(43) }, "blue river stone"), 401, "bad_token");
    await expectError(await join({ ...inv, invite_id: "nosuchinvite" }, "blue river stone"), 404);
    await expectError(await call("POST", "/v1/join", { body: { invite_id: inv.invite_id, token: inv.token } }), 400);
    await expectError(await call("POST", "/v1/join", { body: { invite_id: "../x", token: inv.token, secret: "s" } }), 400);
  });

  it("cond_05 the invitation code joins like the link, typed loosely", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    expect(inv.code).toMatch(/^[A-HJ-NP-Z2-9]{4}-[A-HJ-NP-Z2-9]{4}$/);
    const redeem = (code: string, secret: string) =>
      call("POST", "/v1/redeem", { body: { code, secret, device_name: "iPhone" } });
    await expectError(await redeem("ZZZZ-ZZZZ", "blue river stone"), 404, "not_found");
    await expectError(await redeem("short", "x"), 400, "bad_field");
    await expectError(await redeem(inv.code, "wrong"), 401, "bad_secret");
    const typed = ` ${inv.code.toLowerCase().replace("-", " ")} `;
    const res = await redeem(typed, "blue river stone");
    expect(res.status).toBe(200);
    const j = (await res.json()) as Json;
    expect(j.choir_id).toBe(ch.choir_id);
    expect(j.conductor_key).toBe(PUBKEY);
    expect(typeof j.device_key).toBe("string");
    // Single use, like the link.
    await expectError(await redeem(inv.code, "blue river stone"), 410, "used");
    await expectError(await join(inv, "blue river stone"), 410, "used");
  });

  it("cond_05 the invitation code locks after five wrong secrets", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    for (let i = 0; i < 4; i++)
      await expectError(await call("POST", "/v1/redeem", { body: { code: inv.code, secret: "nope" } }), 401);
    await expectError(await call("POST", "/v1/redeem", { body: { code: inv.code, secret: "nope" } }), 423, "locked");
    await expectError(await call("POST", "/v1/redeem", { body: { code: inv.code, secret: "blue river stone" } }), 423);
  });

  it("cond_05 join page tells how to get the app and join, without external resources", async () => {
    const res = await call("GET", "/j/abcDEF_123");
    expect(res.status).toBe(200);
    expect(res.headers.get("content-type")).toContain("text/html");
    expect(res.headers.get("content-security-policy")).toContain("default-src 'none'");
    const html = await res.text();
    expect(html).toContain('<html lang="en">');
    expect(html).toContain("https://apps.apple.com/app/id6838501075");
    expect(html).toContain("play.google.com/store/apps/details?id=se.nikielhard.choirbird");
    expect(html).toContain("invitation code");
    expect(html).toContain("location.hash");
    expect(html).toContain('"server":"https://ch.example"');
    expect(html).toContain('"invite":"abcDEF_123"');
    expect(html).toContain("Copy the link");
    // COND-05: the button opens ChoirBird with the invite filled in.
    expect(html).toContain("Open in ChoirBird");
    expect(html).toContain('"choirbird://join?server=" + encodeURIComponent(cfg.server)');
    // Only the two store links leave the page; nothing is loaded from outside.
    expect(html).not.toMatch(/src="https?:/);
    expect([...html.matchAll(/href="(https?:[^"]+)"/g)].map((m) => m[1])).toEqual([
      "https://apps.apple.com/app/id6838501075",
      "https://play.google.com/store/apps/details?id=se.nikielhard.choirbird",
    ]);
    await expectError(await call("GET", "/j/bad%24id"), 400);
  });
});

describe("COND-06 publishing sets", () => {
  it("cond_06 publish then pull returns identical bytes", async () => {
    const { c, ch, m } = await setup();
    const bytes = bundle();
    const res = await publish(c.key, ch.choir_id, "spring", bytes, 1);
    expect(res.status).toBe(200);
    const meta = (await res.json()) as Json;
    expect(meta).toEqual({ set_id: "spring", version: 1, sha256: await sha256Hex(bytes), size: bytes.length });
    const obj = await env.BUNDLES!.get(`choirs/${ch.choir_id}/sets/spring.cantorset`);
    expect(obj).not.toBeNull();
    await obj!.arrayBuffer();
    for (const key of [m.device_key, c.key]) {
      const pull = await call("GET", `/v1/choirs/${ch.choir_id}/sets/spring`, { key });
      expect(pull.status).toBe(200);
      expect(pull.headers.get("etag")).toBe('"1"');
      const got = new Uint8Array(await pull.arrayBuffer());
      expect(await sha256Hex(got)).toBe(meta.sha256);
      expect(got).toEqual(bytes);
    }
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: m.device_key })).json()) as Json[];
    expect(list).toHaveLength(1);
    expect(list[0]).toMatchObject({ set_id: "spring", name: "Vårkonsert", version: 1, sha256: meta.sha256, size: 300 });
  });

  it("cond_06 newer version replaces and same version gets 409", async () => {
    const { c, ch, m } = await setup();
    expect((await publish(c.key, ch.choir_id, "s1", bundle(10), 2)).status).toBe(200);
    await expectError(await publish(c.key, ch.choir_id, "s1", bundle(11), 2), 409, "version_conflict");
    await expectError(await publish(c.key, ch.choir_id, "s1", bundle(11), 1), 409);
    expect((await publish(c.key, ch.choir_id, "s1", bundle(12), 3, "Renamed")).status).toBe(200);
    const pull = await call("GET", `/v1/choirs/${ch.choir_id}/sets/s1`, { key: m.device_key });
    expect(pull.headers.get("etag")).toBe('"3"');
    expect(new Uint8Array(await pull.arrayBuffer())).toEqual(bundle(12));
  });

  it("cond_06 member cannot publish", async () => {
    const { ch, m } = await setup();
    await expectError(await publish(m.device_key, ch.choir_id, "s", bundle(), 1), 403);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/sets/s`, { key: m.device_key }), 403);
  });

  it("cond_06 too large bundle gets 413", async () => {
    const { c, ch } = await setup();
    await expectError(await publish(c.key, ch.choir_id, "big", bundle(2048), 1), 413, "too_large");
  });

  it("cond_06 publish validates headers and ids with 400", async () => {
    const { c, ch } = await setup();
    await expectError(await publish(c.key, ch.choir_id, "s", bundle(), 0), 400);
    await expectError(
      await call("PUT", `/v1/choirs/${ch.choir_id}/sets/s`, { key: c.key, raw: bundle(), headers: { "x-set-version": "1" } }),
      400,
    );
    await expectError(
      await call("PUT", `/v1/choirs/${ch.choir_id}/sets/s`, {
        key: c.key,
        raw: bundle(),
        headers: { "x-set-version": "1", "x-set-name": "%E0%A4%A" },
      }),
      400,
    );
    await expectError(await publish(c.key, ch.choir_id, "bad.id", bundle(), 1), 400);
    await expectError(await publish(c.key, ch.choir_id, "s", new Uint8Array(0), 1), 400);
  });

  it("cond_06 member of another choir gets 403 and missing set 404", async () => {
    const a = await setup();
    const b = await setup();
    expect((await publish(a.c.key, a.ch.choir_id, "s", bundle(), 1)).status).toBe(200);
    await expectError(await call("GET", `/v1/choirs/${a.ch.choir_id}/sets/s`, { key: b.m.device_key }), 403);
    await expectError(await call("GET", `/v1/choirs/${a.ch.choir_id}/sets`, { key: b.m.device_key }), 403);
    await expectError(await call("GET", `/v1/choirs/${a.ch.choir_id}/sets/none`, { key: a.m.device_key }), 404);
    await expectError(await publish(b.c.key, a.ch.choir_id, "s", bundle(), 5), 403);
  });

  it("cond_06 conductor deletes a set", async () => {
    const { c, ch, m } = await setup();
    expect((await publish(c.key, ch.choir_id, "s", bundle(), 1)).status).toBe(200);
    const del = await call("DELETE", `/v1/choirs/${ch.choir_id}/sets/s`, { key: c.key });
    expect(await del.json()).toEqual({ ok: true });
    expect(await env.BUNDLES!.get(`choirs/${ch.choir_id}/sets/s.cantorset`)).toBeNull();
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets/s`, { key: m.device_key }), 404);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/sets/s`, { key: c.key }), 404);
  });
});

describe("COND-08 member management", () => {
  it("cond_08 revoked member gets 401", async () => {
    const { c, ch, m } = await setup();
    expect((await publish(c.key, ch.choir_id, "s", bundle(), 1)).status).toBe(200);
    expect((await call("GET", `/v1/choirs/${ch.choir_id}/sets/s`, { key: m.device_key })).status).toBe(200);
    const del = await call("DELETE", `/v1/choirs/${ch.choir_id}/members/${m.member_id}`, { key: c.key });
    expect(await del.json()).toEqual({ ok: true });
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets/s`, { key: m.device_key }), 401);
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: m.device_key }), 401);
    await expectError(await call("GET", "/v1/me", { key: m.device_key }), 401);
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: c.key })).json()) as Json;
    expect(list.members[0].revoked).toBe(true);
  });

  it("cond_08 conductor lists members and invites", async () => {
    const { c, ch, m } = await setup();
    const open = await invite(c.key, ch.choir_id, { method: "code", name: "Cecilia", part: "Alt 2" });
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: c.key })).json()) as Json;
    expect(list.members).toHaveLength(1);
    expect(Object.keys(list.members[0]).sort()).toEqual(["device_name", "joined", "member_id", "name", "part", "revoked", "via"]);
    expect(list.members[0].member_id).toBe(m.member_id);
    expect(list.invites).toHaveLength(2);
    const ci = list.invites.find((i: Json) => i.invite_id === open.invite_id);
    expect(ci).toEqual({
      invite_id: open.invite_id,
      name: "Cecilia",
      part: "Alt 2",
      email: "bertil@example.org",
      method: "code",
      expires: open.expires,
      used: false,
      locked: false,
    });
  });

  it("cond_08 conductor deletes an invite", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const inv = await invite(c.key, ch.choir_id);
    const del = await call("DELETE", `/v1/choirs/${ch.choir_id}/invites/${inv.invite_id}`, { key: c.key });
    expect(await del.json()).toEqual({ ok: true });
    await expectError(await join(inv, "blue river stone"), 404);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/invites/${inv.invite_id}`, { key: c.key }), 404);
  });

  it("cond_08 revoking an unknown member gets 404 and other conductor 403", async () => {
    const { c, ch, m } = await setup();
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/members/nobody`, { key: c.key }), 404);
    const other = await register("Other");
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/members/${m.member_id}`, { key: other.key }), 403);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}/members/${m.member_id}`, { key: m.device_key }), 403);
  });
});

describe("COND-06 bundle storage", () => {
  it("cond_06 without R2 the bundles live in KV, up to 25 MiB", async () => {
    const kv = bundleStore({ BUNDLES_KV: (env as any).BUNDLES_KV });
    expect(kv?.limit).toBe(KV_LIMIT);
    const bytes = new TextEncoder().encode("PK zip bytes").buffer as ArrayBuffer;
    await kv!.put("choirs/c/sets/s.cantorset", bytes, { version: "1" });
    const got = (await kv!.get("choirs/c/sets/s.cantorset")) as ArrayBuffer;
    expect(new TextDecoder().decode(got)).toBe("PK zip bytes");
    await kv!.delete("choirs/c/sets/s.cantorset");
    expect(await kv!.get("choirs/c/sets/s.cantorset")).toBeNull();
    expect(bundleStore({ BUNDLES: (env as any).BUNDLES })?.limit).toBeGreaterThan(KV_LIMIT);
    expect(bundleStore({})).toBeNull();
  });
});

describe("COND-10 rehearsal code interval", () => {
  it("cond_10 the conductor sets 30 s, 1 min or 3 min and codes follow that step", async () => {
    const c = await register();
    const ch = await choir(c.key);
    const put = (step: unknown, key = c.key) =>
      call("PUT", `/v1/choirs/${ch.choir_id}/settings`, { key, body: { code_step: step } });
    await expectError(await put(45), 400);
    const r = await put(180);
    expect(r.status).toBe(200);
    expect(((await r.json()) as Json).code_step).toBe(180);
    const other = await register("Other");
    await expectError(await put(60, other.key), 403);
    const secret = base32Decode(ch.rehearsal_secret);
    const t = Math.floor(Date.now() / 1000);
    expect(await verifyTotp(secret, await totp(secret, t, 6, 180), t, 180)).toBe(true);
    // A 3-minute code joins.
    const inv = await invite(c.key, ch.choir_id, { method: "code" });
    expect((await join(inv, await totp(secret, t, 6, 180))).status).toBe(200);
    // The choir list says the step.
    const list = (await (await call("GET", "/v1/choirs", { key: c.key })).json()) as Json[];
    expect(list.find((x) => x.choir_id === ch.choir_id)!.code_step).toBe(180);
  });
});

/** A real Ed25519 conductor (passes are verified with its public key). */
async function signer() {
  const kp = (await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"])) as CryptoKeyPair;
  const pub = b64url(new Uint8Array((await crypto.subtle.exportKey("raw", kp.publicKey)) as ArrayBuffer));
  const res = await call("POST", "/v1/conductors", {
    body: { registration_code: "test-registration-code", name: "Qarin", email: "q@example.org", public_key: pub },
  });
  const { key } = (await res.json()) as { key: string };
  const sign = async (choirId: string, exp: number) => {
    const msg = new TextEncoder().encode(`choirbird-join-pass\n${choirId}\n${exp}`);
    const sig = b64url(new Uint8Array(await crypto.subtle.sign("Ed25519", kp.privateKey, msg)));
    return `v1.${choirId}.${exp}.${sig}`;
  };
  return { key, sign };
}

describe("COND-11 QR join pass", () => {
  const passJoin = (pass: string, name = "Cecilia", part = "Alt") =>
    call("POST", "/v1/pass-join", { body: { pass, name, part, secret: "", device_name: "iPhone" } });

  it("cond_11 a signed pass joins anyone in the room until it expires", async () => {
    const s = await signer();
    const ch = await choir(s.key);
    const now = Math.floor(Date.now() / 1000);
    const pass = await s.sign(ch.choir_id, now + 60);
    const a = await passJoin(pass);
    expect(a.status).toBe(200);
    const j = (await a.json()) as Json;
    expect(j.choir_id).toBe(ch.choir_id);
    expect(j.name).toBe("Cecilia");
    expect(j.device_key).toMatch(/^[A-Za-z0-9_-]{43}$/);
    // The same QR serves the next singer too.
    expect((await passJoin(pass, "David", "Bas")).status).toBe(200);
    const roster = (await (await call("GET", `/v1/choirs/${ch.choir_id}/members`, { key: s.key })).json()) as Json;
    expect(roster.members.map((m: Json) => m.name)).toEqual(["Cecilia", "David"]);
    // A name is needed.
    await expectError(await passJoin(pass, ""), 400);
  });

  it("cond_11 expired, far-future, forged and foreign passes are refused", async () => {
    const s = await signer();
    const ch = await choir(s.key);
    const now = Math.floor(Date.now() / 1000);
    await expectError(await passJoin(await s.sign(ch.choir_id, now - 5)), 410, "expired");
    // Longer than two steps (+ slack) is refused: a photo must not work for days.
    await expectError(await passJoin(await s.sign(ch.choir_id, now + 3600)), 400, "bad_pass");
    const good = await s.sign(ch.choir_id, now + 60);
    const [v, id, exp, sig] = good.split(".");
    await expectError(await passJoin(`${v}.${id}.${Number(exp) + 1}.${sig}`), 401, "bad_pass");
    // Signed by another conductor for this choir.
    const other = await signer();
    await expectError(await passJoin(await other.sign(ch.choir_id, now + 60)), 401, "bad_pass");
    await expectError(await passJoin("v1.nope"), 400);
    await expectError(await passJoin(await s.sign("unknownchoir", now + 60)), 404);
  });

  it("cond_11 the pass page opens ChoirBird and keeps the pass in the fragment", async () => {
    const res = await call("GET", "/p");
    expect(res.status).toBe(200);
    const html = await res.text();
    expect(html).toContain("choirbird://pass?server=");
    expect(html).toContain("location.hash");
  });
});

describe("COND-13 deleting a choir", () => {
  it("cond_13 the conductor deletes a choir with its members, invites and sets; others cannot", async () => {
    const { c, ch, m } = await setup();
    await invite(c.key, ch.choir_id);
    expect((await publish(c.key, ch.choir_id, "s1", bundle(), 1)).status).toBe(200);
    const other = await register("Other");
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}`, { key: other.key }), 403);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}`, { key: m.device_key }), 403);
    const r = await call("DELETE", `/v1/choirs/${ch.choir_id}`, { key: c.key });
    expect(r.status).toBe(200);
    for (const t of ["choirs WHERE id", "members WHERE choir_id", "invites WHERE choir_id", "sets WHERE choir_id"]) {
      const row = await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${t} = ?`).bind(ch.choir_id).first<{ n: number }>();
      expect(row!.n, t).toBe(0);
    }
    expect(await bundleStore(env)!.get(`choirs/${ch.choir_id}/sets/s1.cantorset`)).toBeNull();
    // The member's key no longer works; the list is empty; a second delete is 404.
    await expectError(await call("GET", "/v1/me", { key: m.device_key }), 401);
    expect(await (await call("GET", "/v1/choirs", { key: c.key })).json()).toEqual([]);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}`, { key: c.key }), 404);
  });
});

// COND-14 trial (kept) and COND-15 Stripe Managed Payments.
const nowS = () => Math.floor(Date.now() / 1000);

async function stripeSig(raw: string, t = nowS(), secret = "whsec_unit") {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`${t}.${raw}`)));
  return `t=${t},v1=${[...mac].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
}

let evtN = 0;
function subEvent(
  type: string,
  email: string | null,
  o: Json = {},
  id = "sub_1",
  created = nowS() + evtN,
) {
  evtN++;
  return {
    id: `evt_${type.replace(/\W/g, "")}${evtN}`,
    type,
    created,
    data: {
      object: {
        object: "subscription",
        id,
        customer: "cus_A1",
        status: "active",
        cancel_at_period_end: false,
        cancel_at: null,
        metadata: email ? { email } : {},
        items: { data: [{ price: { id: "price_month1" }, current_period_end: nowS() + 30 * 86400 }] },
        ...o,
      },
    },
  };
}

function sessionEvent(o: Json) {
  evtN++;
  return {
    id: `evt_cs${evtN}`,
    type: "checkout.session.completed",
    created: nowS(),
    data: { object: { object: "checkout.session", mode: "subscription", customer: "cus_A1", subscription: "sub_1", ...o } },
  };
}

async function hook(body: unknown, sig?: string) {
  const raw = JSON.stringify(body);
  return call("POST", "/v1/stripe/webhook", {
    raw,
    headers: { "content-type": "application/json", "stripe-signature": sig ?? (await stripeSig(raw)) },
  });
}

const entRow = (email: string) =>
  env.DB.prepare(
    "SELECT source, expires, stripe_customer, stripe_subscription, stripe_status, period, cancel_at_period_end, conductor_id FROM entitlements WHERE email = ?",
  )
    .bind(email)
    .first<Json>();

/** Replace fetch to api.stripe.com; returns the captured requests. */
function mockStripe(reply: (path: string) => { status?: number; body: unknown }) {
  const seen: { path: string; auth: string | null; form: URLSearchParams }[] = [];
  const real = globalThis.fetch;
  const spy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const u = new URL(input instanceof Request ? input.url : String(input));
    if (u.host !== "api.stripe.com") return real(input as RequestInfo, init);
    const h = new Headers(init?.headers);
    seen.push({ path: u.pathname, auth: h.get("authorization"), form: new URLSearchParams(String(init?.body ?? "")) });
    const r = reply(u.pathname);
    return new Response(JSON.stringify(r.body), { status: r.status ?? 200, headers: { "content-type": "application/json" } });
  });
  return { seen, restore: () => spy.mockRestore() };
}

describe("COND-14 trial", () => {
  it("cond_14 a new email gets one 90-day trial, never a second", async () => {
    const { key, conductor_id } = await signedIn("Trial@Example.org");
    const plan = (await (await call("GET", "/v1/plan", { key })).json()) as Json;
    expect(plan.source).toBe("trial");
    const days = (plan.expires - Date.now() / 1000) / 86400;
    expect(days).toBeGreaterThan(89.9);
    expect(days).toBeLessThanOrEqual(90);
    expect(plan.simulation).toBe(false);
    expect(plan.manage).toBe(false);
    // COND-16: signing in again (another Mac) finds the same account and trial.
    expect((await signedIn("trial@example.org")).conductor_id).toBe(conductor_id);
    await env.DB.prepare("UPDATE entitlements SET expires = 1 WHERE email = 'trial@example.org'").run();
    await signedIn("trial@example.org");
    expect((await entRow("trial@example.org"))!.expires).toBe(1);
  });
});

describe("COND-15 Stripe Managed Payments", () => {
  it("cond_15 the owner's free plan gets no trial and no webhook changes it", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const { key, conductor_id } = await signedIn("hans.hard@gmail.com");
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).simulation).toBe(true);
    for (const ev of [
      sessionEvent({ client_reference_id: conductor_id, metadata: { email: "hans.hard@gmail.com" } }),
      subEvent("customer.subscription.created", "hans.hard@gmail.com"),
      subEvent("customer.subscription.deleted", "hans.hard@gmail.com", { status: "canceled", ended_at: 1 }),
    ]) {
      const r = await hook(ev);
      expect(r.status).toBe(200);
      expect(((await r.json()) as Json).unchanged).toBe("owner_free");
    }
    expect(await entRow("hans.hard@gmail.com")).toMatchObject({ source: "owner_free", expires: null, stripe_customer: null });
  });

  it("cond_15 the webhook needs a good, fresh Stripe-Signature", async () => {
    const ev = subEvent("customer.subscription.created", "sig@example.org");
    const raw = JSON.stringify(ev);
    await expectError(await hook(ev, `t=${nowS()},v1=${"00".repeat(32)}`), 400, "bad_signature");
    await expectError(await hook(ev, await stripeSig(raw, nowS(), "whsec_wrong")), 400, "bad_signature");
    await expectError(await hook(ev, await stripeSig(raw, nowS() - 301)), 400, "bad_signature");
    await expectError(await hook(ev, "garbage"), 400, "bad_signature");
    await expectError(await call("POST", "/v1/stripe/webhook", { raw }), 400, "bad_signature");
    expect(await entRow("sig@example.org")).toBeNull();
    // Several v1 values (secret being rolled): one good one is enough.
    const good = await stripeSig(raw);
    expect((await hook(ev, `${good},v1=${"ab".repeat(32)}`)).status).toBe(200);
    expect((await entRow("sig@example.org"))!.source).toBe("stripe");
    expect(await signatureOk(undefined, new Uint8Array([1]), good, nowS())).toBe(false);
  });

  it("cond_15 created, updated, cancel at period end and deleted set the plan; repeats and old events change nothing", async () => {
    const email = "sub@example.org";
    const end = nowS() + 30 * 86400;
    const created = subEvent("customer.subscription.created", email, { items: { data: [{ price: { id: "price_month1" }, current_period_end: end }] } });
    expect((await hook(created)).status).toBe(200);
    const a = await entRow(email);
    expect(a).toMatchObject({ source: "stripe", stripe_customer: "cus_A1", stripe_subscription: "sub_1", stripe_status: "active", period: "monthly", conductor_id: null });
    expect(a!.expires).toBe(end + 2 * 86400);
    // Same event id again: acknowledged, nothing changes.
    await env.DB.prepare("UPDATE entitlements SET expires = 7 WHERE email = ?").bind(email).run();
    expect(((await (await hook(created)).json()) as Json).duplicate).toBe(created.id);
    expect((await entRow(email))!.expires).toBe(7);
    await env.DB.prepare("UPDATE entitlements SET expires = ? WHERE email = ?").bind(end + 2 * 86400, email).run();
    // The plan connects without a code.
    const { key } = await signedIn(email);
    // Switched to yearly (old API shape: current_period_end on the subscription).
    const year = nowS() + 365 * 86400;
    await hook(subEvent("customer.subscription.updated", email, { current_period_end: year, items: { data: [{ price: { id: "price_year1" } }] } }));
    expect(await entRow(email)).toMatchObject({ period: "yearly", expires: year + 2 * 86400 });
    const mine = (await (await call("GET", "/v1/plan", { key })).json()) as Json;
    expect(mine).toMatchObject({ source: "stripe", period: "yearly", status: "active", manage: true, cancel_at_period_end: false });
    // An older event that arrives late is dropped.
    const stale = subEvent("customer.subscription.updated", email, {}, "sub_1", nowS() - 1000);
    expect(((await (await hook(stale)).json()) as Json).unchanged).toBe("older_event");
    // Cancelled at period end: runs to the end, no grace.
    await hook(subEvent("customer.subscription.updated", email, { cancel_at_period_end: true, items: { data: [{ price: { id: "price_year1" }, current_period_end: year }] } }));
    expect(await entRow(email)).toMatchObject({ stripe_status: "active", cancel_at_period_end: 1, expires: year });
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).cancel_at_period_end).toBe(true);
    // A late "deleted" of an older subscription does not end this one.
    await hook(subEvent("customer.subscription.deleted", email, { status: "canceled", ended_at: 5 }, "sub_old"));
    expect(await entRow(email)).toMatchObject({ stripe_subscription: "sub_1", stripe_status: "active" });
    // Deleted: ends now; publishing stops.
    const before = nowS();
    await hook(subEvent("customer.subscription.deleted", email, { status: "canceled", ended_at: before }));
    const e = await entRow(email);
    expect(e!.stripe_status).toBe("canceled");
    expect(e!.expires).toBeLessThanOrEqual(before);
    const ch = await call("POST", "/v1/choirs", { key, body: { name: "K" } });
    const { choir_id } = (await ch.json()) as Json;
    await expectError(await publish(key, choir_id, "s1", bundle(), 1), 402, "plan_ended");
  });

  it("cond_15 checkout.session.completed links the customer to a trial conductor; later events find it by customer id", async () => {
    const email = "trial2@example.org";
    const { conductor_id, key } = await signedIn(email);
    const done = sessionEvent({ client_reference_id: conductor_id, customer: "cus_T2", subscription: "sub_T2", metadata: {}, customer_details: { email: "billing@other.example" } });
    expect((await hook(done)).status).toBe(200);
    expect(await entRow(email)).toMatchObject({ source: "stripe", conductor_id, stripe_customer: "cus_T2", stripe_subscription: "sub_T2" });
    // No email in the metadata: found through the stored customer.
    const end = nowS() + 31 * 86400;
    await hook(subEvent("customer.subscription.created", null, { customer: "cus_T2", items: { data: [{ price: { id: "price_month1" }, current_period_end: end }] } }, "sub_T2"));
    expect(await entRow(email)).toMatchObject({ expires: end + 2 * 86400, period: "monthly", stripe_status: "active" });
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).manage).toBe(true);
  });

  it("cond_15 a registration-code conductor that buys gets a plan connected to it", async () => {
    const c = await register("Code Dirigent"); // anna@example.org
    await hook(sessionEvent({ client_reference_id: c.conductor_id, customer: "cus_C", subscription: "sub_C" }));
    expect(await entRow("anna@example.org")).toMatchObject({ source: "stripe", conductor_id: c.conductor_id, stripe_customer: "cus_C" });
  });

  it("cond_15 unknown events and unknown customers are acknowledged and ignored", async () => {
    const r = await hook({ id: "evt_inv1", type: "invoice.paid", created: nowS(), data: { object: { object: "invoice" } } });
    expect(r.status).toBe(200);
    expect(((await r.json()) as Json).ignored).toBe("invoice.paid");
    const u = await hook(subEvent("customer.subscription.updated", null, { customer: "cus_nobody" }, "sub_x"));
    expect(((await u.json()) as Json).ignored).toBe("unknown_customer");
    // Incomplete: nothing granted yet.
    expect(planChange({}, subEvent("customer.subscription.created", "i@x.se", { status: "incomplete" }), nowS())).toBeNull();
    await expectError(await hook({ type: "x" }), 400, "bad_event");
  });

  it("cond_15 checkout creates a Managed Payments session and returns its URL, uncached", async () => {
    const m = mockStripe(() => ({ body: { id: "cs_test_1", url: "https://checkout.stripe.com/c/pay/cs_test_1" } }));
    try {
      const r = await call("POST", "/v1/checkout", { body: { plan: "yearly", email: "Anna+kor@Example.org" } });
      expect(r.status).toBe(200);
      expect(r.headers.get("cache-control")).toBe("no-store");
      expect(((await r.json()) as Json).url).toBe("https://checkout.stripe.com/c/pay/cs_test_1");
      expect(m.seen).toHaveLength(1);
      const { path, auth, form } = m.seen[0];
      expect(path).toBe("/v1/checkout/sessions");
      expect(auth).toBe("Bearer sk_test_unit");
      expect(form.get("mode")).toBe("subscription");
      expect(form.get("managed_payments[enabled]")).toBe("true");
      expect(form.get("line_items[0][price]")).toBe("price_year1");
      expect(form.get("customer_email")).toBe("anna+kor@example.org");
      expect(form.get("client_reference_id")).toBe("anna+kor@example.org");
      expect(form.get("subscription_data[metadata][email]")).toBe("anna+kor@example.org");
      expect(form.has("subscription_data[trial_period_days]")).toBe(false);
      expect(form.get("success_url")).toBe("https://ch.example/checkout/done?session_id={CHECKOUT_SESSION_ID}");
      expect(form.get("cancel_url")).toBe("https://ch.example/checkout/cancel");
      // With a conductor key: the conductor id is the reference; a second
      // call makes a new session.
      const c = await register("Ref");
      await call("POST", "/v1/checkout", { key: c.key, body: { plan: "monthly" } });
      await call("POST", "/v1/checkout", { key: c.key, body: { plan: "monthly" } });
      expect(m.seen).toHaveLength(3);
      expect(m.seen[1].form.get("client_reference_id")).toBe(c.conductor_id);
      expect(m.seen[1].form.get("line_items[0][price]")).toBe("price_month1");
      expect(m.seen[1].form.get("metadata[email]")).toBe("anna@example.org");
      await expectError(await call("POST", "/v1/checkout", { body: { plan: "weekly", email: "a@b.se" } }), 400);
      await expectError(await call("POST", "/v1/checkout", { body: { plan: "monthly", email: "nope" } }), 400);
    } finally {
      m.restore();
    }
  });

  it("cond_15 a known customer is reused; Stripe errors become 502 without details", async () => {
    await env.DB.prepare(
      "INSERT INTO entitlements (email, plan, source, expires, created, stripe_customer) VALUES ('back@example.org', 'conductor', 'stripe', 1, 1, 'cus_Back')",
    ).run();
    const m = mockStripe(() => ({ status: 400, body: { error: { message: "secret detail" } } }));
    try {
      const r = await call("POST", "/v1/checkout", { body: { plan: "monthly", email: "back@example.org" } });
      await expectError(r, 502, "payment_provider");
      expect(m.seen[0].form.get("customer")).toBe("cus_Back");
      expect(m.seen[0].form.has("customer_email")).toBe(false);
    } finally {
      m.restore();
    }
  });

  it("cond_15 checkout is not_configured without the key or price vars", async () => {
    const base = { period: "monthly" as const, email: "a@b.se", reference: "a@b.se", customer: null, publicUrl: "https://x" };
    expect(checkoutForm({}, base)).toBeNull();
    expect(checkoutForm({ STRIPE_PRICE_MONTHLY: "price_1" }, base)).toBeNull();
    expect(checkoutForm({ STRIPE_SECRET_KEY: "sk_test_x", STRIPE_PRICE_MONTHLY: "not a price" }, base)).toBeNull();
    expect(checkoutForm({ STRIPE_SECRET_KEY: "sk_test_x", STRIPE_PRICE_MONTHLY: "price_1" }, base)).not.toBeNull();
  });

  it("cond_15 billing portal: a session for the stored customer; none without a subscription", async () => {
    const email = "portal@example.org";
    const { key } = await signedIn(email);
    await expectError(await call("POST", "/v1/billing-portal", { key }), 404, "no_subscription");
    await env.DB.prepare("UPDATE entitlements SET stripe_customer = 'cus_P' WHERE email = ?").bind(email).run();
    const m = mockStripe(() => ({ body: { url: "https://billing.stripe.com/p/session/test_1" } }));
    try {
      const r = await call("POST", "/v1/billing-portal", { key });
      expect(r.status).toBe(200);
      expect(((await r.json()) as Json).url).toBe("https://billing.stripe.com/p/session/test_1");
      expect(m.seen[0].path).toBe("/v1/billing_portal/sessions");
      expect(m.seen[0].form.get("customer")).toBe("cus_P");
      expect(m.seen[0].form.get("return_url")).toBe("https://ch.example/checkout/return");
    } finally {
      m.restore();
    }
    await expectError(await call("POST", "/v1/billing-portal"), 401);
  });

  it("cond_15 the thank-you and cancel pages speak Swedish and English", async () => {
    const sv = await SELF.fetch(BASE + "/checkout/done?session_id=cs_1", { headers: { "accept-language": "sv-SE,sv;q=0.9" } });
    expect(sv.status).toBe(200);
    const t = await sv.text();
    expect(t).toContain('lang="sv"');
    expect(t).toContain("Tack!");
    const en = await (await SELF.fetch(BASE + "/checkout/cancel")).text();
    expect(en).toContain("No payment made");
    expect((await SELF.fetch(BASE + "/checkout/return")).status).toBe(200);
  });

  it("cond_14 an ended plan cannot publish or invite; members still read; owner and code accounts are exempt", async () => {
    const email = "ended@example.org";
    const { key } = await signedIn(email);
    const ch = await choir(key);
    const inv = await invite(key, ch.choir_id);
    const joined = await join(inv, "blue river stone");
    expect(joined.status).toBe(200);
    const member = (await joined.json()) as Json;
    expect((await publish(key, ch.choir_id, "s1", bundle(), 1)).status).toBe(200);
    await env.DB.prepare("UPDATE entitlements SET expires = ? WHERE email = ?").bind(nowS() - 1, email).run();
    await expectError(await publish(key, ch.choir_id, "s1", bundle(), 2), 402, "plan_ended");
    await expectError(
      await call("POST", `/v1/choirs/${ch.choir_id}/invites`, {
        key,
        body: { name: "Cilla", part: "Alt", email: "c@example.org", method: "password", password: "blue river stone" },
      }),
      402,
      "plan_ended",
    );
    expect((await call("GET", `/v1/choirs/${ch.choir_id}/sets/s1`, { key: member.device_key })).status).toBe(200);
    expect((await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: member.device_key })).status).toBe(200);
    // A Stripe subscription brings publishing back.
    await hook(subEvent("customer.subscription.created", email, { customer: "cus_E" }, "sub_e"));
    expect((await publish(key, ch.choir_id, "s1", bundle(), 2)).status).toBe(200);
    const coded = await register();
    const cc = await choir(coded.key);
    expect((await publish(coded.key, cc.choir_id, "s1", bundle(), 1)).status).toBe(200);
  });
});

describe("COND-16 sign in by email, devices, seats and score admins", () => {
  it("cond_16_link_is_single_use_and_expires", async () => {
    const pk = newPubkey();
    expect((await startSignIn("link@example.org", pk)).status).toBe(202);
    const mail = (await lastMail("link@example.org"))!;
    expect(mail.text).toContain(`${BASE}/a#${mail.token}`);
    // Hashed at rest: neither the token nor the code is stored.
    const row = await env.DB.prepare("SELECT * FROM auth_requests WHERE email = ?").bind("link@example.org").first<Json>();
    expect(JSON.stringify(row)).not.toContain(mail.token);
    expect(row!.token_hash).toBe(await sha256Hex(mail.token));
    expect(row!.expires - nowS()).toBeGreaterThan(14 * 60);
    expect(row!.expires - nowS()).toBeLessThanOrEqual(15 * 60);
    const ok = await finishSignIn({ token: mail.token, device_pubkey: pk });
    expect(ok.status).toBe(200);
    await expectError(await finishSignIn({ token: mail.token, device_pubkey: pk }), 410, "used");
    await expectError(await finishSignIn({ email: "link@example.org", code: mail.code, device_pubkey: pk }), 401, "bad_code");
    // An expired link and code.
    const pk2 = newPubkey();
    await startSignIn("link@example.org", pk2);
    const m2 = (await lastMail("link@example.org"))!;
    await env.DB.prepare("UPDATE auth_requests SET expires = ? WHERE email = ? AND used = 0").bind(nowS() - 1, "link@example.org").run();
    await expectError(await finishSignIn({ token: m2.token, device_pubkey: pk2 }), 410, "expired");
    await expectError(await finishSignIn({ token: "x".repeat(43), device_pubkey: pk2 }), 401, "bad_token");
  });

  it("cond_16_wrong_device_key_refused", async () => {
    const pk = newPubkey();
    await startSignIn("dev@example.org", pk);
    const mail = (await lastMail("dev@example.org"))!;
    await expectError(await finishSignIn({ token: mail.token, device_pubkey: newPubkey() }), 403, "wrong_device");
    await expectError(await finishSignIn({ email: "dev@example.org", code: mail.code, device_pubkey: newPubkey() }), 403, "wrong_device");
    // Five wrong codes lock the request.
    for (let i = 0; i < 5; i++) {
      const wrong = String((Number(mail.code) + 1 + i) % 1_000_000).padStart(6, "0");
      await expectError(await finishSignIn({ email: "dev@example.org", code: wrong, device_pubkey: pk }), 401, "bad_code");
    }
    await expectError(await finishSignIn({ email: "dev@example.org", code: mail.code, device_pubkey: pk }), 423, "locked");
    // The link itself still works on the right Mac.
    expect((await finishSignIn({ token: mail.token, device_pubkey: pk })).status).toBe(200);
  });

  it("cond_16_trial_starts_only_after_link", async () => {
    await startSignIn("newbie@example.org", newPubkey());
    expect(await entRow("newbie@example.org")).toBeNull();
    expect(await env.DB.prepare("SELECT id FROM conductors WHERE email = ?").bind("newbie@example.org").first()).toBeNull();
    const a = await signedIn("newbie@example.org");
    expect(a.role).toBe("owner");
    expect(await entRow("newbie@example.org")).toMatchObject({ source: "trial", conductor_id: a.conductor_id });
  });

  it("cond_16_owner_free_on_any_device", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    // Earlier tests mailed him within the hour; start this test's hour fresh.
    await env.DB.prepare("DELETE FROM auth_requests WHERE email = 'hans.hard@gmail.com'").run();
    const macs = [];
    for (let i = 0; i < 4; i++) macs.push(await signedIn("hans.hard@gmail.com"));
    expect(new Set(macs.map((m) => m.conductor_id)).size).toBe(1);
    for (const m of macs) {
      const plan = (await (await call("GET", "/v1/plan", { key: m.key })).json()) as Json;
      expect(plan).toMatchObject({ source: "owner_free", expires: null, role: "owner", signed_in_as: "hans.hard@gmail.com" });
    }
    const seats = (await (await call("GET", "/v1/admins", { key: macs[0].key })).json()) as Json;
    expect(seats.seats).toBeNull();
    // More Macs than the 3 seats (earlier tests signed him in too).
    expect(seats.used).toBeGreaterThan(3);
  });

  it("cond_16_sign_out_revokes_device", async () => {
    const a = await signedIn("out@example.org");
    const b = await signedIn("out@example.org");
    const list = (await (await call("GET", "/v1/devices", { key: a.key })).json()) as Json[];
    expect(list.map((d) => d.current)).toEqual([true, false]);
    expect((await call("POST", "/v1/auth/sign-out", { key: a.key })).status).toBe(200);
    await expectError(await call("GET", "/v1/plan", { key: a.key }), 401);
    expect((await call("GET", "/v1/plan", { key: b.key })).status).toBe(200);
    // The owner revokes another Mac from Devices.
    const c = await signedIn("out@example.org");
    expect((await call("DELETE", `/v1/devices/${c.device_id}`, { key: b.key })).status).toBe(200);
    await expectError(await call("GET", "/v1/choirs", { key: c.key }), 401);
    await expectError(await call("DELETE", `/v1/devices/${c.device_id}`, { key: b.key }), 404);
  });

  it("cond_16_rate_limit_per_email_and_ip", async () => {
    for (let i = 0; i < 5; i++) expect((await startSignIn("rate@example.org", newPubkey())).status).toBe(202);
    await expectError(await startSignIn("rate@example.org", newPubkey()), 429, "rate_limited");
    for (let i = 0; i < 5; i++) expect((await startSignIn(`ip${i}@example.org`, newPubkey(), "192.0.2.7")).status).toBe(202);
    await expectError(await startSignIn("ip9@example.org", newPubkey(), "192.0.2.7"), 429, "rate_limited");
    // An hour later it works again.
    await env.DB.prepare("UPDATE auth_requests SET created = created - 3601").run();
    expect((await startSignIn("rate@example.org", newPubkey())).status).toBe(202);
  });

  it("cond_16_no_enumeration", async () => {
    await signedIn("known@example.org");
    const a = await startSignIn("known@example.org", newPubkey());
    const b = await startSignIn("nobody-ever@example.org", newPubkey());
    expect(a.status).toBe(b.status);
    expect(await a.json()).toEqual(await b.json());
    await expectError(await startSignIn("not-an-email", newPubkey()), 400);
    await expectError(await startSignIn("x@example.org", "short"), 400);
  });

  it("cond_16 the mail speaks Swedish or English and the link page opens ConductorBird", async () => {
    await startSignIn("lang@example.org", newPubkey(), undefined, "sv");
    const sv = (await lastMail("lang@example.org"))!;
    expect(sv.subject).toMatch(/^Logga in i ConductorBird: \d{6}$/);
    expect(sv.text).toContain("15 minuter");
    expect(sv.html).toContain('lang="sv"');
    await startSignIn("lang@example.org", newPubkey(), undefined, "en");
    expect((await lastMail("lang@example.org"))!.text).toContain("15 minutes");
    const page = await SELF.fetch(BASE + "/a", { headers: { "accept-language": "sv" } });
    expect(page.status).toBe(200);
    expect(page.headers.get("referrer-policy")).toBe("no-referrer");
    const html = await page.text();
    expect(html).toContain("conductorbird://signin?server=");
    expect(html).toContain('lang="sv"');
    expect(html).not.toMatch(/<(img|link|script)[^>]+(src|href)="https?:/);
  });

  it("cond_16_checkout_success_signs_in_buyer", async () => {
    const created = nowS() - 60;
    const m = mockStripe((path) => {
      if (path === "/v1/checkout/sessions/cs_test_web12345") return { body: { id: "cs_test_web12345", status: "complete", created, client_reference_id: "web@example.org", customer_details: { email: "Web@Example.org" } } };
      if (path === "/v1/checkout/sessions/cs_test_open12345") return { body: { status: "open", created, customer_details: { email: "o@example.org" } } };
      return { status: 404, body: { error: { message: "no" } } };
    });
    try {
      const page = await (await SELF.fetch(BASE + "/checkout/done?session_id=cs_test_web12345")).text();
      const app = /href="(conductorbird:\/\/signin\?[^"]+)"/.exec(page)![1].replace(/&#38;/g, "&");
      const token = new URL(app.replace("conductorbird://", "https://x/")).searchParams.get("t")!;
      expect(page).toContain("Open in ConductorBird");
      expect(page).toContain("web@example.org");
      // The same link went out by mail.
      expect((await lastMail("web@example.org"))!.token).toBe(token);
      // A reload shows no new token, only the mail.
      const again = await (await SELF.fetch(BASE + "/checkout/done?session_id=cs_test_web12345")).text();
      expect(again).not.toContain("conductorbird://");
      expect(again).toContain("mailed");
      // Any Mac may use it, once; it signs in to the buyer's account.
      const res = await finishSignIn({ token, device_pubkey: newPubkey() });
      expect(res.status).toBe(200);
      expect(((await res.json()) as Json).account_email).toBe("web@example.org");
      await expectError(await finishSignIn({ token, device_pubkey: newPubkey() }), 410, "used");
      // Unpaid, unknown or bought in the app: no sign-in link.
      expect(await (await SELF.fetch(BASE + "/checkout/done?session_id=cs_test_open12345")).text()).not.toContain("conductorbird://");
      expect(await (await SELF.fetch(BASE + "/checkout/done?session_id=cs_test_nope12345")).text()).not.toContain("conductorbird://");
    } finally {
      m.restore();
    }
    const inApp = await signedIn("inapp@example.org");
    const m2 = mockStripe(() => ({ body: { status: "complete", created, client_reference_id: inApp.conductor_id, customer_details: { email: "inapp@example.org" } } }));
    try {
      expect(await (await SELF.fetch(BASE + "/checkout/done?session_id=cs_test_app123456")).text()).not.toContain("conductorbird://");
    } finally {
      m2.restore();
    }
  });

  it("cond_16_existing_conductor_migrates_to_one_device", async () => {
    // A conductor as it was before 0007: the API key hash on the conductor.
    const key = "k".repeat(43);
    await env.DB.prepare("INSERT INTO conductors (id, name, email, public_key, key_hash, created) VALUES ('old1', 'Old', 'Legacy@Example.org', ?, ?, 1)")
      .bind(PUBKEY, await sha256Hex(key))
      .run();
    const mig = env.TEST_MIGRATIONS.find((x) => x.name.startsWith("0007"))!;
    // The queries keep the comment lines above them.
    const queries = mig.queries.map((q) => q.replace(/^(\s*--.*\n)+/, ""));
    for (const q of queries.filter((q) => /^\s*(INSERT INTO devices|UPDATE conductors)/.test(q))) {
      // The test database already has the other conductors' rows.
      await env.DB.prepare(q.replace("FROM conductors;", "FROM conductors WHERE id = 'old1';").replace("FROM conductors", "FROM conductors WHERE id = 'old1'")).run();
    }
    const devices = await env.DB.prepare("SELECT * FROM devices WHERE conductor_id = 'old1'").all<Json>();
    expect(devices.results).toHaveLength(1);
    expect(devices.results[0]).toMatchObject({ email: "legacy@example.org", public_key: PUBKEY, revoked: 0 });
    // Still signed in with the same key, and revoking the device ends it.
    expect((await call("GET", "/v1/choirs", { key })).status).toBe(200);
    expect(((await env.DB.prepare("SELECT key_hash FROM conductors WHERE id = 'old1'").first<Json>())!.key_hash)).toBe("device:old1");
    expect((await call("POST", "/v1/auth/sign-out", { key })).status).toBe(200);
    await expectError(await call("GET", "/v1/choirs", { key }), 401);
    // Signing in by email finds the same account.
    expect((await signedIn("legacy@example.org")).conductor_id).toBe("old1");
  });

  it("cond_16 three seats: the owner's Macs and score admins; admins publish to the same choirs", async () => {
    const o1 = await signedIn("boss@example.org");
    const o2 = await signedIn("boss@example.org");
    const ch = await choir(o1.key);
    // An admin takes the third seat; a fourth anything is refused.
    const add = await call("POST", "/v1/admins", { key: o1.key, body: { email: "Helper@Example.org" } });
    expect(add.status).toBe(201);
    expect(await add.json()).toMatchObject({ seats: 3, used: 3, admins: [{ email: "helper@example.org", devices: 0 }] });
    await expectError(await call("POST", "/v1/admins", { key: o1.key, body: { email: "more@example.org" } }), 409, "seats_full");
    await expectError(await connect("boss@example.org"), 409, "seats_full");
    // The admin signs in with their own link (their seat is already counted).
    const h = await signedIn("helper@example.org");
    expect(h).toMatchObject({ conductor_id: o1.conductor_id, role: "admin", account_email: "boss@example.org" });
    expect(((await (await call("GET", "/v1/choirs", { key: h.key })).json()) as Json[]).map((c) => c.choir_id)).toEqual([ch.choir_id]);
    expect((await publish(h.key, ch.choir_id, "s1", bundle(), 1)).status).toBe(200);
    expect(((await (await call("GET", "/v1/plan", { key: h.key })).json()) as Json)).toMatchObject({ role: "admin", signed_in_as: "helper@example.org" });
    // A second Mac for the admin needs a free seat.
    await expectError(await connect("helper@example.org"), 409, "seats_full");
    // Admins cannot manage admins or other people's Macs.
    await expectError(await call("POST", "/v1/admins", { key: h.key, body: { email: "x@example.org" } }), 403);
    await expectError(await call("DELETE", `/v1/devices/${o2.device_id}`, { key: h.key }), 403);
    // Members trust a set signed by any active Mac: the key list has all three.
    const inv = await invite(o1.key, ch.choir_id);
    const m = (await (await join(inv, "blue river stone")).json()) as Json;
    expect(m.conductor_key).toBe(o1.pubkey);
    expect(new Set(m.conductor_keys)).toEqual(new Set([o1.pubkey, o2.pubkey, h.pubkey]));
    const keys = async () => ((await (await call("GET", `/v1/choirs/${ch.choir_id}/keys`, { key: m.device_key })).json()) as Json).keys;
    expect(await keys()).toHaveLength(3);
    // Removing the admin signs out their Macs and frees the seat; their key drops out.
    expect((await call("DELETE", "/v1/admins/helper%40example.org", { key: o1.key })).status).toBe(200);
    await expectError(await call("GET", "/v1/choirs", { key: h.key }), 401);
    expect(await keys()).toEqual([o1.pubkey, o2.pubkey]);
    expect((await signedIn("boss@example.org")).role).toBe("owner");
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/keys`, { key: (await register()).key }), 403);
  });

  it("cond_16 a QR pass signed by a second Mac of the conductor joins", async () => {
    const a = await signedIn("qr2@example.org");
    const ch = await choir(a.key);
    // The second Mac's real Ed25519 key signs the pass.
    const kp = (await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"])) as CryptoKeyPair;
    const pub = b64url(new Uint8Array((await crypto.subtle.exportKey("raw", kp.publicKey)) as ArrayBuffer));
    await signedIn("qr2@example.org", pub);
    const exp = nowS() + 30;
    const sig = new Uint8Array(await crypto.subtle.sign("Ed25519", kp.privateKey, new TextEncoder().encode(`choirbird-join-pass\n${ch.choir_id}\n${exp}`)));
    const pass = `v1.${ch.choir_id}.${exp}.${b64url(sig)}`;
    const r = await call("POST", "/v1/pass-join", { body: { pass, name: "Greta", device_name: "iPhone" } });
    expect(r.status).toBe(200);
    expect(((await r.json()) as Json).conductor_keys).toContain(pub);
  });
});

describe("COND-17 grace and retention offer", () => {
  async function payer(email: string, graceUntil: number | null) {
    const { key } = await signedIn(email);
    await env.DB.prepare(
      "UPDATE entitlements SET source = 'stripe', stripe_customer = 'cus_G', stripe_subscription = 'sub_G', stripe_status = 'active', grace_until = ? WHERE email = ?",
    )
      .bind(graceUntil, email)
      .run();
    return key;
  }
  const stripeReply = (path: string) => {
    if (path === "/v1/subscriptions/sub_G") return { body: { id: "sub_G", latest_invoice: "in_G", items: { data: [{ current_period_end: 2000000000 }] } } };
    if (path === "/v1/invoice_payments") return { body: { data: [{ amount_paid: 9500, currency: "eur", payment: { payment_intent: "pi_G" } }] } };
    return { body: { id: "re_G" } };
  };
  const soon = () => Math.floor(Date.now() / 1000) + 10 * 86400;

  it("cond_17 inside the grace the plan offers 25% back once, and keeping refunds 25%", async () => {
    const key = await payer("keep@example.org", soon());
    const plan = (await (await call("GET", "/v1/plan", { key })).json()) as Json;
    expect(plan.offer).toBe(true);
    expect(plan.grace_until).toBeGreaterThan(Date.now() / 1000);
    const m = mockStripe(stripeReply);
    try {
      const r = (await (await call("POST", "/v1/cancel", { key, body: { choice: "offer" } })).json()) as Json;
      expect(r.kept).toBe(true);
      expect(r.refunded).toBe(2375);
      const refund = m.seen.find((s) => s.path === "/v1/refunds")!;
      expect(refund.form.get("payment_intent")).toBe("pi_G");
      expect(refund.form.get("amount")).toBe("2375");
      await expectError(await call("POST", "/v1/cancel", { key, body: { choice: "offer" } }), 409, "offer_unavailable");
    } finally {
      m.restore();
    }
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).offer).toBe(false);
  });

  it("cond_17 cancelling inside the grace refunds the rest and ends the plan now", async () => {
    const key = await payer("leave@example.org", soon());
    const m = mockStripe(stripeReply);
    try {
      const r = (await (await call("POST", "/v1/cancel", { key, body: { choice: "cancel" } })).json()) as Json;
      expect(r.ended).toBe(true);
      const refund = m.seen.find((s) => s.path === "/v1/refunds")!;
      expect(refund.form.has("amount")).toBe(false);
    } finally {
      m.restore();
    }
    const row = (await entRow("leave@example.org"))!;
    expect(row.expires).toBeLessThanOrEqual(Math.floor(Date.now() / 1000));
  });

  it("cond_17 after the grace there is no offer and cancel waits for the period end", async () => {
    const key = await payer("late@example.org", 1);
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).offer).toBe(false);
    const m = mockStripe(stripeReply);
    try {
      await expectError(await call("POST", "/v1/cancel", { key, body: { choice: "offer" } }), 409, "offer_unavailable");
      const r = (await (await call("POST", "/v1/cancel", { key, body: { choice: "cancel" } })).json()) as Json;
      expect(r.ends).toBe(2000000000);
      expect(m.seen.some((s) => s.path === "/v1/refunds")).toBe(false);
      expect(m.seen.at(-1)!.form.get("cancel_at_period_end")).toBe("true");
    } finally {
      m.restore();
    }
  });
});

describe("COND-21 a conductor's rename and delete (signed changes)", () => {
  const H = (c: string) => c.repeat(64);
  const K = "k".repeat(43);
  const S = "s".repeat(86);
  const announce = (key: string, choirId: string, setId: string, body: Json) =>
    call("POST", `/v1/choirs/${choirId}/sets/${setId}/announce`, { key, body });
  const change = (key: string, choirId: string, setId: string, body: Json) =>
    call("POST", `/v1/choirs/${choirId}/sets/${setId}/change`, {
      key,
      body: { key: K, sig: S, choir: choirId, set: setId, name: "", ...body },
    });
  const list = async (key: string, choirId: string, q = "?changes=1") =>
    (await (await call("GET", `/v1/choirs/${choirId}/sets${q}`, { key })).json()) as Json[];

  it("cond_21 a rename keeps the bundle version and lists the signed change", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 10, blake3: H("a"), size: 5, endpoint: H("1") });
    expect((await change(c.key, ch.choir_id, "s", { op: "rename", name: "Julkonsert", version: 20 })).status).toBe(200);
    const [s] = await list(m.device_key, ch.choir_id);
    expect(s).toMatchObject({ set_id: "s", name: "Julkonsert", version: 10, blake3: H("a"), deleted: false, providers: [H("1")] });
    expect(s.change).toEqual({ key: K, choir: ch.choir_id, set: "s", version: 20, op: "rename", name: "Julkonsert", sig: S });
    // Older apps see the new name but no change fields.
    const [old] = await list(m.device_key, ch.choir_id, "");
    expect(old.name).toBe("Julkonsert");
    expect(old).not.toHaveProperty("change");
  });

  it("cond_21 a delete leaves a tombstone, drops providers and the hash, and old apps no longer see it", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 10, blake3: H("a"), size: 5, endpoint: H("1") });
    expect((await change(c.key, ch.choir_id, "s", { op: "delete", version: 30 })).status).toBe(200);
    const [s] = await list(m.device_key, ch.choir_id);
    expect(s).toMatchObject({ set_id: "s", deleted: true, blake3: "", providers: [] });
    expect(s.change).toMatchObject({ op: "delete", version: 30 });
    expect(await list(m.device_key, ch.choir_id, "")).toEqual([]);
    const peers = (await (await call("GET", `/v1/choirs/${ch.choir_id}/peers`, { key: m.device_key })).json()) as Json;
    expect(peers.hashes).toEqual([]);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM set_providers WHERE choir_id = ?").bind(ch.choir_id).first<Json>()).toMatchObject({ n: 0 });
    await expectError(await call("POST", `/v1/choirs/${ch.choir_id}/sets/s/have`, { key: m.device_key, body: { blake3: H("a"), endpoint: H("2") } }), 409, "stale");
    // Publishing the set again (newer) brings it back as a normal set.
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 30, blake3: H("b"), size: 5, endpoint: H("1") }), 409, "version_conflict");
    expect((await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 31, blake3: H("b"), size: 5, endpoint: H("1") })).status).toBe(200);
    const [back] = await list(m.device_key, ch.choir_id);
    expect(back).toMatchObject({ deleted: false, change: null, version: 31, blake3: H("b") });
  });

  it("cond_21 only the conductor changes a set, only newer, only about this set", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 10, blake3: H("a"), size: 5, endpoint: H("1") });
    await expectError(await change(m.device_key, ch.choir_id, "s", { op: "delete", version: 20 }), 403);
    await expectError(await change(c.key, ch.choir_id, "s", { op: "delete", version: 10 }), 409, "version_conflict");
    await expectError(await change(c.key, ch.choir_id, "s", { op: "burn", version: 20 }), 400, "bad_op");
    await expectError(await change(c.key, ch.choir_id, "s", { op: "rename", name: " ", version: 20 }), 400, "bad_name");
    await expectError(await change(c.key, ch.choir_id, "s", { op: "delete", version: 20, set: "other" }), 400, "bad_change");
    await expectError(await change(c.key, ch.choir_id, "s", { op: "delete", version: 20, sig: "" }), 400, "bad_change");
    await expectError(await change(c.key, ch.choir_id, "none", { op: "delete", version: 20 }), 404);
    expect((await change(c.key, ch.choir_id, "s", { op: "rename", name: "A", version: 20 })).status).toBe(200);
    // A change must also beat the last change, and a publish must beat both.
    await expectError(await change(c.key, ch.choir_id, "s", { op: "rename", name: "B", version: 15 }), 409, "version_conflict");
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "Jul", version: 20, blake3: H("b"), size: 5, endpoint: H("1") }), 409, "version_conflict");
  });
});

describe("COND-20 peer-to-peer sets (metadata only)", () => {
  const H = (c: string) => c.repeat(64);
  const announce = (key: string, choirId: string, setId: string, body: Json) =>
    call("POST", `/v1/choirs/${choirId}/sets/${setId}/announce`, { key, body });
  const have = (key: string, choirId: string, setId: string, body: Json) =>
    call("POST", `/v1/choirs/${choirId}/sets/${setId}/have`, { key, body });

  it("cond_20 announce lists the hash and the conductor's device; no bytes are stored", async () => {
    const { c, ch, m } = await setup();
    const res = await announce(c.key, ch.choir_id, "spring", { name: "Vårkonsert", version: 5, blake3: H("a"), size: 1234, endpoint: H("1") });
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ set_id: "spring", version: 5, blake3: H("a"), size: 1234 });
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: m.device_key })).json()) as Json[];
    expect(list[0]).toMatchObject({ set_id: "spring", name: "Vårkonsert", version: 5, blake3: H("a"), size: 1234, sha256: "", providers: [H("1")] });
    expect(await env.BUNDLES_KV!.get(`choirs/${ch.choir_id}/sets/spring.cantorset`)).toBeNull();
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets/spring`, { key: m.device_key }), 404);
  });

  it("cond_20 a member that has the set becomes a provider; a new version resets the list", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 1, blake3: H("a"), size: 10, endpoint: H("1") });
    expect((await have(m.device_key, ch.choir_id, "s", { blake3: H("a"), endpoint: H("2") })).status).toBe(200);
    let list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: m.device_key })).json()) as Json[];
    expect(list[0].providers.sort()).toEqual([H("1"), H("2")]);
    await expectError(await have(m.device_key, ch.choir_id, "s", { blake3: H("b"), endpoint: H("2") }), 409, "stale");
    await expectError(await have(m.device_key, ch.choir_id, "none", { blake3: H("a"), endpoint: H("2") }), 404);
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 2, blake3: H("b"), size: 11, endpoint: H("1") });
    list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: m.device_key })).json()) as Json[];
    expect(list[0]).toMatchObject({ version: 2, blake3: H("b"), providers: [H("1")] });
  });

  it("cond_20 announce replaces an uploaded copy and checks its input", async () => {
    const { c, ch, m } = await setup();
    expect((await publish(c.key, ch.choir_id, "s", bundle(), 1)).status).toBe(200);
    expect((await announce(c.key, ch.choir_id, "s", { name: "S", version: 2, blake3: H("c"), size: 5, endpoint: H("1") })).status).toBe(200);
    await expectError(await call("GET", `/v1/choirs/${ch.choir_id}/sets/s`, { key: m.device_key }), 404);
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "S", version: 2, blake3: H("d"), size: 5, endpoint: H("1") }), 409, "version_conflict");
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "S", version: 3, blake3: "xyz", size: 5, endpoint: H("1") }), 400, "bad_blake3");
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "S", version: 3, blake3: H("d"), size: 5, endpoint: "nope" }), 400, "bad_endpoint");
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "S", version: 0, blake3: H("d"), size: 5, endpoint: H("1") }), 400, "bad_version");
    await expectError(await announce(c.key, ch.choir_id, "s", { name: "S", version: 3, blake3: H("d"), size: 0, endpoint: H("1") }), 400, "bad_size");
    await expectError(await announce(m.device_key, ch.choir_id, "s", { name: "S", version: 3, blake3: H("d"), size: 5, endpoint: H("1") }), 403);
    expect((await call("DELETE", `/v1/choirs/${ch.choir_id}/sets/s`, { key: c.key })).status).toBe(200);
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM set_providers WHERE choir_id = ?").bind(ch.choir_id).first<Json>()).toMatchObject({ n: 0 });
  });

  const pushToken = (key: string, choirId: string, body: Json) => call("POST", `/v1/choirs/${choirId}/push`, { key, body });
  const want = (key: string, choirId: string, setId: string, body: Json) =>
    call("POST", `/v1/choirs/${choirId}/sets/${setId}/want`, { key, body });

  /** Captures pushes to APNs and FCM (and the FCM OAuth exchange). */
  function mockPush(apnsStatus = 200, fcmStatus = 200) {
    const seen: { host: string; path: string; headers: Headers; body: string }[] = [];
    const real = globalThis.fetch;
    const spy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
      const u = new URL(input instanceof Request ? input.url : String(input));
      if (u.host === "oauth2.googleapis.com")
        return new Response(JSON.stringify({ access_token: "ya29.test", expires_in: 3600 }), { headers: { "content-type": "application/json" } });
      if (!["api.push.apple.com", "api.sandbox.push.apple.com", "fcm.googleapis.com"].includes(u.host)) return real(input as RequestInfo, init);
      seen.push({ host: u.host, path: u.pathname, headers: new Headers(init?.headers), body: String(init?.body ?? "") });
      const status = u.host === "fcm.googleapis.com" ? fcmStatus : apnsStatus;
      return new Response(status === 200 ? "{}" : JSON.stringify({ reason: "BadDeviceToken", error: { status: "NOT_FOUND" } }), { status });
    });
    return { seen, restore: () => spy.mockRestore() };
  }

  it("cond_20 want wakes the other providers by push with ids only, at most every 30 s", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 1, blake3: H("a"), size: 10, endpoint: H("1") });
    await have(m.device_key, ch.choir_id, "s", { blake3: H("a"), endpoint: H("2") });
    expect((await pushToken(c.key, ch.choir_id, { endpoint: H("1"), platform: "fcm", token: "fcm-tok" })).status).toBe(200);
    expect((await pushToken(m.device_key, ch.choir_id, { endpoint: H("2"), platform: "apns", token: "ab".repeat(32) })).status).toBe(200);
    const p = mockPush();
    try {
      // A third device (the member's other phone) wants the set: both are woken.
      const r = await want(m.device_key, ch.choir_id, "s", { endpoint: H("3") });
      expect(r.status).toBe(200);
      expect(await r.json()).toEqual({ woken: 2 });
      const apns = p.seen.find((s) => s.host === "api.push.apple.com")!;
      expect(apns.path).toBe(`/3/device/${"ab".repeat(32)}`);
      expect(apns.headers.get("apns-push-type")).toBe("background");
      expect(apns.headers.get("apns-topic")).toBe("se.nikielhard.choirbird");
      expect(apns.headers.get("authorization")).toMatch(/^bearer [\w-]+\.[\w-]+\.[\w-]+$/);
      expect(JSON.parse(apns.body)).toEqual({ aps: { "content-available": 1 }, wake: { choir: ch.choir_id, set: "s" } });
      const fcm = p.seen.find((s) => s.host === "fcm.googleapis.com")!;
      expect(fcm.path).toBe("/v1/projects/choirbird-test/messages:send");
      expect(fcm.headers.get("authorization")).toBe("Bearer ya29.test");
      expect(JSON.parse(fcm.body).message).toMatchObject({ token: "fcm-tok", data: { type: "wake", choir: ch.choir_id, set: "s" }, android: { priority: "high" } });
      // No score content anywhere in a push.
      for (const s of p.seen) expect(s.body).not.toMatch(/blake3|\.cantorset|score/i);
      // Asked again at once: nobody is woken twice within 30 s.
      expect(await (await want(m.device_key, ch.choir_id, "s", { endpoint: H("3") })).json()).toEqual({ woken: 0 });
      // The asking device is never woken for itself.
      await env.DB.prepare("UPDATE push_tokens SET woken = 0").run();
      expect(await (await want(c.key, ch.choir_id, "s", { endpoint: H("1") })).json()).toEqual({ woken: 1 });
    } finally {
      p.restore();
    }
  });

  it("cond_20 a dead push token is forgotten; tokens check their input and membership", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 1, blake3: H("a"), size: 10, endpoint: H("1") });
    await pushToken(c.key, ch.choir_id, { endpoint: H("1"), platform: "apns-sandbox", token: "cd".repeat(32) });
    const p = mockPush(410);
    try {
      expect(await (await want(m.device_key, ch.choir_id, "s", { endpoint: H("2") })).json()).toEqual({ woken: 0 });
      expect(p.seen[0].host).toBe("api.sandbox.push.apple.com");
    } finally {
      p.restore();
    }
    expect(await env.DB.prepare("SELECT COUNT(*) AS n FROM push_tokens WHERE choir_id = ?").bind(ch.choir_id).first<Json>()).toMatchObject({ n: 0 });
    await expectError(await pushToken(m.device_key, ch.choir_id, { endpoint: H("2"), platform: "sms", token: "x" }), 400, "bad_platform");
    await expectError(await pushToken(m.device_key, ch.choir_id, { endpoint: H("2"), platform: "fcm", token: "" }), 400, "bad_token");
    await expectError(await pushToken(m.device_key, ch.choir_id, { endpoint: "x", platform: "fcm", token: "t" }), 400, "bad_endpoint");
    const other = await choir(c.key, "Annan kör");
    await expectError(await pushToken(m.device_key, other.choir_id, { endpoint: H("2"), platform: "fcm", token: "t" }), 403);
    await expectError(await want(m.device_key, ch.choir_id, "none", { endpoint: H("2") }), 404);
    // Leaving with DELETE removes the token.
    expect((await call("DELETE", `/v1/choirs/${ch.choir_id}/push`, { key: m.device_key, body: { endpoint: H("2") } })).status).toBe(200);
  });

  const peers = async (key: string, choirId: string) => (await (await call("GET", `/v1/choirs/${choirId}/peers`, { key })).json()) as Json;
  const endpoint = (key: string, choirId: string, ep: string) => call("POST", `/v1/choirs/${choirId}/endpoint`, { key, body: { endpoint: ep } });

  it("cond_20 peers lists the choir's devices and current set hashes; a removed member drops out", async () => {
    const { c, ch, m } = await setup();
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 1, blake3: H("a"), size: 10, endpoint: H("1") });
    expect((await endpoint(m.device_key, ch.choir_id, H("2"))).status).toBe(200);
    // have and push register the device too.
    const m2 = (await (await join(await invite(c.key, ch.choir_id), "blue river stone")).json()) as Json;
    expect((await have(m2.device_key, ch.choir_id, "s", { blake3: H("a"), endpoint: H("3") })).status).toBe(200);
    let p = await peers(m.device_key, ch.choir_id);
    expect(p.endpoints.sort()).toEqual([H("1"), H("2"), H("3")]);
    expect(p.hashes).toEqual([H("a")]);
    // A new version replaces the hash.
    await announce(c.key, ch.choir_id, "s", { name: "S", version: 2, blake3: H("b"), size: 10, endpoint: H("1") });
    expect((await peers(c.key, ch.choir_id)).hashes).toEqual([H("b")]);
    // The conductor removes a member: its device is no longer a peer and
    // no longer listed as a provider.
    expect((await call("DELETE", `/v1/choirs/${ch.choir_id}/members/${m2.member_id}`, { key: c.key })).status).toBe(200);
    p = await peers(c.key, ch.choir_id);
    expect(p.endpoints.sort()).toEqual([H("1"), H("2")]);
    const list = (await (await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: c.key })).json()) as Json[];
    expect(list[0].providers).toEqual([H("1")]);
    // Other choirs and strangers see nothing.
    const other = await choir(c.key, "Annan kör");
    await expectError(await call("GET", `/v1/choirs/${other.choir_id}/peers`, { key: m.device_key }), 403);
    await expectError(await endpoint(m.device_key, ch.choir_id, "nope"), 400, "bad_endpoint");
  });
});

// COND-19: a signing key or rehearsal secret that reached a shared folder
// is replaced without members joining again: the clearinghouse is the
// directory of the conductor's device keys (members trust exactly the
// keys it lists), so a Mac swaps its key and members follow.
describe("COND-19 replacing a leaked key or secret", () => {
  async function keyPair() {
    const kp = (await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"])) as CryptoKeyPair;
    const pub = b64url(new Uint8Array((await crypto.subtle.exportKey("raw", kp.publicKey)) as ArrayBuffer));
    const sign = async (msg: string) =>
      b64url(new Uint8Array(await crypto.subtle.sign("Ed25519", kp.privateKey, new TextEncoder().encode(msg))));
    return { pub, sign };
  }
  const rotateMsg = (deviceId: string, pub: string) => `choirbird-key-rotate\n${deviceId}\n${pub}`;

  it("cond_19 a Mac replaces its signing key and members trust only the new one", async () => {
    const { c, ch, m } = await setup();
    const deviceId = (c as unknown as { device_id: string }).device_id;
    const k = await keyPair();
    const res = await call("POST", "/v1/devices/key", { key: c.key, body: { public_key: k.pub, signature: await k.sign(rotateMsg(deviceId, k.pub)) } });
    expect(res.status).toBe(200);
    expect(((await res.json()) as Json).keys).toEqual([k.pub]);
    const keys = await call("GET", `/v1/choirs/${ch.choir_id}/keys`, { key: m.device_key });
    expect(((await keys.json()) as Json).keys).toEqual([k.pub]);
    // New members learn the new key when they join.
    const row = await env.DB.prepare("SELECT public_key FROM conductors WHERE id = ?").bind(c.conductor_id).first<{ public_key: string }>();
    expect(row!.public_key).toBe(k.pub);
  });

  it("cond_19 a key swap needs proof of the new key and a conductor's device", async () => {
    const { c, m } = await setup();
    const deviceId = (c as unknown as { device_id: string }).device_id;
    const k = await keyPair();
    const other = await keyPair();
    // Signed by another key than the one offered.
    await expectError(
      await call("POST", "/v1/devices/key", { key: c.key, body: { public_key: k.pub, signature: await other.sign(rotateMsg(deviceId, k.pub)) } }),
      400,
      "bad_signature",
    );
    // Signed for another device.
    await expectError(
      await call("POST", "/v1/devices/key", { key: c.key, body: { public_key: k.pub, signature: await k.sign(rotateMsg("dev_other", k.pub)) } }),
      400,
      "bad_signature",
    );
    await expectError(await call("POST", "/v1/devices/key", { key: c.key, body: { public_key: "short", signature: "x" } }), 400, "bad_field");
    await expectError(
      await call("POST", "/v1/devices/key", { key: m.device_key, body: { public_key: k.pub, signature: await k.sign(rotateMsg(deviceId, k.pub)) } }),
      403,
    );
    await expectError(await call("POST", "/v1/devices/key", { body: { public_key: k.pub, signature: "x" } }), 401);
  });

  it("cond_19 a choir gets a new rehearsal secret", async () => {
    const { c, ch, m } = await setup();
    const res = await call("POST", `/v1/choirs/${ch.choir_id}/rehearsal-secret`, { key: c.key });
    expect(res.status).toBe(200);
    const fresh = ((await res.json()) as Json).rehearsal_secret as string;
    expect(fresh).toMatch(/^[A-Z2-7]{16,}$/);
    expect(fresh).not.toBe(ch.rehearsal_secret);
    const list = (await (await call("GET", "/v1/choirs", { key: c.key })).json()) as Json[];
    expect(list.find((x) => x.choir_id === ch.choir_id)!.rehearsal_secret).toBe(fresh);
    await expectError(await call("POST", `/v1/choirs/${ch.choir_id}/rehearsal-secret`, { key: m.device_key }), 403);
    const stranger = await register("Bertil");
    await expectError(await call("POST", `/v1/choirs/${ch.choir_id}/rehearsal-secret`, { key: stranger.key }), 403);
  });
});

// COND-16: the sign-in mail goes through Resend when its key is set, and
// through Cloudflare Email when Resend is missing or refuses.
describe("COND-16 mail through Resend", () => {
  const m = { to: "a@example.org", subject: "S", text: "T", html: "<p>H</p>" };

  it("cond_16_mail_goes_through_resend_with_the_key_and_sender", async () => {
    const { sendMail } = await import("../src/mail");
    const seen: { url: string; init: RequestInit }[] = [];
    const fetcher = (async (url: string, init: RequestInit) => {
      seen.push({ url, init });
      return new Response('{"id":"x"}', { status: 200 });
    }) as unknown as typeof fetch;
    const cf = { send: vi.fn(async () => ({})) };
    expect(await sendMail({ RESEND_API_KEY: "re_test", EMAIL: cf }, m, fetcher)).toBe(true);
    expect(seen.length).toBe(1);
    expect(seen[0].url).toBe("https://api.resend.com/emails");
    expect((seen[0].init.headers as Record<string, string>).authorization).toBe("Bearer re_test");
    const body = JSON.parse(String(seen[0].init.body));
    expect(body).toEqual({ from: "ConductorBird <no-reply@nikielhard.se>", to: ["a@example.org"], subject: "S", text: "T", html: "<p>H</p>" });
    expect(cf.send).not.toHaveBeenCalled();
  });

  it("cond_16_mail_falls_back_to_cloudflare_when_resend_refuses_or_is_missing", async () => {
    const { sendMail } = await import("../src/mail");
    const refuse = (async () => new Response('{"message":"no"}', { status: 403 })) as unknown as typeof fetch;
    const cf = { send: vi.fn(async () => ({})) };
    expect(await sendMail({ RESEND_API_KEY: "re_test", EMAIL: cf }, m, refuse)).toBe(true);
    expect(cf.send).toHaveBeenCalledTimes(1);
    const never = vi.fn() as unknown as typeof fetch;
    expect(await sendMail({ EMAIL: cf }, m, never)).toBe(true);
    expect(never).not.toHaveBeenCalled();
    expect(cf.send).toHaveBeenCalledTimes(2);
    expect(await sendMail({}, m, refuse)).toBe(false);
  });
});

// COND-25: ConductorBird for Mac asks for the newest release. Releases are
// rows the release script (tools/release_mac.sh) writes with cf.
describe("COND-25 Mac updates", () => {
  const add = (version: string, arch = "aarch64", url = `https://nikielhard.se/downloads/conductorbird/ConductorBird_${version}_${arch}.app.tar.gz`) =>
    env.DB.prepare(
      "INSERT INTO releases (app, target, arch, version, major, minor, patch, url, signature, notes_en, notes_sv, pub_date) VALUES ('conductorbird', 'darwin', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
      .bind(arch, version, ...version.split(".").map(Number), url, `sig-${version}`, `Fixes in ${version}`, `Rättningar i ${version}`, "2026-12-14T10:00:00Z")
      .run();
  const ask = (arch: string, version: string, lang = "") =>
    call("GET", `/v1/update/conductorbird/darwin/${arch}/${version}${lang ? `?lang=${lang}` : ""}`);

  it("cond_25 nothing newer answers 204, a newer release its version, url, signature and notes", async () => {
    expect((await ask("aarch64", "0.1.5")).status).toBe(204);
    await add("0.1.9");
    await add("0.1.10");
    expect((await ask("aarch64", "0.1.10")).status).toBe(204);
    expect((await ask("aarch64", "0.1.11")).status).toBe(204);
    const res = await ask("aarch64", "0.1.9");
    expect(res.status).toBe(200);
    expect(res.headers.get("cache-control")).toBe("no-store");
    const j = (await res.json()) as Json;
    // 0.1.10 is newer than 0.1.9: numbers, not text.
    expect(j).toEqual({
      version: "0.1.10",
      notes: "Fixes in 0.1.10",
      pub_date: "2026-12-14T10:00:00Z",
      url: "https://nikielhard.se/downloads/conductorbird/ConductorBird_0.1.10_aarch64.app.tar.gz",
      signature: "sig-0.1.10",
    });
    expect(((await (await ask("aarch64", "0.1.2", "sv")).json()) as Json).notes).toBe("Rättningar i 0.1.10");
  });

  it("cond_25 a universal release serves both arches; another arch's release does not", async () => {
    await add("0.2.0", "x86_64");
    expect((await ask("aarch64", "0.1.10")).status).toBe(204);
    expect(((await (await ask("x86_64", "0.1.10")).json()) as Json).version).toBe("0.2.0");
    await add("0.3.0", "universal");
    expect(((await (await ask("aarch64", "0.1.10")).json()) as Json).version).toBe("0.3.0");
    expect(((await (await ask("x86_64", "0.2.0")).json()) as Json).version).toBe("0.3.0");
  });

  it("cond_25 a release not on https://nikielhard.se is never offered", async () => {
    await add("0.9.0", "aarch64", "https://evil.example/ConductorBird.app.tar.gz");
    await add("0.9.1", "aarch64", "http://nikielhard.se/downloads/x.tar.gz");
    await add("0.9.2", "aarch64", "https://nikielhard.se.evil.example/x.tar.gz");
    expect(((await (await ask("aarch64", "0.1.0")).json()) as Json).version).toBe("0.3.0");
  });

  it("desk_01 ChoirBird for Mac gets its own releases, never ConductorBird's", async () => {
    await add("1.3.0");
    expect((await call("GET", "/v1/update/choirbird/darwin/aarch64/1.2.7")).status).toBe(204);
    await env.DB.prepare(
      "INSERT INTO releases (app, target, arch, version, major, minor, patch, url, signature, notes_en, notes_sv, pub_date) VALUES ('choirbird', 'darwin', 'aarch64', '1.2.8', 1, 2, 8, 'https://nikielhard.se/downloads/choirbird/ChoirBird_1.2.8_aarch64.app.tar.gz', 'sig-c', 'n', 'n', '2026-12-15T10:00:00Z')",
    ).run();
    const j = (await (await call("GET", "/v1/update/choirbird/darwin/aarch64/1.2.7")).json()) as Json;
    expect(j.version).toBe("1.2.8");
    expect(j.url).toBe("https://nikielhard.se/downloads/choirbird/ChoirBird_1.2.8_aarch64.app.tar.gz");
    expect(((await (await ask("aarch64", "1.2.7")).json()) as Json).version).toBe("1.3.0");
  });

  it("cond_25 unknown app, target, arch or version is 400", async () => {
    await expectError(await call("GET", "/v1/update/bandbird/darwin/aarch64/0.1.0"), 400, "bad_field");
    await expectError(await call("GET", "/v1/update/conductorbird/windows/x86_64/0.1.0"), 400, "bad_field");
    await expectError(await call("GET", "/v1/update/conductorbird/darwin/arm/0.1.0"), 400, "bad_field");
    await expectError(await call("GET", "/v1/update/conductorbird/darwin/aarch64/1.0"), 400, "bad_field");
    await expectError(await call("GET", "/v1/update/conductorbird/darwin/aarch64/1.0.0-beta"), 400, "bad_field");
  });
});
