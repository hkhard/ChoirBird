// ChoirBird clearinghouse (docs/conductorbird.md, API v1). Plain fetch router over D1 and R2.
import {
  base32Decode,
  base32Encode,
  hashPassword,
  newId,
  newInviteCode,
  newToken,
  normalizeInviteCode,
  pbkdf2,
  randomBytes,
  sha256Hex,
  timingSafeEqual,
  verifyEd25519,
  verifyTotp,
} from "./crypto";
import {
  checkoutForm,
  configured,
  GRACE_DAYS,
  paidIntent,
  planChange,
  signatureOk,
  stripeDelete,
  stripeGet,
  stripePost,
  StripeError, type PlanChange, type StripeVars } from "./stripe";
import { checkoutPage, joinPage, passPage, signInPage } from "./page";
import { sendMail, signInMail, type MailEnv } from "./mail";
import { bundleStore, type BundleStore } from "./store";
import { PLATFORMS, sendWake, type Platform, type PushEnv } from "./push";

/** COND-15: STRIPE_SECRET_KEY and STRIPE_WEBHOOK_SECRET are Worker
 *  secrets; the price ids are vars (docs/stripe.md). */
export interface Env extends StripeVars, MailEnv, PushEnv {
  DB: D1Database;
  /** Bundles in R2 if the account has it, else in KV (src/store.ts). */
  BUNDLES?: R2Bucket;
  BUNDLES_KV?: KVNamespace;
  REGISTRATION_CODE: string;
  PUBLIC_URL: string;
  /** Emails (comma separated) whose purchases may be simulated with the
   *  receipt "simulated", until App Store / Play receipts are verified. */
  SIMULATED_PURCHASES?: string;
  /** Optional override of the 100 MB bundle limit (tests). */
  MAX_BUNDLE_BYTES?: string;
}

/** COND-16: sign-in links and codes live 15 minutes. */
const AUTH_TTL = 15 * 60;
/** COND-16: sign-in mails per email, and per IP, per hour. */
const AUTH_PER_HOUR = 5;
/** COND-16: signed-in Macs plus score admins per account. */
const SEATS = 3;
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const PUBKEY_RE = /^[A-Za-z0-9_-]{43}$/;

// Not exported: the Workers runtime refuses named exports from the main
// module that are not handlers (the dev server failed to start).
const INVITE_DAYS = 14;
const MAX_FAILURES = 5;
const MAX_BUNDLE_BYTES = 100 * 1024 * 1024;
/** COND-14: free trial for a new email, once. */
const TRIAL_DAYS = 90;

const ID_RE = /^[A-Za-z0-9_-]{1,64}$/;

class HttpError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
  ) {
    super(message);
  }
}

const fail = (status: number, code: string, message: string): never => {
  throw new HttpError(status, code, message);
};

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8" },
  });
}

function store(env: Env): BundleStore {
  return bundleStore(env) ?? fail(500, "no_storage", "The server has no bundle storage.");
}

/** COND-25 / DESK-01: the apps and Macs that update themselves. */
const UPDATE_APPS = ["conductorbird", "choirbird"];
const UPDATE_TARGETS = ["darwin"];
const UPDATE_ARCHES = ["aarch64", "x86_64"];
const VERSION_RE = /^(\d{1,6})\.(\d{1,6})\.(\d{1,9})$/;
/** Only builds kept on our own website are offered. */
const RELEASE_URL_PREFIX = "https://nikielhard.se/";

/** COND-25: the newest release for this Mac when it is newer than
 *  `current` (Tauri updater format), else 204. */
