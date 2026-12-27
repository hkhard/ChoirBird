//! Dev aid for the repair of bars (`cantor_homr::repair`): repair stored
//! readings again without finding the staves again.
//!   STRIPS=DIR read_scored page.png...            keeps the strips as pictures
//!   MARGIN=12 repair_try DIR OUT a.read.json...   writes OUT/a.read.json
use cantor_homr::{doubt, musicxml, repair, transformer::Confidence, Gray, Models, Staff, System};
use serde_json::{json, Value};
use std::path::Path;

fn reading(v: &Value) -> repair::Reading {
    let list = |k: &str| v[k].as_array().unwrap().clone();
    let sure = |x: &Value| {
        let p = |i: usize| x[i].as_f64().unwrap() as f32;
        Confidence {
            rhythm: p(0),
            pitch: p(1),
            lift: p(2),
            position: p(3),
        }
    };
    repair::Reading {
        symbols: list("tokens")
            .iter()
            .map(|t| t.as_str().unwrap().into())
            .collect(),
        sure: list("sure").iter().map(sure).collect(),
    }
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut models = Models::load(&root.join("models/homr"), false, &std::env::temp_dir()).unwrap();
    let margin = std::env::var("MARGIN").map_or(repair::MARGIN, |m| m.parse().unwrap());
    let mut args = std::env::args().skip(1);
    let (dir, out) = (args.next().unwrap(), args.next().unwrap());
    let (mut changed, mut spent) = (0, 0.0);
    for f in args {
        let mut d: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let name = f.rsplit('/').next().unwrap().to_string();
        if d.get("error").is_none() {
            let strips = d["strips"].as_array().unwrap().clone();
            let at = |s: &Value| {
                let n = |k: &str| s[k].as_u64().unwrap() as usize;
                (n("system"), n("staff"))
            };
            let count = strips.iter().map(|s| at(s).0).max().unwrap() + 1;
            let mut systems = vec![System { staffs: vec![] }; count];
            let mut sorted: Vec<&Value> = strips.iter().collect();
            sorted.sort_by_key(|s| at(s));
            for s in sorted {
                systems[at(s).0].staffs.push(Staff {
                    grandstaff: s["grand"].as_bool().unwrap(),
                    min_x: 0.,
                    max_x: 0.,
                    min_y: 0.,
                    max_y: 0.,
                    grid: vec![],
                });
            }
            let order = musicxml::strip_order(&systems);
            let find = |o: &(usize, usize)| strips.iter().find(|s| at(s) == *o).unwrap();
            let mut r: Vec<repair::Reading> = order.iter().map(|o| reading(find(o))).collect();
            let stem = name.trim_end_matches(".read.json");
            let pictures: Vec<Gray> = (0..order.len())
                .map(|i| {
                    Gray::from_png(&std::fs::read(format!("{dir}/{stem}.{i}.png")).unwrap())
                        .unwrap()
                })
                .collect();
            let t = std::time::Instant::now();
            // MARGIN=0 only looks for doubts again.
            if margin > 0.0 {
                changed += repair::page(
                    &mut models,
                    &systems,
                    &pictures,
                    &mut r,
                    margin,
                    &mut |_| (),
                )
                .unwrap();
            }
            spent += t.elapsed().as_secs_f64();
            let tokens: Vec<Vec<String>> = r.iter().map(|r| r.symbols.clone()).collect();
            let doubt = doubt::symbols(&systems, &r);
            let (xml, doubts) = musicxml::generate_with_doubts(&systems, &tokens, &doubt);
            let new: Vec<Value> = order
                .iter()
                .zip(&r)
                .map(|(o, r)| {
                    let sure: Vec<_> = r
                        .sure
                        .iter()
                        .map(|c| [c.rhythm, c.pitch, c.lift, c.position])
                        .collect();
                    json!({
                        "system": o.0, "staff": o.1, "grand": systems[o.0].staffs[o.1].grandstaff,
                        "tokens": r.symbols, "sure": sure,
                    })
                })
                .collect();
            d = json!({ "xml": xml, "xml2": xml, "strips": new, "doubts": doubts });
        }
        std::fs::write(format!("{out}/{name}"), d.to_string()).unwrap();
    }
    eprintln!("{changed} bars read anew in {spent:.0} s");
}
