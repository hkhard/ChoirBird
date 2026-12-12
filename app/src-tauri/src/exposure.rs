//! COND-19: repair after the library folder sync copied what belongs to one
//! computer into the shared folder (found 2026-12-12): the conductor's
//! `conductor.json` (rehearsal secrets), an old copy with the signing seed,
//! the peer-to-peer key. The sync no longer does that (`cantor_sync`); this
//! replaces what leaked, once per computer:
//!
//! * the peer-to-peer key: deleted before the node starts, so it makes a
//!   new one;
//! * the signing key of a signed-in ConductorBird: a new key, swapped at the
//!   clearinghouse (members trust exactly the keys it lists);
//! * every server choir's rehearsal secret: a new one (joined members stay).
//!
//! Folder choirs trust the key on their card, which cannot be swapped
//! remotely: they are named in the report so the conductor can decide.
//! State: `<library>/.conductor/exposure.json` (never synced).

use crate::choir::{conductor_path, load_conductor, save_conductor};
use crate::Paths;
use cantor_choir::client::{Client, Transport};
use cantor_choir::sign::ConductorKey;
use cantor_sync::SyncFolder;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exposure {
    /// Library paths that reached a shared folder.
    pub paths: Vec<String>,
    /// The peer-to-peer key was replaced.
    pub p2p_reset: bool,
    /// This computer's signing key was replaced at the clearinghouse.
    pub key_replaced: bool,
    /// Server choirs whose rehearsal secret was replaced.
    pub choirs_done: Vec<String>,
    /// Folder choirs whose card key had been on this computer (not
    /// replaceable from here).
    pub folder_choirs: Vec<String>,
    /// The network part is still to do (offline, not signed in yet ...).
    pub pending: bool,
    /// The report was shown.
    pub shown: bool,
}

fn path(paths: &Paths) -> PathBuf {
    paths.user.join(".conductor").join("exposure.json")
}

