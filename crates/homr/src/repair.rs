//! Ours, not homr's: repair of bars whose rhythm cannot be right.
//!
//! homr writes down the likeliest next symbol, one at a time, and never looks
//! at whether the bar adds up. In a bar where it does not, we let the same
//! decoder search again, keeping only readings in which every voice follows
//! on without a gap and the bar gets the length its neighbours have. The
//! likeliest of those replaces the bar, unless the decoder finds it far less
//! likely than what it wrote first.
use crate::musicxml::{Frac, Sym};
use crate::transformer::{self, Confidence, Decoder, Next, State, Vocabulary, EOS_TOKEN};
use crate::{Error, Gray, Models, Symbol, System};
use std::collections::BTreeMap;

/// Readings the search keeps in hand.
const WIDTH: usize = 16;
/// Symbols in a bar before the search gives up.
const LONGEST: usize = 90;
/// Alternatives under this probability are not tried.
const UNLIKELY: f32 = 0.002;
/// How much less likely (natural logarithm) the new reading may be.
pub const MARGIN: f32 = 12.0;

/// One reading of a strip: its symbols and the decoder's confidence in each.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub symbols: Vec<Symbol>,
    pub sure: Vec<Confidence>,
}

/// The staff and how its music is written.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub grand: bool,
    /// Second voices are written out to the end, as in choir music. In piano
    /// music they may stop early, and the others go on alone.
    pub strict: bool,
}

/// Follows the voices through a bar.
#[derive(Debug, Clone, Default)]
struct Clock {
    time: Frac,
    /// When each voice (`upper`, `upper2`, `lower`, ...) is free again.
    free: BTreeMap<String, Frac>,
}

impl Clock {
    /// The notes and rests that start together. False when a voice is still
    /// busy, starts late, or a main voice is left out.
    fn add(&mut self, group: &[(String, Frac)], style: Style) -> bool {
        let mut here: BTreeMap<&str, Frac> = BTreeMap::new();
        for (v, d) in group.iter().filter(|g| g.1 > Frac::ZERO) {
            let e = here.entry(v).or_insert(*d);
            *e = (*e).min(*d);
        }
        if here.is_empty() {
            return true; // Only grace notes.
        }
        let mut fits = true;
        if !style.strict {
            // homr waits for the voices that sound; no main voice may be idle.
            let start = here.keys().filter_map(|v| self.free.get(*v)).max();
            let start = start.copied().unwrap_or(self.time).max(self.time);
            fits = mains(style.grand)
                .iter()
                .all(|v| self.free.get(*v).is_none_or(|&f| f >= start));
            self.time = start;
        }
        for (v, d) in here {
            fits &= match self.free.get(v) {
                Some(&f) => f == self.time || (!style.strict && v.ends_with('2') && f < self.time),
                None => v.ends_with('2') || self.time == Frac::ZERO,
            };
            self.free.insert(v.to_string(), self.time + d);
        }
        for v in mains(style.grand) {
            fits &= self.free.get(*v).is_some_and(|&f| f > self.time);
        }
        let next = self.free.values().filter(|&&f| f > self.time).min();
        self.time = next.copied().unwrap_or(self.time);
        fits
    }

    /// The end of the bar, when the main voices agree on it.
    fn end(&self, grand: bool) -> Option<Frac> {
        let mut ends = mains(grand).iter().map(|v| self.free.get(*v).copied());
        let first = ends.next()??;
        let last = self.free.values().max().copied()?;
        (last == first && ends.all(|e| e == Some(first))).then_some(first)
    }
}

fn mains(grand: bool) -> &'static [&'static str] {
    if grand {
        &["upper", "lower"]
    } else {
        &["upper"]
    }
}

/// A bar of a reading: its symbols without the clef, key and time that open
/// it, and its length when the rhythm fits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bar {
    from: usize,
    pub to: usize,
    pub length: Option<Frac>,
    /// The end of the last voice, right or wrong.
    span: Frac,
    /// Only whole-bar rests: as long as the bar is in the other staves.
    pub tacet: bool,
    /// Closed by a repeat or double bar line: there a short bar is normal.
    sign: bool,
}

fn is_grace(s: &Sym) -> bool {
    s.is_note_or_rest() && s.fraction() == Frac::ZERO
}

/// Whether the main voice `v` has nothing but a whole rest. That is how a bar
/// of rest is written, whatever the time signature is.
fn rests(syms: &[Sym], v: &str) -> bool {
    let mut mine = syms
        .iter()
        .filter(|s| s.is_note_or_rest() && s.position.starts_with(v));
    mine.next().is_some_and(|s| s.rhythm == "rest_1") && mine.next().is_none()
}

