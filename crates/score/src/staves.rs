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

/// How many staves each part has.
pub fn staves_per_part(xml: &str) -> Result<Vec<u32>, String> {
    Ok(parse(xml)?.children("part").map(staff_count).collect())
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
    // Onsets are counted per voice, one note after the other, not from the
    // shared cursor: note recognition (homr) writes voices interleaved with
    // <backup>/<forward> that do not always add up, which put later notes
    // of a voice beyond the bar (EP 69, iPhone: the song's third eighth at
    // beat 3 of a 2/4 bar). A voice's own sequence is what was read.
    let mut t = 0i64;
    let mut vt: std::collections::HashMap<(u32, u32), (i64, i64)> =
        std::collections::HashMap::new();
    let mut last_key: Option<(u32, u32)> = None;
    let mut out = Vec::new();
    let (mut attrs, mut front, mut back) = (Vec::new(), Vec::new(), Vec::new());
    for (seq, c) in m.children.iter().enumerate() {
        match c.name.as_str() {
            "note" => {
                let chord = c.child("chord").is_some();
                let grace = c.child("grace").is_some();
                let d = if grace { 0 } else { num(c, "duration") };
                let staff = num(c, "staff").max(1) as u32;
                let voice = num(c, "voice").max(1) as u32;
                let key = if chord {
                    last_key.unwrap_or((staff, voice))
                } else {
                    (staff, voice)
                };
                let cur = vt.entry(key).or_insert((0, 0));
                let start = if chord { cur.1 } else { cur.0 };
                if !chord {
                    cur.1 = cur.0;
                    cur.0 += d;
                    last_key = Some(key);
                    t += d;
                }
                out.push(Item {
                    start,
                    staff,
                    lane: 100 + voice,
                    seq,
                    el: c.clone(),
                    dur: if chord { 0 } else { d },
                });
            }
            "backup" => t -= num(c, "duration"),
            "forward" => {
                let d = num(c, "duration");
                t += d;
                // A rest in the voice it names, else in the voice just read.
                let key = match (c.child("staff"), c.child("voice")) {
                    (_, Some(_)) => {
                        Some((num(c, "staff").max(1) as u32, num(c, "voice").max(1) as u32))
                    }
                    _ => last_key,
                };
                if let Some(k) = key {
                    vt.entry(k).or_insert((0, 0)).0 += d;
                }
            }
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
    bar: Option<(i64, i64)>,
    width: usize,
) -> Element {
    let mut m = Element::new("measure");
    let lead = parts[src[0].0].children("measure").nth(index);
    if let Some(l) = lead {
        m.attrs = l.attrs.clone();
    }
    let multi = width > 1;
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
        merged.children.push(Element::with_text("staves", width));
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
    if let Some((len, div)) = bar {
        fit_lanes(&mut all, len, div);
    }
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

/// Note type and dots for a duration in divisions (`div` per quarter).
fn note_type(d: i64, div: i64) -> Option<(&'static str, bool)> {
    let names = [
        (16, "whole"),
        (8, "half"),
        (4, "quarter"),
        (2, "eighth"),
        (1, "16th"),
    ];
    // In sixteenths of a quarter... use quarters * 4.
    let q4 = d * 4;
    for (n, name) in names {
        if q4 == n * div {
            return Some((name, false));
        }
        if 2 * q4 == 3 * n * div {
            return Some((name, true));
        }
    }
    if 2 * q4 == div {
        return Some(("32nd", false));
    }
    None
}

fn set_duration(e: &mut Element, d: i64, div: i64) {
    set_child_text(e, "duration", &d.to_string());
    if let Some((name, dot)) = note_type(d, div) {
        set_child_text(e, "type", name);
        e.children.retain(|c| c.name != "dot");
        if dot {
            // <dot/> right after <type>.
            let at = e
                .children
                .iter()
                .position(|c| c.name == "type")
                .map_or(e.children.len(), |i| i + 1);
            e.children.insert(at, Element::new("dot"));
        }
    }
}

/// LIB-10: make each voice fit its bar. Note recognition sometimes reads a
/// note too long (an eighth as a quarter), so a voice runs past the bar
/// line and every later bar starts late. While a voice is too long, its
/// longest note (the last of equals) is halved, or loses its dot. A voice
/// that falls short is left as it is.
fn fit_lanes(all: &mut [Item], len: i64, div: i64) {
    if len <= 0 || div <= 0 {
        return;
    }
    let lanes: std::collections::BTreeSet<u32> = all
        .iter()
        .filter(|i| i.lane >= 100)
        .map(|i| i.lane)
        .collect();
    for lane in lanes {
        let idx: Vec<usize> = (0..all.len()).filter(|&k| all[k].lane == lane).collect();
        // Heads advance time; chord tones and grace notes follow their head.
        for _ in 0..16 {
            let end = idx
                .iter()
                .map(|&k| all[k].start + all[k].dur)
                .max()
                .unwrap_or(0);
            if end <= len {
                break;
            }
            // First close a gap a <forward> left (homr writes forwards that
            // do not belong to the voice), then shorten notes.
            let mut heads: Vec<usize> = idx.iter().copied().filter(|&k| all[k].dur > 0).collect();
            heads.sort_by_key(|&k| all[k].start);
            let mut pos = 0i64;
            let mut gap = None;
            for &k in &heads {
                if all[k].start > pos {
                    gap = Some((pos, all[k].start - pos));
                    break;
                }
                pos = pos.max(all[k].start + all[k].dur);
            }
            if let Some((at, g)) = gap {
                let cut = g.min(end - len);
                for &k in &idx {
                    if all[k].start > at {
                        all[k].start -= cut;
                    }
                }
                continue;
            }
            let Some(&h) = idx
                .iter()
                .filter(|&&k| all[k].dur > 0)
                .max_by_key(|&&k| (all[k].dur, all[k].start))
            else {
                break;
            };
            let d = all[h].dur;
            let dotted = all[h].el.child("dot").is_some() && d % 3 == 0;
            let nd = if dotted { d * 2 / 3 } else { d / 2 };
            if nd < 1 {
                break;
            }
            let (start, cut) = (all[h].start, d - nd);
            for &k in &idx {
                if all[k].start == start && (k == h || all[k].dur == 0) {
                    // The head and its chord tones.
                    if all[k].el.child("grace").is_none() {
                        set_duration(&mut all[k].el, nd, div);
                    }
                    if k == h {
                        all[k].dur = nd;
                    }
                } else if all[k].start > start {
                    all[k].start -= cut;
                }
            }
        }
    }
}

/// LIB-10: a score as note recognition read it, with each voice timed one
/// note after the other and fitted into its bar (see [`fit_lanes`]). Parts
/// and staves stay as they are.
pub fn fit_read_score(xml: &str) -> Result<String, String> {
    let root = parse(xml)?;
    let parts: Vec<&Element> = root.children("part").collect();
    let list = root.child("part-list");
    let groups: Vec<Group> = parts
        .iter()
        .enumerate()
        .map(|(p, part)| {
            let id = part.attr("id").unwrap_or("");
            let sp = list.and_then(|l| {
                l.children("score-part")
                    .find(|s| s.attr("id") == Some(id))
                    .cloned()
            });
            Group {
                role: StaffRole {
                    name: String::new(),
                    program: None,
                    octave_down: false,
                },
                staves: (1..=staff_count(part)).map(|s| (p, s)).collect(),
                keep: sp,
            }
        })
        .collect();
    Ok(build(&root, &parts, &groups))
}

struct Group {
    role: StaffRole,
    staves: Vec<(usize, u32)>,
    /// Keep this <score-part> (and the multi-staff attributes as they are).
    keep: Option<Element>,
}

/// Bar length and divisions at each measure of a part (time signatures and
/// divisions carry over).
fn bars_of(part: &Element) -> Vec<Option<(i64, i64)>> {
    let (mut div, mut beats, mut beat_type) = (1i64, 0i64, 4i64);
    part.children("measure")
        .map(|m| {
            for a in m.children("attributes") {
                if let Some(d) = a.child_text("divisions").and_then(|t| t.parse().ok()) {
                    div = d;
                }
                if let Some(t) = a.child("time") {
                    beats = num(t, "beats");
                    beat_type = num(t, "beat-type").max(1);
                }
            }
            let implicit = m.attr("implicit") == Some("yes");
            (beats > 0 && !implicit).then(|| (div * 4 * beats / beat_type, div))
        })
        .collect()
}

fn build(root: &Element, parts: &[&Element], groups: &[Group]) -> String {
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
    for (k, g) in groups.iter().enumerate() {
        let role = &g.role;
        let id = match &g.keep {
            Some(sp) => sp.attr("id").unwrap_or("P").to_string(),
            None => format!("P{}", k + 1),
        };
        let sp = match &g.keep {
            Some(sp) => sp.clone(),
            None => {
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
                sp
            }
        };
        list.children.push(sp);
        let bars = bars_of(parts[g.staves[0].0]);
        let mut part = Element::new("part");
        part.set_attr("id", &id);
        for i in 0..measures {
            let bar = bars.get(i).copied().flatten();
            part.children.push(group_measure(
                &g.staves,
                parts,
                i,
                role,
                i == 0,
                bar,
                g.staves.len(),
            ));
        }
        new_parts.push(part);
    }
    out.children.push(list);
    out.children.extend(new_parts);
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.write(&mut s);
    s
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
    let mut groups: Vec<Group> = Vec::new();
    for (r, s) in roles.iter().zip(&src) {
        match groups.last_mut() {
            Some(g) if &g.role == r => g.staves.push(*s),
            _ => groups.push(Group {
                role: r.clone(),
                staves: vec![*s],
                keep: None,
            }),
        }
    }
    Ok(build(&root, &parts, &groups))
}

// ---------------------------------------------------------------------
// LIB-14: arrangement per system. A staff can change player from one line
// of music to the next (a piano intro, then the choir on the same staves).
// The staves stay as read; each system gets its own role per staff.

/// LIB-14: one system (line of music) of the score as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    /// Index of its first measure (0-based, in file order).
    pub first_measure: usize,
    /// Number of measures on the system.
    pub measures: usize,
    /// Clef in effect on each staff at the start of the system:
    /// (sign, octave change), top to bottom.
    pub clefs: Vec<(String, i32)>,
}

/// LIB-14: what the staves of one system are. `only`: this system alone;
/// otherwise it carries forward to the following systems with the same
/// clefs until the next choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemChoice<R = StaffRole> {
    pub system: usize,
    pub only: bool,
    pub roles: Vec<R>,
}

fn source_staves(parts: &[&Element]) -> Vec<(usize, u32)> {
    let mut src = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        for s in 1..=staff_count(part) {
            src.push((p, s));
        }
    }
    src
}

