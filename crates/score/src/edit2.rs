//! COND-22: conductor note edits (accidental, duration, tie) and a bar check.
//! Text-level like [`crate::edit_note`]: only the addressed notes change and
//! every other byte stays identical.

use crate::edit::{pitch_xml, NoteEdit, STEPS};
use crate::parse::{parse_musicxml, ParseError};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader;
use std::collections::BTreeMap;

pub(crate) fn err(m: &str) -> ParseError {
    ParseError::Xml(m.to_string())
}

/// One `<note>` as found in the text.
#[derive(Debug, Clone, Default)]
pub(crate) struct NoteScan {
    pub(crate) fifths: i32,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) chord: bool,
    pub(crate) grace: bool,
    pub(crate) rest: bool,
    pub(crate) step: Option<String>,
    pub(crate) alter: i32,
    pub(crate) octave: i32,
    pub(crate) voice: String,
    pub(crate) staff: u32,
    pub(crate) duration: u32,
    pub(crate) divisions: u32,
    pub(crate) actual: u32,
    pub(crate) normal: u32,
}

impl NoteScan {
    pub(crate) fn pitch_key(&self) -> Option<(String, i32, i32)> {
        self.step.clone().map(|s| (s, self.alter, self.octave))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MeasureScan {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) number: String,
    pub(crate) implicit: bool,
    /// Bar length in divisions, `None` without a time signature in force.
    pub(crate) want: Option<u32>,
    pub(crate) notes: Vec<NoteScan>,
    /// `<forward>` with a voice: (voice, staff, duration).
    pub(crate) forwards: Vec<(String, u32, u32)>,
}

pub(crate) fn scan(xml: &str) -> Result<Vec<Vec<MeasureScan>>, ParseError> {
    parse_musicxml(xml.as_bytes())?;
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut parts: Vec<Vec<MeasureScan>> = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut divisions = 1u32;
    let mut fifths = 0i32;
    // Time signature as (beats, beat_type) in force.
    let mut time: Option<(u32, u32)> = None;
    let (mut beats, mut beat_type) = (None::<u32>, None::<u32>);
    let mut note: Option<NoteScan> = None;
    let mut fwd: Option<(String, u32, u32)> = None;
    loop {
        let before = reader.buffer_position() as usize;
        let ev = reader.read_event().map_err(|e| err(&e.to_string()))?;
        let after = reader.buffer_position() as usize;
        let (name, empty) = match &ev {
            XmlEvent::Start(e) => (
                String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                false,
            ),
            XmlEvent::Empty(e) => (
                String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                true,
            ),
            XmlEvent::Text(t) => {
                text.push_str(&t.unescape().map_err(|e| err(&e.to_string()))?);
                continue;
            }
            XmlEvent::End(_) => {
                let name = stack.pop().unwrap_or_default();
                let parent = stack.last().map(String::as_str);
                let t = text.trim();
                match (name.as_str(), parent) {
                    ("fifths", Some("key")) => fifths = t.parse().unwrap_or(fifths),
                    ("divisions", _) => divisions = t.parse().unwrap_or(divisions).max(1),
                    ("beats", Some("time")) => {
                        beats = t.split('+').map(|b| b.trim().parse::<u32>().ok()).sum()
                    }
                    ("beat-type", Some("time")) => beat_type = t.parse().ok(),
                    ("time", _) => {
                        time = match (beats, beat_type) {
                            (Some(b), Some(bt)) if bt > 0 => Some((b, bt)),
                            _ => None,
                        }
                    }
                    ("step", Some("pitch")) => {
                        if let Some(n) = note.as_mut() {
                            n.step = Some(t.to_string())
                        }
                    }
                    ("alter", Some("pitch")) => {
                        if let Some(n) = note.as_mut() {
                            n.alter = t.parse::<f64>().map(|a| a.round() as i32).unwrap_or(0)
                        }
                    }
                    ("octave", Some("pitch")) => {
                        if let Some(n) = note.as_mut() {
                            n.octave = t.parse().unwrap_or(4)
                        }
                    }
                    ("duration", Some("note")) => {
                        if let Some(n) = note.as_mut() {
                            n.duration = t.parse().unwrap_or(0)
                        }
                    }
                    ("voice", Some("note")) => {
                        if let Some(n) = note.as_mut() {
                            n.voice = t.to_string()
                        }
                    }
                    ("staff", Some("note")) => {
                        if let Some(n) = note.as_mut() {
                            n.staff = t.parse().unwrap_or(1)
                        }
                    }
                    ("actual-notes", Some("time-modification")) => {
                        if let Some(n) = note.as_mut() {
                            n.actual = t.parse().unwrap_or(1)
                        }
                    }
                    ("normal-notes", Some("time-modification")) => {
                        if let Some(n) = note.as_mut() {
                            n.normal = t.parse().unwrap_or(1)
                        }
                    }
                    ("duration", Some("forward")) => {
                        if let Some(f) = fwd.as_mut() {
                            f.2 = t.parse().unwrap_or(0)
                        }
                    }
                    ("voice", Some("forward")) => {
                        if let Some(f) = fwd.as_mut() {
                            f.0 = t.to_string()
                        }
                    }
                    ("staff", Some("forward")) => {
                        if let Some(f) = fwd.as_mut() {
                            f.1 = t.parse().unwrap_or(1)
                        }
                    }
                    ("forward", _) => {
                        if let (Some(f), Some(m)) =
                            (fwd.take(), parts.last_mut().and_then(|p| p.last_mut()))
                        {
                            if !f.0.is_empty() {
                                m.forwards.push(f);
                            }
                        }
                    }
                    ("note", _) => {
                        if let (Some(mut n), Some(m)) =
                            (note.take(), parts.last_mut().and_then(|p| p.last_mut()))
                        {
                            n.end = after;
                            m.notes.push(n);
                        }
                    }
                    ("measure", _) => {
                        if let Some(m) = parts.last_mut().and_then(|p| p.last_mut()) {
                            m.end = after;
                            m.want = time.map(|(b, bt)| b * 4 * divisions / bt);
                        }
                    }
                    _ => {}
                }
                text.clear();
                continue;
            }
            XmlEvent::Eof => break,
            _ => continue,
        };
        let attr = |k: &[u8]| match &ev {
            XmlEvent::Start(e) | XmlEvent::Empty(e) => e
                .try_get_attribute(k)
                .ok()
                .flatten()
                .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned())),
            _ => None,
        };
        match name.as_str() {
            "part" => {
                parts.push(Vec::new());
                divisions = 1;
                fifths = 0;
                time = None;
            }
            "measure" => {
                let m = MeasureScan {
                    number: attr(b"number").unwrap_or_default(),
                    implicit: attr(b"implicit").as_deref() == Some("yes"),
                    start: before,
                    ..Default::default()
                };
                if let Some(p) = parts.last_mut() {
                    p.push(m);
                }
            }
            "time" => {
                beats = None;
                beat_type = None;
            }
            "note" => {
                note = Some(NoteScan {
                    start: before,
                    voice: "1".into(),
                    staff: 1,
                    octave: 4,
                    divisions,
                    fifths,
                    actual: 1,
                    normal: 1,
                    ..Default::default()
                })
            }
            "forward" => fwd = Some((String::new(), 1, 0)),
            "chord" | "grace" | "rest" if stack.last().map(String::as_str) == Some("note") => {
                if let Some(n) = note.as_mut() {
                    match name.as_str() {
                        "chord" => n.chord = true,
                        "grace" => n.grace = true,
                        _ => n.rest = true,
                    }
                }
            }
            _ => {}
        }
        if !empty {
            stack.push(name);
        }
        text.clear();
    }
    Ok(parts)
}

