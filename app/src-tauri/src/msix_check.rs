//! COND-24 / DESK-01: the Microsoft Store packages
//! (`msix/<edition>/AppxManifest.xml`, packed by `tools/msix/pack.ps1`)
//! have to agree with the build each one wraps: ConductorBird
//! (`tauri.conductor.conf.json`) and the free ChoirBird (`tauri.conf.json`).
//! Nothing here runs in the app; the checks keep the manifests, the icons
//! and the Tauri configs from drifting apart.

#![cfg(test)]

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// An edition's folder under `msix/` and the Tauri config of its build.
#[derive(Clone, Copy)]
struct Edition {
    folder: &'static str,
    config: &'static str,
    app: &'static str,
    data_id: &'static str,
}

const CONDUCTOR: Edition = Edition {
    folder: "conductor",
    config: "tauri.conductor.conf.json",
    app: "ConductorBird",
    data_id: "se.nikielhard.conductorbird",
};
const CHOIR: Edition = Edition {
    folder: "choir",
    config: "tauri.conf.json",
    app: "ChoirBird",
    data_id: "se.nikielhard.choirbird",
};

fn manifest(e: Edition) -> String {
    let p = dir().join("msix").join(e.folder).join("AppxManifest.xml");
    std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("{}", p.display()))
}

/// Every value of `name="..."` in the manifest.
fn attrs<'a>(m: &'a str, name: &str) -> Vec<&'a str> {
    let key = format!(" {name}=\"");
    let mut out = Vec::new();
    let mut rest = m;
    while let Some(i) = rest.find(&key) {
        let tail = &rest[i + key.len()..];
        let end = tail.find('"').expect("closing quote");
        out.push(&tail[..end]);
        rest = &tail[end..];
    }
    out
}

fn png_size(p: &Path) -> (u32, u32) {
    let b = std::fs::read(p).unwrap_or_else(|_| panic!("missing {}", p.display()));
    assert_eq!(&b[1..4], b"PNG", "{} is not a PNG", p.display());
    let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (be(16), be(20))
}

fn conf(e: Edition) -> serde_json::Value {
    let base: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir().join("tauri.conf.json")).unwrap())
            .unwrap();
    if e.config == "tauri.conf.json" {
        return base;
    }
    let over: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir().join(e.config)).unwrap()).unwrap();
    // Tauri merges a --config file over tauri.conf.json key by key.
    fn merge(a: &mut serde_json::Value, b: &serde_json::Value) {
        match (a, b) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
                for (k, v) in b {
                    merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v);
                }
            }
            (a, b) => *a = b.clone(),
        }
    }
    let mut m = base;
    merge(&mut m, &over);
    m
}

fn starts_the_exe_as_a_full_trust_app(e: Edition) {
    let m = manifest(e);
    // Cargo's binary name is what both the NSIS installer and the MSIX ship.
    let exe = format!("{}.exe", env!("CARGO_PKG_NAME"));
    assert_eq!(attrs(&m, "Executable"), vec![exe.as_str()]);
    assert!(m.contains("EntryPoint=\"Windows.FullTrustApplication\""));
    assert!(m.contains("<rescap:Capability Name=\"runFullTrust\" />"));
    let c = conf(e);
    assert_eq!(c["productName"].as_str(), Some(e.app));
    assert_eq!(c["identifier"].as_str(), Some(e.data_id));
    assert!(m.contains(&format!("<DisplayName>{}</DisplayName>", e.app)));
    assert!(m.contains(&format!("Application Id=\"{}\"", e.app)));
    // The data folder the comment promises is the app's own.
    assert!(m.contains(&format!("%APPDATA%\\{}", e.data_id)));
}

fn keeps_data_where_the_installer_app_keeps_it(e: Edition) {
    // Without these two lines Windows redirects %APPDATA% into the package
    // and deletes it on uninstall: the library (and the conductor's
    // register) would vanish, and would not carry over from the NSIS install.
    let m = manifest(e);
    assert!(m.contains(
        "<desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>"
    ));
    assert!(m.contains("<rescap:Capability Name=\"unvirtualizedResources\" />"));
    // FileSystemWriteVirtualization needs Windows 10 2004 (19041).
    assert!(m.contains("MinVersion=\"10.0.19041.0\""));
}

/// ConductorBird's register holds choir members' personal data. Microsoft
/// refused `unvirtualizedResources` for it (certification 10.6.3,
/// 2026-12-31): data must not be left behind by an uninstall. So Windows
/// keeps the data in the package's own folder and removes it with the app.
fn lets_windows_keep_the_data_in_the_package(e: Edition) {
    let m = manifest(e);
    assert!(!m.contains("FileSystemWriteVirtualization"));
    assert!(!m.contains("RegistryWriteVirtualization"));
    // Checked on the element itself: the comment may name the capability.
    assert!(!m.contains("Name=\"unvirtualizedResources\""));
    assert!(!m.contains("xmlns:desktop6"));
    // The only restricted capability left is the one a Win32 app needs.
    assert_eq!(m.matches("<rescap:Capability ").count(), 1);
}