async function latestRelease(env: Env, app: string, target: string, arch: string, current: string, lang: string | null): Promise<Response> {
  if (!UPDATE_APPS.includes(app)) fail(400, "bad_field", "Unknown app.");
  if (!UPDATE_TARGETS.includes(target)) fail(400, "bad_field", "Unknown target.");
  if (!UPDATE_ARCHES.includes(arch)) fail(400, "bad_field", "Unknown arch.");
  const v = VERSION_RE.exec(current) ?? fail(400, "bad_field", "The version must be major.minor.patch.");
  const [maj, min, pat] = [Number(v[1]), Number(v[2]), Number(v[3])];
  const row = await env.DB.prepare(
    `SELECT version, url, signature, notes_en, notes_sv, pub_date FROM releases
     WHERE app = ? AND target = ? AND arch IN (?, 'universal')
       AND substr(url, 1, ?) = ?
       AND (major > ? OR (major = ? AND (minor > ? OR (minor = ? AND patch > ?))))
     ORDER BY major DESC, minor DESC, patch DESC LIMIT 1`,
  )
    .bind(app, target, arch, RELEASE_URL_PREFIX.length, RELEASE_URL_PREFIX, maj, maj, min, min, pat)
    .first<{ version: string; url: string; signature: string; notes_en: string; notes_sv: string; pub_date: string }>();
  if (!row) return new Response(null, { status: 204, headers: { "cache-control": "no-store" } });
  const notes = lang === "sv" && row.notes_sv ? row.notes_sv : row.notes_en;
  return new Response(
    JSON.stringify({ version: row.version, notes, pub_date: row.pub_date, url: row.url, signature: row.signature }),
    { headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" } },
  );
}

const now = () => Math.floor(Date.now() / 1000);

function checkId(v: string, what: string): string {
  if (!ID_RE.test(v)) fail(400, "bad_id", `Invalid ${what} id.`);
  return v;
}

/** COND-20: at most this many devices are listed per set. */
const MAX_PROVIDERS = 20;

/** A 64-character lower-case hex value (BLAKE3 hash, iroh endpoint id). */
function hex64(v: unknown, what: string): string {
  if (typeof v !== "string" || !/^[0-9a-f]{64}$/.test(v)) fail(400, `bad_${what}`, `${what} must be 64 hex characters.`);
  return v as string;
}

function provider(env: Env, choirId: string, setId: string, endpoint: string, blake3: string) {
  return env.DB.prepare(
    `INSERT INTO set_providers (choir_id, set_id, endpoint, blake3, updated) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT (choir_id, set_id, endpoint) DO UPDATE SET blake3 = excluded.blake3, updated = excluded.updated`,
  ).bind(choirId, setId, endpoint, blake3, now());
}

/** COND-20: this endpoint is the caller's device in the choir. */
function registerEndpoint(env: Env, choirId: string, who: Caller, endpoint: string) {
  const [kind, owner] = who.kind === "member" ? ["member", who.member.id] : ["device", who.conductor.device_id];
  return env.DB.prepare(
    `INSERT INTO choir_endpoints (choir_id, endpoint, kind, owner, updated) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT (choir_id, endpoint) DO UPDATE SET kind = excluded.kind, owner = excluded.owner, updated = excluded.updated`,
  ).bind(choirId, endpoint, kind, owner, now());
}

/** COND-20: endpoints whose owner still belongs to the choir. */
const VALID_ENDPOINT = `((e.kind = 'member' AND EXISTS (SELECT 1 FROM members m WHERE m.id = e.owner AND m.choir_id = e.choir_id AND m.revoked = 0))
  OR (e.kind = 'device' AND EXISTS (SELECT 1 FROM devices d JOIN choirs ch ON ch.conductor_id = d.conductor_id
      WHERE d.id = e.owner AND d.revoked = 0 AND ch.id = e.choir_id)))`;

async function readJson(req: Request): Promise<Record<string, unknown>> {
  let body: unknown;
  try {
    body = await req.json();
  } catch {
    return fail(400, "bad_json", "Body must be JSON.");
  }
  if (!body || typeof body !== "object" || Array.isArray(body)) fail(400, "bad_json", "Body must be a JSON object.");
  return body as Record<string, unknown>;
}

function str(body: Record<string, unknown>, key: string, max = 200, required = true): string {
  const v = body[key];
  if (v === undefined || v === null || v === "") {
    if (required) fail(400, "missing_field", `Field "${key}" is required.`);
    return "";
  }
  if (typeof v !== "string") return fail(400, "bad_field", `Field "${key}" must be a string.`);
  const t = v.trim();
  if (required && !t) fail(400, "missing_field", `Field "${key}" is required.`);
  if (t.length > max) fail(400, "bad_field", `Field "${key}" is too long.`);
  return t;
}

function bearer(req: Request): string {
  const h = req.headers.get("authorization") ?? "";
  const m = /^Bearer\s+([A-Za-z0-9_-]{20,100})$/.exec(h);
  if (!m) fail(401, "unauthorized", "Missing or malformed bearer key.");
  return m![1];
}

interface Conductor {
  id: string;
  name: string;
  public_key: string;
  /** COND-16: the calling device and who signed in on it. */
  device_id: string;
  device_email: string;
  owner_email: string;
}
interface Member {
  id: string;
  choir_id: string;
  name: string;
  part: string;
}
type Caller = { kind: "conductor"; conductor: Conductor } | { kind: "member"; member: Member };

async function caller(req: Request, env: Env): Promise<Caller> {
  const h = await sha256Hex(bearer(req));
  // COND-16: one key per device; a revoked device is unknown.
  const c = await env.DB.prepare(
    `SELECT c.id, c.name, c.public_key, d.id AS device_id, d.email AS device_email, lower(c.email) AS owner_email, d.last_seen
     FROM devices d JOIN conductors c ON c.id = d.conductor_id WHERE d.key_hash = ? AND d.revoked = 0`,
  )
    .bind(h)
    .first<Conductor & { last_seen: number | null }>();
  if (c) {
    if ((c.last_seen ?? 0) < now() - 3600)
      await env.DB.prepare("UPDATE devices SET last_seen = ? WHERE id = ?").bind(now(), c.device_id).run();
    const { last_seen: _, ...conductor } = c;
    return { kind: "conductor", conductor };
  }
  const m = await env.DB.prepare("SELECT id, choir_id, name, part FROM members WHERE key_hash = ? AND revoked = 0")
    .bind(h)
    .first<Member>();
  if (m) return { kind: "member", member: m };
  return fail(401, "unauthorized", "Unknown or revoked key.");
}

async function conductorOnly(req: Request, env: Env): Promise<Conductor> {
  const c = await caller(req, env);
  if (c.kind !== "conductor") fail(403, "forbidden", "Only the conductor may do this.");
  return (c as { conductor: Conductor }).conductor;
}

async function ownChoir(env: Env, conductor: Conductor, choirId: string) {
  checkId(choirId, "choir");
  const choir = await env.DB.prepare("SELECT id, conductor_id, name FROM choirs WHERE id = ?")
    .bind(choirId)
    .first<{ id: string; conductor_id: string; name: string }>();
  if (!choir) fail(404, "not_found", "No such choir.");
  if (choir!.conductor_id !== conductor.id) fail(403, "forbidden", "Not your choir.");
  return choir!;
}

/** Conductor owning the choir or member of it. */
async function choirReader(req: Request, env: Env, choirId: string): Promise<Caller> {
  checkId(choirId, "choir");
  const c = await caller(req, env);
  if (c.kind === "conductor") await ownChoir(env, c.conductor, choirId);
  else if (c.member.choir_id !== choirId) fail(403, "forbidden", "Not a member of this choir.");
  return c;
}

/** COND-14: publishing and inviting need a running plan. The owner's plan
 *  never ends; accounts made with the registration code have no plan and
 *  are not limited. Members keep reading what was published. */
async function planRunning(env: Env, conductorId: string): Promise<void> {
  const e = await env.DB.prepare("SELECT expires FROM entitlements WHERE conductor_id = ?")
    .bind(conductorId)
    .first<{ expires: number | null }>();
  if (e && e.expires !== null && e.expires <= now())
    fail(402, "plan_ended", "Your conductor plan has ended. Renew it to publish sets and invite members.");
}

function simulatedFor(env: Env, email: string): boolean {
  return (env.SIMULATED_PURCHASES ?? "")
    .split(",")
    .map((x) => x.trim().toLowerCase())
    .filter(Boolean)
    .includes(email.toLowerCase());
}

type EntRow = {
  email: string;
  source: string;
  expires: number | null;
  conductor_id: string | null;
  stripe_subscription: string | null;
  stripe_event_at: number | null;
};

/** COND-15: store what a Stripe event says. The operator's free plan is
 *  never touched. A late "ended" event of an older subscription does not end
 *  a newer running one, and an older event never overwrites a newer one. */
async function applyStripe(env: Env, ch: PlanChange): Promise<Record<string, unknown>> {
  const cols = "email, source, expires, conductor_id, stripe_subscription, stripe_event_at";
  let email = ch.email;
  let cur: EntRow | null = null;
  if (email) cur = await env.DB.prepare(`SELECT ${cols} FROM entitlements WHERE email = ?`).bind(email).first<EntRow>();
  if (!cur && ch.conductor) {
    cur = await env.DB.prepare(`SELECT ${cols} FROM entitlements WHERE conductor_id = ?`).bind(ch.conductor).first<EntRow>();
    if (!cur && !email)
      email =
        (await env.DB.prepare("SELECT email FROM conductors WHERE id = ?").bind(ch.conductor).first<{ email: string }>())?.email?.toLowerCase() ?? null;
  }
  if (!cur && !email && ch.customer) {
    cur = await env.DB.prepare(`SELECT ${cols} FROM entitlements WHERE stripe_customer = ?`).bind(ch.customer).first<EntRow>();
  }
  if (cur) email = cur.email;
  if (!email) return { ok: true, ignored: "unknown_customer" };
  if (cur?.source === "owner_free") return { ok: true, unchanged: "owner_free" };

  if (ch.kind === "checkout") {
    // Paid: the subscription events bring the dates. Until then the plan
    // runs at least a short grace, so a fresh buyer can publish at once.
    const expires = Math.max(cur?.expires ?? 0, now() + 2 * 86400);
    if (!cur) {
      // A conductor that connected with the registration code buys a plan.
      const owner =
        ch.conductor &&
        (await env.DB.prepare("SELECT id FROM conductors WHERE id = ? AND lower(email) = ?").bind(ch.conductor, email).first())
          ? ch.conductor
          : null;
      await env.DB.prepare(
        `INSERT INTO entitlements (email, plan, source, expires, conductor_id, created, stripe_customer, stripe_subscription, stripe_status)
         VALUES (?, 'conductor', 'stripe', ?, ?, ?, ?, ?, 'active')`,
      )
        .bind(email, expires, owner, now(), ch.customer, ch.subscription)
        .run();
    } else {
      await env.DB.prepare(
        `UPDATE entitlements SET source = 'stripe', expires = ?, stripe_customer = COALESCE(?, stripe_customer),
           stripe_subscription = COALESCE(?, stripe_subscription), stripe_status = COALESCE(stripe_status, 'active') WHERE email = ?`,
      )
        .bind(expires, ch.customer, ch.subscription, email)
        .run();
    }
    // COND-17: the grace starts at the first purchase only, never again.
    await env.DB.prepare("UPDATE entitlements SET grace_until = ? WHERE email = ? AND grace_until IS NULL")
      .bind(ch.created + GRACE_DAYS * 86400, email)
      .run();
    return { ok: true, email, kind: "checkout", expires };
  }

  const expires = ch.expires!;
  const ending = ch.status === "canceled" || ch.status === "unpaid" || ch.status === "incomplete_expired";
  if (cur?.stripe_subscription && ch.subscription && cur.stripe_subscription !== ch.subscription && ending && (cur.expires ?? 0) > expires)
    return { ok: true, unchanged: "other_subscription" };
  if (cur?.stripe_subscription === ch.subscription && (cur?.stripe_event_at ?? 0) > ch.created)
    return { ok: true, unchanged: "older_event" };
  if (!cur) {
    await env.DB.prepare(
      `INSERT INTO entitlements (email, plan, source, expires, conductor_id, created, stripe_customer, stripe_subscription,
         stripe_status, period, cancel_at_period_end, stripe_event_at)
       VALUES (?, 'conductor', 'stripe', ?, NULL, ?, ?, ?, ?, ?, ?, ?)`,
    )
      .bind(email, expires, now(), ch.customer, ch.subscription, ch.status, ch.period, ch.cancelAtPeriodEnd ? 1 : 0, ch.created)
      .run();
  } else {
    await env.DB.prepare(
      `UPDATE entitlements SET source = 'stripe', expires = ?, stripe_customer = COALESCE(?, stripe_customer),
         stripe_subscription = COALESCE(?, stripe_subscription), stripe_status = ?, period = COALESCE(?, period),
         cancel_at_period_end = ?, stripe_event_at = ? WHERE email = ?`,
    )
      .bind(expires, ch.customer, ch.subscription, ch.status, ch.period, ch.cancelAtPeriodEnd ? 1 : 0, ch.created, email)
      .run();
  }
  return { ok: true, email, status: ch.status, expires };
}

function stripeFail(e: unknown): never {
  if (e instanceof StripeError) {
    console.error(`stripe ${e.status}: ${e.message}`);
    return fail(502, "payment_provider", "The payment service did not answer as expected. Try again later.");
  }
  throw e;
}

const htmlHeaders = {
  "content-type": "text/html; charset=utf-8",
  "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
  "referrer-policy": "no-referrer",
  "cache-control": "no-store",
};

const r2Key = (choir: string, set: string) => `choirs/${choir}/sets/${set}.cantorset`;

async function route(req: Request, env: Env): Promise<Response> {
  const url = new URL(req.url);
  const parts = url.pathname.split("/").filter(Boolean);
  const m = req.method;
  // Index into the full path: ["v1", "choirs", <choir>, <sub>, <id>].
  const p = (i: number) => {
    try {
      return decodeURIComponent(parts[i] ?? "");
    } catch {
      return fail(400, "bad_id", "Invalid path.");
    }
  };

  // COND-11: the page behind the rehearsal QR code.
  if (parts[0] === "p" && parts.length === 1 && m === "GET") {
    return new Response(passPage(env.PUBLIC_URL), {
      headers: {
        "content-type": "text/html; charset=utf-8",
        "content-security-policy":
          "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
        "referrer-policy": "no-referrer",
        "cache-control": "no-store",
      },
    });
  }

  if (parts[0] === "j" && parts.length === 2 && m === "GET") {
    const invite = checkId(p(1), "invite");
    return new Response(joinPage(env.PUBLIC_URL, invite), {
      headers: {
        "content-type": "text/html; charset=utf-8",
        "content-security-policy":
          "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
        "referrer-policy": "no-referrer",
        "cache-control": "no-store",
      },
    });
  }

  // COND-15: where Stripe Checkout and the portal send the buyer back.
  if (parts[0] === "checkout" && parts.length === 2 && m === "GET" && ["done", "cancel", "return"].includes(parts[1])) {
    const lang = /^sv\b/i.test(req.headers.get("accept-language") ?? "") ? "sv" : "en";
    // COND-16: a buyer from the website (no account yet) gets a one-time
    // sign-in link for the email Stripe verified.
    const signIn = parts[1] === "done" ? await checkoutSignIn(env, url, lang) : null;
    return new Response(checkoutPage(parts[1] as "done" | "cancel" | "return", lang, signIn), { headers: htmlHeaders });
  }

  // COND-16: the page behind the sign-in link; the token stays in the fragment.
  if (parts[0] === "a" && parts.length === 1 && m === "GET") {
    const lang = /^sv\b/i.test(req.headers.get("accept-language") ?? "") ? "sv" : "en";
    return new Response(signInPage(env.PUBLIC_URL || url.origin, lang), {
      headers: {
        ...htmlHeaders,
        "content-security-policy":
          "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
      },
    });
  }

  if (parts[0] !== "v1") fail(404, "not_found", "No such route.");
  const r = parts.slice(1);

  // COND-25: GET /v1/update/conductorbird/darwin/<arch>/<version>
  if (r.length === 5 && r[0] === "update" && m === "GET") {
    return await latestRelease(env, r[1], r[2], r[3], r[4], url.searchParams.get("lang"));
  }

  // POST /v1/conductors
  if (r.length === 1 && r[0] === "conductors" && m === "POST") {
    const body = await readJson(req);
    const code = typeof body.registration_code === "string" ? body.registration_code.trim() : "";
    const name = str(body, "name");
    const email = str(body, "email", 254);
    if (!/^[^\s@]+@[^\s@]+$/.test(email)) fail(400, "bad_field", "Invalid email.");
    const publicKey = str(body, "public_key", 100);
    if (!/^[A-Za-z0-9_-]{43}$/.test(publicKey)) fail(400, "bad_field", "public_key must be a base64url Ed25519 key.");
    // COND-16: an email is proven by signing in (/v1/auth/start). The
    // operator's registration code still makes an account at once, for the
    // UI harness and CI; such accounts have no plan and are not limited.
    if (!code) fail(401, "sign_in_required", "Sign in with your email: ConductorBird mails you a link and a code.");
    if (!env.REGISTRATION_CODE || !timingSafeEqual(code, env.REGISTRATION_CODE))
      fail(401, "bad_registration_code", "Wrong registration code.");
    const id = newId();
    const key = newToken();
    await env.DB.batch([
      env.DB.prepare("INSERT INTO conductors (id, name, email, public_key, key_hash, created) VALUES (?, ?, ?, ?, ?, ?)").bind(
        id,
        name,
        email,
        publicKey,
        `device:${id}`,
        now(),
      ),
      env.DB.prepare(
        "INSERT INTO devices (id, conductor_id, email, name, public_key, key_hash, created, last_seen) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
      ).bind(id, id, email.toLowerCase(), str(body, "device_name", 100, false) || "Mac", publicKey, await sha256Hex(key), now(), now()),
    ]);
    return json({ conductor_id: id, key, device_id: id }, 201);
  }

  // COND-16: sign in by email.
  if (r[0] === "auth" && r.length === 2 && m === "POST") {
    if (r[1] === "start") return await authStart(req, env, url);
    if (r[1] === "finish") return await authFinish(req, env);
    if (r[1] === "sign-out") {
      const c = await conductorOnly(req, env);
      await env.DB.prepare("UPDATE devices SET revoked = 1 WHERE id = ?").bind(c.device_id).run();
      return json({ ok: true });
    }
  }

  // COND-16: GET /v1/devices, DELETE /v1/devices/:id (the owner revokes
  // any Mac of the account; a score admin only their own).
  if (r[0] === "devices" && r.length === 1 && m === "GET") {
    const c = await conductorOnly(req, env);
    const rows = await env.DB.prepare(
      "SELECT id AS device_id, name, email, created, last_seen FROM devices WHERE conductor_id = ? AND revoked = 0 ORDER BY created",
    )
      .bind(c.id)
      .all<Record<string, unknown>>();
    return json(rows.results.map((d) => ({ ...d, current: d.device_id === c.device_id })));
  }
  if (r[0] === "devices" && r.length === 2 && m === "DELETE") {
    const c = await conductorOnly(req, env);
    const id = checkId(p(2), "device");
    const d = await env.DB.prepare("SELECT email FROM devices WHERE id = ? AND conductor_id = ? AND revoked = 0")
      .bind(id, c.id)
      .first<{ email: string }>();
    if (!d) return fail(404, "not_found", "No such device.");
    if (!isOwner(c) && d.email !== c.device_email) fail(403, "forbidden", "Only the account owner may sign out other Macs.");
    await env.DB.prepare("UPDATE devices SET revoked = 1 WHERE id = ?").bind(id).run();
    return json({ ok: true });
  }

  // COND-19: POST /v1/devices/key {public_key, signature}: this Mac swaps
  // its Ed25519 signing key (the old one leaked). The new key signs
  // "choirbird-key-rotate\n<device id>\n<new key>" to prove it is held.
  // Members trust exactly the keys /keys lists, so they follow at their
  // next pull; the account key that new members receive moves with it.
  if (r[0] === "devices" && r.length === 2 && r[1] === "key" && m === "POST") {
    const c = await conductorOnly(req, env);
    const body = await readJson(req);
    const pub = str(body, "public_key", 100);
    if (!/^[A-Za-z0-9_-]{43}$/.test(pub)) fail(400, "bad_field", "public_key must be a base64url Ed25519 key.");
    const sig = str(body, "signature", 200);
    if (!(await verifyEd25519(pub, `choirbird-key-rotate\n${c.device_id}\n${pub}`, sig)))
      fail(400, "bad_signature", "The new key did not sign the swap.");
    const old = await env.DB.prepare("SELECT public_key FROM devices WHERE id = ?").bind(c.device_id).first<{ public_key: string }>();
    await env.DB.batch([
      env.DB.prepare("UPDATE devices SET public_key = ? WHERE id = ?").bind(pub, c.device_id),
      env.DB.prepare("UPDATE conductors SET public_key = ? WHERE id = ? AND public_key = ?").bind(pub, c.id, old?.public_key ?? ""),
    ]);
    return json({ keys: await activeKeys(env, c.id) });
  }

  // COND-16: score admins. GET lists them with the seats; the owner adds
  // (POST {email}) and removes (DELETE /v1/admins/:email) them.
  if (r[0] === "admins" && r.length === 1 && m === "GET") {
    const c = await conductorOnly(req, env);
    return json(await seatView(env, c));
  }
  if (r[0] === "admins" && r.length === 1 && m === "POST") {
    const c = await conductorOnly(req, env);
    if (!isOwner(c)) fail(403, "forbidden", "Only the account owner may add score admins.");
    const body = await readJson(req);
    const email = str(body, "email", 254).toLowerCase();
    if (!EMAIL_RE.test(email)) fail(400, "bad_field", "Invalid email.");
    if (email === c.owner_email) fail(400, "bad_field", "That is the owner's own email.");
    const known = await env.DB.prepare("SELECT email FROM score_admins WHERE conductor_id = ? AND email = ?").bind(c.id, email).first();
    if (!known) {
      const limit = await seatLimit(env, c.id);
      if (limit !== null && (await seatsUsed(env, c.id)) + 1 > limit)
        fail(409, "seats_full", `All ${limit} seats are taken. Sign out a Mac or remove a score admin first.`);
      await env.DB.prepare("INSERT INTO score_admins (conductor_id, email, added) VALUES (?, ?, ?)").bind(c.id, email, now()).run();
    }
    return json(await seatView(env, c), known ? 200 : 201);
  }
  if (r[0] === "admins" && r.length === 2 && m === "DELETE") {
    const c = await conductorOnly(req, env);
    if (!isOwner(c)) fail(403, "forbidden", "Only the account owner may remove score admins.");
    const email = p(2).toLowerCase();
    const res = await env.DB.prepare("DELETE FROM score_admins WHERE conductor_id = ? AND email = ?").bind(c.id, email).run();
    if (!res.meta.changes) fail(404, "not_found", "No such score admin.");
    // Their Macs are signed out with them.
    await env.DB.prepare("UPDATE devices SET revoked = 1 WHERE conductor_id = ? AND email = ?").bind(c.id, email).run();
    return json(await seatView(env, c));
  }

  // POST /v1/purchases: record a bought conductor plan. Store receipts are
  // not verified yet; the receipt "simulated" is accepted only for the
  // emails in SIMULATED_PURCHASES. A plan given by the operator
  // ("owner_free", no end) is never shortened by a purchase.
  if (r.length === 1 && r[0] === "purchases" && m === "POST") {
    const body = await readJson(req);
    const email = str(body, "email", 254).toLowerCase();
    if (!/^[^\s@]+@[^\s@]+$/.test(email)) fail(400, "bad_field", "Invalid email.");
    const product = str(body, "product", 64);
    if (product !== "conductor_year") fail(400, "bad_field", "Unknown product.");
    const receipt = str(body, "receipt", 20000);
    if (receipt !== "simulated" || !simulatedFor(env, email))
      fail(402, "purchase_unverified", "This purchase could not be verified.");
    const year = now() + 365 * 86400;
    const cur = await env.DB.prepare("SELECT source, expires FROM entitlements WHERE email = ?")
      .bind(email)
      .first<{ source: string; expires: number | null }>();
    if (!cur) {
      await env.DB.prepare(
        "INSERT INTO entitlements (email, plan, source, expires, conductor_id, created) VALUES (?, 'conductor', 'simulated', ?, NULL, ?)",
      )
        .bind(email, year, now())
        .run();
    } else if (cur.expires !== null) {
      await env.DB.prepare("UPDATE entitlements SET expires = ? WHERE email = ?")
        .bind(Math.max(cur.expires, now()) + 365 * 86400, email)
        .run();
    }
    const e = await env.DB.prepare("SELECT plan, source, expires FROM entitlements WHERE email = ?")
      .bind(email)
      .first<{ plan: string; source: string; expires: number | null }>();
    return json({ plan: e!.plan, source: e!.source, expires: e!.expires }, 201);
  }

  // GET /v1/plan: the calling conductor's plan. Connected by code: no plan.
  if (r.length === 1 && r[0] === "plan" && m === "GET") {
    const c = await conductorOnly(req, env);
    const e = await env.DB.prepare(
      `SELECT email, plan, source, expires, period, COALESCE(stripe_status, ls_status) AS status,
         cancel_at_period_end, stripe_customer IS NOT NULL AS manage, grace_until, retention_used
         FROM entitlements WHERE conductor_id = ?`,
    )
      .bind(c.id)
      .first<{ email: string; plan: string; source: string; expires: number | null }>();
    // COND-14: the app shows the test purchase only when it would work.
    const simulation = (who: string | null) => !!who && simulatedFor(env, who);
    // COND-16: who is signed in on this Mac, and as what.
    const account = { signed_in_as: c.device_email, role: isOwner(c) ? "owner" : "admin" };
    if (e) {
      const x = e as Record<string, unknown>;
      const grace = typeof x.grace_until === "number" && x.grace_until > now() && x.source === "stripe" ? x.grace_until : null;
      const used = !!x.retention_used;
      delete x.retention_used;
      return json({
        ...e,
        ...account,
        grace_until: grace,
        // COND-17: 25% back, once, only inside the grace.
        offer: !!grace && !used && x.status !== "canceled",
        cancel_at_period_end: !!(e as Record<string, unknown>).cancel_at_period_end,
        manage: !!(e as Record<string, unknown>).manage,
        simulation: simulation(e.email),
      });
    }
    const me = await env.DB.prepare("SELECT email FROM conductors WHERE id = ?").bind(c.id).first<{ email: string }>();
    return json({
      ...account,
      email: me?.email ?? null,
      plan: null,
      source: "code",
      expires: null,
      period: null,
      status: null,
      cancel_at_period_end: false,
      grace_until: null,
      offer: false,
      manage: false,
      simulation: simulation(me?.email ?? null),
    });
  }

  // COND-15: POST /v1/checkout {plan: monthly|yearly, email} -> the URL of a
  // fresh Stripe Checkout Session (Managed Payments). Short lived: made on
  // every call, never cached. With a conductor key the session refers to the
  // conductor; without one, to the email.
  if (r.length === 1 && r[0] === "checkout" && m === "POST") {
    const body = await readJson(req);
    const period = body.plan;
    if (period !== "monthly" && period !== "yearly") fail(400, "bad_field", "plan must be monthly or yearly.");
    let email = typeof body.email === "string" ? body.email.trim().toLowerCase() : "";
    let reference = "";
    if (req.headers.get("authorization")) {
      const c = await conductorOnly(req, env);
      reference = c.id;
      if (!email)
        email =
          (await env.DB.prepare("SELECT email FROM conductors WHERE id = ?").bind(c.id).first<{ email: string }>())?.email?.toLowerCase() ?? "";
    }
    if (!/^[^\s@]+@[^\s@]+$/.test(email) || email.length > 254) fail(400, "bad_field", "Invalid email.");
    if (!configured(env)) fail(503, "not_configured", "Subscriptions are not set up on this server yet.");
    const known = await env.DB.prepare("SELECT stripe_customer FROM entitlements WHERE email = ?")
      .bind(email)
      .first<{ stripe_customer: string | null }>();
    const form = checkoutForm(env, {
      period: period as "monthly" | "yearly",
      email,
      reference: reference || email,
      customer: known?.stripe_customer ?? null,
      publicUrl: env.PUBLIC_URL || url.origin,
    })!;
    const s = await stripePost(env, "/v1/checkout/sessions", form).catch(stripeFail);
    if (typeof s?.url !== "string" || !s.url.startsWith("https://")) fail(502, "payment_provider", "No checkout address.");
    return new Response(JSON.stringify({ url: s.url }), {
      headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
    });
  }

  // COND-17: POST /v1/cancel {choice: "cancel" | "offer"}. Inside the grace,
  // "cancel" ends the plan now and refunds the rest of the payment, and
  // "offer" keeps it and refunds 25% (once). After the grace, "cancel" ends
  // it at the period end and there is no offer.
  if (r.length === 1 && r[0] === "cancel" && m === "POST") {
    const c = await conductorOnly(req, env);
    const choice = (await readJson(req)).choice;
    if (choice !== "cancel" && choice !== "offer") fail(400, "bad_field", "choice must be cancel or offer.");
    if (!(env.STRIPE_SECRET_KEY ?? "").trim()) fail(503, "not_configured", "Subscriptions are not set up on this server yet.");
    const e = await env.DB.prepare(
      `SELECT email, stripe_subscription, stripe_status, grace_until, retention_used FROM entitlements
       WHERE conductor_id = ? AND source = 'stripe'`,
    )
      .bind(c.id)
      .first<{ email: string; stripe_subscription: string | null; stripe_status: string | null; grace_until: number | null; retention_used: number }>();
    if (!e?.stripe_subscription || e.stripe_status === "canceled") fail(404, "no_subscription", "There is no subscription to cancel.");
    const sub = e!.stripe_subscription!;
    const inGrace = (e!.grace_until ?? 0) > now();
    if (choice === "offer") {
      if (!inGrace || e!.retention_used) fail(409, "offer_unavailable", "The offer is not available.");
      const pi = await paidIntent(env, sub).catch(stripeFail);
      // Claim the offer first, so two taps never refund twice.
      const claimed = await env.DB.prepare("UPDATE entitlements SET retention_used = 1 WHERE email = ? AND retention_used = 0").bind(e!.email).run();
      if (!claimed.meta.changes) fail(409, "offer_unavailable", "The offer is not available.");
      const back = Math.floor(pi.amount * 0.25);
      const f = new URLSearchParams({ payment_intent: pi.id, amount: String(back), "metadata[cond17]": "retention" });
      await stripePost(env, "/v1/refunds", f).catch(stripeFail);
      // A cancel already planned in the portal is undone: they stay.
      await stripePost(env, `/v1/subscriptions/${sub}`, new URLSearchParams({ cancel_at_period_end: "false" })).catch(stripeFail);
      await env.DB.prepare("UPDATE entitlements SET cancel_at_period_end = 0 WHERE email = ?").bind(e!.email).run();
      return json({ ok: true, kept: true, refunded: back, currency: pi.currency });
    }
    if (inGrace) {
      const pi = await paidIntent(env, sub).catch(stripeFail);
      // No amount: Stripe refunds what is left (after a retention refund).
      await stripePost(env, "/v1/refunds", new URLSearchParams({ payment_intent: pi.id, "metadata[cond17]": "grace" })).catch(stripeFail);
      await stripeDelete(env, `/v1/subscriptions/${sub}`).catch(stripeFail);
      await env.DB.prepare("UPDATE entitlements SET expires = ?, stripe_status = 'canceled', cancel_at_period_end = 0 WHERE email = ?")
        .bind(now(), e!.email)
        .run();
      return json({ ok: true, ended: true, refunded: "rest" });
    }
    const s = await stripePost(env, `/v1/subscriptions/${sub}`, new URLSearchParams({ cancel_at_period_end: "true" })).catch(stripeFail);
    await env.DB.prepare("UPDATE entitlements SET cancel_at_period_end = 1 WHERE email = ?").bind(e!.email).run();
    const end = Number(s?.items?.data?.[0]?.current_period_end ?? s?.current_period_end ?? 0) || null;
    return json({ ok: true, ends: end });
  }

  // COND-15: POST /v1/billing-portal -> a Stripe customer portal session for
  // the calling conductor's subscription (cancel, change plan, card).
  if (r.length === 1 && r[0] === "billing-portal" && m === "POST") {
    const c = await conductorOnly(req, env);
    if (!(env.STRIPE_SECRET_KEY ?? "").trim()) fail(503, "not_configured", "Subscriptions are not set up on this server yet.");
    const e = await env.DB.prepare("SELECT stripe_customer FROM entitlements WHERE conductor_id = ?")
      .bind(c.id)
      .first<{ stripe_customer: string | null }>();
    if (!e?.stripe_customer) fail(404, "no_subscription", "There is no subscription to manage.");
    const form = new URLSearchParams();
    form.set("customer", e!.stripe_customer!);
    form.set("return_url", `${(env.PUBLIC_URL || url.origin).replace(/\/+$/, "")}/checkout/return`);
    const s = await stripePost(env, "/v1/billing_portal/sessions", form).catch(stripeFail);
    if (typeof s?.url !== "string" || !s.url.startsWith("https://")) fail(502, "payment_provider", "No portal address.");
    return new Response(JSON.stringify({ url: s.url }), {
      headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
    });
  }

  // COND-15: POST /v1/stripe/webhook, signed with Stripe-Signature.
  if (r.length === 2 && r[0] === "stripe" && r[1] === "webhook" && m === "POST") {
    const raw = new Uint8Array(await req.arrayBuffer());
    if (raw.byteLength > 256 * 1024) fail(413, "too_large", "Body too large.");
    if (!(await signatureOk(env.STRIPE_WEBHOOK_SECRET, raw, req.headers.get("stripe-signature"), now())))
      fail(400, "bad_signature", "Bad signature.");
    let event: any;
    try {
      event = JSON.parse(new TextDecoder().decode(raw));
    } catch {
      return fail(400, "bad_json", "Body is not JSON.");
    }
    const id = typeof event?.id === "string" && /^evt_[A-Za-z0-9]{1,250}$/.test(event.id) ? event.id : "";
    if (!id) fail(400, "bad_event", "Event without id.");
    const type = String(event?.type ?? "unknown").slice(0, 100);
    const seen = await env.DB.prepare("SELECT id FROM stripe_events WHERE id = ?").bind(id).first();
    if (seen) return json({ ok: true, duplicate: id });
    const ch = planChange(env, event, now());
    const result = ch ? await applyStripe(env, ch) : { ok: true, ignored: type };
    await env.DB.prepare("INSERT OR IGNORE INTO stripe_events (id, type, received) VALUES (?, ?, ?)").bind(id, type, now()).run();
    return json(result);
  }

  // /v1/choirs
  if (r[0] === "choirs" && r.length === 1) {
    const c = await conductorOnly(req, env);
    if (m === "POST") {
      const body = await readJson(req);
      const name = str(body, "name");
      const id = newId();
      const secret = base32Encode(randomBytes(20));
      await env.DB.prepare(
        "INSERT INTO choirs (id, conductor_id, name, rehearsal_secret, created) VALUES (?, ?, ?, ?, ?)",
      )
        .bind(id, c.id, name, secret, now())
        .run();
      return json({ choir_id: id, name, rehearsal_secret: secret }, 201);
    }
    if (m === "GET") {
      // COND-10/16: the secret too, so a Mac that signs in (again) can show
      // the rehearsal code. Only the conductor's own devices get here.
      const rows = await env.DB.prepare(
        "SELECT id AS choir_id, name, code_step, rehearsal_secret FROM choirs WHERE conductor_id = ? ORDER BY created",
      )
        .bind(c.id)
        .all();
      return json(rows.results);
    }
    fail(405, "method_not_allowed", "Method not allowed.");
  }

  // COND-13: DELETE /v1/choirs/:id: the choir, its members (their device
  // keys stop working), invites and sets.
  if (r[0] === "choirs" && r.length === 2 && m === "DELETE") {
    const c = await conductorOnly(req, env);
    const choirId = p(2);
    await ownChoir(env, c, choirId);
    const sets = await env.DB.prepare("SELECT id FROM sets WHERE choir_id = ?").bind(choirId).all<{ id: string }>();
    for (const s of sets.results) await store(env).delete(r2Key(choirId, s.id));
    await env.DB.batch([
      env.DB.prepare("DELETE FROM sets WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM set_providers WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM choir_endpoints WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM push_tokens WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM invites WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM members WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM choirs WHERE id = ?").bind(choirId),
    ]);
    return json({ ok: true });
  }

  if (r[0] === "choirs" && r.length >= 3) {
    const choirId = p(2);
    const sub = r[2];

    // COND-19: POST /v1/choirs/:id/rehearsal-secret: a new secret for the
    // rehearsal code (the old one leaked). Members who joined stay joined.
    if (sub === "rehearsal-secret" && r.length === 3 && m === "POST") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const secret = base32Encode(randomBytes(20));
      await env.DB.prepare("UPDATE choirs SET rehearsal_secret = ? WHERE id = ?").bind(secret, choirId).run();
      return json({ choir_id: choirId, rehearsal_secret: secret });
    }

    // COND-10: PUT /v1/choirs/:id/settings {code_step: 30 | 60 | 180}
    if (sub === "settings" && r.length === 3 && m === "PUT") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const body = await readJson(req);
      const step = body.code_step;
      if (step !== 30 && step !== 60 && step !== 180) fail(400, "bad_field", "code_step must be 30, 60 or 180.");
      await env.DB.prepare("UPDATE choirs SET code_step = ? WHERE id = ?").bind(step, choirId).run();
      return json({ choir_id: choirId, code_step: step });
    }

    // COND-16: GET /v1/choirs/:id/keys: the Ed25519 keys of the conductor's
    // signed-in Macs. Members trust a set signed by any of them; a revoked
    // Mac's key drops out of this list.
    if (sub === "keys" && r.length === 3 && m === "GET") {
      await choirReader(req, env, choirId);
      const ch = await env.DB.prepare("SELECT conductor_id FROM choirs WHERE id = ?").bind(choirId).first<{ conductor_id: string }>();
      return new Response(JSON.stringify({ keys: await activeKeys(env, ch!.conductor_id) }), {
        headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
      });
    }

    if (sub === "members" && r.length === 3 && m === "GET") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const members = await env.DB.prepare(
        "SELECT id AS member_id, name, part, device_name, joined, revoked, via FROM members WHERE choir_id = ? ORDER BY joined",
      )
        .bind(choirId)
        .all<Record<string, unknown>>();
      const invites = await env.DB.prepare(
        `SELECT id AS invite_id, name, part, email, method, expires, used, failures FROM invites
         WHERE choir_id = ? ORDER BY created`,
      )
        .bind(choirId)
        .all<Record<string, unknown>>();
      return json({
        members: members.results.map((x) => ({ ...x, revoked: !!x.revoked })),
        invites: invites.results.map(({ failures, ...x }) => ({
          ...x,
          used: !!x.used,
          locked: (failures as number) >= MAX_FAILURES,
        })),
      });
    }

    if (sub === "members" && r.length === 4 && m === "DELETE") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const memberId = checkId(p(4), "member");
      const res = await env.DB.prepare("UPDATE members SET revoked = 1 WHERE id = ? AND choir_id = ?")
        .bind(memberId, choirId)
        .run();
      if (!res.meta.changes) fail(404, "not_found", "No such member.");
      // COND-20: the removed member's devices stop being peers at once.
      const theirs = `SELECT endpoint FROM choir_endpoints WHERE choir_id = ? AND kind = 'member' AND owner = ?`;
      await env.DB.batch([
        env.DB.prepare(`DELETE FROM set_providers WHERE choir_id = ? AND endpoint IN (${theirs})`).bind(choirId, choirId, memberId),
        env.DB.prepare(`DELETE FROM push_tokens WHERE choir_id = ? AND endpoint IN (${theirs})`).bind(choirId, choirId, memberId),
        env.DB.prepare("DELETE FROM choir_endpoints WHERE choir_id = ? AND kind = 'member' AND owner = ?").bind(choirId, memberId),
      ]);
      return json({ ok: true });
    }

    if (sub === "invites" && r.length === 3 && m === "POST") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      await planRunning(env, c.id);
      const body = await readJson(req);
      const name = str(body, "name");
      const part = str(body, "part", 100, false);
      const email = str(body, "email", 254, false);
      const method = body.method;
      if (method !== "password" && method !== "code") fail(400, "bad_field", 'method must be "password" or "code".');
      let salt: string | null = null;
      let hash: string | null = null;
      if (method === "password") {
        const pw = str(body, "password", 200);
        if (pw.length < 4) fail(400, "bad_field", "Password is too short.");
        ({ salt, hash } = await hashPassword(pw));
      }
      const id = newId();
      const token = newToken();
      const code = newInviteCode();
      const expires = now() + INVITE_DAYS * 86400;
      await env.DB.prepare(
        `INSERT INTO invites (id, choir_id, name, part, email, method, token_hash, code_hash, password_salt, password_hash, expires, created)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
        .bind(id, choirId, name, part, email, method, await sha256Hex(token), await sha256Hex(normalizeInviteCode(code)), salt, hash, expires, now())
        .run();
      const link = `${env.PUBLIC_URL.replace(/\/+$/, "")}/j/${id}#${token}`;
      return json({ invite_id: id, token, code, link, expires }, 201);
    }

    if (sub === "invites" && r.length === 4 && m === "DELETE") {
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const res = await env.DB.prepare("DELETE FROM invites WHERE id = ? AND choir_id = ?")
        .bind(checkId(p(4), "invite"), choirId)
        .run();
      if (!res.meta.changes) fail(404, "not_found", "No such invite.");
      return json({ ok: true });
    }

    if (sub === "sets" && r.length === 3 && m === "GET") {
      await choirReader(req, env, choirId);
      // COND-21: `?changes=1` (apps since 1.2.4) also lists deleted sets as
      // tombstones, and each set's signed change; older apps see neither.
      const changes = url.searchParams.get("changes") === "1";
      const rows = await env.DB.prepare(
        `SELECT id AS set_id, name, version, sha256, size, updated, blake3, deleted, change FROM sets
         WHERE choir_id = ? ${changes ? "" : "AND deleted = 0"} ORDER BY name`,
      )
        .bind(choirId)
        .all<Record<string, unknown> & { set_id: string; blake3: string | null; deleted: number; change: string | null }>();
      // COND-20: who has each set (newest first), for peer-to-peer fetch.
      const prov = await env.DB.prepare(
        "SELECT set_id, endpoint, blake3 FROM set_providers WHERE choir_id = ? ORDER BY updated DESC",
      )
        .bind(choirId)
        .all<{ set_id: string; endpoint: string; blake3: string }>();
      return json(
        rows.results.map(({ deleted, change, ...s }) => ({
          ...s,
          ...(changes ? { deleted: deleted === 1, change: change ? (JSON.parse(change) as unknown) : null } : {}),
          blake3: s.blake3 ?? "",
          providers: prov.results
            .filter((p) => p.set_id === s.set_id && p.blake3 === s.blake3)
            .slice(0, MAX_PROVIDERS)
            .map((p) => p.endpoint),
        })),
      );
    }

    // COND-20: POST .../endpoint: this device's peer-to-peer endpoint id.
    if (sub === "endpoint" && r.length === 3 && m === "POST") {
      const who = await choirReader(req, env, choirId);
      const endpoint = hex64((await readJson(req)).endpoint, "endpoint");
      await registerEndpoint(env, choirId, who, endpoint).run();
      return json({ ok: true });
    }

    // COND-20: GET .../peers: the choir's devices and the hashes of its
    // current sets. A device serves a set only to these devices.
    if (sub === "peers" && r.length === 3 && m === "GET") {
      await choirReader(req, env, choirId);
      const eps = await env.DB.prepare(`SELECT e.endpoint FROM choir_endpoints e WHERE e.choir_id = ? AND ${VALID_ENDPOINT}`)
        .bind(choirId)
        .all<{ endpoint: string }>();
      const hs = await env.DB.prepare("SELECT blake3 FROM sets WHERE choir_id = ? AND blake3 IS NOT NULL AND blake3 != ''")
        .bind(choirId)
        .all<{ blake3: string }>();
      return json({ endpoints: eps.results.map((e) => e.endpoint), hashes: hs.results.map((h) => h.blake3) });
    }

    // COND-20: POST/DELETE .../push: this device's push token, so it can be
    // woken to serve sets. ids only; the token is forgotten when dead.
    if (sub === "push" && r.length === 3 && (m === "POST" || m === "DELETE")) {
      const who = await choirReader(req, env, choirId);
      const b = await readJson(req);
      const endpoint = hex64(b.endpoint, "endpoint");
      if (m === "DELETE") {
        await env.DB.prepare("DELETE FROM push_tokens WHERE choir_id = ? AND endpoint = ?").bind(choirId, endpoint).run();
        return json({ ok: true });
      }
      await registerEndpoint(env, choirId, who, endpoint).run();
      const platform = b.platform as Platform;
      if (!PLATFORMS.includes(platform)) fail(400, "bad_platform", "platform must be apns, apns-sandbox or fcm.");
      const token = b.token;
      if (typeof token !== "string" || token.length < 1 || token.length > 4096) fail(400, "bad_token", "token is missing.");
      await env.DB.prepare(
        `INSERT INTO push_tokens (choir_id, endpoint, platform, token, updated) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (choir_id, endpoint) DO UPDATE SET platform = excluded.platform, token = excluded.token, updated = excluded.updated`,
      )
        .bind(choirId, endpoint, platform, token, now())
        .run();
      return json({ ok: true });
    }

    // COND-20: POST .../sets/:set/announce (conductor): a new version shared
    // peer to peer. Metadata only; no score bytes reach the server.
    if (sub === "sets" && r.length === 5 && p(5) === "announce" && m === "POST") {
      const setId = checkId(p(4), "set");
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      await planRunning(env, c.id);
      const b = await readJson(req);
      const name = str(b, "name");
      const version = Number(b.version);
      if (!Number.isInteger(version) || version < 1) fail(400, "bad_version", "version must be a positive integer.");
      const blake3 = hex64(b.blake3, "blake3");
      const endpoint = hex64(b.endpoint, "endpoint");
      const size = Number(b.size);
      if (!Number.isInteger(size) || size < 1) fail(400, "bad_size", "size must be a positive integer.");
      const prev = await env.DB.prepare("SELECT max(version, change_version) AS version FROM sets WHERE choir_id = ? AND id = ?")
        .bind(choirId, setId)
        .first<{ version: number }>();
      if (prev && version <= prev.version)
        fail(409, "version_conflict", `Version must be higher than ${prev.version}.`);
      await env.DB.batch([
        env.DB.prepare(
          `INSERT INTO sets (choir_id, id, name, version, sha256, size, updated, blake3) VALUES (?, ?, ?, ?, '', ?, ?, ?)
           ON CONFLICT (choir_id, id) DO UPDATE SET name = excluded.name, version = excluded.version,
           sha256 = '', size = excluded.size, updated = excluded.updated, blake3 = excluded.blake3,
           deleted = 0, change = NULL`,
        ).bind(choirId, setId, name, version, size, now(), blake3),
        env.DB.prepare("DELETE FROM set_providers WHERE choir_id = ? AND set_id = ? AND blake3 != ?").bind(
          choirId,
          setId,
          blake3,
        ),
        provider(env, choirId, setId, endpoint, blake3),
        registerEndpoint(env, choirId, { kind: "conductor", conductor: c }, endpoint),
      ]);
      // An older uploaded copy of this set must not linger (copyright).
      await store(env).delete(r2Key(choirId, setId));
      return json({ set_id: setId, version, blake3, size });
    }

    // COND-21: POST .../sets/:set/change (conductor): a rename or delete,
    // signed by the conductor. The members verify the signature; the
    // server checks only that it is about this set and newer than anything
    // before it, and keeps it (a deleted set stays as a tombstone).
    if (sub === "sets" && r.length === 5 && p(5) === "change" && m === "POST") {
      const setId = checkId(p(4), "set");
      const c = await conductorOnly(req, env);
      await ownChoir(env, c, choirId);
      const b = await readJson(req);
      const op = b.op;
      if (op !== "rename" && op !== "delete") fail(400, "bad_op", "op must be rename or delete.");
      if (b.choir !== choirId || b.set !== setId) fail(400, "bad_change", "The change is about another set.");
      const version = Number(b.version);
      if (!Number.isInteger(version) || version < 1) fail(400, "bad_version", "version must be a positive integer.");
      const name = typeof b.name === "string" ? b.name.trim() : "";
      if (op === "rename" && (!name || name.length > 200)) fail(400, "bad_name", "name is required (max 200 characters).");
      for (const f of ["key", "sig"] as const)
        if (typeof b[f] !== "string" || !/^[A-Za-z0-9_-]{20,100}$/.test(b[f] as string)) fail(400, "bad_change", `${f} is missing.`);
      const prev = await env.DB.prepare("SELECT max(version, change_version) AS version FROM sets WHERE choir_id = ? AND id = ?")
        .bind(choirId, setId)
        .first<{ version: number }>();
      if (!prev) fail(404, "not_found", "No such set.");
      if (version <= prev!.version) fail(409, "version_conflict", `Version must be higher than ${prev!.version}.`);
      const change = JSON.stringify({ key: b.key, choir: choirId, set: setId, version, op, name: op === "rename" ? name : "", sig: b.sig });
      if (op === "rename") {
        await env.DB.prepare("UPDATE sets SET name = ?, change = ?, change_version = ?, updated = ? WHERE choir_id = ? AND id = ?")
          .bind(name, change, version, now(), choirId, setId)
          .run();
      } else {
        await env.DB.batch([
          env.DB.prepare(
            "UPDATE sets SET deleted = 1, blake3 = NULL, sha256 = '', size = 0, change = ?, change_version = ?, updated = ? WHERE choir_id = ? AND id = ?",
          ).bind(change, version, now(), choirId, setId),
          env.DB.prepare("DELETE FROM set_providers WHERE choir_id = ? AND set_id = ?").bind(choirId, setId),
        ]);
        await store(env).delete(r2Key(choirId, setId));
      }
      return json({ ok: true });
    }

    // COND-20: POST .../sets/:set/want (member or conductor): this device
    // cannot reach any provider; wake the others by a silent push (ids
    // only). A device is woken at most once per 30 s.
    if (sub === "sets" && r.length === 5 && p(5) === "want" && m === "POST") {
      const setId = checkId(p(4), "set");
      const who = await choirReader(req, env, choirId);
      const b = await readJson(req);
      const me = hex64(b.endpoint, "endpoint");
      await registerEndpoint(env, choirId, who, me).run();
      const cur = await env.DB.prepare("SELECT blake3 FROM sets WHERE choir_id = ? AND id = ?")
        .bind(choirId, setId)
        .first<{ blake3: string | null }>();
      if (!cur) fail(404, "not_found", "No such set.");
      const t = now();
      const rows = await env.DB.prepare(
        `SELECT t.endpoint, t.platform, t.token FROM push_tokens t
         JOIN set_providers p ON p.choir_id = t.choir_id AND p.endpoint = t.endpoint
         WHERE t.choir_id = ? AND p.set_id = ? AND p.blake3 = ? AND t.endpoint != ? AND t.woken < ?
         LIMIT ?`,
      )
        .bind(choirId, setId, cur!.blake3 ?? "", me, t - 30, MAX_PROVIDERS)
        .all<{ endpoint: string; platform: Platform; token: string }>();
      let woken = 0;
      for (const row of rows.results) {
        const out = await sendWake(env, row.platform, row.token, { choir: choirId, set: setId });
        if (out === "gone") {
          await env.DB.prepare("DELETE FROM push_tokens WHERE choir_id = ? AND endpoint = ?").bind(choirId, row.endpoint).run();
        } else if (out === "sent") {
          woken++;
          await env.DB.prepare("UPDATE push_tokens SET woken = ? WHERE choir_id = ? AND endpoint = ?").bind(t, choirId, row.endpoint).run();
        }
      }
      return json({ woken });
    }

    // COND-20: POST .../sets/:set/have (member or conductor): this device
    // has the current version and serves it to the choir.
    if (sub === "sets" && r.length === 5 && p(5) === "have" && m === "POST") {
      const setId = checkId(p(4), "set");
      const who = await choirReader(req, env, choirId);
      const b = await readJson(req);
      const blake3 = hex64(b.blake3, "blake3");
      const endpoint = hex64(b.endpoint, "endpoint");
      const cur = await env.DB.prepare("SELECT blake3 FROM sets WHERE choir_id = ? AND id = ?")
        .bind(choirId, setId)
        .first<{ blake3: string | null }>();
      if (!cur) fail(404, "not_found", "No such set.");
      if (cur!.blake3 !== blake3) fail(409, "stale", "That is not the current version of the set.");
      await env.DB.batch([provider(env, choirId, setId, endpoint, blake3), registerEndpoint(env, choirId, who, endpoint)]);
      return json({ ok: true });
    }

    if (sub === "sets" && r.length === 4) {
      const setId = p(4);
      if (m === "GET") {
        await choirReader(req, env, choirId);
        checkId(setId, "set");
        const row = await env.DB.prepare("SELECT version FROM sets WHERE choir_id = ? AND id = ?")
          .bind(choirId, setId)
          .first<{ version: number }>();
        const obj = row && (await store(env).get(r2Key(choirId, setId)));
        if (!row || !obj) fail(404, "not_found", "No such set.");
        return new Response(obj!, {
          headers: { "content-type": "application/zip", etag: `"${row!.version}"` },
        });
      }
      if (m === "PUT") {
        const c = await conductorOnly(req, env);
        await ownChoir(env, c, choirId);
        await planRunning(env, c.id);
        checkId(setId, "set");
        const limit = Math.min(Number(env.MAX_BUNDLE_BYTES) || MAX_BUNDLE_BYTES, store(env).limit);
        if (Number(req.headers.get("content-length") ?? 0) > limit) fail(413, "too_large", "Bundle is too large.");
        const vh = req.headers.get("x-set-version") ?? "";
        if (!/^\d{1,15}$/.test(vh) || Number(vh) < 1) fail(400, "bad_version", "X-Set-Version must be a positive integer.");
        const version = Number(vh);
        let name = "";
        try {
          name = decodeURIComponent(req.headers.get("x-set-name") ?? "").trim();
        } catch {
          fail(400, "bad_name", "X-Set-Name must be URI-encoded.");
        }
        if (!name || name.length > 200) fail(400, "bad_name", "X-Set-Name is required (max 200 characters).");
        const bytes = await req.arrayBuffer();
        if (bytes.byteLength > limit) fail(413, "too_large", "Bundle is too large.");
        if (bytes.byteLength === 0) fail(400, "empty_body", "Bundle is empty.");
        const prev = await env.DB.prepare("SELECT max(version, change_version) AS version FROM sets WHERE choir_id = ? AND id = ?")
          .bind(choirId, setId)
          .first<{ version: number }>();
        if (prev && version <= prev.version)
          fail(409, "version_conflict", `Version must be higher than ${prev.version}.`);
        const sha = await sha256Hex(bytes);
        await store(env).put(r2Key(choirId, setId), bytes, { version: String(version), sha256: sha });
        await env.DB.prepare(
          `INSERT INTO sets (choir_id, id, name, version, sha256, size, updated) VALUES (?, ?, ?, ?, ?, ?, ?)
           ON CONFLICT (choir_id, id) DO UPDATE SET name = excluded.name, version = excluded.version,
           sha256 = excluded.sha256, size = excluded.size, updated = excluded.updated, deleted = 0, change = NULL`,
        )
          .bind(choirId, setId, name, version, sha, bytes.byteLength, now())
          .run();
        return json({ set_id: setId, version, sha256: sha, size: bytes.byteLength });
      }
      if (m === "DELETE") {
        const c = await conductorOnly(req, env);
        await ownChoir(env, c, choirId);
        checkId(setId, "set");
        const res = await env.DB.prepare("DELETE FROM sets WHERE choir_id = ? AND id = ?").bind(choirId, setId).run();
        if (!res.meta.changes) fail(404, "not_found", "No such set.");
        await env.DB.prepare("DELETE FROM set_providers WHERE choir_id = ? AND set_id = ?").bind(choirId, setId).run();
        await store(env).delete(r2Key(choirId, setId));
        return json({ ok: true });
      }
    }
  }

  if (r.length === 1 && r[0] === "join" && m === "POST") return await join(req, env);
  // POST /v1/redeem: join with the invitation code instead of the link.
  if (r.length === 1 && r[0] === "redeem" && m === "POST") return await redeem(req, env);
  // COND-11: POST /v1/pass-join: join with the room's QR pass and a typed name.
  if (r.length === 1 && r[0] === "pass-join" && m === "POST") return await passJoin(req, env);

  if (r.length === 1 && r[0] === "me" && m === "GET") {
    const c = await caller(req, env);
    if (c.kind !== "member") return fail(403, "forbidden", "Only a member device key may do this.");
    const choir = await env.DB.prepare("SELECT name FROM choirs WHERE id = ?")
      .bind(c.member.choir_id)
      .first<{ name: string }>();
    return json({
      choir_id: c.member.choir_id,
      choir_name: choir?.name ?? "",
      member_id: c.member.id,
      name: c.member.name,
      part: c.member.part,
    });
  }

  return fail(404, "not_found", "No such route.");
}