/// The clef element in effect on each source staff at each measure (after
/// the clefs written in that measure).
fn clef_track(parts: &[&Element], src: &[(usize, u32)], measures: usize) -> Vec<Vec<Element>> {
    let mut cur: Vec<Element> = src
        .iter()
        .map(|_| {
            let mut c = Element::new("clef");
            c.children.push(Element::with_text("sign", "G"));
            c.children.push(Element::with_text("line", 2));
            c
        })
        .collect();
    // The first clef of a staff also holds before it (as `first_clefs`).
    for (k, &(p, s)) in src.iter().enumerate() {
        if let Some(c) = parts[p]
            .children("measure")
            .flat_map(|m| m.children("attributes"))
            .flat_map(|a| a.children("clef"))
            .find(|c| {
                c.attr("number")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1u32)
                    == s
            })
        {
            cur[k] = c.clone();
        }
    }
    let mut out = Vec::with_capacity(measures);
    for i in 0..measures {
        for (k, &(p, s)) in src.iter().enumerate() {
            if let Some(m) = parts[p].children("measure").nth(i) {
                for c in m.children("attributes").flat_map(|a| a.children("clef")) {
                    if c.attr("number")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(1u32)
                        == s
                    {
                        cur[k] = c.clone();
                    }
                }
            }
        }
        out.push(cur.clone());
    }
    out
}

