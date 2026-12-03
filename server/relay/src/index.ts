// ChoirBird P2P relay (COND-20, docs/plans/cond-20-p2p-sharing.md).
//
// Speaks the iroh relay protocol (iroh-relay 1.5, protocol v2/v1) over
// WebSocket so iroh endpoints can reach each other when no direct path
// works (mobile carriers). It only forwards end-to-end encrypted QUIC
// datagrams between authenticated endpoint ids. Nothing is stored: no
// scores, no packets, no logs of content.
//
// Wire format (iroh-relay src/protos): every WebSocket binary message is one
// frame = QUIC varint frame type + payload.
//   0 ServerChallenge  16 random bytes (postcard [u8;16])
//   1 ClientAuth       32 B public key + varint(64) + 64 B signature over
//                      blake3::derive_key("iroh-relay handshake v1 challenge signature", challenge)
//   2 ServerConfirmsAuth (empty)   3 ServerDeniesAuth (varint len + utf8)
//   4/5 ClientToRelayDatagram(Batch)  32 B dst + rest
//   6/7 RelayToClientDatagram(Batch)  32 B src + rest (rest copied verbatim)
//   8 EndpointGone 32 B   9 Ping 8 B   10 Pong 8 B
// The TLS key-export auth header cannot work behind Cloudflare's TLS, so the
// relay always uses the challenge, which iroh supports by design.
//
// One Durable Object ("hub") holds all sockets (hibernation API); the
// endpoint id lives in each socket's attachment, so forwarding is a local
// lookup.
//
// Only ChoirBird devices may use it: an endpoint id must be registered with
// a choir in the clearinghouse (D1 table choir_endpoints, owner still in
// the choir). Answers are cached for a few minutes per id.

import { blake3 } from "@noble/hashes/blake3.js";

export interface Env {
  HUB: DurableObjectNamespace;
  /** The clearinghouse database (read only here). */
  DB: D1Database;
}

/** An endpoint id whose owner still belongs to a choir (see the
 *  clearinghouse's VALID_ENDPOINT). */
const REGISTERED = `SELECT 1 AS ok FROM choir_endpoints e WHERE e.endpoint = ? AND (
  (e.kind = 'member' AND EXISTS (SELECT 1 FROM members m WHERE m.id = e.owner AND m.choir_id = e.choir_id AND m.revoked = 0))
  OR (e.kind = 'device' AND EXISTS (SELECT 1 FROM devices d JOIN choirs ch ON ch.conductor_id = d.conductor_id
      WHERE d.id = e.owner AND d.revoked = 0 AND ch.id = e.choir_id))) LIMIT 1`;
/** How long a yes (or no) about an endpoint id is trusted. */
const KNOWN_MS = 5 * 60 * 1000;
const UNKNOWN_MS = 30 * 1000;

const T = {
  ServerChallenge: 0,
  ClientAuth: 1,
  ServerConfirmsAuth: 2,
  ServerDeniesAuth: 3,
  C2RDatagram: 4,
  C2RDatagramBatch: 5,
  R2CDatagram: 6,
  R2CDatagramBatch: 7,
  EndpointGone: 8,
  Ping: 9,
  Pong: 10,
} as const;

const PROTOCOLS = ["iroh-relay-v2", "iroh-relay-v1"];
const CHALLENGE_CONTEXT = new TextEncoder().encode("iroh-relay handshake v1 challenge signature");
const MAX_FRAME = 64 * 1024;

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const unhex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (h) => parseInt(h, 16));

