//! LIB-10: the on-device recogniser, backed by cantor-homr (AGPL-only port
//! of homr). Only in builds with the `homr` feature.
use crate::convert::PageRecognizer;
use std::path::Path;

pub struct HomrRecognizer {
    models: cantor_homr::Models,
    /// LIB-15: the systems of the page last recognised.
    last: Vec<crate::convert::PageLayout>,
    /// LIB-10: its bars in doubt.
    doubts: Vec<crate::convert::PageDoubt>,
}

impl HomrRecognizer {
    /// Load the three models (on the worker thread: takes seconds, and the
    /// first CoreML compile after an install up to a minute).
    pub fn load(dir: &Path, cache: &Path) -> Result<Self, String> {
        let _ = std::fs::create_dir_all(cache);
        // CoreML on real Apple hardware. The iOS simulator has no Neural
        // Engine and its CoreML gives wrong segmentation masks (every page
        // came back "no staffs"), so it runs on the CPU, like the Mac tests.
        // CHOIRBIRD_HOMR_CPU=1 forces the CPU anywhere (to compare).
        let simulator = cfg!(target_abi = "sim");
        let forced_cpu = std::env::var_os("CHOIRBIRD_HOMR_CPU").is_some();
        let coreml = cfg!(any(target_os = "ios", target_os = "macos")) && !simulator && !forced_cpu;
        cantor_homr::Models::load(dir, coreml, cache)
            .map(|models| HomrRecognizer {
                models,
                last: Vec::new(),
                doubts: Vec::new(),
            })
            .map_err(|e| e.to_string())
    }
}

impl PageRecognizer for HomrRecognizer {
    fn recognize(
        &mut self,
        png: &[u8],
        scan: bool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<String, String> {
        let mut p = |_stage: &str, f: f32| progress(f);
        // Old scans read far better as clean black on white (scan_clean.rs).
        // Engraved pages must not be cleaned: thresholding loses their thin
        // grey system lines, so piano and choir staves come apart.
        // CHOIRBIRD_HOMR_RAW=1 skips it (to compare).
        let cleaned;
        let page = if !scan || std::env::var_os("CHOIRBIRD_HOMR_RAW").is_some() {
            png
        } else {
            cleaned = crate::scan_clean::clean_png(png, 12)?;
            &cleaned[..]
        };
        let read = cantor_homr::recognize_page_with_layout(&mut self.models, page, &mut p)
            .map_err(|e| e.to_string())?;
        self.doubts = read
            .doubts
            .iter()
            .map(|d| crate::convert::PageDoubt {
                part: d.part,
                staff: d.staff,
                measure: d.measure,
            })
            .collect();
        self.last = read
            .systems
            .into_iter()
            .map(|s| crate::convert::PageLayout {
                x0: s.x0,
                x1: s.x1,
                y0: s.y0,
                y1: s.y1,
                barlines: s.barlines,
            })
            .collect();
        Ok(read.xml)
    }

    fn sides(&mut self, png: &[u8]) -> Result<Vec<(Vec<u8>, f64, f64)>, String> {
        let sides = cantor_homr::spread::sides(&mut self.models, png).map_err(|e| e.to_string())?;
        Ok(sides
            .into_iter()
            .flatten()
            .map(|s| (s.png, s.x0, s.x1))
            .collect())
    }

    fn layout(&mut self) -> Vec<crate::convert::PageLayout> {
        std::mem::take(&mut self.last)
    }

    fn doubts(&mut self) -> Vec<crate::convert::PageDoubt> {
        std::mem::take(&mut self.doubts)
    }
}

/// LIB-10 on the Mac with the real pieces: CoreGraphics renders the public
/// Lacrymosa PDF, homr reads every page, and the queue writes a MusicXML
/// our parser reads. Slow (about 10 s a page) and needs the models:
/// `cargo test --features homr-host --release --lib lib_10_real -- --ignored`.
#[cfg(all(test, any(target_os = "ios", target_os = "macos")))]
mod lib_10_real {
    use super::*;
    use crate::apple_convert::CgPdfPages;
    use crate::convert::{Converter, Job, JobEvent};
    use std::time::{Duration, Instant};

