//! COND-01..08 in the app: the HTTP transport for the clearinghouse, the
//! member's join and sync, and ConductorBird's commands. The protocol,
//! signatures and state live in `cantor-choir`; this file wires them to
//! paths, the library store and Tauri commands.
//!
//! Network: nothing here runs until the user joins a choir (ChoirBird) or
//! registers (ConductorBird); then only the clearinghouse the user chose
//! is called.

use crate::{save_store, store, Paths};
use cantor_choir::client::{self, ApiError, Client, Request, Response, Transport};
use cantor_choir::{ConductorState, Memberships};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

/// `"conductor"` for ConductorBird, `"choir"` for ChoirBird.
pub const EDITION: &str = if cfg!(feature = "conductor") {
    "conductor"
} else {
    "choir"
};

pub fn is_conductor() -> bool {
    cfg!(feature = "conductor")
}

/// Largest bundle we upload or accept (the clearinghouse's limit).
const MAX_BUNDLE: u64 = 100 << 20;

/// ureq over rustls: one agent per call is fine at this volume.
pub struct Http;

impl Transport for Http {
    fn send(&self, req: Request) -> Result<Response, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build()
            .into();
        let mut b = ureq::http::Request::builder()
            .method(req.method)
            .uri(&req.url)
            .header(
                "User-Agent",
                concat!("ChoirBird/", env!("CARGO_PKG_VERSION")),
            );
        if let Some(k) = &req.bearer {
            b = b.header("Authorization", format!("Bearer {k}"));
        }
        if let Some(ct) = req.content_type {
            b = b.header("Content-Type", ct);
        }
        for (k, v) in &req.headers {
            b = b.header(k.as_str(), v.as_str());
        }
        let r = b.body(req.body).map_err(|e| e.to_string())?;
        let mut res = agent.run(r).map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let body = res
            .body_mut()
            .with_config()
            .limit(MAX_BUNDLE)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        Ok(Response { status, body })
    }
}

fn err(e: ApiError) -> String {
    e.to_string()
}

/// COND-07: a member's shared folder is kept as a token: a plain path
/// (desktop, Android) or `bookmark:<base64>` (iOS, a security-scoped
/// bookmark from the Files folder picker, so Dropbox and Google Drive
/// folders stay readable across launches).
pub const BOOKMARK: &str = "bookmark:";

/// The path a folder token points at now (iOS: resolves the bookmark and
/// starts security-scoped access).
pub fn resolve_folder(token: &str) -> Option<PathBuf> {
    use base64::Engine;
    match token.strip_prefix(BOOKMARK) {
        Some(b) => {
            let b = base64::engine::general_purpose::STANDARD.decode(b).ok()?;
            crate::folder::resolve(&b)
        }
        None => Some(PathBuf::from(expand_home(token))),
    }
}

/// The name to show for a folder token ("Kören").
pub fn folder_label(token: &str) -> String {
    resolve_folder(token)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| token.to_string())
}

/// COND-07: let the member choose the choir's shared folder with the
/// system picker (iOS: Files, where Dropbox and Google Drive appear).
/// Returns a folder token, or `None` if cancelled. Desktop: type the path.
#[tauri::command]
pub async fn choir_pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    #[cfg(target_os = "ios")]
    {
        use base64::Engine;
        let (tx, rx) = std::sync::mpsc::channel();
        let (etx, erx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = etx.send(crate::folder::present(tx));
        })
        .map_err(|e| e.to_string())?;
        erx.recv().map_err(|e| e.to_string())??;
        let b = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
            .await
            .map_err(|e| e.to_string())?;
        Ok(b.map(|b| {
            format!(
                "{BOOKMARK}{}",
                base64::engine::general_purpose::STANDARD.encode(b)
            )
        }))
    }
    #[cfg(desktop)]
    {
        // COND-19: the system's folder dialog.
        Ok(crate::pick_folder(&app).await)
    }
    #[cfg(all(not(target_os = "ios"), not(desktop)))]
    {
        let _ = app;
        Err("type the folder's path".into())
    }
}

pub fn memberships_path(paths: &Paths) -> PathBuf {
    paths.user.join(".choir").join("memberships.json")
}

pub(crate) fn conductor_path(paths: &Paths) -> PathBuf {
    paths.user.join(".conductor").join("conductor.json")
}

/// COND: the conductor's secrets (clearinghouse API key, Ed25519 signing
/// seed). On a Mac they live in the login Keychain, not in
/// `conductor.json`; a file from before is moved over once, and only
/// emptied after the Keychain gives the secrets back.
#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords::{get_generic_password, set_generic_password};
    const SERVICE: &str = "se.nikielhard.conductorbird";
    fn account(path: &std::path::Path, what: &str) -> String {
        format!("{what}:{}", path.display())
    }
    pub fn get(path: &std::path::Path, what: &str) -> Option<String> {
        get_generic_password(SERVICE, &account(path, what))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    }
    pub fn set(path: &std::path::Path, what: &str, v: &str) -> Result<(), String> {
        set_generic_password(SERVICE, &account(path, what), v.as_bytes())
            .map_err(|e| format!("Keychain: {e}"))
    }
    /// COND-16: sign-out removes the secret (a missing one is fine).
    #[cfg_attr(test, allow(dead_code))]
    pub fn delete(path: &std::path::Path, what: &str) {
        let _ =
            security_framework::passwords::delete_generic_password(SERVICE, &account(path, what));
    }

    /// Writes to the real login Keychain: run by hand.
    #[test]
    #[ignore]
    fn cond_04_conductor_secret_round_trips_through_the_keychain() {
        let p = std::env::temp_dir().join(format!("cb-kc-{}", std::process::id()));
        set(&p, "signing_seed", "seed-1").unwrap();
        set(&p, "signing_seed", "seed-2").unwrap();
        assert_eq!(get(&p, "signing_seed").as_deref(), Some("seed-2"));
        security_framework::passwords::delete_generic_password(
            SERVICE,
            &account(&p, "signing_seed"),
        )
        .unwrap();
        assert_eq!(get(&p, "signing_seed"), None);
    }
}

/// COND-18: the same secrets on Windows, in the Credential Manager.
#[cfg(target_os = "windows")]
mod keychain {
    const SERVICE: &str = "se.nikielhard.conductorbird";
    fn entry(path: &std::path::Path, what: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, &format!("{what}:{}", path.display()))
            .map_err(|e| format!("Credential Manager: {e}"))
    }
    pub fn get(path: &std::path::Path, what: &str) -> Option<String> {
        entry(path, what).ok()?.get_password().ok()
    }
    pub fn set(path: &std::path::Path, what: &str, v: &str) -> Result<(), String> {
        entry(path, what)?
            .set_password(v)
            .map_err(|e| format!("Credential Manager: {e}"))
    }
    #[cfg_attr(test, allow(dead_code))]
    pub fn delete(path: &std::path::Path, what: &str) {
        if let Ok(e) = entry(path, what) {
            let _ = e.delete_credential();
        }
    }
}

pub(crate) fn load_conductor(p: &std::path::Path) -> ConductorState {
    let mut st = ConductorState::load(p);
    // Folders saved before quotes were stripped ("'/Users/…/ChoirBird/").
    for f in st.folders.values_mut() {
        *f = expand_home(f);
    }
    #[cfg(all(any(target_os = "macos", target_os = "windows"), not(test)))]
    {
        // "keychain" in the file: the secret is in the Keychain. If the
        // Keychain does not give it back, the marker stays, so signing fails
        // with an error instead of making a new key members do not know.
        const MARK: &str = "keychain";
        let plain = |v: &str| !v.is_empty() && v != MARK;
        if plain(&st.api_key) || plain(&st.signing_seed) || plain(&st.folder_seed) {
            // From before: move them over (save checks the Keychain kept them).
            let _ = save_conductor(&st, p);
        }
        if st.api_key == MARK {
            st.api_key = keychain::get(p, "api_key").unwrap_or_else(|| MARK.into());
        }
        if st.signing_seed == MARK {
            st.signing_seed = keychain::get(p, "signing_seed").unwrap_or_else(|| MARK.into());
        }
        if st.folder_seed == MARK {
            st.folder_seed = keychain::get(p, "folder_seed").unwrap_or_else(|| MARK.into());
        }
    }
    st
}

pub(crate) fn save_conductor(st: &ConductorState, p: &std::path::Path) -> Result<(), String> {
    // COND-19: the shared settings this save changes are stamped for the
    // other computers (`shared_settings`).
    let old = ConductorState::load(p);
    write_conductor(st, p)?;
    if let Some(lib) = p.parent().and_then(|d| d.parent()) {
        if let Err(e) = crate::shared_settings::record(lib, &old, st) {
            log::warn!("shared settings: {e}");
        }
    }
    Ok(())
}

fn write_conductor(st: &ConductorState, p: &std::path::Path) -> Result<(), String> {
    #[cfg(all(any(target_os = "macos", target_os = "windows"), not(test)))]
    {
        for (what, v) in [
            ("api_key", &st.api_key),
            ("signing_seed", &st.signing_seed),
            ("folder_seed", &st.folder_seed),
        ] {
            // COND-16: signed out: the secret leaves the Keychain too.
            if v.is_empty() {
                keychain::delete(p, what);
            }
            if !v.is_empty() && v != "keychain" {
                keychain::set(p, what, v)?;
                if keychain::get(p, what).as_deref() != Some(v.as_str()) {
                    return Err("the Keychain did not keep the conductor key".into());
                }
            }
        }
        let mut f = st.clone();
        for v in [&mut f.api_key, &mut f.signing_seed, &mut f.folder_seed] {
            if !v.is_empty() {
                *v = "keychain".into();
            }
        }
        return f.save(p);
    }
    #[allow(unreachable_code)]
    st.save(p)
}

/// COND-02: may conductor content (instructions, part hints, rehearsal
/// notes) of this score be shown? Always in ConductorBird; in ChoirBird
/// only for scores in a setlist that came from a verified conductor.
pub fn conductor_content_visible(st: &cantor_library::store::Store, score: &str) -> bool {
    is_conductor()
        || st.setlists().iter().any(|sl| {
            sl.origin.is_some()
                && sl.items.iter().any(|it| {
                    matches!(it, cantor_library::store::SetItem::Score { score: s, .. } if s == score)
                })
        })
}

/// COND-02/03: import a received `.cantorset`. A bundle signed by a
/// joined conductor gets its origin (and replaces an older version of the
/// same set); anything else imports as a plain set.
pub fn import_received_bundle(
    paths: &Paths,
    st: &mut cantor_library::store::Store,
    bytes: &[u8],
) -> Result<cantor_library::bundle::ImportedBundle, String> {
    let mut ms = Memberships::load(&memberships_path(paths));
    let origin = cantor_choir::accept(bytes, &ms).ok();
    if let Some(o) = &origin {
        let seen = ms
            .get(&o.choir_id)
            .and_then(|m| m.versions.get(&o.set_id).copied())
            .unwrap_or(0);
        if o.version < seen {
            return Err("an older version of a set you already have".into());
        }
    }
    // COND-21: the member's own name for this set, if they renamed it.
    let local_name = origin.as_ref().and_then(|o| {
        received_setlist(st, &o.choir_id, &o.set_id)
            .map(|id| st.setlist(&id).map(|sl| sl.name.clone()))
    });
    let got = cantor_library::bundle::import_bundle_with(
        &paths.user,
        st,
        &paths.user.join("Annotations"),
        bytes,
        origin.clone(),
    )?;
    // PERF-04: the song, its start and its tempo that came with the set.
    crate::take_received_recordings(paths, &got.recordings);
    if let Some(o) = origin {
        let sent = st
            .setlist(&got.setlist_id)
            .map(|sl| sl.name.clone())
            .unwrap_or_default();
        // A new version under the same name keeps the member's own name;
        // a new name from the conductor wins.
        if let Some(Some(mine)) = local_name {
            if ms.conductor_name_of(&o.choir_id, &o.set_id) == Some(sent.as_str()) && mine != sent {
                st.rename_setlist(&got.setlist_id, &mine);
            }
        }
        ms.record_name(&o.choir_id, &o.set_id, &sent);
        ms.record(&o.choir_id, &o.set_id, o.version);
        ms.save(&memberships_path(paths))?;
    }
    Ok(got)
}

/// The local setlist received as set `set` of `choir`.
fn received_setlist(st: &cantor_library::store::Store, choir: &str, set: &str) -> Option<String> {
    st.setlists()
        .iter()
        .find(|sl| {
            sl.origin
                .as_ref()
                .is_some_and(|o| o.choir_id == choir && o.set_id == set)
        })
        .map(|sl| sl.id.clone())
}