interface InviteRow {
  id: string;
  choir_id: string;
  name: string;
  part: string;
  method: "password" | "code";
  token_hash: string;
  password_salt: string | null;
  password_hash: string | null;
  expires: number;
  used: number;
  failures: number;
}

function secretAndDevice(body: Record<string, unknown>) {
  const secret = typeof body.secret === "string" ? body.secret.trim() : "";
  if (!secret) fail(400, "missing_field", 'Field "secret" is required.');
  if (secret.length > 200) fail(400, "bad_field", 'Field "secret" is too long.');
  const deviceName = str(body, "device_name", 100, false) || "device";
  return { secret, deviceName };
}

async function join(req: Request, env: Env): Promise<Response> {
  const body = await readJson(req);
  const inviteId = checkId(str(body, "invite_id", 64), "invite");
  const token = str(body, "token", 100);
  const { secret, deviceName } = secretAndDevice(body);
  const inv = await env.DB.prepare("SELECT * FROM invites WHERE id = ?").bind(inviteId).first<InviteRow>();
  if (!inv) return fail(404, "not_found", "No such invite.");
  if (!timingSafeEqual(await sha256Hex(token), inv.token_hash)) fail(401, "bad_token", "The link is not valid.");
  return await admit(env, inv, secret, deviceName);
}