    #[test]
    #[ignore]
    fn lib_10_real_lacrymosa_pdf_converts_on_the_mac() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let models = root.join("models/homr");
        let src = root.join(
            "fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf",
        );
        let dir = std::env::temp_dir().join(format!("cb-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("lacrymosa.pdf");
        std::fs::copy(&src, &pdf).unwrap();
        let cache = dir.join("coreml");
        let (tx, rx) = std::sync::mpsc::channel();
        let c = Converter::start(
            move || HomrRecognizer::load(&models, &cache),
            CgPdfPages::default(),
            move |e| {
                let _ = tx.send(e);
            },
        );
        let t = Instant::now();
        let mut most = 0.0f64;
        c.submit(Job {
            id: "1:lacrymosa".into(),
            title: "Lacrymosa".into(),
            pdf: pdf.clone(),
        });
        loop {
            let e = rx.recv_timeout(Duration::from_secs(600)).expect("event");
            most = most.max(crate::resident_mb());
            match e {
                JobEvent::Progress { page, pages, .. } => eprintln!(
                    "page {}/{pages} at {:.1} s",
                    page + 1,
                    t.elapsed().as_secs_f32()
                ),
                JobEvent::Done { measures, .. } => {
                    eprintln!(
                        "done: {measures} measures in {:.1} s",
                        t.elapsed().as_secs_f32()
                    );
                    assert!(measures > 10, "{measures}");
                    break;
                }
                JobEvent::Failed { error, .. } => panic!("failed: {error}"),
            }
        }
        // iOS ends the app at about 3.3 GB on an iPhone 16.
        eprintln!("most memory: {most:.0} MB");
        assert!(most < 2200.0, "{most:.0} MB");
        let xml = std::fs::read(dir.join("lacrymosa.musicxml")).expect("written beside the PDF");
        let score = cantor_score::parse_score_file(&xml).expect("parses");
        eprintln!(
            "parts: {:?}",
            score
                .parts
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        );
        assert!(score.parts.len() >= 4);
    }
}

/// Local check with a private forScore file (never committed):
/// `CHOIRBIRD_4SC=/path/x.4sc cargo test --features homr-host --release --lib
/// lib_10_private_4sc -- --ignored --nocapture`. Imports it as the app does,
/// converts the PDF, and checks the shown title is the same before and after.
#[cfg(all(test, any(target_os = "ios", target_os = "macos")))]
mod lib_10_private {
    use super::*;
    use crate::apple_convert::CgPdfPages;
    use crate::convert::{Converter, Job, JobEvent};
    use std::time::{Duration, Instant};

