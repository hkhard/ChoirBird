//! ConductorBird and choir membership (COND-01..08).
//!
//! - [`sign`]: Ed25519 signatures on set bundles (COND-03).
//! - [`totp`]: the rehearsal code (COND-05).
//! - [`client`]: the clearinghouse API over a [`client::Transport`].
//! - Here: what each side keeps on disk ([`Memberships`] on a member's
//!   device, [`ConductorState`] in ConductorBird) and the sync steps:
//!   [`accept`] a bundle, [`pull`] new versions, [`scan_folder`] and
//!   [`write_to_folder`] for Dropbox / Google Drive folders (COND-07).
//!
//! Design: `docs/conductorbird.md`. No platform code: the app supplies
//! the HTTP transport and the paths.

pub mod client;
pub mod dates;
pub mod peers;
pub mod register;
pub mod sign;
pub mod totp;
pub mod xlsx;

use cantor_library::store::SetOrigin;
use client::{ApiError, Client, Joined, SetInfo, Transport};
use serde::{Deserialize, Serialize};
use sign::{verify_bundle, ConductorKey, VerifyError};
pub use sign::{ChangeOp, SetChange};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `N` random bytes from the operating system.
pub fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| format!("random: {e}"))?;
    Ok(b)
}

const WORDS: &[&str] = &[
    "alto", "aria", "bass", "bell", "bird", "bow", "cello", "chord", "clef", "coda", "drum",
    "duet", "echo", "fife", "flute", "forte", "fugue", "gong", "harp", "horn", "hymn", "key",
    "lark", "lute", "lyre", "march", "motet", "note", "oboe", "opera", "organ", "piano", "pitch",
    "psalm", "reed", "rest", "rondo", "scale", "score", "solo", "sonata", "song", "staff", "swan",
    "tempo", "tenor", "tone", "trill", "tuba", "tune", "verse", "viola", "waltz", "wren", "zither",
    "lento", "largo", "presto", "cantor", "carol", "choir", "dolce", "finch", "robin",
];

/// A password the conductor can say aloud: three words and two digits
/// ("viola-lark-motet-42"), about 34 bits. Enough with the 5-try lock.
pub fn suggest_password() -> Result<String, String> {
    let r = random::<5>()?;
    let w = |i: usize| WORDS[r[i] as usize % WORDS.len()];
    Ok(format!(
        "{}-{}-{}-{:02}",
        w(0),
        w(1),
        w(2),
        u16::from_le_bytes([r[3], r[4]]) % 100
    ))
}

fn load_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let b = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    cantor_library::import::write_atomic(path, &b).map_err(|e| e.to_string())
}

/// COND-07: the file a conductor puts in a shared folder so members can
/// join without a server. It names the choir and the conductor's public
/// key; members compare [`fingerprint`] with the one the conductor shows.
pub const CHOIR_CARD: &str = "ChoirBird choir.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChoirCard {
    pub format: u32,
    pub choir_id: String,
    pub choir_name: String,
    pub conductor_name: String,
    pub conductor_key: String,
}

/// COND-19: how a folder-choir transfer code starts.
pub const TRANSFER_PREFIX: &str = "CBT1-";

/// Write the choir card into `dir`.
pub fn write_choir_card(dir: &Path, card: &ChoirCard) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let p = dir.join(CHOIR_CARD);
    save_json(&p, card)?;
    Ok(p)
}

/// Read the choir card from `dir`.
pub fn read_choir_card(dir: &Path) -> Result<ChoirCard, String> {
    let p = dir.join(CHOIR_CARD);
    let b = std::fs::read(&p).map_err(|_| {
        format!(
            "no \"{CHOIR_CARD}\" in {}: is this the choir's shared folder?",
            dir.display()
        )
    })?;
    let c: ChoirCard =
        serde_json::from_slice(&b).map_err(|_| format!("{CHOIR_CARD} is damaged"))?;
    if c.choir_id.is_empty() || c.conductor_key.is_empty() {
        return Err(format!("{CHOIR_CARD} is incomplete"));
    }
    sign::ConductorKey::check_public(&c.conductor_key)
        .map_err(|_| format!("{CHOIR_CARD} has no valid conductor key"))?;
    Ok(c)
}

/// A short code for a conductor key ("K7QM-2XPA"), read aloud or shown so
/// members can check that the folder's card is really their conductor's.
pub fn fingerprint(public_key: &str) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(public_key.as_bytes());
    let s = totp::base32_encode(&h[..5]);
    format!("{}-{}", &s[..4], &s[4..8])
}

/// A new random id for a choir with no server ("local-…").
pub fn local_choir_id() -> Result<String, String> {
    use base64::Engine;
    Ok(format!(
        "local-{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random::<9>()?)
    ))
}

/// One choir this device has joined.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Membership {
    pub server: String,
    pub choir_id: String,
    pub choir_name: String,
    pub conductor_name: String,
    /// The conductor's public key (base64url): sets signed by it are trusted.
    pub conductor_key: String,
    /// COND-16: the keys of the conductor's signed-in Macs, as the server
    /// last listed them. `None` until fetched: then `conductor_key` alone
    /// is trusted. Once fetched, exactly these (a revoked Mac drops out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conductor_keys: Option<Vec<String>>,
    pub member_id: String,
    pub name: String,
    pub part: String,
    /// Bearer key for the clearinghouse. Secret.
    pub device_key: String,
    /// Highest version imported per set id (a bundle, or COND-21 a
    /// rename or delete).
    pub versions: BTreeMap<String, u64>,
    /// COND-21: the name the conductor last gave each set. A member's own
    /// name for a set stays until the conductor renames it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// COND-07: shared folder (Dropbox, Google Drive) to read sets from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

impl Membership {
    /// COND-16: the keys whose sets this membership accepts.
    pub fn trusted(&self) -> Vec<&str> {
        match &self.conductor_keys {
            Some(keys) => keys.iter().map(String::as_str).collect(),
            None => vec![self.conductor_key.as_str()],
        }
    }
}

/// COND-16: fetch the conductor's active keys of a server choir over TLS
/// and keep them (a Mac that signed out or was revoked drops out). Folder
/// choirs keep the card's key. Returns whether the list changed.
pub fn refresh_keys<T: Transport>(
    transport: &T,
    ms: &mut Memberships,
    choir: &str,
) -> Result<bool, ApiError> {
    let Some(m) = ms.get(choir) else {
        return Ok(false);
    };
    if m.server.is_empty() || m.device_key.is_empty() {
        return Ok(false);
    }
    let keys = Client::new(&m.server, transport).conductor_keys(&m.device_key, choir)?;
    let keys: Vec<String> = keys
        .into_iter()
        .filter(|k| ConductorKey::check_public(k).is_ok())
        .collect();
    let m = ms.get_mut(choir).expect("checked above");
    let changed = m.conductor_keys.as_ref() != Some(&keys);
    m.conductor_keys = Some(keys);
    Ok(changed)
}

/// What a member's device keeps (`.choir/memberships.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memberships {
    pub choirs: Vec<Membership>,
}

