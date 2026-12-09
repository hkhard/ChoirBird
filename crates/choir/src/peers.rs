//! COND-20: who may download a choir's sets from this device.
//!
//! A device serves a set only to devices of a choir it belongs to, and only
//! that choir's current sets. The answer comes from the clearinghouse
//! (`GET /v1/choirs/:c/peers`), cached per choir. An unknown device makes
//! the cache refresh (at most every [`RETRY`]) so a new member is served
//! at once; the cache is renewed every [`TTL`] so a removed member stops
//! being served soon after.

use crate::client::{Client, Peers, Transport};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A cached list is renewed after this long.
pub const TTL: Duration = Duration::from_secs(10 * 60);
/// An unknown device triggers a refresh at most this often per choir.
pub const RETRY: Duration = Duration::from_secs(30);

/// One choir this device can ask about: (server, bearer key, choir id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cred {
    pub server: String,
    pub key: String,
    pub choir: String,
}

#[derive(Default)]
pub struct PeerCache {
    choirs: Mutex<HashMap<String, (Peers, Instant)>>,
}

impl PeerCache {
    /// May `peer` download `hash`? Asks the server when the cached answer
    /// is old, or when `peer` is unknown and the last ask is older than
    /// [`RETRY`]. A choir the server cannot be asked about keeps its last
    /// answer (offline rehearsals still work), and an unknown choir allows
    /// nothing.
    pub fn allowed<T: Transport>(
        &self,
        t: &T,
        creds: &[Cred],
        peer: &str,
        hash: &str,
        now: Instant,
    ) -> bool {
        for c in creds {
            let cached = self.get(&c.choir);
            let stale = match &cached {
                None => true,
                Some((p, at)) => {
                    let age = now.saturating_duration_since(*at);
                    age >= TTL || (!p.endpoints.iter().any(|e| e == peer) && age >= RETRY)
                }
            };
            let peers = if stale {
                match Client::new(&c.server, t).peers(&c.key, &c.choir) {
                    Ok(p) => {
                        self.put(&c.choir, p.clone(), now);
                        Some(p)
                    }
                    // Removed from the choir: serve it nothing.
                    Err(e) if e.status == 401 || e.status == 403 || e.status == 404 => {
                        self.put(&c.choir, Peers::default(), now);
                        None
                    }
                    Err(_) => cached.map(|(p, _)| p),
                }
            } else {
                cached.map(|(p, _)| p)
            };
            if let Some(p) = peers {
                if p.endpoints.iter().any(|e| e == peer) && p.hashes.iter().any(|h| h == hash) {
                    return true;
                }
            }
        }
        false
    }

    fn get(&self, choir: &str) -> Option<(Peers, Instant)> {
        self.choirs.lock().ok()?.get(choir).cloned()
    }

    fn put(&self, choir: &str, p: Peers, at: Instant) {
        if let Ok(mut m) = self.choirs.lock() {
            m.insert(choir.to_string(), (p, at));
        }
    }
}

