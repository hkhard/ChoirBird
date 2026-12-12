//! COND-19: settings shared between the conductor's computers through the
//! library sync folder (crates/sync/src/settings.rs).

mod common;

use cantor_sync::settings::SettingsStore;
use common::temp_dir;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn vals(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

#[test]
fn cond_19_a_setting_changed_on_one_computer_reaches_the_other() {
    let shared = temp_dir("shared");
    let mac = SettingsStore::new(&temp_dir("mac"), "dev-mac").unwrap();
    let pc = SettingsStore::new(&temp_dir("pc"), "dev-pc").unwrap();
    assert_eq!(
        mac.set(1_000, &vals(&[("conductor.code_step", json!(60))]))
            .unwrap(),
        1
    );
    mac.exchange(&shared).unwrap();
    let ex = pc.exchange(&shared).unwrap();
    assert_eq!(ex.changed, vec!["conductor.code_step"]);
    assert_eq!(pc.values().unwrap()["conductor.code_step"], json!(60));
    // Setting the same value again is no change.
    assert_eq!(
        mac.set(2_000, &vals(&[("conductor.code_step", json!(60))]))
            .unwrap(),
        0
    );
}

#[test]
fn cond_19_the_later_change_wins_on_both_computers_whatever_the_order() {
    let shared = temp_dir("shared");
    let mac = SettingsStore::new(&temp_dir("mac"), "dev-mac").unwrap();
    let pc = SettingsStore::new(&temp_dir("pc"), "dev-pc").unwrap();
    mac.set(
        1_000,
        &vals(&[
            ("conductor.code_step", json!(60)),
            ("conductor.qr_join", json!(true)),
        ]),
    )
    .unwrap();
    pc.set(2_000, &vals(&[("conductor.code_step", json!(180))]))
        .unwrap();
    pc.exchange(&shared).unwrap();
    mac.exchange(&shared).unwrap();
    pc.exchange(&shared).unwrap();
    for s in [&mac, &pc] {
        let v = s.values().unwrap();
        assert_eq!(v["conductor.code_step"], json!(180));
        assert_eq!(v["conductor.qr_join"], json!(true));
    }
    // An edit made after a sync wins even with a slow wall clock.
    mac.set(500, &vals(&[("conductor.code_step", json!(30))]))
        .unwrap();
    mac.exchange(&shared).unwrap();
    pc.exchange(&shared).unwrap();
    assert_eq!(pc.values().unwrap()["conductor.code_step"], json!(30));
}

#[test]
fn cond_19_a_published_set_removed_on_one_computer_is_removed_on_the_other() {
    let shared = temp_dir("shared");
    let mac = SettingsStore::new(&temp_dir("mac"), "dev-mac").unwrap();
    let pc = SettingsStore::new(&temp_dir("pc"), "dev-pc").unwrap();
    let p = json!({"choir_id":"ch1","set_id":"s1","version":1_765_000_000_000u64});
    mac.set(1_000, &vals(&[("published.jul", p.clone())]))
        .unwrap();
    mac.exchange(&shared).unwrap();
    pc.exchange(&shared).unwrap();
    assert_eq!(pc.values().unwrap()["published.jul"], p);
    pc.set(3_000, &vals(&[("published.jul", Value::Null)]))
        .unwrap();
    pc.exchange(&shared).unwrap();
    let ex = mac.exchange(&shared).unwrap();
    assert_eq!(ex.changed, vec!["published.jul"]);
    assert!(!mac.values().unwrap().contains_key("published.jul"));
}

#[test]
fn cond_19_shared_settings_never_hold_a_secret() {
    let shared = temp_dir("shared");
    let mac = SettingsStore::new(&temp_dir("mac"), "dev-mac").unwrap();
    assert!(mac
        .set(
            1_000,
            &vals(&[("conductor.x", json!({"signing_seed": "abc"}))])
        )
        .is_err());
    // Nor are they taken from a snapshot someone wrote by hand.
    let dir = shared.join("cantor-sync/settings");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("dev-evil.json"),
        json!({"v":1,"device":"dev-evil","records":{
            "conductor.x":{"value":{"api_key":"k"},"ms":9,"c":0,"device":"dev-evil"},
            "conductor.qr_join":{"value":false,"ms":9,"c":0,"device":"dev-evil"}}})
        .to_string(),
    )
    .unwrap();
    mac.exchange(&shared).unwrap();
    let v = mac.values().unwrap();
    assert!(!v.contains_key("conductor.x"));
    assert_eq!(v["conductor.qr_join"], json!(false));
}

#[test]
fn cond_19_the_settings_database_itself_never_syncs() {
    // It lives in .conductor/, which the library sync keeps local.
    let shared = temp_dir("shared");
    let lib = temp_dir("lib");
    let s = SettingsStore::new(&lib, "dev-mac").unwrap();
    s.set(1_000, &vals(&[("conductor.code_step", json!(60))]))
        .unwrap();
    assert!(lib.join(".conductor/settings.redb").is_file());
    cantor_sync::SyncFolder::open(&shared, "dev-mac")
        .unwrap()
        .sync(&lib)
        .unwrap();
    let log = std::fs::read_to_string(shared.join("cantor-sync/devices/dev-mac.jsonl"))
        .unwrap_or_default();
    assert!(!log.contains("settings.redb"));
}
