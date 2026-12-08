//! COND-22: note editing for conductors. Accidentals, durations, ties and a
//! bar check. Edits are text-level: only the addressed notes change.
use cantor_score::{bar_check, edit_note, parse_musicxml, BarIssue, NoteEdit, NoteType};

const HEAD: &str = r#"<?xml version="1.0"?><score-partwise version="4.0">
<part-list><score-part id="P1"><part-name>S</part-name></score-part></part-list>
<part id="P1">"#;
const TAIL: &str = "</part>\n</score-partwise>";

fn doc(body: &str) -> String {
    format!("{HEAD}{body}{TAIL}")
}

const ATTR: &str = "<attributes><divisions>2</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time></attributes>";

fn n(step: &str, oct: i32, dur: u32, ty: &str) -> String {
    format!("<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>{dur}</duration><voice>1</voice><type>{ty}</type><stem>up</stem></note>\n")
}

fn basic() -> String {
    doc(&format!(
        "<measure number=\"1\">{ATTR}\n{}{}{}{}</measure>\n<measure number=\"2\">\n{}{}</measure>",
        n("C", 4, 2, "quarter"),
        n("D", 4, 2, "quarter"),
        n("E", 4, 2, "quarter"),
        n("F", 4, 2, "quarter"),
        n("F", 4, 4, "half"),
        n("G", 4, 4, "half"),
    ))
}

fn midis(xml: &str, m: usize) -> Vec<Option<i32>> {
    parse_musicxml(xml.as_bytes()).unwrap().parts[0].measures[m]
        .events
        .iter()
        .map(|e| e.kind.midi())
        .collect()
}

/// Bytes before and after the changed region match the original.
fn only_changed_between(a: &str, b: &str, lo: usize, hi_from_end: usize) {
    assert_eq!(&a[..lo], &b[..lo]);
    assert_eq!(&a[a.len() - hi_from_end..], &b[b.len() - hi_from_end..]);
}

#[test]
fn cond_22_accidental_sets_alter_and_accidental_only() {
    let x = basic();
    let y = edit_note(&x, 0, 0, 1, NoteEdit::Accidental(1)).unwrap();
    assert!(y.contains("<step>D</step><alter>1</alter><octave>4</octave>"));
    assert!(y.contains("<type>quarter</type><accidental>sharp</accidental><stem>up</stem>"));
    assert_eq!(midis(&y, 0), vec![Some(60), Some(63), Some(64), Some(65)]);
    // Flat replaces the sharp; natural removes alter but keeps a sign.
    let z = edit_note(&y, 0, 0, 1, NoteEdit::Accidental(-2)).unwrap();
    assert!(z.contains("<alter>-2</alter>"));
    assert!(z.contains("<accidental>flat-flat</accidental>"));
    assert_eq!(z.matches("<accidental>").count(), 1);
    let w = edit_note(&z, 0, 0, 1, NoteEdit::Accidental(0)).unwrap();
    assert!(!w.contains("<alter>"));
    assert!(w.contains("<accidental>natural</accidental>"));
    let v = edit_note(&w, 0, 0, 1, NoteEdit::Accidental(2)).unwrap();
    assert!(v.contains("<accidental>double-sharp</accidental>"));
    let u = edit_note(&v, 0, 0, 1, NoteEdit::Accidental(-1)).unwrap();
    assert!(u.contains("<accidental>flat</accidental>"));
    // Out of range and rests are errors.
    assert!(edit_note(&x, 0, 0, 1, NoteEdit::Accidental(3)).is_err());
    let r = edit_note(&x, 0, 0, 1, NoteEdit::Rest).unwrap();
    assert!(edit_note(&r, 0, 0, 1, NoteEdit::Accidental(1)).is_err());
}

#[test]
fn cond_22_accidental_goes_before_later_elements_when_no_type() {
    let x = doc(&format!(
        "<measure number=\"1\">{ATTR}<note><pitch><step>C</step><octave>4</octave></pitch><duration>8</duration><voice>1</voice><staff>1</staff></note></measure>"
    ));
    let y = edit_note(&x, 0, 0, 0, NoteEdit::Accidental(-1)).unwrap();
    assert!(y.contains("<voice>1</voice><accidental>flat</accidental><staff>1</staff>"));
}

