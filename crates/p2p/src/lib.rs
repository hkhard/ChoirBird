//! Peer-to-peer set sharing per choir (COND-20,
//! `docs/plans/cond-20-p2p-sharing.md`).
//!
//! Every device runs one [`Node`]: an iroh endpoint (dialled by its public
//! key) with a local, content-addressed blob store. A conductor adds a signed
//! set bundle with [`Node::share`] and announces its hash; members fetch it
//! with [`Node::fetch`] from any device that has it, conductor or fellow
//! member, and then serve it to others. Devices on the same network connect
//! directly; otherwise packets go through the ChoirBird relay, which forwards
//! encrypted packets only. No server stores a score.
//!
//! Integrity: the hash is BLAKE3 and verified while streaming, so a peer
//! cannot send different bytes. Authenticity stays with the conductor's
//! signature inside the bundle, checked by the caller as before.
//!
//! Security: every connection is QUIC with TLS 1.3, authenticated by the
//! devices' own keys, so the relay and the network see only ciphertext. A
//! node serves a set only to devices its [`Access`] policy allows (the
//! choir's own devices, for that choir's sets). No third party is used to
//! find devices: providers are dialled through the ChoirBird relay.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    str::FromStr,
    sync::{Arc, Mutex},
    time::Duration,
};

use iroh::{
    address_lookup::memory::MemoryLookup, endpoint::presets, protocol::Router, Endpoint,
    EndpointId, RelayMode, RelayUrl, SecretKey,
};
use iroh_blobs::{
    api::remote::GetProgressItem,
    provider::events::{
        AbortReason, ConnectMode, EventMask, EventSender, ObserveMode, ProviderMessage, RequestMode,
    },
    store::{
        fs::{options::Options, FsStore},
        GcConfig,
    },
    BlobsProtocol, Hash,
};
use n0_future::StreamExt;

pub use iroh::EndpointAddr;

/// The ChoirBird relay (server/relay): a Cloudflare Worker that forwards
/// encrypted iroh packets and stores nothing.
pub const CHOIRBIRD_RELAY: &str = "https://choirbird-relay.hans-hard.workers.dev";

/// How often the blob store deletes the blobs no tag keeps (sets that
/// were deleted or replaced, see [`Node::keep_only`]).
const GC_EVERY: Duration = Duration::from_secs(5 * 60);

/// How long to try one provider before moving to the next.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// Where packets may travel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Relay {
    /// The ChoirBird relay (default).
    ChoirBird,
    /// Another relay URL (tests, self-hosted).
    Url(String),
    /// No relay: only direct paths (tests, same network).
    Off,
}

/// A shared blob: its BLAKE3 hash (hex) and size in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared {
    pub hash: String,
    pub size: u64,
}

/// Download progress, reported while fetching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Trying this provider (endpoint id), n of total.
    Connecting {
        provider: String,
        n: usize,
        total: usize,
    },
    /// Bytes received so far from the current provider.
    Bytes(u64),
    /// Finished.
    Done { size: u64 },
}

/// `(peer endpoint id, hash) -> allowed`.
pub type Allow = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// Who may download what from this node.
#[derive(Clone)]
pub enum Access {
    /// Anyone who knows the endpoint id and the hash (tests, tools).
    Open,
    /// Ask for each request: `(peer endpoint id, hash) -> allowed`. Called
    /// off the async runtime, so it may block (for example to ask the
    /// clearinghouse who is in the choir).
    Check(Allow),
}

impl Access {
    pub fn check(f: impl Fn(&str, &str) -> bool + Send + Sync + 'static) -> Access {
        Access::Check(Arc::new(f))
    }
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Access::Open => "Access::Open",
            Access::Check(_) => "Access::Check",
        })
    }
}