/// A note's direct child elements: (name, start, end) relative to the note.
pub(crate) fn children(note: &str) -> Vec<(String, usize, usize)> {
    let mut r = Reader::from_str(note);
    r.config_mut().trim_text(false);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut open: Option<(String, usize)> = None;
    loop {
        let before = r.buffer_position() as usize;
        let Ok(ev) = r.read_event() else { break };
        let after = r.buffer_position() as usize;
        match ev {
            XmlEvent::Start(e) => {
                depth += 1;
                if depth == 2 {
                    open = Some((
                        String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                        before,
                    ));
                }
            }
            XmlEvent::Empty(e) if depth == 1 => out.push((
                String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                before,
                after,
            )),
            XmlEvent::End(_) => {
                if depth == 2 {
                    if let Some((n, s)) = open.take() {
                        out.push((n, s, after));
                    }
                }
                depth = depth.saturating_sub(1);
            }
            XmlEvent::Eof => break,
            _ => {}
        }
    }
    out
}

/// Schema order of `<note>` children.
fn rank(name: &str) -> usize {
    const ORDER: [&str; 23] = [
        "grace",
        "cue",
        "chord",
        "pitch",
        "duration",
        "tie",
        "instrument",
        "footnote",
        "level",
        "voice",
        "type",
        "dot",
        "accidental",
        "time-modification",
        "stem",
        "notehead",
        "notehead-text",
        "staff",
        "beam",
        "notations",
        "lyric",
        "play",
        "listen",
    ];
    match name {
        "unpitched" | "rest" => 3,
        _ => ORDER.iter().position(|o| *o == name).unwrap_or(ORDER.len()),
    }
}