fn declares_the_link_schemes(e: Edition) {
    let c = conf(e);
    let schemes = c["plugins"]["deep-link"]["desktop"]["schemes"]
        .as_array()
        .unwrap();
    let declared = protocols(&manifest(e));
    assert_eq!(declared.len(), schemes.len(), "{declared:?}");
    for s in schemes {
        let s = s.as_str().unwrap();
        assert!(
            declared.iter().any(|d| d == s),
            "{s} not declared in the {} MSIX manifest",
            e.app
        );
    }
}

fn protocols(m: &str) -> Vec<String> {
    m.split("<uap:Protocol ")
        .skip(1)
        .filter_map(|t| {
            attrs(&format!(" {t}"), "Name")
                .first()
                .map(|s| s.to_string())
        })
        .collect()
}

fn logos_exist_at_the_sizes_the_manifest_names(e: Edition) {
    let m = manifest(e);
    let want = [
        ("Square44x44Logo", (44, 44)),
        ("Square71x71Logo", (71, 71)),
        ("Square150x150Logo", (150, 150)),
        ("Wide310x150Logo", (310, 150)),
        ("StoreLogo", (50, 50)),
    ];
    for (name, size) in want {
        let file = format!("Assets\\{name}.png");
        assert!(m.contains(&file), "manifest does not name {file}");
        let p = dir()
            .join("msix")
            .join(e.folder)
            .join("Assets")
            .join(format!("{name}.png"));
        assert_eq!(png_size(&p), size, "{} {name}", e.app);
    }
}

fn template_has_only_the_fields_pack_fills(e: Edition) {
    let m = manifest(e);
    // Tokens like @VERSION@: an '@', capitals and '_', an '@'.
    let mut fields: Vec<&str> = Vec::new();
    let b = m.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'@' {
            let n = b[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_uppercase() || **c == b'_')
                .count();
            if n > 0 && b.get(i + 1 + n) == Some(&b'@') {
                fields.push(&m[i + 1..i + 1 + n]);
                i += n + 2;
                continue;
            }
        }
        i += 1;
    }
    fields.sort();
    fields.dedup();
    assert_eq!(
        fields,
        vec![
            "ARCH",
            "IDENTITY_NAME",
            "PUBLISHER",
            "PUBLISHER_DISPLAY_NAME",
            "VERSION"
        ]
    );
    let pack = std::fs::read_to_string(dir().join("../../tools/msix/pack.ps1")).unwrap();
    for f in fields {
        assert!(
            pack.contains(&format!("'@{f}@'")),
            "pack.ps1 does not fill @{f}@"
        );
    }
    // pack.ps1 knows the edition and reads its folder.
    assert!(pack.contains(&format!("'{}'", e.folder)));
    assert!(pack.contains("\"msix/$Edition\""));
}

#[test]
fn cond_24_msix_starts_the_conductor_exe_as_a_full_trust_app() {
    starts_the_exe_as_a_full_trust_app(CONDUCTOR);
}

#[test]
fn cond_24_msix_lets_windows_keep_the_data_in_the_package() {
    lets_windows_keep_the_data_in_the_package(CONDUCTOR);
}

#[test]
fn cond_24_msix_declares_the_conductorbird_link_scheme() {
    declares_the_link_schemes(CONDUCTOR);
}

#[test]
fn cond_24_msix_logos_exist_at_the_sizes_the_manifest_names() {
    logos_exist_at_the_sizes_the_manifest_names(CONDUCTOR);
}

#[test]
fn cond_24_msix_template_has_only_the_fields_pack_fills() {
    template_has_only_the_fields_pack_fills(CONDUCTOR);
}

#[test]
fn desk_01_choirbird_msix_starts_the_exe_as_a_full_trust_app() {
    starts_the_exe_as_a_full_trust_app(CHOIR);
}

#[test]
fn desk_01_choirbird_msix_keeps_the_library_where_the_installer_app_keeps_it() {
    keeps_data_where_the_installer_app_keeps_it(CHOIR);
}

#[test]
fn desk_01_choirbird_msix_declares_the_choirbird_link_scheme() {
    declares_the_link_schemes(CHOIR);
}

#[test]
fn desk_01_choirbird_msix_logos_exist_at_the_sizes_the_manifest_names() {
    logos_exist_at_the_sizes_the_manifest_names(CHOIR);
}

#[test]
fn desk_01_choirbird_msix_template_has_only_the_fields_pack_fills() {
    template_has_only_the_fields_pack_fills(CHOIR);
}