impl Memberships {
    /// Missing or unreadable files give no memberships.
    pub fn load(path: &Path) -> Memberships {
        let mut ms: Memberships = load_json(path);
        // COND-20: a choir joined on the server gets its sets peer to peer;
        // a shared folder (an option before) is no longer read for it.
        for m in ms.choirs.iter_mut().filter(|m| !m.server.is_empty()) {
            m.folder = None;
        }
        ms
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        save_json(path, self)
    }
    /// Add (or replace, for the same choir) after a successful join.
    pub fn add(&mut self, server: &str, j: Joined) {
        let old = self.get(&j.choir_id).cloned().unwrap_or_default();
        self.choirs.retain(|m| m.choir_id != j.choir_id);
        self.choirs.push(Membership {
            server: server.trim_end_matches('/').to_string(),
            choir_id: j.choir_id,
            choir_name: j.choir_name,
            conductor_name: j.conductor_name,
            conductor_key: j.conductor_key,
            conductor_keys: j.conductor_keys,
            member_id: j.member_id,
            name: j.name,
            part: j.part,
            device_key: j.device_key,
            versions: old.versions,
            names: old.names,
            folder: old.folder,
        });
    }
    /// COND-07: join through a shared folder (no server): trust the key on
    /// the folder's choir card. Rejoining keeps the versions seen.
    pub fn add_folder(&mut self, card: ChoirCard, folder: &str, name: &str, part: &str) {
        let old = self.get(&card.choir_id).cloned().unwrap_or_default();
        self.choirs.retain(|m| m.choir_id != card.choir_id);
        self.choirs.push(Membership {
            server: String::new(),
            choir_id: card.choir_id,
            choir_name: card.choir_name,
            conductor_name: card.conductor_name,
            conductor_key: card.conductor_key,
            name: name.trim().to_string(),
            part: part.trim().to_string(),
            versions: old.versions,
            names: old.names,
            folder: Some(folder.to_string()),
            ..Default::default()
        });
    }
    pub fn get(&self, choir: &str) -> Option<&Membership> {
        self.choirs.iter().find(|m| m.choir_id == choir)
    }
    pub fn get_mut(&mut self, choir: &str) -> Option<&mut Membership> {
        self.choirs.iter_mut().find(|m| m.choir_id == choir)
    }
    /// Leave a choir. Its sets stay in the library.
    pub fn remove(&mut self, choir: &str) -> bool {
        let n = self.choirs.len();
        self.choirs.retain(|m| m.choir_id != choir);
        n != self.choirs.len()
    }
    pub fn trusted_keys(&self) -> Vec<&str> {
        self.choirs.iter().flat_map(|m| m.trusted()).collect()
    }
    /// Remember that `version` of `set` was imported.
    pub fn record(&mut self, choir: &str, set: &str, version: u64) {
        if let Some(m) = self.get_mut(choir) {
            let v = m.versions.entry(set.to_string()).or_default();
            *v = (*v).max(version);
        }
    }
    /// COND-21: the name the conductor last gave `set`, if known.
    pub fn conductor_name_of(&self, choir: &str, set: &str) -> Option<&str> {
        self.get(choir)
            .and_then(|m| m.names.get(set))
            .map(String::as_str)
    }
    /// COND-21: remember the name the conductor gave `set`.
    pub fn record_name(&mut self, choir: &str, set: &str, name: &str) {
        if let Some(m) = self.get_mut(choir) {
            m.names.insert(set.to_string(), name.to_string());
        }
    }
    fn seen(&self, choir: &str, set: &str) -> u64 {
        self.get(choir)
            .and_then(|m| m.versions.get(set).copied())
            .unwrap_or(0)
    }
}

/// COND-02/03: check a bundle's signature against the choirs this device
/// joined. The key must be the conductor's key of the very choir the
/// signature names. Returns the origin to store on the imported setlist.
pub fn accept(bundle: &[u8], ms: &Memberships) -> Result<SetOrigin, VerifyError> {
    let v = verify_bundle(bundle, &ms.trusted_keys())?;
    let m = ms
        .choirs
        .iter()
        .find(|m| m.choir_id == v.choir && m.trusted().contains(&v.key.as_str()))
        .ok_or(VerifyError::UnknownKey)?;
    Ok(SetOrigin {
        choir_id: m.choir_id.clone(),
        choir_name: m.choir_name.clone(),
        conductor_name: m.conductor_name.clone(),
        set_id: v.set,
        version: v.version,
    })
}

/// COND-06: download the sets of `choir` that are newer than the ones
/// imported. The caller [`accept`]s, imports and [`Memberships::record`]s
/// each. COND-20: sets shared peer to peer (non-empty `blake3`) come from
/// `p2p` (given the set and its providers); a set it cannot get now is
/// left for the next sync. Older uploaded sets still come from the server.
pub fn pull<T: Transport>(
    transport: &T,
    ms: &Memberships,
    choir: &str,
    p2p: &mut dyn FnMut(&SetInfo) -> Result<Vec<u8>, String>,
) -> Result<Vec<(SetInfo, Vec<u8>)>, ApiError> {
    pull_all(transport, ms, choir, p2p).map(|p| p.sets)
}

/// What one sync of a server choir brought.
#[derive(Debug, Default)]
pub struct Pulled {
    /// New bundles (the caller accepts, imports and records each).
    pub sets: Vec<(SetInfo, Vec<u8>)>,
    /// COND-21: the conductor's renames and deletes that are new to this
    /// device, already verified against the conductor's keys. Apply them
    /// after importing `sets`, then record their versions.
    pub changes: Vec<(SetChange, ChangeOp)>,
}

/// COND-21: a change for `choir` that is new to this device and signed by
/// its conductor.
fn new_change(ms: &Memberships, choir: &str, c: &SetChange) -> Option<ChangeOp> {
    let m = ms.get(choir)?;
    if c.choir != choir || c.version <= ms.seen(choir, &c.set) {
        return None;
    }
    c.verify(&m.trusted()).ok()
}

/// [`pull`] plus the conductor's renames and deletes (COND-21).
pub fn pull_all<T: Transport>(
    transport: &T,
    ms: &Memberships,
    choir: &str,
    p2p: &mut dyn FnMut(&SetInfo) -> Result<Vec<u8>, String>,
) -> Result<Pulled, ApiError> {
    let m = ms.get(choir).ok_or_else(|| ApiError {
        status: 404,
        code: "not_member".into(),
        message: "not a member of this choir".into(),
    })?;
    let mut out = Pulled::default();
    // COND-07: a choir joined through a folder has no server.
    if m.server.is_empty() || m.device_key.is_empty() {
        return Ok(out);
    }
    let c = Client::new(&m.server, transport);
    for s in c.sets(&m.device_key, choir)? {
        if let Some(ch) = s.change.as_ref().filter(|ch| ch.set == s.set_id) {
            if let Some(op) = new_change(ms, choir, ch) {
                out.changes.push((ch.clone(), op));
            }
        }
        if s.deleted {
            continue;
        }
        if s.version > ms.seen(choir, &s.set_id) {
            let b = if s.blake3.is_empty() {
                c.download(&m.device_key, choir, &s.set_id)?
            } else {
                // Not available now (nobody with it online): skipped and
                // tried again at the next sync. `p2p` reports the reason.
                match p2p(&s) {
                    Ok(b) => b,
                    Err(_) => continue,
                }
            };
            out.sets.push((s, b));
        }
    }
    Ok(out)
}

/// COND-07: the trusted bundles in a shared folder that are newer than
/// the ones imported: `(path, bytes, origin)`. Others are skipped quietly
/// (unsigned, unknown conductor, old version, unreadable).
pub fn scan_folder(dir: &Path, ms: &Memberships) -> Vec<(PathBuf, Vec<u8>, SetOrigin)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str())
                        == Some(cantor_library::bundle::BUNDLE_EXT)
                })
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    let mut best: BTreeMap<(String, String), (PathBuf, Vec<u8>, SetOrigin)> = BTreeMap::new();
    for p in paths {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(o) = accept(&b, ms) else { continue };
        if o.version <= ms.seen(&o.choir_id, &o.set_id) {
            continue;
        }
        let k = (o.choir_id.clone(), o.set_id.clone());
        if best.get(&k).is_none_or(|(_, _, x)| x.version < o.version) {
            best.insert(k, (p, b, o));
        }
    }
    best.into_values().collect()
}