/// COND-21: apply the conductor's verified renames and deletes, oldest
/// first. A delete removes only the setlist: its scores, annotations and
/// practice settings stay.
fn apply_changes(
    paths: &Paths,
    st: &mut cantor_library::store::Store,
    mut changes: Vec<(cantor_choir::SetChange, cantor_choir::ChangeOp)>,
    rep: &mut ChoirSyncReport,
) -> Result<bool, String> {
    if changes.is_empty() {
        return Ok(false);
    }
    changes.sort_by_key(|(c, _)| c.version);
    let mut ms = Memberships::load(&memberships_path(paths));
    let mut touched = false;
    for (c, op) in changes {
        // A version this device got meanwhile (just imported) is newer.
        let seen = ms
            .get(&c.choir)
            .and_then(|m| m.versions.get(&c.set).copied())
            .unwrap_or(0);
        if c.version <= seen {
            continue;
        }
        let id = received_setlist(st, &c.choir, &c.set);
        match op {
            cantor_choir::ChangeOp::Rename(name) => {
                if let Some(id) = &id {
                    let old = st.setlist(id).map(|sl| sl.name.clone()).unwrap_or_default();
                    if old != name && st.rename_setlist(id, &name) {
                        rep.renamed.push(format!("{old} → {name}"));
                        touched = true;
                    }
                }
                ms.record_name(&c.choir, &c.set, &name);
            }
            cantor_choir::ChangeOp::Delete => {
                if let Some(id) = &id {
                    let name = st.setlist(id).map(|sl| sl.name.clone()).unwrap_or_default();
                    if st.delete_setlist(id) {
                        rep.removed.push(name);
                        touched = true;
                    }
                }
            }
        }
        ms.record(&c.choir, &c.set, c.version);
    }
    ms.save(&memberships_path(paths))?;
    Ok(touched)
}

// ---------------------------------------------------------------- member

/// A joined choir as the UI sees it (no keys).
#[derive(Serialize)]
pub struct MembershipView {
    choir_id: String,
    choir_name: String,
    conductor_name: String,
    name: String,
    part: String,
    server: String,
    folder: Option<String>,
    sets: usize,
    /// COND-07: the conductor key's short code, to compare.
    fingerprint: String,
}

fn views(ms: &Memberships) -> Vec<MembershipView> {
    ms.choirs
        .iter()
        .map(|m| MembershipView {
            choir_id: m.choir_id.clone(),
            choir_name: m.choir_name.clone(),
            conductor_name: m.conductor_name.clone(),
            name: m.name.clone(),
            part: m.part.clone(),
            server: m.server.clone(),
            folder: m.folder.as_deref().map(folder_label),
            sets: m.versions.len(),
            fingerprint: cantor_choir::fingerprint(&m.conductor_key),
        })
        .collect()
}

#[tauri::command]
pub fn edition() -> &'static str {
    EDITION
}

#[tauri::command]
pub fn choir_memberships(paths: State<'_, Paths>) -> Vec<MembershipView> {
    views(&Memberships::load(&memberships_path(&paths)))
}

/// What an invite link holds, for the join dialog (asks for the right
/// second factor only after the server answers, so just the parts).
#[tauri::command]
pub fn choir_parse_link(link: String) -> Option<client::InviteLink> {
    client::parse_invite_link(&link)
}

/// COND-05: an invite opened from outside the app (`choirbird://join?…`
/// from the join page). Kept until the UI takes it, because the link can
/// arrive before the web view listens.
#[derive(Default)]
pub struct PendingLink(pub std::sync::Mutex<Option<String>>);

/// Keep an opened URL if it is an invite link; returns it for the event.
pub fn offer_link(pending: &PendingLink, url: &str) -> Option<String> {
    let ok = (url.starts_with("choirbird://join") && client::parse_invite_link(url).is_some())
        || (url.starts_with("choirbird://pass") && client::parse_pass_link(url).is_some())
        // COND-16: the sign-in link, in ConductorBird.
        || (is_conductor() && url.starts_with("conductorbird://signin") && client::parse_signin_link(url).is_some());
    if !ok {
        return None;
    }
    *pending.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(url.to_string());
    Some(url.to_string())
}

