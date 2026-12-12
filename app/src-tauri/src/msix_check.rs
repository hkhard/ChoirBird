//! COND-24: the Microsoft Store package (`msix/AppxManifest.xml`, packed by
//! `tools/msix/pack.ps1`) has to agree with the ConductorBird build it
//! wraps. Nothing here runs in the app; the checks keep the manifest, the
//! icons and the Tauri config from drifting apart.

#![cfg(test)]

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> String {
    std::fs::read_to_string(dir().join("msix/AppxManifest.xml")).expect("msix/AppxManifest.xml")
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

fn conductor_conf() -> serde_json::Value {
    let s = std::fs::read_to_string(dir().join("tauri.conductor.conf.json")).unwrap();
    serde_json::from_str(&s).unwrap()
}

#[test]
fn cond_24_msix_starts_the_conductor_exe_as_a_full_trust_app() {
    let m = manifest();
    // Cargo's binary name is what both the NSIS installer and the MSIX ship.
    let exe = format!("{}.exe", env!("CARGO_PKG_NAME"));
    assert_eq!(attrs(&m, "Executable"), vec![exe.as_str()]);
    assert!(m.contains("EntryPoint=\"Windows.FullTrustApplication\""));
    assert!(m.contains("<rescap:Capability Name=\"runFullTrust\" />"));
    let product = conductor_conf()["productName"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(product, "ConductorBird");
    assert!(m.contains(&format!("<DisplayName>{product}</DisplayName>")));
}

#[test]
fn cond_24_msix_keeps_data_where_the_installer_app_keeps_it() {
    // Without these two lines Windows redirects %APPDATA% into the package
    // and deletes it on uninstall: the register would vanish, and would not
    // carry over from the NSIS install.
    let m = manifest();
    assert!(m.contains(
        "<desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>"
    ));
    assert!(m.contains("<rescap:Capability Name=\"unvirtualizedResources\" />"));
    // FileSystemWriteVirtualization needs Windows 10 2004 (19041).
    assert!(m.contains("MinVersion=\"10.0.19041.0\""));
}

#[test]
fn cond_24_msix_declares_the_conductorbird_link_scheme() {
    let conf = conductor_conf();
    let schemes = conf["plugins"]["deep-link"]["desktop"]["schemes"]
        .as_array()
        .unwrap();
    let declared = protocols(&manifest());
    for s in schemes {
        let s = s.as_str().unwrap();
        assert!(
            declared.iter().any(|d| d == s),
            "{s} not declared in the MSIX manifest"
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

#[test]
fn cond_24_msix_logos_exist_at_the_sizes_the_manifest_names() {
    let m = manifest();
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
        assert_eq!(
            png_size(&dir().join("msix/Assets").join(format!("{name}.png"))),
            size,
            "{name}"
        );
    }
}

#[test]
fn cond_24_msix_template_has_only_the_fields_pack_fills() {
    let m = manifest();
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
}
