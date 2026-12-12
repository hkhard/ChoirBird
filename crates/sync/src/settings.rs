//! COND-19: settings shared between the conductor's computers.
//!
//! Each computer keeps its records in a local database,
//! `<library>/.conductor/settings.redb` (private: never synced as a file;
//! a live database in a cloud folder would be torn by the drive). Through
//! the library sync folder each computer publishes a snapshot of every
//! record it knows, `cantor-sync/settings/<device-id>.json`, written only
//! by that computer (temp file plus rename), and reads everybody else's.
//!
//! A record is one setting (`conductor.code_step`, `published.<setlist>`
//! ...) with a JSON value (`null` deletes) and a hybrid logical clock
//! stamp `(ms, counter, device)`; the higher stamp wins, so every computer
//! that has read the same snapshots holds the same values, in any order.
//! Records never hold secrets: [`SettingsStore::set`] refuses a value with
//! a secret field (the rule the library sync uses).

use crate::{holds_secret_value, valid_device_id, SYNC_DIR};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const RECORDS: TableDefinition<&str, &[u8]> = TableDefinition::new("records");
const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");
/// Folder for the snapshots inside the shared `cantor-sync/`.
pub const SETTINGS_DIR: &str = "settings";
const SNAPSHOT_VERSION: u32 = 1;

/// One setting with its stamp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub value: Value,
    pub ms: u64,
    pub c: u32,
    pub device: String,
}

impl Record {
    fn stamp(&self) -> (u64, u32, &str) {
        (self.ms, self.c, &self.device)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    v: u32,
    device: String,
    records: BTreeMap<String, Record>,
}

/// What [`SettingsStore::exchange`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exchange {
    /// Keys whose value changed here because another computer's was newer.
    pub changed: Vec<String>,
}

fn err(ctx: impl std::fmt::Display, e: impl std::fmt::Display) -> String {
    format!("settings {ctx}: {e}")
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 200 && k.chars().all(|c| c.is_ascii_graphic())
}

/// This computer's settings database.
pub struct SettingsStore {
    path: PathBuf,
    device: String,
}

impl SettingsStore {
    /// `<library>/.conductor/settings.redb` for device `device`.
    pub fn new(library_dir: &Path, device: &str) -> Result<SettingsStore, String> {
        if !valid_device_id(device) {
            return Err(format!("invalid device id {device:?}"));
        }
        Ok(SettingsStore {
            path: library_dir.join(".conductor").join("settings.redb"),
            device: device.to_string(),
        })
    }

