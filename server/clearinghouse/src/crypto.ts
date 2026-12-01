// Web Crypto helpers: tokens, hashes, PBKDF2, constant-time compare, base32, TOTP (RFC 6238).

const enc = new TextEncoder();

export function b64url(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function hex(bytes: ArrayBuffer | Uint8Array): string {
  return [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function randomBytes(n: number): Uint8Array {
  return crypto.getRandomValues(new Uint8Array(n));
}

/** 32 random bytes, base64url. */
export function newToken(): string {
  return b64url(randomBytes(32));
}

/** Short random id (16 bytes, base64url, 22 chars). */
export function newId(): string {
  return b64url(randomBytes(16));
}

export async function sha256Hex(data: string | ArrayBuffer | Uint8Array): Promise<string> {
  const buf = typeof data === "string" ? enc.encode(data) : data;
  return hex(await crypto.subtle.digest("SHA-256", buf));
}

/** Constant-time comparison of two strings (length leak only). */
export function timingSafeEqual(a: string, b: string): boolean {
  const x = enc.encode(a);
  const y = enc.encode(b);
  let diff = x.length ^ y.length;
  const n = Math.max(x.length, y.length);
  for (let i = 0; i < n; i++) diff |= (x[i] ?? 0) ^ (y[i] ?? 0);
  return diff === 0;
}

export const PBKDF2_ROUNDS = 100_000;

export async function pbkdf2(password: string, saltHex: string): Promise<string> {
  const key = await crypto.subtle.importKey("raw", enc.encode(password), "PBKDF2", false, ["deriveBits"]);
  const salt = new Uint8Array(saltHex.match(/../g)!.map((h) => parseInt(h, 16)));
  const bits = await crypto.subtle.deriveBits(
    { name: "PBKDF2", hash: "SHA-256", salt, iterations: PBKDF2_ROUNDS },
    key,
    256,
  );
  return hex(bits);
}

export async function hashPassword(password: string): Promise<{ salt: string; hash: string }> {
  const salt = hex(randomBytes(16));
  return { salt, hash: await pbkdf2(password, salt) };
}

const B32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

export function base32Encode(bytes: Uint8Array): string {
  let bits = 0;
  let value = 0;
  let out = "";
  for (const b of bytes) {
    value = (value << 8) | b;
    bits += 8;
    while (bits >= 5) {
      out += B32[(value >>> (bits - 5)) & 31];
      bits -= 5;
    }
  }
  if (bits > 0) out += B32[(value << (5 - bits)) & 31];
  return out;
}

export function base32Decode(s: string): Uint8Array {
  const clean = s.toUpperCase().replace(/=+$/, "");
  let bits = 0;
  let value = 0;
  const out: number[] = [];
  for (const c of clean) {
    const v = B32.indexOf(c);
    if (v < 0) throw new Error("bad base32");
    value = (value << 5) | v;
    bits += 5;
    if (bits >= 8) {
      out.push((value >>> (bits - 8)) & 255);
      bits -= 8;
    }
  }
  return new Uint8Array(out);
}

/** HOTP/TOTP value for a counter (RFC 4226 dynamic truncation, HMAC-SHA-1). */
export async function hotp(secret: Uint8Array, counter: number, digits = 6): Promise<string> {
  const key = await crypto.subtle.importKey("raw", secret, { name: "HMAC", hash: "SHA-1" }, false, ["sign"]);
  const msg = new Uint8Array(8);
  const view = new DataView(msg.buffer);
  view.setUint32(0, Math.floor(counter / 2 ** 32));
  view.setUint32(4, counter >>> 0);
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, msg));
  const off = mac[mac.length - 1] & 0x0f;
  const bin =
    ((mac[off] & 0x7f) << 24) | (mac[off + 1] << 16) | (mac[off + 2] << 8) | mac[off + 3];
  return String(bin % 10 ** digits).padStart(digits, "0");
}

export async function totp(secret: Uint8Array, unixSeconds: number, digits = 6, step = 30): Promise<string> {
  return hotp(secret, Math.floor(unixSeconds / step), digits);
}

/** Accept the code at the current step or one step either side. COND-10:
 * `step` is the choir's seconds per code (30, 60 or 180). */
export async function verifyTotp(secret: Uint8Array, code: string, unixSeconds: number, step = 30): Promise<boolean> {
  if (!/^\d{6}$/.test(code)) return false;
  let ok = false;
  for (const d of [-1, 0, 1]) {
    const expected = await totp(secret, unixSeconds + d * step, 6, step);
    if (timingSafeEqual(expected, code)) ok = true;
  }
  return ok;
}

/** base64url (no padding) to bytes; null if malformed. */
export function b64urlDecode(s: string): Uint8Array | null {
  if (!/^[A-Za-z0-9_-]*$/.test(s)) return null;
  const b = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4));
  return Uint8Array.from(b, (c) => c.charCodeAt(0));
}

/** COND-11: does the conductor's Ed25519 key (base64url, 32 bytes) sign `msg`? */
export async function verifyEd25519(publicKey: string, msg: string, sigB64: string): Promise<boolean> {
  const pk = b64urlDecode(publicKey);
  const sig = b64urlDecode(sigB64);
  if (!pk || pk.length !== 32 || !sig || sig.length !== 64) return false;
  try {
    const key = await crypto.subtle.importKey("raw", pk, { name: "Ed25519" }, false, ["verify"]);
    return await crypto.subtle.verify("Ed25519", key, sig, new TextEncoder().encode(msg));
  } catch {
    return false;
  }
}

/** Invitation code alphabet: no 0/O, 1/I/L, so it can be read aloud and typed. */
const CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/** A new invitation code, "KQ7M-2XPA" (8 characters, about 40 bits). */
export function newInviteCode(): string {
  const b = randomBytes(16);
  let s = "";
  // Rejection sampling keeps the characters uniform (31 symbols).
  for (let i = 0; i < b.length && s.length < 8; i++) if (b[i] < 248) s += CODE_ALPHABET[b[i] % 31];
  while (s.length < 8) s += CODE_ALPHABET[randomBytes(1)[0] % 31];
  return `${s.slice(0, 4)}-${s.slice(4)}`;
}

/** Canonical form of a typed code: upper case, no spaces or dashes. */
export function normalizeInviteCode(typed: string): string {
  return typed.toUpperCase().replace(/[\s-]/g, "");
}
