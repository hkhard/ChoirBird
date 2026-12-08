//! COND-22 phase 3: insert, chord add, delete, time change and lyrics.
//! Text-level like [`crate::edit_note`]: only the addressed elements change
//! and every other byte stays identical.

use crate::edit::{key_alter, pitch_xml, step_str, NoteEdit, STEPS};
use crate::edit2::{children, duration_of, err, has_type, insert, remove, scan, tie_off, NoteScan};
use crate::model::Pitch;
use crate::parse::ParseError;

/// The whitespace run that ends at byte `at`.
fn ws_before(xml: &str, at: usize) -> &str {
    let s = xml[..at].trim_end_matches([' ', '\t', '\n', '\r']);
    &xml[s.len()..at]
}

fn step_index(p: &Pitch) -> usize {
    STEPS
        .iter()
        .position(|s| *s == step_str(p.step))
        .unwrap_or(0)
}

/// `<voice>` and `<staff>` children, only where the source note has them.
fn has_child(note: &str, name: &str) -> bool {
    children(note).iter().any(|c| c.0 == name)
}

fn apply(xml: &str, mut reps: Vec<(usize, usize, String)>) -> String {
    reps.sort_by_key(|r| std::cmp::Reverse(r.0));
    let mut out = xml.to_string();
    for (s, e, r) in reps {
        out.replace_range(s..e, &r);
    }
    out
}

/// Phase-3 edits; called by [`crate::edit_note`].
pub(crate) fn edit_note3(
    xml: &str,
    part: usize,
    measure: usize,
    note: usize,
    edit: NoteEdit,
) -> Result<String, ParseError> {
    let parts = scan(xml)?;
    if let NoteEdit::Time { beats, beat_type } = edit {
        return time_change(xml, &parts, measure, beats, beat_type);
    }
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
    let head = (0..=note).rev().find(|&i| !notes[i].chord).unwrap_or(0);
    let mut last = head;
    while last + 1 < notes.len() && notes[last + 1].chord {
        last += 1;
    }
    let mut reps: Vec<(usize, usize, String)> = Vec::new();
    match edit {
        NoteEdit::Insert { pitch, kind, dots } => {
            if dots > 2 {
                return Err(err("at most two dots"));
            }
            let plain = NoteScan {
                actual: 1,
                normal: 1,
                ..t.clone()
            };
            let dur = duration_of(&plain, kind, dots)?;
            let body = match pitch {
                Some(p) => {
                    let st = step_index(&p);
                    pitch_xml(st, key_alter(st, t.fifths), p.octave)
                }
                None => "<rest/>".to_string(),
            };
            let new = build(src(t), t, &body, dur, kind.as_str(), dots, None);
            let at = notes[last].end;
            let ws = ws_before(xml, notes[head].start);
            reps.push((at, at, format!("{ws}{new}")));
        }
        NoteEdit::ChordAdd(p) => {
            if t.rest || t.step.is_none() {
                return Err(err("cannot add a pitch to a rest"));
            }
            let s = src(t);
            let kids = children(s);
            let get = |name: &str| {
                kids.iter()
                    .find(|c| c.0 == name)
                    .map(|c| s[c.1..c.2].to_string())
            };
            let ty = get("type").map(|x| {
                x.trim_start_matches("<type>")
                    .trim_end_matches("</type>")
                    .to_string()
            });
            let dots = kids.iter().filter(|c| c.0 == "dot").count() as u8;
            let tm = get("time-modification");
            let pitch = pitch_xml(step_index(&p), p.alter, p.octave);
            let mut new = build(
                s,
                t,
                &format!("<chord/>{pitch}"),
                t.duration,
                ty.as_deref().unwrap_or(""),
                dots,
                tm.as_deref(),
            );
            if ty.is_none() {
                new = new.replace("<type></type>", "");
            }
            let at = notes[last].end;
            let ws = ws_before(xml, notes[head].start);
            reps.push((at, at, format!("{ws}{new}")));
        }
        NoteEdit::Delete => {
            let s = src(t);
            let ws = ws_before(xml, t.start);
            reps.push((t.start - ws.len(), t.end, String::new()));
            if !t.chord && last > head {
                let m = &notes[head + 1];
                let ms = src(m);
                reps.push((m.start, m.end, remove(ms, |n, _| n == "chord")));
            }
            let tie = |ty: &str| {
                children(s)
                    .iter()
                    .any(|(n, a, b)| n == "tie" && has_type(&s[*a..*b], ty))
            };
            if t.pitch_key().is_some() {
                let flat: Vec<&NoteScan> = measures.iter().flat_map(|m| &m.notes).collect();
                let same = |n: &NoteScan| {
                    n.voice == t.voice
                        && n.staff == t.staff
                        && !n.grace
                        && n.pitch_key() == t.pitch_key()
                };
                if tie("stop") {
                    if let Some(p) = flat.iter().rev().find(|n| n.end <= t.start && same(n)) {
                        reps.push((p.start, p.end, tie_off(src(p), "start")));
                    }
                }
                if tie("start") {
                    if let Some(nx) = flat.iter().find(|n| n.start >= t.end && same(n)) {
                        // A promoted chord member is also rewritten; keep one rewrite.
                        if !reps.iter().any(|r| r.0 == nx.start) {
                            reps.push((nx.start, nx.end, tie_off(src(nx), "stop")));
                        }
                    }
                }
            }
        }
        _ => return Err(err("not a COND-22 phase-3 edit")),
    }
    Ok(apply(xml, reps))
}

