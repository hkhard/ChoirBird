// COND-20: wake-up pushes. When a member cannot reach any device that has a
// set, the server nudges those devices (APNs on iOS, FCM on Android) so the
// app wakes briefly and serves the set peer to peer. A push carries only
// ids (choir, set), never score content.
//
// Secrets (cf workers secrets update, never in git):
//   APNS_KEY      the .p8 key (PEM text), APNS_KEY_ID, APNS_TEAM_ID
//   FCM_SERVICE_ACCOUNT  the Firebase service account JSON
// Without them a platform is skipped.

export interface PushEnv {
  APNS_KEY?: string;
  APNS_KEY_ID?: string;
  APNS_TEAM_ID?: string;
  FCM_SERVICE_ACCOUNT?: string;
}

export type Platform = "apns" | "apns-sandbox" | "fcm";
export const PLATFORMS: Platform[] = ["apns", "apns-sandbox", "fcm"];
export const APNS_TOPIC = "se.nikielhard.choirbird";

export interface Wake {
  choir: string;
  set: string;
}

/** "sent", "gone" (the token is dead: forget it), or "failed"/"skipped". */
export type Outcome = "sent" | "gone" | "failed" | "skipped";

const enc = new TextEncoder();
const b64url = (b: ArrayBuffer | Uint8Array) =>
  btoa(String.fromCharCode(...new Uint8Array(b as ArrayBuffer)))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
const b64urlJson = (o: unknown) => b64url(enc.encode(JSON.stringify(o)));

function pemBody(pem: string): ArrayBuffer {
  const s = pem.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "");
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

async function jwt(header: object, claims: object, key: CryptoKey, alg: Parameters<SubtleCrypto["sign"]>[0]): Promise<string> {
  const input = `${b64urlJson(header)}.${b64urlJson(claims)}`;
  const sig = await crypto.subtle.sign(alg, key, enc.encode(input));
  return `${input}.${b64url(sig)}`;
}

/** APNs provider token (ES256), cached per isolate for 30 minutes. */
let apnsCache: { token: string; at: number } | null = null;
async function apnsToken(env: PushEnv): Promise<string> {
  const t = Math.floor(Date.now() / 1000);
  if (apnsCache && t - apnsCache.at < 1800) return apnsCache.token;
  const key = await crypto.subtle.importKey("pkcs8", pemBody(env.APNS_KEY!), { name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
  const token = await jwt({ alg: "ES256", kid: env.APNS_KEY_ID }, { iss: env.APNS_TEAM_ID, iat: t }, key, {
    name: "ECDSA",
    hash: "SHA-256",
  });
  apnsCache = { token, at: t };
  return token;
}

/** FCM OAuth access token from the service account, cached until expiry. */
let fcmCache: { token: string; until: number } | null = null;
async function fcmToken(sa: { client_email: string; private_key: string; token_uri?: string }): Promise<string> {
  const t = Math.floor(Date.now() / 1000);
  if (fcmCache && t < fcmCache.until - 60) return fcmCache.token;
  const key = await crypto.subtle.importKey("pkcs8", pemBody(sa.private_key), { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, [
    "sign",
  ]);
  const aud = sa.token_uri ?? "https://oauth2.googleapis.com/token";
  const assertion = await jwt(
    { alg: "RS256", typ: "JWT" },
    { iss: sa.client_email, scope: "https://www.googleapis.com/auth/firebase.messaging", aud, iat: t, exp: t + 3600 },
    key,
    { name: "RSASSA-PKCS1-v1_5" },
  );
  const r = await fetch(aud, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({ grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion }),
  });
  if (!r.ok) throw new Error(`fcm oauth ${r.status}`);
  const j = (await r.json()) as { access_token: string; expires_in: number };
  fcmCache = { token: j.access_token, until: t + j.expires_in };
  return j.access_token;
}

/** Sends one silent wake-up push. Never throws. */
export async function sendWake(env: PushEnv, platform: Platform, token: string, w: Wake): Promise<Outcome> {
  try {
    if (platform === "fcm") {
      if (!env.FCM_SERVICE_ACCOUNT) return "skipped";
      const sa = JSON.parse(env.FCM_SERVICE_ACCOUNT) as { client_email: string; private_key: string; project_id: string; token_uri?: string };
      const access = await fcmToken(sa);
      const r = await fetch(`https://fcm.googleapis.com/v1/projects/${sa.project_id}/messages:send`, {
        method: "POST",
        headers: { authorization: `Bearer ${access}`, "content-type": "application/json" },
        body: JSON.stringify({
          message: { token, data: { type: "wake", choir: w.choir, set: w.set }, android: { priority: "high", ttl: "60s" } },
        }),
      });
      if (r.ok) return "sent";
      const body = await r.text();
      return r.status === 404 || body.includes("UNREGISTERED") ? "gone" : "failed";
    }
    if (!env.APNS_KEY || !env.APNS_KEY_ID || !env.APNS_TEAM_ID) return "skipped";
    const host = platform === "apns-sandbox" ? "api.sandbox.push.apple.com" : "api.push.apple.com";
    const r = await fetch(`https://${host}/3/device/${token}`, {
      method: "POST",
      headers: {
        authorization: `bearer ${await apnsToken(env)}`,
        "apns-topic": APNS_TOPIC,
        "apns-push-type": "background",
        "apns-priority": "5",
        "apns-expiration": String(Math.floor(Date.now() / 1000) + 60),
      },
      body: JSON.stringify({ aps: { "content-available": 1 }, wake: { choir: w.choir, set: w.set } }),
    });
    if (r.ok) return "sent";
    const body = await r.text();
    return r.status === 410 || body.includes("BadDeviceToken") || body.includes("Unregistered") ? "gone" : "failed";
  } catch {
    return "failed";
  }
}