/// Insert `frag` into `note` where an element called `name` belongs.
pub(crate) fn insert(note: &str, name: &str, frag: &str) -> String {
    let at = children(note)
        .into_iter()
        .find(|(n, _, _)| rank(n) > rank(name))
        .map(|(_, s, _)| s)
        .unwrap_or_else(|| note.rfind("</note>").unwrap_or(note.len()));
    format!("{}{}{}", &note[..at], frag, &note[at..])
}

/// Remove every direct child for which `pick` holds.
pub(crate) fn remove(note: &str, pick: impl Fn(&str, &str) -> bool) -> String {
    let mut out = note.to_string();
    for (n, s, e) in children(note).into_iter().rev() {
        if pick(&n, &note[s..e]) {
            out.replace_range(s..e, "");
        }
    }
    out
}

fn accidental_name(alter: i32) -> &'static str {
    match alter {
        -2 => "flat-flat",
        -1 => "flat",
        1 => "sharp",
        2 => "double-sharp",
        _ => "natural",
    }
}

fn set_accidental(note: &str, n: &NoteScan, alter: i32) -> Result<String, ParseError> {
    let step = n
        .step
        .as_deref()
        .filter(|_| !n.rest)
        .ok_or_else(|| err("a rest has no accidental"))?;
    let idx = STEPS.iter().position(|s| *s == step).unwrap_or(0);
    let mut out = note.to_string();
    if let Some((_, s, e)) = children(note).into_iter().find(|c| c.0 == "pitch") {
        out.replace_range(s..e, &pitch_xml(idx, alter, n.octave));
    }
    let acc = format!("<accidental>{}</accidental>", accidental_name(alter));
    match children(&out).into_iter().find(|c| c.0 == "accidental") {
        Some((_, s, e)) => out.replace_range(s..e, &acc),
        None => out = insert(&out, "accidental", &acc),
    }
    Ok(out)
}

pub(crate) fn duration_of(
    n: &NoteScan,
    kind: crate::NoteType,
    dots: u8,
) -> Result<u32, ParseError> {
    // whole = 4 quarters; value = div*4*(2^(d+1)-1) / (2^k * 2^d) * normal/actual
    let d = dots as u32;
    let num = n.divisions as u64 * 4 * ((1u64 << (d + 1)) - 1) * n.normal.max(1) as u64;
    let den = (1u64 << (kind.log2_div() + d)) * n.actual.max(1) as u64;
    if !num.is_multiple_of(den) {
        return Err(err(&format!(
            "{} with {dots} dots is not a whole number of divisions ({})",
            kind.as_str(),
            n.divisions
        )));
    }
    Ok((num / den) as u32)
}

