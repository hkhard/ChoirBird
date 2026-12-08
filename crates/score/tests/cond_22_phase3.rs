//! COND-22 phase 3: insert, chord add, delete, time change and lyrics.
//! Text-level edits: only the addressed elements change.
use cantor_score::{
    bar_check, edit_lyric, edit_note, parse_musicxml, NoteEdit, NoteType, Pitch, Step,
};

const HEAD: &str = r#"<?xml version="1.0"?><score-partwise version="4.0">
<part-list><score-part id="P1"><part-name>S</part-name></score-part><score-part id="P2"><part-name>A</part-name></score-part></part-list>
"#;

fn attr(fifths: i32, beats: u32) -> String {
    format!("<attributes><divisions>2</divisions><key><fifths>{fifths}</fifths></key><time><beats>{beats}</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>")
}

fn n(step: &str, oct: i32, dur: u32, ty: &str, extra: &str) -> String {
    format!("  <note>{extra}<pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>{dur}</duration><voice>2</voice><type>{ty}</type><staff>1</staff></note>\n")
}

fn part(id: &str, fifths: i32, m1: &str, m2: &str) -> String {
    format!(
        "<part id=\"{id}\"><measure number=\"1\">{}\n{m1}</measure>\n<measure number=\"2\">\n{m2}</measure></part>\n",
        attr(fifths, 4)
    )
}

fn four(extra0: &str) -> String {
    format!(
        "{}{}{}{}",
        n("C", 4, 2, "quarter", extra0),
        n("D", 4, 2, "quarter", ""),
        n("E", 4, 2, "quarter", ""),
        n("F", 4, 2, "quarter", "")
    )
}

fn doc(p1: &str, p2: &str) -> String {
    format!("{HEAD}{p1}{p2}</score-partwise>")
}

fn basic() -> String {
    let m2 = format!("{}{}", n("G", 4, 4, "half", ""), n("A", 4, 4, "half", ""));
    doc(
        &part("P1", 2, &four(""), &m2),
        &part("P2", 0, &four(""), &m2),
    )
}

fn chordy() -> String {
    // C4+E4 chord, then D, E, F.
    let m1 = format!(
        "{}{}{}{}{}",
        n("C", 4, 2, "quarter", ""),
        n("E", 4, 2, "quarter", "<chord/>"),
        n("D", 4, 2, "quarter", ""),
        n("E", 4, 2, "quarter", ""),
        n("F", 4, 2, "quarter", "")
    );
    let m2 = format!("{}{}", n("G", 4, 4, "half", ""), n("A", 4, 4, "half", ""));
    doc(&part("P1", 2, &m1, &m2), &part("P2", 0, &four(""), &m2))
}

fn p(step: Step, alter: i32, octave: i32) -> Pitch {
    Pitch {
        step,
        alter,
        octave,
    }
}

/// Bytes before `a` and after `b` (from the end) are unchanged.
fn same_outside(old: &str, new: &str, a: usize, b_from_end: usize) {
    assert_eq!(&old[..a], &new[..a]);
    assert_eq!(
        &old[old.len() - b_from_end..],
        &new[new.len() - b_from_end..]
    );
}

fn nth_note(xml: &str, part: usize, measure: usize, note: usize) -> String {
    let p = xml.match_indices("<part id").nth(part).unwrap().0;
    let m = p + xml[p..].match_indices("<measure").nth(measure).unwrap().0;
    let s = m + xml[m..].match_indices("<note>").nth(note).unwrap().0;
    let e = s + xml[s..].find("</note>").unwrap() + 7;
    xml[s..e].to_string()
}

#[test]
fn cond_22_insert_after_chord_uses_voice_staff_and_key() {
    let x = chordy();
    // Address the chord head: insert goes after the E chord member. Key D (F#, C#).
    let ins = NoteEdit::Insert {
        pitch: Some(p(Step::F, 0, 4)),
        kind: NoteType::Eighth,
        dots: 0,
    };
    let y = edit_note(&x, 0, 0, 0, ins).unwrap();
    let new = nth_note(&y, 0, 0, 2);
    assert_eq!(new, "<note><pitch><step>F</step><alter>1</alter><octave>4</octave></pitch><duration>1</duration><voice>2</voice><type>eighth</type><staff>1</staff></note>");
    // Indented like neighbours.
    assert!(y.contains("</note>\n  <note><pitch><step>F</step><alter>1</alter>"));
    // Addressing the chord member gives the same result.
    assert_eq!(edit_note(&x, 0, 0, 1, ins).unwrap(), y);
    // A dotted eighth at 2 divisions is not integral.
    assert!(edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Insert {
            pitch: None,
            kind: NoteType::Eighth,
            dots: 1
        }
    )
    .is_err());
}

