//! Ours, not homr's: which bars of a reading may be wrong (LIB-10).
//!
//! A bar of a staff is doubted when
//! - the rhythm does not add up, or not to what the other staves of the
//!   system have (then the whole system's bar is doubted), or
//! - the bar is shorter than usual without a reason, such as a pickup, or
//! - the decoder was unsure of a symbol in it. Each branch has its own limit:
//!   a sure decoder says 0.90 for the rhythm but over 0.999 for the pitch, so
//!   0.97 is a clear doubt about a pitch and none about a rhythm, or
//! - the clef, key or time at the head of the line was unsure. That counts for
//!   the rest of the line.
//!
//! The limits were chosen on known pieces, see `tools/omr/accuracy/README.md`.
use crate::musicxml::{strip_order, Frac, Sym};
use crate::repair::{self, Bar, Reading};
use crate::transformer::Confidence;
use crate::System;

/// What the decoder says about a rhythm it is sure of.
const SURE_RHYTHM: f32 = 0.9;
/// Under these a symbol is doubted.
const RHYTHM: f32 = 0.5 * SURE_RHYTHM;
const PITCH: f32 = 0.99;
const LIFT: f32 = 0.995;
const POSITION: f32 = 0.5;
const HEAD: f32 = 0.75 * SURE_RHYTHM;

fn unsure(s: &Sym, c: &Confidence) -> bool {
    let sounds = s.is_note_or_rest();
    c.rhythm < RHYTHM || c.position < POSITION || (sounds && (c.pitch < PITCH || c.lift < LIFT))
}

/// For every strip (in the order of [`strip_order`]) and every bar of it:
/// whether the rhythm disagrees with itself or with the rest of the system.
fn uneven(order: &[(usize, usize)], read: &[Vec<Bar>]) -> Vec<Vec<bool>> {
    (0..read.len())
        .map(|i| {
            let row: Vec<&Vec<Bar>> = (0..read.len())
                .filter(|&j| order[j].0 == order[i].0)
                .map(|j| &read[j])
                .collect();
            let n = read[i].len();
            if row.iter().any(|r| r.len() != n) {
                return vec![true; n]; // A bar line was missed somewhere.
            }
            (0..n)
                .map(|k| {
                    if read[i][k].tacet {
                        return false;
                    }
                    let want: Option<Frac> = read[i][k].length;
                    let mut others = row.iter().map(|r| &r[k]).filter(|b| !b.tacet);
                    want.is_none() || others.any(|b| b.length != want)
                })
                .collect()
        })
        .collect()
}