/// COND-07: write a signed bundle into the shared folder as
/// `<set name>.cantorset` (replacing the previous version). Returns the path.
pub fn write_to_folder(dir: &Path, set_name: &str, bundle: &[u8]) -> Result<PathBuf, String> {
    let p = folder_file(dir, set_name);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    cantor_library::import::write_atomic(&p, bundle).map_err(|e| e.to_string())?;
    Ok(p)
}

/// COND-21: file extension of a signed rename or delete in a shared folder.
pub const CHANGE_EXT: &str = "cantorchange";

/// COND-21: write the conductor's signed change into a shared folder
/// (`<set>.cantorchange`, replacing an older one), and move or remove the
/// set's bundle file (`old_name`) to match.
pub fn write_change_to_folder(
    dir: &Path,
    old_name: &str,
    c: &SetChange,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("{}.{CHANGE_EXT}", folder_stem(&c.set)));
    let json = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    cantor_library::import::write_atomic(&p, &json).map_err(|e| e.to_string())?;
    let old = folder_file(dir, old_name);
    if old.exists() {
        match c.op() {
            Some(ChangeOp::Rename(n)) => {
                let new = folder_file(dir, &n);
                if new != old {
                    std::fs::rename(&old, &new).map_err(|e| e.to_string())?;
                }
            }
            Some(ChangeOp::Delete) => std::fs::remove_file(&old).map_err(|e| e.to_string())?,
            None => {}
        }
    }
    Ok(p)
}

/// COND-21: the signed renames and deletes in a shared folder that are new
/// to this device (verified against the conductor's keys).
pub fn scan_folder_changes(dir: &Path, ms: &Memberships) -> Vec<(SetChange, ChangeOp)> {
    let mut out: Vec<(SetChange, ChangeOp)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(CHANGE_EXT))
                .filter_map(|p| serde_json::from_slice::<SetChange>(&std::fs::read(p).ok()?).ok())
                .filter_map(|c| new_change(ms, &c.choir.clone(), &c).map(|op| (c, op)))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(c, _)| c.version);
    out
}

/// The bundle file of set `set_name` in a shared folder.
pub fn folder_file(dir: &Path, set_name: &str) -> PathBuf {
    dir.join(format!(
        "{}.{}",
        folder_stem(set_name),
        cantor_library::bundle::BUNDLE_EXT
    ))
}

fn folder_stem(set_name: &str) -> String {
    let stem: String = set_name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string();
    if stem.is_empty() {
        "Set".to_string()
    } else {
        stem
    }
}

/// Where one setlist was published.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PublishedSet {
    pub choir_id: String,
    pub set_id: String,
    pub version: u64,
}

/// What ConductorBird keeps (`.conductor/conductor.json`). Holds secrets
/// (API key, signing seed): app data, never synced or bundled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConductorState {
    pub server: String,
    pub conductor_id: String,
    pub name: String,
    pub email: String,
    /// Bearer key for the clearinghouse.
    pub api_key: String,
    /// Ed25519 seed, base64url.
    pub signing_seed: String,
    pub choirs: Vec<client::Choir>,
    /// Per local setlist id.
    pub published: BTreeMap<String, PublishedSet>,
    /// COND-07: shared folder per choir id.
    pub folders: BTreeMap<String, String>,
    /// COND-10/11/12: the conductor's settings.
    pub settings: ConductorSettings,
    /// COND-16: this Mac's device at the clearinghouse.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub device_id: String,
    /// COND-16: the account's owner email (`email` is who signed in: the
    /// owner, or a score admin of this account).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account_email: String,
    /// COND-16: "owner" or "admin" (empty: from before COND-16, owner).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// COND-16: the signing seed that folder choirs' cards carry, kept
    /// after sign-out so their members keep trusting new sets. Secret.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub folder_seed: String,
}

/// COND-12: ConductorBird's settings (the Settings window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConductorSettings {
    /// COND-10: seconds per rehearsal code: 30, 60 or 180.
    pub code_step: u64,
    /// COND-11: show a QR code beside the rehearsal code that lets anyone
    /// in the room join (they type their name).
    pub qr_join: bool,
    /// COND-21: deleting a published setlist: "ask", "remove" (also from
    /// the choir's devices) or "keep" (only on this computer).
    pub on_delete: String,
    /// COND-22: keys of the note editor: "musescore", "sibelius",
    /// "dorico" or "finale".
    pub keymap: String,
}

impl Default for ConductorSettings {
    fn default() -> Self {
        ConductorSettings {
            code_step: 30,
            qr_join: true,
            on_delete: "ask".into(),
            keymap: "musescore".into(),
        }
    }
}

/// COND-05/10/11: what the rehearsal screen shows for a server choir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoomCode {
    pub code: String,
    pub seconds_left: u64,
    pub step: u64,
    /// COND-11: the join URL for the QR code (`None` when QR join is off).
    pub pass_url: Option<String>,
    /// COND-11: the QR code as SVG.
    pub qr_svg: Option<String>,
}

/// COND-11: a QR code for `text` as a small SVG (dark modules on white,
/// with the quiet zone, so phone cameras read it on any theme).
pub fn qr_svg(text: &str) -> Result<String, String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    Ok(code
        .render::<svg::Color<'_>>()
        .min_dimensions(256, 256)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build())
}

