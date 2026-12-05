# COND-20: peer-to-peer score sharing per choir

Owner request 2026-12-02: replace the Google Drive / Dropbox shared folder
(COND-07) with BitTorrent-like peer-to-peer distribution. The conductor
points ConductorBird at a local folder; each choir gets its own P2P swarm
that syncs and updates members' copies.

## Proposal

- **Stack: iroh** (n0, MIT/Apache-2.0, Rust, 1.0 since 2026-06-15).
  Devices dial each other by Ed25519 public key; QUIC with hole punching;
  a stateless relay when a direct path fails. `iroh-blobs` gives
  BLAKE3 content-addressed, verified, resumable transfer (the BitTorrent
  part: any member who has a piece can serve it). Not BitTorrent itself:
  no DHT, no public trackers, nothing visible to strangers.
- **What travels:** the same signed `.cantorset` bundles as today, split
  into blobs (one per score file) under a hash sequence. Members already
  verify the conductor's signature, so a peer cannot slip in a fake.
- **Per choir:** a "swarm" = the conductor's computers plus the members'
  devices. Membership and peer addresses come from the clearinghouse
  (members already join there), or from the folder choir card.
- **Announce:** the conductor publishes "set X, version N, root hash H"
  (signed); members fetch H from whoever is online, conductor first.
- **Conductor folder:** ConductorBird watches a local folder; files
  dropped there become a new version of the choir's set.
- **Phones:** download in the foreground; they serve others only while
  the app is open (iOS stops background networking).

## Hard rule (owner, 2026-12-02): no copies on our servers

Most scores are copyrighted, so the clearinghouse must never store score
files, not even temporarily. It may hold only metadata: choir, set id,
version, root hash, signature, peer ids, and the set list (titles).
Today the clearinghouse DOES store `.cantorset` bundles in R2/KV
(`src/index.ts` `r2Key`, `src/store.ts`); that must be removed and the
existing objects deleted. The relay only forwards end-to-end encrypted
QUIC traffic (it cannot read or keep files), so a relay is allowed.

Consequences:
- No always-on seed. A set is available only while some peer that has
  it is online. Mitigations: the conductor's computers seed in the
  background (menu-bar/tray, wake on schedule); members keep and serve
  what they have; publish early ("available from N devices" in the UI).
- Members' copies are their own local copies, as with a handed-out PDF.
- Decision 2 below is settled: P2P only.

## Decisions for the owner

1. **Relay.** Phones on mobile data are often unreachable directly.
   n0's public relays are free but rate-limited ("development/testing");
   production means a self-hosted `iroh-relay` (a small VPS, Docker) or
   n0's paid hosted relays.