async function redeem(req: Request, env: Env): Promise<Response> {
  const body = await readJson(req);
  const code = normalizeInviteCode(str(body, "code", 40));
  if (!/^[A-Z0-9]{8}$/.test(code)) fail(400, "bad_field", "An invitation code has 8 letters and digits.");
  const { secret, deviceName } = secretAndDevice(body);
  const inv = await env.DB.prepare("SELECT * FROM invites WHERE code_hash = ?")
    .bind(await sha256Hex(code))
    .first<InviteRow>();
  if (!inv) return fail(404, "not_found", "No invitation has this code. Check the letters.");
  return await admit(env, inv, secret, deviceName);
}

interface ChoirJoinRow {
  id: string;
  name: string;
  rehearsal_secret: string;
  code_step: number;
  conductor_name: string;
  public_key: string;
  conductor_id: string;
}

/** COND-11: a pass is "v1.<choir>.<exp>.<sig>", the conductor's Ed25519
 * signature over "choirbird-join-pass\n<choir>\n<exp>". ConductorBird shows
 * it as a QR code that changes with the rehearsal code, so it is valid at
 * most two code steps (plus a minute for slow clocks). */
async function passJoin(req: Request, env: Env): Promise<Response> {
  const body = await readJson(req);
  const pass = str(body, "pass", 300);
  const name = str(body, "name");
  const part = str(body, "part", 100, false);
  const deviceName = str(body, "device_name", 100, false) || "device";
  const m = /^v1\.([A-Za-z0-9_-]{1,64})\.(\d{1,12})\.([A-Za-z0-9_-]{86})$/.exec(pass);
  if (!m) fail(400, "bad_field", "This is not a ChoirBird join code.");
  const [, choirId, expS, sig] = m!;
  const exp = Number(expS);
  const choir = await env.DB.prepare(
    `SELECT ch.id, ch.name, ch.rehearsal_secret, ch.code_step, co.name AS conductor_name, co.public_key, co.id AS conductor_id
     FROM choirs ch JOIN conductors co ON co.id = ch.conductor_id WHERE ch.id = ?`,
  )
    .bind(choirId)
    .first<ChoirJoinRow>();
  if (!choir) return fail(404, "not_found", "No such choir.");
  if (exp < now()) fail(410, "expired", "This join code has expired. Scan the one on the screen now.");
  if (exp > now() + 2 * choir.code_step + 60) fail(400, "bad_pass", "This join code is not valid.");
  // COND-16: signed by any of the conductor's signed-in Macs.
  const keys = await activeKeys(env, choir.conductor_id, choir.public_key);
  let signed = false;
  for (const k of keys) if (await verifyEd25519(k, `choirbird-join-pass\n${choirId}\n${exp}`, sig)) signed = true;
  if (!signed) fail(401, "bad_pass", "This join code is not valid.");
  const memberId = newId();
  const deviceKey = newToken();
  await env.DB.prepare(
    "INSERT INTO members (id, choir_id, name, part, device_name, key_hash, joined, via) VALUES (?, ?, ?, ?, ?, ?, ?, 'qr')",
  )
    .bind(memberId, choir.id, name, part, deviceName, await sha256Hex(deviceKey), now())
    .run();
  return json({
    choir_id: choir.id,
    choir_name: choir.name,
    conductor_name: choir.conductor_name,
    conductor_key: keys[0],
    conductor_keys: keys,
    member_id: memberId,
    name,
    part,
    device_key: deviceKey,
  });
}