/// The provider's event hook: rejects connections without a known peer,
/// and every request the policy does not allow. Only single-blob gets are
/// served; get-many, push and observe are off.
fn guard(access: Access) -> Option<EventSender> {
    let Access::Check(allowed) = access else {
        return None;
    };
    let mask = EventMask {
        connected: ConnectMode::Intercept,
        get: RequestMode::Intercept,
        get_many: RequestMode::Disabled,
        push: RequestMode::Disabled,
        observe: ObserveMode::Disabled,
        ..EventMask::DEFAULT
    };
    let (tx, mut rx) = EventSender::channel(64, mask);
    let peers: Arc<Mutex<HashMap<u64, String>>> = Default::default();
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match msg {
                ProviderMessage::ClientConnected(m) => {
                    let res = match m.endpoint_id {
                        Some(id) => {
                            if let Ok(mut p) = peers.lock() {
                                p.insert(m.connection_id, id.to_string());
                            }
                            Ok(())
                        }
                        None => Err(AbortReason::Permission),
                    };
                    m.tx.send(res).await.ok();
                }
                ProviderMessage::ConnectionClosed(m) => {
                    if let Ok(mut p) = peers.lock() {
                        p.remove(&m.inner.connection_id);
                    }
                }
                ProviderMessage::GetRequestReceived(m) => {
                    let peer = peers
                        .lock()
                        .ok()
                        .and_then(|p| p.get(&m.connection_id).cloned());
                    let hash = m.request.hash.to_hex().to_string();
                    let single = m.request.ranges.is_blob();
                    let f = allowed.clone();
                    tokio::spawn(async move {
                        let ok = match peer {
                            Some(peer) if single => {
                                tokio::task::spawn_blocking(move || f(&peer, &hash))
                                    .await
                                    .unwrap_or(false)
                            }
                            _ => false,
                        };
                        m.tx.send(if ok {
                            Ok(())
                        } else {
                            Err(AbortReason::Permission)
                        })
                        .await
                        .ok();
                    });
                }
                _ => {}
            }
        }
    });
    Some(tx)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One device's peer-to-peer node.
#[derive(Debug)]
pub struct Node {
    router: Router,
    store: FsStore,
    lookup: MemoryLookup,
    /// Our relay: every ChoirBird device is reachable through it.
    home: Option<RelayUrl>,
}

impl Node {
    /// Starts the node with its data in `dir` (blob store and device key,
    /// kept across restarts so the endpoint id stays the same).
    /// `access` decides who may download from it.
    pub async fn start(dir: &Path, relay: Relay, access: Access) -> Result<Node, String> {
        Self::open(dir, relay, access, GC_EVERY).await
    }

    async fn open(dir: &Path, relay: Relay, access: Access, gc: Duration) -> Result<Node, String> {
        tokio::fs::create_dir_all(dir).await.map_err(err)?;
        let key = load_or_create_key(&dir.join("p2p.key")).await?;
        let lookup = MemoryLookup::new();
        // Minimal: no third-party address lookup (n0's DNS and pkarr). Peers
        // are found through our relay (see `fetch_from`).
        let mut b = Endpoint::builder(presets::Minimal)
            .secret_key(key)
            .address_lookup(lookup.clone());
        let home = match &relay {
            Relay::ChoirBird => Some(relay_url(CHOIRBIRD_RELAY)?),
            Relay::Url(u) => Some(relay_url(u)?),
            Relay::Off => None,
        };
        b = match &home {
            Some(u) => b.relay_mode(RelayMode::custom([u.clone()])),
            None => b.relay_mode(RelayMode::Disabled),
        };
        let endpoint = b.bind().await.map_err(err)?;
        let root = dir.join("blobs");
        let opts = Options {
            gc: Some(GcConfig {
                interval: gc,
                add_protected: None,
            }),
            ..Options::new(&root)
        };
        let store = FsStore::load_with_opts(root.join("blobs.db"), opts)
            .await
            .map_err(err)?;
        let router = Router::builder(endpoint)
            .accept(iroh_blobs::ALPN, BlobsProtocol::new(&store, guard(access)))
            .spawn();
        Ok(Node {
            router,
            store,
            lookup,
            home,
        })
    }

    /// This device's endpoint id (hex public key), announced as a provider.
    pub fn id(&self) -> String {
        self.router.endpoint().id().to_string()
    }

    /// This device's current address (id, relay, direct addresses), for
    /// tests and same-network hints.
    pub fn addr(&self) -> EndpointAddr {
        self.router.endpoint().addr()
    }

    /// Tells the node how to reach a peer directly (same network, tests).
    pub fn add_peer_addr(&self, addr: EndpointAddr) {
        self.lookup.add_endpoint_info(addr);
    }

