//! COND-20: the device's peer-to-peer node (`cantor_p2p`) inside the app.
//!
//! One node per process, started at launch on Tauri's async runtime, so
//! the device serves the sets it has while the app is open. Sets are
//! fetched from the devices the clearinghouse lists, with progress sent to
//! the UI as `p2p-progress` events.
//!
//! Wake-up push: the OS starts or resumes the app for a silent push
//! (`push_ios.rs`, `WakeService.kt`), which calls [`wake`]. The node is a
//! process global so this also works when Android starts the process for a
//! push without the UI.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use cantor_choir::client::SetInfo;
use cantor_p2p::{Node, Progress, Relay};
use serde::Serialize;
use tauri::Emitter;
use tokio::sync::OnceCell;

/// Tauri state marker (the node itself is a process global).
#[derive(Default)]
pub struct P2p;

static NODE: OnceCell<Result<Node, String>> = OnceCell::const_new();
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// This device's push token: (platform, token), set by the native side.
static PUSH: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Sets this device shared or fetched lately: kept by [`prune`] even before
/// the server lists them (a publish announces right after sharing).
static RECENT: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());
const RECENT_FOR: std::time::Duration = std::time::Duration::from_secs(15 * 60);

fn remember(hash: &str) {
    if let Ok(mut r) = RECENT.lock() {
        r.retain(|(_, at)| at.elapsed() < RECENT_FOR);
        r.push((hash.to_string(), std::time::Instant::now()));
    }
}

/// COND-21: keep only the sets in `keep` (plus the recent ones); the rest
/// leave the store at its next garbage collection.
pub fn prune(keep: &std::collections::HashSet<String>) {
    let mut keep = keep.clone();
    if let Ok(r) = RECENT.lock() {
        keep.extend(
            r.iter()
                .filter(|(_, at)| at.elapsed() < RECENT_FOR)
                .map(|(h, _)| h.clone()),
        );
    }
    tauri::async_runtime::block_on(async {
        match node().await {
            Ok(n) => match n.keep_only(&keep).await {
                Ok(0) => {}
                Ok(k) => log::info!("p2p: let go of {k} old set(s)"),
                Err(e) => log::warn!("p2p: prune: {e}"),
            },
            Err(e) => log::warn!("p2p: {e}"),
        }
    })
}

async fn node() -> Result<&'static Node, String> {
    let dir = DIR.get().cloned().ok_or("peer-to-peer is not ready")?;
    // COND-20: serve only the choir's own devices (`choir::peer_access`).
    let user = dir.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    NODE.get_or_init(|| async move {
        Node::start(&dir, Relay::ChoirBird, crate::choir::peer_access(user)).await
    })
    .await
    .as_ref()
    .map_err(|e| e.clone())
}

/// Sets where the node keeps its data (`<user>/p2p`); the first call wins.
pub fn set_user_dir(user: PathBuf) {
    let _ = DIR.set(user.join("p2p"));
}

/// Starts the node in the background (data in `<user>/p2p`).
pub fn start(_app: &tauri::AppHandle, user: PathBuf) {
    set_user_dir(user);
    tauri::async_runtime::spawn(async move {
        if let Err(e) = node().await {
            log::warn!("p2p: {e}");
        }
    });
}

#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
/// The native side got a push token ("apns", "apns-sandbox" or "fcm").
pub fn set_push_token(platform: &str, token: &str) {
    if let Ok(mut p) = PUSH.lock() {
        *p = Some((platform.to_string(), token.to_string()));
    }
}

pub fn push_token() -> Option<(String, String)> {
    PUSH.lock().ok().and_then(|p| p.clone())
}

/// This device's endpoint id, if the node runs.
pub fn me() -> Option<String> {
    tauri::async_runtime::block_on(async { node().await.ok().map(|n| n.id()) })
}

#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
/// This device was just registered with a choir: make sure the relay
/// (which only accepts registered devices) is connected.
pub fn ensure_relay() {
    tauri::async_runtime::spawn(async {
        if let Ok(n) = node().await {
            n.ensure_relay().await;
        }
    });
}

/// How long a woken device stays up to serve (iOS gives about 30 s).
pub const SERVE_AFTER_WAKE: Duration = Duration::from_secs(25);

#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
/// A wake-up push arrived: bring the node back online and keep serving for
/// [`SERVE_AFTER_WAKE`]. Blocks; call from a background thread.
pub fn wake() {
    tauri::async_runtime::block_on(async {
        match node().await {
            Ok(n) => {
                let online = n.wake(Duration::from_secs(10)).await;
                log::info!("p2p: woken by push, online={online}");
                tokio::time::sleep(SERVE_AFTER_WAKE).await;
            }
            Err(e) => log::warn!("p2p wake: {e}"),
        }
    });
}

/// After asking the server to wake providers: they need a few seconds to
/// get the push and reconnect.
pub fn after_wake(app: &tauri::AppHandle, s: &SetInfo) {
    let _ = app.emit(
        "p2p-progress",
        SetProgress {
            set_id: s.set_id.clone(),
            name: s.name.clone(),
            state: "waking",
            bytes: 0,
            size: s.size,
            device: 0,
            devices: s.providers.len(),
        },
    );
    std::thread::sleep(Duration::from_secs(8));
}

/// Progress of one set, for the UI (`p2p-progress`).
#[derive(Debug, Clone, Serialize)]
pub struct SetProgress {
    pub set_id: String,
    pub name: String,
    /// "connecting", "receiving", "done", "waking" (pushing the devices
    /// that have it) or "waiting" (nobody online has it).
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
        let node = node().await?;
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
        if bytes.is_ok() {
            remember(&s.blake3);
        }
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
    let _ = app;
    tauri::async_runtime::block_on(async {
        let node = node().await?;
        let s = node.share(bytes).await?;
        remember(&s.hash);
        Ok((s.hash, s.size, node.id()))
    })
}