fn clef_key(c: &Element) -> (String, i32) {
    (
        c.child_text("sign").unwrap_or("G").to_string(),
        num(c, "clef-octave-change") as i32,
    )
}

/// Index of the first measure of each system: measure 0 and every measure
/// with `<print new-system="yes">` or `new-page="yes"` in any part.
fn system_starts(parts: &[&Element], measures: usize) -> Vec<usize> {
    (0..measures)
        .filter(|&i| {
            i == 0
                || parts.iter().any(|p| {
                    p.children("measure").nth(i).is_some_and(|m| {
                        m.children("print").any(|pr| {
                            pr.attr("new-system") == Some("yes")
                                || pr.attr("new-page") == Some("yes")
                        })
                    })
                })
        })
        .collect()
}

fn measure_count(parts: &[&Element]) -> usize {
    parts
        .iter()
        .map(|p| p.children("measure").count())
        .max()
        .unwrap_or(0)
}

fn systems_of(parts: &[&Element]) -> Vec<SystemInfo> {
    let n = measure_count(parts);
    let src = source_staves(parts);
    let track = clef_track(parts, &src, n);
    let starts = system_starts(parts, n);
    starts
        .iter()
        .enumerate()
        .map(|(k, &first)| SystemInfo {
            first_measure: first,
            measures: starts.get(k + 1).copied().unwrap_or(n) - first,
            clefs: track[first].iter().map(clef_key).collect(),
        })
        .collect()
}

