//! LIB-06 (homr port, stage 7): on synthetic token cases which use what
//! the Lacrymosa page does not (marked and unmarked triplets, repeats,
//! voltas, dynamics, grace notes, ties, two voices on a staff, a clef change
//! in a chord, multi-measure and measure rests, no time signature), the
//! clean-up and MusicXML writer give byte for byte what homr 0.7.1 gives,
//! except for two repeat faults we fixed (`with_our_repeats`).
//! The references come from `tools/omr/homr_port/musicxml_cases.py`.
use std::path::Path;

use cantor_homr::musicxml::{clean_up_voice, generate_from_parts, Sym};

#[derive(serde::Deserialize)]
struct Case {
    voices: Vec<Vec<String>>,
    musicxml: String,
}

/// What homr should have written for a repeat, where we differ on purpose:
/// a start sign that opens a line adds no empty bar, it sits on the left edge
/// of its bar, and so the end sign of a one-bar repeat is not lost.
fn with_our_repeats(homr: &str) -> String {
    const RIGHT: &str = "<barline location=\"right\"><repeat direction=\"forward\" /></barline>";
    const LEFT: &str = "<barline location=\"left\"><repeat direction=\"forward\" /></barline>";
    const END: &str = "<barline location=\"right\"><repeat direction=\"backward\" /></barline>";
    let empty_bar = format!("</measure><measure number=\"2\">{RIGHT}");
    if !homr.contains(&empty_bar) {
        assert!(!homr.contains(RIGHT), "a new case needs its own edits here");
        return homr.to_string();
    }
    let mut out = homr
        .replace(&empty_bar, LEFT)
        .replace(
            "</measure><measure number=\"3\">",
            &format!("{END}</measure><measure number=\"3\">"),
        )
        .replace(RIGHT, LEFT);
    for n in 3..=9 {
        out = out.replace(
            &format!("<measure number=\"{n}\">"),
            &format!("<measure number=\"{}\">", n - 1),
        );
    }
    out
}

#[test]
fn lib_06_homr_musicxml_cases_match_python() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/omr/homr_musicxml_cases.json");
    let cases: std::collections::BTreeMap<String, Case> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(cases.len() >= 6);
    let mut failed = Vec::new();
    for (name, case) in &cases {
        let parts: Vec<Vec<Sym>> = case
            .voices
            .iter()
            .map(|v| clean_up_voice(&v.iter().map(|t| Sym::parse(t)).collect::<Vec<_>>()))
            .collect();
        let ours = generate_from_parts(&parts);
        let want = with_our_repeats(&case.musicxml);
        if ours != want {
            let at = ours
                .bytes()
                .zip(want.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(ours.len().min(want.len()));
            let from = at.saturating_sub(200);
            eprintln!(
                "{name}: differs at byte {at}\n ours: {}\n homr: {}",
                &ours[from..(at + 200).min(ours.len())],
                &want[from..(at + 200).min(want.len())]
            );
            failed.push(name.clone());
        }
        cantor_score::parse_score_file(ours.as_bytes())
            .unwrap_or_else(|e| panic!("{name}: our parser rejects it: {e}"));
    }
    assert!(failed.is_empty(), "differ from homr: {failed:?}");
}