#[test]
fn cond_22_duration_changes_type_dots_and_divisions() {
    let x = basic();
    let y = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::Half,
            dots: 1,
        },
    )
    .unwrap();
    assert!(
        y.contains("<duration>6</duration><voice>1</voice><type>half</type><dot/><stem>up</stem>")
    );
    let s = parse_musicxml(y.as_bytes()).unwrap();
    assert_eq!(
        s.parts[0].measures[0].events[0].duration,
        3 * cantor_score::PPQ
    );
    // Back to an eighth: dots removed.
    let z = edit_note(
        &y,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::Eighth,
            dots: 0,
        },
    )
    .unwrap();
    assert!(z.contains("<duration>1</duration><voice>1</voice><type>eighth</type><stem>up</stem>"));
    // Double dots.
    let d = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::Whole,
            dots: 2,
        },
    )
    .unwrap();
    assert!(d.contains("<duration>14</duration><voice>1</voice><type>whole</type><dot/><dot/>"));
    // A 16th is not a whole number of divisions=2.
    let bad = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::N16th,
            dots: 0,
        },
    );
    assert!(bad.is_err());
    assert!(edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::Half,
            dots: 3
        }
    )
    .is_err());
}

#[test]
fn cond_22_duration_inserts_type_when_missing_and_scales_tuplets() {
    let x = doc(&format!(
        "<measure number=\"1\">{ATTR}<note><pitch><step>C</step><octave>4</octave></pitch><duration>8</duration><voice>1</voice></note></measure>\
<measure number=\"2\"><attributes><divisions>6</divisions></attributes><note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note></measure>"
    ));
    let y = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Duration {
            kind: NoteType::Quarter,
            dots: 0,
        },
    )
    .unwrap();
    assert!(y.contains("<duration>2</duration><voice>1</voice><type>quarter</type></note>"));
    let z = edit_note(
        &x,
        0,
        1,
        0,
        NoteEdit::Duration {
            kind: NoteType::Quarter,
            dots: 0,
        },
    )
    .unwrap();
    assert!(
        z.contains("<duration>4</duration><voice>1</voice><type>quarter</type><time-modification>")
    );
}

#[test]
fn cond_22_duration_applies_to_the_whole_chord() {
    let chord = "<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>quarter</type></note>\
<note><chord/><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>quarter</type></note>\
<note><chord/><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>quarter</type></note>\
<note><pitch><step>A</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>quarter</type></note>";
    let x = doc(&format!("<measure number=\"1\">{ATTR}{chord}</measure>"));
    let e = NoteEdit::Duration {
        kind: NoteType::Half,
        dots: 0,
    };
    for target in [0, 1, 2] {
        let y = edit_note(&x, 0, 0, target, e).unwrap();
        assert_eq!(y.matches("<type>half</type>").count(), 3, "target {target}");
        assert_eq!(y.matches("<duration>4</duration>").count(), 3);
        assert!(y.contains("<step>A</step><octave>4</octave></pitch><duration>2</duration>"));
    }
}

#[test]
fn cond_22_tie_links_next_same_pitch_across_bar() {
    let x = basic();
    // F4 at the end of bar 1 to F4 at the start of bar 2.
    let y = edit_note(&x, 0, 0, 3, NoteEdit::Tie(true)).unwrap();
    assert!(y.contains("<step>F</step><octave>4</octave></pitch><duration>2</duration><tie type=\"start\"/><voice>1</voice><type>quarter</type><stem>up</stem><notations><tied type=\"start\"/></notations></note>"));
    assert!(y.contains("<duration>4</duration><tie type=\"stop\"/><voice>1</voice><type>half</type><stem>up</stem><notations><tied type=\"stop\"/></notations></note>"));
    // Idempotent.
    assert_eq!(edit_note(&y, 0, 0, 3, NoteEdit::Tie(true)).unwrap(), y);
    // C4 is followed by D4, not C4: no tie possible.
    assert!(edit_note(&x, 0, 0, 0, NoteEdit::Tie(true)).is_err());
    // Last note of the part.
    assert!(edit_note(&x, 0, 1, 1, NoteEdit::Tie(true)).is_err());
}

#[test]
fn cond_22_tie_skips_other_voices_and_uses_existing_notations() {
    let body = format!(
        "<measure number=\"1\">{ATTR}\
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>half</type><notations><fermata/></notations></note>\
<backup><duration>4</duration></backup>\
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>2</voice><type>half</type></note>\
<note><pitch><step>E</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>half</type></note>\
<note><chord/><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>half</type></note>\
</measure>"
    );
    let x = doc(&body);
    let y = edit_note(&x, 0, 0, 0, NoteEdit::Tie(true)).unwrap();
    assert!(y.contains("<notations><fermata/><tied type=\"start\"/></notations>"));
    // The voice-2 C5 is untouched; the chord member C5 of voice 1 got the stop.
    assert_eq!(y.matches("type=\"stop\"").count(), 2);
    assert!(y.contains("<chord/><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><tie type=\"stop\"/>"));
    let off = edit_note(&y, 0, 0, 0, NoteEdit::Tie(false)).unwrap();
    assert_eq!(off, x);
}

