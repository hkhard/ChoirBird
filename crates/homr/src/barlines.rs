//! LIB-15: where the bars of each system sit on the page, so the play
//! cursor can walk bar by bar on a PDF read by homr.
use crate::{Gray, System};

/// One system on the page, as fractions of the input page (0..1).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SystemLayout {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    /// x of each barline found, page fraction, sorted.
    pub barlines: Vec<f64>,
}

/// The extent of a system: (left, right, top, bottom) over its staffs, in
/// preprocessed pixels, unclamped. `None` when the system has no staffs.
pub(crate) fn extent(sys: &System) -> Option<(f64, f64, f64, f64)> {
    let first = sys.staffs.first()?;
    let (mut left, mut right) = (first.min_x, first.max_x);
    let (mut top, mut bot) = (first.min_y, first.max_y);
    for st in &sys.staffs {
        left = left.min(st.min_x);
        right = right.max(st.max_x);
        top = top.min(st.min_y);
        bot = bot.max(st.max_y);
    }
    Some((left, right, top, bot))
}

/// A coordinate as an index into a row or column of `max + 1` entries.
fn index(v: f64, max: usize) -> usize {
    (v.max(0.0) as usize).min(max)
}

/// x (preprocessed pixels) of barlines in `sys`, sorted.
pub fn find(image: &Gray, sys: &System) -> Vec<f64> {
    let Some((left, right, _, _)) = extent(sys) else {
        return vec![];
    };
    if image.width == 0 || image.height == 0 {
        return vec![];
    }
    // Row span of each 5-line staff (a grand staff gives two): the gap between
    // staves may be blank on scans.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for st in &sys.staffs {
        let five_line = !st.grid.is_empty() && st.grid.iter().all(|p| p.y.len() >= 5);
        if !five_line {
            spans.push((
                index(st.min_y.floor(), image.height - 1),
                index(st.max_y.ceil(), image.height - 1),
            ));
            continue;
        }
        let groups = st.grid[0].y.len() / 5;
        for g in 0..groups {
            let top = st
                .grid
                .iter()
                .filter(|p| p.y.len() >= g * 5 + 5)
                .map(|p| p.y[g * 5])
                .fold(f64::INFINITY, f64::min);
            let bot = st
                .grid
                .iter()
                .filter(|p| p.y.len() >= g * 5 + 5)
                .map(|p| p.y[g * 5 + 4])
                .fold(f64::NEG_INFINITY, f64::max);
            spans.push((
                index(top.floor(), image.height - 1),
                index(bot.ceil(), image.height - 1),
            ));
        }
    }
    let left = index(left.floor(), image.width - 1);
    let right = index(right.ceil(), image.width - 1);

    // Line spacing of the first staff.
    let u = match sys.staffs[0].grid.first() {
        Some(p) if p.y.len() >= 2 => (p.y[p.y.len() - 1] - p.y[0]) / (p.y.len() - 1) as f64,
        _ => 10.0,
    };
    let u = if u < 1.0 { 10.0 } else { u };

    // Columns where nearly every row of every staff is ink (barlines; stems are
    // shorter than a staff, and the gap between staves may be blank).
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for x in left..=right {
        let full = spans.iter().all(|&(a, b)| {
            let dark = (a..=b).filter(|&y| image.get(x, y) < 128).count();
            dark as f64 >= 0.75 * (b - a + 1) as f64
        });
        match (full, start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                runs.push((s, x - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        runs.push((s, right));
    }

    // Thick barlines are runs of adjacent columns: merge nearby runs.
    let gap = (1.5 * u).ceil() as usize;
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in runs {
        if let Some(prev) = merged.last_mut().filter(|p| s - p.1 <= gap) {
            prev.1 = e;
        } else {
            merged.push((s, e));
        }
    }

    merged
        .iter()
        .filter(|(s, e)| ((e - s + 1) as f64) <= 2.0 * u)
        .map(|(s, e)| (s + e) as f64 / 2.0)
        // Drop the system's start line and strokes of the clef, key and time signature: no barline is that close to the start of a line.
        .filter(|c| *c >= left as f64 + 4.0 * u)
        .collect()
}

/// Bar boxes of one system with `n` measures, in preprocessed pixels:
/// (x_start, x_end) per bar and whether they came from real barlines.
pub fn bars(left: f64, right: f64, barlines: &[f64], n: usize) -> (Vec<(f64, f64)>, bool) {
    if n == 0 {
        return (vec![], false);
    }
    if barlines.len() == n {
        let starts = std::iter::once(left).chain(barlines[..n - 1].iter().copied());
        let zipped: Vec<(f64, f64)> = starts.zip(barlines.iter().copied()).collect();
        return (zipped, true);
    }
    let w = (right - left) / n as f64;
    let boxes = (0..n)
        .map(|i| (left + i as f64 * w, left + (i + 1) as f64 * w))
        .collect();
    (boxes, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Staff, StaffPoint};

    /// A white 400x120 page with one 5-line staff from x 20 to 380, y 30..70.
    fn page() -> (Gray, System) {
        let mut g = Gray::new(400, 120);
        g.data.fill(250);
        for y in [30, 40, 50, 60, 70] {
            for x in 20..=380 {
                g.set(x, y, 10);
            }
        }
        let grid = (20..=380)
            .step_by(40)
            .map(|x| StaffPoint {
                x: x as f64,
                y: vec![30.0, 40.0, 50.0, 60.0, 70.0],
                angle: 0.0,
            })
            .collect();
        let staff = Staff {
            grandstaff: false,
            min_x: 20.0,
            max_x: 380.0,
            min_y: 30.0,
            max_y: 70.0,
            grid,
        };
        (
            g,
            System {
                staffs: vec![staff],
            },
        )
    }

    fn vline(g: &mut Gray, x0: usize, x1: usize, y0: usize, y1: usize) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                g.set(x, y, 10);
            }
        }
    }

    #[test]
    fn lib_15_barlines_found_and_stems_ignored() {
        let (mut g, sys) = page();
        vline(&mut g, 120, 121, 30, 70);
        vline(&mut g, 220, 221, 30, 70);
        vline(&mut g, 379, 380, 30, 70);
        vline(&mut g, 60, 60, 40, 60); // stem
        vline(&mut g, 20, 21, 30, 70); // system start
        let found = find(&g, &sys);
        assert_eq!(found.len(), 3, "found {found:?}");
        for (got, want) in found.iter().zip([120.5, 220.5, 379.5]) {
            assert!((got - want).abs() <= 1.0, "{got} not near {want}");
        }
    }

    #[test]
    fn lib_15_time_signature_stroke_is_not_a_barline() {
        let (mut g, sys) = page();
        vline(&mut g, 45, 46, 30, 70); // time signature stroke, inside the first 4u
        vline(&mut g, 200, 201, 30, 70);
        vline(&mut g, 379, 380, 30, 70);
        let found = find(&g, &sys);
        assert_eq!(found.len(), 2, "found {found:?}");
        for (got, want) in found.iter().zip([200.5, 379.5]) {
            assert!((got - want).abs() <= 1.0, "{got} not near {want}");
        }
    }

    #[test]
    fn lib_15_barlines_of_separate_staves_found() {
        let mut g = Gray::new(400, 200);
        g.data.fill(250);
        let ys_a = [30, 40, 50, 60, 70];
        let ys_b = [110, 120, 130, 140, 150];
        for y in ys_a.iter().chain(ys_b.iter()) {
            vline(&mut g, 20, 380, *y, *y);
        }
        vline(&mut g, 150, 151, 30, 70);
        vline(&mut g, 379, 380, 30, 70);
        vline(&mut g, 150, 151, 110, 150);
        vline(&mut g, 379, 380, 110, 150);
        vline(&mut g, 90, 90, 40, 60); // stem
        let grid_for = |ys: [f64; 5]| {
            (20..=380)
                .step_by(40)
                .map(|x| StaffPoint {
                    x: x as f64,
                    y: ys.to_vec(),
                    angle: 0.0,
                })
                .collect::<Vec<_>>()
        };
        let staff = |min_y: f64, max_y: f64, grid| Staff {
            grandstaff: false,
            min_x: 20.0,
            max_x: 380.0,
            min_y,
            max_y,
            grid,
        };
        let sys = System {
            staffs: vec![
                staff(30.0, 70.0, grid_for([30.0, 40.0, 50.0, 60.0, 70.0])),
                staff(110.0, 150.0, grid_for([110.0, 120.0, 130.0, 140.0, 150.0])),
            ],
        };
        let found = find(&g, &sys);
        assert_eq!(found.len(), 2, "found {found:?}");
        for (got, want) in found.iter().zip([150.5, 379.5]) {
            assert!((got - want).abs() <= 1.0, "{got} not near {want}");
        }
    }

    #[test]
    fn lib_15_grand_staff_gap_is_not_required() {
        let mut g = Gray::new(400, 200);
        g.data.fill(250);
        let ys = [
            30.0, 40.0, 50.0, 60.0, 70.0, 110.0, 120.0, 130.0, 140.0, 150.0,
        ];
        for y in ys {
            vline(&mut g, 20, 380, y as usize, y as usize);
        }
        vline(&mut g, 150, 151, 30, 70);
        vline(&mut g, 379, 380, 30, 70);
        vline(&mut g, 150, 151, 110, 150);
        vline(&mut g, 379, 380, 110, 150);
        let grid = (20..=380)
            .step_by(40)
            .map(|x| StaffPoint {
                x: x as f64,
                y: ys.to_vec(),
                angle: 0.0,
            })
            .collect();
        let sys = System {
            staffs: vec![Staff {
                grandstaff: true,
                min_x: 20.0,
                max_x: 380.0,
                min_y: 30.0,
                max_y: 150.0,
                grid,
            }],
        };
        let found = find(&g, &sys);
        assert_eq!(found.len(), 2, "found {found:?}");
        for (got, want) in found.iter().zip([150.5, 379.5]) {
            assert!((got - want).abs() <= 1.0, "{got} not near {want}");
        }
    }

    #[test]
    fn lib_15_thick_final_barline_is_one() {
        let (mut g, sys) = page();
        vline(&mut g, 370, 371, 30, 70);
        vline(&mut g, 375, 379, 30, 70);
        let found = find(&g, &sys);
        assert_eq!(found.len(), 1, "found {found:?}");
        assert!((found[0] - 374.5).abs() <= 2.0, "{found:?}");
    }

    #[test]
    fn lib_15_bars_exact_when_counts_match() {
        assert_eq!(
            bars(20.0, 380.0, &[120.0, 220.0, 380.0], 3),
            (vec![(20.0, 120.0), (120.0, 220.0), (220.0, 380.0)], true)
        );
    }

    #[test]
    fn lib_15_bars_estimated_on_mismatch() {
        assert_eq!(
            bars(0.0, 400.0, &[100.0], 4),
            (
                vec![(0.0, 100.0), (100.0, 200.0), (200.0, 300.0), (300.0, 400.0)],
                false
            )
        );
    }
}