/// A new `<note>` in schema order, voice/staff copied when `src` has them.
fn build(
    src: &str,
    t: &NoteScan,
    body: &str,
    dur: u32,
    ty: &str,
    dots: u8,
    tm: Option<&str>,
) -> String {
    let mut s = format!("<note>{body}<duration>{dur}</duration>");
    if has_child(src, "voice") {
        s.push_str(&format!("<voice>{}</voice>", t.voice));
    }
    s.push_str(&format!("<type>{ty}</type>"));
    s.push_str(&"<dot/>".repeat(dots as usize));
    if let Some(tm) = tm {
        s.push_str(tm);
    }
    if has_child(src, "staff") {
        s.push_str(&format!("<staff>{}</staff>", t.staff));
    }
    s.push_str("</note>");
    s
}

/// Schema order of `<attributes>` children.
fn attr_rank(name: &str) -> usize {
    const ORDER: [&str; 14] = [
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
        "for-part",
        "directive",
        "measure-style",
    ];
    ORDER.iter().position(|o| *o == name).unwrap_or(ORDER.len())
}

fn time_change(
    xml: &str,
    parts: &[Vec<crate::edit2::MeasureScan>],
    measure: usize,
    beats: u8,
    beat_type: u8,
) -> Result<String, ParseError> {
    if beats == 0 || beat_type == 0 || !beat_type.is_power_of_two() || beat_type > 64 {
        return Err(err(
            "time signature needs beats >= 1 and beat type 1..64, a power of two",
        ));
    }
    let time = format!("<time><beats>{beats}</beats><beat-type>{beat_type}</beat-type></time>");
    let mut reps = Vec::new();
    for (p, measures) in parts.iter().enumerate() {
        let m = measures
            .get(measure)
            .ok_or_else(|| err(&format!("no measure {measure} in part {p}")))?;
        let mt = &xml[m.start..m.end];
        let kids = children(mt);
        if let Some((_, a, b)) = kids.iter().find(|c| c.0 == "attributes") {
            let at = &mt[*a..*b];
            let new = if at.ends_with("/>") {
                format!("<attributes>{time}</attributes>")
            } else {
                let ak = children(at);
                if let Some((_, s, e)) = ak.iter().find(|c| c.0 == "time") {
                    format!("{}{time}{}", &at[..*s], &at[*e..])
                } else {
                    let pos = ak
                        .iter()
                        .find(|c| attr_rank(&c.0) > attr_rank("time"))
                        .map(|c| c.1)
                        .unwrap_or_else(|| at.rfind("</attributes>").unwrap_or(at.len()));
                    format!("{}{time}{}", &at[..pos], &at[pos..])
                }
            };
            reps.push((m.start + a, m.start + b, new));
        } else {
            let attrs = format!("<attributes>{time}</attributes>");
            match kids.first() {
                Some((n, _, e)) if n == "print" => reps.push((m.start + e, m.start + e, attrs)),
                Some((_, s, _)) => {
                    let ws = ws_before(mt, *s);
                    reps.push((m.start + s, m.start + s, format!("{attrs}{ws}")));
                }
                None => {
                    let s = m.start + mt.rfind("</measure>").unwrap_or(mt.len());
                    reps.push((s, s, attrs));
                }
            }
        }
    }
    Ok(apply(xml, reps))
}