#[test]
fn cond_22_insert_rest() {
    let x = basic();
    let y = edit_note(
        &x,
        1,
        1,
        1,
        NoteEdit::Insert {
            pitch: None,
            kind: NoteType::Quarter,
            dots: 0,
        },
    )
    .unwrap();
    assert_eq!(
        nth_note(&y, 1, 1, 2),
        "<note><rest/><duration>2</duration><voice>2</voice><type>quarter</type><staff>1</staff></note>"
    );
}

#[test]
fn cond_22_chord_add_copies_duration_and_tuplet() {
    let tm = "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>";
    let note = format!("  <note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>eighth</type>{tm}<stem>up</stem><beam number=\"1\">begin</beam></note>\n");
    let m1 = format!("{note}{note}{note}{}", n("E", 4, 2, "quarter", ""));
    let x = doc(&part("P1", 0, &m1, ""), &part("P2", 0, &four(""), ""));
    let y = edit_note(&x, 0, 0, 1, NoteEdit::ChordAdd(p(Step::E, -1, 4))).unwrap();
    assert_eq!(
        nth_note(&y, 0, 0, 2),
        format!("<note><chord/><pitch><step>E</step><alter>-1</alter><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>eighth</type>{tm}</note>")
    );
    // Rest: error.
    let r = edit_note(&x, 0, 0, 0, NoteEdit::Rest).unwrap();
    assert!(edit_note(&r, 0, 0, 0, NoteEdit::ChordAdd(p(Step::E, 0, 4))).is_err());
}

#[test]
fn cond_22_delete_chord_head_promotes_next_member() {
    let x = chordy();
    let y = edit_note(&x, 0, 0, 0, NoteEdit::Delete).unwrap();
    let head = nth_note(&y, 0, 0, 0);
    assert!(head.contains("<step>E</step>") && !head.contains("<chord/>"));
    assert!(bar_check(&y).unwrap().is_empty());
    // Deleting the member keeps the head.
    let z = edit_note(&x, 0, 0, 1, NoteEdit::Delete).unwrap();
    assert!(nth_note(&z, 0, 0, 0).contains("<step>C</step>"));
    assert!(nth_note(&z, 0, 0, 1).contains("<step>D</step>"));
    assert!(bar_check(&z).unwrap().is_empty());
}

#[test]
fn cond_22_delete_single_note_and_its_ties() {
    // E tied into F? use same pitch: C C C with ties C1->C2->C3.
    let s = |t: &str| format!("<tie type=\"{t}\"/>");
    let note = |ties: &str, tied: &str| {
        format!("  <note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration>{ties}<voice>1</voice><type>quarter</type><notations>{tied}</notations></note>\n")
    };
    let m1 = format!(
        "{}{}{}{}",
        note(&s("start"), "<tied type=\"start\"/>"),
        note(
            &format!("{}{}", s("stop"), s("start")),
            "<tied type=\"stop\"/><tied type=\"start\"/>"
        ),
        note(&s("stop"), "<tied type=\"stop\"/>"),
        n("F", 4, 2, "quarter", "")
    );
    let x = doc(&part("P1", 0, &m1, ""), &part("P2", 0, &four(""), ""));
    let y = edit_note(&x, 0, 0, 1, NoteEdit::Delete).unwrap();
    assert_eq!(y.matches("<note>").count(), x.matches("<note>").count() - 1);
    assert!(!y.contains("tie"), "{y}");
    let issues = bar_check(&y).unwrap();
    assert!(issues
        .iter()
        .any(|i| i.voice == "1" && (i.have, i.want) == (4, 8)));
}

