// Clearinghouse API tests (docs/conductorbird.md). Named by PRD requirement: COND-04, COND-05, COND-06, COND-08.
import { SELF } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { describe, expect, it } from "vitest";
import { bundleStore, KV_LIMIT } from "../src/store";
import { b64url, base32Decode, hotp, sha256Hex, totp, verifyTotp } from "../src/crypto";
import { checkoutUrl, signatureOk } from "../src/lemon";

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
    const row = await env.DB.prepare("SELECT key_hash FROM conductors WHERE id = ?").bind(c.conductor_id).first<Json>();
    expect(row!.key_hash).toBe(await sha256Hex(c.key));
  });

  it("cond_04 wrong or missing registration code gets 401", async () => {
    const body = { name: "X", email: "x@example.org", public_key: PUBKEY };
    await expectError(await call("POST", "/v1/conductors", { body: { ...body, registration_code: "nope" } }), 401);
    // No code: a new email gets its trial (COND-14), so a wrong code is the only 401.
    expect((await call("POST", "/v1/conductors", { body })).status).toBe(201);
  });

  it("cond_09 the owner's email connects without a code, once, and its plan never ends", async () => {
    const body = { name: "Hans", email: "Hans.Hard@gmail.com", public_key: PUBKEY };
    const res = await call("POST", "/v1/conductors", { body });
    expect(res.status).toBe(201);
    const { key } = (await res.json()) as { key: string };
    expect((await call("POST", "/v1/choirs", { key, body: { name: "Kör" } })).status).toBe(201);
    // The plan made one account.
    await expectError(await call("POST", "/v1/conductors", { body }), 409, "plan_used");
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
    const body = { name: "B", email: "buyer@example.org", public_key: PUBKEY };
    expect((await call("POST", "/v1/conductors", { body })).status).toBe(201);
    await expectError(await call("POST", "/v1/conductors", { body }), 409);
  });

  it("cond_09 a purchase never shortens the owner's free plan; an expired plan does not connect", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const r = await call("POST", "/v1/purchases", {
      body: { email: "hans.hard@gmail.com", product: "conductor_year", receipt: "simulated" },
    });
    expect(r.status).toBe(201);
    expect(((await r.json()) as { expires: number | null }).expires).toBeNull();
    await env.DB.prepare(
      "INSERT INTO entitlements (email, plan, source, expires, conductor_id, created) VALUES ('old@example.org', 'conductor', 'simulated', 1, NULL, 1)",
    ).run();
    await expectError(
      await call("POST", "/v1/conductors", { body: { name: "O", email: "old@example.org", public_key: PUBKEY } }),
      402,
      "plan_expired",
    );
  });

  it("cond_09 a conductor sees its plan: from the email's plan, or none when connected by code", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const res = await call("POST", "/v1/conductors", {
      body: { name: "Hans", email: "hans.hard@gmail.com", public_key: PUBKEY },
    });
    const { key } = (await res.json()) as { key: string };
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
    expect(list).toEqual([{ choir_id: ch.choir_id, name: "Motettkören", code_step: 30 }]);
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
    expect(await bundleStore(env).get(`choirs/${ch.choir_id}/sets/s1.cantorset`)).toBeNull();
    // The member's key no longer works; the list is empty; a second delete is 404.
    await expectError(await call("GET", "/v1/me", { key: m.device_key }), 401);
    expect(await (await call("GET", "/v1/choirs", { key: c.key })).json()).toEqual([]);
    await expectError(await call("DELETE", `/v1/choirs/${ch.choir_id}`, { key: c.key }), 404);
  });
});