/** The second factor, then a new member device. Shared by /join and /redeem. */
async function admit(env: Env, inv: InviteRow, secret: string, deviceName: string): Promise<Response> {
  const inviteId = inv.id;
  if (inv.failures >= MAX_FAILURES) fail(423, "locked", "Too many wrong answers. Ask the conductor for a new invite.");
  if (inv.used) fail(410, "used", "This invite has already been used.");
  if (inv.expires < now()) fail(410, "expired", "This invite has expired.");

  const choir = await env.DB.prepare(
    `SELECT ch.id, ch.name, ch.rehearsal_secret, ch.code_step, co.name AS conductor_name, co.public_key, co.id AS conductor_id
     FROM choirs ch JOIN conductors co ON co.id = ch.conductor_id WHERE ch.id = ?`,
  )
    .bind(inv.choir_id)
    .first<ChoirJoinRow>();
  if (!choir) return fail(404, "not_found", "The choir no longer exists.");

  const ok =
    inv.method === "password"
      ? timingSafeEqual(await pbkdf2(secret, inv.password_salt ?? ""), inv.password_hash ?? "")
      : await verifyTotp(base32Decode(choir.rehearsal_secret), secret.replace(/\s/g, ""), now(), choir.code_step);
  if (!ok) {
    const res = await env.DB.prepare("UPDATE invites SET failures = failures + 1 WHERE id = ? RETURNING failures")
      .bind(inviteId)
      .first<{ failures: number }>();
    if ((res?.failures ?? 0) >= MAX_FAILURES)
      fail(423, "locked", "Too many wrong answers. Ask the conductor for a new invite.");
    fail(401, "bad_secret", inv.method === "password" ? "Wrong password." : "Wrong rehearsal code.");
  }

  const claim = await env.DB.prepare("UPDATE invites SET used = 1 WHERE id = ? AND used = 0").bind(inviteId).run();
  if (!claim.meta.changes) fail(410, "used", "This invite has already been used.");

  const keys = await activeKeys(env, choir.conductor_id, choir.public_key);
  const memberId = newId();
  const deviceKey = newToken();
  await env.DB.prepare(
    "INSERT INTO members (id, choir_id, name, part, device_name, key_hash, joined) VALUES (?, ?, ?, ?, ?, ?, ?)",
  )
    .bind(memberId, choir.id, inv.name, inv.part, deviceName, await sha256Hex(deviceKey), now())
    .run();
  return json({
    choir_id: choir.id,
    choir_name: choir.name,
    conductor_name: choir.conductor_name,
    conductor_key: keys[0],
    conductor_keys: keys,
    member_id: memberId,
    name: inv.name,
    part: inv.part,
    device_key: deviceKey,
  });
}