#[test]
fn cond_22_time_change_in_all_parts_creates_attributes() {
    let x = basic();
    let y = edit_note(
        &x,
        0,
        1,
        0,
        NoteEdit::Time {
            beats: 3,
            beat_type: 4,
        },
    )
    .unwrap();
    assert_eq!(
        y.matches("<measure number=\"2\">\n  <attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>\n  <note>")
            .count(),
        2
    );
    // With a <print> first, attributes go after it.
    let z = x.replace(
        "<measure number=\"2\">\n",
        "<measure number=\"2\"><print new-system=\"yes\"/>\n",
    );
    let z = edit_note(
        &z,
        1,
        1,
        9,
        NoteEdit::Time {
            beats: 3,
            beat_type: 4,
        },
    )
    .unwrap();
    assert_eq!(
        z.matches("<print new-system=\"yes\"/><attributes><time><beats>3</beats>")
            .count(),
        2
    );
    for bad in [(0, 4), (3, 0), (3, 3), (3, 128)] {
        assert!(edit_note(
            &x,
            0,
            1,
            0,
            NoteEdit::Time {
                beats: bad.0,
                beat_type: bad.1
            }
        )
        .is_err());
    }
}

#[test]
fn cond_22_time_change_replaces_existing_time() {
    let x = basic();
    let y = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Time {
            beats: 6,
            beat_type: 8,
        },
    )
    .unwrap();
    assert_eq!(y.matches("<key><fifths>").count(), 2);
    assert_eq!(
        y.matches("<time><beats>6</beats><beat-type>8</beat-type></time><clef>")
            .count(),
        2
    );
    assert!(!y.contains("<beats>4</beats>"));
    // Attributes without time: inserted after key, before clef.
    let x2 = x.replace("<time><beats>4</beats><beat-type>4</beat-type></time>", "");
    let y2 = edit_note(
        &x2,
        0,
        0,
        0,
        NoteEdit::Time {
            beats: 2,
            beat_type: 2,
        },
    )
    .unwrap();
    assert_eq!(
        y2.matches("</key><time><beats>2</beats><beat-type>2</beat-type></time><clef>")
            .count(),
        2
    );
}

#[test]
fn cond_22_lyric_set_replace_and_remove() {
    let x = basic();
    let y = edit_lyric(&x, 0, 0, 1, 1, "Glo", Some("begin")).unwrap();
    assert!(nth_note(&y, 0, 0, 1).ends_with("<staff>1</staff><lyric number=\"1\"><syllabic>begin</syllabic><text>Glo</text></lyric></note>"));
    let y = edit_lyric(&y, 0, 0, 1, 2, "Ky", None).unwrap();
    let y = edit_lyric(&y, 0, 0, 1, 1, "Ri", Some("single")).unwrap();
    assert!(nth_note(&y, 0, 0, 1).ends_with("<lyric number=\"1\"><syllabic>single</syllabic><text>Ri</text></lyric><lyric number=\"2\"><text>Ky</text></lyric></note>"));
    let ev = &parse_musicxml(y.as_bytes()).unwrap().parts[0].measures[0].events[1];
    assert!(format!("{ev:?}").contains("Ri"));
    let y = edit_lyric(&y, 0, 0, 1, 1, "", None).unwrap();
    let y = edit_lyric(&y, 0, 0, 1, 2, "", None).unwrap();
    assert_eq!(y, x);
    let r = edit_note(&x, 0, 0, 0, NoteEdit::Rest).unwrap();
    assert!(edit_lyric(&r, 0, 0, 0, 1, "a", None).is_err());
    assert!(edit_lyric(&x, 0, 0, 0, 1, "a", Some("bogus")).is_err());
}

#[test]
fn cond_22_lyric_escapes_text() {
    let x = basic();
    let y = edit_lyric(&x, 0, 0, 0, 1, "a<b & \"c\"", None).unwrap();
    assert!(y.contains("<text>a&lt;b &amp; &quot;c&quot;</text>"));
    parse_musicxml(y.as_bytes()).unwrap();
}

#[test]
fn cond_22_phase3_edits_keep_other_bytes() {
    let x = basic();
    let start = x.match_indices("<note>").nth(1).unwrap().0;
    let end = x[start..].find("</note>").unwrap() + start + 7;
    let tail = x.len() - end;
    let edits = [
        NoteEdit::Insert {
            pitch: Some(p(Step::A, 0, 4)),
            kind: NoteType::Quarter,
            dots: 0,
        },
        NoteEdit::ChordAdd(p(Step::A, 0, 4)),
        NoteEdit::Delete,
    ];
    for e in edits {
        let y = edit_note(&x, 0, 0, 1, e).unwrap();
        same_outside(&x, &y, x[..start].trim_end().len(), tail);
    }
    let y = edit_lyric(&x, 0, 0, 1, 1, "x", None).unwrap();
    same_outside(&x, &y, start, tail);
}