// COND-14: 90-day trial, Lemon Squeezy subscriptions and checkout links.
async function lsSign(raw: string, secret = "test-ls-secret") {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(raw)));
  return [...mac].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function lsEvent(event: string, email: string, attrs: Json, id = "sub_1", custom = true) {
  return {
    meta: { event_name: event, ...(custom ? { custom_data: { email } } : {}) },
    data: {
      type: event === "subscription_payment_success" ? "subscription-invoices" : "subscriptions",
      id,
      attributes: {
        user_email: custom ? "billing@other.example" : email,
        variant_id: 111,
        variant_name: "Monthly",
        urls: { customer_portal: "https://choirbird.lemonsqueezy.com/billing?x=1" },
        ...attrs,
      },
    },
  };
}

async function hook(body: unknown, sig?: string) {
  const raw = JSON.stringify(body);
  return call("POST", "/v1/lemonsqueezy/webhook", {
    raw,
    headers: { "content-type": "application/json", "x-signature": sig ?? (await lsSign(raw)) },
  });
}

const entRow = (email: string) =>
  env.DB.prepare("SELECT source, expires, ls_subscription, ls_status, period, portal_url, conductor_id FROM entitlements WHERE email = ?")
    .bind(email)
    .first<Json>();

const iso = (s: number) => new Date(s * 1000).toISOString();