pub fn load(paths: &Paths) -> Exposure {
    std::fs::read(path(paths))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(paths: &Paths, e: &Exposure) -> Result<(), String> {
    let p = path(paths);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(e).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// At start, before the peer-to-peer node and any sync: note what leaked
/// and replace the peer-to-peer key (local, no network).
pub fn detect(paths: &Paths) {
    let found = SyncFolder::exposed(&paths.user);
    let mut e = load(paths);
    let new: Vec<String> = found.into_iter().filter(|p| !e.paths.contains(p)).collect();
    if new.is_empty() {
        return;
    }
    e.paths.extend(new);
    e.paths.sort();
    e.pending = true;
    e.shown = false;
    if e.paths.iter().any(|p| p.starts_with("p2p/")) && !e.p2p_reset {
        let key = paths.user.join("p2p").join("p2p.key");
        if !key.exists() || std::fs::remove_file(&key).is_ok() {
            e.p2p_reset = true;
        }
    }
    if let Err(err) = save(paths, &e) {
        log::warn!("exposure: {err}");
    }
}

/// The network part: a new signing key and new rehearsal secrets. Safe to
/// call again after a failure (what was done is remembered). Returns the
/// report once everything is done.
pub fn repair<T: Transport>(paths: &Paths, t: &T) -> Result<Option<Exposure>, String> {
    let mut e = load(paths);
    if !e.pending {
        return Ok(None);
    }
    if e.paths.iter().any(|p| p.starts_with(".conductor/")) {
        let p = conductor_path(paths);
        let mut st = load_conductor(&p);
        e.folder_choirs = st
            .choirs
            .iter()
            .filter(|c| c.local)
            .map(|c| c.name.clone())
            .collect();
        if st.registered() {
            let client = Client::new(&st.server, t);
            if !e.key_replaced {
                let device = if st.device_id.is_empty() {
                    st.conductor_id.clone()
                } else {
                    st.device_id.clone()
                };
                let new = ConductorKey::generate()?;
                client
                    .rotate_device_key(&st.api_key, &new.public(), &new.sign_rotation(&device))
                    .map_err(|e| e.to_string())?;
                // Folder choirs keep signing with the key on their card.
                if st.choirs.iter().any(|c| c.local) && st.folder_seed.is_empty() {
                    st.folder_seed = st.signing_seed.clone();
                }
                st.signing_seed = new.seed();
                save_conductor(&st, &p)?;
                e.key_replaced = true;
                save(paths, &e)?;
            }
            let todo: Vec<String> = st
                .choirs
                .iter()
                .filter(|c| !c.local && !e.choirs_done.contains(&c.choir_id))
                .map(|c| c.choir_id.clone())
                .collect();
            for id in todo {
                let secret = client
                    .new_rehearsal_secret(&st.api_key, &id)
                    .map_err(|e| e.to_string())?;
                if let Some(c) = st.choirs.iter_mut().find(|c| c.choir_id == id) {
                    c.rehearsal_secret = Some(secret);
                }
                save_conductor(&st, &p)?;
                e.choirs_done.push(id);
                save(paths, &e)?;
            }
        } else if st.choirs.iter().any(|c| !c.local) {
            // Signed out with server choirs listed: wait for the next
            // sign-in (which makes a new key anyway) to replace the secrets.
            save(paths, &e)?;
            return Ok(None);
        }
    }
    e.pending = false;
    save(paths, &e)?;
    Ok(Some(e))
}

/// COND-19: the report, once, for the UI (`None` while the repair is still
/// running or when nothing leaked).
#[tauri::command]
pub fn exposure_take(paths: tauri::State<'_, Paths>) -> Option<Exposure> {
    let mut e = load(&paths);
    if e.paths.is_empty() || e.pending || e.shown {
        return None;
    }
    e.shown = true;
    let _ = save(&paths, &e);
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantor_choir::client::{Request, Response};
    use std::cell::RefCell;

    fn paths(name: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("cantor-exposure-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Paths {
            scores: d.join("bundled"),
            user: d,
            soundfont: PathBuf::new(),
        }
    }

    /// state.json as an older version left it after syncing these paths.
    fn leaked(p: &Paths, rels: &[&str]) {
        let regs: Vec<serde_json::Value> = rels
            .iter()
            .map(|r| serde_json::json!([["file", r], "0".repeat(64)]))
            .collect();
        let st = serde_json::json!({"version":1,"device":"dev-a","regs":regs});
        std::fs::create_dir_all(p.user.join(".sync")).unwrap();
        std::fs::write(p.user.join(".sync/state.json"), st.to_string()).unwrap();
    }

    struct Server(RefCell<Vec<(String, String)>>);
    impl Transport for Server {
        fn send(&self, r: Request) -> Result<Response, String> {
            let body = String::from_utf8(r.body.clone()).unwrap_or_default();
            self.0.borrow_mut().push((r.url.clone(), body));
            let out: &[u8] = if r.url.ends_with("/v1/devices/key") {
                br#"{"keys":["new"]}"#
            } else if r.url.ends_with("/rehearsal-secret") {
                br#"{"choir_id":"x","rehearsal_secret":"NEWSECRETNEWSECRET"}"#
            } else {
                return Err(format!("unexpected {}", r.url));
            };
            Ok(Response {
                status: 200,
                body: out.to_vec(),
            })
        }
    }

    fn signed_in(p: &Paths) -> String {
        let cp = conductor_path(p);
        let mut st = load_conductor(&cp);
        st.server = "https://h.example".into();
        st.api_key = "APIKEY".into();
        st.device_id = "d1".into();
        st.conductor_id = "c1".into();
        let old = st.key().unwrap().seed();
        st.choirs.push(cantor_choir::client::Choir {
            choir_id: "srv1".into(),
            name: "Kammarkören".into(),
            rehearsal_secret: Some("OLDSECRET".into()),
            code_step: None,
            local: false,
        });
        save_conductor(&st, &cp).unwrap();
        old
    }

    #[test]
    fn cond_19_a_leaked_p2p_key_is_replaced_before_the_node_starts() {
        let p = paths("p2p");
        std::fs::create_dir_all(p.user.join("p2p")).unwrap();
        std::fs::write(p.user.join("p2p/p2p.key"), b"leaked").unwrap();
        leaked(&p, &["p2p/p2p.key"]);
        detect(&p);
        assert!(!p.user.join("p2p/p2p.key").exists());
        let e = load(&p);
        assert!(e.p2p_reset && e.pending);
        // Nothing for the network: done at once, reported once.
        assert_eq!(
            repair(&p, &Server(Default::default()))
                .unwrap()
                .unwrap()
                .paths,
            vec!["p2p/p2p.key"]
        );
        // Running again (state.json still lists it until the next sync)
        // does not delete the new key.
        std::fs::write(p.user.join("p2p/p2p.key"), b"new").unwrap();
        detect(&p);
        assert!(p.user.join("p2p/p2p.key").exists());
    }

    #[test]
    fn cond_19_a_leaked_conductor_file_gets_a_new_signing_key_and_rehearsal_secrets() {
        let p = paths("conductor");
        let old_seed = signed_in(&p);
        leaked(
            &p,
            &[
                ".conductor/conductor.json",
                ".conductor/conductor.json.before-keychain",
            ],
        );
        detect(&p);
        let srv = Server(Default::default());
        let e = repair(&p, &srv).unwrap().unwrap();
        assert!(e.key_replaced && !e.pending);
        assert_eq!(e.choirs_done, vec!["srv1"]);
        let st = load_conductor(&conductor_path(&p));
        assert_ne!(st.signing_seed, old_seed);
        assert_eq!(
            st.choirs[0].rehearsal_secret.as_deref(),
            Some("NEWSECRETNEWSECRET")
        );
        // The swap carried the new key with its proof for this device.
        let calls = srv.0.borrow();
        let (_, body) = calls
            .iter()
            .find(|(u, _)| u.ends_with("/v1/devices/key"))
            .unwrap();
        let b: serde_json::Value = serde_json::from_str(body).unwrap();
        let new = ConductorKey::from_seed(&st.signing_seed).unwrap();
        assert_eq!(b["public_key"], new.public());
        assert_eq!(b["signature"], new.sign_rotation("d1"));
        drop(calls);
        // Done once: a second start does nothing more.
        detect(&p);
        assert_eq!(repair(&p, &srv).unwrap(), None);
    }

    #[test]
    fn cond_19_an_offline_repair_resumes_where_it_stopped() {
        let p = paths("offline");
        signed_in(&p);
        leaked(&p, &[".conductor/conductor.json"]);
        detect(&p);
        struct Down;
        impl Transport for Down {
            fn send(&self, _: Request) -> Result<Response, String> {
                Err("offline".into())
            }
        }
        assert!(repair(&p, &Down).is_err());
        assert!(load(&p).pending);
        let e = repair(&p, &Server(Default::default())).unwrap().unwrap();
        assert!(e.key_replaced && e.choirs_done == vec!["srv1"]);
    }

    #[test]
    fn cond_19_folder_choirs_are_named_for_the_conductor() {
        let p = paths("folder");
        let cp = conductor_path(&p);
        let mut st = load_conductor(&cp);
        st.name = "Hans".into();
        let folder = p.user.join("shared");
        std::fs::create_dir_all(&folder).unwrap();
        st.create_local_choir("Kören", folder.to_str().unwrap())
            .unwrap();
        save_conductor(&st, &cp).unwrap();
        leaked(&p, &[".conductor/conductor.json"]);
        detect(&p);
        let e = repair(&p, &Server(Default::default())).unwrap().unwrap();
        assert_eq!(e.folder_choirs, vec!["Kören"]);
        assert!(!e.key_replaced);
    }
}
