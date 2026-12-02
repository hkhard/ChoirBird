// COND-15: Stripe Managed Payments (Stripe is merchant of record) for
// conductor plans. Plain fetch to the Stripe API (form encoded) and WebCrypto
// webhook signatures: no SDK. Replaces Lemon Squeezy (COND-14), which shuts
// down 2027-03-31. The 90-day trial stays ours: no Stripe trial, no card at
// signup.

export type Period = "monthly" | "yearly";

export interface StripeVars {
  /** Wrangler secret. sk_test_... until the owner switches to live. */
  STRIPE_SECRET_KEY?: string;
  /** Wrangler secret. whsec_... of the webhook endpoint. */
  STRIPE_WEBHOOK_SECRET?: string;
  STRIPE_PRICE_MONTHLY?: string;
  STRIPE_PRICE_YEARLY?: string;
}

const PRICE_RE = /^price_[A-Za-z0-9]{1,100}$/;

export function priceOf(vars: StripeVars, period: Period): string | null {
  const p = ((period === "monthly" ? vars.STRIPE_PRICE_MONTHLY : vars.STRIPE_PRICE_YEARLY) ?? "").trim();
  return PRICE_RE.test(p) ? p : null;
}

/** Which plan a price id is (null when unknown). */
export function periodOf(vars: StripeVars, price: unknown): Period | null {
  const p = typeof price === "string" ? price : "";
  if (!p) return null;
  if (p === (vars.STRIPE_PRICE_MONTHLY ?? "").trim()) return "monthly";
  if (p === (vars.STRIPE_PRICE_YEARLY ?? "").trim()) return "yearly";
  return null;
}

export function configured(vars: StripeVars): boolean {
  return !!(vars.STRIPE_SECRET_KEY ?? "").trim() && !!priceOf(vars, "monthly") && !!priceOf(vars, "yearly");
}

export interface CheckoutInput {
  period: Period;
  email: string;
  /** Conductor id, or the email when there is no account yet. */
  reference: string;
  /** Stripe customer from an earlier subscription, reused. */
  customer: string | null;
  publicUrl: string;
}

/** Form fields of POST /v1/checkout/sessions, or null when not configured. */
export function checkoutForm(vars: StripeVars, i: CheckoutInput): URLSearchParams | null {
  const price = priceOf(vars, i.period);
  if (!price || !(vars.STRIPE_SECRET_KEY ?? "").trim()) return null;
  const base = i.publicUrl.replace(/\/+$/, "");
  const f = new URLSearchParams();
  f.set("mode", "subscription");
  f.set("managed_payments[enabled]", "true");
  f.set("line_items[0][price]", price);
  f.set("line_items[0][quantity]", "1");
  if (i.customer) f.set("customer", i.customer);
  else f.set("customer_email", i.email);
  f.set("client_reference_id", i.reference);
  f.set("metadata[email]", i.email);
  // Subscription events carry the email too, whatever order they come in.
  f.set("subscription_data[metadata][email]", i.email);
  f.set("success_url", `${base}/checkout/done?session_id={CHECKOUT_SESSION_ID}`);
  f.set("cancel_url", `${base}/checkout/cancel`);
  return f;
}

export class StripeError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

