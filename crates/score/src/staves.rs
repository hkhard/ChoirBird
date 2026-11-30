//! LIB-13: what the staves of a recognised score are. Note recognition
//! (LIB-10) sees staves and clefs, not instruments: a song with a guitar
//! staff comes out as one "Piano" part with two treble staves. [`staves`]
//! lists the staves top to bottom; [`apply_staff_layout`] rewrites the
//! MusicXML so each group of staves becomes its own part with a name, a
//! General MIDI program and, for guitar or a tenor's treble clef, sounding an
//! octave lower (`<transpose>` plus an "8" under the clef).
//!
//! The UI holds the defaults (song + piano, SATB, ...) and the custom
//! choice; this module only reads and writes the file.

use crate::dom::{self, Element};

/// One staff of the score, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffInfo {
    /// Part name in the file.
    pub part: String,
    /// Clef sign of the staff's first clef: "G", "F", "C" or "percussion".
    pub clef: String,
    /// `<clef-octave-change>`: -1 for a treble clef with an 8 under it.
    pub clef_octave: i32,
}

/// What one staff becomes. Neighbouring staves with the same `name` form one
/// part (the two staves of a piano).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffRole {
    pub name: String,
    /// General MIDI program, 0-based (`None`: a voice, sung).
    pub program: Option<u8>,
    /// Sounds an octave lower than written (guitar, tenor in treble clef).
    pub octave_down: bool,
}

fn parse(xml: &str) -> Result<Element, String> {
    dom::parse(xml.as_bytes()).map_err(|e| e.to_string())
}

fn num(e: &Element, name: &str) -> i64 {
    e.child_text(name).and_then(|t| t.parse().ok()).unwrap_or(0)
}

/// Number of staves in a part: `<staves>`, or the highest `<staff>` used.
fn staff_count(part: &Element) -> u32 {
    let mut n = 1u32;
    for m in part.children("measure") {
        for c in &m.children {
            if c.name == "attributes" {
                n = n.max(num(c, "staves") as u32);
            }
            if c.name == "note" || c.name == "direction" || c.name == "harmony" {
                n = n.max(num(c, "staff") as u32);
            }
        }
    }
    n
}