    /// After a wake-up push: the sockets may have died while the app was
    /// suspended. Re-checks the network and waits (at most `max`) until the
    /// relay is reachable again, so peers can reach this device. Returns
    /// whether it is online.
    pub async fn wake(&self, max: std::time::Duration) -> bool {
        let ep = self.router.endpoint();
        ep.network_change().await;
        tokio::time::timeout(max, ep.online()).await.is_ok()
    }

    /// After this device was registered with a choir: the relay accepts
    /// only registered devices, so an earlier refusal is retried now
    /// instead of after the reconnect back-off.
    pub async fn ensure_relay(&self) {
        let ep = self.router.endpoint();
        if self.home.is_some()
            && tokio::time::timeout(Duration::from_millis(1), ep.online())
                .await
                .is_err()
        {
            ep.network_change().await;
        }
    }

    /// Adds `bytes` (a signed set bundle) to the local store and keeps it
    /// served. Returns its hash and size to announce.
    pub async fn share(&self, bytes: Vec<u8>) -> Result<Shared, String> {
        let size = bytes.len() as u64;
        // Only our named tag keeps it: a plain add would also leave an
        // automatic tag that nothing ever removes (the blob would stay on
        // the disk after the set is deleted).
        let tt = self.store.add_bytes(bytes).temp_tag().await.map_err(err)?;
        self.keep(tt.hash()).await?;
        Ok(Shared {
            hash: tt.hash().to_hex().to_string(),
            size,
        })
    }

    /// Whether this device already has the complete blob.
    pub async fn has(&self, hash: &str) -> Result<bool, String> {
        self.store.has(parse_hash(hash)?).await.map_err(err)
    }

    /// Reads a complete local blob.
    pub async fn read(&self, hash: &str) -> Result<Vec<u8>, String> {
        let b = self.store.get_bytes(parse_hash(hash)?).await.map_err(err)?;
        Ok(b.to_vec())
    }

    /// Stops serving a blob (the set was deleted or replaced).
    pub async fn forget(&self, hash: &str) -> Result<(), String> {
        let h = parse_hash(hash)?;
        self.store
            .tags()
            .delete(tag_name(&h))
            .await
            .map(|_| ())
            .map_err(err)
    }

    /// The sets this device keeps and serves (hex hashes).
    pub async fn serving(&self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut list = self.store.tags().list().await.map_err(err)?;
        while let Some(t) = list.next().await {
            let t = t.map_err(err)?;
            if t.name.as_ref() == tag_name(&t.hash).as_bytes() {
                out.push(t.hash.to_hex().to_string());
            }
        }
        out.sort();
        Ok(out)
    }

    /// Keeps serving only the sets in `wanted` (hex hashes): every other
    /// blob loses its tag and is deleted from the disk by the next garbage
    /// collection. Also drops the automatic tags older versions left on
    /// shared sets. Returns how many sets were let go.
    pub async fn keep_only(&self, wanted: &HashSet<String>) -> Result<usize, String> {
        let mut tags = Vec::new();
        let mut list = self.store.tags().list().await.map_err(err)?;
        while let Some(t) = list.next().await {
            tags.push(t.map_err(err)?);
        }
        let mut dropped = HashSet::new();
        for t in tags {
            let hex = t.hash.to_hex().to_string();
            let ours = t.name.as_ref() == tag_name(&t.hash).as_bytes();
            if wanted.contains(&hex) {
                if !ours {
                    self.keep(t.hash).await?;
                    self.store.tags().delete(&t.name).await.map_err(err)?;
                }
            } else {
                self.store.tags().delete(&t.name).await.map_err(err)?;
                dropped.insert(hex);
            }
        }
        Ok(dropped.len())
    }

    /// Fetches `hash` from the first provider (endpoint ids) that has it,
    /// resuming partial downloads, then keeps serving it. Calls `progress`
    /// as bytes arrive. Returns the bytes.
    pub async fn fetch(
        &self,
        hash: &str,
        providers: &[String],
        mut progress: impl FnMut(Progress),
    ) -> Result<Vec<u8>, String> {
        let h = parse_hash(hash)?;
        if !self.store.has(h).await.map_err(err)? {
            let me = self.id();
            let others: Vec<&String> = providers.iter().filter(|p| **p != me).collect();
            let mut last = "no provider has this set".to_string();
            let mut ok = false;
            for (i, p) in others.iter().enumerate() {
                progress(Progress::Connecting {
                    provider: (*p).clone(),
                    n: i + 1,
                    total: others.len(),
                });
                match self.fetch_from(h, p, &mut progress).await {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err(e) => last = e,
                }
            }
            if !ok {
                return Err(last);
            }
        }
        self.keep(h).await?;
        let bytes = self.read(hash).await?;
        progress(Progress::Done {
            size: bytes.len() as u64,
        });
        Ok(bytes)
    }