2. **Availability.** If no one with the set is online (conductor's Mac
   asleep, members' apps closed), nobody can download. Keep the
   clearinghouse R2 copy as an always-on seed (recommended), or accept
   P2P-only?
3. **Keep Drive/Dropbox folders** as an option, or remove them?
4. AGENTS.md says "the client makes no network calls" outside the
   clearinghouse; P2P changes that rule.

## Steps once decided

1. Spike: two desktop ConductorBirds and one iPad exchange a 50 MB set
   via iroh-blobs through a relay; measure; check iOS and Android builds
   and licences (`tools/licenses.py`).
2. `crates/p2p`: blob store, publish/fetch of signed sets, tests.
3. Conductor folder watch -> new set version.
4. Member side: fetch on sync, serve while open, progress UI.
5. Clearinghouse: announce root hashes and peer ids per choir; delete
   bundle storage (R2/KV) and the stored objects.
6. Retire or keep COND-07 folders per decision 3.

## Decided 2026-12-02

- Relay: n0's public relay for the spike, then our own relay as a
  Cloudflare Worker + Durable Objects (iroh relay protocol over WebSocket,
  forwards encrypted packets only, stores nothing). Fallback: `iroh-relay`
  on a small VPS. Needs Workers Paid.
- Delete the stored bundles once P2P works (owner question still open).

## Nearby sharing (AirDrop-like)

- Same Wi-Fi (rehearsal room): iroh local discovery (mDNS) connects
  devices directly, no internet needed. iOS needs the Local Network
  permission (`NSLocalNetworkUsageDescription`, `NSBonjourServices`).
- No shared Wi-Fi (AirDrop proper, AWDL/Bluetooth): not in iroh. Possible
  later as an iroh custom transport over Apple's peer-to-peer Wi-Fi
  (Network.framework `includePeerToPeer` / MultipeerConnectivity),
  iPhone/iPad/Mac only; Android would need Wi-Fi Aware/Nearby separately.

## Spike results (2026-12-02, `spikes/p2p`, iroh 1.5.0, iroh-blobs 0.105)

Run on one Mac (M-series, home Wi-Fi), 50 MB random file, `p2p-spike`
send/receive. All transfers byte-identical (`cmp`).

| Path | Connect | Throughput |
|---|---|---|
| Direct, loopback (`--local`, relay off) | 4 ms | 50 MB in 0.39 s (130 MB/s) |
| Via n0 public relay (euc1, Frankfurt) | 165 ms | 5 MB in 40 s (0.12 MB/s) |
| Direct via LAN IP, same Mac | timed out | blocked |

Findings:
- iroh-blobs works as advertised: dial by key, verified, identical output.
- n0's public relay is throttled to about 0.1 MB/s. A 50 MB set would take
  7 minutes. Unusable for production; confirms our own relay.
- The macOS application firewall (on here) silently drops incoming UDP to
  an unsigned, unknown binary, so the LAN path failed and iroh held to the
  relay. The signed app must handle this: ConductorBird is signed, and on
  first listen macOS asks "accept incoming connections"; members on iOS
  need the Local Network permission. To verify on real devices.
- Builds: macOS and `aarch64-apple-ios` check clean. Android and Windows
  fail locally only because `ring` needs the NDK / MSVC C compiler, which
  this Mac lacks; CI and the app builds have them. To verify in CI.
- Licences of the dependency tree: MIT/Apache/BSD/ISC/Zlib/Unicode/CDLA-
  Permissive-2.0; nothing GPL in iroh (the one AGPL line is the spike crate
  itself). CDLA-Permissive-2.0 (webpki-roots) needs a `tools/licenses.py`
  check.

Not yet tried: two physical devices, an iPad, mDNS between two machines,
NAT hole punching across networks.

### Two Macs, same Wi-Fi (owner, 2026-12-03)

1.6 MB file, Mac mini -> MacBook Air: connected in 169 ms via the relay,
then switched to the direct LAN path (`selected: ip:10.0.1.188`).
Average 0.3 MB/s because most of the 5.4 s ran over the throttled relay
before the switch. Each Mac asked once: firewall (incoming) and Desktop
folder access (the spike writes to ~/Desktop).
Same pair, `--local` (relay off), 100.7 MB: connected in 21 ms, 10.7 s,
9.4 MB/s over the direct LAN path. A 50 MB set takes about 5 s.

### Across networks (owner, 2026-12-03)

Receiver on a phone hotspot, sender at home, 100.7 MB: connected in
711 ms, 813 s, 0.12 MB/s. Path list held only the relay: hole punching
through the mobile carrier's NAT failed. So members on mobile data will
depend on the relay, and its throughput decides the experience. Our own
relay must be measured against a target of at least 5 MB/s per transfer
(50 MB set in 10 s) before we pick Worker vs VPS.

### Target revised (owner, 2026-12-03)

Background sync of 2 to 5 minutes is fine if the app clearly shows that
sync is running and progressing. Target: a 50 MB set in at most 5 min over
the relay (at least 0.2 MB/s, aim 0.5 MB/s = under 2 min). Progress UI
(per set: bytes done / total, from how many devices, "waiting for a
device that has it") is a requirement, not polish.

## Worker relay (2026-12-03, `server/relay`, deployed)

https://choirbird-relay.hans-hard.workers.dev, one Durable Object "hub"
with hibernating WebSockets; iroh relay protocol v2 (challenge auth,
datagram forwarding, ping/pong). Stores nothing. Runs on the Workers free
plan. Pitfall found: the ClientAuth signature length is a postcard
(LEB128) varint, not a QUIC varint.

Measured from this Mac, both ends forced relay-only (`SPIKE_RELAY_ONLY=1`,
`--relay URL`), byte-identical:

| Size | Connect | Time | Throughput |
|---|---|---|---|
| 5 MB | 128 ms | 0.93 s | 5.4 MB/s |
| 50 MB | 130 ms | 7.2 s | 6.9 MB/s |

That is about 55x n0's public relay and far inside the 5-minute target.
Not yet measured: a real phone on mobile data, many members at once
(one DO carries all traffic), cost under load.

### Worker relay across networks (owner, 2026-12-03)

MacBook Air on a phone hotspot, sender at home, 100.7 MB through
choirbird-relay: connected in 472 ms, 51 s, 2.0 MB/s, relay path only.
n0's public relay on the same route: 813 s. A 50 MB set now takes about
25 s on mobile data. Target (<= 5 min) met; likely limited by the
hotspot's upload/download, not the relay.

## In the app (2026-12-03)

- `crates/p2p` (cantor-p2p): the device node (iroh endpoint + file blob
  store in `<user>/p2p`, key kept across restarts), `share`, `fetch` from a
  provider list with progress, member-to-member passing on.
- Clearinghouse: migration 0009 (`sets.blake3`, `set_providers`),
  `POST /v1/choirs/:c/sets/:s/announce` (conductor; metadata only, and it
  deletes any uploaded copy of that set), `POST .../have` (member or
  conductor device now serving it), `GET .../sets` lists `blake3` and up
  to 20 `providers`.
- App: the node starts at launch and serves while the app is open
  (`app/src-tauri/src/p2p.rs`). Publishing a server choir's set shares it
  and announces the hash; no upload. Members' sync fetches peer-to-peer
  sets from the listed devices, then announces `have`. A set nobody online
  has is reported ("waiting for someone who has it") and retried at the
  next fetch. `SyncProgress.svelte` shows live progress (`p2p-progress`).
- Folder choirs (COND-07) are unchanged.
- Older uploaded sets still download from the server until each is
  published again; deleting those stored copies is still the owner's call.

Open:
- iOS Local Network permission (`NSLocalNetworkUsageDescription`) for
  same-Wi-Fi paths: goes in the iOS Info.plist (kept out of git).
- AGENTS.md rule "the client makes no network calls" needs updating.
- Members on old app versions cannot get peer-to-peer sets.
- Access control on the node: anyone with a set's hash could fetch it;
  limit serving to the choir's device ids.

### First real-device run (owner, 2026-12-03)

ConductorBird 1.2.1 on the Mac -> ChoirBird 1.2.1 (TestFlight build 301)
on an iPhone: "Send to the choir" then "Fetch new now" delivered the set
peer to peer. A score added to the published setlist afterwards also
reached the phone without further steps. Not yet tried: Android (Play
internal 1.2.1 (301)), mobile data through the relay from the app,
member-to-member with the conductor offline.
Same day: the S10 (ChoirBird 1.2.1 from Play internal) joined the choir by
a new invite; with ConductorBird closed it received the set from the
iPhone, member to member. Verified on real devices: Mac -> iPhone and
iPhone -> Android with the conductor offline.

### Mobile data through the relay (owner, 2026-12-03)

iPhone on mobile data (ChoirBird open) -> S10 on home Wi-Fi: the first try
ended in "waiting". Temporary relay logs (ids only) showed the S10's 12
packets delivered to the iPhone and no reply; the iPhone had reconnected to
the relay 5 s earlier (after a relay redeploy), so it was not ready within
the 20 s connect timeout. Then, with `crates/p2p/examples/p2pcli.rs` and
the `p2p-diag` workflow (a GitHub runner fetching over the relay):
- Mac on home Wi-Fi -> runner: 5 MB in 4.5 s.
- Mac on the iPhone hotspot -> runner: 5 MB in 7.5 s.
- iPhone app on mobile data -> runner: "Sista" (3.6 MB) in 9.3 s.
A retry S10 <- iPhone on mobile data then delivered the set. Verified:
member to member across networks through the relay.

Follow-ups: retry once with a longer timeout when a provider was just
seen reconnecting; a wake-up push (APNs/FCM, metadata only) so a phone
with ChoirBird in the background can still serve. Not verified: the
iPhone with ChoirBird in the background (iOS suspends it; expected to
fail until the push exists).

## Wake-up push (2026-12-03, owner: push only, no longer waits)

A phone with ChoirBird in the background cannot serve (iOS suspends it).
When a fetch finds nobody, the device asks the clearinghouse to wake the
providers; they get a silent push (ids only: choir, set) and serve for
about 25 s, while the asking device shows "waking phones that have it" and
tries once more after 8 s.

- Server: migration 0010 `push_tokens`; `POST/DELETE /v1/choirs/:c/push`
  (token per endpoint), `POST .../sets/:s/want` (pushes providers of the
  current version except the asker, each at most once per 30 s; dead
  tokens are deleted). APNs (`apns-push-type: background`, ES256 provider
  token) and FCM HTTP v1 (service-account OAuth) in `src/push.ts`, signed
  with WebCrypto. Secrets: APNS_KEY, APNS_KEY_ID, APNS_TEAM_ID,
  FCM_SERVICE_ACCOUNT. Without them a platform is skipped.
- App: `p2p.rs` node is a process global; `wake()` re-checks the network,
  waits until the relay is reachable (max 10 s) and serves 25 s.
  iOS: `push_ios.rs` adds the delegate methods at run time (tao owns the
  delegate) and registers; sandbox vs production from the provisioning
  profile. Android: `WakeService.kt` (FCM) and JNI in `push_android.rs`;
  Firebase applies only when `gen/android/app/google-services.json`
  (git-ignored) exists.
- App ID: Push Notifications enabled through the ASC API (2026-12-03).

Checked: clearinghouse vitest 75/75 (cond_20 want/push with mocked APNs and
FCM, no score content in a push, 30 s limit, dead token forgotten);
cantor-choir `cond_20_want_and_push_token_send_ids_only`; cantor-p2p
`cond_20_a_woken_device_still_serves_its_sets`; app
`cond_20_a_member_wakes_a_sleeping_provider_by_push_and_gets_the_set`;
clippy clean for Mac, iOS and conductor; Android debug APK builds and
exports both JNI symbols.

Not verified: any real push. Waiting for the owner's APNs key (.p8) and a
Firebase project. iOS throttles silent pushes and never delivers them to an
app the user swiped away; the cold-launch path (app not in memory) is
untested.

### Wake-up push on real devices (owner, 2026-12-03)

ChoirBird 1.2.2 (TestFlight build 311, Play internal 311). ConductorBird
published "Nyårskonsert" and quit; the iPhone fetched it (21:22:42 UTC)
and went to the background (not swiped away). On the S10 "Fetch new now"
first tried the offline Mac and the sleeping iPhone, then asked the server:
the iPhone got an APNs wake-up at 21:24:00 and the S10 had the set at
21:24:09 (the server's `woken` and `set_providers` rows). Verified: iOS
background wake-up and member-to-member fetch through it. The owner noted
the first attempts take a while (two 20 s connect timeouts before the
want); acceptable for now. Not verified: Android being woken (FCM token
registered, no wake sent to it yet), cold launch, an app swiped away.

## Securing the comms (2026-12-03, owner: focus)

The transport was already end-to-end encrypted (QUIC, TLS 1.3, keys per
device). What was open was *who* may talk to a device and use the relay.

- **Who may fetch** (`cantor-p2p` `Access`): a device serves a blob only to
  an endpoint id the clearinghouse lists for one of its choirs, and only a
  hash that choir has (`GET /v1/choirs/:c/peers`, cached 10 min in
  `cantor-choir` `PeerCache`; 401/403/404 empties it, offline keeps the
  last answer). Single-blob get only: get_many, push and observe are off.
  Test `cond_20_only_allowed_devices_get_a_set_and_only_their_choirs_sets`.
- **Registration** (migration 0011 `choir_endpoints`): `POST .../endpoint`,
  and have/push/want/announce register too. Removing a member deletes their
  endpoints, providers and push tokens.
- **No outside lookups**: iroh `presets::Minimal`, no n0 DNS or pkarr. The
  relay URL goes in with each provider. Checked: the GitHub runner fetched
  5 MB from the Mac through our relay in 3.8 s with no n0 lookup.
- **Relay only for registered devices** (`server/relay`, reads the
  clearinghouse D1): an unregistered endpoint id gets ServerDeniesAuth.
  Yes is cached 5 min, no 30 s. The app calls `ensure_relay` right after
  registering so a first refusal is retried at once. Deployed 2026-12-03
  with the 1.2.3 release (TestFlight build 316, Play internal 316).
  Checked: p2pcli (unregistered id) was refused with "not a ChoirBird
  device"; iroh backs off (10 tries in 9 s, gaps growing to 4 s).

Checked on devices (owner, 2026-12-05): after updating to 1.2.3, a set went
from ConductorBird (Mac) to the iPhone on local Wi-Fi. The clearinghouse
listed both endpoints (iPhone as `member`, Mac as `device`).

Not verified: mobile data (relay) on 1.2.3, the S10, and a real app refusing
a stranger (covered only by the cantor-p2p test).