/** POST a form to the Stripe API. The secret never leaves this call. */
export async function stripePost(vars: StripeVars, path: string, form: URLSearchParams): Promise<any> {
  const res = await fetch(`https://api.stripe.com${path}`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${(vars.STRIPE_SECRET_KEY ?? "").trim()}`,
      "content-type": "application/x-www-form-urlencoded",
    },
    body: form.toString(),
  });
  let body: any = null;
  try {
    body = await res.json();
  } catch {
    body = null;
  }
  if (!res.ok) throw new StripeError(res.status, String(body?.error?.message ?? `Stripe answered ${res.status}`));
  return body;
}

function hex(b: ArrayBuffer): string {
  return [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
}

export async function hmacHex(secret: string, data: Uint8Array): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return hex(await crypto.subtle.sign("HMAC", key, data));
}

function sameHex(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return d === 0;
}

/** Seconds a signature stays valid (Stripe's default tolerance). */
export const TOLERANCE = 300;

/** Checks Stripe-Signature: t=<unix>,v1=<hex HMAC-SHA256 of "t.body">.
 *  Any of several v1 values may match (secret rolling). No secret: never. */
export async function signatureOk(
  secret: string | undefined,
  body: Uint8Array,
  header: string | null,
  nowS: number,
): Promise<boolean> {
  if (!secret || !header || header.length > 2000) return false;
  let t = "";
  const v1: string[] = [];
  for (const part of header.split(",")) {
    const i = part.indexOf("=");
    if (i < 0) continue;
    const k = part.slice(0, i).trim();
    const v = part.slice(i + 1).trim();
    if (k === "t") t = v;
    else if (k === "v1") v1.push(v.toLowerCase());
  }
  if (!/^\d{1,12}$/.test(t) || !v1.length) return false;
  if (Math.abs(nowS - Number(t)) > TOLERANCE) return false;
  const prefix = new TextEncoder().encode(`${t}.`);
  const signed = new Uint8Array(prefix.length + body.length);
  signed.set(prefix);
  signed.set(body, prefix.length);
  const want = await hmacHex(secret, signed);
  let ok = false;
  for (const s of v1) ok = sameHex(want, s) || ok;
  return ok;
}

/** Seconds a running subscription is honoured after its period end, so the
 *  plan does not lapse in the minutes before Stripe reports the renewal. */
export const RENEW_GRACE = 2 * 86400;

const EMAIL_RE = /^[^\s@]+@[^\s@]+$/;
const cleanEmail = (v: unknown): string | null => {
  const e = typeof v === "string" ? v.trim().toLowerCase() : "";
  return EMAIL_RE.test(e) && e.length <= 254 ? e : null;
};
const sid = (v: any, prefix: string): string | null => {
  const s = typeof v === "string" ? v : typeof v?.id === "string" ? v.id : "";
  return new RegExp(`^${prefix}_[A-Za-z0-9]{1,250}$`).test(s) ? s : null;
};

export interface PlanChange {
  kind: "checkout" | "subscription";
  /** From metadata or the checkout; null: look up by customer id. */
  email: string | null;
  /** Conductor id from client_reference_id, when it is one. */
  conductor: string | null;
  customer: string | null;
  subscription: string | null;
  /** Subscription events only. */
  status: string | null;
  /** Unix seconds the plan runs until (subscription events only). */
  expires: number | null;
  period: Period | null;
  cancelAtPeriodEnd: boolean;
  /** event.created, to drop events older than the one applied. */
  created: number;
}

const ENDED = new Set(["canceled", "unpaid", "incomplete_expired"]);
const RUNNING = new Set(["active", "trialing", "past_due"]);

/** What a webhook event means for a plan, or null when it is ignored. */
export function planChange(vars: StripeVars, event: any, nowS: number): PlanChange | null {
  const type = String(event?.type ?? "");
  const o = event?.data?.object ?? {};
  const created = Number.isFinite(event?.created) ? Number(event.created) : nowS;
  if (type === "checkout.session.completed") {
    if (o.object !== "checkout.session" || o.mode !== "subscription") return null;
    const ref = typeof o.client_reference_id === "string" ? o.client_reference_id : "";
    return {
      kind: "checkout",
      email: cleanEmail(o.metadata?.email) ?? cleanEmail(ref) ?? cleanEmail(o.customer_details?.email) ?? cleanEmail(o.customer_email),
      conductor: /^[A-Za-z0-9_-]{1,64}$/.test(ref) && !ref.includes("@") ? ref : null,
      customer: sid(o.customer, "cus"),
      subscription: sid(o.subscription, "sub"),
      status: null,
      expires: null,
      period: null,
      cancelAtPeriodEnd: false,
      created,
    };
  }
  if (
    type === "customer.subscription.created" ||
    type === "customer.subscription.updated" ||
    type === "customer.subscription.deleted"
  ) {
    if (o.object !== "subscription") return null;
    const status = String(o.status ?? "");
    const item = o.items?.data?.[0] ?? {};
    // current_period_end moved onto the items in newer API versions.
    const endRaw = item.current_period_end ?? o.current_period_end;
    const end = Number.isFinite(endRaw) ? Number(endRaw) : null;
    const cancelAt = Number.isFinite(o.cancel_at) ? Number(o.cancel_at) : null;
    const cape = o.cancel_at_period_end === true || cancelAt !== null;
    let expires: number | null;
    if (type === "customer.subscription.deleted" || ENDED.has(status)) {
      const ended = Number.isFinite(o.ended_at) ? Number(o.ended_at) : nowS;
      expires = Math.min(ended, nowS);
    } else if (RUNNING.has(status)) {
      if (cape) expires = cancelAt ?? end;
      else expires = end === null ? null : end + RENEW_GRACE;
    } else return null; // incomplete, paused: nothing to grant yet.
    if (expires === null) return null;
    return {
      kind: "subscription",
      email: cleanEmail(o.metadata?.email),
      conductor: null,
      customer: sid(o.customer, "cus"),
      subscription: sid(o.id, "sub"),
      status: type === "customer.subscription.deleted" ? "canceled" : status,
      expires,
      period: periodOf(vars, item.price?.id ?? item.plan?.id),
      cancelAtPeriodEnd: cape,
      created,
    };
  }
  return null;
}

/** COND-16: GET from the Stripe API (a Checkout Session for the thank-you page). */
export async function stripeGet(vars: StripeVars, path: string): Promise<any> {
  const res = await fetch(`https://api.stripe.com${path}`, {
    headers: { authorization: `Bearer ${(vars.STRIPE_SECRET_KEY ?? "").trim()}` },
  });
  let body: any = null;
  try {
    body = await res.json();
  } catch {
    body = null;
  }
  if (!res.ok) throw new StripeError(res.status, String(body?.error?.message ?? `Stripe answered ${res.status}`));
  return body;
}

