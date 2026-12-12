//! COND-03: signed set bundles. ConductorBird signs a `.cantorset` with
//! the conductor's Ed25519 key; ChoirBird accepts conductor content only
//! from bundles signed by a key it got when joining that conductor's choir.
//!
//! `signature.json` in the zip holds the public key, choir, set, version,
//! the sha256 of `manifest.json` and the signature over
//! `cantorset-sig-v1\n<choir>\n<set>\n<version>\n<manifest sha256>`. The
//! manifest lists every file's sha256 and carries the instructions and
//! notes, so it covers the whole bundle.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use cantor_library::bundle::{manifest_sha256, read_entry, with_entry};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

/// Zip entry that carries the signature.
pub const SIGNATURE_ENTRY: &str = "signature.json";

/// What `signature.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureFile {
    pub alg: String,
    /// Public key, base64url.
    pub key: String,
    pub choir: String,
    pub set: String,
    pub version: u64,
    pub manifest_sha256: String,
    /// Signature, base64url.
    pub sig: String,
}

/// A verified bundle's claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub key: String,
    pub choir: String,
    pub set: String,
    pub version: u64,
}

/// The conductor's signing key.
#[derive(Clone)]
pub struct ConductorKey(SigningKey);

impl std::fmt::Debug for ConductorKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ConductorKey({})", self.public())
    }
}

fn message(choir: &str, set: &str, version: u64, manifest: &str) -> Vec<u8> {
    format!("cantorset-sig-v1\n{choir}\n{set}\n{version}\n{manifest}").into_bytes()
}

impl ConductorKey {
    /// A new random key.
    pub fn generate() -> Result<ConductorKey, String> {
        Ok(ConductorKey(
            SigningKey::from_bytes(&crate::random::<32>()?),
        ))
    }
    /// From the 32-byte seed in base64url (as saved by [`Self::seed`]).
    pub fn from_seed(seed_b64: &str) -> Result<ConductorKey, String> {
        let b: [u8; 32] = B64
            .decode(seed_b64.trim())
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or("conductor key: not a 32-byte base64url seed")?;
        Ok(ConductorKey(SigningKey::from_bytes(&b)))
    }
    /// The seed, base64url. Keep it secret.
    pub fn seed(&self) -> String {
        B64.encode(self.0.to_bytes())
    }
    /// The public key, base64url.
    pub fn public(&self) -> String {
        B64.encode(self.0.verifying_key().to_bytes())
    }
    /// Is `key` a valid public key (base64url, Ed25519)?
    pub fn check_public(key: &str) -> Result<(), String> {
        let k: [u8; 32] = B64
            .decode(key)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or("not a key")?;
        VerifyingKey::from_bytes(&k)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    /// COND-11: a join pass for the room's QR code: "v1.<choir>.<exp>.<sig>",
    /// the signature over "choirbird-join-pass\n<choir>\n<exp>". The
    /// clearinghouse checks it with this conductor's public key.
    pub fn sign_pass(&self, choir: &str, exp: u64) -> String {
        let sig = self.0.sign(pass_message(choir, exp).as_bytes());
        format!("v1.{choir}.{exp}.{}", B64.encode(sig.to_bytes()))
    }
    /// COND-19: proof that this (new) key is held, for swapping device
    /// `device`'s key at the clearinghouse: a signature over
    /// "choirbird-key-rotate\n<device>\n<this public key>", base64url.
    pub fn sign_rotation(&self, device: &str) -> String {
        let msg = format!("choirbird-key-rotate\n{device}\n{}", self.public());
        B64.encode(self.0.sign(msg.as_bytes()).to_bytes())
    }
    /// The bundle with `signature.json` added (or replaced).
    pub fn sign_bundle(
        &self,
        bundle: &[u8],
        choir: &str,
        set: &str,
        version: u64,
    ) -> Result<Vec<u8>, String> {
        let manifest = manifest_sha256(bundle)?;
        let sig = self.0.sign(&message(choir, set, version, &manifest));
        let file = SignatureFile {
            alg: "ed25519".into(),
            key: self.public(),
            choir: choir.into(),
            set: set.into(),
            version,
            manifest_sha256: manifest,
            sig: B64.encode(sig.to_bytes()),
        };
        let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        with_entry(bundle, SIGNATURE_ENTRY, &json)
    }
}

fn pass_message(choir: &str, exp: u64) -> String {
    format!("choirbird-join-pass\n{choir}\n{exp}")
}

/// COND-21: a conductor's rename or delete of a published set, signed so
/// that neither the server nor anyone else can forge one. Travels as JSON
/// through the clearinghouse (`change` of a set) or as a `.cantorchange`
/// file in a shared folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetChange {
    /// Public key, base64url.
    pub key: String,
    pub choir: String,
    pub set: String,
    /// At least the time of the change (COND-19), so it orders against
    /// publishes from any of the conductor's computers.
    pub version: u64,
    /// "rename" or "delete".
    pub op: String,
    /// The new name (rename); empty for delete.
    #[serde(default)]
    pub name: String,
    /// Signature, base64url.
    pub sig: String,
}