/** Frame types used here are all < 64, so the QUIC varint is one byte. */
function frame(type: number, ...parts: Uint8Array[]): Uint8Array {
  const len = parts.reduce((n, p) => n + p.length, 1);
  const out = new Uint8Array(len);
  out[0] = type;
  let o = 1;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

export function challengeMessage(challenge: Uint8Array): Uint8Array {
  return blake3(challenge, { context: CHALLENGE_CONTEXT });
}

/** Parses a ClientAuth payload (postcard): 32 B key, LEB128 length 64 (one
 * byte, 0x40), 64 B signature. Note: postcard varints are LEB128, unlike the
 * QUIC varint of the frame type. */
export function parseClientAuth(p: Uint8Array): { key: Uint8Array; sig: Uint8Array } | null {
  if (p.length !== 32 + 1 + 64 || p[32] !== 64) return null;
  return { key: p.slice(0, 32), sig: p.slice(33) };
}

async function verify(key: Uint8Array, sig: Uint8Array, msg: Uint8Array): Promise<boolean> {
  const buf = (u: Uint8Array) => new Uint8Array(u) as Uint8Array<ArrayBuffer>;
  try {
    const k = await crypto.subtle.importKey("raw", buf(key), { name: "Ed25519" }, false, ["verify"]);
    return await crypto.subtle.verify({ name: "Ed25519" }, k, buf(sig), buf(msg));
  } catch {
    return false;
  }
}

function deny(reason: string): Uint8Array {
  const r = new TextEncoder().encode(reason);
  return frame(T.ServerDeniesAuth, new Uint8Array([r.length]), r); // reasons < 64 bytes
}

type Attach = { state: "auth"; challenge: string } | { state: "ok"; id: string };

export class Hub implements DurableObject {
  constructor(
    private ctx: DurableObjectState,
    private env: Env,
  ) {}

  /** endpoint id -> (registered, until). */
  private known = new Map<string, { ok: boolean; until: number }>();

  private async registered(id: string): Promise<boolean> {
    const now = Date.now();
    const hit = this.known.get(id);
    if (hit && hit.until > now) return hit.ok;
    let ok = false;
    try {
      ok = !!(await this.env.DB.prepare(REGISTERED).bind(id).first<{ ok: number }>());
    } catch {
      // Database unreachable: keep a known device working, refuse strangers.
      ok = hit?.ok ?? false;
    }
    this.known.set(id, { ok, until: now + (ok ? KNOWN_MS : UNKNOWN_MS) });
    return ok;
  }

  async fetch(req: Request): Promise<Response> {
    const offered = (req.headers.get("Sec-WebSocket-Protocol") ?? "").split(",").map((s) => s.trim());
    const proto = PROTOCOLS.find((p) => offered.includes(p));
    const pair = new WebSocketPair();
    const [client, server] = [pair[0], pair[1]];
    this.ctx.acceptWebSocket(server);
    const challenge = crypto.getRandomValues(new Uint8Array(16));
    server.serializeAttachment({ state: "auth", challenge: hex(challenge) } satisfies Attach);
    server.send(frame(T.ServerChallenge, challenge));
    const headers = proto ? { "Sec-WebSocket-Protocol": proto } : undefined;
    return new Response(null, { status: 101, webSocket: client, headers });
  }

  async webSocketMessage(ws: WebSocket, msg: ArrayBuffer | string): Promise<void> {
    if (typeof msg === "string") return ws.close(1003, "binary only");
    const b = new Uint8Array(msg);
    if (b.length === 0 || b.length > MAX_FRAME) return ws.close(1009, "bad frame");
    const a = ws.deserializeAttachment() as Attach;
    const type = b[0];

    if (a.state === "auth") {
      const auth = type === T.ClientAuth ? parseClientAuth(b.slice(1)) : null;
      const ok = auth && (await verify(auth.key, auth.sig, challengeMessage(unhex(a.challenge))));
      if (!auth || !ok) {
        ws.send(deny("signature invalid"));
        return ws.close(1008, "auth");
      }
      const id = hex(auth.key);
      if (!(await this.registered(id))) {
        ws.send(deny("not a ChoirBird device"));
        return ws.close(1008, "unknown endpoint");
      }
      // One socket per endpoint id: the newest wins, as in iroh-relay.
      const old = this.find(id);
      if (old && old !== ws) old.close(1000, "same endpoint connected");
      ws.serializeAttachment({ state: "ok", id } satisfies Attach);
      this.ids.set(id, ws);
      ws.send(frame(T.ServerConfirmsAuth));
      return;
    }

    switch (type) {
      case T.C2RDatagram:
      case T.C2RDatagramBatch: {
        if (b.length < 33) return;
        const dst = hex(b.subarray(1, 33));
        const peer = this.find(dst);
        if (!peer) return; // dropped, like UDP
        const out = new Uint8Array(b.length);
        out.set(b);
        out[0] = type === T.C2RDatagram ? T.R2CDatagram : T.R2CDatagramBatch;
        out.set(unhex(a.id), 1);
        try {
          peer.send(out);
        } catch {
          /* peer went away */
        }
        return;
      }
      case T.Ping:
        if (b.length === 9) ws.send(frame(T.Pong, b.subarray(1)));
        return;
      default:
        return; // Pong and unknown frames are ignored
    }
  }

  async webSocketClose(ws: WebSocket): Promise<void> {
    const a = ws.deserializeAttachment() as Attach | null;
    if (a?.state === "ok" && this.ids.get(a.id) === ws) this.ids.delete(a.id);
  }

  async webSocketError(ws: WebSocket): Promise<void> {
    await this.webSocketClose(ws);
  }

  /** Endpoint id -> socket. Rebuilt from attachments after hibernation. */
  private ids = new Map<string, WebSocket>();

  private find(id: string): WebSocket | undefined {
    const hit = this.ids.get(id);
    if (hit) return hit;
    for (const ws of this.ctx.getWebSockets()) {
      const a = ws.deserializeAttachment() as Attach | null;
      if (a?.state === "ok") this.ids.set(a.id, ws);
    }
    return this.ids.get(id);
  }
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    if (url.pathname === "/relay" || url.pathname.endsWith("/relay")) {
      if (req.headers.get("Upgrade")?.toLowerCase() !== "websocket") return new Response("upgrade required", { status: 426 });
      return env.HUB.get(env.HUB.idFromName("hub")).fetch(req);
    }
    if (url.pathname === "/ping" || url.pathname.endsWith("/ping")) return new Response(null, { status: 200 });
    if (url.pathname === "/generate_204") return new Response(null, { status: 204 });
    return new Response("ChoirBird relay\n", { status: 200 });
  },
} satisfies ExportedHandler<Env>;
