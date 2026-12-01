// COND-14: Lemon Squeezy (merchant of record) for conductor plans.
// Hosted checkout links (no API key) and webhook parsing. The webhook
// signature is HMAC-SHA256 of the raw body, hex, in the X-Signature header.

export type Period = "monthly" | "yearly";

export interface LemonVars {
  LEMONSQUEEZY_STORE?: string;
  LEMONSQUEEZY_VARIANT_MONTHLY?: string;
  LEMONSQUEEZY_VARIANT_YEARLY?: string;
}

/** The hosted checkout URL for a plan, or null when the vars are not set. */
export function checkoutUrl(vars: LemonVars, period: Period, email: string): string | null {
  const store = (vars.LEMONSQUEEZY_STORE ?? "").trim();
  const variant = ((period === "monthly" ? vars.LEMONSQUEEZY_VARIANT_MONTHLY : vars.LEMONSQUEEZY_VARIANT_YEARLY) ?? "").trim();
  if (!/^[a-z0-9-]{1,63}$/.test(store) || !variant || !/^[A-Za-z0-9-]{1,80}$/.test(variant)) return null;
  const q = new URLSearchParams();
  q.set("checkout[email]", email);
  q.set("checkout[custom][email]", email);
  return `https://${store}.lemonsqueezy.com/checkout/buy/${variant}?${q.toString()}`;
}

/** Which plan a variant id is (null when unknown). */
export function periodOf(vars: LemonVars, variant: unknown, name: unknown): Period | null {
  const v = variant == null ? "" : String(variant);
  if (v && v === (vars.LEMONSQUEEZY_VARIANT_MONTHLY ?? "").trim()) return "monthly";
  if (v && v === (vars.LEMONSQUEEZY_VARIANT_YEARLY ?? "").trim()) return "yearly";
  const n = typeof name === "string" ? name.toLowerCase() : "";
  if (/year|år/.test(n)) return "yearly";
  if (/month|mån/.test(n)) return "monthly";
  return null;
}

function hex(b: ArrayBuffer): string {
  return [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
}

export async function hmacHex(secret: string, body: Uint8Array): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return hex(await crypto.subtle.sign("HMAC", key, body));
}

/** Constant-time check of the X-Signature header. No secret: never valid. */
export async function signatureOk(secret: string | undefined, body: Uint8Array, header: string | null): Promise<boolean> {
  if (!secret || !header) return false;
  const want = await hmacHex(secret, body);
  const got = header.trim().toLowerCase();
  if (got.length !== want.length) return false;
  let d = 0;
  for (let i = 0; i < want.length; i++) d |= want.charCodeAt(i) ^ got.charCodeAt(i);
  return d === 0;
}

const SUB_EVENTS = new Set([
  "subscription_created",
  "subscription_updated",
  "subscription_resumed",
  "subscription_cancelled",
  "subscription_expired",
  "subscription_unpaused",
  "subscription_paused",
]);

/** Seconds a running subscription is honoured after its renews_at. */
export const RENEW_GRACE = 2 * 86400;

export interface PlanChange {
  email: string;
  subscription: string;
  status: string;
  /** Unix seconds the plan runs until. */
  expires: number;
  period: Period | null;
  portal: string | null;
}

const secs = (iso: unknown): number | null => {
  if (typeof iso !== "string") return null;
  const t = Date.parse(iso);
  return Number.isFinite(t) ? Math.floor(t / 1000) : null;
};

/** What a webhook means for a plan, or null when it is ignored. */
export function planChange(vars: LemonVars, event: string, payload: any, nowS: number): PlanChange | null {
  const data = payload?.data ?? {};
  const a = data.attributes ?? {};
  const custom = payload?.meta?.custom_data ?? {};
  const email = String((typeof custom.email === "string" && custom.email) || a.user_email || "").trim().toLowerCase();
  if (!/^[^\s@]+@[^\s@]+$/.test(email) || email.length > 254) return null;
  const portalRaw = a.urls?.customer_portal;
  const portal = typeof portalRaw === "string" && /^https:\/\/[a-z0-9.-]*lemonsqueezy\.com\//.test(portalRaw) ? portalRaw : null;
  if (SUB_EVENTS.has(event)) {
    if (data.type !== "subscriptions") return null;
    const status = String(a.status ?? "");
    let expires: number | null;
    if (event === "subscription_expired" || status === "expired") expires = nowS;
    else if (event === "subscription_cancelled" || status === "cancelled") expires = secs(a.ends_at) ?? secs(a.renews_at) ?? nowS;
    else {
      // Running: until the next renewal, plus a short grace so the plan does
      // not lapse in the minutes before Lemon Squeezy reports the payment.
      const r = secs(a.renews_at) ?? secs(a.ends_at);
      expires = r === null ? null : r + RENEW_GRACE;
    }
    if (expires === null) return null;
    return {
      email,
      subscription: String(data.id ?? ""),
      status: status || event.replace("subscription_", ""),
      expires,
      period: periodOf(vars, a.variant_id, a.variant_name),
      portal,
    };
  }
  if (event === "subscription_payment_success") {
    // An invoice: no renews_at here (subscription_updated brings it). As a
    // safety net the plan runs at least one more billing period from now.
    if (data.type !== "subscription-invoices") return null;
    return {
      email,
      subscription: String(a.subscription_id ?? ""),
      status: "active",
      expires: -1,
      period: null,
      portal,
    };
  }
  return null;
}