pub(crate) fn is_head(s: &Sym) -> bool {
    ["clef", "keySignature", "timeSignature"]
        .iter()
        .any(|k| s.rhythm.starts_with(k))
}

pub(crate) fn bars(symbols: &[Symbol], style: Style) -> Vec<Bar> {
    let syms: Vec<Sym> = symbols.iter().map(|s| Sym::parse(s)).collect();
    let bar = |mut from: usize, to: usize| {
        while from + 1 < to
            && (is_head(&syms[from]) || (syms[from].rhythm == "chord" && is_head(&syms[from + 1])))
        {
            from += 1;
        }
        let (mut clock, mut group, mut chord, mut fits) = (Clock::default(), vec![], false, true);
        // A staff of a grand staff that rests is as long as the other one.
        let resting = mains(style.grand)
            .iter()
            .filter(|v| rests(&syms[from..to], v));
        let resting: Vec<&str> = resting.copied().collect();
        let tacet = resting.len() == mains(style.grand).len();
        let style = Style {
            grand: style.grand && (tacet || resting.is_empty()),
            ..style
        };
        let silent = |s: &Sym| !tacet && resting.iter().any(|v| s.position.starts_with(v));
        for s in &syms[from..to] {
            if s.rhythm == "chord" {
                chord = true;
                continue;
            }
            if s.is_note_or_rest() && !silent(s) {
                if !chord && !group.is_empty() {
                    fits &= clock.add(&std::mem::take(&mut group), style);
                }
                let voice = match resting.is_empty() || tacet {
                    true => s.position.clone(),
                    false => s.position.replace("lower", "upper"),
                };
                group.push((voice, s.fraction()));
            }
            chord = false;
        }
        fits &= clock.add(&group, style);
        Bar {
            from,
            to,
            length: clock.end(style.grand).filter(|_| fits),
            span: clock.free.values().max().copied().unwrap_or(Frac::ZERO),
            tacet,
            sign: to == 0 || syms[to - 1].rhythm != "barline",
        }
    };
    let mut out = Vec::new();
    let (mut from, mut seen) = (0, false);
    for (i, s) in syms.iter().enumerate() {
        seen |= s.is_note_or_rest();
        if s.is_barline_or_repeat() && (seen || s.rhythm != "repeatStart") {
            out.push(bar(from, i + 1));
            (from, seen) = (i + 1, false);
        }
    }
    if seen {
        out.push(bar(from, syms.len()));
    }
    out
}

/// The value most of `v` have, and how many; the first when several do.
fn mode(v: &[Frac]) -> Option<(Frac, usize)> {
    let count = |x: Frac| v.iter().filter(|&&y| y == x).count();
    v.iter().rev().map(|&x| (x, count(x))).max_by_key(|x| x.1)
}

