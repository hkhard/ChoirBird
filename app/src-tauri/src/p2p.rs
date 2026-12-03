//! COND-20: the device's peer-to-peer node (`cantor_p2p`) inside the app.
//!
//! One node per app, started at launch on Tauri's async runtime, so the
//! device serves the sets it has while the app is open. Sets are fetched
//! from the devices the clearinghouse lists, with progress sent to the UI
//! as `p2p-progress` events.

use std::path::PathBuf;

use cantor_choir::client::SetInfo;
use cantor_p2p::{Node, Progress, Relay};
use serde::Serialize;
use tauri::{Emitter, Manager};
use tokio::sync::OnceCell;

/// The node, started once.
#[derive(Default)]
pub struct P2p {
    node: OnceCell<Result<Node, String>>,
    dir: std::sync::OnceLock<PathBuf>,
}

impl P2p {
    async fn node(&self) -> Result<&Node, String> {
        let dir = self.dir.get().cloned().ok_or("peer-to-peer is not ready")?;
        self.node
            .get_or_init(|| async move { Node::start(&dir, Relay::ChoirBird).await })
            .await
            .as_ref()
            .map_err(|e| e.clone())
    }
}

/// Starts the node in the background (data in `<user>/p2p`).
pub fn start(app: &tauri::AppHandle, user: PathBuf) {
    let p = app.state::<P2p>();
    let _ = p.dir.set(user.join("p2p"));
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = h.state::<P2p>().node().await {
            log::warn!("p2p: {e}");
        }
    });
}

/// Progress of one set, for the UI (`p2p-progress`).
#[derive(Debug, Clone, Serialize)]
pub struct SetProgress {
    pub set_id: String,
    pub name: String,
    /// "connecting", "receiving", "done" or "waiting" (nobody online has it).
    pub state: &'static str,
    pub bytes: u64,
    pub size: u64,
    /// Which device is being tried, of how many.
    pub device: usize,
    pub devices: usize,
}

/// Fetches a peer-to-peer set (blocking; call off the main thread) and
/// returns its bytes and this device's endpoint id.
pub fn fetch(app: &tauri::AppHandle, s: &SetInfo) -> Result<(Vec<u8>, String), String> {
    let mut p = SetProgress {
        set_id: s.set_id.clone(),
        name: s.name.clone(),
        state: "connecting",
        bytes: 0,
        size: s.size,
        device: 0,
        devices: s.providers.len(),
    };
    let h = app.clone();
    let res = tauri::async_runtime::block_on(async {
        let node = h.state::<P2p>().inner().node().await?;
        let bytes = node
            .fetch(&s.blake3, &s.providers, |ev| {
                match ev {
                    Progress::Connecting { n, total, .. } => {
                        p.state = "connecting";
                        p.device = n;
                        p.devices = total;
                    }
                    Progress::Bytes(b) => {
                        p.state = "receiving";
                        p.bytes = b;
                    }
                    Progress::Done { size } => {
                        p.state = "done";
                        p.bytes = size;
                        p.size = size;
                    }
                }
                let _ = h.emit("p2p-progress", p.clone());
            })
            .await;
        bytes.map(|b| (b, node.id()))
    });
    if res.is_err() {
        p.state = "waiting";
        let _ = app.emit("p2p-progress", p);
    }
    res
}

/// Shares a signed bundle: returns (blake3, size, endpoint id).
pub fn share(app: &tauri::AppHandle, bytes: Vec<u8>) -> Result<(String, u64, String), String> {
    let h = app.clone();
    tauri::async_runtime::block_on(async {
        let node = h.state::<P2p>().inner().node().await?;
        let s = node.share(bytes).await?;
        Ok((s.hash, s.size, node.id()))
    })
}