fn lyric_number(el: &str) -> Option<u32> {
    let tag = &el[..el.find('>').unwrap_or(el.len())];
    let i = tag.find("number=")? + 7;
    let q = tag[i..].chars().next()?;
    let rest = &tag[i + 1..];
    rest[..rest.find(q)?].trim().parse().ok()
}

/// COND-22: set lyric `verse` (1-based) of note `note` (indexed as in
/// [`crate::edit_note`]) to `text` with an optional `syllabic` (`single`,
/// `begin`, `middle` or `end`). An existing lyric keeps its other children;
/// empty `text` removes the lyric. Error on a rest.
pub fn edit_lyric(
    xml: &str,
    part: usize,
    measure: usize,
    note: usize,
    verse: u8,
    text: &str,
    syllabic: Option<&str>,
) -> Result<String, ParseError> {
    if verse == 0 {
        return Err(err("verses count from 1"));
    }
    if let Some(s) = syllabic {
        if !["single", "begin", "middle", "end"].contains(&s) {
            return Err(err(&format!("bad syllabic {s}")));
        }
    }
    let parts = scan(xml)?;
    let t = parts
        .get(part)
        .and_then(|p| p.get(measure))
        .and_then(|m| m.notes.get(note))
        .ok_or_else(|| {
            err(&format!(
                "no note {note} in measure {measure} of part {part}"
            ))
        })?;
    if t.rest || t.step.is_none() {
        return Err(err("a rest has no lyric"));
    }
    let s = &xml[t.start..t.end];
    let kids = children(s);
    let lyrics: Vec<_> = kids.iter().filter(|c| c.0 == "lyric").collect();
    let v = verse as u32;
    let found = lyrics
        .iter()
        .find(|c| lyric_number(&s[c.1..c.2]).unwrap_or(1) == v);
    let syl = syllabic
        .map(|x| format!("<syllabic>{x}</syllabic>"))
        .unwrap_or_default();
    let txt = format!("<text>{}</text>", quick_xml::escape::escape(text));
    let new = match found {
        Some((_, a, b)) if text.is_empty() => format!("{}{}", &s[..*a], &s[*b..]),
        None if text.is_empty() => return Ok(xml.to_string()),
        Some((_, a, b)) => {
            let el = &s[*a..*b];
            let mut lk = children(el);
            let mut out = el.to_string();
            // Replace the text run (first <text> to last <text>, elisions included).
            let texts: Vec<_> = lk.iter().filter(|c| c.0 == "text").cloned().collect();
            if let (Some(f), Some(l)) = (texts.first(), texts.last()) {
                out.replace_range(f.1..l.2, &txt);
            } else {
                let close = out.rfind("</lyric>").unwrap_or(out.len());
                out.insert_str(close, &txt);
            }
            lk = children(&out);
            match lk.iter().find(|c| c.0 == "syllabic") {
                Some((_, x, y)) => out.replace_range(*x..*y, &syl),
                None => {
                    let pos = lk.iter().find(|c| c.0 == "text").map(|c| c.1).unwrap_or(0);
                    out.insert_str(pos, &syl);
                }
            }
            format!("{}{out}{}", &s[..*a], &s[*b..])
        }
        None => {
            let frag = format!("<lyric number=\"{v}\">{syl}{txt}</lyric>");
            match lyrics
                .iter()
                .find(|c| lyric_number(&s[c.1..c.2]).unwrap_or(1) > v)
            {
                Some((_, a, _)) => format!("{}{frag}{}", &s[..*a], &s[*a..]),
                None => {
                    // After the last lyric, else at the schema position.
                    match lyrics.last() {
                        Some((_, _, b)) => format!("{}{frag}{}", &s[..*b], &s[*b..]),
                        None => insert(s, "lyric", &frag),
                    }
                }
            }
        }
    };
    Ok(apply(xml, vec![(t.start, t.end, new)]))
}