    async fn fetch_from(
        &self,
        h: Hash,
        provider: &str,
        progress: &mut impl FnMut(Progress),
    ) -> Result<(), String> {
        let id = EndpointId::from_str(provider).map_err(err)?;
        if let Some(u) = &self.home {
            self.lookup
                .add_endpoint_info(EndpointAddr::new(id).with_relay_url(u.clone()));
        }
        let conn = tokio::time::timeout(
            CONNECT_TIMEOUT,
            self.router.endpoint().connect(id, iroh_blobs::ALPN),
        )
        .await
        .map_err(|_| format!("{provider}: not reachable"))?
        .map_err(err)?;
        let mut stream = self.store.remote().fetch(conn, h).stream();
        while let Some(item) = stream.next().await {
            match item {
                GetProgressItem::Progress(n) => progress(Progress::Bytes(n)),
                GetProgressItem::Done(_) => return Ok(()),
                GetProgressItem::Error(e) => return Err(err(e)),
            }
        }
        Err("download ended early".into())
    }

    /// A named tag keeps the blob from garbage collection and served.
    async fn keep(&self, h: Hash) -> Result<(), String> {
        self.store.tags().set(tag_name(&h), h).await.map_err(err)
    }

    /// Stops the endpoint. The blobs protocol shuts the store down with the
    /// router, flushing it to disk.
    pub async fn shutdown(self) -> Result<(), String> {
        self.router.shutdown().await.map_err(err)?;
        let _ = self.store.shutdown().await; // already closed by the router
        Ok(())
    }
}

fn tag_name(h: &Hash) -> String {
    format!("set/{}", h.to_hex())
}

fn parse_hash(s: &str) -> Result<Hash, String> {
    Hash::from_str(s).map_err(|e| format!("bad hash {s}: {e}"))
}

fn relay_url(s: &str) -> Result<RelayUrl, String> {
    s.parse().map_err(|e| format!("bad relay url {s}: {e}"))
}