/// What a [`SetChange`] does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeOp {
    Rename(String),
    Delete,
}

fn change_message(choir: &str, set: &str, version: u64, op: &str, name: &str) -> Vec<u8> {
    format!("choirbird-set-change-v1\n{choir}\n{set}\n{version}\n{op}\n{name}").into_bytes()
}

impl SetChange {
    /// The change, if its op is known.
    pub fn op(&self) -> Option<ChangeOp> {
        match self.op.as_str() {
            "rename" if !self.name.trim().is_empty() => Some(ChangeOp::Rename(self.name.clone())),
            "delete" => Some(ChangeOp::Delete),
            _ => None,
        }
    }
    /// Checks the signature against the trusted keys (base64url).
    pub fn verify(&self, trusted: &[&str]) -> Result<ChangeOp, VerifyError> {
        if !trusted.contains(&self.key.as_str()) {
            return Err(VerifyError::UnknownKey);
        }
        let op = self
            .op()
            .ok_or_else(|| VerifyError::Bad(format!("change {}", self.op)))?;
        let k: [u8; 32] = B64
            .decode(&self.key)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or_else(|| VerifyError::Bad("key".into()))?;
        let k = VerifyingKey::from_bytes(&k).map_err(|e| VerifyError::Bad(e.to_string()))?;
        let s: [u8; 64] = B64
            .decode(&self.sig)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or_else(|| VerifyError::Bad("signature".into()))?;
        k.verify_strict(
            &change_message(&self.choir, &self.set, self.version, &self.op, &self.name),
            &Signature::from_bytes(&s),
        )
        .map_err(|_| VerifyError::Bad("signature".into()))?;
        Ok(op)
    }
}

impl ConductorKey {
    /// COND-21: sign a rename or delete of set `set` in `choir`.
    pub fn sign_change(&self, choir: &str, set: &str, version: u64, op: &ChangeOp) -> SetChange {
        let (op, name) = match op {
            ChangeOp::Rename(n) => ("rename", n.trim().to_string()),
            ChangeOp::Delete => ("delete", String::new()),
        };
        let sig = self.0.sign(&change_message(choir, set, version, op, &name));
        SetChange {
            key: self.public(),
            choir: choir.into(),
            set: set.into(),
            version,
            op: op.into(),
            name,
            sig: B64.encode(sig.to_bytes()),
        }
    }
}

/// COND-11: the choir and expiry of a pass signed by `public`, or `None`.
pub fn verify_pass(public: &str, pass: &str) -> Option<(String, u64)> {
    let mut it = pass.splitn(4, '.');
    let (v, choir, exp, sig) = (it.next()?, it.next()?, it.next()?, it.next()?);
    if v != "v1" {
        return None;
    }
    let exp: u64 = exp.parse().ok()?;
    let k: [u8; 32] = B64.decode(public).ok()?.try_into().ok()?;
    let s: [u8; 64] = B64.decode(sig).ok()?.try_into().ok()?;
    let key = VerifyingKey::from_bytes(&k).ok()?;
    key.verify_strict(
        pass_message(choir, exp).as_bytes(),
        &ed25519_dalek::Signature::from_bytes(&s),
    )
    .ok()?;
    Some((choir.to_string(), exp))
}

/// Why a bundle is not trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    Unsigned,
    UnknownKey,
    Bad(String),
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::Unsigned => write!(f, "the set is not signed by a conductor"),
            VerifyError::UnknownKey => {
                write!(f, "the set is signed by a conductor you have not joined")
            }
            VerifyError::Bad(m) => write!(f, "the signature does not match: {m}"),
        }
    }
}