describe("COND-14 trial and Lemon Squeezy plans", () => {
  it("cond_14 a new email gets one 90-day trial, never a second", async () => {
    const body = { name: "T", email: "Trial@Example.org", public_key: PUBKEY };
    const res = await call("POST", "/v1/conductors", { body });
    expect(res.status).toBe(201);
    const { key } = (await res.json()) as Json;
    const plan = (await (await call("GET", "/v1/plan", { key })).json()) as Json;
    expect(plan.source).toBe("trial");
    const days = (plan.expires - Date.now() / 1000) / 86400;
    expect(days).toBeGreaterThan(89.9);
    expect(days).toBeLessThanOrEqual(90);
    expect(plan.simulation).toBe(false);
    // Used: no second trial on another install.
    await expectError(await call("POST", "/v1/conductors", { body }), 409, "plan_used");
    // Ended and released: still no new trial.
    await env.DB.prepare("UPDATE entitlements SET expires = 1, conductor_id = NULL WHERE email = 'trial@example.org'").run();
    await expectError(await call("POST", "/v1/conductors", { body }), 402, "plan_expired");
    expect((await entRow("trial@example.org"))!.expires).toBe(1);
  });

  it("cond_14 the owner's free plan gets no trial and no webhook changes it", async () => {
    await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE email = 'hans.hard@gmail.com'").run();
    const res = await call("POST", "/v1/conductors", { body: { name: "H", email: "hans.hard@gmail.com", public_key: PUBKEY } });
    expect(res.status).toBe(201);
    const { key } = (await res.json()) as Json;
    expect(((await (await call("GET", "/v1/plan", { key })).json()) as Json).simulation).toBe(true);
    for (const ev of ["subscription_created", "subscription_expired"]) {
      const r = await hook(lsEvent(ev, "hans.hard@gmail.com", { status: ev === "subscription_expired" ? "expired" : "active", renews_at: iso(1) }));
      expect(r.status).toBe(200);
    }
    expect(await entRow("hans.hard@gmail.com")).toMatchObject({ source: "owner_free", expires: null, ls_subscription: null });
  });

  it("cond_14 the webhook needs a good X-Signature", async () => {
    const ev = lsEvent("subscription_created", "sig@example.org", { status: "active", renews_at: iso(2_000_000_000) });
    await expectError(await hook(ev, "00".repeat(32)), 401, "bad_signature");
    await expectError(await hook(ev, await lsSign(JSON.stringify(ev), "wrong-secret")), 401, "bad_signature");
    await expectError(await call("POST", "/v1/lemonsqueezy/webhook", { raw: JSON.stringify(ev) }), 401, "bad_signature");
    expect(await entRow("sig@example.org")).toBeNull();
    expect((await hook(ev)).status).toBe(200);
    expect((await entRow("sig@example.org"))!.source).toBe("lemonsqueezy");
  });

  it("cond_14 created, updated, cancelled and expired set the plan; repeats change nothing", async () => {
    const email = "sub@example.org";
    const renew = Math.floor(Date.now() / 1000) + 30 * 86400;
    const created = lsEvent("subscription_created", email, { status: "active", renews_at: iso(renew) });
    expect((await hook(created)).status).toBe(200);
    const a = await entRow(email);
    expect(a).toMatchObject({ source: "lemonsqueezy", ls_subscription: "sub_1", ls_status: "active", period: "monthly", conductor_id: null });
    expect(a!.expires).toBe(renew + 2 * 86400);
    expect(a!.portal_url).toBe("https://choirbird.lemonsqueezy.com/billing?x=1");
    // Idempotent.
    expect((await hook(created)).status).toBe(200);
    expect(await entRow(email)).toEqual(a);
    // The plan connects without a code.
    const res = await call("POST", "/v1/conductors", { body: { name: "S", email, public_key: PUBKEY } });
    expect(res.status).toBe(201);
    const { key } = (await res.json()) as Json;
    // Updated to yearly.
    const year = renew + 365 * 86400;
    await hook(lsEvent("subscription_updated", email, { status: "active", renews_at: iso(year), variant_id: 222, variant_name: "Yearly" }));
    expect(await entRow(email)).toMatchObject({ period: "yearly", expires: year + 2 * 86400 });
    const mine = (await (await call("GET", "/v1/plan", { key })).json()) as Json;
    expect(mine).toMatchObject({ source: "lemonsqueezy", period: "yearly", status: "active" });
    // Cancelled: runs to ends_at.
    const ends = renew + 10 * 86400;
    await hook(lsEvent("subscription_cancelled", email, { status: "cancelled", renews_at: iso(year), ends_at: iso(ends) }));
    expect(await entRow(email)).toMatchObject({ ls_status: "cancelled", expires: ends });
    // Resumed.
    await hook(lsEvent("subscription_resumed", email, { status: "active", renews_at: iso(year), ends_at: null }));
    expect((await entRow(email))!.expires).toBe(year + 2 * 86400);
    // A late "expired" of an older subscription does not end this one.
    await hook(lsEvent("subscription_expired", email, { status: "expired", ends_at: iso(1) }, "sub_old"));
    expect(await entRow(email)).toMatchObject({ ls_subscription: "sub_1", ls_status: "active" });
    // Expired: now.
    const before = Math.floor(Date.now() / 1000);
    await hook(lsEvent("subscription_expired", email, { status: "expired", ends_at: iso(ends) }));
    const e = await entRow(email);
    expect(e!.ls_status).toBe("expired");
    expect(e!.expires).toBeGreaterThanOrEqual(before);
    expect(e!.expires).toBeLessThanOrEqual(before + 5);
  });

  it("cond_14 a trial becomes a subscription; payment success keeps it running; the customer email is used without custom data", async () => {
    const email = "trial2@example.org";
    const res = await call("POST", "/v1/conductors", { body: { name: "T2", email, public_key: PUBKEY } });
    const { conductor_id } = (await res.json()) as Json;
    const renew = Math.floor(Date.now() / 1000) + 31 * 86400;
    await hook(lsEvent("subscription_created", email, { status: "active", renews_at: iso(renew) }, "sub_9", false));
    expect(await entRow(email)).toMatchObject({ source: "lemonsqueezy", conductor_id, ls_subscription: "sub_9" });
    await env.DB.prepare("UPDATE entitlements SET expires = 5 WHERE email = ?").bind(email).run();
    const paid = lsEvent("subscription_payment_success", email, { subscription_id: 9, status: "paid" }, "inv_1");
    expect((await hook(paid)).status).toBe(200);
    expect((await entRow(email))!.expires).toBeGreaterThan(Date.now() / 1000 + 30 * 86400);
  });

  it("cond_14 unknown events are acknowledged and ignored", async () => {
    const r = await hook(lsEvent("license_key_created", "x14@example.org", {}));
    expect(r.status).toBe(200);
    expect(((await r.json()) as Json).ignored).toBe("license_key_created");
    expect(await entRow("x14@example.org")).toBeNull();
  });

  it("cond_14 checkout returns the hosted Lemon Squeezy URL with the email", async () => {
    const r = await call("GET", "/v1/checkout?plan=yearly&email=Anna%2Bkor%40Example.org");
    expect(r.status).toBe(200);
    const u = new URL(((await r.json()) as Json).url);
    expect(u.origin + u.pathname).toBe("https://choirbird.lemonsqueezy.com/checkout/buy/222");
    expect(u.searchParams.get("checkout[email]")).toBe("anna+kor@example.org");
    expect(u.searchParams.get("checkout[custom][email]")).toBe("anna+kor@example.org");
    const m = (await (await call("GET", "/v1/checkout?plan=monthly&email=a%40b.se")).json()) as Json;
    expect(m.url).toContain("/checkout/buy/111?");
    await expectError(await call("GET", "/v1/checkout?plan=weekly&email=a%40b.se"), 400);
    await expectError(await call("GET", "/v1/checkout?plan=monthly&email=nope"), 400);
  });

  it("cond_14 checkout is not_configured without the store and variant vars", async () => {
    expect(checkoutUrl({}, "monthly", "a@b.se")).toBeNull();
    expect(checkoutUrl({ LEMONSQUEEZY_STORE: "choirbird", LEMONSQUEEZY_VARIANT_MONTHLY: "1" }, "yearly", "a@b.se")).toBeNull();
    expect(checkoutUrl({ LEMONSQUEEZY_STORE: "evil.com/x", LEMONSQUEEZY_VARIANT_MONTHLY: "1" }, "monthly", "a@b.se")).toBeNull();
    expect(await signatureOk(undefined, new Uint8Array([1]), "ab")).toBe(false);
  });

  it("cond_14 an ended plan cannot publish or invite; members still read; owner and code accounts are exempt", async () => {
    const email = "ended@example.org";
    const res = await call("POST", "/v1/conductors", { body: { name: "E", email, public_key: PUBKEY } });
    const { key } = (await res.json()) as Json;
    const ch = await choir(key);
    const inv = await invite(key, ch.choir_id);
    const joined = await join(inv, "blue river stone");
    expect(joined.status).toBe(200);
    const member = (await joined.json()) as Json;
    expect((await publish(key, ch.choir_id, "s1", bundle(), 1)).status).toBe(200);
    // The trial ends.
    await env.DB.prepare("UPDATE entitlements SET expires = ? WHERE email = ?").bind(Math.floor(Date.now() / 1000) - 1, email).run();
    await expectError(await publish(key, ch.choir_id, "s1", bundle(), 2), 402, "plan_ended");
    await expectError(
      await call("POST", `/v1/choirs/${ch.choir_id}/invites`, {
        key,
        body: { name: "Cilla", part: "Alt", email: "c@example.org", method: "password", password: "blue river stone" },
      }),
      402,
      "plan_ended",
    );
    // Members keep reading what was published.
    expect((await call("GET", `/v1/choirs/${ch.choir_id}/sets/s1`, { key: member.device_key })).status).toBe(200);
    expect((await call("GET", `/v1/choirs/${ch.choir_id}/sets`, { key: member.device_key })).status).toBe(200);
    // A Lemon Squeezy subscription brings publishing back.
    await hook(lsEvent("subscription_created", email, { status: "active", renews_at: iso(Math.floor(Date.now() / 1000) + 30 * 86400) }, "sub_e"));
    expect((await publish(key, ch.choir_id, "s1", bundle(), 2)).status).toBe(200);
    // Registration-code accounts have no plan and are not blocked.
    const coded = await register();
    const cc = await choir(coded.key);
    expect((await publish(coded.key, cc.choir_id, "s1", bundle(), 1)).status).toBe(200);
  });
});