/// LIB-14: the systems of a score as read, top of the score first.
pub fn systems(xml: &str) -> Result<Vec<SystemInfo>, String> {
    let root = parse(xml)?;
    let parts: Vec<&Element> = root.children("part").collect();
    Ok(systems_of(&parts))
}

/// LIB-14: the roles of every system. `base` holds where nothing was
/// chosen (the LIB-13 layout). A choice "from here on" holds for the
/// following systems until the next such choice or a system whose clefs
/// differ; a choice for one system only overrides just that system.
/// Choices with the wrong number of roles (an older reading) are ignored.
pub fn resolve_arrangement<R: Clone>(
    systems: &[SystemInfo],
    base: &[R],
    choices: &[SystemChoice<R>],
) -> Vec<Vec<R>> {
    let fits = |c: &&SystemChoice<R>| c.roles.len() == base.len();
    type Clefs = [(String, i32)];
    let mut carry: Option<(&[R], &Clefs)> = None;
    systems
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let pick = |only: bool| {
                choices
                    .iter()
                    .filter(fits)
                    .rfind(|c| c.system == k && c.only == only)
            };
            if let Some(c) = pick(false) {
                carry = Some((&c.roles, &s.clefs));
            } else if carry.is_some_and(|(_, cl)| cl != s.clefs.as_slice()) {
                carry = None;
            }
            match (pick(true), carry) {
                (Some(c), _) => c.roles.clone(),
                (None, Some((r, _))) => r.to_vec(),
                _ => base.to_vec(),
            }
        })
        .collect()
}

const ATTR_ORDER: &[&str] = &[
    "footnote",
    "level",
    "divisions",
    "key",
    "time",
    "staves",
    "part-symbol",
    "instruments",
    "clef",
    "staff-details",
    "transpose",
];

fn attr_rank(n: &str) -> usize {
    ATTR_ORDER.iter().position(|x| *x == n).unwrap_or(99)
}