fn set_duration(
    note: &str,
    n: &NoteScan,
    kind: crate::NoteType,
    dots: u8,
) -> Result<String, ParseError> {
    let dur = duration_of(n, kind, dots)?;
    let mut out = remove(note, |name, _| name == "dot");
    if let Some((_, s, e)) = children(&out).into_iter().find(|c| c.0 == "duration") {
        out.replace_range(s..e, &format!("<duration>{dur}</duration>"));
    }
    let ty = format!(
        "<type>{}</type>{}",
        kind.as_str(),
        "<dot/>".repeat(dots as usize)
    );
    match children(&out).into_iter().find(|c| c.0 == "type") {
        Some((_, s, e)) => out.replace_range(s..e, &ty),
        None => out = insert(&out, "type", &ty),
    }
    Ok(out)
}

pub(crate) fn has_type(el: &str, ty: &str) -> bool {
    el.contains(&format!("type=\"{ty}\"")) || el.contains(&format!("type='{ty}'"))
}

fn tie_on(note: &str, ty: &str) -> String {
    let mut out = note.to_string();
    if !children(&out)
        .iter()
        .any(|(n, s, e)| n == "tie" && has_type(&out[*s..*e], ty))
    {
        out = insert(&out, "tie", &format!("<tie type=\"{ty}\"/>"));
    }
    let tied = format!("<tied type=\"{ty}\"/>");
    match children(&out).into_iter().find(|c| c.0 == "notations") {
        Some((_, s, e)) => {
            let nt = &out[s..e];
            if !nt.contains(&tied) && !(nt.contains("<tied") && has_type(nt, ty)) {
                let close = s + nt.rfind("</notations>").unwrap_or(nt.len());
                out.insert_str(close, &tied);
            }
        }
        None => out = insert(&out, "notations", &format!("<notations>{tied}</notations>")),
    }
    out
}

pub(crate) fn tie_off(note: &str, ty: &str) -> String {
    let mut out = remove(note, |n, el| n == "tie" && has_type(el, ty));
    if let Some((_, s, e)) = children(&out).into_iter().find(|c| c.0 == "notations") {
        let nt = out[s..e].to_string();
        // Remove <tied .../> (or <tied ...>...</tied>) with this type.
        let mut cleaned = nt.clone();
        let mut from = 0;
        while let Some(i) = cleaned[from..].find("<tied") {
            let a = from + i;
            let end = match cleaned[a..].find("/>") {
                Some(j) if !cleaned[a..a + j].contains('>') => a + j + 2,
                _ => match cleaned[a..].find("</tied>") {
                    Some(j) => a + j + 7,
                    None => break,
                },
            };
            if has_type(&cleaned[a..end], ty) {
                cleaned.replace_range(a..end, "");
            } else {
                from = end;
            }
        }
        if cleaned.trim() == "<notations></notations>" {
            cleaned.clear();
        }
        out.replace_range(s..e, &cleaned);
    }
    out
}

