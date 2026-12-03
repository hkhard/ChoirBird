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

use std::{path::Path, str::FromStr, time::Duration};

use iroh::{
    address_lookup::memory::MemoryLookup, endpoint::presets, protocol::Router, Endpoint,
    EndpointId, RelayMode, RelayUrl, SecretKey,
};
use iroh_blobs::{api::remote::GetProgressItem, store::fs::FsStore, BlobsProtocol, Hash};
use n0_future::StreamExt;

pub use iroh::EndpointAddr;

/// The ChoirBird relay (server/relay): a Cloudflare Worker that forwards
/// encrypted iroh packets and stores nothing.
pub const CHOIRBIRD_RELAY: &str = "https://choirbird-relay.hans-hard.workers.dev";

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

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One device's peer-to-peer node.
#[derive(Debug)]
pub struct Node {
    router: Router,
    store: FsStore,
    lookup: MemoryLookup,
}

impl Node {
    /// Starts the node with its data in `dir` (blob store and device key,
    /// kept across restarts so the endpoint id stays the same).
    pub async fn start(dir: &Path, relay: Relay) -> Result<Node, String> {
        tokio::fs::create_dir_all(dir).await.map_err(err)?;
        let key = load_or_create_key(&dir.join("p2p.key")).await?;
        let lookup = MemoryLookup::new();
        let mut b = Endpoint::builder(presets::N0)
            .secret_key(key)
            .address_lookup(lookup.clone());
        b = match &relay {
            Relay::ChoirBird => b.relay_mode(RelayMode::custom([relay_url(CHOIRBIRD_RELAY)?])),
            Relay::Url(u) => b.relay_mode(RelayMode::custom([relay_url(u)?])),
            Relay::Off => b.relay_mode(RelayMode::Disabled),
        };
        let endpoint = b.bind().await.map_err(err)?;
        let store = FsStore::load(dir.join("blobs")).await.map_err(err)?;
        let router = Router::builder(endpoint)
            .accept(iroh_blobs::ALPN, BlobsProtocol::new(&store, None))
            .spawn();
        Ok(Node {
            router,
            store,
            lookup,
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

    /// Adds `bytes` (a signed set bundle) to the local store and keeps it
    /// served. Returns its hash and size to announce.
    pub async fn share(&self, bytes: Vec<u8>) -> Result<Shared, String> {
        let size = bytes.len() as u64;
        let tag = self.store.add_bytes(bytes).await.map_err(err)?;
        self.keep(tag.hash).await?;
        Ok(Shared {
            hash: tag.hash.to_hex().to_string(),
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
        let a = Node::start(&dir.join("a"), Relay::Off).await.unwrap();
        let b = Node::start(&dir.join("b"), Relay::Off).await.unwrap();
        (a, b)
    }

    /// Loopback addresses: two nodes on one machine (CI has no LAN peer).
    fn loopback(n: &Node) -> EndpointAddr {
        let a = n.addr();
        let port = a.ip_addrs().next().map(|s| s.port()).unwrap();
        EndpointAddr::new(a.id).with_ip_addr(([127, 0, 0, 1], port).into())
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
        let tenor = Node::start(&dir.path().join("c"), Relay::Off)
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
        let n = Node::start(&dir.path().join("a"), Relay::Off)
            .await
            .unwrap();
        let id = n.id();
        let shared = n.share(b"set".to_vec()).await.unwrap();
        n.shutdown().await.unwrap();
        let n = Node::start(&dir.path().join("a"), Relay::Off)
            .await
            .unwrap();
        assert_eq!(n.id(), id);
        assert_eq!(n.read(&shared.hash).await.unwrap(), b"set");
        // Already local: fetch needs no provider.
        assert_eq!(n.fetch(&shared.hash, &[], |_| {}).await.unwrap(), b"set");
        n.forget(&shared.hash).await.unwrap();
        n.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cond_20_fetch_fails_clearly_without_a_provider_or_with_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let n = Node::start(&dir.path().join("a"), Relay::Off)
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
        assert!(Node::start(&dir.path().join("b"), Relay::Url("::".into()))
            .await
            .is_err());
        std::fs::create_dir_all(dir.path().join("c")).unwrap();
        std::fs::write(dir.path().join("c/p2p.key"), b"short").unwrap();
        assert!(Node::start(&dir.path().join("c"), Relay::Off)
            .await
            .unwrap_err()
            .contains("damaged"));
        n.shutdown().await.unwrap();
    }
}