/// The invite link the app was opened with, once.
#[tauri::command]
pub fn choir_pending_link(pending: State<'_, PendingLink>) -> Option<String> {
    pending.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// COND-05: join with the invitation code (typed, "KQ7M-2XPA", redeemed
/// at the ChoirBird clearinghouse) or the emailed link, plus the password
/// or rehearsal code.
#[tauri::command]
pub async fn choir_join(
    link: String,
    secret: String,
    device_name: String,
    app: tauri::AppHandle,
) -> Result<MembershipView, String> {
    use tauri::Manager;
    let j = tauri::async_runtime::spawn_blocking(move || {
        join_with(&link, &secret, &device_name, &Http)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)?;
    let paths = app.state::<Paths>();
    let p = memberships_path(&paths);
    let mut ms = Memberships::load(&p);
    let (server, j) = j;
    let (choir, name) = (j.choir_id.clone(), j.name.clone());
    ms.add(&server, j);
    ms.save(&p)?;
    // SET-03: the member's name picks their part from the hints.
    let mut st = store(&paths);
    if st.member().is_empty() {
        st.set_member(&name);
        save_store(&st)?;
    }
    views(&ms)
        .into_iter()
        .find(|v| v.choir_id == choir)
        .ok_or_else(|| "joined, but not saved".into())
}

/// COND-11: what a scanned room QR code holds (server and pass), if it is one.
#[tauri::command]
pub fn choir_parse_pass(link: String) -> Option<client::PassLink> {
    client::parse_pass_link(&link)
}

/// COND-11: join with the room's QR code: the singer types their name
/// (and part); no invitation or password.
#[tauri::command]
pub async fn choir_pass_join(
    link: String,
    name: String,
    part: String,
    device_name: String,
    app: tauri::AppHandle,
) -> Result<MembershipView, String> {
    use tauri::Manager;
    let l = client::parse_pass_link(&link).ok_or("this is not a ChoirBird join code")?;
    if name.trim().is_empty() {
        return Err("type your name".into());
    }
    let server = l.server.clone();
    let j = tauri::async_runtime::spawn_blocking(move || {
        Client::new(&l.server, &Http).pass_join(&l.pass, &name, &part, &device_name)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(err)?;
    let paths = app.state::<Paths>();
    let p = memberships_path(&paths);
    let mut ms = Memberships::load(&p);
    let (choir, name) = (j.choir_id.clone(), j.name.clone());
    ms.add(&server, j);
    ms.save(&p)?;
    let mut st = store(&paths);
    if st.member().is_empty() {
        st.set_member(&name);
        save_store(&st)?;
    }
    views(&ms)
        .into_iter()
        .find(|v| v.choir_id == choir)
        .ok_or_else(|| "joined, but not saved".into())
}

/// COND-07: join through the choir's shared folder (no server). The
/// folder holds the conductor's choir card; the member then compares its
/// fingerprint with the one the conductor shows.
#[tauri::command]
pub fn choir_join_folder(
    folder: String,
    name: String,
    part: String,
    paths: State<'_, Paths>,
) -> Result<MembershipView, String> {
    let folder = folder.trim().to_string();
    if name.trim().is_empty() {
        return Err("write your name".into());
    }
    let dir =
        resolve_folder(&folder).ok_or("the folder can no longer be opened; choose it again")?;
    apart_from_library(&paths, &dir)?;
    let card = cantor_choir::read_choir_card(&dir)?;
    // Desktop paths are kept expanded; iOS keeps the bookmark.
    let folder = if folder.starts_with(BOOKMARK) {
        folder
    } else {
        expand_home(&folder)
    };
    let choir = card.choir_id.clone();
    let p = memberships_path(&paths);
    let mut ms = Memberships::load(&p);
    ms.add_folder(card, &folder, &name, &part);
    ms.save(&p)?;
    let mut st = store(&paths);
    if st.member().is_empty() {
        st.set_member(name.trim());
        save_store(&st)?;
    }
    views(&ms)
        .into_iter()
        .find(|v| v.choir_id == choir)
        .ok_or_else(|| "joined, but not saved".into())
}

/// COND-19: a choir's shared folder must not be, hold or sit inside the
/// library sync folder (the library is private; the choir folder is read
/// by every member). The refusal is a code the UI words (`folderError.ts`).
pub fn apart_from_library(paths: &Paths, folder: &std::path::Path) -> Result<(), String> {
    match crate::sync_folder(paths) {
        Some(lib) if cantor_sync::folders_overlap(&lib, folder) => {
            Err("folder-overlap:library".into())
        }
        _ => Ok(()),
    }
}

/// COND-19: the library sync folder must not overlap any choir's folder
/// (the conductor's choirs and the choirs joined through a folder).
pub fn apart_from_choirs(paths: &Paths, folder: &std::path::Path) -> Result<(), String> {
    let st = load_conductor(&conductor_path(paths));
    let mine = st.folders.iter().map(|(id, f)| {
        let name = st.choir(id).map(|c| c.name.clone()).unwrap_or_default();
        (name, f.clone())
    });
    let joined = Memberships::load(&memberships_path(paths))
        .choirs
        .into_iter()
        .filter_map(|m| m.folder.map(|f| (m.choir_name, f)));
    for (name, f) in mine.chain(joined) {
        if let Some(dir) = resolve_folder(&f) {
            if cantor_sync::folders_overlap(&dir, folder) {
                return Err(format!("folder-overlap:choir:{name}"));
            }
        }
    }
    Ok(())
}

/// `~/Dropbox/Kören` → `/Users/me/Dropbox/Kören` (desktop).
/// A typed or pasted folder path made usable: spaces and quotes around it
/// go (Finder's "Copy as Pathname" and Terminal drags add them, and a
/// stray quote made ConductorBird write into a folder named "Sune'"), and
/// a leading `~/` becomes the home folder.
pub fn expand_home(p: &str) -> String {
    let p = p.trim().trim_matches(|c| {
        c == '\''
            || c == '"'
            || c == '\u{2018}'
            || c == '\u{2019}'
            || c == '\u{201C}'
            || c == '\u{201D}'
    });
    let p = p.trim();
    match (p.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(h)) if !h.is_empty() => format!("{}/{rest}", h.trim_end_matches('/')),
        _ => p.to_string(),
    }
}

#[tauri::command]
pub fn choir_leave(choir: String, paths: State<'_, Paths>) -> Result<(), String> {
    let p = memberships_path(&paths);
    let mut ms = Memberships::load(&p);
    ms.remove(&choir);
    ms.save(&p)
}

/// COND-07: the shared folder (Dropbox, Google Drive) a member reads sets
/// from; `None` forgets it. A path on desktop and Android.
#[tauri::command]
pub fn choir_set_folder(
    choir: String,
    folder: Option<String>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    let p = memberships_path(&paths);
    let mut ms = Memberships::load(&p);
    let m = ms.get_mut(&choir).ok_or("not a member of this choir")?;
    // COND-20: a choir joined on the server gets its sets peer to peer.
    if !m.server.is_empty() {
        return Err("a choir through ChoirBird needs no folder".into());
    }
    if folder.as_deref().is_none_or(|f| f.trim().is_empty()) {
        return Err("this choir is shared only through its folder".into());
    }
    if let Some(dir) = folder
        .as_deref()
        .filter(|f| !f.trim().is_empty())
        .and_then(|f| resolve_folder(f.trim()))
    {
        apart_from_library(&paths, &dir)?;
    }
    m.folder = folder.filter(|f| !f.trim().is_empty()).map(|f| {
        let f = f.trim();
        if f.starts_with(BOOKMARK) {
            f.to_string()
        } else {
            expand_home(f)
        }
    });
    ms.save(&p)
}

#[derive(Serialize, Default)]
pub struct ChoirSyncReport {
    /// Names of the sets imported or updated.
    imported: Vec<String>,
    /// Choirs whose server could not be reached or refused.
    errors: Vec<String>,
    /// Setlist ids of the sets imported.
    setlists: Vec<String>,
    /// COND-21: setlists the conductor removed (their scores stay).
    removed: Vec<String>,
    /// COND-21: setlists the conductor renamed, as "old → new".
    renamed: Vec<String>,
}

/// COND-06/07: fetch new versions from the clearinghouse and the shared
/// folders of every joined choir and import the verified ones.
#[tauri::command]
pub async fn choir_sync(app: tauri::AppHandle) -> Result<ChoirSyncReport, String> {
    use tauri::Manager;
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        choir_sync_peers(&paths, &Http, &AppPeers(app.clone()))
    })
    .await
    .map_err(|e| e.to_string())
}

/// COND-20: how sets travel peer to peer: the app's node, or none (tests).
pub trait PeerSets {
    /// Fetches a set from its providers: (bytes, this device's endpoint id).
    fn fetch(&self, s: &client::SetInfo) -> Result<(Vec<u8>, String), String>;
    /// Shares a signed bundle: (blake3, size, this device's endpoint id).
    fn share(&self, bytes: Vec<u8>) -> Result<(String, u64, String), String>;
    /// This device's endpoint id, once the node runs.
    fn me(&self) -> Option<String> {
        None
    }
    /// This device's push token for wake-ups: (platform, token).
    fn push(&self) -> Option<(String, String)> {
        None
    }
    /// Devices were woken by push to serve `s`: give them time to come
    /// online before fetching again.
    fn after_wake(&self, _s: &client::SetInfo) {}
    /// This device was registered with a choir (the relay may now let it in).
    fn registered(&self) {}
    /// Keep serving (and storing) only these sets (COND-21).
    fn prune(&self, _keep: &std::collections::HashSet<String>) {}
    /// DATA-04: bytes free for the app's files (`None`: unknown, no check).
    fn free_space(&self) -> Option<u64> {
        None
    }
}

/// No peer-to-peer (tests and the legacy upload path).
#[cfg(test)]
pub struct NoPeers;
#[cfg(test)]
impl PeerSets for NoPeers {
    fn fetch(&self, _: &client::SetInfo) -> Result<(Vec<u8>, String), String> {
        Err("peer-to-peer is off".into())
    }
    fn share(&self, _: Vec<u8>) -> Result<(String, u64, String), String> {
        Err("peer-to-peer is off".into())
    }
}

/// COND-20: the choirs this device can ask the clearinghouse about, as a
/// member and (ConductorBird) as their conductor.
pub fn peer_creds(user: &std::path::Path) -> Vec<cantor_choir::peers::Cred> {
    use cantor_choir::peers::Cred;
    let mut out: Vec<Cred> = Memberships::load(&user.join(".choir").join("memberships.json"))
        .choirs
        .into_iter()
        .filter(|m| !m.server.is_empty() && !m.device_key.is_empty())
        .map(|m| Cred {
            server: m.server,
            key: m.device_key,
            choir: m.choir_id,
        })
        .collect();
    if is_conductor() {
        let st = load_conductor(&user.join(".conductor").join("conductor.json"));
        if !st.server.is_empty() && !st.api_key.is_empty() {
            out.extend(st.choirs.iter().filter(|c| !c.local).map(|c| Cred {
                server: st.server.clone(),
                key: st.api_key.clone(),
                choir: c.choir_id.clone(),
            }));
        }
    }
    out
}

/// COND-20: this device serves a set only to devices of a choir it is in,
/// and only that choir's current sets (asked of the clearinghouse, cached).
pub fn peer_access(user: std::path::PathBuf) -> cantor_p2p::Access {
    static CACHE: std::sync::OnceLock<cantor_choir::peers::PeerCache> = std::sync::OnceLock::new();
    cantor_p2p::Access::check(move |peer, hash| {
        let ok = CACHE.get_or_init(Default::default).allowed(
            &Http,
            &peer_creds(&user),
            peer,
            hash,
            std::time::Instant::now(),
        );
        if !ok {
            log::info!("p2p: refused {}", &peer[..peer.len().min(10)]);
        }
        ok
    })
}

/// The app's node (`p2p.rs`).
pub struct AppPeers(pub tauri::AppHandle);
impl PeerSets for AppPeers {
    fn fetch(&self, s: &client::SetInfo) -> Result<(Vec<u8>, String), String> {
        crate::p2p::fetch(&self.0, s)
    }
    fn share(&self, bytes: Vec<u8>) -> Result<(String, u64, String), String> {
        crate::p2p::share(&self.0, bytes)
    }
    fn me(&self) -> Option<String> {
        crate::p2p::me()
    }
    fn push(&self) -> Option<(String, String)> {
        crate::p2p::push_token()
    }
    fn after_wake(&self, s: &client::SetInfo) {
        crate::p2p::after_wake(&self.0, s)
    }
    fn registered(&self) {
        crate::p2p::ensure_relay()
    }
    fn prune(&self, keep: &std::collections::HashSet<String>) {
        crate::p2p::prune(keep)
    }
    fn free_space(&self) -> Option<u64> {
        use tauri::Manager;
        crate::space::free(&self.0.state::<Paths>().user)
    }
}

#[cfg(test)]
pub fn choir_sync_with<T: Transport>(paths: &Paths, t: &T) -> ChoirSyncReport {
    choir_sync_peers(paths, t, &NoPeers)
}

pub fn choir_sync_peers<T: Transport>(
    paths: &Paths,
    t: &T,
    peers: &dyn PeerSets,
) -> ChoirSyncReport {
    let mut rep = ChoirSyncReport::default();
    let mut ms = Memberships::load(&memberships_path(paths));
    // COND-16: the conductor's signed-in Macs, fetched over TLS; a Mac that
    // signed out drops out. Offline, the cached list stays.
    let ids: Vec<String> = ms.choirs.iter().map(|m| m.choir_id.clone()).collect();
    let mut changed = false;
    for id in &ids {
        changed |= cantor_choir::refresh_keys(t, &mut ms, id).unwrap_or(false);
    }
    if changed {
        if let Err(e) = ms.save(&memberships_path(paths)) {
            rep.errors.push(e);
        }
    }
    let ms = ms;
    let mut incoming: Vec<(String, Vec<u8>)> = Vec::new();
    let mut changes = Vec::new();
    for m in &ms.choirs {
        // COND-20: a peer-to-peer set comes from a device that has it; this
        // device then tells the server it has it too, and serves it.
        let mut waiting: Vec<String> = Vec::new();
        let cl = Client::new(&m.server, t);
        // So this device can be woken to serve sets while in the background.
        // So the choir's devices serve this one (COND-20), and so it can be
        // woken to serve sets while in the background.
        if let Some(me) = peers.me() {
            if cl.endpoint(&m.device_key, &m.choir_id, &me).is_ok() {
                peers.registered();
            }
            if let Some((platform, token)) = peers.push() {
                let _ = cl.push_token(&m.device_key, &m.choir_id, &me, &platform, &token);
            }
        }
        let mut p2p = |s: &client::SetInfo| -> Result<Vec<u8>, String> {
            // DATA-04: a set that does not fit is not fetched (and nobody
            // is woken for it); the next sync tries again.
            if let Err(e) = cantor_library::room::check(
                cantor_library::room::for_set(s.size),
                peers.free_space(),
            ) {
                waiting.push(format!("{}: {e}", s.name));
                return Err(e);
            }
            // Nobody reachable: wake the devices that have it, then try once more.
            let got = peers.fetch(s).or_else(|e| {
                let woken = peers
                    .me()
                    .and_then(|me| cl.want(&m.device_key, &m.choir_id, &s.set_id, &me).ok())
                    .unwrap_or(0);
                if woken == 0 {
                    return Err(e);
                }
                peers.after_wake(s);
                peers.fetch(s)
            });
            match got {
                Ok((b, me)) => {
                    let _ = cl.have(&m.device_key, &m.choir_id, &s.set_id, &s.blake3, &me);
                    Ok(b)
                }
                Err(e) => {
                    waiting.push(format!(
                        "{}: waiting for a device that has it to come online ({e})",
                        s.name
                    ));
                    Err(e)
                }
            }
        };
        match cantor_choir::pull_all(t, &ms, &m.choir_id, &mut p2p) {
            Ok(got) => {
                incoming.extend(got.sets.into_iter().map(|(s, b)| (s.name, b)));
                changes.extend(got.changes);
            }
            Err(e) if e.status == 401 => rep.errors.push(format!(
                "{}: the conductor has removed you or deleted the choir. The sets you have stay; choose Leave to remove the choir from this list",
                m.choir_name
            )),
            Err(e) => rep.errors.push(format!("{}: {e}", m.choir_name)),
        }
        rep.errors.extend(waiting);
        if let Some(f) = &m.folder {
            let Some(dir) = resolve_folder(f) else {
                rep.errors.push(format!(
                    "{}: the shared folder can no longer be opened; choose it again",
                    m.choir_name
                ));
                continue;
            };
            changes.extend(cantor_choir::scan_folder_changes(&dir, &ms));
            for (p, b, _) in cantor_choir::scan_folder(&dir, &ms) {
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                incoming.push((name, b));
            }
        }
    }
    let mut st = store(paths);
    for (name, b) in incoming {
        // DATA-04: a set from the shared folder is written to the library.
        if let Err(e) = cantor_library::room::check(
            cantor_library::room::for_import(b.len() as u64),
            peers.free_space(),
        ) {
            rep.errors.push(format!("{name}: {e}"));
            continue;
        }
        // Unsigned or foreign bundles from the server are not imported.
        if cantor_choir::accept(&b, &Memberships::load(&memberships_path(paths))).is_err() {
            rep.errors
                .push(format!("{name}: not signed by your conductor"));
            continue;
        }
        match import_received_bundle(paths, &mut st, &b) {
            Ok(got) => {
                rep.imported.push(name);
                rep.setlists.push(got.setlist_id);
            }
            Err(e) => rep.errors.push(format!("{name}: {e}")),
        }
    }
    // COND-21: after the new versions, so a rename or delete newer than
    // a set this device just got still applies to it.
    let changed = match apply_changes(paths, &mut st, changes, &mut rep) {
        Ok(c) => c,
        Err(e) => {
            rep.errors.push(e);
            false
        }
    };
    if !rep.imported.is_empty() || changed {
        if let Err(e) = save_store(&st) {
            rep.errors.push(e);
        }
    }
    // COND-21: a set deleted or replaced by the conductor leaves this
    // device's store too (only when every choir answered).
    if peers.me().is_some() {
        if let Some(keep) = cantor_choir::peers::current_hashes(t, &peer_creds(&paths.user)) {
            peers.prune(&keep);
        }
    }
    rep
}

// ------------------------------------------------------------- conductor

fn need_conductor() -> Result<(), String> {
    if is_conductor() {
        Ok(())
    } else {
        Err("only in ConductorBird".into())
    }
}

#[derive(Serialize)]
pub struct ConductorView {
    registered: bool,
    server: String,
    name: String,
    email: String,
    public_key: String,
    /// COND-07: short code of the key, for members to compare.
    fingerprint: String,
    /// The server to suggest when connecting (the ChoirBird clearinghouse).
    default_server: String,
    choirs: Vec<ChoirView>,
    /// COND-16: the account's owner email, and "owner" or "admin".
    account_email: String,
    role: String,
}

#[derive(Serialize)]
pub struct ChoirView {
    choir_id: String,
    name: String,
    folder: Option<String>,
    /// COND-07: no server; shared only through the folder.
    local: bool,
}

fn conductor_view(st: &mut ConductorState) -> Result<ConductorView, String> {
    let key = st.key()?.public();
    Ok(ConductorView {
        registered: st.registered(),
        server: st.server.clone(),
        name: st.name.clone(),
        email: st.email.clone(),
        fingerprint: cantor_choir::fingerprint(&key),
        default_server: default_server(),
        public_key: key,
        account_email: if st.account_email.is_empty() {
            st.email.clone()
        } else {
            st.account_email.clone()
        },
        role: if st.is_admin() {
            "admin".into()
        } else {
            "owner".into()
        },
        choirs: st
            .choirs
            .iter()
            .map(|c| ChoirView {
                choir_id: c.choir_id.clone(),
                name: c.name.clone(),
                folder: st.folders.get(&c.choir_id).cloned(),
                local: c.local,
            })
            .collect(),
    })
}

#[tauri::command]
pub fn conductor_info(paths: State<'_, Paths>) -> Result<ConductorView, String> {
    need_conductor()?;
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    let had = !st.signing_seed.is_empty();
    let v = conductor_view(&mut st)?;
    if !had {
        save_conductor(&st, &p)?;
    }
    Ok(v)
}

/// COND-04: register with the clearinghouse.
/// COND-09: buy a conductor plan for `email` (simulated until App Store /
/// Play receipts are verified; the server accepts it only for emails the
/// operator allows). Then Connect works without a registration code.
#[tauri::command]
pub async fn conductor_purchase(server: String, email: String) -> Result<client::Plan, String> {
    need_conductor()?;
    let server = server.trim().trim_end_matches('/').to_string();
    if !(server.starts_with("https://") || server.starts_with("http://localhost")) {
        return Err("the server address must start with https://".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        Client::new(&server, &Http)
            .purchase(email.trim(), "simulated")
            .map_err(err)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// COND-09: the connected conductor's plan, read from the server.
#[tauri::command]
pub async fn conductor_plan(app: tauri::AppHandle) -> Result<client::MyPlan, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .my_plan(&st.api_key)
            .map_err(err)
    }))
    .await
}

/// COND-15: a fresh Stripe Checkout URL (Managed Payments) for the
/// connected conductor's email (`period` "monthly" or "yearly").
#[tauri::command]
pub async fn conductor_checkout(
    app: tauri::AppHandle,
    period: String,
    email: String,
) -> Result<String, String> {
    if period != "monthly" && period != "yearly" {
        return Err("unknown plan".into());
    }
    let url = join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .checkout(&st.api_key, &period, email.trim())
            .map_err(err)
    }))
    .await?;
    if !client::is_checkout_url(&url) {
        return Err("the server sent an unexpected checkout address".into());
    }
    Ok(url)
}

/// COND-15: the Stripe customer portal URL for the connected conductor's
/// subscription (cancel, switch plan, card).
#[tauri::command]
pub async fn conductor_billing_portal(app: tauri::AppHandle) -> Result<String, String> {
    let url = join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .billing_portal(&st.api_key)
            .map_err(err)
    }))
    .await?;
    if !client::is_checkout_url(&url) {
        return Err("the server sent an unexpected portal address".into());
    }
    Ok(url)
}

/// COND-17: cancel the subscription ("offer": keep it with 25% back;
/// "cancel": end it, refunded inside the 30-day grace).
#[tauri::command]
pub async fn conductor_cancel(
    app: tauri::AppHandle,
    choice: String,
) -> Result<serde_json::Value, String> {
    if choice != "offer" && choice != "cancel" {
        return Err("choice must be offer or cancel".into());
    }
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .cancel(&st.api_key, &choice)
            .map_err(err)
    }))
    .await
}