/// Put clefs (in effect from the source) into a measure's attributes,
/// replacing any there. `clefs[j]` is for output staff j + 1.
fn set_clefs(m: &mut Element, clefs: &[Element], role: &StaffRole, multi: bool) {
    let at = match m.children.iter().position(|c| c.name == "attributes") {
        Some(i) => i,
        None => {
            let i = m
                .children
                .iter()
                .position(|c| c.name != "print" && c.name != "barline")
                .unwrap_or(m.children.len());
            m.children.insert(i, Element::new("attributes"));
            i
        }
    };
    let a = &mut m.children[at];
    a.children.retain(|c| c.name != "clef");
    for (j, c) in clefs.iter().enumerate() {
        let mut c = c.clone();
        c.attrs.retain(|(k, _)| k != "number");
        if multi {
            c.set_attr("number", &(j + 1).to_string());
        }
        if role.octave_down {
            c.children.retain(|x| x.name != "clef-octave-change");
            if c.child_text("sign") == Some("G") {
                c.children
                    .push(Element::with_text("clef-octave-change", -1));
            }
        }
        a.children.push(c);
    }
    a.children.sort_by_key(|c| attr_rank(&c.name));
}

/// A measure in which this part does not play: the bar's attributes,
/// prints and barlines from `lead`, and one whole-bar rest.
fn rest_measure(
    lead: (usize, u32),
    parts: &[&Element],
    index: usize,
    role: &StaffRole,
    first: bool,
    bar: Option<(i64, i64)>,
    width: usize,
) -> Element {
    let mut m = group_measure(&[lead], parts, index, role, first, bar, width);
    let len = bar.map(|b| b.0).unwrap_or_else(|| {
        parts[lead.0]
            .children("measure")
            .nth(index)
            .map(|sm| {
                let (its, ..) = items(sm);
                its.iter().map(|i| i.start + i.dur).max().unwrap_or(0)
            })
            .unwrap_or(0)
    });
    m.children.retain(|c| match c.name.as_str() {
        "note" | "forward" | "backup" | "harmony" | "figured-bass" => false,
        // Tempo and dynamics that sound stay; words go with the playing part.
        "direction" => c.child("sound").is_some_and(|s| s.attr("tempo").is_some()),
        _ => true,
    });
    for a in m.children.iter_mut().filter(|c| c.name == "attributes") {
        a.children
            .retain(|c| c.name != "clef" && c.name != "staff-details");
    }
    m.children
        .retain(|c| c.name != "attributes" || !c.children.is_empty());
    let mut rest = Element::new("note");
    let mut r = Element::new("rest");
    r.set_attr("measure", "yes");
    rest.children.push(r);
    rest.children
        .push(Element::with_text("duration", len.max(1)));
    rest.children.push(Element::with_text("voice", 1));
    if width > 1 {
        rest.children.push(Element::with_text("staff", 1));
    }
    let at = m
        .children
        .iter()
        .position(|c| c.name == "barline" && c.attr("location") != Some("left"))
        .unwrap_or(m.children.len());
    m.children.insert(at, rest);
    m
}