impl ConductorState {
    pub fn load(path: &Path) -> ConductorState {
        let mut st: ConductorState = load_json(path);
        // COND-20: only folder choirs have a folder; a choir through
        // ChoirBird goes peer to peer (an extra folder was an option before).
        let local: std::collections::HashSet<String> = st
            .choirs
            .iter()
            .filter(|c| c.local)
            .map(|c| c.choir_id.clone())
            .collect();
        st.folders.retain(|k, _| local.contains(k));
        st
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        save_json(path, self)
    }
    /// COND-05/10/11: the rehearsal code of `choir` at `unix`, with the QR
    /// join pass when the settings ask for it. The pass is valid until one
    /// code step after this code changes.
    pub fn room_code(&mut self, choir: &str, unix: u64) -> Result<RoomCode, String> {
        let c = self.choir(choir).ok_or("unknown choir")?.clone();
        let secret = c
            .rehearsal_secret
            .ok_or("this choir has no rehearsal code")?;
        let step = c.code_step.unwrap_or(self.settings.code_step);
        let step = if totp::STEPS.contains(&step) {
            step
        } else {
            totp::STEP
        };
        let code = totp::rehearsal_code_step(&secret, unix, step).ok_or("bad choir secret")?;
        let seconds_left = totp::seconds_left_step(unix, step);
        let (pass_url, qr_svg) = if self.settings.qr_join && !self.server.is_empty() {
            let exp = unix + seconds_left + step;
            let pass = self.key()?.sign_pass(choir, exp);
            let url = client::pass_url(&self.server, &pass);
            let svg = qr_svg(&url)?;
            (Some(url), Some(svg))
        } else {
            (None, None)
        };
        Ok(RoomCode {
            code,
            seconds_left,
            step,
            pass_url,
            qr_svg,
        })
    }
    /// The signing key, made on first use.
    pub fn key(&mut self) -> Result<ConductorKey, String> {
        if self.signing_seed.is_empty() {
            self.signing_seed = ConductorKey::generate()?.seed();
        }
        ConductorKey::from_seed(&self.signing_seed)
    }
    /// COND-16: the key that signs for `choir`: folder choirs keep the key
    /// on their card (also after a sign-out); server choirs use this Mac's.
    pub fn signing_key(&mut self, choir: &str) -> Result<ConductorKey, String> {
        let local = self.choir(choir).is_some_and(|c| c.local);
        if local && !self.folder_seed.is_empty() {
            return ConductorKey::from_seed(&self.folder_seed);
        }
        self.key()
    }
    /// COND-16: this Mac signed in (by link or code) as `s.email`.
    pub fn signed_in(&mut self, server: &str, s: client::SignedIn) {
        self.server = server.trim().trim_end_matches('/').to_string();
        self.conductor_id = s.conductor_id;
        self.api_key = s.key;
        self.device_id = s.device_id;
        self.account_email = if s.account_email.is_empty() {
            s.email.clone()
        } else {
            s.account_email
        };
        self.email = s.email;
        self.role = s.role;
        if self.name.trim().is_empty() {
            self.name = s.name;
        }
    }
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
    /// COND-16: sign out: forget the account, its server choirs and this
    /// Mac's keys. Folder choirs stay, with the key their cards carry (moved
    /// to `folder_seed`); the next sign-in makes a new signing key.
    pub fn sign_out(&mut self) {
        let local: Vec<String> = self
            .choirs
            .iter()
            .filter(|c| c.local)
            .map(|c| c.choir_id.clone())
            .collect();
        if !local.is_empty() && self.folder_seed.is_empty() {
            self.folder_seed = std::mem::take(&mut self.signing_seed);
        }
        self.signing_seed.clear();
        self.api_key.clear();
        self.conductor_id.clear();
        self.device_id.clear();
        self.account_email.clear();
        self.role.clear();
        self.email.clear();
        self.server.clear();
        self.choirs.retain(|c| c.local);
        self.folders.retain(|k, _| local.contains(k));
        self.published.retain(|_, p| local.contains(&p.choir_id));
    }
    /// COND-19: a one-time code that moves this computer's folder choirs
    /// (no server) to another computer of the same conductor: the key their
    /// cards carry and the choirs' ids and names. It holds a secret, so it
    /// is shown, copied and pasted, never sent anywhere.
    pub fn transfer_code(&self) -> Result<String, String> {
        use base64::Engine;
        let choirs: Vec<(String, String)> = self
            .choirs
            .iter()
            .filter(|c| c.local)
            .map(|c| (c.choir_id.clone(), c.name.clone()))
            .collect();
        if choirs.is_empty() {
            return Err("there are no folder choirs to move".into());
        }
        let seed = if self.folder_seed.is_empty() {
            &self.signing_seed
        } else {
            &self.folder_seed
        };
        if seed.is_empty() {
            return Err("there is no key to move".into());
        }
        let body = serde_json::json!({ "seed": seed, "choirs": choirs });
        let raw = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        Ok(format!(
            "{TRANSFER_PREFIX}{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
        ))
    }
    /// COND-19: take folder choirs from another computer's transfer code.
    /// From then on this computer signs their sets with the same key, so
    /// members notice no change. Refused when this computer already has
    /// folder choirs with another key. Returns how many choirs were added;
    /// their folders are chosen afterwards.
    pub fn take_transfer(&mut self, code: &str) -> Result<usize, String> {
        use base64::Engine;
        #[derive(Deserialize)]
        struct T {
            seed: String,
            choirs: Vec<(String, String)>,
        }
        let bad = || "that is not a transfer code from ConductorBird".to_string();
        let b64 = code.trim().strip_prefix(TRANSFER_PREFIX).ok_or_else(bad)?;
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64.trim())
            .map_err(|_| bad())?;
        let t: T = serde_json::from_slice(&raw).map_err(|_| bad())?;
        let incoming = ConductorKey::from_seed(&t.seed).map_err(|_| bad())?;
        if t.choirs.is_empty() || t.choirs.len() > 1000 {
            return Err(bad());
        }
        let have_local = self.choirs.iter().any(|c| c.local);
        if have_local {
            let mine = if self.folder_seed.is_empty() {
                &self.signing_seed
            } else {
                &self.folder_seed
            };
            let same = ConductorKey::from_seed(mine)
                .map(|k| k.public() == incoming.public())
                .unwrap_or(false);
            if !same {
                return Err("this computer already has folder choirs with another key".into());
            }
        }
        self.folder_seed = t.seed;
        let mut added = 0;
        for (id, name) in t.choirs {
            if !id.starts_with("local-") || self.choirs.iter().any(|c| c.choir_id == id) {
                continue;
            }
            self.choirs.push(client::Choir {
                choir_id: id,
                name,
                rehearsal_secret: None,
                code_step: None,
                local: true,
            });
            added += 1;
        }
        Ok(added)
    }
    /// COND-07: create a choir with no server. Its card goes into `folder`.
    pub fn create_local_choir(
        &mut self,
        name: &str,
        folder: &str,
    ) -> Result<client::Choir, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("the choir needs a name".into());
        }
        if folder.trim().is_empty() {
            return Err("choose the shared folder".into());
        }
        let c = client::Choir {
            choir_id: local_choir_id()?,
            name: name.to_string(),
            rehearsal_secret: None,
            code_step: None,
            local: true,
        };
        self.folders
            .insert(c.choir_id.clone(), folder.trim().to_string());
        self.choirs.push(c.clone());
        if let Err(e) = self.write_card(&c.choir_id) {
            self.choirs.pop();
            self.folders.remove(&c.choir_id);
            return Err(e);
        }
        Ok(c)
    }
    /// COND-13: forget a choir: its folder and where sets were published to
    /// it. Files already in the shared folder stay. False if unknown.
    pub fn remove_choir(&mut self, choir: &str) -> bool {
        let before = self.choirs.len();
        self.choirs.retain(|c| c.choir_id != choir);
        self.folders.remove(choir);
        self.published.retain(|_, p| p.choir_id != choir);
        self.choirs.len() != before
    }
    /// The card for `choir`, written into its shared folder (if it has one).
    pub fn write_card(&mut self, choir: &str) -> Result<Option<PathBuf>, String> {
        let Some(dir) = self.folders.get(choir).cloned() else {
            return Ok(None);
        };
        let card = ChoirCard {
            format: 1,
            choir_id: choir.to_string(),
            choir_name: self
                .choir(choir)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
            conductor_name: self.name.clone(),
            conductor_key: self.signing_key(choir)?.public(),
        };
        write_choir_card(Path::new(&dir), &card).map(Some)
    }
    pub fn registered(&self) -> bool {
        !self.api_key.is_empty() && !self.server.is_empty()
    }
    /// The next version of a local setlist for `choir`: its set id (stable)
    /// and version (one more than last time). Recorded by
    /// [`Self::mark_published`] once the upload worked.
    pub fn next_version(&self, setlist_id: &str, choir: &str) -> PublishedSet {
        match self.published.get(setlist_id) {
            Some(p) if p.choir_id == choir => PublishedSet {
                version: p.version + 1,
                ..p.clone()
            },
            _ => {
                let id: String = setlist_id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .take(48)
                    .collect();
                PublishedSet {
                    choir_id: choir.to_string(),
                    set_id: if id.is_empty() { "set".into() } else { id },
                    version: 1,
                }
            }
        }
    }
    /// COND-19: the next version when the conductor may publish from more
    /// than one computer. Each computer only knows its own last version, so
    /// the version is also at least `now` (unix seconds): a set published
    /// later from another computer is always newer for members and the
    /// clearinghouse, with no coordination between the computers.
    pub fn next_version_at(&self, setlist_id: &str, choir: &str, now: u64) -> PublishedSet {
        let mut p = self.next_version(setlist_id, choir);
        p.version = p.version.max(now);
        p
    }
    pub fn mark_published(&mut self, setlist_id: &str, p: PublishedSet) {
        self.published.insert(setlist_id.to_string(), p);
    }
    pub fn choir(&self, id: &str) -> Option<&client::Choir> {
        self.choirs.iter().find(|c| c.choir_id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::client::tests::{ok, Fake};
    use super::*;

    fn server_conductor(step: Option<u64>) -> ConductorState {
        ConductorState {
            server: "https://h.example".into(),
            choirs: vec![client::Choir {
                choir_id: "ch1".into(),
                name: "K".into(),
                rehearsal_secret: Some(totp::base32_encode(b"choir secret bytes!!")),
                code_step: step,
                local: false,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn cond_20_a_choir_through_choirbird_has_no_folder_after_loading() {
        let d = std::env::temp_dir().join(format!("cond20-nofolder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // The conductor: the server choir's old extra folder goes, the
        // folder choir keeps its folder.
        let mut st = server_conductor(None);
        st.choirs.push(client::Choir {
            choir_id: "loc".into(),
            name: "Mappkören".into(),
            rehearsal_secret: None,
            code_step: None,
            local: true,
        });
        st.folders.insert("ch1".into(), "/tmp/old-extra".into());
        st.folders.insert("loc".into(), "/tmp/mappkoren".into());
        let p = d.join("conductor.json");
        st.save(&p).unwrap();
        let st = ConductorState::load(&p);
        assert_eq!(st.folders.keys().collect::<Vec<_>>(), ["loc"]);
        // A member: same for the folder of a choir joined on the server.
        let mut ms = Memberships::default();
        ms.choirs.push(Membership {
            server: "https://h.example".into(),
            choir_id: "ch1".into(),
            folder: Some("/tmp/old-extra".into()),
            ..Default::default()
        });
        ms.choirs.push(Membership {
            choir_id: "loc".into(),
            folder: Some("/tmp/mappkoren".into()),
            ..Default::default()
        });
        let p = d.join("memberships.json");
        ms.save(&p).unwrap();
        let ms = Memberships::load(&p);
        assert_eq!(ms.get("ch1").unwrap().folder, None);
        assert_eq!(
            ms.get("loc").unwrap().folder.as_deref(),
            Some("/tmp/mappkoren")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cond_13_remove_choir_forgets_folder_and_published_sets() {
        let mut st = server_conductor(None);
        st.folders.insert("ch1".into(), "/tmp/x".into());
        st.published.insert(
            "sl1".into(),
            PublishedSet {
                choir_id: "ch1".into(),
                set_id: "s".into(),
                version: 1,
            },
        );
        st.published.insert(
            "sl2".into(),
            PublishedSet {
                choir_id: "other".into(),
                set_id: "s".into(),
                version: 1,
            },
        );
        assert!(st.remove_choir("ch1"));
        assert!(st.choir("ch1").is_none());
        assert!(st.folders.is_empty());
        assert_eq!(st.published.keys().collect::<Vec<_>>(), ["sl2"]);
        assert!(!st.remove_choir("ch1"));
    }

    #[test]
    fn cond_10_room_code_uses_the_chosen_step() {
        let mut st = server_conductor(None);
        assert_eq!(
            st.settings,
            ConductorSettings {
                code_step: 30,
                qr_join: true,
                on_delete: "ask".into(),
                keymap: "musescore".into(),
            }
        );
        st.settings.code_step = 180;
        let t = 1_800_000_000 + 10; // a multiple of 180, plus 10 s
        let r = st.room_code("ch1", t).unwrap();
        assert_eq!((r.step, r.seconds_left), (180, 170));
        // The choir's own step (as the server has it) wins.
        let mut st = server_conductor(Some(60));
        assert_eq!(st.room_code("ch1", t).unwrap().step, 60);
        // A wrong step falls back to 30 s.
        let mut st = server_conductor(Some(45));
        assert_eq!(st.room_code("ch1", t).unwrap().step, 30);
        assert!(st.room_code("nope", t).is_err());
    }

    #[test]
    fn cond_11_room_code_carries_a_signed_pass_and_a_qr_code() {
        let mut st = server_conductor(Some(60));
        let t = 1_800_000_000 + 15; // a multiple of 60, plus 15 s
        let r = st.room_code("ch1", t).unwrap();
        let link = client::parse_pass_link(r.pass_url.as_deref().unwrap()).unwrap();
        assert_eq!(link.server, "https://h.example");
        let (choir, exp) = sign::verify_pass(&st.key().unwrap().public(), &link.pass).unwrap();
        // Valid until one step after this code changes.
        assert_eq!((choir.as_str(), exp), ("ch1", t + 45 + 60));
        let svg = r.qr_svg.unwrap();
        assert!(svg.starts_with("<?xml") || svg.starts_with("<svg"));
        assert!(svg.contains("#000000"));
        // QR join off: no pass.
        st.settings.qr_join = false;
        let r = st.room_code("ch1", t).unwrap();
        assert_eq!((r.pass_url, r.qr_svg), (None, None));
        // Old conductor.json without settings reads with the defaults.
        let old: ConductorState =
            serde_json::from_str(r#"{"server":"https://h.example"}"#).unwrap();
        assert_eq!(old.settings, ConductorSettings::default());
    }
    use cantor_library::bundle::{export_bundle, import_bundle_with, BundleScore};
    use cantor_library::store::{RehearsalNote, Setlist, Store};

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "cantor-choir-{tag}-{}",
            cantor_library::store::new_id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn joined(key: &str) -> Joined {
        Joined {
            choir_id: "ch1".into(),
            choir_name: "Kammarkören".into(),
            conductor_name: "Hans".into(),
            conductor_key: key.into(),
            member_id: "m1".into(),
            name: "Anna".into(),
            part: "Alt 1".into(),
            device_key: "D".into(),
            conductor_keys: None,
        }
    }

    fn set_bundle(note: &str) -> Vec<u8> {
        let mut sl = Setlist {
            name: "Vårkonsert".into(),
            instructions: "Konsert 18.00".into(),
            ..Default::default()
        };
        sl.put_note(RehearsalNote {
            date: "2026-11-30".into(),
            title: note.into(),
            text: "t. 12 mjukare".into(),
            ..Default::default()
        });
        export_bundle(
            &sl,
            &[BundleScore {
                id: "1:A".into(),
                title: "A".into(),
                files: vec![("A.pdf".into(), b"%PDF-1.4 a".to_vec())],
                ..Default::default()
            }],
        )
        .unwrap()
    }

    #[test]
    fn cond_07_folder_only_choir_card_join_and_sync_without_server() {
        let dir = tmp("card");
        let mut st = ConductorState {
            name: "Hans".into(),
            ..Default::default()
        };
        assert!(st.create_local_choir(" ", dir.to_str().unwrap()).is_err());
        assert!(st.create_local_choir("Kören", "").is_err());
        let c = st
            .create_local_choir(" Kören ", dir.to_str().unwrap())
            .unwrap();
        assert!(c.local && c.choir_id.starts_with("local-") && c.name == "Kören");
        let card = read_choir_card(&dir).unwrap();
        let key = st.key().unwrap();
        assert_eq!(card.conductor_key, key.public());
        assert_eq!(
            (card.choir_name.as_str(), card.conductor_name.as_str()),
            ("Kören", "Hans")
        );
        let fp = fingerprint(&key.public());
        assert_eq!(fp.len(), 9);
        assert_eq!(fp, fingerprint(&card.conductor_key));
        assert_ne!(fp, fingerprint(&ConductorKey::generate().unwrap().public()));
        // A member joins from the card and gets the set from the folder.
        let mut ms = Memberships::default();
        ms.add_folder(card.clone(), dir.to_str().unwrap(), " Anna ", "Alt 1");
        let m = ms.get(&c.choir_id).unwrap();
        assert_eq!((m.name.as_str(), m.server.as_str()), ("Anna", ""));
        let signed = key
            .sign_bundle(&set_bundle("Genrep"), &c.choir_id, "s1", 1)
            .unwrap();
        write_to_folder(&dir, "Vår", &signed).unwrap();
        let got = scan_folder(&dir, &ms);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].2.conductor_name, "Hans");
        // No server: pull asks nobody and gets nothing.
        let fake = Fake::new(vec![]);
        assert!(pull(&fake, &ms, &c.choir_id, &mut |_| unreachable!())
            .unwrap()
            .is_empty());
        assert!(fake.sent.borrow().is_empty());
        // Rejoining keeps the versions seen.
        ms.record(&c.choir_id, "s1", 1);
        ms.add_folder(card, dir.to_str().unwrap(), "Anna", "Alt 2");
        assert_eq!(ms.get(&c.choir_id).unwrap().versions["s1"], 1);
        assert_eq!(ms.choirs.len(), 1);
    }

    #[test]
    fn cond_07_bad_choir_cards_are_refused() {
        let dir = tmp("badcard");
        assert!(read_choir_card(&dir).unwrap_err().contains("shared folder"));
        std::fs::write(dir.join(CHOIR_CARD), b"{").unwrap();
        assert!(read_choir_card(&dir).unwrap_err().contains("damaged"));
        let mut c = ChoirCard {
            format: 1,
            choir_id: "x".into(),
            conductor_key: "nope".into(),
            ..Default::default()
        };
        write_choir_card(&dir, &c).unwrap();
        assert!(read_choir_card(&dir).unwrap_err().contains("valid"));
        c.choir_id.clear();
        write_choir_card(&dir, &c).unwrap();
        assert!(read_choir_card(&dir).unwrap_err().contains("incomplete"));
    }

    #[test]
    fn cond_05_memberships_persist_and_rejoin_keeps_versions() {
        let dir = tmp("ms");
        let p = dir.join(".choir/memberships.json");
        assert_eq!(Memberships::load(&p), Memberships::default());
        let mut ms = Memberships::default();
        ms.add("https://h/", joined("K1"));
        ms.record("ch1", "s1", 3);
        ms.record("ch1", "s1", 2);
        ms.record("other", "s1", 9);
        ms.save(&p).unwrap();
        let mut back = Memberships::load(&p);
        assert_eq!(back, ms);
        assert_eq!(back.get("ch1").unwrap().server, "https://h");
        assert_eq!(back.get("ch1").unwrap().versions["s1"], 3);
        back.add("https://h", joined("K2"));
        assert_eq!(back.choirs.len(), 1);
        assert_eq!(back.get("ch1").unwrap().versions["s1"], 3);
        assert_eq!(back.trusted_keys(), vec!["K2"]);
        assert!(back.remove("ch1"));
        assert!(!back.remove("ch1"));
        std::fs::write(&p, b"garbage").unwrap();
        assert_eq!(Memberships::load(&p), Memberships::default());
    }

    #[test]
    fn cond_02_signed_set_imports_with_notes_and_origin_unsigned_without() {
        let k = ConductorKey::generate().unwrap();
        let mut ms = Memberships::default();
        ms.add("https://h", joined(&k.public()));
        let plain = set_bundle("Uppsjungning");
        let signed = k.sign_bundle(&plain, "ch1", "s1", 1).unwrap();
        let o = accept(&signed, &ms).unwrap();
        assert_eq!(o.choir_name, "Kammarkören");
        assert_eq!((o.set_id.as_str(), o.version), ("s1", 1));
        let dir = tmp("lib");
        let mut store = Store::open(&dir);
        let got = import_bundle_with(&dir, &mut store, &dir.join("ann"), &signed, Some(o)).unwrap();
        let sl = store.setlist(&got.setlist_id).unwrap();
        assert!(sl.origin.is_some());
        assert_eq!(sl.rehearsal[0].title, "Uppsjungning");
        // Unsigned: not accepted.
        assert_eq!(accept(&plain, &ms), Err(VerifyError::Unsigned));
        // Signed by the right key but for another choir: refused.
        let other_choir = k.sign_bundle(&plain, "ch2", "s1", 1).unwrap();
        assert_eq!(accept(&other_choir, &ms), Err(VerifyError::UnknownKey));
    }

    #[test]
    fn cond_06_pull_downloads_only_newer_versions() {
        let mut ms = Memberships::default();
        ms.add("https://h", joined("K"));
        ms.record("ch1", "s1", 2);
        let f = Fake::new(vec![
            ok(
                r#"[{"set_id":"s1","name":"A","version":2},{"set_id":"s2","name":"B","version":1}]"#,
            ),
            Ok(client::Response {
                status: 200,
                body: vec![9],
            }),
        ]);
        let got = pull(&f, &ms, "ch1", &mut |_| unreachable!()).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.set_id, "s2");
        assert_eq!(got[0].1, vec![9]);
        let sent = f.sent.borrow();
        assert_eq!(sent[1].url, "https://h/v1/choirs/ch1/sets/s2");
        assert_eq!(sent[1].bearer.as_deref(), Some("D"));
        assert_eq!(
            pull(&f, &ms, "nope", &mut |_| unreachable!())
                .unwrap_err()
                .code,
            "not_member"
        );
    }

    #[test]
    fn cond_20_pull_takes_peer_to_peer_sets_from_p2p_and_skips_unavailable_ones() {
        let mut ms = Memberships::default();
        ms.add("https://h", joined("K"));
        let f = Fake::new(vec![ok(
            r#"[{"set_id":"s1","name":"A","version":1,"blake3":"aa","providers":["e1"]},
                {"set_id":"s2","name":"B","version":1,"blake3":"bb","providers":[]}]"#,
        )]);
        let mut asked = vec![];
        let got = pull(&f, &ms, "ch1", &mut |s| {
            asked.push((s.set_id.clone(), s.providers.clone()));
            if s.providers.is_empty() {
                Err("nobody online has it".into())
            } else {
                Ok(vec![7])
            }
        })
        .unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].0.set_id.as_str(), got[0].1.clone()),
            ("s1", vec![7])
        );
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].1, vec!["e1"]);
        // Only the list went to the server; no bundle download.
        assert_eq!(f.sent.borrow().len(), 1);
    }

    #[test]
    fn cond_21_pull_returns_new_signed_changes_and_skips_tombstones() {
        let k = ConductorKey::generate().unwrap();
        let stranger = ConductorKey::generate().unwrap();
        let mut ms = Memberships::default();
        ms.add("https://h", joined(&k.public()));
        ms.record("ch1", "s1", 10);
        ms.record("ch1", "s2", 10);
        ms.record("ch1", "s4", 50);
        let j = |c: &SetChange| serde_json::to_string(c).unwrap();
        let ren = k.sign_change("ch1", "s1", 20, &ChangeOp::Rename("Jul".into()));
        let del = k.sign_change("ch1", "s2", 30, &ChangeOp::Delete);
        let forged = stranger.sign_change("ch1", "s3", 40, &ChangeOp::Delete);
        let old = k.sign_change("ch1", "s4", 40, &ChangeOp::Delete);
        let body = format!(
            r#"[{{"set_id":"s1","name":"Jul","version":10,"change":{}}},
                {{"set_id":"s2","name":"B","version":10,"deleted":true,"change":{}}},
                {{"set_id":"s3","name":"C","version":5,"deleted":true,"change":{}}},
                {{"set_id":"s4","name":"D","version":50,"deleted":true,"change":{}}}]"#,
            j(&ren),
            j(&del),
            j(&forged),
            j(&old)
        );
        let f = Fake::new(vec![ok(&body)]);
        let got = pull_all(&f, &ms, "ch1", &mut |_| unreachable!()).unwrap();
        // No bundle is fetched: s1 is known, the others are tombstones.
        assert!(got.sets.is_empty());
        assert_eq!(
            f.sent.borrow()[0].url,
            "https://h/v1/choirs/ch1/sets?changes=1"
        );
        // The rename and the delete; not the forged one, not the old one
        // (this device already has a newer version of s4).
        let ops: Vec<_> = got
            .changes
            .iter()
            .map(|(c, op)| (c.set.as_str(), op.clone()))
            .collect();
        assert_eq!(
            ops,
            vec![
                ("s1", ChangeOp::Rename("Jul".into())),
                ("s2", ChangeOp::Delete)
            ]
        );
    }

    #[test]
    fn cond_21_folder_choir_rename_and_delete_travel_as_signed_change_files() {
        let k = ConductorKey::generate().unwrap();
        let stranger = ConductorKey::generate().unwrap();
        let mut ms = Memberships::default();
        ms.add("https://h", joined(&k.public()));
        let dir = tmp("changes");
        let b = set_bundle("x");
        write_to_folder(&dir, "Jul", &k.sign_bundle(&b, "ch1", "s1", 10).unwrap()).unwrap();
        write_to_folder(&dir, "Påsk", &k.sign_bundle(&b, "ch1", "s2", 10).unwrap()).unwrap();
        ms.record("ch1", "s1", 10);
        ms.record("ch1", "s2", 10);
        let ren = k.sign_change("ch1", "s1", 20, &ChangeOp::Rename("Julkonsert".into()));
        write_change_to_folder(&dir, "Jul", &ren).unwrap();
        assert!(!dir.join("Jul.cantorset").exists());
        assert!(dir.join("Julkonsert.cantorset").exists());
        let del = k.sign_change("ch1", "s2", 30, &ChangeOp::Delete);
        write_change_to_folder(&dir, "Påsk", &del).unwrap();
        assert!(!dir.join("Påsk.cantorset").exists());
        // A stranger's change file is ignored.
        let forged = stranger.sign_change("ch1", "s1", 40, &ChangeOp::Delete);
        std::fs::write(
            dir.join("x.cantorchange"),
            serde_json::to_vec(&forged).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join("y.cantorchange"), b"junk").unwrap();
        let found = scan_folder_changes(&dir, &ms);
        let ops: Vec<_> = found
            .iter()
            .map(|(c, op)| (c.set.as_str(), op.clone()))
            .collect();
        assert_eq!(
            ops,
            vec![
                ("s1", ChangeOp::Rename("Julkonsert".into())),
                ("s2", ChangeOp::Delete)
            ]
        );
        // The moved bundle is not imported again (its version is old).
        assert!(scan_folder(&dir, &ms).is_empty());
        ms.record("ch1", "s1", 20);
        ms.record("ch1", "s2", 30);
        assert!(scan_folder_changes(&dir, &ms).is_empty());
    }

    #[test]
    fn cond_07_folder_gives_the_newest_trusted_version_once() {
        let k = ConductorKey::generate().unwrap();
        let stranger = ConductorKey::generate().unwrap();
        let mut ms = Memberships::default();
        ms.add("https://h", joined(&k.public()));
        let dir = tmp("folder");
        let b = set_bundle("x");
        write_to_folder(
            &dir,
            "Vår: konsert",
            &k.sign_bundle(&b, "ch1", "s1", 1).unwrap(),
        )
        .unwrap();
        let p2 = write_to_folder(
            &dir,
            "Vår konsert v2",
            &k.sign_bundle(&b, "ch1", "s1", 2).unwrap(),
        )
        .unwrap();
        write_to_folder(&dir, "Unsigned", &b).unwrap();
        write_to_folder(
            &dir,
            "Stranger",
            &stranger.sign_bundle(&b, "ch1", "s9", 1).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join("junk.cantorset"), b"not a zip").unwrap();
        std::fs::write(dir.join("notes.txt"), b"hi").unwrap();
        assert!(dir.join("Vår_ konsert.cantorset").exists());
        let found = scan_folder(&dir, &ms);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, p2);
        assert_eq!(found[0].2.version, 2);
        ms.record("ch1", "s1", 2);
        assert!(scan_folder(&dir, &ms).is_empty());
        assert!(scan_folder(&dir.join("missing"), &ms).is_empty());
        assert!(write_to_folder(&dir, "..", &b)
            .unwrap()
            .ends_with("Set.cantorset"));
    }

    #[test]
    fn cond_19_folder_choirs_move_with_a_transfer_code() {
        let dir = tmp("xfer");
        let mut a = ConductorState {
            name: "Anna".into(),
            ..Default::default()
        };
        assert!(a.transfer_code().is_err(), "nothing to move yet");
        let c = a
            .create_local_choir("Kammarkören", &dir.join("shared").to_string_lossy())
            .unwrap();
        let code = a.transfer_code().unwrap();
        assert!(code.starts_with(TRANSFER_PREFIX));
        let a_key = a.signing_key(&c.choir_id).unwrap().public();

        // Computer B, signed in to the same account, has its own key.
        let mut b = ConductorState {
            signing_seed: ConductorKey::generate().unwrap().seed(),
            ..Default::default()
        };
        assert_eq!(b.take_transfer(&code).unwrap(), 1);
        assert_eq!(b.signing_key(&c.choir_id).unwrap().public(), a_key);
        assert!(b.choir(&c.choir_id).is_some_and(|x| x.local));
        // Again: nothing new, still fine.
        assert_eq!(b.take_transfer(&code).unwrap(), 0);

        // A third computer with its own folder choirs refuses another key.
        let mut d = ConductorState {
            name: "Anna".into(),
            ..Default::default()
        };
        d.create_local_choir("Annan kör", &dir.join("other").to_string_lossy())
            .unwrap();
        assert!(d.take_transfer(&code).unwrap_err().contains("another key"));
        assert!(b.take_transfer("CBT1-nonsense").is_err());
        assert!(b.take_transfer("hello").is_err());
    }

    #[test]
    fn cond_19_a_second_computer_publishes_a_newer_version() {
        // COND-19: computer B never published this set; computer A did
        // (version 2). B's version, published later, is still higher.
        let b = ConductorState::default();
        let later = b.next_version_at("18ab-3f-1", "ch1", 1_796_200_000);
        assert_eq!(later.set_id, "18ab-3f-1");
        assert!(later.version > 2);
        // And A keeps counting up past it.
        let mut a2 = ConductorState::default();
        a2.mark_published("18ab-3f-1", later.clone());
        assert_eq!(
            a2.next_version_at("18ab-3f-1", "ch1", 5).version,
            later.version + 1
        );
    }

    #[test]
    fn cond_06_conductor_state_versions_and_key() {
        let dir = tmp("cond");
        let p = dir.join(".conductor/conductor.json");
        let mut st = ConductorState::load(&p);
        assert!(!st.registered());
        let k = st.key().unwrap();
        assert_eq!(
            st.key().unwrap().public(),
            k.public(),
            "the key is made once"
        );
        let a = st.next_version("18ab-3f-1", "ch1");
        assert_eq!((a.set_id.as_str(), a.version), ("18ab-3f-1", 1));
        st.mark_published("18ab-3f-1", a);
        assert_eq!(st.next_version("18ab-3f-1", "ch1").version, 2);
        // Publishing the same setlist to another choir starts over.
        assert_eq!(st.next_version("18ab-3f-1", "ch2").version, 1);
        assert_eq!(st.next_version("../..", "ch1").set_id, "set");
        st.server = "https://h".into();
        st.api_key = "K".into();
        st.choirs.push(client::Choir {
            choir_id: "ch1".into(),
            name: "Kör".into(),
            rehearsal_secret: Some("ABC".into()),
            code_step: None,
            local: false,
        });
        st.save(&p).unwrap();
        let back = ConductorState::load(&p);
        assert!(back.registered());
        assert_eq!(back.choir("ch1").unwrap().name, "Kör");
        assert_eq!(back, st);
    }

    #[test]
    fn cond_05_suggested_passwords_are_three_words_and_digits() {
        let a = suggest_password().unwrap();
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(parts.len(), 4, "{a}");
        assert!(parts[..3].iter().all(|w| WORDS.contains(w)));
        assert_eq!(parts[3].len(), 2);
        let many: std::collections::BTreeSet<String> =
            (0..8).map(|_| suggest_password().unwrap()).collect();
        assert!(many.len() > 1, "passwords vary");
    }

    #[test]
    fn cond_16_sign_out_clears_keys_keeps_folder_choirs() {
        let dir = tmp("signout");
        let mut st = ConductorState {
            name: "Hans".into(),
            ..Default::default()
        };
        st.signed_in(
            "https://h.example/",
            client::SignedIn {
                conductor_id: "c1".into(),
                key: "API".into(),
                device_id: "d1".into(),
                email: "helper@example.org".into(),
                account_email: "boss@example.org".into(),
                name: "Boss".into(),
                role: "admin".into(),
            },
        );
        assert!(st.registered() && st.is_admin());
        assert_eq!(
            (
                st.server.as_str(),
                st.account_email.as_str(),
                st.name.as_str()
            ),
            ("https://h.example", "boss@example.org", "Hans")
        );
        let local = st
            .create_local_choir("Kören", dir.to_str().unwrap())
            .unwrap();
        st.choirs.push(client::Choir {
            choir_id: "srv1".into(),
            name: "Server".into(),
            rehearsal_secret: Some("ABC".into()),
            code_step: None,
            local: false,
        });
        st.folders.insert("srv1".into(), "/tmp/srv".into());
        for (sl, ch) in [("a", "srv1"), ("b", local.choir_id.as_str())] {
            let p = st.next_version(sl, ch);
            st.mark_published(sl, p);
        }
        let card_key = read_choir_card(&dir).unwrap().conductor_key;
        assert_eq!(card_key, st.key().unwrap().public());

        st.sign_out();
        assert!(!st.registered());
        for v in [
            &st.api_key,
            &st.signing_seed,
            &st.conductor_id,
            &st.device_id,
            &st.email,
            &st.role,
        ] {
            assert!(v.is_empty());
        }
        // The folder choir stays, signed with the key its card carries.
        assert_eq!(st.choirs.len(), 1);
        assert!(st.choir(&local.choir_id).unwrap().local);
        assert!(st.folders.contains_key(&local.choir_id) && !st.folders.contains_key("srv1"));
        assert_eq!(st.published.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(st.signing_key(&local.choir_id).unwrap().public(), card_key);
        st.write_card(&local.choir_id).unwrap();
        assert_eq!(read_choir_card(&dir).unwrap().conductor_key, card_key);
        // The next sign-in gets a new key for server choirs.
        assert_ne!(st.key().unwrap().public(), card_key);
        // Signing out with no folder choirs leaves no key at all.
        let mut plain = ConductorState::default();
        plain.key().unwrap();
        plain.api_key = "K".into();
        plain.sign_out();
        assert!(plain.signing_seed.is_empty() && plain.folder_seed.is_empty());
    }

    #[test]
    fn cond_16_signing_key_chain_accepted_by_member() {
        let k1 = ConductorKey::generate().unwrap();
        let k2 = ConductorKey::generate().unwrap();
        let mut ms = Memberships::default();
        ms.add("https://h.example", joined(&k1.public()));
        let by =
            |k: &ConductorKey, v: u64| k.sign_bundle(&set_bundle("n"), "ch1", "s1", v).unwrap();
        // Before the key list is fetched: the key from the join only.
        assert!(accept(&by(&k1, 1), &ms).is_ok());
        assert_eq!(accept(&by(&k2, 2), &ms), Err(VerifyError::UnknownKey));
        // The server lists both signed-in Macs: a set from the second Mac is accepted.
        let list = |keys: &[&str]| ok(&serde_json::json!({ "keys": keys }).to_string());
        let f = Fake::new(vec![list(&[&k1.public(), &k2.public(), "not-a-key"])]);
        assert!(refresh_keys(&f, &mut ms, "ch1").unwrap());
        assert_eq!(
            f.sent.borrow()[0].url,
            "https://h.example/v1/choirs/ch1/keys"
        );
        assert_eq!(f.sent.borrow()[0].bearer.as_deref(), Some("D"));
        assert!(accept(&by(&k2, 2), &ms).is_ok());
        assert!(accept(&by(&k1, 3), &ms).is_ok(), "old sets keep verifying");
        // The first Mac signed out: after the next refresh its key is refused.
        let f = Fake::new(vec![list(&[&k2.public()])]);
        assert!(refresh_keys(&f, &mut ms, "ch1").unwrap());
        assert_eq!(accept(&by(&k1, 4), &ms), Err(VerifyError::UnknownKey));
        assert!(accept(&by(&k2, 5), &ms).is_ok());
        // Kept on disk; another choir's key list does not leak across choirs.
        let back: Memberships = serde_json::from_str(&serde_json::to_string(&ms).unwrap()).unwrap();
        assert_eq!(back, ms);
        let other = k2.sign_bundle(&set_bundle("n"), "ch2", "s1", 1).unwrap();
        assert_eq!(accept(&other, &ms), Err(VerifyError::UnknownKey));
        // Folder choirs and unknown choirs are not fetched.
        assert!(!refresh_keys(&Fake::new(vec![]), &mut ms, "nope").unwrap());
        // A join from a COND-16 server carries the list.
        let j: Joined = serde_json::from_str(&format!(
            r#"{{"choir_id":"ch3","choir_name":"K","conductor_name":"Q","conductor_key":"{a}","conductor_keys":["{a}","{b}"],"member_id":"m","name":"A","part":"","device_key":"D"}}"#,
            a = k1.public(),
            b = k2.public()
        ))
        .unwrap();
        ms.add("https://h.example", j);
        assert_eq!(ms.get("ch3").unwrap().trusted().len(), 2);
    }
}