/// For every strip and bar the lengths a new reading may have; none when the
/// bar can stay as it is. `order` is [`crate::musicxml::strip_order`].
pub(crate) fn wanted(order: &[(usize, usize)], read: &[Vec<Bar>]) -> Vec<Vec<Vec<Frac>>> {
    let lengths = |of: &dyn Fn(usize) -> bool| -> Vec<Frac> {
        (0..read.len())
            .filter(|&j| of(j))
            .flat_map(|j| read[j].iter().filter(|b| !b.tacet).filter_map(|b| b.length))
            .collect()
    };
    let page = mode(&lengths(&|_| true));
    let systems = order.iter().map(|o| o.0);
    let (first, last) = (systems.clone().min(), systems.max());
    (0..read.len())
        .map(|i| {
            let system = order[i].0;
            let row: Vec<usize> = (0..read.len())
                .filter(|&j| order[j].0 == system && read[j].len() == read[i].len())
                .collect();
            let usual = mode(&lengths(&|j| order[j].0 == system))
                .filter(|m| m.1 > 1)
                .or(page);
            let n = read[i].len();
            (0..n)
                .map(|k| {
                    let b = &read[i][k];
                    if b.tacet {
                        return vec![];
                    }
                    let others: Vec<Frac> = row
                        .iter()
                        .filter(|&&j| j != i && !read[j][k].tacet)
                        .filter_map(|&j| read[j][k].length)
                        .collect();
                    let theirs = mode(&others);
                    let agreed = theirs.filter(|t| t.1 == others.len()).map(|t| t.0);
                    // The other staves decide when they agree among themselves;
                    // one that has the usual length outweighs the short ones.
                    let normal = usual.map(|u| u.0);
                    let backed = normal.filter(|u| others.contains(u));
                    let Some(want) = backed.or(agreed.filter(|_| others.len() > 1)).or(normal)
                    else {
                        return vec![];
                    };
                    let alone = others.is_empty();
                    if b.length == Some(want) || (b.length.is_some() && b.length == normal) {
                        return vec![];
                    }
                    // Short in every staff. That is meant at the edges, beside a
                    // repeat, and when a neighbour makes up for it.
                    let short = b.length.is_some() && backed.is_none();
                    if short {
                        let (Some(u), Some(l)) = (normal, b.length) else {
                            return vec![];
                        };
                        let near = |x: Option<&Bar>| x.is_none_or(|x| x.span + l == u);
                        let before = k.checked_sub(1).map(|p| &read[i][p]);
                        let meant = near(before)
                            || near(read[i].get(k + 1))
                            || b.sign
                            || before.is_some_and(|x| x.sign);
                        return if meant || l > u { vec![] } else { vec![u] };
                    }
                    // A bar line was missed here: not a matter of rhythm.
                    if b.span + b.span >= want * Frac::int(3) {
                        return vec![];
                    }
                    let mut out = vec![want];
                    // A pickup, or the last bar that makes up for it.
                    let edge =
                        (Some(system) == first && k == 0) || (Some(system) == last && k + 1 == n);
                    if edge && alone && b.span > Frac::ZERO && b.span < want {
                        out.push(b.span);
                    }
                    out
                })
                .collect()
        })
        .collect()
}

/// The symbol with token numbers, as fed back to the decoder.
type Tokens = [i64; 5];

/// One reading the search follows.
#[derive(Clone)]
struct Path {
    state: State,
    score: f32,
    clock: Clock,
    group: Vec<(String, Frac)>,
    chord: bool,
    graces: usize,
    out: Vec<(Symbol, Confidence, Tokens)>,
}

fn best(v: &[f32], from: usize) -> usize {
    from + transformer::argmax(&v[from..])
}

/// The ways to go on from `next`, likeliest first: tokens (rhythm, pitch,
/// lift, position) and their confidence.
fn choices(next: &Next, vocab: &Vocabulary) -> Vec<([usize; 4], Confidence)> {
    let p = transformer::probability;
    let mut rhythms: Vec<usize> = (0..next.rhythm.len()).collect();
    rhythms.sort_by(|&a, &b| next.rhythm[b].total_cmp(&next.rhythm[a]));
    let mut out = Vec::new();
    for &r in rhythms.iter().take(5) {
        let sure = p(&next.rhythm, r);
        if sure < UNLIKELY {
            break;
        }
        let text = vocab.rhythm.get(r).map_or("", |s| s.as_str());
        let (note, rest) = (text.starts_with("note"), text.starts_with("rest"));
        // Token 0 is "no such thing", 1 is "none": only notes have a pitch.
        let pitch = if note {
            best(&next.pitch, 2)
        } else {
            best(&next.pitch, 0)
        };
        let lift = if note {
            best(&next.lift, 1)
        } else {
            best(&next.lift, 0)
        };
        let mut positions: Vec<usize> = if note || rest {
            (1..next.position.len()).collect()
        } else {
            vec![best(&next.position, 0)]
        };
        positions.sort_by(|&a, &b| next.position[b].total_cmp(&next.position[a]));
        for (n, &at) in positions.iter().take(3).enumerate() {
            let position = p(&next.position, at);
            if n > 0 && position < 0.03 {
                break;
            }
            out.push((
                [r, pitch, lift, at],
                Confidence {
                    rhythm: sure,
                    pitch: p(&next.pitch, pitch),
                    lift: p(&next.lift, lift),
                    position,
                },
            ));
        }
    }
    out
}

fn likelihood(c: &Confidence, timed: bool) -> f32 {
    let ln = |p: f32| p.max(1e-6).ln();
    if timed {
        ln(c.rhythm) + ln(c.pitch) + ln(c.lift) + ln(c.position)
    } else {
        ln(c.rhythm)
    }
}