/// LIB-14: rewrite the score with a role per staff for every system.
/// Parts are the role names in order of first appearance; a part that has
/// no staff on a system rests there (whole-bar rests), so playback, the
/// mixer and "my part" follow the player across systems. With no choices
/// (or all systems alike) this is [`apply_staff_layout`].
pub fn apply_arrangement(
    xml: &str,
    base: &[StaffRole],
    choices: &[SystemChoice],
) -> Result<String, String> {
    let root = parse(xml)?;
    let parts: Vec<&Element> = root.children("part").collect();
    let src = source_staves(&parts);
    if base.len() != src.len() {
        return Err(format!(
            "the score has {} staves, {} roles given",
            src.len(),
            base.len()
        ));
    }
    let systems = systems_of(&parts);
    let per = resolve_arrangement(&systems, base, choices);
    if per.iter().all(|r| r == &per[0]) {
        return apply_staff_layout(xml, per.first().map_or(base, |r| r.as_slice()));
    }
    let measures = measure_count(&parts);
    let track = clef_track(&parts, &src, measures);
    // Output parts: role names in order of first appearance.
    let mut names: Vec<StaffRole> = Vec::new();
    for roles in &per {
        for r in roles {
            if !names.iter().any(|n| n.name == r.name) {
                names.push(r.clone());
            }
        }
    }
    // Source staves of part `p` on system `k`.
    let staves_on = |p: &StaffRole, k: usize| -> Vec<(usize, usize)> {
        per[k]
            .iter()
            .enumerate()
            .filter(|(_, r)| r.name == p.name)
            .map(|(j, _)| (j, j))
            .collect()
    };
    let mut out = Element::new(&root.name);
    out.attrs = root.attrs.clone();
    for c in &root.children {
        if c.name != "part-list" && c.name != "part" {
            out.children.push(c.clone());
        }
    }
    let mut list = Element::new("part-list");
    let mut new_parts = Vec::new();
    for (k, role) in names.iter().enumerate() {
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
        let width = (0..systems.len())
            .map(|s| staves_on(role, s).len())
            .max()
            .unwrap_or(1)
            .max(1);
        // Where the part first plays: its clefs while it rests.
        let home = (0..systems.len())
            .find(|&s| !staves_on(role, s).is_empty())
            .unwrap_or(0);
        let mut part = Element::new("part");
        part.set_attr("id", &id);
        let mut prev: Option<Vec<usize>> = None;
        for (s, sys) in systems.iter().enumerate() {
            let mine: Vec<usize> = staves_on(role, s).into_iter().map(|x| x.0).collect();
            let changed = prev.as_ref() != Some(&mine);
            #[allow(clippy::needless_range_loop)] // `i` also indexes the source parts
            for i in sys.first_measure..sys.first_measure + sys.measures {
                let bar = bars_of(parts[src[0].0]).get(i).copied().flatten();
                let first = i == 0;
                let mut m = if mine.is_empty() {
                    rest_measure(src[0], &parts, i, role, first, bar, width)
                } else {
                    let g: Vec<(usize, u32)> = mine.iter().map(|&j| src[j]).collect();
                    group_measure(&g, &parts, i, role, first, bar, width)
                };
                if i == sys.first_measure && (changed || mine.is_empty() && first) {
                    let from: Vec<usize> = if mine.is_empty() {
                        staves_on(role, home).into_iter().map(|x| x.0).collect()
                    } else {
                        mine.clone()
                    };
                    let clefs: Vec<Element> = from.iter().map(|&j| track[i][j].clone()).collect();
                    set_clefs(&mut m, &clefs, role, width > 1);
                }
                part.children.push(m);
            }
            prev = Some(mine);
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
    fn lib_10_read_voices_are_timed_in_order_and_fit_their_bar() {
        // EP 69 bar 2 as homr wrote it: the guitar's <forward> moved the
        // shared cursor, so the song's third eighth landed past the bar.
        // Bar 1: the song's last D read as a quarter (5 eighths in 2/4).
        let xml = r#"<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list><part id="P1">
<measure number="1"><attributes><divisions>2</divisions><staves>2</staves><time><beats>2</beats><beat-type>4</beat-type></time><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>G</sign><line>2</line></clef></attributes>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>1</duration><type>eighth</type><voice>1</voice><staff>1</staff></note>
<note><pitch><step>F</step><octave>4</octave></pitch><duration>1</duration><type>eighth</type><voice>1</voice><staff>1</staff></note>
<note><pitch><step>F</step><octave>4</octave></pitch><duration>1</duration><type>eighth</type><voice>1</voice><staff>1</staff></note>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration><type>quarter</type><voice>1</voice><staff>1</staff></note>
<backup><duration>5</duration></backup>
<note><rest/><duration>4</duration><voice>5</voice><staff>2</staff></note>
</measure>
<measure number="2">
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><staff>1</staff></note>
<backup><duration>1</duration></backup>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>1</duration><voice>5</voice><staff>2</staff></note>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><staff>1</staff></note>
<backup><duration>1</duration></backup>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>1</duration><voice>5</voice><staff>2</staff></note>
<forward><duration>2</duration></forward>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><staff>1</staff></note>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><staff>1</staff></note>
</measure></part></score-partwise>"#;
        let out = fit_read_score(xml).unwrap();
        let sc = parse_musicxml(out.as_bytes()).unwrap();
        assert_eq!(sc.parts.len(), 1);
        assert_eq!(sc.parts[0].name, "Piano");
        let song = |m: usize| -> Vec<(u64, i32)> {
            sc.parts[0].measures[m]
                .events
                .iter()
                .filter(|e| e.staff == 1)
                .filter_map(|e| e.kind.midi().map(|p| (e.offset, p)))
                .collect()
        };
        let q = crate::PPQ;
        // Bar 1: the long last note is halved, the bar is 2/4 again.
        assert_eq!(
            song(0),
            vec![(0, 62), (q / 2, 65), (q, 65), (3 * q / 2, 62)]
        );
        assert_eq!(sc.parts[0].measures[0].duration, 2 * q);
        assert!(out.contains("<type>eighth</type>"));
        // Bar 2: E G G E, one eighth after the other.
        assert_eq!(
            song(1),
            vec![(0, 64), (q / 2, 67), (q, 67), (3 * q / 2, 64)]
        );
        assert_eq!(sc.parts[0].measures[1].duration, 2 * q);
        // Both staves kept in one part.
        assert_eq!(staves(&out).unwrap().len(), 2);
    }

    #[test]
    fn lib_13_wrong_number_of_roles_is_an_error() {
        let e = apply_staff_layout(SONG_GUITAR, &[role("Sång", None, false)]).unwrap_err();
        assert!(e.contains("2 staves"), "{e}");
        assert!(staves("<not xml").is_err());
    }
}

#[cfg(test)]
mod lib_14_tests {
    use super::*;
    use crate::{parse_musicxml, EventKind};

    /// Synthetic: three systems of one bar each on a treble and a bass
    /// staff. System 1 is a piano intro, systems 2 and 3 the choir.
    fn three_systems(third_clef: &str) -> String {
        let bar = |n: usize, sys: bool, top: &str, low: &str, clef3: &str| {
            format!(
                r#"<measure number="{n}">{}{}<note><pitch><step>{top}</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><staff>1</staff></note><backup><duration>4</duration></backup><note><pitch><step>{low}</step><octave>3</octave></pitch><duration>4</duration><voice>5</voice><staff>2</staff></note></measure>"#,
                if sys {
                    r#"<print new-system="yes"/>"#
                } else {
                    ""
                },
                clef3
            )
        };
        let c3 = if third_clef == "F" {
            ""
        } else {
            r#"<attributes><clef number="2"><sign>G</sign><line>2</line></clef></attributes>"#
        };
        format!(
            r#"<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list><part id="P1">{}{}{}</part></score-partwise>"#,
            bar(
                1,
                false,
                "C",
                "C",
                r#"<attributes><divisions>1</divisions><staves>2</staves><time><beats>4</beats><beat-type>4</beat-type></time><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>F</sign><line>4</line></clef></attributes>"#
            ),
            bar(2, true, "D", "D", ""),
            bar(3, true, "E", "E", c3),
        )
    }

    fn r(name: &str, program: Option<u8>) -> StaffRole {
        StaffRole {
            name: name.into(),
            program,
            octave_down: false,
        }
    }
    fn piano() -> Vec<StaffRole> {
        vec![r("Piano", Some(0)), r("Piano", Some(0))]
    }
    fn choir() -> Vec<StaffRole> {
        vec![r("Women", None), r("Men", None)]
    }
    fn from_here(system: usize, roles: Vec<StaffRole>) -> SystemChoice {
        SystemChoice {
            system,
            only: false,
            roles,
        }
    }
    /// Sounding pitches per measure of a part.
    fn notes(p: &crate::Part) -> Vec<Vec<i32>> {
        p.measures
            .iter()
            .map(|m| {
                m.events
                    .iter()
                    .filter_map(|e| match &e.kind {
                        EventKind::Note(n) => Some(n.midi()),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn lib_14_lists_systems_from_new_system_prints() {
        let s = systems(&three_systems("F")).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(
            s.iter().map(|x| x.first_measure).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert_eq!(s[0].clefs, vec![("G".into(), 0), ("F".into(), 0)]);
        let s = systems(&three_systems("G")).unwrap();
        assert_eq!(s[2].clefs[1].0, "G");
    }

    #[test]
    fn lib_14_choice_carries_forward_until_clefs_change() {
        let sys = systems(&three_systems("F")).unwrap();
        let per = resolve_arrangement(&sys, &piano(), &[from_here(1, choir())]);
        assert_eq!(per, vec![piano(), choir(), choir()]);
        // The third system's lower staff turns treble: the choice stops.
        let sys = systems(&three_systems("G")).unwrap();
        let per = resolve_arrangement(&sys, &piano(), &[from_here(1, choir())]);
        assert_eq!(per, vec![piano(), choir(), piano()]);
        // A later choice takes over from there.
        let sys = systems(&three_systems("F")).unwrap();
        let per = resolve_arrangement(
            &sys,
            &piano(),
            &[from_here(0, choir()), from_here(2, piano())],
        );
        assert_eq!(per, vec![choir(), choir(), piano()]);
    }

    #[test]
    fn lib_14_only_this_system_overrides_one_system() {
        let sys = systems(&three_systems("F")).unwrap();
        let only = SystemChoice {
            system: 1,
            only: true,
            roles: piano(),
        };
        let per = resolve_arrangement(&sys, &piano(), &[from_here(0, choir()), only]);
        assert_eq!(per, vec![choir(), piano(), choir()]);
    }

    #[test]
    fn lib_14_reset_to_automatic_is_the_whole_score_layout() {
        let xml = three_systems("F");
        let a = apply_arrangement(&xml, &piano(), &[]).unwrap();
        assert_eq!(a, apply_staff_layout(&xml, &piano()).unwrap());
        // Wrong-sized (stale) choices are ignored, not an error.
        let a2 = apply_arrangement(&xml, &piano(), &[from_here(1, vec![r("X", None)])]).unwrap();
        assert_eq!(a, a2);
    }

    #[test]
    fn lib_14_playback_follows_the_player_per_system() {
        // Piano intro, then the choir on the same staves.
        let out =
            apply_arrangement(&three_systems("F"), &piano(), &[from_here(1, choir())]).unwrap();
        let sc = parse_musicxml(out.as_bytes()).unwrap();
        let names: Vec<&str> = sc.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Piano", "Women", "Men"]);
        assert_eq!(sc.parts[0].midi_program, Some(0));
        assert_eq!(sc.parts[1].midi_program, None);
        // Piano plays bar 1 (both staves) and rests after; the voices rest
        // in bar 1 and sing bars 2 and 3.
        assert_eq!(notes(&sc.parts[0]), vec![vec![60, 48], vec![], vec![]]);
        assert_eq!(notes(&sc.parts[1]), vec![vec![], vec![62], vec![64]]);
        assert_eq!(notes(&sc.parts[2]), vec![vec![], vec![50], vec![52]]);
        // Every part has every bar at full length, so the Timemap is one.
        for p in &sc.parts {
            assert_eq!(p.measures.len(), 3);
            assert!(p.measures.iter().all(|m| m.duration == 4 * crate::PPQ));
        }
        // The men keep their bass clef while resting and singing.
        assert!(out.contains("<sign>F</sign>"));
        // Systems stay systems.
        assert_eq!(systems(&out).unwrap().len(), 3);
    }
}