/// Check `bundle` against the trusted public keys (base64url). On success
/// returns the signed claims; the caller still checks that the choir is the
/// one that key belongs to.
pub fn verify_bundle(bundle: &[u8], trusted: &[&str]) -> Result<Verified, VerifyError> {
    let raw = read_entry(bundle, SIGNATURE_ENTRY).ok_or(VerifyError::Unsigned)?;
    let f: SignatureFile =
        serde_json::from_slice(&raw).map_err(|e| VerifyError::Bad(e.to_string()))?;
    if f.alg != "ed25519" {
        return Err(VerifyError::Bad(format!("algorithm {}", f.alg)));
    }
    if !trusted.contains(&f.key.as_str()) {
        return Err(VerifyError::UnknownKey);
    }
    let key: [u8; 32] = B64
        .decode(&f.key)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| VerifyError::Bad("key".into()))?;
    let key = VerifyingKey::from_bytes(&key).map_err(|e| VerifyError::Bad(e.to_string()))?;
    let sig: [u8; 64] = B64
        .decode(&f.sig)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| VerifyError::Bad("signature".into()))?;
    let manifest = manifest_sha256(bundle).map_err(VerifyError::Bad)?;
    if manifest != f.manifest_sha256 {
        return Err(VerifyError::Bad("the bundle was changed".into()));
    }
    key.verify(
        &message(&f.choir, &f.set, f.version, &manifest),
        &Signature::from_bytes(&sig),
    )
    .map_err(|_| VerifyError::Bad("signature".into()))?;
    Ok(Verified {
        key: f.key,
        choir: f.choir,
        set: f.set,
        version: f.version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cond_19_a_key_swap_proof_is_the_new_key_signing_the_device_and_itself() {
        let k = ConductorKey::generate().unwrap();
        let sig = B64.decode(k.sign_rotation("dev_1")).unwrap();
        let sig = Signature::from_slice(&sig).unwrap();
        let pk: [u8; 32] = B64.decode(k.public()).unwrap().try_into().unwrap();
        let vk = VerifyingKey::from_bytes(&pk).unwrap();
        // The exact message the clearinghouse checks (POST /v1/devices/key).
        let msg = format!("choirbird-key-rotate\ndev_1\n{}", k.public());
        assert!(vk.verify(msg.as_bytes(), &sig).is_ok());
        assert!(vk.verify(b"choirbird-key-rotate\ndev_2\nx", &sig).is_err());
    }

    #[test]
    fn cond_21_a_change_signed_by_another_key_or_altered_is_refused() {
        let k = ConductorKey::generate().unwrap();
        let other = ConductorKey::generate().unwrap();
        let pk = k.public();
        let c = k.sign_change("ch1", "s1", 200, &ChangeOp::Rename("Jul".into()));
        assert_eq!(c.verify(&[&pk]), Ok(ChangeOp::Rename("Jul".into())));
        let d = k.sign_change("ch1", "s1", 300, &ChangeOp::Delete);
        assert_eq!(d.verify(&[&pk]), Ok(ChangeOp::Delete));
        // Another conductor's key is not trusted here.
        let o = other.sign_change("ch1", "s1", 200, &ChangeOp::Delete);
        assert_eq!(o.verify(&[&pk]), Err(VerifyError::UnknownKey));
        // Altered fields break the signature (the server cannot edit one).
        let edits: [fn(&mut SetChange); 5] = [
            |c| c.name = "Påsk".into(),
            |c| c.version += 1,
            |c| c.set = "s2".into(),
            |c| c.choir = "ch2".into(),
            |c| c.op = "delete".into(),
        ];
        for f in edits {
            let mut x = c.clone();
            f(&mut x);
            assert!(
                matches!(x.verify(&[&pk]), Err(VerifyError::Bad(_))),
                "{x:?}"
            );
        }
        // Round trip through JSON (server and folder file).
        let j = serde_json::to_string(&c).unwrap();
        let back: SetChange = serde_json::from_str(&j).unwrap();
        assert!(back.verify(&[&pk]).is_ok());
    }

    #[test]
    fn cond_11_join_pass_verifies_only_with_its_conductor_and_text() {
        let k = ConductorKey::generate().unwrap();
        let pass = k.sign_pass("ch1", 1_800_000_000);
        assert!(pass.starts_with("v1.ch1.1800000000."));
        assert_eq!(
            verify_pass(&k.public(), &pass),
            Some(("ch1".into(), 1_800_000_000))
        );
        let other = ConductorKey::generate().unwrap();
        assert_eq!(verify_pass(&other.public(), &pass), None);
        let forged = pass.replace(".1800000000.", ".1800000001.");
        assert_eq!(verify_pass(&k.public(), &forged), None);
        assert_eq!(verify_pass(&k.public(), "v2.x.1.y"), None);
    }
    use cantor_library::bundle::{export_bundle, BundleScore};
    use cantor_library::store::Setlist;
    use std::io::Write;

    pub(crate) fn bundle(instructions: &str) -> Vec<u8> {
        let sl = Setlist {
            name: "Konsert".into(),
            instructions: instructions.into(),
            ..Default::default()
        };
        let sc = vec![BundleScore {
            id: "1:A".into(),
            title: "A".into(),
            files: vec![("A.pdf".into(), b"%PDF-1.4 a".to_vec())],
            ..Default::default()
        }];
        export_bundle(&sl, &sc).unwrap()
    }

    #[test]
    fn cond_03_signed_bundle_verifies_with_the_right_key() {
        let k = ConductorKey::generate().unwrap();
        let signed = k
            .sign_bundle(&bundle("Sjung mjukt"), "ch", "s1", 3)
            .unwrap();
        let v = verify_bundle(&signed, &[&k.public()]).unwrap();
        assert_eq!(
            (v.choir.as_str(), v.set.as_str(), v.version),
            ("ch", "s1", 3)
        );
        // The seed round-trips to the same key.
        let k2 = ConductorKey::from_seed(&k.seed()).unwrap();
        assert_eq!(k2.public(), k.public());
        assert!(ConductorKey::from_seed("short").is_err());
    }

    #[test]
    fn cond_03_unsigned_other_key_and_changed_bundles_fail() {
        let k = ConductorKey::generate().unwrap();
        let other = ConductorKey::generate().unwrap();
        let plain = bundle("x");
        assert_eq!(
            verify_bundle(&plain, &[&k.public()]),
            Err(VerifyError::Unsigned)
        );
        let signed = k.sign_bundle(&plain, "ch", "s1", 1).unwrap();
        assert_eq!(
            verify_bundle(&signed, &[&other.public()]),
            Err(VerifyError::UnknownKey)
        );
        // Signed by `other` but claiming to be `k`: the key in the file is
        // trusted, the signature is not.
        let forged = other.sign_bundle(&plain, "ch", "s1", 1).unwrap();
        let mut f: SignatureFile =
            serde_json::from_slice(&read_entry(&forged, SIGNATURE_ENTRY).unwrap()).unwrap();
        f.key = k.public();
        let forged =
            with_entry(&forged, SIGNATURE_ENTRY, &serde_json::to_vec(&f).unwrap()).unwrap();
        assert!(matches!(
            verify_bundle(&forged, &[&k.public()]),
            Err(VerifyError::Bad(_))
        ));
        // A higher version claimed after signing fails.
        let mut f: SignatureFile =
            serde_json::from_slice(&read_entry(&signed, SIGNATURE_ENTRY).unwrap()).unwrap();
        f.version = 9;
        let bumped =
            with_entry(&signed, SIGNATURE_ENTRY, &serde_json::to_vec(&f).unwrap()).unwrap();
        assert!(matches!(
            verify_bundle(&bumped, &[&k.public()]),
            Err(VerifyError::Bad(_))
        ));
        // Other instructions with the old signature file: the manifest
        // changed.
        let sig = read_entry(&signed, SIGNATURE_ENTRY).unwrap();
        let swapped = with_entry(&bundle("Sjung högt"), SIGNATURE_ENTRY, &sig).unwrap();
        assert!(matches!(
            verify_bundle(&swapped, &[&k.public()]),
            Err(VerifyError::Bad(_))
        ));
        // Garbage signature file.
        let junk = with_entry(&plain, SIGNATURE_ENTRY, b"nope").unwrap();
        assert!(matches!(
            verify_bundle(&junk, &[&k.public()]),
            Err(VerifyError::Bad(_))
        ));
        assert!(!VerifyError::UnknownKey.to_string().is_empty());
    }

    #[test]
    fn cond_03_a_changed_score_file_fails() {
        let k = ConductorKey::generate().unwrap();
        let signed = k.sign_bundle(&bundle("x"), "ch", "s1", 1).unwrap();
        // Rewrite the zip with one score byte changed and the original
        // manifest and signature kept.
        let mut zr = zip::ZipArchive::new(std::io::Cursor::new(&signed[..])).unwrap();
        let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for i in 0..zr.len() {
            let mut f = zr.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut f, &mut b).unwrap();
            if name.ends_with(".pdf") {
                b[0] ^= 1;
            }
            zw.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zw.write_all(&b).unwrap();
        }
        let tampered = zw.finish().unwrap().into_inner();
        // The signature still matches the manifest, but importing checks
        // every file against it, so the change is caught there.
        assert!(verify_bundle(&tampered, &[&k.public()]).is_ok());
        let dir = std::env::temp_dir().join(format!(
            "cantor-choir-t-{}",
            cantor_library::store::new_id()
        ));
        let mut store = cantor_library::store::Store::open(&dir);
        let err =
            cantor_library::bundle::import_bundle(&dir, &mut store, &dir.join("a"), &tampered)
                .unwrap_err();
        assert!(err.contains("checksum"), "{err}");
    }
}