    #[test]
    #[ignore]
    fn lib_10_private_4sc_converts_and_keeps_its_name() {
        let Ok(src) = std::env::var("CHOIRBIRD_4SC") else {
            eprintln!("skipped: set CHOIRBIRD_4SC");
            return;
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let d = std::env::temp_dir().join(format!("cb-4sc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let paths = crate::Paths {
            scores: d.join("bundled"),
            user: d.join("user"),
            soundfont: d.join("sf2"),
        };
        std::fs::create_dir_all(&paths.user).unwrap();
        std::fs::create_dir_all(&paths.scores).unwrap();
        let name = Path::new(&src).file_name().unwrap();
        std::fs::copy(&src, paths.user.join(name)).unwrap();
        // A .4sc is imported by the sweep; a PDF is already a library score.
        let ids = if src.ends_with(".pdf") {
            let stem = Path::new(&src).file_stem().unwrap().to_string_lossy();
            vec![format!("1:{stem}")]
        } else {
            crate::sweep_incoming(&paths)
        };
        eprintln!("imported {ids:?}");
        assert_eq!(ids.len(), 1);
        let id = ids[0].clone();
        let title = |p: &crate::Paths| crate::display_title(p, &id);
        let before = title(&paths);
        eprintln!("title before: {before:?}");
        let e = paths.entry(&id).unwrap();
        let pdf = e.dir.join(e.pdf_file.unwrap());
        let models = root.join("models/homr");
        let cache = d.join("coreml");
        let (tx, rx) = std::sync::mpsc::channel();
        let c = Converter::start(
            move || HomrRecognizer::load(&models, &cache),
            CgPdfPages::default(),
            move |e| {
                let _ = tx.send(e);
            },
        );
        let t = Instant::now();
        c.submit(Job {
            id: id.clone(),
            title: before.clone().unwrap_or_default(),
            pdf,
        });
        let mut seen = 0;
        loop {
            let e = rx.recv_timeout(Duration::from_secs(900)).expect("event");
            if let JobEvent::Progress { fraction, .. } = &e {
                let (s, mb) = (t.elapsed().as_secs_f32(), crate::resident_mb());
                eprintln!("{:.1} % at {s:.1} s: {mb:.0} MB", fraction * 100.0);
            }
            match e {
                JobEvent::Progress { page, pages, .. } if page != seen => {
                    seen = page;
                    eprintln!("page {page}/{pages} at {:.1} s", t.elapsed().as_secs_f32());
                }
                JobEvent::Progress { .. } => {}
                JobEvent::Done { measures, .. } => {
                    eprintln!(
                        "done: {measures} measures in {:.1} s",
                        t.elapsed().as_secs_f32()
                    );
                    break;
                }
                JobEvent::Failed { error, .. } => panic!("failed: {error}"),
            }
        }
        let after = title(&paths);
        eprintln!("title after: {after:?}");
        let e = paths.entry(&id).unwrap();
        assert!(e.score_file.is_some(), "paired with the new MusicXML");
        let xml = std::fs::read(e.dir.join(e.score_file.unwrap())).unwrap();
        let s = cantor_score::parse_score_file(&xml).unwrap();
        eprintln!(
            "parts: {:?}",
            s.parts
                .iter()
                .map(|p| (p.name.clone(), p.measures.len()))
                .collect::<Vec<_>>()
        );
        if let Ok(keep) = std::env::var("CHOIRBIRD_KEEP") {
            std::fs::write(keep, &xml).unwrap();
        }
        assert_eq!(before, after, "the name must not change");
    }

    /// LIB-15 on a real PDF: the bar map written beside it. The PDF is
    /// `CHOIRBIRD_REAL_PDF` (default: the public Lacrymosa); the output folder
    /// is printed and kept. Prints systems with exact and estimated bars.
    /// `CHOIRBIRD_REAL_PDF="scores/EP 69 noter ackord.pdf" cargo test
    /// --features homr-host --release --lib lib_15_real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn lib_15_real_pdf_bar_map() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let models = root.join("models/homr");
        let src = std::env::var("CHOIRBIRD_REAL_PDF").map_or_else(
            |_| root.join("fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf"),
            |p| if Path::new(&p).is_absolute() { p.into() } else { root.join(p) },
        );
        let dir = std::env::temp_dir().join(format!("cb-lib15-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("score.pdf");
        std::fs::copy(&src, &pdf).unwrap();
        let cache = dir.join("coreml");
        let (tx, rx) = std::sync::mpsc::channel();
        let c = Converter::start(
            move || HomrRecognizer::load(&models, &cache),
            CgPdfPages::default(),
            move |e| {
                let _ = tx.send(e);
            },
        );
        c.submit(Job {
            id: "1:score".into(),
            title: "Score".into(),
            pdf: pdf.clone(),
        });
        let measures = loop {
            match rx.recv_timeout(Duration::from_secs(1200)).expect("event") {
                JobEvent::Done { measures, .. } => break measures,
                JobEvent::Failed { error, .. } => panic!("failed: {error}"),
                _ => {}
            }
        };
        eprintln!("output: {}", dir.display());
        eprintln!("measures in the MusicXML: {measures}");
        let map = dir.join("score.measures.json");
        let Ok(b) = std::fs::read(&map) else {
            eprintln!("no bar map written (systems and measures did not line up)");
            return;
        };
        let v: Vec<serde_json::Value> = serde_json::from_slice(&b).unwrap();
        let exact = v.iter().filter(|x| x["fit"] == "exact").count();
        eprintln!(
            "bar map: {} bars, {exact} exact, {} estimated",
            v.len(),
            v.len() - exact
        );
        assert_eq!(v.len(), measures);
    }
}