// ------------------------------------------------------------ COND-16

function isOwner(c: Conductor): boolean {
  return c.device_email === c.owner_email;
}

/** The Ed25519 keys of the account's signed-in Macs, `primary` (the key
 *  the account was made with) first while it is still signed in. */
async function activeKeys(env: Env, conductorId: string, primary?: string): Promise<string[]> {
  const rows = await env.DB.prepare("SELECT public_key FROM devices WHERE conductor_id = ? AND revoked = 0 ORDER BY created")
    .bind(conductorId)
    .all<{ public_key: string }>();
  const keys = [...new Set(rows.results.map((r) => r.public_key))];
  if (primary && keys.includes(primary)) return [primary, ...keys.filter((k) => k !== primary)];
  return keys;
}

/** Seats of an account: 3 with a plan; no limit for the operator's free
 *  plan and for registration-code accounts (no plan). */
async function seatLimit(env: Env, conductorId: string): Promise<number | null> {
  const e = await env.DB.prepare("SELECT source FROM entitlements WHERE conductor_id = ?").bind(conductorId).first<{ source: string }>();
  if (!e || e.source === "owner_free") return null;
  return SEATS;
}

/** Seats taken: each signed-in Mac of the owner, and each score admin
 *  (one seat per admin, or one per signed-in Mac if they use more). */
