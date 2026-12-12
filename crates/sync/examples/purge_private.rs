//! COND-19: clean a shared folder that a library no longer syncs with:
//! cut this device's log lines about private files and delete their blobs
//! (what every sync now does first).
//!
//!   cargo run -p cantor-sync --example purge_private -- <shared folder> <device id>
fn main() -> Result<(), String> {
    let mut a = std::env::args().skip(1);
    let (Some(shared), Some(device)) = (a.next(), a.next()) else {
        return Err("usage: purge_private <shared folder> <device id>".into());
    };
    cantor_sync::SyncFolder::open(std::path::Path::new(&shared), &device)?.purge_private()?;
    println!("purged private records of {device} in {shared}");
    Ok(())
}