/// The likeliest bar from `start` on that fits and is as long as one of
/// `wanted`, with at most `graces` grace notes, and its score.
fn search(
    models: &mut Models,
    decoder: &Decoder,
    vocab: &Vocabulary,
    start: &State,
    style: Style,
    wanted: &[Frac],
    graces: usize,
) -> Result<Option<Path>, Error> {
    let longest = wanted.iter().copied().max().unwrap_or(Frac::ZERO);
    let mut paths = vec![Path {
        state: start.clone(),
        score: 0.0,
        clock: Clock::default(),
        group: vec![],
        chord: false,
        graces: 0,
        out: vec![],
    }];
    let mut done: Option<Path> = None;
    for _ in 0..LONGEST {
        let mut grown: Vec<Path> = Vec::new();
        for path in paths.iter().filter(|p| !p.state.is_full()) {
            let next = decoder.step(models, &path.state)?;
            for (t, sure) in choices(&next, vocab) {
                let mut p = path.clone();
                let ends = t[0] == EOS_TOKEN;
                let symbol = if ends {
                    Sym::new("")
                } else {
                    Sym::parse(&next.symbol(vocab, t[0], t[1], t[2], t[3])?.to_string())
                };
                let timed = symbol.is_note_or_rest();
                // A note made into a grace note takes no time: that would make
                // any bar fit.
                if is_grace(&symbol) {
                    p.graces += 1;
                    if p.graces > graces {
                        continue;
                    }
                }
                p.score += likelihood(&sure, timed);
                if symbol.rhythm == "chord" {
                    p.chord = true;
                } else {
                    if !p.chord && !p.group.is_empty() {
                        let group = std::mem::take(&mut p.group);
                        if !p.clock.add(&group, style)
                            || p.clock.free.values().any(|&f| f > longest)
                        {
                            continue;
                        }
                    }
                    if timed {
                        p.group.push((symbol.position.clone(), symbol.fraction()));
                    }
                    p.chord = false;
                }
                let bar = symbol.is_barline_or_repeat() && !p.clock.free.is_empty();
                if !ends {
                    let last = [
                        t[0] as i64,
                        t[1] as i64,
                        t[2] as i64,
                        next.articulation as i64,
                        next.slur as i64,
                    ];
                    p.state = next.follow(last);
                    p.out.push((symbol.to_string(), sure, last));
                }
                if ends || bar {
                    let fits = p
                        .clock
                        .end(style.grand)
                        .is_some_and(|e| wanted.contains(&e));
                    if fits && done.as_ref().is_none_or(|d| p.score > d.score) {
                        done = Some(p);
                    }
                    continue;
                }
                grown.push(p);
            }
        }
        grown.sort_by(|a, b| b.score.total_cmp(&a.score));
        grown.truncate(WIDTH);
        if let Some(d) = &done {
            grown.retain(|p| p.score > d.score);
        }
        if grown.is_empty() {
            break;
        }
        paths = grown;
    }
    Ok(done)
}

fn tokens(vocab: &Vocabulary, s: &Symbol) -> Option<Tokens> {
    let s = Sym::parse(s);
    let at = |list: &[String], t: &str| list.iter().position(|x| x == t).map(|i| i as i64);
    Some([
        at(&vocab.rhythm, &s.rhythm)?,
        at(&vocab.pitch, &s.pitch)?,
        at(&vocab.lift, &s.lift)?,
        at(&vocab.articulation, &s.articulation)?,
        at(&vocab.slur, &s.slur)?,
    ])
}

/// Search the bars of a strip again that have wanted lengths. The decoder
/// follows the reading up to each of them. Returns how many changed.
fn strip(
    models: &mut Models,
    picture: &Gray,
    style: Style,
    reading: &mut Reading,
    wanted: &[Vec<Frac>],
    margin: f32,
) -> Result<usize, Error> {
    let vocab = Vocabulary::default();
    let (n, context) = transformer::encode(models, picture)?;
    let decoder = Decoder::new(n, &context)?;
    let mut state = decoder.start()?;
    let old = bars(&reading.symbols, style);
    let mut out = Reading::default();
    let mut at = 0;
    let mut changed = 0;
    for (bar, want) in old.iter().zip(wanted) {
        if want.is_empty() {
            continue;
        }
        for k in at..bar.from {
            let known = tokens(&vocab, &reading.symbols[k]);
            let Some(t) = known.filter(|_| !state.is_full()) else {
                return Ok(0); // Leave the strip as it was.
            };
            state = decoder.step(models, &state)?.follow(t);
            out.symbols.push(reading.symbols[k].clone());
            out.sure.push(reading.sure[k]);
        }
        at = bar.from;
        let first: f32 = (bar.from..bar.to)
            .map(|k| {
                likelihood(
                    &reading.sure[k],
                    Sym::parse(&reading.symbols[k]).is_note_or_rest(),
                )
            })
            .sum();
        let graces = reading.symbols[bar.from..bar.to]
            .iter()
            .filter(|s| is_grace(&Sym::parse(s)))
            .count();
        if let Some(p) = search(models, &decoder, &vocab, &state, style, want, graces)? {
            if p.score > first - margin {
                for (s, c, _) in p.out {
                    out.symbols.push(s);
                    out.sure.push(c);
                }
                state = p.state;
                at = bar.to;
                changed += 1;
            }
        }
    }
    out.symbols.extend_from_slice(&reading.symbols[at..]);
    out.sure.extend_from_slice(&reading.sure[at..]);
    *reading = out;
    Ok(changed)
}