#[test]
fn cond_22_tie_off_removes_both_ends() {
    let x = basic();
    let y = edit_note(&x, 0, 0, 3, NoteEdit::Tie(true)).unwrap();
    let z = edit_note(&y, 0, 0, 3, NoteEdit::Tie(false)).unwrap();
    assert_eq!(z, x);
    // Tie off on an untied note changes nothing.
    assert_eq!(edit_note(&x, 0, 0, 0, NoteEdit::Tie(false)).unwrap(), x);
    // Rests cannot be tied.
    let r = edit_note(&x, 0, 0, 0, NoteEdit::Rest).unwrap();
    assert!(edit_note(&r, 0, 0, 0, NoteEdit::Tie(true)).is_err());
}

#[test]
fn cond_22_edits_keep_other_bytes() {
    let x = basic();
    let note_start = x.find("<note><pitch><step>D").unwrap();
    let note_end_from_end = x.len() - (x[note_start..].find("</note>").unwrap() + note_start + 7);
    for e in [
        NoteEdit::Accidental(-1),
        NoteEdit::Duration {
            kind: NoteType::Quarter,
            dots: 1,
        },
    ] {
        let y = edit_note(&x, 0, 0, 1, e).unwrap();
        only_changed_between(&x, &y, note_start, note_end_from_end);
    }
    // Bad addresses.
    assert!(edit_note(&x, 0, 5, 0, NoteEdit::Accidental(1)).is_err());
    assert!(edit_note(&x, 0, 0, 9, NoteEdit::Tie(true)).is_err());
    assert!(edit_note("<nope", 0, 0, 0, NoteEdit::Tie(true)).is_err());
}

#[test]
fn cond_22_edited_score_still_parses_and_times_build() {
    let x = basic();
    let mut y = edit_note(&x, 0, 0, 3, NoteEdit::Tie(true)).unwrap();
    y = edit_note(&y, 0, 0, 2, NoteEdit::Accidental(-1)).unwrap();
    y = edit_note(
        &y,
        0,
        1,
        1,
        NoteEdit::Duration {
            kind: NoteType::Quarter,
            dots: 0,
        },
    )
    .unwrap();
    let s = parse_musicxml(y.as_bytes()).unwrap();
    assert_eq!(s.parts[0].measures.len(), 2);
    assert_eq!(midis(&y, 0), vec![Some(60), Some(62), Some(63), Some(65)]);
    let issues = bar_check(&y).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!((issues[0].have, issues[0].want), (6, 8));
}

#[test]
fn cond_22_bar_check_flags_short_and_long_bars() {
    assert!(bar_check(&basic()).unwrap().is_empty());
    let body = format!(
        "<measure number=\"1\">{ATTR}{}{}</measure>\n<measure number=\"2\">{}{}{}<backup><duration>8</duration></backup>\
<note><rest/><duration>4</duration><voice>2</voice><staff>2</staff></note><forward><duration>4</duration><voice>2</voice><staff>2</staff></forward>\
<note><grace/><pitch><step>C</step><octave>4</octave></pitch><voice>1</voice></note></measure>\
<measure number=\"3\"><attributes><time><senza-misura/></time></attributes>{}</measure>",
        n("C", 4, 2, "quarter"),
        n("C", 4, 2, "quarter"),
        n("C", 4, 4, "half"),
        n("C", 4, 4, "half"),
        n("C", 4, 2, "quarter"),
        n("C", 4, 2, "quarter"),
    );
    let issues = bar_check(&doc(&body)).unwrap();
    assert_eq!(
        issues,
        vec![
            BarIssue {
                part: 0,
                measure: 0,
                number: "1".into(),
                voice: "1".into(),
                staff: 1,
                have: 4,
                want: 8
            },
            BarIssue {
                part: 0,
                measure: 1,
                number: "2".into(),
                voice: "1".into(),
                staff: 1,
                have: 10,
                want: 8
            },
        ]
    );
    assert!(bar_check("<x").is_err());
}

#[test]
fn cond_22_bar_check_skips_pickup() {
    let three = "<attributes><divisions>1</divisions><time><beats>3+0</beats><beat-type>4</beat-type></time></attributes>";
    let body = format!(
        "<measure number=\"0\" implicit=\"yes\">{three}{}</measure><measure number=\"1\">{}</measure><measure number=\"2\">{}{}</measure>",
        n("C", 4, 1, "quarter"),
        n("C", 4, 3, "half"),
        n("C", 4, 1, "quarter"),
        n("C", 4, 1, "quarter"),
    );
    assert!(bar_check(&doc(&body)).unwrap().is_empty());
    // Without the pickup the short last bar is reported.
    let body2 = body.replace(" implicit=\"yes\"", "");
    let issues = bar_check(&doc(&body2)).unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[1].number, "2");
    // No time signature at all: nothing to check.
    let body3 = format!(
        "<measure number=\"1\"><attributes><divisions>1</divisions></attributes>{}</measure>",
        n("C", 4, 1, "quarter")
    );
    assert!(bar_check(&doc(&body3)).unwrap().is_empty());
}
