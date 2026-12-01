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
import { checkoutForm, configured, planChange, signatureOk, stripePost, StripeError, type PlanChange, type StripeVars } from "./stripe";
import { checkoutPage, joinPage, passPage } from "./page";
import { bundleStore, type BundleStore } from "./store";

/** COND-15: STRIPE_SECRET_KEY and STRIPE_WEBHOOK_SECRET are wrangler
 *  secrets; the price ids are vars (docs/stripe.md). */
export interface Env extends StripeVars {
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

// Not exported: the Workers runtime refuses named exports from the main
// module that are not handlers (wrangler dev failed to start).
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

const now = () => Math.floor(Date.now() / 1000);

function checkId(v: string, what: string): string {
  if (!ID_RE.test(v)) fail(400, "bad_id", `Invalid ${what} id.`);
  return v;
}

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
  const c = await env.DB.prepare("SELECT id, name, public_key FROM conductors WHERE key_hash = ?")
    .bind(h)
    .first<Conductor>();
  if (c) return { kind: "conductor", conductor: c };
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
    const sv = /^sv\b/i.test(req.headers.get("accept-language") ?? "");
    return new Response(checkoutPage(parts[1] as "done" | "cancel" | "return", sv ? "sv" : "en"), { headers: htmlHeaders });
  }

  if (parts[0] !== "v1") fail(404, "not_found", "No such route.");
  const r = parts.slice(1);

  // POST /v1/conductors
  if (r.length === 1 && r[0] === "conductors" && m === "POST") {
    const body = await readJson(req);
    const code = typeof body.registration_code === "string" ? body.registration_code.trim() : "";
    const name = str(body, "name");
    const email = str(body, "email", 254);
    if (!/^[^\s@]+@[^\s@]+$/.test(email)) fail(400, "bad_field", "Invalid email.");
    const publicKey = str(body, "public_key", 100);
    if (!/^[A-Za-z0-9_-]{43}$/.test(publicKey)) fail(400, "bad_field", "public_key must be a base64url Ed25519 key.");
    const id = newId();
    const key = newToken();
    // The operator's code, or an unused plan for this email.
    let plan = false;
    if (code) {
      if (!env.REGISTRATION_CODE || !timingSafeEqual(code, env.REGISTRATION_CODE))
        fail(401, "bad_registration_code", "Wrong registration code.");
    } else {
      const taken = await env.DB.prepare(
        "UPDATE entitlements SET conductor_id = ? WHERE email = ? AND conductor_id IS NULL AND (expires IS NULL OR expires > ?)",
      )
        .bind(id, email.toLowerCase(), now())
        .run();
      // COND-14: an email never seen before gets one free 90-day trial.
      if (!taken.meta.changes) {
        const trial = await env.DB.prepare(
          "INSERT OR IGNORE INTO entitlements (email, plan, source, expires, conductor_id, created, trial_used) VALUES (?, 'conductor', 'trial', ?, ?, ?, 1)",
        )
          .bind(email.toLowerCase(), now() + TRIAL_DAYS * 86400, id, now())
          .run();
        if (trial.meta.changes) taken.meta.changes = 1;
      }
      if (!taken.meta.changes) {
        const e = await env.DB.prepare("SELECT conductor_id, expires FROM entitlements WHERE email = ?")
          .bind(email.toLowerCase())
          .first<{ conductor_id: string | null; expires: number | null }>();
        if (e?.conductor_id) fail(409, "plan_used", "This email's plan is already connected to a ConductorBird.");
        if (e) fail(402, "plan_expired", "This email's conductor plan has expired.");
        fail(402, "no_plan", "No conductor plan for this email. Buy one, or type a registration code.");
      }
      plan = true;
    }
    try {
      await env.DB.prepare(
        "INSERT INTO conductors (id, name, email, public_key, key_hash, created) VALUES (?, ?, ?, ?, ?, ?)",
      )
        .bind(id, name, email, publicKey, await sha256Hex(key), now())
        .run();
    } catch (e) {
      // Give the plan back if the account could not be made.
      if (plan)
        await env.DB.prepare("UPDATE entitlements SET conductor_id = NULL WHERE conductor_id = ?").bind(id).run();
      throw e;
    }
    return json({ conductor_id: id, key }, 201);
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
         cancel_at_period_end, stripe_customer IS NOT NULL AS manage FROM entitlements WHERE conductor_id = ?`,
    )
      .bind(c.id)
      .first<{ email: string; plan: string; source: string; expires: number | null }>();
    // COND-14: the app shows the test purchase only when it would work.
    const simulation = (who: string | null) => !!who && simulatedFor(env, who);
    if (e)
      return json({
        ...e,
        cancel_at_period_end: !!(e as Record<string, unknown>).cancel_at_period_end,
        manage: !!(e as Record<string, unknown>).manage,
        simulation: simulation(e.email),
      });
    const me = await env.DB.prepare("SELECT email FROM conductors WHERE id = ?").bind(c.id).first<{ email: string }>();
    return json({
      email: me?.email ?? null,
      plan: null,
      source: "code",
      expires: null,
      period: null,
      status: null,
      cancel_at_period_end: false,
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
      const rows = await env.DB.prepare("SELECT id AS choir_id, name, code_step FROM choirs WHERE conductor_id = ? ORDER BY created")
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
      env.DB.prepare("DELETE FROM invites WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM members WHERE choir_id = ?").bind(choirId),
      env.DB.prepare("DELETE FROM choirs WHERE id = ?").bind(choirId),
    ]);
    return json({ ok: true });
  }

  if (r[0] === "choirs" && r.length >= 3) {
    const choirId = p(2);
    const sub = r[2];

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
      const res = await env.DB.prepare("UPDATE members SET revoked = 1 WHERE id = ? AND choir_id = ?")
        .bind(checkId(p(4), "member"), choirId)
        .run();
      if (!res.meta.changes) fail(404, "not_found", "No such member.");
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
      const rows = await env.DB.prepare(
        "SELECT id AS set_id, name, version, sha256, size, updated FROM sets WHERE choir_id = ? ORDER BY name",
      )
        .bind(choirId)
        .all();
      return json(rows.results);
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
        const prev = await env.DB.prepare("SELECT version FROM sets WHERE choir_id = ? AND id = ?")
          .bind(choirId, setId)
          .first<{ version: number }>();
        if (prev && version <= prev.version)
          fail(409, "version_conflict", `Version must be higher than ${prev.version}.`);
        const sha = await sha256Hex(bytes);
        await store(env).put(r2Key(choirId, setId), bytes, { version: String(version), sha256: sha });
        await env.DB.prepare(
          `INSERT INTO sets (choir_id, id, name, version, sha256, size, updated) VALUES (?, ?, ?, ?, ?, ?, ?)
           ON CONFLICT (choir_id, id) DO UPDATE SET name = excluded.name, version = excluded.version,
           sha256 = excluded.sha256, size = excluded.size, updated = excluded.updated`,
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
    `SELECT ch.id, ch.name, ch.rehearsal_secret, ch.code_step, co.name AS conductor_name, co.public_key
     FROM choirs ch JOIN conductors co ON co.id = ch.conductor_id WHERE ch.id = ?`,
  )
    .bind(choirId)
    .first<ChoirJoinRow>();
  if (!choir) return fail(404, "not_found", "No such choir.");
  if (exp < now()) fail(410, "expired", "This join code has expired. Scan the one on the screen now.");
  if (exp > now() + 2 * choir.code_step + 60) fail(400, "bad_pass", "This join code is not valid.");
  if (!(await verifyEd25519(choir.public_key, `choirbird-join-pass\n${choirId}\n${exp}`, sig)))
    fail(401, "bad_pass", "This join code is not valid.");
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
    conductor_key: choir.public_key,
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
    `SELECT ch.id, ch.name, ch.rehearsal_secret, ch.code_step, co.name AS conductor_name, co.public_key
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
    conductor_key: choir.public_key,
    member_id: memberId,
    name: inv.name,
    part: inv.part,
    device_key: deviceKey,
  });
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
