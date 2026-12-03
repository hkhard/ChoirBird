//! COND-20 spike: move one file between two devices with iroh-blobs.
//! `send FILE [--local]` prints a ticket and serves until Ctrl-C.
//! `receive TICKET OUT [--local]` fetches and reports time and path type.
//! `--local` disables the relay so only LAN (mDNS) paths can work.
use std::{path::PathBuf, time::Instant};

use anyhow::{bail, Result};
use iroh::{endpoint::presets, protocol::Router, Endpoint, RelayMode};
use iroh_blobs::{store::mem::MemStore, ticket::BlobTicket, BlobsProtocol};
use iroh_mdns_address_lookup::MdnsAddressLookup;

async fn endpoint(local: bool, relay: Option<&str>) -> Result<Endpoint> {
    let mut b = Endpoint::builder(presets::N0).address_lookup(MdnsAddressLookup::builder());
    if local {
        b = b.relay_mode(RelayMode::Disabled);
    } else if let Some(url) = relay {
        let url: iroh::RelayUrl = url.parse()?;
        b = b.relay_mode(RelayMode::custom([url]));
        // SPIKE_RELAY_ONLY=1: no direct UDP, to measure the relay alone.
        if std::env::var_os("SPIKE_RELAY_ONLY").is_some() {
            b = b.clear_ip_transports();
        }
    }
    Ok(b.bind().await?)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).with_writer(std::io::stderr).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let local = args.iter().any(|a| a == "--local");
    // --relay URL: use this relay (e.g. our Worker) instead of n0's.
    let relay = args.iter().position(|a| a == "--relay").and_then(|i| args.get(i + 1)).cloned();
    let a: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--local" && *a != "--relay" && Some(*a) != relay.as_deref())
        .collect();
    let ep = endpoint(local, relay.as_deref()).await?;
    let store = MemStore::new();
    match a.as_slice() {
        ["send", file] => {
            let t = Instant::now();
            let tag = store.blobs().add_path(std::path::absolute(PathBuf::from(file))?).await?;
            eprintln!("hashed in {:?}", t.elapsed());
            if !local {
                ep.online().await;
            } else {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            eprintln!("addr {:?}", ep.addr());
            println!("{}", BlobTicket::new(ep.addr(), tag.hash, tag.format));
            let router = Router::builder(ep).accept(iroh_blobs::ALPN, BlobsProtocol::new(&store, None)).spawn();
            tokio::signal::ctrl_c().await?;
            router.shutdown().await?;
        }
        ["receive", ticket, out] => {
            let ticket: BlobTicket = ticket.parse()?;
            // Same-machine runs: the macOS firewall blocks LAN UDP to an unsigned
            // binary, so SPIKE_LOOPBACK=1 dials 127.0.0.1 on the same port.
            let mut addr = ticket.addr().clone();
            if std::env::var_os("SPIKE_LOOPBACK").is_some() {
                let port = addr.ip_addrs().next().map(|a| a.port()).unwrap_or(0);
                addr = iroh::EndpointAddr::new(addr.id).with_ip_addr(([127, 0, 0, 1], port).into());
            }
            eprintln!("dial {addr:?}");
            let t = Instant::now();
            let conn = ep.connect(addr, iroh_blobs::ALPN).await?;
            eprintln!("connected in {:?}", t.elapsed());
            let stats = store.remote().fetch(conn.clone(), ticket.hash()).await?;
            let secs = t.elapsed().as_secs_f64();
            let mb = stats.payload_bytes_read as f64 / 1e6;
            println!("fetched {mb:.1} MB in {secs:.2}s = {:.1} MB/s", mb / secs);
            println!("paths: {:?}", conn.paths());
            store.blobs().export(ticket.hash(), std::path::absolute(PathBuf::from(out))?).await?;
            ep.close().await;
        }
        _ => bail!("usage: send FILE [--local|--relay URL] | receive TICKET OUT [--local|--relay URL]"),
    }
    Ok(())
}