fn part_names(root: &Element) -> Vec<(String, String)> {
    root.child("part-list")
        .map(|pl| {
            pl.children("score-part")
                .map(|sp| {
                    (
                        sp.attr("id").unwrap_or("").to_string(),
                        sp.child_text("part-name").unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The first clef of each staff of a part: (sign, octave change).
fn first_clefs(part: &Element, staves: u32) -> Vec<(String, i32)> {
    let mut out: Vec<Option<(String, i32)>> = vec![None; staves as usize];
    for m in part.children("measure") {
        for a in m.children("attributes") {
            for c in a.children("clef") {
                let k = c
                    .attr("number")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1u32);
                if let Some(slot) = out.get_mut(k as usize - 1) {
                    if slot.is_none() {
                        *slot = Some((
                            c.child_text("sign").unwrap_or("G").to_string(),
                            num(c, "clef-octave-change") as i32,
                        ));
                    }
                }
            }
        }
    }
    out.into_iter()
        .map(|c| c.unwrap_or(("G".into(), 0)))
        .collect()
}

/// The staves of a score, top to bottom (parts in file order).
pub fn staves(xml: &str) -> Result<Vec<StaffInfo>, String> {
    let root = parse(xml)?;
    let names = part_names(&root);
    let mut out = Vec::new();
    for part in root.children("part") {
        let id = part.attr("id").unwrap_or("");
        let name = names
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_default();
        let n = staff_count(part);
        for (clef, clef_octave) in first_clefs(part, n) {
            out.push(StaffInfo {
                part: name.clone(),
                clef,
                clef_octave,
            });
        }
    }
    Ok(out)
}

/// An element of a source measure with its onset (in the measure's
/// divisions), its staff and an order key.
struct Item {
    start: i64,
    staff: u32,
    lane: u32,
    seq: usize,
    el: Element,
    /// Advances time (a note that is not a chord tone or grace note).
    dur: i64,
}

/// Split a source measure into timed items; attributes, barlines and
/// prints come back separately.
fn items(m: &Element) -> (Vec<Item>, Vec<Element>, Vec<Element>, Vec<Element>) {
    let (mut t, mut last_start) = (0i64, 0i64);
    let mut out = Vec::new();
    let (mut attrs, mut front, mut back) = (Vec::new(), Vec::new(), Vec::new());
    for (seq, c) in m.children.iter().enumerate() {
        match c.name.as_str() {
            "note" => {
                let chord = c.child("chord").is_some();
                let grace = c.child("grace").is_some();
                let d = if grace { 0 } else { num(c, "duration") };
                let start = if chord { last_start } else { t };
                if !chord {
                    last_start = t;
                    t += d;
                }
                out.push(Item {
                    start,
                    staff: num(c, "staff").max(1) as u32,
                    lane: 100 + num(c, "voice").max(1) as u32,
                    seq,
                    el: c.clone(),
                    dur: if chord { 0 } else { d },
                });
            }
            "backup" => t -= num(c, "duration"),
            "forward" => t += num(c, "duration"),
            "direction" | "harmony" | "figured-bass" => out.push(Item {
                start: t,
                // 0: no staff given (belongs to the part's first staff).
                staff: num(c, "staff") as u32,
                lane: 0,
                seq,
                el: c.clone(),
                dur: 0,
            }),
            "attributes" => attrs.push(c.clone()),
            "barline" if c.attr("location") == Some("left") => front.push(c.clone()),
            "barline" => back.push(c.clone()),
            "print" => front.push(c.clone()),
            _ => back.push(c.clone()),
        }
    }
    (out, attrs, front, back)
}

fn set_child_text(e: &mut Element, name: &str, text: &str) {
    match e.children.iter_mut().find(|c| c.name == name) {
        Some(c) => c.text = text.into(),
        None => e.children.push(Element::with_text(name, text)),
    }
}

/// One output measure for a group of source staves `(part index, staff)`.
fn group_measure(
    src: &[(usize, u32)],
    parts: &[&Element],
    index: usize,
    role: &StaffRole,
    first: bool,
) -> Element {
    let mut m = Element::new("measure");
    let lead = parts[src[0].0].children("measure").nth(index);
    if let Some(l) = lead {
        m.attrs = l.attrs.clone();
    }
    let multi = src.len() > 1;
    let mut all: Vec<Item> = Vec::new();
    let mut attrs: Vec<Element> = Vec::new();
    let (mut front, mut back) = (Vec::new(), Vec::new());
    let mut seen_parts: Vec<usize> = Vec::new();
    for (j, &(p, s)) in src.iter().enumerate() {
        let Some(sm) = parts[p].children("measure").nth(index) else {
            continue;
        };
        let (its, ats, fr, bk) = items(sm);
        let new_staff = j as u32 + 1;
        if !seen_parts.contains(&p) {
            seen_parts.push(p);
            if front.is_empty() {
                front = fr;
            }
            if back.is_empty() {
                back = bk;
            }
        }
        // Global attributes once (from the first source), clefs per staff.
        for a in &ats {
            let mut na = Element::new("attributes");
            for c in &a.children {
                let staff_of = |c: &Element| {
                    c.attr("number")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(1u32)
                };
                match c.name.as_str() {
                    "clef" | "staff-details" | "transpose" => {
                        if staff_of(c) != s {
                            continue;
                        }
                        let mut c = c.clone();
                        c.attrs.retain(|(k, _)| k != "number");
                        if multi {
                            c.set_attr("number", &new_staff.to_string());
                        }
                        if c.name == "transpose" {
                            continue;
                        }
                        if c.name == "clef" && role.octave_down {
                            c.children.retain(|x| x.name != "clef-octave-change");
                            if c.child_text("sign") == Some("G") {
                                c.children
                                    .push(Element::with_text("clef-octave-change", -1));
                            }
                        }
                        na.children.push(c);
                    }
                    "staves" | "part-symbol" => {}
                    _ if j == 0 => na.children.push(c.clone()),
                    _ => {}
                }
            }
            attrs.push(na);
        }
        for mut it in its {
            let mine = it.staff == s || (it.staff == 0 && s == 1 && it.lane == 0);
            if !mine {
                continue;
            }
            if it.lane != 0 {
                if multi {
                    set_child_text(&mut it.el, "staff", &new_staff.to_string());
                } else {
                    it.el.children.retain(|c| c.name != "staff");
                }
            } else if it.staff != 0 {
                if multi {
                    set_child_text(&mut it.el, "staff", &new_staff.to_string());
                } else {
                    it.el.children.retain(|c| c.name != "staff");
                }
            }
            // Keep voices of different staves apart.
            if it.lane != 0 {
                it.lane += 10 * j as u32;
            }
            it.staff = new_staff;
            all.push(it);
        }
    }
    // One attributes element: global children first, then clefs by staff.
    let mut merged = Element::new("attributes");
    for a in attrs {
        for c in a.children {
            let dup = c.name != "clef"
                && c.name != "staff-details"
                && merged.children.iter().any(|x| x.name == c.name);
            if !dup {
                merged.children.push(c);
            }
        }
    }
    if multi && first {
        merged
            .children
            .push(Element::with_text("staves", src.len()));
    }
    if role.octave_down && first {
        let mut tr = Element::new("transpose");
        tr.children.push(Element::with_text("diatonic", 0));
        tr.children.push(Element::with_text("chromatic", 0));
        tr.children.push(Element::with_text("octave-change", -1));
        merged.children.push(tr);
    }
    // MusicXML order inside <attributes>.
    let rank = |n: &str| match n {
        "footnote" | "level" => 0,
        "divisions" => 1,
        "key" => 2,
        "time" => 3,
        "staves" => 4,
        "part-symbol" => 5,
        "instruments" => 6,
        "clef" => 7,
        "staff-details" => 8,
        "transpose" => 9,
        _ => 10,
    };
    merged.children.sort_by_key(|c| rank(&c.name));
    // <print> and left barlines, then the attributes.
    m.children.extend(front);
    if !merged.children.is_empty() {
        m.children.push(merged);
    }
    // Lanes in order, each in time; chord tones stay after their note.
    all.sort_by_key(|i| (i.lane, i.start, i.seq));
    let mut t = 0i64;
    for it in all {
        if it.start > t {
            let mut f = Element::new("forward");
            f.children
                .push(Element::with_text("duration", it.start - t));
            m.children.push(f);
        } else if it.start < t {
            let mut b = Element::new("backup");
            b.children
                .push(Element::with_text("duration", t - it.start));
            m.children.push(b);
        }
        t = it.start + it.dur;
        m.children.push(it.el);
    }
    m.children.extend(back);
    m
}

/// Rewrite the score so each group of neighbouring staves with the same
/// role name is one part. `roles` has one entry per staff, top to bottom
/// (as [`staves`] lists them).
pub fn apply_staff_layout(xml: &str, roles: &[StaffRole]) -> Result<String, String> {
    let root = parse(xml)?;
    let parts: Vec<&Element> = root.children("part").collect();
    let mut src: Vec<(usize, u32)> = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        for s in 1..=staff_count(part) {
            src.push((p, s));
        }
    }
    if roles.len() != src.len() {
        return Err(format!(
            "the score has {} staves, {} roles given",
            src.len(),
            roles.len()
        ));
    }
    // Groups of neighbouring staves with the same role.
    let mut groups: Vec<(StaffRole, Vec<(usize, u32)>)> = Vec::new();
    for (r, s) in roles.iter().zip(&src) {
        match groups.last_mut() {
            Some((g, v)) if g == r => v.push(*s),
            _ => groups.push((r.clone(), vec![*s])),
        }
    }
    let measures = parts
        .iter()
        .map(|p| p.children("measure").count())
        .max()
        .unwrap_or(0);

    let mut out = Element::new(&root.name);
    out.attrs = root.attrs.clone();
    for c in &root.children {
        if c.name != "part-list" && c.name != "part" {
            out.children.push(c.clone());
        }
    }
    let mut list = Element::new("part-list");
    let mut new_parts = Vec::new();
    for (k, (role, g)) in groups.iter().enumerate() {
        let id = format!("P{}", k + 1);
        let mut sp = Element::new("score-part");
        sp.set_attr("id", &id);
        sp.children
            .push(Element::with_text("part-name", &role.name));
        if let Some(prog) = role.program {
            let iid = format!("{id}-I1");
            let mut si = Element::new("score-instrument");
            si.set_attr("id", &iid);
            si.children
                .push(Element::with_text("instrument-name", &role.name));
            sp.children.push(si);
            let mut mi = Element::new("midi-instrument");
            mi.set_attr("id", &iid);
            mi.children.push(Element::with_text("midi-channel", k + 1));
            mi.children
                .push(Element::with_text("midi-program", prog as u32 + 1));
            sp.children.push(mi);
        }
        list.children.push(sp);
        let mut part = Element::new("part");
        part.set_attr("id", &id);
        for i in 0..measures {
            part.children
                .push(group_measure(g, &parts, i, role, i == 0));
        }
        new_parts.push(part);
    }
    out.children.push(list);
    out.children.extend(new_parts);
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.write(&mut s);
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_musicxml, EventKind};

    /// EP 69 as homr reads it: one "Piano" part, two treble staves (song on
    /// top, guitar below), voices interleaved with backups.
    const SONG_GUITAR: &str = r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>
<part id="P1">
<measure number="1"><attributes><divisions>2</divisions><staves>2</staves><part-symbol>brace</part-symbol></attributes>
<attributes><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>G</sign><line>2</line></clef><key><fifths>2</fifths></key><time><beats>2</beats><beat-type>4</beat-type></time></attributes>
<direction><direction-type><words>Andante</words></direction-type></direction>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><staff>1</staff><lyric number="1"><text>Se</text></lyric></note>
<backup><duration>2</duration></backup>
<note><pitch><step>F</step><octave>4</octave></pitch><duration>4</duration><voice>5</voice><staff>2</staff></note>
<note><chord/><pitch><step>A</step><octave>4</octave></pitch><duration>4</duration><voice>5</voice><staff>2</staff></note>
<backup><duration>2</duration></backup>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><staff>1</staff></note>
<barline location="right"><repeat direction="backward"/></barline>
</measure>
<measure number="2">
<note><pitch><step>F</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><staff>1</staff></note>
<backup><duration>4</duration></backup>
<note><rest/><duration>4</duration><voice>5</voice><staff>2</staff></note>
</measure>
</part></score-partwise>"#;

    fn role(name: &str, program: Option<u8>, octave_down: bool) -> StaffRole {
        StaffRole {
            name: name.into(),
            program,
            octave_down,
        }
    }

    fn pitches(p: &crate::Part) -> Vec<(i64, i32)> {
        p.measures
            .iter()
            .enumerate()
            .flat_map(|(i, m)| {
                m.events.iter().filter_map(move |e| match &e.kind {
                    EventKind::Note(n) => {
                        Some((i as i64 * 10_000 + e.offset as i64, n.midi() + m.transpose))
                    }
                    _ => None,
                })
            })
            .collect()
    }

    #[test]
    fn lib_13_lists_staves_top_to_bottom_with_clefs() {
        let s = staves(SONG_GUITAR).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].clef.as_str(), s[1].clef.as_str()), ("G", "G"));
        assert_eq!(s[0].part, "Piano");
    }

    #[test]
    fn lib_13_song_and_guitar_become_two_parts_guitar_an_octave_down() {
        let out = apply_staff_layout(
            SONG_GUITAR,
            &[role("Sång", None, false), role("Gitarr", Some(24), true)],
        )
        .unwrap();
        let sc = parse_musicxml(out.as_bytes()).unwrap();
        assert_eq!(sc.parts.len(), 2);
        assert_eq!(sc.parts[0].name, "Sång");
        assert_eq!(sc.parts[1].name, "Gitarr");
        assert_eq!(sc.parts[1].midi_program, Some(24));
        assert_eq!(sc.parts[0].midi_program, None);
        // Song: D4 then E4 at the second quarter; lyric kept.
        let song = pitches(&sc.parts[0]);
        assert_eq!(
            song.iter().map(|x| x.1).collect::<Vec<_>>(),
            vec![62, 64, 65]
        );
        assert!(song[1].0 > song[0].0, "E4 after D4: {song:?}");
        assert_eq!(sc.parts[0].measures[0].events[0].lyrics[0].text, "Se");
        // Guitar: F4+A4 written, sounding an octave lower.
        let gtr = pitches(&sc.parts[1]);
        assert_eq!(gtr.iter().map(|x| x.1).collect::<Vec<_>>(), vec![53, 57]);
        assert_eq!(gtr[0].0, gtr[1].0, "chord tones together");
        assert!(out.contains("<clef-octave-change>-1</clef-octave-change>"));
        // Both parts keep the key, time, the repeat and two bars.
        for p in &sc.parts {
            assert_eq!(p.measures.len(), 2);
            assert_eq!(p.measures[0].key_fifths, Some(2));
            assert_eq!(p.measures[0].time_signature, Some((2, 4)));
            assert_eq!(p.measures[0].duration, p.measures[1].duration);
        }
        // The direction without a staff stays with the top staff only.
        assert_eq!(out.matches("Andante").count(), 1);
        // And it lists as two staves again, the guitar with its 8.
        let s = staves(&out).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].clef_octave, -1);
    }

    #[test]
    fn lib_13_piano_staves_with_the_same_role_stay_one_part() {
        let out = apply_staff_layout(
            SONG_GUITAR,
            &[role("Piano", Some(0), false), role("Piano", Some(0), false)],
        )
        .unwrap();
        let sc = parse_musicxml(out.as_bytes()).unwrap();
        assert_eq!(sc.parts.len(), 1);
        assert_eq!(sc.parts[0].midi_program, Some(0));
        let mut all = pitches(&sc.parts[0])
            .iter()
            .map(|x| x.1)
            .collect::<Vec<_>>();
        all.sort();
        assert_eq!(all, vec![62, 64, 65, 65, 69]);
        assert!(out.contains("<staves>2</staves>"));
        assert_eq!(staves(&out).unwrap().len(), 2);
    }

    #[test]
    fn lib_13_wrong_number_of_roles_is_an_error() {
        let e = apply_staff_layout(SONG_GUITAR, &[role("Sång", None, false)]).unwrap_err();
        assert!(e.contains("2 staves"), "{e}");
        assert!(staves("<not xml").is_err());
    }
}