async fn load_or_create_key(path: &Path) -> Result<SecretKey, String> {
    if let Ok(b) = tokio::fs::read(path).await {
        let arr: [u8; 32] = b
            .as_slice()
            .try_into()
            .map_err(|_| "p2p.key is damaged".to_string())?;
        return Ok(SecretKey::from_bytes(&arr));
    }
    let key = SecretKey::generate();
    tokio::fs::write(path, key.to_bytes()).await.map_err(err)?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 31 % 251) as u8).collect()
    }

    async fn pair(dir: &Path) -> (Node, Node) {
        let a = Node::start(&dir.join("a"), Relay::Off, Access::Open)
            .await
            .unwrap();
        let b = Node::start(&dir.join("b"), Relay::Off, Access::Open)
            .await
            .unwrap();
        (a, b)
    }

    /// Loopback addresses: two nodes on one machine (CI has no LAN peer).
    fn loopback(n: &Node) -> EndpointAddr {
        // The port the IPv4 socket is bound to. Not the first address in
        // `addr()`: a router's port mapping (UPnP) is listed there too, with
        // the router's own port, where nothing listens on this machine.
        let ep = n.router.endpoint();
        let port = ep
            .bound_sockets()
            .iter()
            .find(|s| s.is_ipv4())
            .map(|s| s.port())
            .unwrap();
        EndpointAddr::new(ep.id()).with_ip_addr(([127, 0, 0, 1], port).into())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_only_allowed_devices_get_a_set_and_only_their_choirs_sets() {
        let dir = tempfile::tempdir().unwrap();
        // The phone serves two sets: one for the alto's choir, one not.
        let allowed: Arc<std::sync::Mutex<Vec<(String, String)>>> = Default::default();
        let a = allowed.clone();
        let phone = Node::start(
            &dir.path().join("phone"),
            Relay::Off,
            Access::check(move |peer, hash| {
                a.lock()
                    .unwrap()
                    .iter()
                    .any(|(p, h)| p == peer && h == hash)
            }),
        )
        .await
        .unwrap();
        let ours = phone.share(bytes(50_000)).await.unwrap();
        let theirs = phone.share(bytes(60_000)).await.unwrap();
        let alto = Node::start(&dir.path().join("alto"), Relay::Off, Access::Open)
            .await
            .unwrap();
        let stranger = Node::start(&dir.path().join("x"), Relay::Off, Access::Open)
            .await
            .unwrap();
        allowed.lock().unwrap().push((alto.id(), ours.hash.clone()));
        for n in [&alto, &stranger] {
            n.add_peer_addr(loopback(&phone));
        }
        // A device that is not in the choir gets nothing.
        assert!(stranger
            .fetch(&ours.hash, &[phone.id()], |_| {})
            .await
            .is_err());
        // A member gets its choir's set, but not another choir's.
        assert!(alto
            .fetch(&theirs.hash, &[phone.id()], |_| {})
            .await
            .is_err());
        let got = alto.fetch(&ours.hash, &[phone.id()], |_| {}).await.unwrap();
        assert_eq!(got.len(), 50_000);
        for n in [phone, alto, stranger] {
            n.shutdown().await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_loopback_is_the_bound_port_not_a_routers() {
        let dir = tempfile::tempdir().unwrap();
        let (phone, member) = pair(dir.path()).await;
        // What a router's port mapping looks like: a public address with the
        // router's own port, sorted before the local ones.
        let router = ([1, 2, 3, 4], 9).into();
        phone.router.endpoint().add_external_addr(router).await;
        // The endpoint updates its address list in the background.
        tokio::time::timeout(Duration::from_secs(5), async {
            while !phone.addr().ip_addrs().any(|a| *a == router) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let bound = phone.router.endpoint().bound_sockets();
        let dialled = *loopback(&phone).ip_addrs().next().unwrap();
        assert!(bound
            .iter()
            .any(|s| s.is_ipv4() && s.port() == dialled.port()));
        phone.shutdown().await.unwrap();
        member.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_a_woken_device_still_serves_its_sets() {
        let dir = tempfile::tempdir().unwrap();
        let (phone, member) = pair(dir.path()).await;
        let shared = phone.share(bytes(100_000)).await.unwrap();
        // Without a relay it cannot get "online"; wake gives up within max.
        let t = std::time::Instant::now();
        let _ = phone.wake(std::time::Duration::from_millis(300)).await;
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
        member.add_peer_addr(loopback(&phone));
        let got = member
            .fetch(&shared.hash, &[phone.id()], |_| {})
            .await
            .unwrap();
        assert_eq!(got.len(), 100_000);
        phone.shutdown().await.unwrap();
        member.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_a_member_fetches_a_shared_set_byte_for_byte_with_progress() {
        let dir = tempfile::tempdir().unwrap();
        let (conductor, member) = pair(dir.path()).await;
        let set = bytes(3_000_000);
        let shared = conductor.share(set.clone()).await.unwrap();
        assert_eq!(shared.size, 3_000_000);
        member.add_peer_addr(loopback(&conductor));
        let mut seen = vec![];
        let got = member
            .fetch(&shared.hash, &[conductor.id()], |p| seen.push(p))
            .await
            .unwrap();
        assert_eq!(got, set);
        assert!(matches!(
            seen.first(),
            Some(Progress::Connecting { n: 1, total: 1, .. })
        ));
        assert!(seen
            .iter()
            .any(|p| matches!(p, Progress::Bytes(n) if *n > 0)));
        assert_eq!(seen.last(), Some(&Progress::Done { size: 3_000_000 }));
        assert!(member.has(&shared.hash).await.unwrap());
        conductor.shutdown().await.unwrap();
        member.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_a_member_passes_a_set_on_when_the_conductor_is_offline() {
        let dir = tempfile::tempdir().unwrap();
        let (conductor, alto) = pair(dir.path()).await;
        let tenor = Node::start(&dir.path().join("c"), Relay::Off, Access::Open)
            .await
            .unwrap();
        let shared = conductor.share(bytes(200_000)).await.unwrap();
        alto.add_peer_addr(loopback(&conductor));
        alto.fetch(&shared.hash, &[conductor.id()], |_| {})
            .await
            .unwrap();
        let conductor_id = conductor.id();
        conductor.shutdown().await.unwrap();
        // The tenor tries the (offline) conductor first, then the alto.
        tenor.add_peer_addr(loopback(&alto));
        let got = tenor
            .fetch(&shared.hash, &[conductor_id, alto.id()], |_| {})
            .await
            .unwrap();
        assert_eq!(got, bytes(200_000));
        alto.shutdown().await.unwrap();
        tenor.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_the_device_key_and_shared_sets_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let n = Node::start(&dir.path().join("a"), Relay::Off, Access::Open)
            .await
            .unwrap();
        let id = n.id();
        let shared = n.share(b"set".to_vec()).await.unwrap();
        n.shutdown().await.unwrap();
        let n = Node::start(&dir.path().join("a"), Relay::Off, Access::Open)
            .await
            .unwrap();
        assert_eq!(n.id(), id);
        assert_eq!(n.read(&shared.hash).await.unwrap(), b"set");
        // Already local: fetch needs no provider.
        assert_eq!(n.fetch(&shared.hash, &[], |_| {}).await.unwrap(), b"set");
        n.forget(&shared.hash).await.unwrap();
        n.shutdown().await.unwrap();
    }

    /// COND-21: a deleted or replaced set does not stay on the disk: only
    /// the sets still current are kept; the others are garbage collected.
    #[tokio::test(flavor = "multi_thread")]
    async fn cond_21_a_deleted_set_leaves_the_device() {
        let dir = tempfile::tempdir().unwrap();
        let gc = Duration::from_millis(100);
        let n = Node::open(&dir.path().join("a"), Relay::Off, Access::Open, gc)
            .await
            .unwrap();
        let keep = n.share(bytes(200_000)).await.unwrap();
        let gone = n.share(bytes(300_000)).await.unwrap();
        // A blob an older version shared with an automatic tag as well.
        let old = n.store.add_bytes(bytes(50_000)).await.unwrap();
        n.keep(old.hash).await.unwrap();
        let old_hex = old.hash.to_hex().to_string();
        let wanted: HashSet<String> = [keep.hash.clone(), old_hex.clone()].into();
        assert_eq!(n.keep_only(&wanted).await.unwrap(), 1);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while n.has(&gone.hash).await.unwrap() {
            assert!(
                std::time::Instant::now() < deadline,
                "the deleted set stayed"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(n.has(&keep.hash).await.unwrap());
        assert!(n.has(&old_hex).await.unwrap());
        // Only our own tags are left.
        let mut names = Vec::new();
        let mut list = n.store.tags().list().await.unwrap();
        while let Some(t) = list.next().await {
            names.push(String::from_utf8_lossy(t.unwrap().name.as_ref()).to_string());
        }
        names.sort();
        let mut want = vec![format!("set/{}", keep.hash), format!("set/{old_hex}")];
        want.sort();
        assert_eq!(names, want);
        let mut serving = vec![keep.hash.clone(), old_hex.clone()];
        serving.sort();
        assert_eq!(n.serving().await.unwrap(), serving);
        // Letting everything go empties the store.
        assert_eq!(n.keep_only(&HashSet::new()).await.unwrap(), 2);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while n.has(&keep.hash).await.unwrap() || n.has(&old_hex).await.unwrap() {
            assert!(std::time::Instant::now() < deadline, "sets stayed");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        n.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_fetch_fails_clearly_without_a_provider_or_with_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let n = Node::start(&dir.path().join("a"), Relay::Off, Access::Open)
            .await
            .unwrap();
        let missing = Hash::new(b"nobody has this").to_hex().to_string();
        assert!(n
            .fetch(&missing, &[], |_| {})
            .await
            .unwrap_err()
            .contains("no provider"));
        assert!(n.has("zz").await.unwrap_err().contains("bad hash"));
        assert!(n
            .fetch(&missing, &["not-a-key".into()], |_| {})
            .await
            .is_err());
        assert!(
            Node::start(&dir.path().join("b"), Relay::Url("::".into()), Access::Open)
                .await
                .is_err()
        );
        std::fs::create_dir_all(dir.path().join("c")).unwrap();
        std::fs::write(dir.path().join("c/p2p.key"), b"short").unwrap();
        assert!(Node::start(&dir.path().join("c"), Relay::Off, Access::Open)
            .await
            .unwrap_err()
            .contains("damaged"));
        n.shutdown().await.unwrap();
    }
}