/// For every symbol of every strip: whether it is in a doubted bar.
pub fn symbols(systems: &[System], readings: &[Reading]) -> Vec<Vec<bool>> {
    let order = strip_order(systems);
    let styles: Vec<_> = repair::styles(systems, &order, readings)
        .into_iter()
        .map(|s| repair::Style { strict: true, ..s })
        .collect();
    let read: Vec<Vec<Bar>> = readings
        .iter()
        .zip(&styles)
        .map(|(r, s)| repair::bars(&r.symbols, *s))
        .collect();
    let uneven = uneven(&order, &read);
    // Even, but not as long as a bar should be: what the repair could not fix.
    let wanted = repair::wanted(&order, &read);
    readings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let syms: Vec<Sym> = r.symbols.iter().map(|s| Sym::parse(s)).collect();
            let mut out = vec![false; syms.len()];
            let (mut head, mut from) = (false, 0);
            for (k, bar) in read[i].iter().enumerate() {
                let uneven = uneven[i][k] || !wanted[i][k].is_empty();
                let all = from..bar.to;
                from = bar.to;
                head |= all
                    .clone()
                    .any(|k| repair::is_head(&syms[k]) && r.sure[k].rhythm < HEAD);
                // On a grand staff each staff is doubted by itself.
                for lower in [false, true] {
                    let mine = |k: &usize| {
                        let p = &syms[*k].position;
                        !(p.starts_with("upper") && lower || p.starts_with("lower") && !lower)
                    };
                    let doubt =
                        head || uneven
                            || all.clone().filter(mine).any(|k| {
                                !repair::is_head(&syms[k]) && unsure(&syms[k], &r.sure[k])
                            });
                    if doubt {
                        all.clone().filter(mine).for_each(|k| out[k] = true);
                    }
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Staff;

    const SURE: Confidence = Confidence {
        rhythm: 0.9,
        pitch: 1.0,
        lift: 1.0,
        position: 1.0,
    };

    fn page(grand: bool, strips: &[&str]) -> (Vec<System>, Vec<Reading>) {
        let staff = Staff {
            grandstaff: grand,
            min_x: 0.,
            max_x: 0.,
            min_y: 0.,
            max_y: 0.,
            grid: vec![],
        };
        let systems = vec![System {
            staffs: vec![staff; strips.len()],
        }];
        let symbol = |t: &str| match t {
            "|" => "barline . . . . .".to_string(),
            "+" => "chord . . . . .".to_string(),
            "key" => "keySignature_1 . . . . .".to_string(),
            "R" => "rest_1 _ _ _ _ upper".to_string(),
            _ => match t.strip_prefix('v') {
                Some(d) => format!("note_{d} C3 _ _ _ lower"),
                None => format!("note_{t} C4 _ _ _ upper"),
            },
        };
        let read = |s: &&str| {
            let symbols: Vec<String> = s.split(' ').map(symbol).collect();
            Reading {
                sure: vec![SURE; symbols.len()],
                symbols,
            }
        };
        (systems, strips.iter().map(read).collect())
    }

    /// The doubted symbols of each strip as `x`, the others as `.`.
    fn marks(p: &(Vec<System>, Vec<Reading>)) -> Vec<String> {
        let show = |v: Vec<bool>| v.iter().map(|d| if *d { 'x' } else { '.' }).collect();
        symbols(&p.0, &p.1).into_iter().map(show).collect()
    }

    #[test]
    fn lib_10_a_sure_reading_that_adds_up_is_not_doubted() {
        assert_eq!(
            marks(&page(false, &["key 2 2 | 1 |", "key 1 | 2 2 |"])),
            [".......", "......."].map(|s| &s[..6])
        );
    }

    #[test]
    fn lib_10_a_bar_of_another_length_than_its_neighbours_is_doubted_in_all_staves() {
        assert_eq!(
            marks(&page(false, &["1 | 2 4 | 1 |", "1 | 1 | 1 |"])),
            ["..xxx..", "..xx.."]
        );
    }

    #[test]
    fn lib_10_a_bar_of_rest_in_another_time_is_not_doubted() {
        assert_eq!(
            marks(&page(false, &["R | 2. | 2. |", "2. | R | 2. |"])),
            ["......", "......"]
        );
    }

    #[test]
    fn lib_10_a_missed_bar_line_puts_the_system_in_doubt() {
        assert_eq!(
            marks(&page(false, &["1 | 1 | 1 |", "1 1 | 1 |"])),
            ["xxxxxx", "xxxxx"]
        );
    }

    #[test]
    fn lib_10_an_unsure_pitch_puts_its_bar_in_doubt_and_an_unsure_rhythm_less_so() {
        let mut p = page(false, &["1 | 1 | 1 |"]);
        p.1[0].sure[2].pitch = 0.97;
        p.1[0].sure[4].rhythm = 0.6;
        assert_eq!(marks(&p), ["..xx.."]);
        p.1[0].sure[4].rhythm = 0.4;
        assert_eq!(marks(&p), ["..xxxx"]);
    }

    #[test]
    fn lib_10_an_unsure_key_puts_the_rest_of_the_line_in_doubt() {
        let mut p = page(false, &["1 | key 1 | 1 |"]);
        p.1[0].sure[2].rhythm = 0.5;
        assert_eq!(marks(&p), ["..xxxxx"]);
    }

    #[test]
    fn lib_10_the_staves_of_a_grand_staff_are_doubted_one_by_one() {
        let mut p = page(true, &["1 + v1 | 1 + v1 |"]);
        p.1[0].sure[2].lift = 0.9;
        // The chord sign and the bar line belong to both.
        assert_eq!(marks(&p), [".xxx...."]);
    }
}
