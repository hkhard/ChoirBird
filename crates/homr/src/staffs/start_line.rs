//! Ours, not homr's: the thin line at the left end that joins all staves of a
//! system. homr only looks for braces and brackets, which are missed on
//! scans with punched holes and on small pictures.
use super::model::Staff;
use crate::Gray;

/// The share (0..1) of the way down from `upper` to `lower` where a thin dark
/// line runs at their left end. 1 for a system printed in one piece, near 0
/// between two systems.
pub fn between(image: &Gray, upper: &Staff, lower: &Staff) -> f64 {
    let unit = (upper.average_unit_size + lower.average_unit_size) / 2.0;
    let left = |s: &Staff, last: bool| {
        let y = &s.grid[0].y;
        (s.min_x, if last { y[y.len() - 1] } else { y[0] })
    };
    let ((xa, ya), (xb, yb)) = (left(upper, true), left(lower, false));
    let rows = (yb - ya - unit) as i64;
    if rows < 3 || (xa - xb).abs() > 4.0 * unit {
        return 0.0;
    }
    let (w, h) = (image.width as i64, image.height as i64);
    let at =
        |x: i64, y: i64| image.get(x.clamp(0, w - 1) as usize, y.clamp(0, h - 1) as usize) as i32;
    let reach = (1.5 * unit) as i64;
    let side = (0.6 * unit).max(4.0) as i64;
    // The line can lean a little on a photo, so try some slants.
    let mut best = 0;
    for lean in -2..=2 {
        for off in -reach..=reach {
            let hits = (0..rows)
                .filter(|&k| {
                    let t = k as f64 / rows as f64;
                    let x =
                        (xa + (xb - xa) * t) as i64 + off + (lean as f64 * (t - 0.5) * 2.0) as i64;
                    let y = (ya + unit / 2.0) as i64 + k;
                    let ink = at(x - 1, y).min(at(x, y)).min(at(x + 1, y));
                    // Lighter paper on both sides: a line, not a shadow.
                    at(x - side, y) - ink > 40 && at(x + side, y) - ink > 40
                })
                .count();
            best = best.max(hits);
        }
    }
    best as f64 / rows as f64
}
