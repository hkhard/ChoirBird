//! Dev aid for the note-reading measurement (`tools/omr/accuracy`): read
//! page images and write, beside each `<page>.png`, `<page>.read.json` with
//! the MusicXML of the page, the symbols of every strip with the decoder's
//! probabilities, and a second reading of slightly changed strips.
//!   cargo run --release -p cantor-homr --example read_scored -- page.png...
//! An open book gives `<page>.a.read.json` and `.b.read.json`.
//! Pages that already have a `.read.json` are skipped, so a run can go on.
use cantor_homr::{
    boxes, hairpins, image_ops, musicxml, preprocess, segnet, spread, staff_images, staffs,
    transformer, Error, Gray, Models,
};
use serde_json::{json, Value};
use std::path::Path;

/// The strip a little softer and one pixel lower: what a second scan of the
/// same page could look like. A sure reading does not change.
fn second_look(strip: &Gray) -> Gray {
    let soft = image_ops::blur(strip, 3, 3);
    let mut out = soft.clone();
    for y in 1..soft.height {
        for x in 0..soft.width {
            out.set(x, y, soft.get(x, y - 1));
        }
    }
    out
}

fn read(models: &mut Models, png: &[u8], stem: &str) -> Result<Value, Error> {
    let pre = preprocess::preprocess_png(png)?;
    let pred = boxes::filter_predictions(segnet::segment(models, &pre.image)?);
    let systems = staffs::detect(&pred, &pre.image)?;
    let mut image = pre.image.clone();
    hairpins::erase(&mut image, &systems);
    let order = musicxml::strip_order(&systems);
    let mut strips = vec![];
    let (mut first, mut second) = (vec![], vec![]);
    let cut = staff_images::cut(&image, &systems);
    for (i, (strip, (system, staff))) in cut.iter().zip(order).enumerate() {
        // STRIPS=DIR keeps them, for `repair_try`.
        if let Ok(dir) = std::env::var("STRIPS") {
            std::fs::write(format!("{dir}/{stem}.{i}.png"), strip.to_png()).expect("write");
        }
        let a = transformer::predict_scored(models, strip)?;
        // READ_ONCE=1 skips the second reading (half the time).
        let b = if std::env::var_os("READ_ONCE").is_some() {
            a.iter().map(|(s, _)| s.to_string()).collect()
        } else {
            transformer::read_staff(models, &second_look(strip))?
        };
        let text: Vec<String> = a.iter().map(|(s, _)| s.to_string()).collect();
        let sure: Vec<[f32; 4]> = a
            .iter()
            .map(|(_, c)| [c.rhythm, c.pitch, c.lift, c.position])
            .collect();
        strips.push(json!({
            "system": system, "staff": staff,
            "grand": systems[system].staffs[staff].grandstaff,
            "tokens": text, "sure": sure, "second": b,
        }));
        first.push(text);
        second.push(b);
    }
    Ok(json!({
        "xml": musicxml::generate(&systems, &first),
        "xml2": musicxml::generate(&systems, &second),
        "strips": strips,
    }))
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut models =
        Models::load(&root.join("models/homr"), false, &std::env::temp_dir()).expect("models");
    for page in std::env::args().skip(1) {
        let out = Path::new(&page).with_extension("read.json");
        if out.exists()
            || out
                .with_extension("")
                .with_extension("b.read.json")
                .exists()
        {
            continue;
        }
        let png = std::fs::read(&page).expect("page png");
        let t = std::time::Instant::now();
        let sides = spread::sides(&mut models, &png).expect("page png");
        let mut one = |png: &[u8], out: &Path| {
            let name = out.file_name().unwrap().to_string_lossy();
            let v = read(&mut models, png, name.trim_end_matches(".read.json"))
                .unwrap_or_else(|e| json!({ "error": e.to_string() }));
            std::fs::write(out, v.to_string()).expect("write");
        };
        match sides {
            None => one(&png, &out),
            Some([a, b]) => {
                one(&a.png, &Path::new(&page).with_extension("a.read.json"));
                one(&b.png, &Path::new(&page).with_extension("b.read.json"));
            }
        }
        println!("{page} {:.1} s", t.elapsed().as_secs_f64());
    }
}