#[test]
fn cond_22_phase3_results_parse_and_bar_check_sees_the_change() {
    let x = basic();
    assert!(bar_check(&x).unwrap().is_empty());
    let ins = edit_note(
        &x,
        0,
        0,
        3,
        NoteEdit::Insert {
            pitch: Some(p(Step::B, 0, 4)),
            kind: NoteType::Quarter,
            dots: 0,
        },
    )
    .unwrap();
    parse_musicxml(ins.as_bytes()).unwrap();
    let i = bar_check(&ins).unwrap();
    assert_eq!((i.len(), i[0].have, i[0].want), (1, 10, 8));
    let del = edit_note(&x, 1, 1, 0, NoteEdit::Delete).unwrap();
    parse_musicxml(del.as_bytes()).unwrap();
    let i = bar_check(&del).unwrap();
    assert_eq!((i.len(), i[0].part, i[0].have, i[0].want), (1, 1, 4, 8));
    let t = edit_note(
        &x,
        0,
        0,
        0,
        NoteEdit::Time {
            beats: 3,
            beat_type: 4,
        },
    )
    .unwrap();
    let s = parse_musicxml(t.as_bytes()).unwrap();
    assert_eq!(s.parts.len(), 2);
    let i = bar_check(&t).unwrap();
    // Every bar in both parts is now 8 against 6.
    assert_eq!(i.len(), 4);
    assert!(i.iter().all(|b| b.have == 8 && b.want == 6));
}

/// The phase 3 edits on a public four-voice fixture (two staves, voices
/// joined by <backup>): every result still parses, and the bar check sees
/// exactly the bar the edit made wrong. COND_22_DUMP=<dir> writes the
/// results, to engrave them with Verovio by hand.
#[test]
fn cond_22_phase3_edits_on_a_four_voice_chorale() {
    let src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/musicxml/satb_chorale_24.musicxml"
    ))
    .unwrap();
    assert!(bar_check(&src).unwrap().is_empty());
    let a4 = p(Step::A, 0, 4);
    let edits: [(&str, NoteEdit); 4] = [
        (
            "insert",
            NoteEdit::Insert {
                pitch: Some(a4),
                kind: NoteType::Quarter,
                dots: 0,
            },
        ),
        ("chord", NoteEdit::ChordAdd(p(Step::C, 0, 5))),
        ("delete", NoteEdit::Delete),
        (
            "time",
            NoteEdit::Time {
                beats: 3,
                beat_type: 4,
            },
        ),
    ];
    let dump = std::env::var("COND_22_DUMP").ok();
    for (name, e) in edits {
        // Bar 2, the second note of voice 1 (soprano).
        let out = edit_note(&src, 0, 1, 1, e).unwrap();
        parse_musicxml(out.as_bytes()).unwrap_or_else(|err| panic!("{name}: {err}"));
        let bad: Vec<(usize, String)> = bar_check(&out)
            .unwrap()
            .into_iter()
            .map(|b| (b.measure, b.voice))
            .collect();
        match name {
            // One more quarter in voice 1 of bar 2; one less after a delete.
            "insert" | "delete" => assert_eq!(bad, vec![(1, "1".to_string())], "{name}"),
            // A chord note takes no time.
            "chord" => assert!(bad.is_empty(), "{name}: {bad:?}"),
            // 4/4 bars under 3/4 from bar 2 on: every voice of every later bar.
            _ => {
                assert!(
                    !bad.is_empty() && bad.iter().all(|(m, _)| *m >= 1),
                    "{name}: {bad:?}"
                );
                assert!(bad.iter().any(|(m, _)| *m == 1));
            }
        }
        if let Some(d) = &dump {
            std::fs::write(format!("{d}/{name}.musicxml"), &out).unwrap();
        }
    }
    let out = edit_lyric(&src, 0, 1, 1, 2, "Ky & rie", Some("begin")).unwrap();
    parse_musicxml(out.as_bytes()).unwrap();
    assert!(out.contains("Ky &amp; rie"));
    assert_eq!(
        out.matches("<lyric").count(),
        src.matches("<lyric").count() + 1
    );
    if let Some(d) = &dump {
        std::fs::write(format!("{d}/lyric.musicxml"), &out).unwrap();
    }
}