    fn db(&self) -> Result<Database, String> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d).map_err(|e| err(d.display(), e))?;
        }
        Database::create(&self.path).map_err(|e| err(self.path.display(), e))
    }

    /// Every record.
    pub fn records(&self) -> Result<BTreeMap<String, Record>, String> {
        let db = self.db()?;
        let tx = db.begin_read().map_err(|e| err("read", e))?;
        let t = match tx.open_table(RECORDS) {
            Ok(t) => t,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(BTreeMap::new()),
            Err(e) => return Err(err("read", e)),
        };
        let mut out = BTreeMap::new();
        for row in t.iter().map_err(|e| err("read", e))? {
            let (k, v) = row.map_err(|e| err("read", e))?;
            if let Ok(r) = serde_json::from_slice::<Record>(v.value()) {
                out.insert(k.value().to_string(), r);
            }
        }
        Ok(out)
    }

    /// The current values (deleted ones left out).
    pub fn values(&self) -> Result<BTreeMap<String, Value>, String> {
        Ok(self
            .records()?
            .into_iter()
            .filter(|(_, r)| !r.value.is_null())
            .map(|(k, r)| (k, r.value))
            .collect())
    }

    /// Set the values that differ from the stored ones, stamped now
    /// (`now_ms`, wall clock). `Value::Null` deletes. Returns how many
    /// changed. A value holding a secret is refused.
    pub fn set(&self, now_ms: u64, values: &BTreeMap<String, Value>) -> Result<usize, String> {
        for (k, v) in values {
            if !valid_key(k) {
                return Err(format!("bad settings key {k:?}"));
            }
            if holds_secret_value(v) {
                return Err(format!("{k} holds a secret; secrets are never shared"));
            }
        }
        let db = self.db()?;
        let tx = db.begin_write().map_err(|e| err("write", e))?;
        let mut n = 0;
        {
            let mut t = tx.open_table(RECORDS).map_err(|e| err("write", e))?;
            let mut meta = tx.open_table(META).map_err(|e| err("write", e))?;
            let mut last: (u64, u32) = meta
                .get("clock")
                .map_err(|e| err("write", e))?
                .and_then(|v| serde_json::from_slice(v.value()).ok())
                .unwrap_or((0, 0));
            for (k, v) in values {
                let old: Option<Record> = t
                    .get(k.as_str())
                    .map_err(|e| err("write", e))?
                    .and_then(|r| serde_json::from_slice(r.value()).ok());
                if old.as_ref().map_or(v.is_null(), |o| &o.value == v) {
                    continue;
                }
                // Never below a stamp already seen, so a later edit wins.
                let floor = old.as_ref().map_or(last, |o| (o.ms, o.c).max(last));
                let stamp = if now_ms > floor.0 {
                    (now_ms, 0)
                } else {
                    (floor.0, floor.1 + 1)
                };
                last = stamp;
                let r = Record {
                    value: v.clone(),
                    ms: stamp.0,
                    c: stamp.1,
                    device: self.device.clone(),
                };
                let bytes = serde_json::to_vec(&r).map_err(|e| err("write", e))?;
                t.insert(k.as_str(), bytes.as_slice())
                    .map_err(|e| err("write", e))?;
                n += 1;
            }
            let c = serde_json::to_vec(&last).map_err(|e| err("write", e))?;
            meta.insert("clock", c.as_slice())
                .map_err(|e| err("write", e))?;
        }
        tx.commit().map_err(|e| err("write", e))?;
        Ok(n)
    }

    /// Merge `incoming` (higher stamps win). Returns the keys whose value
    /// changed.
    fn merge(&self, incoming: BTreeMap<String, Record>) -> Result<Vec<String>, String> {
        let db = self.db()?;
        let tx = db.begin_write().map_err(|e| err("write", e))?;
        let mut changed = Vec::new();
        {
            let mut t = tx.open_table(RECORDS).map_err(|e| err("write", e))?;
            let mut meta = tx.open_table(META).map_err(|e| err("write", e))?;
            let mut last: (u64, u32) = meta
                .get("clock")
                .map_err(|e| err("write", e))?
                .and_then(|v| serde_json::from_slice(v.value()).ok())
                .unwrap_or((0, 0));
            for (k, r) in incoming {
                if !valid_key(&k) || !valid_device_id(&r.device) || holds_secret_value(&r.value) {
                    continue;
                }
                let old: Option<Record> = t
                    .get(k.as_str())
                    .map_err(|e| err("write", e))?
                    .and_then(|v| serde_json::from_slice(v.value()).ok());
                if old.as_ref().is_some_and(|o| o.stamp() >= r.stamp()) {
                    continue;
                }
                if old.as_ref().map(|o| &o.value) != Some(&r.value)
                    && !(old.is_none() && r.value.is_null())
                {
                    changed.push(k.clone());
                }
                last = last.max((r.ms, r.c));
                let bytes = serde_json::to_vec(&r).map_err(|e| err("write", e))?;
                t.insert(k.as_str(), bytes.as_slice())
                    .map_err(|e| err("write", e))?;
            }
            let c = serde_json::to_vec(&last).map_err(|e| err("write", e))?;
            meta.insert("clock", c.as_slice())
                .map_err(|e| err("write", e))?;
        }
        tx.commit().map_err(|e| err("write", e))?;
        Ok(changed)
    }

    /// With the shared folder `shared` (the one the library syncs with):
    /// read every other computer's snapshot into this database, then write
    /// this computer's snapshot.
    pub fn exchange(&self, shared: &Path) -> Result<Exchange, String> {
        let dir = shared.join(SYNC_DIR).join(SETTINGS_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| err(dir.display(), e))?;
        let mut incoming: BTreeMap<String, Record> = BTreeMap::new();
        for e in std::fs::read_dir(&dir)
            .map_err(|e| err(dir.display(), e))?
            .flatten()
        {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(dev) = name.strip_suffix(".json").filter(|d| valid_device_id(d)) else {
                continue;
            };
            if dev == self.device {
                continue;
            }
            let Some(s) = std::fs::read(e.path())
                .ok()
                .and_then(|b| serde_json::from_slice::<Snapshot>(&b).ok())
            else {
                continue;
            };
            if s.v > SNAPSHOT_VERSION || s.device != dev {
                continue;
            }
            for (k, r) in s.records {
                match incoming.get(&k) {
                    Some(o) if o.stamp() >= r.stamp() => {}
                    _ => {
                        incoming.insert(k, r);
                    }
                }
            }
        }
        let changed = self.merge(incoming)?;
        let snap = Snapshot {
            v: SNAPSHOT_VERSION,
            device: self.device.clone(),
            records: self.records()?,
        };
        let bytes = serde_json::to_vec_pretty(&snap).map_err(|e| err("snapshot", e))?;
        let to = dir.join(format!("{}.json", self.device));
        let tmp = dir.join(format!(".tmp-{}-{}", self.device, std::process::id()));
        std::fs::write(&tmp, bytes).map_err(|e| err(tmp.display(), e))?;
        std::fs::rename(&tmp, &to).map_err(|e| err(to.display(), e))?;
        Ok(Exchange { changed })
    }
}