async function seatsUsed(env: Env, conductorId: string): Promise<number> {
  const r = await env.DB.prepare(
    `SELECT
       (SELECT COUNT(*) FROM devices d JOIN conductors c ON c.id = d.conductor_id
          WHERE d.conductor_id = ?1 AND d.revoked = 0 AND d.email = lower(c.email))
     + (SELECT COALESCE(SUM(MAX(1, (SELECT COUNT(*) FROM devices d
          WHERE d.conductor_id = ?1 AND d.revoked = 0 AND d.email = a.email))), 0)
          FROM score_admins a WHERE a.conductor_id = ?1) AS used`,
  )
    .bind(conductorId)
    .first<{ used: number }>();
  return r?.used ?? 0;
}

async function seatView(env: Env, c: Conductor) {
  const admins = await env.DB.prepare(
    `SELECT a.email, a.added, (SELECT COUNT(*) FROM devices d WHERE d.conductor_id = a.conductor_id AND d.revoked = 0 AND d.email = a.email) AS devices
     FROM score_admins a WHERE a.conductor_id = ? ORDER BY a.added`,
  )
    .bind(c.id)
    .all<{ email: string; added: number; devices: number }>();
  return {
    owner: c.owner_email,
    role: isOwner(c) ? "owner" : "admin",
    seats: await seatLimit(env, c.id),
    used: await seatsUsed(env, c.id),
    admins: admins.results,
  };
}

function sixDigits(): string {
  const b = randomBytes(4);
  const n = ((b[0] << 24) | (b[1] << 16) | (b[2] << 8) | b[3]) >>> 0;
  return String(n % 1_000_000).padStart(6, "0");
}

const codeHash = (id: string, code: string) => sha256Hex(`${id}:${code}`);
const base = (env: Env, url: URL) => (env.PUBLIC_URL || url.origin).replace(/\/+$/, "");

/** POST /v1/auth/start {email, device_pubkey, device_name?, lang?}: mail a
 *  sign-in link and code. The same answer for every address (no account
 *  enumeration); 429 after 5 mails per email or per IP in an hour. */
