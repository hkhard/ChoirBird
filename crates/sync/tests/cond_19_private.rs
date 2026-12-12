//! COND-19: the library folder carries the library, never what belongs to
//! one computer. Found 2026-12-12: `.conductor/conductor.json` (settings,
//! choirs, rehearsal secrets), an old copy holding the signing seed, and
//! `p2p/p2p.key` had been copied into the shared folder.
//!
//! Rule: a top-level entry starting with `.` is private to the computer
//! (except `.originals` and `.forscore`, which are library content), and so
//! are `p2p/`, key and database files anywhere, and any JSON file that holds
//! a secret field. Private paths are not sent, records of them from other
//! devices are ignored, and records this device sent before are removed
//! from its log together with their blobs.

mod common;

use common::*;
use std::path::Path;

const SECRET_SEED: &str = "s33d-THAT-MUST-NEVER-LEAVE-THIS-COMPUTER-0123456";

fn private_files(d: &Device) {
    d.add_file(
        ".conductor/conductor.json",
        format!(r#"{{"api_key":"","signing_seed":"{SECRET_SEED}","settings":{{"code_step":60}}}}"#)
            .as_bytes(),
    );
    d.add_file(
        ".conductor/conductor.json.before-keychain",
        format!(r#"{{"signing_seed":"{SECRET_SEED}"}}"#).as_bytes(),
    );
    d.add_file(
        ".choir/memberships.json",
        format!(r#"[{{"device_key":"{SECRET_SEED}"}}]"#).as_bytes(),
    );
    d.add_file("p2p/p2p.key", SECRET_SEED.as_bytes());
    d.add_file("p2p/blobs/blobs.db", b"live database");
    d.add_file(".conductor/settings.redb", b"redb file");
    d.add_file(".perf.log", b"timings");
}

fn library_files(d: &Device) {
    d.add_file("Olaf.pdf", b"%PDF-1.7 Olaf");
    d.add_file("Members/p1.json", br#"{"id":"p1","name":"Anna"}"#);
    d.add_file(".originals/Olaf.mxl", b"PK original");
    d.add_file(".forscore/Olaf.4sc", b"forscore original");
}

/// Every byte in the shared folder: log lines and blobs.
fn shared_bytes(shared: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    fn walk(d: &Path, out: &mut Vec<u8>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.extend(std::fs::read(&p).unwrap());
                out.push(b'\n');
            }
        }
    }
    walk(shared, &mut out);
    out
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn cond_19_private_files_never_reach_the_shared_folder() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    private_files(&a);
    library_files(&a);
    a.sync();
    let all = shared_bytes(&shared);
    for leak in [
        SECRET_SEED,
        ".conductor",
        ".choir",
        "p2p",
        "blobs.db",
        "settings.redb",
        ".perf.log",
        "live database",
    ] {
        assert!(!contains(&all, leak), "{leak} reached the shared folder");
    }
    let b = Device::new(&shared, "B", 2_000);
    b.sync();
    for f in [
        "Olaf.pdf",
        "Members/p1.json",
        ".originals/Olaf.mxl",
        ".forscore/Olaf.4sc",
    ] {
        assert!(b.has_file(f), "{f} did not sync");
    }
    for f in [
        ".conductor/conductor.json",
        ".choir/memberships.json",
        "p2p/p2p.key",
        ".perf.log",
    ] {
        assert!(!b.has_file(f), "{f} synced");
    }
}

#[test]
fn cond_19_a_json_file_with_a_secret_field_is_withheld() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    a.add_file(
        "notes/export.json",
        format!(r#"{{"x":{{"rehearsal_secret":"{SECRET_SEED}"}}}}"#).as_bytes(),
    );
    a.add_file("notes/fine.json", br#"{"title":"no secrets here"}"#);
    a.sync();
    let all = shared_bytes(&shared);
    assert!(!contains(&all, SECRET_SEED));
    assert!(!contains(&all, "notes/export.json"));
    assert!(contains(&all, "notes/fine.json"));
    // Still on this computer.
    assert!(a.has_file("notes/export.json"));
}

/// A log line as an older ChoirBird wrote it.
fn old_line(t: u64, dev: &str, rel: &str, hash: Option<&str>) -> String {
    let value = hash.map_or("null".to_string(), |h| format!("\"{h}\""));
    format!(
        r#"{{"t":{t},"c":0,"d":"{dev}","op":{{"kind":"set","key":["file","{rel}"],"value":{value}}}}}"#
    ) + "\n"
}

fn sha_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn cond_19_private_records_from_an_older_app_are_ignored() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    private_files(&a);
    let mine = std::fs::read(a.lib.join(".conductor/conductor.json")).unwrap();
    a.sync();
    // B runs an old version: it sent its own conductor.json, then a delete
    // of the p2p key.
    let theirs = br#"{"device_id":"B's device","api_key":"B"}"#;
    let h = sha_hex(theirs);
    std::fs::write(shared.join("cantor-sync/blobs").join(&h), theirs).unwrap();
    let log = old_line(5_000, "B", ".conductor/conductor.json", Some(&h))
        + &old_line(5_001, "B", "p2p/p2p.key", None);
    std::fs::write(shared.join("cantor-sync/devices/B.jsonl"), log).unwrap();
    a.at(6_000).sync();
    assert_eq!(
        std::fs::read(a.lib.join(".conductor/conductor.json")).unwrap(),
        mine
    );
    assert!(a.has_file("p2p/p2p.key"));
}

#[test]
fn cond_19_records_this_computer_sent_before_are_purged_with_their_blobs() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    library_files(&a);
    a.sync();
    // What the old version had added to A's log: conductor.json and the key.
    let secret = format!(r#"{{"signing_seed":"{SECRET_SEED}"}}"#);
    let h = sha_hex(secret.as_bytes());
    std::fs::write(shared.join("cantor-sync/blobs").join(&h), &secret).unwrap();
    let log = a.sync.log_path();
    let mut text = std::fs::read_to_string(&log).unwrap();
    text += &old_line(
        1_500,
        "A",
        ".conductor/conductor.json.before-keychain",
        Some(&h),
    );
    std::fs::write(&log, text).unwrap();
    // The old state remembered it too, so a careless diff would send a
    // delete that older apps would obey.
    a.add_file(
        ".conductor/conductor.json.before-keychain",
        secret.as_bytes(),
    );
    let sp = a.lib.join(".sync/state.json");
    let mut st: serde_json::Value = serde_json::from_slice(&std::fs::read(&sp).unwrap()).unwrap();
    st["regs"].as_array_mut().unwrap().push(serde_json::json!([
        ["file", ".conductor/conductor.json.before-keychain"],
        h
    ]));
    std::fs::write(&sp, serde_json::to_vec(&st).unwrap()).unwrap();
    a.at(2_000).sync();
    let all = shared_bytes(&shared);
    assert!(
        !contains(&all, SECRET_SEED),
        "the blob is still in the shared folder"
    );
    assert!(
        !contains(&all, ".conductor"),
        "the log still names .conductor"
    );
    assert!(a.has_file(".conductor/conductor.json.before-keychain"));
    // The library itself is intact for another computer.
    let b = Device::new(&shared, "B", 3_000);
    b.sync();
    assert!(b.has_file("Olaf.pdf") && b.has_file("Members/p1.json"));
}

#[test]
fn cond_19_a_blob_another_log_still_needs_is_kept() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    a.add_file("Olaf.pdf", b"%PDF same bytes");
    a.sync();
    let h = sha_hex(b"%PDF same bytes");
    // A's old log also listed the same bytes under a private name.
    let log = a.sync.log_path();
    let text = std::fs::read_to_string(&log).unwrap()
        + &old_line(1_500, "A", ".incoming/Olaf.pdf", Some(&h));
    std::fs::write(&log, text).unwrap();
    a.at(2_000).sync();
    assert!(shared.join("cantor-sync/blobs").join(&h).is_file());
    let b = Device::new(&shared, "B", 3_000);
    b.sync();
    assert!(b.has_file("Olaf.pdf"));
}

#[test]
fn cond_19_what_an_older_version_sent_is_reported_until_the_next_sync() {
    let shared = temp_dir("shared");
    let a = Device::new(&shared, "A", 1_000);
    library_files(&a);
    a.sync();
    assert!(cantor_sync::SyncFolder::exposed(&a.lib).is_empty());
    // As state.json looked after an older version synced conductor.json and the p2p key.
    let sp = a.lib.join(".sync/state.json");
    let mut st: serde_json::Value = serde_json::from_slice(&std::fs::read(&sp).unwrap()).unwrap();
    for rel in [".conductor/conductor.json", "p2p/p2p.key"] {
        st["regs"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!([["file", rel], sha_hex(rel.as_bytes())]));
    }
    std::fs::write(&sp, serde_json::to_vec(&st).unwrap()).unwrap();
    assert_eq!(
        cantor_sync::SyncFolder::exposed(&a.lib),
        vec![
            ".conductor/conductor.json".to_string(),
            "p2p/p2p.key".to_string()
        ]
    );
    a.at(2_000).sync();
    assert!(cantor_sync::SyncFolder::exposed(&a.lib).is_empty());
}
