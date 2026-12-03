//! Diagnostic CLI on the app's own code path (COND-20).
//!
//!   p2pcli DIR serve FILE        shares FILE, prints id and hash, keeps serving
//!   p2pcli DIR fetch HASH ID...  fetches HASH from the given endpoint ids
//!
//! Uses the ChoirBird relay. Set RUST_LOG (e.g. iroh=debug) for iroh logs.
use cantor_p2p::{Access, Node, Progress, Relay};

#[tokio::main]
async fn main() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: p2pcli DIR serve FILE | p2pcli DIR fetch HASH ID...";
    let dir = std::path::PathBuf::from(a.first().ok_or(usage)?);
    let node = Node::start(&dir, Relay::ChoirBird, Access::Open).await?;
    println!("id {}", node.id());
    match a.get(1).map(String::as_str) {
        Some("serve") => {
            let bytes = std::fs::read(a.get(2).ok_or(usage)?).map_err(|e| e.to_string())?;
            let s = node.share(bytes).await?;
            println!("hash {}", s.hash);
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                println!("addr {:?}", node.addr());
            }
        }
        Some("fetch") => {
            let hash = a.get(2).ok_or(usage)?;
            let t = std::time::Instant::now();
            let mut last = 0u64;
            let r = node
                .fetch(hash, &a[3..], |p| match p {
                    Progress::Bytes(n) if n >= last + 1_000_000 => {
                        last = n;
                        println!("{:.1}s {n} bytes", t.elapsed().as_secs_f64());
                    }
                    Progress::Bytes(_) => {}
                    p => println!("{:.1}s {p:?}", t.elapsed().as_secs_f64()),
                })
                .await;
            println!(
                "{:.1}s result {:?}",
                t.elapsed().as_secs_f64(),
                r.map(|b| b.len())
            );
            node.shutdown().await
        }
        _ => Err(usage.into()),
    }
}