/// COND-22 edits; called by [`crate::edit_note`].
pub(crate) fn edit_note2(
    xml: &str,
    part: usize,
    measure: usize,
    note: usize,
    edit: NoteEdit,
) -> Result<String, ParseError> {
    let parts = scan(xml)?;
    let measures = parts
        .get(part)
        .ok_or_else(|| err(&format!("no part {part}")))?;
    let notes = &measures
        .get(measure)
        .ok_or_else(|| err(&format!("no measure {measure} in part {part}")))?
        .notes;
    let t = notes
        .get(note)
        .ok_or_else(|| err(&format!("no note {note} in measure {measure}")))?;
    let src = |n: &NoteScan| &xml[n.start..n.end];
    // (start, end, new text); applied back to front.
    let mut reps: Vec<(usize, usize, String)> = Vec::new();
    match edit {
        NoteEdit::Accidental(a) => {
            if !(-2..=2).contains(&a) {
                return Err(err("alteration must be -2..=2"));
            }
            reps.push((t.start, t.end, set_accidental(src(t), t, a)?));
        }
        NoteEdit::Duration { kind, dots } => {
            if dots > 2 {
                return Err(err("at most two dots"));
            }
            let head = (0..=note).rev().find(|&i| !notes[i].chord).unwrap_or(0);
            let mut i = head;
            while i < notes.len() && (i == head || notes[i].chord) {
                let n = &notes[i];
                reps.push((n.start, n.end, set_duration(src(n), n, kind, dots)?));
                i += 1;
            }
        }
        NoteEdit::Tie(on) => {
            if t.rest || t.step.is_none() {
                return Err(err("a rest cannot be tied"));
            }
            let flat: Vec<&NoteScan> = measures[measure..].iter().flat_map(|m| &m.notes).collect();
            let same = |n: &NoteScan| n.voice == t.voice && n.staff == t.staff && !n.grace;
            // First onset (non-chord note) after the target in this voice.
            let next = flat
                .iter()
                .position(|n| n.start > t.start && !n.chord && same(n))
                .and_then(|h| {
                    flat[h..]
                        .iter()
                        .enumerate()
                        .take_while(|(k, n)| *k == 0 || n.chord)
                        .map(|(_, n)| *n)
                        .find(|n| same(n) && n.pitch_key() == t.pitch_key())
                });
            if on {
                let nx = next.ok_or_else(|| err("no next note of the same pitch to tie to"))?;
                reps.push((t.start, t.end, tie_on(src(t), "start")));
                reps.push((nx.start, nx.end, tie_on(src(nx), "stop")));
            } else {
                reps.push((t.start, t.end, tie_off(src(t), "start")));
                if let Some(nx) = next {
                    reps.push((nx.start, nx.end, tie_off(src(nx), "stop")));
                }
            }
        }
        _ => return Err(err("not a COND-22 edit")),
    }
    reps.sort_by_key(|r| std::cmp::Reverse(r.0));
    let mut out = xml.to_string();
    for (s, e, r) in reps {
        out.replace_range(s..e, &r);
    }
    Ok(out)
}

/// A voice whose notes do not fill the bar's time signature (COND-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarIssue {
    /// Part index.
    pub part: usize,
    /// Written measure index (0-based).
    pub measure: usize,
    /// The measure's `number` attribute.
    pub number: String,
    pub voice: String,
    pub staff: u32,
    /// Sum of the voice's durations, in divisions.
    pub have: u32,
    /// Bar length from the time signature, in divisions.
    pub want: u32,
}

/// Bars whose voices are too short or too long for the time signature.
/// Pickups (`implicit="yes"`), a short last bar completing a pickup, and bars
/// without a time signature in force are skipped.
pub fn bar_check(xml: &str) -> Result<Vec<BarIssue>, ParseError> {
    let parts = scan(xml)?;
    let mut issues = Vec::new();
    for (p, measures) in parts.iter().enumerate() {
        let pickup = measures.first().is_some_and(|m| m.implicit);
        for (mi, m) in measures.iter().enumerate() {
            let Some(want) = m.want else { continue };
            if m.implicit {
                continue;
            }
            let mut sums: BTreeMap<(u32, String), u32> = BTreeMap::new();
            for n in m.notes.iter().filter(|n| !n.chord && !n.grace) {
                *sums.entry((n.staff, n.voice.clone())).or_default() += n.duration;
            }
            for (v, s, d) in &m.forwards {
                *sums.entry((*s, v.clone())).or_default() += d;
            }
            let last_short = pickup && mi + 1 == measures.len();
            for ((staff, voice), have) in sums {
                if have == want || (last_short && have < want) {
                    continue;
                }
                issues.push(BarIssue {
                    part: p,
                    measure: mi,
                    number: m.number.clone(),
                    voice,
                    staff,
                    have,
                    want,
                });
            }
        }
    }
    Ok(issues)
}