/// How the music of each strip is written: strict where nearly every bar that
/// adds up at all does so with every voice written out.
pub(crate) fn styles(
    systems: &[System],
    order: &[(usize, usize)],
    readings: &[Reading],
) -> Vec<Style> {
    let grand = |i: usize| systems[order[i].0].staffs[order[i].1].grandstaff;
    let fitting = |grand_staff: bool, strict: bool| {
        (0..readings.len())
            .filter(|&i| grand(i) == grand_staff)
            .flat_map(|i| {
                let style = Style {
                    grand: grand_staff,
                    strict,
                };
                bars(&readings[i].symbols, style)
            })
            .filter(|b| b.length.is_some())
            .count()
    };
    let style = |grand: bool| Style {
        grand,
        strict: 5 * fitting(grand, true) >= 4 * fitting(grand, false),
    };
    let styles = [style(false), style(true)];
    (0..readings.len())
        .map(|i| styles[grand(i) as usize])
        .collect()
}

/// Repair the readings of a page. `pictures` are the strips they came from,
/// both in the order of [`crate::musicxml::strip_order`]. Returns how many
/// bars were read anew.
pub fn page(
    models: &mut Models,
    systems: &[System],
    pictures: &[Gray],
    readings: &mut [Reading],
    margin: f32,
    progress: &mut dyn FnMut(f32),
) -> Result<usize, Error> {
    let order = crate::musicxml::strip_order(systems);
    let styles = styles(systems, &order, readings);
    let read: Vec<Vec<Bar>> = readings
        .iter()
        .enumerate()
        .map(|(i, r)| bars(&r.symbols, styles[i]))
        .collect();
    let mut changed = 0;
    for (i, want) in wanted(&order, &read).iter().enumerate() {
        progress(i as f32 / order.len() as f32);
        if want.iter().any(|w| !w.is_empty()) {
            changed += strip(
                models,
                &pictures[i],
                styles[i],
                &mut readings[i],
                want,
                margin,
            )?;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(bars: &[&str]) -> Vec<Symbol> {
        let note = |n: &str| match n.split_once(':') {
            Some((r, voice)) => format!("note_{r} C4 _ _ _ {voice}"),
            None if n == "+" => "chord . . . . .".into(),
            None => format!("note_{n} C4 _ _ _ upper"),
        };
        let mut out = vec!["clef_G2 _ _ _ _ upper".to_string()];
        for b in bars {
            out.extend(b.split(' ').map(note));
            out.push("barline . . . . .".into());
        }
        out
    }

    fn choir(grand: bool) -> Style {
        Style {
            grand,
            strict: true,
        }
    }

    fn lengths(symbols: &[Symbol], grand: bool) -> Vec<Option<Frac>> {
        bars(symbols, choir(grand))
            .iter()
            .map(|b| b.length)
            .collect()
    }

    const FOUR: Frac = Frac::ONE;

    #[test]
    fn lib_10_a_bar_fits_when_every_voice_follows_on() {
        let whole = Some(FOUR);
        // One voice; two voices in step; a second voice only for a while.
        let s = strip(&[
            "4 4 2",
            "2 + 4:upper2 4:upper2 2 + 2:upper2",
            "2 + 4:upper2 2",
        ]);
        assert_eq!(lengths(&s, false), [whole, whole, None]);
        let piano = Style {
            grand: false,
            strict: false,
        };
        assert!(bars(&s, piano).iter().all(|b| b.length == whole));
        // A quarter read as an eighth: the next note comes too early.
        let wrong = strip(&["2 + 8:upper2 4:upper2 2 + 2:upper2"]);
        assert_eq!(lengths(&wrong, false), [None]);
        // A piano's hands must end together.
        let s = strip(&["1 + 1:lower", "1 + 2:lower"]);
        assert_eq!(lengths(&s, true), [whole, None]);
    }

    #[test]
    fn lib_10_the_clef_that_opens_a_bar_is_not_searched_again() {
        let s = strip(&["1", "1"]);
        let b = bars(&s, choir(false));
        assert_eq!((b[0].from, b[0].to), (1, 3));
        assert_eq!((b[1].from, b[1].to), (3, 5));
    }

    fn want(strips: &[&[&str]]) -> Vec<Vec<usize>> {
        let read: Vec<Vec<Bar>> = strips
            .iter()
            .map(|s| bars(&strip(s), choir(false)))
            .collect();
        let order: Vec<(usize, usize)> = (0..strips.len()).map(|i| (0, i)).collect();
        wanted(&order, &read)
            .iter()
            .map(|s| s.iter().map(Vec::len).collect())
            .collect()
    }

    #[test]
    fn lib_10_a_staff_shorter_than_the_others_is_read_again() {
        let (four, three): (&[&str], &[&str]) = (&["1", "2 2", "1"], &["1", "2 4", "1"]);
        assert_eq!(
            want(&[four, three, four]),
            [[0, 0, 0], [0, 1, 0], [0, 0, 0]]
        );
    }

    #[test]
    fn lib_10_a_bar_short_in_every_staff_is_meant_to_be() {
        let pickup: &[&str] = &["4", "1", "1", "2."];
        assert_eq!(want(&[pickup, pickup]), [[0; 4], [0; 4]]);
        assert_eq!(want(&[pickup]), [[0; 4]]);
    }

    #[test]
    fn lib_10_a_short_bar_in_the_middle_is_read_again() {
        let s: &[&str] = &["1", "1", "2.", "1", "1"];
        assert_eq!(want(&[s, s]), [[0, 0, 1, 0, 0], [0, 0, 1, 0, 0]]);
        // Split by a repeat or a line: 3 + 1 beats.
        let s: &[&str] = &["1", "1", "2.", "4", "1", "1"];
        assert_eq!(want(&[s, s]), [[0; 6], [0; 6]]);
    }

    #[test]
    fn lib_10_the_staff_that_is_right_is_not_outvoted() {
        let (four, three): (&[&str], &[&str]) = (&["1", "1", "1", "1"], &["1", "2.", "1", "1"]);
        assert_eq!(want(&[four, three, three])[0], [0; 4]);
    }

    #[test]
    fn lib_10_a_missed_bar_line_is_left_alone() {
        assert_eq!(want(&[&["1", "1 1", "1", "1"]]), [[0; 4]]);
    }

    #[test]
    fn lib_10_grace_notes_are_told_from_timed_notes() {
        assert!(is_grace(&Sym::parse("note_8G C5 _ _ _ upper")));
        assert!(!is_grace(&Sym::parse("note_8 C5 _ _ _ upper")));
        assert!(!is_grace(&Sym::parse("chord . . . . .")));
    }

    #[test]
    fn lib_10_a_whole_rest_lasts_as_long_as_the_bar() {
        let rest = |s: &str| s.replace("note_1 C4", "rest_1 _");
        let read = |grand, b: &[&str]| -> Vec<Bar> {
            let s: Vec<Symbol> = strip(b).iter().map(|s| rest(s)).collect();
            bars(&s, choir(grand))
        };
        let half = |n| Some(Frac::new(n, 2));
        let single = read(false, &["1", "2."]);
        assert!(single[0].tacet && !single[1].tacet);
        // The right hand rests, then the left, then both, in 3/2.
        let piano = read(
            true,
            &[
                "1 + 2:lower 2:lower 2:lower",
                "2 + 1:lower 2 2",
                "1 + 1:lower",
            ],
        );
        let got: Vec<_> = piano.iter().map(|b| (b.length, b.tacet)).collect();
        assert_eq!(got[..2], [(half(3), false), (half(3), false)]);
        assert!(got[2].1);
    }

    #[test]
    fn lib_10_the_decoder_can_follow_what_it_wrote() {
        let vocab = Vocabulary::default();
        for s in [
            "note_4 C4 # _ slurStart upper",
            "barline . . . . .",
            "chord . . . . .",
        ] {
            assert!(tokens(&vocab, &s.to_string()).is_some(), "{s}");
        }
        assert!(tokens(&vocab, &"nonsense . . . . .".to_string()).is_none());
    }
}