/// COND-19: a one-time code that moves this computer's folder choirs (and
/// the key their cards carry) to another computer of the conductor.
#[tauri::command]
pub fn conductor_transfer_code(paths: State<'_, Paths>) -> Result<String, String> {
    need_conductor()?;
    load_conductor(&conductor_path(&paths)).transfer_code()
}

/// COND-19: take folder choirs from another computer's transfer code.
#[tauri::command]
pub fn conductor_take_transfer(code: String, paths: State<'_, Paths>) -> Result<usize, String> {
    need_conductor()?;
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    let n = st.take_transfer(&code)?;
    save_conductor(&st, &p)?;
    Ok(n)
}

/// COND-15: open a Stripe page (checkout, customer portal, Link) in the
/// system browser. Only those https hosts.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    need_conductor()?;
    if !client::is_checkout_url(&url) {
        return Err("not a Stripe address".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        open_on_windows(&url)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
        Err("open the link in a browser".into())
    }
}

#[tauri::command]
pub async fn conductor_register(
    server: String,
    code: String,
    name: String,
    email: String,
    app: tauri::AppHandle,
) -> Result<ConductorView, String> {
    use tauri::Manager;
    need_conductor()?;
    let server = server.trim().trim_end_matches('/').to_string();
    if !(server.starts_with("https://") || server.starts_with("http://localhost")) {
        return Err("the server address must start with https://".into());
    }
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let p = conductor_path(&paths);
        let mut st = load_conductor(&p);
        let key = st.key()?.public();
        let r = Client::new(&server, &Http)
            .register(&code, &name, &email, &key)
            .map_err(err)?;
        st.server = server;
        st.conductor_id = r.conductor_id;
        st.api_key = r.key;
        st.name = name.trim().to_string();
        st.email = email;
        save_conductor(&st, &p)?;
        conductor_view(&mut st)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ------------------------------------------------- COND-16 sign in / out

fn check_server(server: &str) -> Result<String, String> {
    let server = server.trim().trim_end_matches('/').to_string();
    if !(server.starts_with("https://") || server.starts_with("http://localhost")) {
        return Err("the server address must start with https://".into());
    }
    Ok(server)
}

/// COND-18: open an https or mailto link with the default Windows handler.
/// The URL is one argument, never parsed by a shell.
#[cfg(target_os = "windows")]
fn open_on_windows(url: &str) -> Result<(), String> {
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// This Mac's name for the Devices list ("Hans MacBook Air").
fn device_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = std::process::Command::new("/usr/sbin/scutil")
            .args(["--get", "ComputerName"])
            .output()
        {
            let n = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !n.is_empty() {
                return n.chars().take(100).collect();
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(n) = std::env::var("COMPUTERNAME") {
            let n = n.trim().to_string();
            if !n.is_empty() {
                return n.chars().take(100).collect();
            }
        }
        return "Windows PC".into();
    }
    #[allow(unreachable_code)]
    "Mac".into()
}

/// COND-19: the account's server choirs again (at start and after a
/// library sync), so a choir made or renamed on another computer shows.
pub(crate) fn refresh_server_choirs(user: &std::path::Path) {
    let p = user.join(".conductor").join("conductor.json");
    if !p.is_file() {
        return;
    }
    let mut st = load_conductor(&p);
    if !st.registered() {
        return;
    }
    let before = st.choirs.clone();
    take_server_choirs(&mut st, &Http);
    if st.choirs != before {
        if let Err(e) = save_conductor(&st, &p) {
            log::warn!("server choirs: {e}");
        }
    }
}

/// After signing in: the account's server choirs, beside the folder choirs.
pub(crate) fn take_server_choirs<T: Transport>(st: &mut ConductorState, t: &T) {
    if let Ok(list) = Client::new(&st.server, t).choirs(&st.api_key) {
        // A server from before the secret was listed: keep the one we had.
        let old: Vec<client::Choir> = st.choirs.clone();
        st.choirs.retain(|c| c.local);
        st.choirs.extend(list.into_iter().map(|mut c| {
            if c.rehearsal_secret.is_none() {
                c.rehearsal_secret = old
                    .iter()
                    .find(|o| o.choir_id == c.choir_id)
                    .and_then(|o| o.rehearsal_secret.clone());
            }
            c
        }));
    }
}

/// COND-16: mail a sign-in link and code to `email`. The link and code
/// only work on this Mac (they carry its signing key).
#[tauri::command]
pub async fn conductor_sign_in_start(
    server: String,
    email: String,
    lang: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Manager;
    need_conductor()?;
    let server = check_server(&server)?;
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let p = conductor_path(&paths);
        let mut st = load_conductor(&p);
        if st.registered() {
            return Err("sign out first".into());
        }
        let key = st.key()?.public();
        save_conductor(&st, &p)?;
        let lang = if lang == "sv" { "sv" } else { "en" };
        Client::new(&server, &Http)
            .auth_start(&email, &key, &device_name(), lang)
            .map_err(err)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// COND-16: finish signing in with the mailed link (`token`) or the code.
pub fn sign_in_with<T: Transport>(
    paths: &Paths,
    server: &str,
    token: &str,
    email: &str,
    code: &str,
    t: &T,
) -> Result<ConductorView, String> {
    let server = check_server(server)?;
    let p = conductor_path(paths);
    let mut st = load_conductor(&p);
    if st.registered() {
        return Err("sign out first".into());
    }
    let key = st.key()?.public();
    let s = Client::new(&server, t)
        .auth_finish(token, email, code, &key, &device_name())
        .map_err(err)?;
    st.signed_in(&server, s);
    take_server_choirs(&mut st, t);
    save_conductor(&st, &p)?;
    conductor_view(&mut st)
}

#[tauri::command]
pub async fn conductor_sign_in_finish(
    server: String,
    token: String,
    email: String,
    code: String,
    app: tauri::AppHandle,
) -> Result<ConductorView, String> {
    use tauri::Manager;
    need_conductor()?;
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        sign_in_with(&paths, &server, &token, &email, &code, &Http)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// COND-16: sign in from a `conductorbird://signin?…` link (the mail's
/// link page, or the thank-you page after buying on the website).
#[tauri::command]
pub async fn conductor_sign_in_link(
    link: String,
    app: tauri::AppHandle,
) -> Result<ConductorView, String> {
    let l = client::parse_signin_link(&link).ok_or("this is not a ConductorBird sign-in link")?;
    conductor_sign_in_finish(l.server, l.token, String::new(), String::new(), app).await
}

/// COND-16: sign out: the server revokes this Mac, and its keys and server
/// choirs are removed here. Folder choirs stay. Offline, the Mac is still
/// signed out here; the device can be revoked later from another Mac.
pub fn sign_out_with<T: Transport>(paths: &Paths, t: &T) -> Result<bool, String> {
    let p = conductor_path(paths);
    let mut st = load_conductor(&p);
    let revoked = st.registered() && Client::new(&st.server, t).sign_out(&st.api_key).is_ok();
    st.sign_out();
    save_conductor(&st, &p)?;
    Ok(revoked)
}

#[tauri::command]
pub async fn conductor_sign_out(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri::Manager;
    need_conductor()?;
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || sign_out_with(&paths, &Http))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn conductor_devices(app: tauri::AppHandle) -> Result<Vec<client::Device>, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .devices(&st.api_key)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_revoke_device(device: String, app: tauri::AppHandle) -> Result<(), String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .revoke_device(&st.api_key, &device)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_seats(app: tauri::AppHandle) -> Result<client::Seats, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .seats(&st.api_key)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_add_admin(
    email: String,
    app: tauri::AppHandle,
) -> Result<client::Seats, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .add_admin(&st.api_key, &email)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_remove_admin(
    email: String,
    app: tauri::AppHandle,
) -> Result<client::Seats, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .remove_admin(&st.api_key, &email)
            .map_err(err)
    }))
    .await
}

/// COND-07: the conductor's name without a server (folder-only choirs).
#[tauri::command]
pub fn conductor_set_name(name: String, paths: State<'_, Paths>) -> Result<ConductorView, String> {
    need_conductor()?;
    if name.trim().is_empty() {
        return Err("write your name".into());
    }
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    st.name = name.trim().to_string();
    // The cards carry the name.
    let ids: Vec<String> = st.folders.keys().cloned().collect();
    for c in ids {
        st.write_card(&c)?;
    }
    save_conductor(&st, &p)?;
    conductor_view(&mut st)
}

/// COND-07: a choir with no server, shared through `folder` (Dropbox,
/// Google Drive). Writes the choir card members join with.
#[tauri::command]
pub fn conductor_create_local_choir(
    name: String,
    folder: String,
    paths: State<'_, Paths>,
) -> Result<ChoirView, String> {
    need_conductor()?;
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    if st.name.trim().is_empty() {
        return Err("write your name first".into());
    }
    let folder = expand_home(folder.trim());
    apart_from_library(&paths, std::path::Path::new(&folder))?;
    let c = st.create_local_choir(&name, &folder)?;
    save_conductor(&st, &p)?;
    Ok(ChoirView {
        folder: st.folders.get(&c.choir_id).cloned(),
        choir_id: c.choir_id,
        name: c.name,
        local: true,
    })
}

fn with_conductor<R: Send + 'static>(
    app: &tauri::AppHandle,
    need_server: bool,
    f: impl FnOnce(&Paths, &mut ConductorState) -> Result<R, String> + Send + 'static,
) -> tauri::async_runtime::JoinHandle<Result<R, String>> {
    use tauri::Manager;
    let paths: Paths = app.state::<Paths>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        need_conductor()?;
        let p = conductor_path(&paths);
        let mut st = load_conductor(&p);
        if need_server && !st.registered() {
            return Err("connect ConductorBird to a server first".into());
        }
        let r = f(&paths, &mut st)?;
        save_conductor(&st, &p)?;
        Ok(r)
    })
}

async fn join_conductor<R>(
    h: tauri::async_runtime::JoinHandle<Result<R, String>>,
) -> Result<R, String> {
    h.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn conductor_create_choir(
    name: String,
    app: tauri::AppHandle,
) -> Result<ChoirView, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        let c = Client::new(&st.server, &Http)
            .create_choir(&st.api_key, name.trim())
            .map_err(err)?;
        let v = ChoirView {
            choir_id: c.choir_id.clone(),
            name: c.name.clone(),
            folder: None,
            local: false,
        };
        st.choirs.push(c);
        Ok(v)
    }))
    .await
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// COND-05: the code to show on screen during rehearsal.
#[tauri::command]
pub fn conductor_rehearsal_code(
    choir: String,
    paths: State<'_, Paths>,
) -> Result<cantor_choir::RoomCode, String> {
    need_conductor()?;
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    let had = !st.signing_seed.is_empty();
    // COND-16: a Mac signed in before the server listed the secret has
    // none: fetch the choirs again once.
    let missing = st
        .choir(&choir)
        .is_some_and(|c| !c.local && c.rehearsal_secret.is_none());
    if missing && st.registered() {
        take_server_choirs(&mut st, &Http);
        save_conductor(&st, &p)?;
    }
    let r = st.room_code(&choir, now())?;
    if !had {
        save_conductor(&st, &p)?;
    }
    Ok(r)
}

/// COND-13: delete a choir. A server choir is deleted at the clearinghouse
/// first (members, invites, sets); a folder choir is only forgotten here,
/// its shared folder stays as it is.
#[tauri::command]
pub async fn conductor_delete_choir(
    choir: String,
    app: tauri::AppHandle,
) -> Result<ConductorView, String> {
    join_conductor(with_conductor(&app, false, move |_, st| {
        let c = st.choir(&choir).ok_or("unknown choir")?.clone();
        if !c.local {
            if !st.registered() {
                return Err("connect to the server first".into());
            }
            match Client::new(&st.server, &Http).delete_choir(&st.api_key, &choir) {
                Ok(()) => {}
                // Already gone at the server: forget it here too.
                Err(e) if e.status == 404 => {}
                Err(e) => return Err(err(e)),
            }
        }
        st.remove_choir(&choir);
        conductor_view(st)
    }))
    .await
}

/// COND-12: ConductorBird's settings.
#[tauri::command]
pub fn conductor_settings(
    paths: State<'_, Paths>,
) -> Result<cantor_choir::ConductorSettings, String> {
    need_conductor()?;
    Ok(load_conductor(&conductor_path(&paths)).settings)
}

