//! COND-19: ConductorBird's shared settings between the conductor's
//! computers (`cantor_sync::settings`). What is shared:
//!
//! * `conductor.code_step`, `conductor.qr_join`, `conductor.on_delete`;
//! * `published.<setlist id>`: which choir and version a setlist was
//!   published as, so a publish from another computer counts as newer.
//!
//! What stays on each computer: the note editor's keys (`keymap`, keyboards
//! differ), folder choirs' folder paths, the device id and every secret.
//! Server choirs and their rehearsal secrets come from the clearinghouse.

use crate::choir::{conductor_path, load_conductor, save_conductor};
use cantor_choir::{ConductorState, PublishedSet};
use cantor_sync::settings::SettingsStore;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const CODE_STEP: &str = "conductor.code_step";
const QR_JOIN: &str = "conductor.qr_join";
const ON_DELETE: &str = "conductor.on_delete";
const PUBLISHED: &str = "published.";

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The shared values of `st`.
fn values(st: &ConductorState) -> BTreeMap<String, Value> {
    let mut v = BTreeMap::new();
    v.insert(CODE_STEP.to_string(), json!(st.settings.code_step));
    v.insert(QR_JOIN.to_string(), json!(st.settings.qr_join));
    v.insert(ON_DELETE.to_string(), json!(st.settings.on_delete));
    for (id, p) in &st.published {
        v.insert(format!("{PUBLISHED}{id}"), json!(p));
    }
    v
}

/// Put the shared values into `st`. Returns whether anything changed.
fn apply(st: &mut ConductorState, vals: &BTreeMap<String, Value>) -> bool {
    let before = st.clone();
    if let Some(s) = vals.get(CODE_STEP).and_then(Value::as_u64) {
        if cantor_choir::totp::STEPS.contains(&s) {
            st.settings.code_step = s;
        }
    }
    if let Some(b) = vals.get(QR_JOIN).and_then(Value::as_bool) {
        st.settings.qr_join = b;
    }
    if let Some(d) = vals.get(ON_DELETE).and_then(Value::as_str) {
        if ["ask", "remove", "keep"].contains(&d) {
            st.settings.on_delete = d.to_string();
        }
    }
    let published: BTreeMap<String, PublishedSet> = vals
        .iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(PUBLISHED)?;
            Some((id.to_string(), serde_json::from_value(v.clone()).ok()?))
        })
        .collect();
    st.published = published;
    *st != before
}

/// After `conductor.json` changed from `old` to `new`: stamp the shared
/// values this computer changed (only those, so a fresh install's defaults
/// never override another computer's settings). Without a device id yet
/// nothing is recorded; the first exchange adds what is missing.
pub fn record(library: &Path, old: &ConductorState, new: &ConductorState) -> Result<(), String> {
    let (a, b) = (values(old), values(new));
    let changed: BTreeMap<String, Value> = a
        .keys()
        .chain(b.keys())
        .filter(|k| a.get(*k) != b.get(*k))
        .map(|k| (k.clone(), b.get(k).cloned().unwrap_or(Value::Null)))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let Some(dev) = crate::device_id_at(library, false) else {
        return Ok(());
    };
    SettingsStore::new(library, &dev)?.set(now_ms(), &changed)?;
    Ok(())
}

