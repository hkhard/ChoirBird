//! PERF-04 (P1): a recording's bar anchors bend the score clock, so that the
//! score is in step with the recording (docs/spikes/recording-sync.md).

use cantor_score::parse_musicxml;
use cantor_timeline::{build_timemap, Anchor, Timemap};

/// Four bars of 4/4 at 120 (2 s a bar), one note a bar.
fn four_bars() -> Timemap {
    let mut bars = String::new();
    for n in 1..=4 {
        let head = if n == 1 {
            r#"<attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes><direction><sound tempo="120"/></direction>"#
        } else {
            ""
        };
        bars.push_str(&format!(
            r#"<measure number="{n}">{head}<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration></note></measure>"#
        ));
    }
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P"><part-name>Tenor</part-name></score-part></part-list><part id="P">{bars}</part></score-partwise>"#
    );
    build_timemap(&parse_musicxml(xml.as_bytes()).unwrap())
}

fn a(visit: usize, track_sec: f64) -> Anchor {
    Anchor { visit, track_sec }
}

/// Track second of the start of played bar `visit`.
fn bar_on_track(tm: &Timemap, offset: f64, visit: usize) -> f64 {
    tm.seconds_at(tm.measure_starts[visit]) + offset
}

#[test]
fn perf_04_without_anchors_the_score_clock_is_untouched() {
    let tm = four_bars();
    assert_eq!(tm.following(&[]), None);
    // Anchors that name no bar of the score count as none.
    assert_eq!(tm.following(&[a(99, 3.0)]), None);
}

#[test]
fn perf_04_one_anchor_only_moves_the_recording() {
    let tm = four_bars();
    let (out, offset) = tm.following(&[a(1, 5.5)]).unwrap();
    assert_eq!(out, tm);
    // Bar 2 is at score second 2, and sounds at track second 5.5.
    assert!((offset - 3.5).abs() < 1e-9);
}

#[test]
fn perf_04_every_anchored_bar_starts_when_the_recording_says() {
    let tm = four_bars();
    // A lead-in of 1.25 s, then a slow bar, a fast bar and a slower one.
    let anchors = [a(0, 1.25), a(1, 3.75), a(2, 5.25), a(3, 7.5)];
    let (out, offset) = tm.following(&anchors).unwrap();
    for an in anchors {
        let at = bar_on_track(&out, offset, an.visit);
        // The PRD's bound is 50 ms; the map itself is exact.
        assert!((at - an.track_sec).abs() < 1e-6, "bar {} at {at}", an.visit);
    }
    // The notes moved with their bars.
    assert!((out.notes[1].sec_on + offset - 3.75).abs() < 1e-6);
    assert!((out.notes[2].sec_on + offset - 5.25).abs() < 1e-6);
    // Ticks are the score's own: only the seconds changed.
    assert_eq!(out.measure_starts, tm.measure_starts);
    assert_eq!(out.duration_ticks, tm.duration_ticks);
}

#[test]
fn perf_04_two_anchors_carry_their_tempo_to_both_ends() {
    let tm = four_bars();
    // Bars 2 and 3 are 3 s apart on the recording: 1.5 times slower.
    let (out, offset) = tm.following(&[a(1, 10.0), a(2, 13.0)]).unwrap();
    assert!((bar_on_track(&out, offset, 0) - 7.0).abs() < 1e-6);
    assert!((bar_on_track(&out, offset, 3) - 16.0).abs() < 1e-6);
    assert!((out.duration_sec - 12.0).abs() < 1e-6);
}

#[test]
fn perf_04_tempo_changes_between_anchors_keep_their_proportion() {
    let mut tm = four_bars();
    // Bar 2 at half speed in the score: bars last 2, 4, 2, 2 s.
    let (b1, b2) = (tm.measure_starts[1], tm.measure_starts[2]);
    tm.tempos = vec![(0, 120.0), (b1, 60.0), (b2, 120.0)];
    // The recording takes 12 s for the 6 s from bar 1 to bar 3.
    let (out, offset) = tm.following(&[a(0, 0.0), a(2, 12.0)]).unwrap();
    assert!((bar_on_track(&out, offset, 1) - 4.0).abs() < 1e-6);
    assert!((bar_on_track(&out, offset, 2) - 12.0).abs() < 1e-6);
}

#[test]
fn perf_04_anchors_out_of_order_or_going_backwards_are_dropped() {
    let tm = four_bars();
    let good = tm.following(&[a(0, 1.0), a(2, 6.0)]).unwrap();
    // Given unsorted, with a bar that would run backwards in time, a bar
    // twice, and one with no number.
    let messy = [a(2, 6.0), a(1, 0.5), a(0, 1.0), a(2, 9.0), a(3, f64::NAN)];
    let got = tm.following(&messy).unwrap();
    assert_eq!(got.0.tempos, good.0.tempos);
    assert!((got.1 - good.1).abs() < 1e-9);
}