/// COND-10/12: save the settings. A new code interval is sent to every
/// server choir, so the clearinghouse checks codes with the same step.
#[tauri::command]
pub async fn conductor_save_settings(
    settings: cantor_choir::ConductorSettings,
    app: tauri::AppHandle,
) -> Result<cantor_choir::ConductorSettings, String> {
    if !cantor_choir::totp::STEPS.contains(&settings.code_step) {
        return Err("the code interval must be 30 s, 1 min or 3 min".into());
    }
    join_conductor(with_conductor(&app, false, move |_, st| {
        if st.registered() {
            let client = Client::new(&st.server, &Http);
            for c in st.choirs.iter_mut().filter(|c| !c.local) {
                if c.code_step.unwrap_or(30) != settings.code_step {
                    client
                        .set_code_step(&st.api_key, &c.choir_id, settings.code_step)
                        .map_err(err)?;
                    c.code_step = Some(settings.code_step);
                }
            }
        }
        st.settings = settings.clone();
        Ok(settings)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_roster(
    choir: String,
    app: tauri::AppHandle,
) -> Result<client::Roster, String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .roster(&st.api_key, &choir)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub fn conductor_suggest_password() -> Result<String, String> {
    cantor_choir::suggest_password()
}

#[derive(Serialize)]
pub struct InviteMade {
    invite_id: String,
    /// The invitation code to type in ChoirBird.
    code: String,
    link: String,
    expires: String,
    /// The `mailto:` URL with the link (never the password).
    mailto: String,
}

/// The join request for a code or a link.
pub fn join_with<T: Transport>(
    code_or_link: &str,
    secret: &str,
    device_name: &str,
    t: &T,
) -> Result<(String, client::Joined), ApiError> {
    if let Some(l) = client::parse_invite_link(code_or_link) {
        return Client::new(&l.server, t)
            .join(&l.invite, &l.token, secret, device_name)
            .map(|j| (l.server, j));
    }
    let code = client::parse_invite_code(code_or_link).ok_or_else(|| ApiError {
        status: 400,
        code: "bad_code".into(),
        message: "type the invitation code (8 letters and digits) or paste the link".into(),
    })?;
    let server = default_server();
    Client::new(&server, t)
        .redeem(&code, secret, device_name)
        .map(|j| (server, j))
}

/// Where invitation codes are redeemed: the ChoirBird clearinghouse, or
/// `CHOIRBIRD_SERVER` (tests, a private server).
pub fn default_server() -> String {
    std::env::var("CHOIRBIRD_SERVER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| client::DEFAULT_SERVER.to_string())
}

/// COND-05: invite a member; returns the code, the link and a ready email.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn conductor_invite(
    choir: String,
    name: String,
    part: String,
    email: String,
    method: String,
    password: Option<String>,
    swedish: bool,
    app: tauri::AppHandle,
) -> Result<InviteMade, String> {
    if method != "password" && method != "code" {
        return Err("method must be password or code".into());
    }
    if method == "password" && password.as_deref().map_or(0, |p| p.trim().len()) < 8 {
        return Err("the password needs at least 8 characters".into());
    }
    join_conductor(with_conductor(&app, true, move |_, st| {
        let inv = Client::new(&st.server, &Http)
            .invite(
                &st.api_key,
                &choir,
                &client::NewInvite {
                    name: name.clone(),
                    part,
                    email: email.clone(),
                    method: method.clone(),
                    password: password.filter(|_| method == "password"),
                },
            )
            .map_err(err)?;
        let cname = st.choir(&choir).map(|c| c.name.clone()).unwrap_or_default();
        let (subject, body) = client::invite_email(
            &cname, &st.name, &name, &inv.link, &inv.code, &method, swedish,
        );
        Ok(InviteMade {
            invite_id: inv.invite_id,
            code: inv.code,
            mailto: client::mailto(&email, &subject, &body),
            link: inv.link,
            expires: inv.expires,
        })
    }))
    .await
}

#[tauri::command]
pub async fn conductor_revoke(
    choir: String,
    member: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .revoke(&st.api_key, &choir, &member)
            .map_err(err)
    }))
    .await
}

#[tauri::command]
pub async fn conductor_delete_invite(
    choir: String,
    invite: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    join_conductor(with_conductor(&app, true, move |_, st| {
        Client::new(&st.server, &Http)
            .delete_invite(&st.api_key, &choir, &invite)
            .map_err(err)
    }))
    .await
}

/// COND-07: the shared folder this choir's sets are also written to.
#[tauri::command]
pub fn conductor_set_folder(
    choir: String,
    folder: Option<String>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    need_conductor()?;
    let p = conductor_path(&paths);
    let mut st = load_conductor(&p);
    let local = st.choir(&choir).ok_or("unknown choir")?.local;
    // COND-20: a choir through ChoirBird goes peer to peer, with no folder.
    if !local {
        st.folders.remove(&choir);
        save_conductor(&st, &p)?;
        return Err("a choir through ChoirBird needs no folder".into());
    }
    match folder.filter(|f| !f.trim().is_empty()) {
        Some(f) => {
            let f = expand_home(f.trim());
            apart_from_library(&paths, std::path::Path::new(&f))?;
            st.folders.insert(choir.clone(), f);
            st.write_card(&choir)?;
        }
        None => return Err("this choir is shared only through its folder".into()),
    };
    save_conductor(&st, &p)
}

/// COND-05: open the invite email in the mail program. Only `mailto:`.
#[tauri::command]
pub fn conductor_open_mail(url: String) -> Result<(), String> {
    need_conductor()?;
    if !url.starts_with("mailto:") || url.len() > 8000 {
        return Err("not a mail link".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        open_on_windows(&url)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
        Err("open the link from the copied text".into())
    }
}

#[derive(Serialize, Debug)]
pub struct PublishReport {
    set_id: String,
    version: u64,
    /// Uploaded to the clearinghouse.
    uploaded: bool,
    /// Written to the shared folder (path).
    folder_file: Option<String>,
}

/// COND-06/07: sign the setlist as a bundle and publish it to the choir
/// (clearinghouse, and the shared folder if one is set).
#[tauri::command]
pub async fn conductor_publish(
    setlist: String,
    choir: String,
    app: tauri::AppHandle,
) -> Result<PublishReport, String> {
    join_conductor(with_conductor(&app.clone(), false, move |paths, st| {
        publish_peers(paths, st, &setlist, &choir, &Http, Some(&AppPeers(app)))
    }))
    .await
}

#[cfg(test)]
pub fn publish_with<T: Transport>(
    paths: &Paths,
    st: &mut ConductorState,
    setlist: &str,
    choir: &str,
    t: &T,
) -> Result<PublishReport, String> {
    publish_peers(paths, st, setlist, choir, t, None)
}

/// COND-20: with `peers`, the set is shared peer to peer and only its hash
/// is announced; the server gets no score bytes. Without (tests of the
/// older upload path), it is uploaded.
pub fn publish_peers<T: Transport>(
    paths: &Paths,
    st: &mut ConductorState,
    setlist: &str,
    choir: &str,
    t: &T,
    peers: Option<&dyn PeerSets>,
) -> Result<PublishReport, String> {
    let (cname, local) = st
        .choir(choir)
        .map(|c| (c.name.clone(), c.local))
        .ok_or("unknown choir")?;
    if !local && !st.registered() {
        return Err("connect ConductorBird to a server first".into());
    }
    if local && !st.folders.contains_key(choir) {
        return Err("choose the choir's shared folder".into());
    }
    let name = store(paths)
        .setlist(setlist)
        .ok_or("the setlist does not exist")?
        .name
        .clone();
    // COND-19: at least the current time, so another computer of the same
    // conductor that published this set before is always overtaken.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let next = st.next_version_at(setlist, choir, now);
    // The setlist carries its origin so members see who sent it.
    let mut lib = store(paths);
    if let Some(sl) = lib.setlist_mut(setlist) {
        sl.origin = Some(cantor_library::store::SetOrigin {
            choir_id: choir.to_string(),
            choir_name: cname,
            conductor_name: st.name.clone(),
            set_id: next.set_id.clone(),
            version: next.version,
        });
    }
    save_store(&lib)?;
    let (_, bundle) = crate::setlist_bundle(paths, setlist)?;
    let signed = st
        .signing_key(choir)?
        .sign_bundle(&bundle, choir, &next.set_id, next.version)?;
    if signed.len() as u64 > MAX_BUNDLE {
        return Err("the set is larger than 100 MB".into());
    }
    // COND-20: only a folder choir is written to a folder.
    let folder_file = match st.folders.get(choir).filter(|_| local) {
        Some(f) => Some(
            cantor_choir::write_to_folder(std::path::Path::new(&expand_home(f)), &name, &signed)?
                .to_string_lossy()
                .to_string(),
        ),
        None => None,
    };
    if !local {
        let c = Client::new(&st.server, t);
        match peers {
            Some(p) => {
                let (blake3, size, me) = p.share(signed)?;
                c.announce(
                    &st.api_key,
                    choir,
                    &next.set_id,
                    &name,
                    next.version,
                    &blake3,
                    size,
                    &me,
                )
                .map_err(err)?;
            }
            None => {
                c.publish(
                    &st.api_key,
                    choir,
                    &next.set_id,
                    &name,
                    next.version,
                    signed,
                )
                .map_err(err)?;
            }
        }
    }
    let rep = PublishReport {
        set_id: next.set_id.clone(),
        version: next.version,
        uploaded: !local,
        folder_file,
    };
    st.mark_published(setlist, next);
    Ok(rep)
}

/// COND-21: was `setlist` published to a choir (so deleting or renaming it
/// may reach the members)?
#[tauri::command]
pub fn conductor_is_published(setlist: String, paths: State<'_, Paths>) -> bool {
    need_conductor().is_ok()
        && load_conductor(&conductor_path(&paths))
            .published
            .contains_key(&setlist)
}

/// COND-22: the scores of published `setlist` whose notes were corrected
/// after it was last sent (so the setlist page can say "send again").
#[tauri::command]
pub fn conductor_notes_changed(setlist: String, paths: State<'_, Paths>) -> Vec<String> {
    if need_conductor().is_err() {
        return Vec::new();
    }
    let Some(p) = load_conductor(&conductor_path(&paths))
        .published
        .get(&setlist)
        .cloned()
    else {
        return Vec::new();
    };
    notes_changed_since(&paths, &store(&paths), &setlist, p.version)
}

/// Scores of `setlist` whose notes file changed after `secs` (Unix time; a
/// set's version is at least its publish time, COND-19).
fn notes_changed_since(
    paths: &Paths,
    lib: &cantor_library::store::Store,
    setlist: &str,
    secs: u64,
) -> Vec<String> {
    let Some(sl) = lib.setlist(setlist) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for it in &sl.items {
        let cantor_library::store::SetItem::Score { score, .. } = it else {
            continue;
        };
        let Ok(e) = paths.entry(score) else { continue };
        let Some(name) = e.score_file else { continue };
        let changed = std::fs::metadata(e.dir.join(name))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|d| d.as_secs() > secs);
        if changed && !out.contains(score) {
            out.push(score.clone());
        }
    }
    out
}

/// COND-21: send the conductor's signed rename or delete of published
/// `setlist` to its choir: the clearinghouse for a server choir, a
/// `.cantorchange` file for a shared folder. `old_name` is the name the set
/// had (its folder file). A delete forgets the publication, so publishing
/// the setlist again makes a new set. Returns false if it was not published.
pub fn change_published<T: Transport>(
    st: &mut ConductorState,
    setlist: &str,
    op: cantor_choir::ChangeOp,
    old_name: &str,
    t: &T,
) -> Result<bool, String> {
    let Some(p) = st.published.get(setlist).cloned() else {
        return Ok(false);
    };
    let local = st.choir(&p.choir_id).is_some_and(|c| c.local);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // COND-19: at least now, so it orders against any computer's publish.
    let version = now.max(p.version + 1);
    let change = st
        .signing_key(&p.choir_id)?
        .sign_change(&p.choir_id, &p.set_id, version, &op);
    if !local && st.registered() {
        Client::new(&st.server, t)
            .change(&st.api_key, &change)
            .map_err(err)?;
    }
    if let Some(f) = st.folders.get(&p.choir_id).filter(|_| local) {
        cantor_choir::write_change_to_folder(
            std::path::Path::new(&expand_home(f)),
            old_name,
            &change,
        )?;
    }
    match op {
        cantor_choir::ChangeOp::Rename(_) => {
            st.mark_published(setlist, cantor_choir::PublishedSet { version, ..p });
        }
        cantor_choir::ChangeOp::Delete => {
            st.published.remove(setlist);
        }
    }
    Ok(true)
}

/// COND-21: the conductor renamed published `setlist` (from `old_name`):
/// the members' copies follow.
#[tauri::command]
pub async fn conductor_set_renamed(
    setlist: String,
    old_name: String,
    app: tauri::AppHandle,
) -> Result<bool, String> {
    join_conductor(with_conductor(&app, false, move |paths, st| {
        let Some(name) = store(paths).setlist(&setlist).map(|sl| sl.name.clone()) else {
            return Ok(false);
        };
        if name == old_name {
            return Ok(false);
        }
        change_published(
            st,
            &setlist,
            cantor_choir::ChangeOp::Rename(name),
            &old_name,
            &Http,
        )
    }))
    .await
}

/// COND-21: remove published `setlist` from the choir's devices (call
/// before deleting it here).
#[tauri::command]
pub async fn conductor_unpublish(setlist: String, app: tauri::AppHandle) -> Result<bool, String> {
    join_conductor(with_conductor(&app, false, move |paths, st| {
        let name = store(paths)
            .setlist(&setlist)
            .map(|sl| sl.name.clone())
            .unwrap_or_default();
        change_published(st, &setlist, cantor_choir::ChangeOp::Delete, &name, &Http)
    }))
    .await
}

/// COND-04..08 end to end: the real HTTP transport against a running
/// clearinghouse (`tools/choir_e2e.sh` starts `cf dev`). Skipped
/// unless `CHOIRBIRD_E2E_SERVER` and `CHOIRBIRD_E2E_CODE` are set.
#[cfg(all(test, feature = "conductor"))]
mod cond_e2e {
    use super::*;
    use cantor_library::store::{RehearsalNote, SetItem, SetOrigin};

    fn paths(name: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("cantor-cond-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bundled")).unwrap();
        Paths {
            scores: d.join("bundled"),
            user: d,
            soundfont: PathBuf::new(),
        }
    }

    /// Never reached: a folder-only choir must not talk to a server.
    struct NoNet;
    impl Transport for NoNet {
        fn send(&self, r: client::Request) -> Result<client::Response, String> {
            panic!("network call to {}", r.url)
        }
    }

    /// COND-16: a scripted clearinghouse for sign-in and sign-out.
    struct Script(std::cell::RefCell<Vec<client::Request>>);
    impl Transport for Script {
        fn send(&self, r: client::Request) -> Result<client::Response, String> {
            let body: &[u8] = if r.url.ends_with("/v1/auth/finish") {
                br#"{"conductor_id":"c1","key":"DEVKEY","device_id":"d1","email":"helper@x.se","account_email":"boss@x.se","name":"Boss","role":"admin"}"#
            } else if r.url.ends_with("/v1/choirs") {
                br#"[{"choir_id":"srv1","name":"Server choir"}]"#
            } else {
                br#"{"ok":true}"#
            };
            self.0.borrow_mut().push(r);
            Ok(client::Response {
                status: 200,
                body: body.to_vec(),
            })
        }
    }

    #[test]
    fn cond_16_app_signs_in_by_code_and_out_keeping_folder_choirs() {
        let mp = paths("signin");
        let folder = mp.user.join("shared");
        std::fs::create_dir_all(&folder).unwrap();
        let p = conductor_path(&mp);
        let mut st = load_conductor(&p);
        st.name = "Hans".into();
        let local = st
            .create_local_choir("Kören", folder.to_str().unwrap())
            .unwrap();
        let card_key = st.key().unwrap().public();
        save_conductor(&st, &p).unwrap();

        let t = Script(Default::default());
        let v = sign_in_with(&mp, "https://h.example/", "", "helper@x.se", "123456", &t).unwrap();
        assert!(v.registered);
        assert_eq!(
            (v.account_email.as_str(), v.role.as_str()),
            ("boss@x.se", "admin")
        );
        assert_eq!(v.choirs.len(), 2);
        let sent = t.0.borrow();
        let finish: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(finish["device_pubkey"], card_key.as_str(), "this Mac's key");
        assert_eq!(finish["code"], "123456");
        assert_eq!(sent[1].bearer.as_deref(), Some("DEVKEY"));
        drop(sent);
        assert!(
            sign_in_with(&mp, "https://h.example", "", "x@x.se", "1", &t).is_err(),
            "sign out first"
        );

        assert!(sign_out_with(&mp, &t).unwrap());
        assert!(t
            .0
            .borrow()
            .last()
            .unwrap()
            .url
            .ends_with("/v1/auth/sign-out"));
        let after = load_conductor(&p);
        assert!(!after.registered() && after.api_key.is_empty() && after.signing_seed.is_empty());
        assert_eq!(after.choirs.len(), 1);
        assert_eq!(after.choirs[0].choir_id, local.choir_id);
        let mut after = after;
        assert_eq!(
            after.signing_key(&local.choir_id).unwrap().public(),
            card_key
        );
        // The sign-in link from the mail is taken in ConductorBird.
        let pending = PendingLink::default();
        let link = "conductorbird://signin?server=https%3A%2F%2Fh.example&t=abcdefghijklmnopqrstuvwxyz012345";
        assert_eq!(offer_link(&pending, link).as_deref(), Some(link));
        assert!(offer_link(
            &pending,
            "conductorbird://signin?server=http%3A%2F%2Fevil&t=abcdefghijklmnopqrstuvwxyz012345"
        )
        .is_none());
    }

    /// The server answers 401: the device was removed or the choir deleted.
    struct Gone;
    impl Transport for Gone {
        fn send(&self, _r: client::Request) -> Result<client::Response, String> {
            Ok(client::Response {
                status: 401,
                body: br#"{"error":"unauthorized","message":"Unknown key."}"#.to_vec(),
            })
        }
    }

    #[test]
    fn cond_13_a_deleted_choir_says_so_and_keeps_the_received_sets() {
        let mp = paths("gone");
        let mut lib = store(&mp);
        let sl = lib.create_setlist("Vårkonsert");
        lib.setlist_mut(&sl).unwrap().origin = Some(SetOrigin {
            choir_id: "ch1".into(),
            ..Default::default()
        });
        save_store(&lib).unwrap();
        let mut ms = Memberships::default();
        ms.add(
            "https://h.example",
            client::Joined {
                choir_id: "ch1".into(),
                choir_name: "Sune".into(),
                conductor_name: "Hans".into(),
                conductor_key: "PK".into(),
                member_id: "m1".into(),
                name: "Anna".into(),
                part: "Alt".into(),
                device_key: "D".into(),
                conductor_keys: None,
            },
        );
        ms.save(&memberships_path(&mp)).unwrap();
        let r = choir_sync_with(&mp, &Gone);
        assert!(r.imported.is_empty());
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert!(r.errors[0].starts_with("Sune: the conductor has removed you or deleted the choir"));
        // Nothing is thrown away: the set and the membership stay.
        assert!(store(&mp).setlist(&sl).is_some());
        assert!(Memberships::load(&memberships_path(&mp))
            .get("ch1")
            .is_some());
    }

    /// COND-20: a clearinghouse in memory that only keeps set metadata.
    #[derive(Default)]
    struct MetaOnly {
        sets: std::cell::RefCell<Vec<serde_json::Value>>,
        sent: std::cell::RefCell<Vec<client::Request>>,
    }
    impl Transport for MetaOnly {
        fn send(&self, r: client::Request) -> Result<client::Response, String> {
            let ok = |v: serde_json::Value| {
                Ok(client::Response {
                    status: 200,
                    body: serde_json::to_vec(&v).unwrap(),
                })
            };
            self.sent.borrow_mut().push(r.clone());
            let body: serde_json::Value =
                serde_json::from_slice(&r.body).unwrap_or(serde_json::Value::Null);
            if r.url.ends_with("/announce") {
                let set = r.url.rsplit('/').nth(1).unwrap().to_string();
                self.sets
                    .borrow_mut()
                    .retain(|s| s["set_id"] != set.as_str());
                self.sets.borrow_mut().push(serde_json::json!({
                    "set_id": set, "name": body["name"], "version": body["version"],
                    "blake3": body["blake3"], "size": body["size"],
                    "providers": [body["endpoint"]],
                }));
                return ok(
                    serde_json::json!({"set_id": set, "version": body["version"],
                    "blake3": body["blake3"], "size": body["size"]}),
                );
            }
            if r.url.ends_with("/have") {
                let mut sets = self.sets.borrow_mut();
                sets[0]["providers"]
                    .as_array_mut()
                    .unwrap()
                    .push(body["endpoint"].clone());
                return ok(serde_json::json!({"ok": true}));
            }
            if r.url.ends_with("/sets?changes=1") {
                return ok(serde_json::Value::Array(self.sets.borrow().clone()));
            }
            // COND-20/21: the choir's devices and its current sets.
            if r.url.ends_with("/peers") {
                let sets = self.sets.borrow();
                let hashes: Vec<&serde_json::Value> = sets
                    .iter()
                    .filter(|s| s["blake3"].as_str().is_some_and(|h| !h.is_empty()))
                    .map(|s| &s["blake3"])
                    .collect();
                let endpoints: Vec<&serde_json::Value> = sets
                    .iter()
                    .flat_map(|s| s["providers"].as_array().into_iter().flatten())
                    .collect();
                return ok(serde_json::json!({"endpoints": endpoints, "hashes": hashes}));
            }
            // COND-21: a signed rename or delete, kept as the server does.
            if r.url.ends_with("/change") {
                let set = r.url.rsplit('/').nth(1).unwrap().to_string();
                let mut sets = self.sets.borrow_mut();
                let s = sets
                    .iter_mut()
                    .find(|s| s["set_id"] == set.as_str())
                    .unwrap();
                if body["op"] == "rename" {
                    s["name"] = body["name"].clone();
                } else {
                    s["deleted"] = true.into();
                    s["blake3"] = "".into();
                    s["providers"] = serde_json::json!([]);
                }
                s["change"] = body.clone();
                return ok(serde_json::json!({"ok": true}));
            }
            if r.url.ends_with("/keys") {
                return Err("offline".into());
            }
            if r.url.ends_with("/want") {
                return ok(serde_json::json!({"woken": 1}));
            }
            if r.url.ends_with("/push") || r.url.ends_with("/endpoint") {
                return ok(serde_json::json!({"ok": true}));
            }
            panic!("unexpected {} {}", r.method, r.url)
        }
    }

    /// COND-20: a device's real peer-to-peer node (loopback, no relay).
    struct NodePeers {
        rt: tokio::runtime::Runtime,
        node: cantor_p2p::Node,
    }
    impl NodePeers {
        fn new(dir: &std::path::Path) -> NodePeers {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let node = rt
                .block_on(cantor_p2p::Node::start(
                    dir,
                    cantor_p2p::Relay::Off,
                    cantor_p2p::Access::Open,
                ))
                .unwrap();
            NodePeers { rt, node }
        }
        fn loopback(&self) -> cantor_p2p::EndpointAddr {
            let a = self.node.addr();
            let port = a.ip_addrs().next().unwrap().port();
            cantor_p2p::EndpointAddr::new(a.id).with_ip_addr(([127, 0, 0, 1], port).into())
        }
    }
    impl PeerSets for NodePeers {
        fn fetch(&self, s: &client::SetInfo) -> Result<(Vec<u8>, String), String> {
            let b = self
                .rt
                .block_on(self.node.fetch(&s.blake3, &s.providers, |_| {}))?;
            Ok((b, self.node.id()))
        }
        fn share(&self, bytes: Vec<u8>) -> Result<(String, u64, String), String> {
            let s = self.rt.block_on(self.node.share(bytes))?;
            Ok((s.hash, s.size, self.node.id()))
        }
        fn me(&self) -> Option<String> {
            Some(self.node.id())
        }
        fn prune(&self, keep: &std::collections::HashSet<String>) {
            self.rt.block_on(self.node.keep_only(keep)).unwrap();
        }
    }
    impl NodePeers {
        fn serving(&self) -> Vec<String> {
            self.rt.block_on(self.node.serving()).unwrap()
        }
    }

    #[test]
    fn cond_20_a_set_travels_peer_to_peer_and_the_server_gets_no_score() {
        let cp = paths("p2pconductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Julkonsert");
        lib.setlist_mut(&sl).unwrap().items.push(SetItem::Score {
            score: "1:Ave".into(),
            start_page: None,
            note: String::new(),
        });
        save_store(&lib).unwrap();
        let mut st = ConductorState {
            name: "Hans".into(),
            server: "https://h.example".into(),
            api_key: "K".into(),
            choirs: vec![client::Choir {
                choir_id: "ch1".into(),
                name: "Kammarkören".into(),
                rehearsal_secret: None,
                code_step: None,
                local: false,
            }],
            ..Default::default()
        };
        let key = st.key().unwrap().public();
        let server = MetaOnly::default();
        let conductor = NodePeers::new(&cp.user.join("p2p"));
        let rep = publish_peers(&cp, &mut st, &sl, "ch1", &server, Some(&conductor)).unwrap();
        assert!(rep.uploaded);
        {
            let sent = server.sent.borrow();
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].method, "POST");
            assert!(sent[0]
                .url
                .ends_with(&format!("/v1/choirs/ch1/sets/{}/announce", rep.set_id)));
            assert!(sent[0].body.len() < 1000, "metadata only, no bundle");
        }

        let mp = paths("p2pmember");
        let mut ms = Memberships::default();
        ms.add(
            "https://h.example",
            client::Joined {
                choir_id: "ch1".into(),
                choir_name: "Kammarkören".into(),
                conductor_name: "Hans".into(),
                conductor_key: key,
                member_id: "m1".into(),
                name: "Anna".into(),
                part: "Alt".into(),
                device_key: "D".into(),
                conductor_keys: None,
            },
        );
        ms.save(&memberships_path(&mp)).unwrap();
        let member = NodePeers::new(&mp.user.join("p2p"));
        member.node.add_peer_addr(conductor.loopback());
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.imported, vec!["Julkonsert"], "{:?}", r.errors);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        // The member now serves it too.
        let sets = server.sets.borrow();
        assert_eq!(sets[0]["providers"].as_array().unwrap().len(), 2);
        assert_eq!(sets[0]["providers"][1], member.node.id().as_str());
        drop(sets);
        // Nothing new the second time; nobody to fetch from is reported.
        assert!(choir_sync_peers(&mp, &server, &member).imported.is_empty());
        let lonely = NodePeers::new(&mp.user.join("p2p-other"));
        let mp2 = paths("p2pmember2");
        ms.save(&memberships_path(&mp2)).unwrap();
        let conductor_id = conductor.node.id();
        drop(conductor);
        server.sets.borrow_mut()[0]["providers"] = serde_json::json!([conductor_id]);
        let r = choir_sync_peers(&mp2, &server, &lonely);
        assert!(r.imported.is_empty());
        assert!(
            r.errors[0].starts_with("Julkonsert: waiting for a device"),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn cond_22_a_corrected_score_marks_its_published_setlist() {
        let cp = paths("c22notes");
        std::fs::write(cp.user.join("Ave.musicxml"), b"<score-partwise/>").unwrap();
        std::fs::write(cp.user.join("Que.pdf"), b"%PDF-1.4 que").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Vår");
        for s in ["1:Ave", "1:Que", "1:Ave"] {
            lib.setlist_mut(&sl).unwrap().items.push(SetItem::Score {
                score: s.into(),
                start_page: None,
                note: String::new(),
            });
        }
        save_store(&lib).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        // Sent after the last change: nothing to send again.
        assert!(notes_changed_since(&cp, &lib, &sl, now + 5).is_empty());
        // Sent before: the score with notes counts once; a PDF-only score never.
        assert_eq!(
            notes_changed_since(&cp, &lib, &sl, now - 60),
            vec!["1:Ave".to_string()]
        );
        assert!(notes_changed_since(&cp, &lib, "no such list", 0).is_empty());
    }

    #[test]
    fn cond_21_a_conductors_rename_and_delete_reach_the_member() {
        let cp = paths("c21conductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Julkonsert");
        lib.setlist_mut(&sl).unwrap().items.push(SetItem::Score {
            score: "1:Ave".into(),
            start_page: None,
            note: String::new(),
        });
        save_store(&lib).unwrap();
        let mut st = ConductorState {
            name: "Hans".into(),
            server: "https://h.example".into(),
            api_key: "K".into(),
            choirs: vec![client::Choir {
                choir_id: "ch1".into(),
                name: "Kammarkören".into(),
                rehearsal_secret: None,
                code_step: None,
                local: false,
            }],
            ..Default::default()
        };
        let key = st.key().unwrap().public();
        let server = MetaOnly::default();
        let conductor = NodePeers::new(&cp.user.join("p2p"));
        publish_peers(&cp, &mut st, &sl, "ch1", &server, Some(&conductor)).unwrap();
        let mp = paths("c21member");
        let mut ms = Memberships::default();
        ms.add(
            "https://h.example",
            client::Joined {
                choir_id: "ch1".into(),
                choir_name: "Kammarkören".into(),
                conductor_name: "Hans".into(),
                conductor_key: key,
                member_id: "m1".into(),
                name: "Anna".into(),
                part: "Alt".into(),
                device_key: "D".into(),
                conductor_keys: None,
            },
        );
        ms.save(&memberships_path(&mp)).unwrap();
        let member = NodePeers::new(&mp.user.join("p2p"));
        member.node.add_peer_addr(conductor.loopback());
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.imported, vec!["Julkonsert"], "{:?}", r.errors);
        let mine = r.setlists[0].clone();
        let v1 = member.serving();
        assert_eq!(v1.len(), 1, "the member serves the set it got");

        // The conductor renames: only a signed change travels.
        let mut lib = store(&cp);
        lib.rename_setlist(&sl, "Julkonsert 2026");
        save_store(&lib).unwrap();
        let n = server.sent.borrow().len();
        let ren = cantor_choir::ChangeOp::Rename("Julkonsert 2026".into());
        assert!(change_published(&mut st, &sl, ren, "Julkonsert", &server).unwrap());
        assert!(server.sent.borrow()[n].body.len() < 1000, "metadata only");
        let r = choir_sync_peers(&mp, &server, &member);
        assert!(r.imported.is_empty(), "no bundle again: {:?}", r.imported);
        assert_eq!(r.renamed, vec!["Julkonsert → Julkonsert 2026"]);
        assert_eq!(store(&mp).setlist(&mine).unwrap().name, "Julkonsert 2026");

        // The member names it their own way; a new version under the same
        // name keeps it.
        let mut ml = store(&mp);
        ml.rename_setlist(&mine, "Min jul");
        save_store(&ml).unwrap();
        publish_peers(&cp, &mut st, &sl, "ch1", &server, Some(&conductor)).unwrap();
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.imported.len(), 1, "{:?}", r.errors);
        assert_eq!(store(&mp).setlist(&mine).unwrap().name, "Min jul");
        // The old version is let go; the new one is served.
        let v2 = member.serving();
        assert_eq!(v2.len(), 1);
        assert_ne!(v2, v1, "the replaced version left the member's store");

        // The conductor deletes it from the choir: the setlist goes, the
        // score stays in the member's library.
        assert!(change_published(
            &mut st,
            &sl,
            cantor_choir::ChangeOp::Delete,
            "Julkonsert 2026",
            &server
        )
        .unwrap());
        assert!(!st.published.contains_key(&sl));
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.removed, vec!["Min jul"], "{:?}", r.errors);
        let ml = store(&mp);
        assert!(ml.setlist(&mine).is_none());
        assert!(mp.user.join("Ave.pdf").exists(), "the score stays");
        // The deleted set's bundle leaves the member's device too.
        assert!(member.serving().is_empty(), "{:?}", member.serving());
        // Nothing more the next time; an unpublished setlist has no change.
        let r = choir_sync_peers(&mp, &server, &member);
        assert!(r.removed.is_empty() && r.renamed.is_empty() && r.imported.is_empty());
        assert!(
            !change_published(&mut st, &sl, cantor_choir::ChangeOp::Delete, "x", &server).unwrap()
        );
    }

    /// COND-20: a member whose fetch fails asks the server to wake the
    /// providers; once "woken" (reachable) the set arrives.
    struct Sleepy<'a> {
        me: NodePeers,
        wakes_up: &'a NodePeers,
        woken: std::cell::Cell<u32>,
    }
    impl PeerSets for Sleepy<'_> {
        fn fetch(&self, s: &client::SetInfo) -> Result<(Vec<u8>, String), String> {
            self.me.fetch(s)
        }
        fn share(&self, b: Vec<u8>) -> Result<(String, u64, String), String> {
            self.me.share(b)
        }
        fn me(&self) -> Option<String> {
            Some(self.me.node.id())
        }
        fn push(&self) -> Option<(String, String)> {
            Some(("fcm".into(), "tok".into()))
        }
        fn after_wake(&self, _: &client::SetInfo) {
            self.woken.set(self.woken.get() + 1);
            self.me.node.add_peer_addr(self.wakes_up.loopback());
        }
    }

    #[test]
    fn cond_20_a_member_wakes_a_sleeping_provider_by_push_and_gets_the_set() {
        let cp = paths("wakeconductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Luciakonsert");
        lib.setlist_mut(&sl).unwrap().items.push(SetItem::Score {
            score: "1:Ave".into(),
            start_page: None,
            note: String::new(),
        });
        save_store(&lib).unwrap();
        let mut st = ConductorState {
            name: "Hans".into(),
            server: "https://h.example".into(),
            api_key: "K".into(),
            choirs: vec![client::Choir {
                choir_id: "ch1".into(),
                name: "Kammarkören".into(),
                rehearsal_secret: None,
                code_step: None,
                local: false,
            }],
            ..Default::default()
        };
        let key = st.key().unwrap().public();
        let server = MetaOnly::default();
        let phone = NodePeers::new(&cp.user.join("p2p"));
        publish_peers(&cp, &mut st, &sl, "ch1", &server, Some(&phone)).unwrap();
        let mp = paths("wakemember");
        let mut ms = Memberships::default();
        ms.add(
            "https://h.example",
            client::Joined {
                choir_id: "ch1".into(),
                choir_name: "Kammarkören".into(),
                conductor_name: "Hans".into(),
                conductor_key: key,
                member_id: "m1".into(),
                name: "Anna".into(),
                part: "Alt".into(),
                device_key: "D".into(),
                conductor_keys: None,
            },
        );
        ms.save(&memberships_path(&mp)).unwrap();
        let member = Sleepy {
            me: NodePeers::new(&mp.user.join("p2p")),
            wakes_up: &phone,
            woken: std::cell::Cell::new(0),
        };
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.imported, vec!["Luciakonsert"], "{:?}", r.errors);
        assert_eq!(member.woken.get(), 1);
        let sent = server.sent.borrow();
        let urls: Vec<&str> = sent.iter().map(|r| r.url.as_str()).collect();
        let push = sent
            .iter()
            .find(|r| r.url.ends_with("/v1/choirs/ch1/push"))
            .unwrap();
        let b: serde_json::Value = serde_json::from_slice(&push.body).unwrap();
        assert_eq!(b["platform"], "fcm");
        assert_eq!(b["endpoint"], member.me.node.id().as_str());
        let want = sent.iter().find(|r| r.url.ends_with("/want")).unwrap();
        assert!(want.url.contains("/v1/choirs/ch1/sets/"), "{urls:?}");
        assert!(want.body.len() < 200, "ids only");
        // The member registered its device with the choir (who may be served).
        let ep = sent
            .iter()
            .find(|r| r.url.ends_with("/v1/choirs/ch1/endpoint"))
            .unwrap();
        let b: serde_json::Value = serde_json::from_slice(&ep.body).unwrap();
        assert_eq!(b["endpoint"], member.me.node.id().as_str());
    }

    /// DATA-04: a member device with this much free space.
    struct Tight {
        me: NodePeers,
        free: std::cell::Cell<Option<u64>>,
        fetched: std::cell::Cell<u32>,
    }
    impl PeerSets for Tight {
        fn fetch(&self, s: &client::SetInfo) -> Result<(Vec<u8>, String), String> {
            self.fetched.set(self.fetched.get() + 1);
            self.me.fetch(s)
        }
        fn share(&self, b: Vec<u8>) -> Result<(String, u64, String), String> {
            self.me.share(b)
        }
        fn me(&self) -> Option<String> {
            Some(self.me.node.id())
        }
        fn free_space(&self) -> Option<u64> {
            self.free.get()
        }
    }

    #[test]
    fn data_04_a_set_that_does_not_fit_is_not_fetched_and_says_why() {
        let cp = paths("roomconductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Luciakonsert");
        lib.setlist_mut(&sl).unwrap().items.push(SetItem::Score {
            score: "1:Ave".into(),
            start_page: None,
            note: String::new(),
        });
        save_store(&lib).unwrap();
        let mut st = ConductorState {
            name: "Hans".into(),
            server: "https://h.example".into(),
            api_key: "K".into(),
            choirs: vec![client::Choir {
                choir_id: "ch1".into(),
                name: "Kammarkören".into(),
                rehearsal_secret: None,
                code_step: None,
                local: false,
            }],
            ..Default::default()
        };
        let key = st.key().unwrap().public();
        let server = MetaOnly::default();
        let mac = NodePeers::new(&cp.user.join("p2p"));
        publish_peers(&cp, &mut st, &sl, "ch1", &server, Some(&mac)).unwrap();
        let mp = paths("roommember");
        let mut ms = Memberships::default();
        ms.add(
            "https://h.example",
            client::Joined {
                choir_id: "ch1".into(),
                choir_name: "Kammarkören".into(),
                conductor_name: "Hans".into(),
                conductor_key: key,
                member_id: "m1".into(),
                name: "Anna".into(),
                part: "Alt".into(),
                device_key: "D".into(),
                conductor_keys: None,
            },
        );
        ms.save(&memberships_path(&mp)).unwrap();
        let member = Tight {
            me: NodePeers::new(&mp.user.join("p2p")),
            free: std::cell::Cell::new(Some(50 * 1024 * 1024)),
            fetched: std::cell::Cell::new(0),
        };
        member.me.node.add_peer_addr(mac.loopback());
        let r = choir_sync_peers(&mp, &server, &member);
        assert!(r.imported.is_empty());
        assert_eq!(member.fetched.get(), 0, "nothing is fetched");
        assert!(
            r.errors
                .iter()
                .any(|e| e.starts_with("Luciakonsert: no-room:101:50")),
            "{:?}",
            r.errors
        );
        assert!(
            !server
                .sent
                .borrow()
                .iter()
                .any(|q| q.url.ends_with("/want")),
            "nobody is woken for a set that does not fit"
        );
        assert!(store(&mp).setlists().is_empty(), "nothing half-imported");
        // Once there is room, the next sync gets it.
        member.free.set(Some(1 << 40));
        let r = choir_sync_peers(&mp, &server, &member);
        assert_eq!(r.imported, vec!["Luciakonsert"], "{:?}", r.errors);
    }

    #[test]
    fn cond_19_the_library_sync_folder_and_choir_folders_are_kept_apart() {
        let p = paths("apart");
        let dropbox = p.user.join("Dropbox");
        let koren = dropbox.join("Kören");
        std::fs::create_dir_all(&koren).unwrap();
        let mut st = ConductorState {
            name: "Hans".into(),
            ..Default::default()
        };
        st.create_local_choir("Kammarkören", koren.to_str().unwrap())
            .unwrap();
        save_conductor(&st, &conductor_path(&p)).unwrap();
        // The library may not go into, onto or around the choir's folder.
        for lib in [&koren, &dropbox, &koren.join("Noter")] {
            assert_eq!(
                apart_from_choirs(&p, lib),
                Err("folder-overlap:choir:Kammarkören".into()),
                "{lib:?}"
            );
        }
        let own = p.user.join("OneDrive/Noter");
        assert_eq!(apart_from_choirs(&p, &own), Ok(()));
        // With the library syncing there, a choir folder may not go there.
        let bp = crate::folder::bookmark_path(&p.user);
        std::fs::create_dir_all(bp.parent().unwrap()).unwrap();
        std::fs::write(&bp, own.to_str().unwrap()).unwrap();
        assert_eq!(
            apart_from_library(&p, &own.join("Kör")),
            Err("folder-overlap:library".into())
        );
        assert_eq!(apart_from_library(&p, &koren), Ok(()));
        // A member's folder choir counts too.
        let mut ms = Memberships::default();
        ms.add_folder(
            cantor_choir::read_choir_card(&koren).unwrap(),
            koren.to_str().unwrap(),
            "Anna",
            "Alt",
        );
        ms.save(&memberships_path(&p)).unwrap();
        save_conductor(&ConductorState::default(), &conductor_path(&p)).unwrap();
        assert!(apart_from_choirs(&p, &koren).is_err());
    }

    #[test]
    fn cond_07_folder_only_publish_and_join_without_a_server() {
        let cp = paths("fconductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Julkonsert");
        {
            let s = lib.setlist_mut(&sl).unwrap();
            s.items.push(SetItem::Score {
                score: "1:Ave".into(),
                start_page: None,
                note: String::new(),
            });
            s.put_note(RehearsalNote {
                date: "2026-12-01".into(),
                title: "Genrep".into(),
                ..Default::default()
            });
        }
        save_store(&lib).unwrap();
        let shared = cp.user.join("Dropbox/Kören");
        let mut st = ConductorState {
            name: "Hans".into(),
            ..Default::default()
        };
        let c = st
            .create_local_choir("Kammarkören", shared.to_str().unwrap())
            .unwrap();
        let rep = publish_with(&cp, &mut st, &sl, &c.choir_id, &NoNet).unwrap();
        assert!(!rep.uploaded);
        assert!(rep.folder_file.unwrap().ends_with("Julkonsert.cantorset"));

        // The member: joins from the card, syncs, gets the notes.
        let mp = paths("fmember");
        let card = cantor_choir::read_choir_card(&shared).unwrap();
        assert_eq!(
            cantor_choir::fingerprint(&card.conductor_key),
            cantor_choir::fingerprint(&st.key().unwrap().public())
        );
        let mut ms = Memberships::default();
        ms.add_folder(card, shared.to_str().unwrap(), "Anna", "Alt 1");
        ms.save(&memberships_path(&mp)).unwrap();
        let r = choir_sync_with(&mp, &NoNet);
        assert_eq!(r.imported, vec!["Julkonsert".to_string()], "{:?}", r.errors);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let got = store(&mp);
        let s = got.setlist(&r.setlists[0]).unwrap();
        assert_eq!(s.origin.as_ref().unwrap().conductor_name, "Hans");
        assert_eq!(s.rehearsal[0].title, "Genrep");
        // Nothing new the second time; a new version comes through.
        assert!(choir_sync_with(&mp, &NoNet).imported.is_empty());
        publish_with(&cp, &mut st, &sl, &c.choir_id, &NoNet).unwrap();
        assert_eq!(choir_sync_with(&mp, &NoNet).imported.len(), 1);
        // A server choir is refused without a server.
        st.choirs.push(client::Choir {
            choir_id: "srv".into(),
            name: "S".into(),
            rehearsal_secret: None,
            code_step: None,
            local: false,
        });
        assert!(publish_with(&cp, &mut st, &sl, "srv", &NoNet)
            .unwrap_err()
            .contains("server"));
        assert_eq!(resolve_folder("/a/b"), Some(PathBuf::from("/a/b")));
        assert_eq!(folder_label(shared.to_str().unwrap()), "Kören");
        assert_eq!(resolve_folder("bookmark:%%%"), None);
        assert_eq!(expand_home("/a/b"), "/a/b");
        if let Ok(h) = std::env::var("HOME") {
            assert_eq!(expand_home("~/x"), format!("{}/x", h.trim_end_matches('/')));
        }
    }

    #[test]
    fn cond_06_publish_join_pull_revoke_end_to_end() {
        let (Ok(server), Ok(code)) = (
            std::env::var("CHOIRBIRD_E2E_SERVER"),
            std::env::var("CHOIRBIRD_E2E_CODE"),
        ) else {
            eprintln!("skipped: set CHOIRBIRD_E2E_SERVER and CHOIRBIRD_E2E_CODE");
            return;
        };
        // Conductor: library with one score in a setlist with notes.
        let cp = paths("conductor");
        std::fs::write(cp.user.join("Ave.pdf"), b"%PDF-1.4 ave verum").unwrap();
        let mut lib = store(&cp);
        let sl = lib.create_setlist("Vårkonsert");
        {
            let s = lib.setlist_mut(&sl).unwrap();
            s.items.push(SetItem::Score {
                score: "1:Ave".into(),
                start_page: None,
                note: "börja t. 5".into(),
            });
            s.instructions = "Konsert **18.00**".into();
            s.put_note(RehearsalNote {
                date: "2026-11-30".into(),
                title: "Uppsjungning".into(),
                text: "t. 12 mjukare".into(),
                parts: vec!["Alt 1".into()],
                ..Default::default()
            });
        }
        save_store(&lib).unwrap();
        let mut st = ConductorState::default();
        let key = st.key().unwrap().public();
        let c = Client::new(&server, &Http);
        let r = c.register(&code, "Hans", "hans@example.org", &key).unwrap();
        st.server = server.clone();
        st.api_key = r.key;
        st.name = "Hans".into();
        let choir = c.create_choir(&st.api_key, "Kammarkören").unwrap();
        let cid = choir.choir_id.clone();
        let secret = choir.rehearsal_secret.clone().unwrap();
        st.choirs.push(choir);
        let rep = publish_with(&cp, &mut st, &sl, &cid, &Http).unwrap();
        assert!(rep.version >= 1);
        let first_version = rep.version;
        // COND-20: a choir through ChoirBird is not written to a folder.
        assert!(rep.folder_file.is_none());

        // Member A joins with a password, member B with the rehearsal code.
        let inv = c
            .invite(
                &st.api_key,
                &cid,
                &client::NewInvite {
                    name: "Anna".into(),
                    part: "Alt 1".into(),
                    email: "anna@example.org".into(),
                    method: "password".into(),
                    password: Some("viola-lark-motet-42".into()),
                },
            )
            .unwrap();
        let link = client::parse_invite_link(&inv.link).unwrap();
        assert!(c
            .join(&link.invite, &link.token, "wrong-password", "iPad")
            .is_err());
        let ja = c
            .join(&link.invite, &link.token, "viola-lark-motet-42", "iPad")
            .unwrap();
        assert_eq!(ja.conductor_key, key);
        assert!(
            c.join(&link.invite, &link.token, "viola-lark-motet-42", "iPad")
                .is_err(),
            "an invite works once"
        );
        let mp = paths("member");
        let mut ms = Memberships::default();
        ms.add(&server, ja.clone());
        ms.save(&memberships_path(&mp)).unwrap();
        let got = choir_sync_with(&mp, &Http);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert_eq!(got.imported, vec!["Vårkonsert".to_string()]);
        let mlib = store(&mp);
        let msl = mlib.setlist(&got.setlists[0]).unwrap();
        assert_eq!(msl.origin.as_ref().unwrap().choir_name, "Kammarkören");
        assert_eq!(msl.rehearsal[0].title, "Uppsjungning");
        assert_eq!(msl.instructions, "Konsert **18.00**");
        assert_eq!(
            std::fs::read(mp.user.join("Ave.pdf")).unwrap(),
            b"%PDF-1.4 ave verum"
        );
        // Nothing new: nothing imported.
        assert!(choir_sync_with(&mp, &Http).imported.is_empty());

        // Version 2 replaces the set in place.
        let mut lib = store(&cp);
        lib.setlist_mut(&sl).unwrap().put_note(RehearsalNote {
            date: "2026-12-07".into(),
            title: "Genrep".into(),
            ..Default::default()
        });
        save_store(&lib).unwrap();
        assert_eq!(
            publish_with(&cp, &mut st, &sl, &cid, &Http)
                .unwrap()
                .version,
            first_version + 1
        );
        let got2 = choir_sync_with(&mp, &Http);
        assert_eq!(got2.setlists, got.setlists, "same setlist, new version");
        assert_eq!(store(&mp).setlists().len(), 1);
        assert_eq!(
            store(&mp)
                .setlist(&got.setlists[0])
                .unwrap()
                .rehearsal
                .len(),
            2
        );

        // Member B: the rehearsal code.
        let inv_b = c
            .invite(
                &st.api_key,
                &cid,
                &client::NewInvite {
                    name: "Bo".into(),
                    part: "Bas 2".into(),
                    email: "bo@example.org".into(),
                    method: "code".into(),
                    password: None,
                },
            )
            .unwrap();
        // Member B types the invitation code instead of opening the link.
        assert_eq!(inv_b.code.len(), 9, "{}", inv_b.code);
        let code_now = cantor_choir::totp::rehearsal_code(&secret, now()).unwrap();
        std::env::set_var("CHOIRBIRD_SERVER", &server);
        let typed = inv_b.code.to_lowercase().replace('-', " ");
        assert_eq!(
            join_with("abc", &code_now, "Pixel", &Http)
                .unwrap_err()
                .status,
            400
        );
        let (srv_b, jb) = join_with(&typed, &code_now, "Pixel", &Http).unwrap();
        assert_eq!(srv_b, server);
        assert_eq!(jb.part, "Bas 2");

        // A member cannot publish; revoking Anna stops her pulls.
        assert_eq!(
            c.publish(&ja.device_key, &cid, "x", "x", 1, vec![1])
                .unwrap_err()
                .status,
            403
        );
        let roster = c.roster(&st.api_key, &cid).unwrap();
        assert_eq!(roster.members.len(), 2);
        c.revoke(&st.api_key, &cid, &ja.member_id).unwrap();
        let after = choir_sync_with(&mp, &Http);
        assert!(
            after.errors.iter().any(|e| e.contains("removed")),
            "{:?}",
            after.errors
        );
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn cond_07_pasted_folder_paths_lose_their_quotes() {
        for (typed, want) in [
            (
                "'/Users/x/My Drive/ChoirBird/'",
                "/Users/x/My Drive/ChoirBird/",
            ),
            (
                "/Users/x/My Drive/ChoirBird/Sune'",
                "/Users/x/My Drive/ChoirBird/Sune",
            ),
            ("  \"/Users/x/Dropbox/Kör\"  ", "/Users/x/Dropbox/Kör"),
            ("\u{2018}/a b/c\u{2019}", "/a b/c"),
            ("/plain", "/plain"),
        ] {
            assert_eq!(expand_home(typed), want, "{typed}");
        }
        let h = std::env::var("HOME").unwrap();
        assert_eq!(
            expand_home("'~/Drive'"),
            format!("{}/Drive", h.trim_end_matches('/'))
        );
    }

    #[test]
    fn cond_05_opened_invite_link_waits_for_the_ui_once() {
        let p = PendingLink::default();
        let url = "choirbird://join?server=https%3A%2F%2Fch.example.workers.dev&invite=inv_1&token=tok-123";
        assert_eq!(offer_link(&p, url).as_deref(), Some(url));
        let l = client::parse_invite_link(url).unwrap();
        assert_eq!(l.server, "https://ch.example.workers.dev");
        assert_eq!((l.invite.as_str(), l.token.as_str()), ("inv_1", "tok-123"));
        // Taken once.
        assert_eq!(p.0.lock().unwrap().take().as_deref(), Some(url));
        assert!(p.0.lock().unwrap().is_none());
        // Other URLs and bad invites are not kept.
        for bad in [
            "choirbird://other?x=1",
            "choirbird://join?server=http%3A%2F%2Fevil.example&invite=i&token=t",
            "https://ch.example.workers.dev/j/inv_1#tok",
        ] {
            assert!(offer_link(&p, bad).is_none(), "{bad}");
        }
        assert!(p.0.lock().unwrap().is_none());
    }

    #[test]
    fn cond_11_opened_qr_pass_waits_for_the_ui() {
        let p = PendingLink::default();
        let url = "choirbird://pass?server=https%3A%2F%2Fch.example.workers.dev&pass=v1.ch1.1800000000.c2ln";
        assert_eq!(offer_link(&p, url).as_deref(), Some(url));
        assert_eq!(p.0.lock().unwrap().take().as_deref(), Some(url));
        for bad in [
            "choirbird://pass?server=http%3A%2F%2Fevil.example&pass=v1.a.1.b",
            "choirbird://pass?server=https%3A%2F%2Fch.example&pass=nope",
        ] {
            assert!(offer_link(&p, bad).is_none(), "{bad}");
        }
    }
}