/** COND-17: DELETE in the Stripe API (cancel a subscription now). */
export async function stripeDelete(vars: StripeVars, path: string): Promise<any> {
  const res = await fetch(`https://api.stripe.com${path}`, {
    method: "DELETE",
    headers: { authorization: `Bearer ${(vars.STRIPE_SECRET_KEY ?? "").trim()}` },
  });
  let body: any = null;
  try {
    body = await res.json();
  } catch {
    body = null;
  }
  if (!res.ok) throw new StripeError(res.status, String(body?.error?.message ?? `Stripe answered ${res.status}`));
  return body;
}

/** COND-17: days after the first purchase in which a cancel is refunded. */
export const GRACE_DAYS = 30;

/** COND-17: the payment of a subscription's latest invoice (what a refund
 *  goes back against). */
export async function paidIntent(vars: StripeVars, sub: string): Promise<{ id: string; amount: number; currency: string }> {
  const s = await stripeGet(vars, `/v1/subscriptions/${encodeURIComponent(sub)}`);
  const inv = typeof s?.latest_invoice === "string" ? s.latest_invoice : s?.latest_invoice?.id;
  if (typeof inv !== "string") throw new StripeError(404, "no invoice");
  const ps = await stripeGet(vars, `/v1/invoice_payments?invoice=${encodeURIComponent(inv)}&status=paid&limit=1`);
  const p = ps?.data?.[0];
  const id = p?.payment?.payment_intent;
  const amount = Number(p?.amount_paid);
  if (typeof id !== "string" || !Number.isFinite(amount) || amount <= 0) throw new StripeError(404, "no paid payment");
  return { id, amount, currency: String(p?.currency ?? "") };
}