/// With the library sync folder: take the newer settings of the other
/// computers into `conductor.json` and offer this computer's. Returns the
/// changed keys.
pub fn exchange(library: &Path, shared: &Path, device: &str) -> Result<Vec<String>, String> {
    let paths = crate::Paths {
        user: library.to_path_buf(),
        scores: library.to_path_buf(),
        soundfont: library.to_path_buf(),
    };
    let p = conductor_path(&paths);
    if !p.is_file() {
        return Ok(Vec::new());
    }
    let mut st = load_conductor(&p);
    let store = SettingsStore::new(library, device)?;
    let ex = store.exchange(shared)?;
    // Values no computer has recorded yet (from before COND-19 sharing, or
    // a first sync) join now, after the others' were read.
    let known = store.records()?;
    let missing: BTreeMap<String, Value> = values(&st)
        .into_iter()
        .filter(|(k, _)| !known.contains_key(k))
        .collect();
    if store.set(now_ms(), &missing)? > 0 {
        store.exchange(shared)?;
    }
    if apply(&mut st, &store.values()?) {
        save_conductor(&st, &p)?;
    }
    Ok(ex.changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(name: &str, dev: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cantor-shared-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".sync")).unwrap();
        std::fs::write(d.join(".sync/device-id"), dev).unwrap();
        d
    }

    fn state(l: &Path) -> ConductorState {
        load_conductor(&l.join(".conductor/conductor.json"))
    }

    fn save(l: &Path, st: &ConductorState) {
        save_conductor(st, &l.join(".conductor/conductor.json")).unwrap();
    }

    #[test]
    fn cond_19_settings_and_published_sets_reach_the_other_computer_but_not_the_keymap() {
        let shared =
            std::env::temp_dir().join(format!("cantor-shared-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&shared);
        let (mac, pc) = (lib("mac", "dev-mac"), lib("pc", "dev-pc"));
        let mut a = state(&mac);
        a.settings.code_step = 180;
        a.settings.qr_join = false;
        a.settings.keymap = "dorico".into();
        a.published.insert(
            "jul".into(),
            PublishedSet {
                choir_id: "ch1".into(),
                set_id: "s1".into(),
                version: 7,
            },
        );
        save(&mac, &a);
        let mut b = state(&pc);
        b.signing_seed = "PC's own".into();
        b.device_id = "d-pc".into();
        save(&pc, &b);
        exchange(&mac, &shared, "dev-mac").unwrap();
        let changed = exchange(&pc, &shared, "dev-pc").unwrap();
        assert!(changed.contains(&"conductor.code_step".to_string()));
        let b = state(&pc);
        assert_eq!(b.settings.code_step, 180);
        assert!(!b.settings.qr_join);
        assert_eq!(b.published["jul"].version, 7);
        // Per computer: the keymap, the device and its secrets.
        assert_eq!(b.settings.keymap, "musescore");
        assert_eq!(b.device_id, "d-pc");
        assert_eq!(b.signing_seed, "PC's own");
        // Nothing secret reached the shared folder.
        let snap =
            std::fs::read_to_string(shared.join("cantor-sync/settings/dev-pc.json")).unwrap();
        assert!(
            !snap.contains("PC's own")
                && !snap.contains("signing_seed")
                && !snap.contains("dorico")
        );
    }

    #[test]
    fn cond_19_a_change_saved_later_on_one_computer_wins_on_the_other() {
        let shared =
            std::env::temp_dir().join(format!("cantor-shared-folder2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&shared);
        let (mac, pc) = (lib("mac2", "dev-mac"), lib("pc2", "dev-pc"));
        save(&mac, &state(&mac));
        save(&pc, &state(&pc));
        exchange(&mac, &shared, "dev-mac").unwrap();
        exchange(&pc, &shared, "dev-pc").unwrap();
        // The PC changes the interval (save records it), then syncs.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut b = state(&pc);
        b.settings.code_step = 60;
        save(&pc, &b);
        exchange(&pc, &shared, "dev-pc").unwrap();
        exchange(&mac, &shared, "dev-mac").unwrap();
        assert_eq!(state(&mac).settings.code_step, 60);
        // Unpublished on the Mac: gone on the PC.
        let mut a = state(&mac);
        a.published.insert("x".into(), PublishedSet::default());
        save(&mac, &a);
        exchange(&mac, &shared, "dev-mac").unwrap();
        exchange(&pc, &shared, "dev-pc").unwrap();
        assert!(state(&pc).published.contains_key("x"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let mut a = state(&mac);
        a.published.remove("x");
        save(&mac, &a);
        exchange(&mac, &shared, "dev-mac").unwrap();
        exchange(&pc, &shared, "dev-pc").unwrap();
        assert!(!state(&pc).published.contains_key("x"));
    }
}