async function authStart(req: Request, env: Env, url: URL): Promise<Response> {
  const body = await readJson(req);
  const email = str(body, "email", 254).toLowerCase();
  if (!EMAIL_RE.test(email)) fail(400, "bad_field", "Invalid email.");
  const pubkey = str(body, "device_pubkey", 100);
  if (!PUBKEY_RE.test(pubkey)) fail(400, "bad_field", "device_pubkey must be a base64url Ed25519 key.");
  const deviceName = str(body, "device_name", 100, false) || "Mac";
  const lang = body.lang === "sv" ? "sv" : "en";
  const ipHash = await sha256Hex(`ip:${req.headers.get("cf-connecting-ip") ?? ""}`);
  const since = now() - 3600;
  const n = await env.DB.prepare(
    `SELECT (SELECT COUNT(*) FROM auth_requests WHERE email = ?1 AND source = 'mail' AND created > ?3) AS by_email,
            (SELECT COUNT(*) FROM auth_requests WHERE ip_hash = ?2 AND source = 'mail' AND created > ?3) AS by_ip`,
  )
    .bind(email, ipHash, since)
    .first<{ by_email: number; by_ip: number }>();
  if ((n?.by_email ?? 0) >= AUTH_PER_HOUR || (n?.by_ip ?? 0) >= AUTH_PER_HOUR)
    fail(429, "rate_limited", "Too many sign-in mails. Wait an hour, or use the newest mail you got.");
  const id = newId();
  const token = newToken();
  const code = sixDigits();
  await env.DB.prepare(
    `INSERT INTO auth_requests (id, email, device_name, device_pubkey, token_hash, code_hash, ip_hash, source, expires, created)
     VALUES (?, ?, ?, ?, ?, ?, ?, 'mail', ?, ?)`,
  )
    .bind(id, email, deviceName, pubkey, await sha256Hex(token), await codeHash(id, code), ipHash, now() + AUTH_TTL, now())
    .run();
  await sendMail(env, signInMail(email, `${base(env, url)}/a#${token}`, code, lang));
  return json({ ok: true, expires_in: AUTH_TTL }, 202);
}

interface AuthRow {
  id: string;
  email: string;
  device_name: string;
  device_pubkey: string;
  code_hash: string;
  expires: number;
  used: number;
  failures: number;
}

type Account = { id: string; name: string; owner: string };

/** The account an email signs in to: its own (by plan, then the oldest
 *  conductor with that email), else the account it is a score admin of. */
async function findAccount(env: Env, email: string): Promise<Account | null> {
  return (
    (await env.DB.prepare(
      "SELECT c.id, c.name, lower(c.email) AS owner FROM entitlements e JOIN conductors c ON c.id = e.conductor_id WHERE e.email = ?",
    )
      .bind(email)
      .first<Account>()) ??
    (await env.DB.prepare("SELECT id, name, lower(email) AS owner FROM conductors WHERE lower(email) = ? ORDER BY created LIMIT 1")
      .bind(email)
      .first<Account>()) ??
    // A plan bought for this email (not yet used) makes its own account.
    ((await env.DB.prepare("SELECT email FROM entitlements WHERE email = ? AND conductor_id IS NULL").bind(email).first())
      ? null
      : await env.DB.prepare(
          `SELECT c.id, c.name, lower(c.email) AS owner FROM score_admins a JOIN conductors c ON c.id = a.conductor_id
       WHERE a.email = ? ORDER BY a.added LIMIT 1`,
        )
          .bind(email)
          .first<Account>())
  );
}

/** POST /v1/auth/finish {token | email+code, device_pubkey, device_name?,
 *  name?}: a new device key for the account of the email. */
async function authFinish(req: Request, env: Env): Promise<Response> {
  const body = await readJson(req);
  const pubkey = str(body, "device_pubkey", 100);
  if (!PUBKEY_RE.test(pubkey)) fail(400, "bad_field", "device_pubkey must be a base64url Ed25519 key.");
  const token = str(body, "token", 100, false);
  let row: AuthRow | null;
  if (token) {
    row = await env.DB.prepare("SELECT * FROM auth_requests WHERE token_hash = ?").bind(await sha256Hex(token)).first<AuthRow>();
    if (!row) return fail(401, "bad_token", "This sign-in link is not valid. Ask for a new one.");
  } else {
    const email = str(body, "email", 254).toLowerCase();
    const code = str(body, "code", 20).replace(/\s/g, "");
    if (!/^\d{6}$/.test(code)) fail(400, "bad_field", "The code has 6 digits.");
    row = await env.DB.prepare("SELECT * FROM auth_requests WHERE email = ? AND used = 0 ORDER BY created DESC LIMIT 1")
      .bind(email)
      .first<AuthRow>();
    if (!row) return fail(401, "bad_code", "Wrong or old code. Ask for a new one.");
    if (row.failures >= MAX_FAILURES) fail(423, "locked", "Too many wrong codes. Ask for a new one.");
    if (row.device_pubkey && row.device_pubkey !== pubkey) fail(403, "wrong_device", "This code was asked for on another Mac.");
    if (!timingSafeEqual(await codeHash(row.id, code), row.code_hash)) {
      await env.DB.prepare("UPDATE auth_requests SET failures = failures + 1 WHERE id = ?").bind(row.id).run();
      fail(401, "bad_code", "Wrong or old code. Ask for a new one.");
    }
  }
  if (row!.used) fail(410, "used", "This sign-in link was already used. Ask for a new one.");
  if (row!.expires < now()) fail(410, "expired", "This sign-in link has expired. Ask for a new one.");
  if (row!.device_pubkey && row!.device_pubkey !== pubkey)
    fail(403, "wrong_device", "This link was asked for on another Mac. Open it there, or ask for a new one here.");
  const r = row!;
  const email = r.email;
  const deviceName = str(body, "device_name", 100, false) || r.device_name || "Mac";

  let account = await findAccount(env, email);
  if (account) {
    const limit = await seatLimit(env, account.id);
    if (limit !== null) {
      // This Mac signing in again replaces its old device row (no new seat).
      const n = await env.DB.prepare(
        `SELECT SUM(public_key = ?3) AS same, SUM(email = ?2 AND public_key != ?3) AS mine
         FROM devices WHERE conductor_id = ?1 AND revoked = 0`,
      )
        .bind(account.id, email, pubkey)
        .first<{ same: number | null; mine: number | null }>();
      const extra = email !== account.owner && (n?.mine ?? 0) === 0 ? 0 : 1;
      const same = email === account.owner || (n?.mine ?? 0) > 0 ? (n?.same ?? 0) : 0;
      if ((await seatsUsed(env, account.id)) - same + extra > limit)
        fail(409, "seats_full", `All ${limit} seats of this account are in use. Sign out another Mac in Settings, Account, Devices.`);
    }
  }
  const claim = await env.DB.prepare("UPDATE auth_requests SET used = 1 WHERE id = ? AND used = 0").bind(r.id).run();
  if (!claim.meta.changes) fail(410, "used", "This sign-in link was already used. Ask for a new one.");
  if (account)
    await env.DB.prepare("UPDATE devices SET revoked = 1 WHERE conductor_id = ? AND public_key = ? AND revoked = 0")
      .bind(account.id, pubkey)
      .run();

  if (!account) {
    // A new account. COND-14: its trial starts now, after the link worked.
    const id = newId();
    const name = str(body, "name", 200, false) || email.split("@")[0];
    await env.DB.prepare("INSERT INTO conductors (id, name, email, public_key, key_hash, created) VALUES (?, ?, ?, ?, ?, ?)")
      .bind(id, name, email, pubkey, `device:${id}`, now())
      .run();
    account = { id, name, owner: email };
  }
  if (email === account.owner) {
    const bound = await env.DB.prepare("UPDATE entitlements SET conductor_id = ? WHERE email = ? AND conductor_id IS NULL")
      .bind(account.id, email)
      .run();
    if (!bound.meta.changes)
      await env.DB.prepare(
        "INSERT OR IGNORE INTO entitlements (email, plan, source, expires, conductor_id, created, trial_used) VALUES (?, 'conductor', 'trial', ?, ?, ?, 1)",
      )
        .bind(email, now() + TRIAL_DAYS * 86400, account.id, now())
        .run();
  }
  const deviceId = newId();
  const key = newToken();
  await env.DB.prepare(
    "INSERT INTO devices (id, conductor_id, email, name, public_key, key_hash, created, last_seen) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
  )
    .bind(deviceId, account.id, email, deviceName, pubkey, await sha256Hex(key), now(), now())
    .run();
  return json({
    conductor_id: account.id,
    key,
    device_id: deviceId,
    email,
    account_email: account.owner,
    name: account.name,
    role: email === account.owner ? "owner" : "admin",
  });
}

/** COND-16: the thank-you page of a checkout from the website signs the
 *  buyer in: a one-time token for the email Stripe verified, shown as
 *  "Open in ConductorBird" and mailed. Not when bought inside the app
 *  (the session refers to a conductor) or for an old or unpaid session. */
async function checkoutSignIn(env: Env, url: URL, lang: "sv" | "en"): Promise<{ email: string; app: string | null } | null> {
  const sid = url.searchParams.get("session_id") ?? "";
  if (!/^cs_[A-Za-z0-9_]{10,200}$/.test(sid) || !(env.STRIPE_SECRET_KEY ?? "").trim()) return null;
  let s: any;
  try {
    s = await stripeGet(env, `/v1/checkout/sessions/${sid}`);
  } catch (e) {
    console.error(`checkout page: ${String(e)}`);
    return null;
  }
  if (s?.status !== "complete" || typeof s.created !== "number" || s.created < now() - 86400) return null;
  const ref = typeof s.client_reference_id === "string" ? s.client_reference_id : "";
  if (ref && (await env.DB.prepare("SELECT id FROM conductors WHERE id = ?").bind(ref).first())) return null;
  const email = String(s.customer_details?.email ?? s.metadata?.email ?? "").toLowerCase();
  if (!EMAIL_RE.test(email) || email.length > 254) return null;
  const id = `cs-${(await sha256Hex(sid)).slice(0, 32)}`;
  const seen = await env.DB.prepare("SELECT used FROM auth_requests WHERE id = ?").bind(id).first<{ used: number }>();
  // Shown once; a reload points to the mail (the token is only stored hashed).
  if (seen) return seen.used ? null : { email, app: null };
  const token = newToken();
  const code = sixDigits();
  await env.DB.prepare(
    `INSERT INTO auth_requests (id, email, device_name, device_pubkey, token_hash, code_hash, ip_hash, source, expires, created)
     VALUES (?, ?, 'Mac', '', ?, ?, '', 'checkout', ?, ?)`,
  )
    .bind(id, email, await sha256Hex(token), await codeHash(id, code), now() + AUTH_TTL, now())
    .run();
  const b = base(env, url);
  await sendMail(env, signInMail(email, `${b}/a#${token}`, code, lang));
  return { email, app: `conductorbird://signin?server=${encodeURIComponent(b)}&t=${token}` };
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    try {
      return await route(req, env);
    } catch (e) {
      if (e instanceof HttpError) return json({ error: e.code, message: e.message }, e.status);
      console.error(e);
      return json({ error: "internal", message: "Internal error." }, 500);
    }
  },
} satisfies ExportedHandler<Env>;