/// COND-21: the sets this device should keep: the current sets of every
/// choir it can ask about (a choir that removed it contributes none).
/// `None` when a choir could not be asked (offline, server error): then
/// nothing may be let go, so an offline rehearsal keeps its sets.
pub fn current_hashes<T: Transport>(t: &T, creds: &[Cred]) -> Option<HashSet<String>> {
    let mut out = HashSet::new();
    for c in creds {
        match Client::new(&c.server, t).peers(&c.key, &c.choir) {
            Ok(p) => out.extend(p.hashes),
            Err(e) if e.status == 401 || e.status == 403 || e.status == 404 => {}
            Err(_) => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::tests::{ok, Fake};
    use crate::client::Response;

    fn cred(choir: &str) -> Cred {
        Cred {
            server: "https://h.example".into(),
            key: "D".into(),
            choir: choir.into(),
        }
    }

    #[test]
    fn cond_20_only_the_choirs_devices_get_the_choirs_sets() {
        let f = Fake::new(vec![
            ok(r#"{"endpoints":["alto","tenor"],"hashes":["h1"]}"#),
            ok(r#"{"endpoints":["bass"],"hashes":["h2"]}"#),
        ]);
        let c = PeerCache::default();
        let t0 = Instant::now();
        let both = [cred("ch1"), cred("ch2")];
        assert!(c.allowed(&f, &both, "alto", "h1", t0));
        // Another choir's set, a stranger: no (ch2 is asked once).
        assert!(!c.allowed(&f, &both, "alto", "h2", t0));
        assert!(c.allowed(&f, &both, "bass", "h2", t0));
        assert!(!c.allowed(&f, &both, "stranger", "h1", t0));
        assert_eq!(f.sent.borrow().len(), 2, "cached, not asked again");
        assert_eq!(
            f.sent.borrow()[0].url,
            "https://h.example/v1/choirs/ch1/peers"
        );
    }

    #[test]
    fn cond_20_a_new_member_is_served_after_a_refresh_and_a_removed_one_is_not() {
        let f = Fake::new(vec![
            ok(r#"{"endpoints":["alto"],"hashes":["h1"]}"#),
            ok(r#"{"endpoints":["alto","new"],"hashes":["h1"]}"#),
            ok(r#"{"endpoints":["new"],"hashes":["h1"]}"#),
            Ok(Response {
                status: 403,
                body: br#"{"error":{"code":"forbidden","message":"x"}}"#.to_vec(),
            }),
        ]);
        let c = PeerCache::default();
        let one = [cred("ch1")];
        let t0 = Instant::now();
        assert!(c.allowed(&f, &one, "alto", "h1", t0));
        // Unknown device right away: no new ask (RETRY), so no.
        assert!(!c.allowed(&f, &one, "new", "h1", t0 + Duration::from_secs(5)));
        // After RETRY the unknown device makes it ask again: now yes.
        assert!(c.allowed(&f, &one, "new", "h1", t0 + RETRY));
        // After TTL the list is renewed: the removed alto is refused.
        assert!(!c.allowed(&f, &one, "alto", "h1", t0 + RETRY + TTL));
        // This device left the choir (403): nothing is served for it.
        assert!(!c.allowed(&f, &one, "new", "h1", t0 + RETRY + TTL + TTL));
        assert_eq!(f.sent.borrow().len(), 4);
    }

    #[test]
    fn cond_20_offline_the_last_answer_holds() {
        let f = Fake::new(vec![
            ok(r#"{"endpoints":["alto"],"hashes":["h1"]}"#),
            Err("offline".into()),
        ]);
        let c = PeerCache::default();
        let t0 = Instant::now();
        assert!(c.allowed(&f, &[cred("ch1")], "alto", "h1", t0));
        assert!(c.allowed(&f, &[cred("ch1")], "alto", "h1", t0 + TTL));
        // Never asked and offline: nothing.
        let g = Fake::new(vec![Err("offline".into())]);
        assert!(!PeerCache::default().allowed(&g, &[cred("ch1")], "alto", "h1", t0));
    }

    #[test]
    fn cond_21_the_sets_to_keep_are_the_current_sets_of_every_choir() {
        let f = Fake::new(vec![
            ok(r#"{"endpoints":["a"],"hashes":["h1","h2"]}"#),
            // Removed from this choir: its sets are let go.
            Ok(Response {
                status: 403,
                body: br#"{"error":{"code":"forbidden","message":"x"}}"#.to_vec(),
            }),
            ok(r#"{"endpoints":["b"],"hashes":["h3"]}"#),
        ]);
        let got = current_hashes(&f, &[cred("ch1"), cred("ch2"), cred("ch3")]).unwrap();
        assert_eq!(got, ["h1", "h2", "h3"].map(String::from).into());
        // Offline or a server error: keep everything (None).
        let f = Fake::new(vec![
            ok(r#"{"endpoints":[],"hashes":["h1"]}"#),
            Ok(Response {
                status: 503,
                body: br#"{"error":{"code":"down","message":"x"}}"#.to_vec(),
            }),
        ]);
        assert!(current_hashes(&f, &[cred("ch1"), cred("ch2")]).is_none());
        assert_eq!(current_hashes(&f, &[]), Some(HashSet::new()));
    }
}
