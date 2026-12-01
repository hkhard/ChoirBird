//! Hairpins (crescendo and diminuendo wedges) erased before the transformer.
//! This stage is ours, not homr's (LIB-10).
//!
//! homr's transformer has no token for a hairpin, only for slurs. A wedge
//! above or below a staff lies inside the strip the transformer reads, and
//! it can come out as a `slurStart` .. `slurStop` pair. On Olaf Trygvason
//! (ties but no slurs) homr read 6 slurs, all at hairpins; with this stage
//! 4 remain (wedges that touch a stem, a dynamic or the staff are kept).
//!
//! A hairpin is drawn from two straight thin lines that meet at one end. A
//! slur is one curved arc. So: find connected ink outside the staff lines
//! that is long, thin and nearly horizontal, whose top edge and bottom edge
//! are both straight, and paint it with the paper colour. Arcs, note heads,
//! stems, beams and anything touching the staff stay.

use crate::{Gray, System};

/// A wedge found (and erased) on the page, in preprocessed-image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hairpin {
    pub kind: WedgeKind,
    pub x0: usize,
    pub x1: usize,
    pub y0: usize,
    pub y1: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WedgeKind {
    Crescendo,
    Diminuendo,
    /// One straight line (an open hairpin arm, or a line extender).
    Line,
}

/// Distance between staff lines: the median gap over all staffs.
pub fn unit_size(systems: &[System]) -> Option<f64> {
    let mut gaps: Vec<f64> = systems
        .iter()
        .flat_map(|s| &s.staffs)
        .flat_map(|st| &st.grid)
        .flat_map(|p| p.y.windows(2).take(4).map(|w| w[1] - w[0]))
        .filter(|g| *g > 0.0)
        .collect();
    if gaps.is_empty() {
        return None;
    }
    gaps.sort_by(|a, b| a.total_cmp(b));
    Some(gaps[gaps.len() / 2])
}

/// Otsu's threshold: pixels `<= t` are ink.
fn otsu(img: &Gray) -> u8 {
    let mut hist = [0u64; 256];
    for &g in &img.data {
        hist[g as usize] += 1;
    }
    let total = img.data.len() as f64;
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let (mut w0, mut sum0, mut best, mut t) = (0.0, 0.0, -1.0, 127u8);
    for (i, &c) in hist.iter().enumerate() {
        w0 += c as f64;
        sum0 += i as f64 * c as f64;
        let w1 = total - w0;
        if w0 == 0.0 || w1 == 0.0 {
            continue;
        }
        let d = sum0 / w0 - (sum - sum0) / w1;
        let between = w0 * w1 * d * d;
        if between > best {
            best = between;
            t = i as u8;
        }
    }
    t
}

/// Least-squares fit `y = a x^2 + b x + c`; returns the arc height
/// `|a| (w/2)^2` over the span (0 for a straight line) and the slope `b + 2a
/// x_mid` at the middle.
fn bend_and_slope(pts: &[(f64, f64)]) -> (f64, f64) {
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    // Centre x for a well-conditioned fit.
    let (mut s1, mut s2, mut s3, mut s4) = (0.0, 0.0, 0.0, 0.0);
    let (mut sy, mut sxy, mut sx2y) = (0.0, 0.0, 0.0);
    for &(x, y) in pts {
        let x = x - mx;
        s1 += x;
        s2 += x * x;
        s3 += x * x * x;
        s4 += x * x * x * x;
        sy += y;
        sxy += x * y;
        sx2y += x * x * y;
    }
    // Normal equations [[s4 s3 s2][s3 s2 s1][s2 s1 n]] [a b c] = [sx2y sxy sy].
    let m = [[s4, s3, s2], [s3, s2, s1], [s2, s1, n]];
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    if d.abs() < 1e-9 {
        return (0.0, 0.0);
    }
    let col = |k: usize| {
        let mut mm = m;
        let r = [sx2y, sxy, sy];
        for i in 0..3 {
            mm[i][k] = r[i];
        }
        det(mm) / d
    };
    let (a, b) = (col(0), col(1));
    let span = pts.iter().map(|p| p.0).fold(f64::MIN, f64::max)
        - pts.iter().map(|p| p.0).fold(f64::MAX, f64::min);
    (a.abs() * (span / 2.0).powi(2), b)
}

/// Erase hairpins from `image` (in place) and return them.
pub fn erase(image: &mut Gray, systems: &[System]) -> Vec<Hairpin> {
    let Some(u) = unit_size(systems) else {
        return Vec::new();
    };
    let (w, h) = (image.width, image.height);
    let t = otsu(image);
    let ink: Vec<bool> = image.data.iter().map(|&g| g <= t).collect();
    let paper = {
        let (s, c) = image
            .data
            .iter()
            .filter(|&&g| g > t)
            .fold((0u64, 0u64), |(s, c), &g| (s + g as u64, c + 1));
        s.checked_div(c).map_or(255, |v| v as u8)
    };
    // Staff bands: ink there belongs to the staff, never erased.
    let bands: Vec<(f64, f64, f64, f64)> = systems
        .iter()
        .flat_map(|s| &s.staffs)
        .map(|st| (st.min_x, st.max_x, st.min_y - 0.3 * u, st.max_y + 0.3 * u))
        .collect();

    let mut label = vec![0u32; w * h];
    let mut found = Vec::new();
    let mut stack = Vec::new();
    let mut next = 0u32;
    for start in 0..w * h {
        if !ink[start] || label[start] != 0 {
            continue;
        }
        next += 1;
        let mut pix = Vec::new();
        label[start] = next;
        stack.push(start);
        while let Some(i) = stack.pop() {
            pix.push(i);
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if ink[j] && label[j] == 0 {
                        label[j] = next;
                        stack.push(j);
                    }
                }
            }
        }
        if let Some(hp) = classify(&pix, w, &label, next, u, &bands) {
            for &i in &pix {
                // The pixel and its anti-aliased rim.
                let (x, y) = (i % w, i / w);
                for yy in y.saturating_sub(1)..(y + 2).min(h) {
                    for xx in x.saturating_sub(1)..(x + 2).min(w) {
                        let j = yy * w + xx;
                        if label[j] == next || !ink[j] {
                            image.data[j] = paper;
                        }
                    }
                }
            }
            found.push(hp);
        }
    }
    found
}

fn classify(
    pix: &[usize],
    w: usize,
    label: &[u32],
    me: u32,
    u: f64,
    bands: &[(f64, f64, f64, f64)],
) -> Option<Hairpin> {
    let xs = pix.iter().map(|i| i % w);
    let ys = pix.iter().map(|i| i / w);
    let (x0, x1) = (xs.clone().min()?, xs.max()?);
    let (y0, y1) = (ys.clone().min()?, ys.max()?);
    let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
    // Long, low and thin (a wedge opens about one staff space).
    if bw < 3.0 * u || bh > 2.0 * u || (pix.len() as f64) > bw * 0.5 * u * 2.0 {
        return None;
    }
    let touches_staff = bands.iter().any(|&(bx0, bx1, by0, by1)| {
        (x1 as f64) >= bx0 && (x0 as f64) <= bx1 && (y1 as f64) >= by0 && (y0 as f64) <= by1
    });
    if touches_staff {
        return None;
    }
    // Per column: at most two short runs; record the top and bottom edge
    // and the gap between the runs.
    let max_run = (0.5 * u).max(3.0);
    let (mut top, mut bot, mut gaps) = (Vec::new(), Vec::new(), Vec::new());
    for x in x0..=x1 {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for y in y0..=y1 {
            if label[y * w + x] == me {
                match runs.last_mut() {
                    Some(r) if r.1 + 1 == y => r.1 = y,
                    _ => runs.push((y, y)),
                }
            }
        }
        if runs.len() > 2 || runs.iter().any(|r| (r.1 - r.0 + 1) as f64 > max_run) {
            return None;
        }
        if let (Some(f), Some(l)) = (runs.first(), runs.last()) {
            top.push((x as f64, f.0 as f64));
            bot.push((x as f64, l.1 as f64));
            gaps.push(if runs.len() == 2 {
                (l.0 - f.1) as f64
            } else {
                0.0
            });
        }
    }
    let (bend_t, slope_t) = bend_and_slope(&top);
    let (bend_b, slope_b) = bend_and_slope(&bot);
    // A slur's arc rises at least ~0.4 staff space; a ruled line not at all.
    let straight = 0.15 * u;
    if bend_t > straight || bend_b > straight || slope_t.abs() > 0.35 || slope_b.abs() > 0.35 {
        return None;
    }
    let n = gaps.len();
    let k = (n / 6).max(1);
    let left = gaps[..k].iter().sum::<f64>() / k as f64;
    let right = gaps[n - k..].iter().sum::<f64>() / k as f64;
    let kind = if right > left + 0.3 * u {
        WedgeKind::Crescendo
    } else if left > right + 0.3 * u {
        WedgeKind::Diminuendo
    } else {
        WedgeKind::Line
    };
    Some(Hairpin {
        kind,
        x0,
        x1,
        y0,
        y1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Staff, StaffPoint};

    const U: f64 = 20.0;

    /// A white page with one 5-line staff at y 200..280 (unit 20 px).
    fn page() -> (Gray, Vec<System>) {
        let mut g = Gray::new(800, 500);
        g.data.fill(250);
        for l in 0..5 {
            for x in 50..750 {
                for t in 0..2 {
                    g.set(x, 200 + l * 20 + t, 10);
                }
            }
        }
        let grid = (50..750)
            .step_by(50)
            .map(|x| StaffPoint {
                x: x as f64,
                y: (0..5).map(|l| 200.0 + l as f64 * U).collect(),
                angle: 0.0,
            })
            .collect();
        let staff = Staff {
            grandstaff: false,
            min_x: 50.0,
            max_x: 750.0,
            min_y: 200.0,
            max_y: 281.0,
            grid,
        };
        (
            g,
            vec![System {
                staffs: vec![staff],
            }],
        )
    }

    fn line(g: &mut Gray, (ax, ay): (f64, f64), (bx, by): (f64, f64), thick: f64) {
        let steps = ((bx - ax).abs().max((by - ay).abs()) * 2.0) as usize;
        for s in 0..=steps {
            let f = s as f64 / steps as f64;
            let (x, y) = (ax + (bx - ax) * f, ay + (by - ay) * f);
            for d in 0..thick.ceil() as usize {
                g.set(x as usize, y as usize + d, 10);
            }
        }
    }

    /// A slur: a parabola arc rising `rise` px over its span.
    fn arc(g: &mut Gray, x0: f64, x1: f64, y: f64, rise: f64) {
        let mut x = x0;
        while x <= x1 {
            let f = (x - x0) / (x1 - x0);
            let yy = y - 4.0 * rise * f * (1.0 - f);
            // Thicker in the middle, like engraved slurs.
            let th = 2.0 + 3.0 * (1.0 - (2.0 * f - 1.0).powi(2));
            for d in 0..th as usize {
                g.set(x as usize, yy as usize + d, 10);
            }
            x += 0.5;
        }
    }

    fn ink_in(g: &Gray, x0: usize, x1: usize, y0: usize, y1: usize) -> usize {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| g.get(x, y) < 128)
            .count()
    }

    #[test]
    fn lib_10_hairpins_are_not_read_as_slurs() {
        let (mut g, systems) = page();
        // Crescendo below the staff: two lines opening to the right.
        line(&mut g, (100.0, 330.0), (350.0, 320.0), 2.0);
        line(&mut g, (100.0, 330.0), (350.0, 340.0), 2.0);
        // Diminuendo above the staff.
        line(&mut g, (400.0, 140.0), (650.0, 150.0), 2.0);
        line(&mut g, (400.0, 160.0), (650.0, 150.0), 2.0);
        // A slur below the staff and a flat, long one above it.
        arc(&mut g, 420.0, 700.0, 350.0, -16.0);
        arc(&mut g, 80.0, 360.0, 170.0, 10.0);
        let found = erase(&mut g, &systems);
        let kinds: Vec<_> = found.iter().map(|h| h.kind).collect();
        assert_eq!(kinds, vec![WedgeKind::Diminuendo, WedgeKind::Crescendo]);
        assert_eq!(ink_in(&g, 95, 360, 310, 350), 0, "crescendo erased");
        assert_eq!(ink_in(&g, 395, 660, 135, 165), 0, "diminuendo erased");
        assert!(ink_in(&g, 420, 700, 345, 375) > 500, "slur kept");
        assert!(ink_in(&g, 80, 360, 155, 180) > 500, "flat slur kept");
        assert!(ink_in(&g, 50, 750, 198, 284) >= 5 * 2 * 690, "staff kept");
    }

    #[test]
    fn lib_10_ink_touching_the_staff_and_short_marks_stay() {
        let (mut g, systems) = page();
        // A wedge that touches the bottom staff line stays (cannot tell it
        // from the staff), and so does a short accent-like mark.
        line(&mut g, (100.0, 282.0), (350.0, 290.0), 2.0);
        line(&mut g, (100.0, 282.0), (350.0, 300.0), 2.0);
        line(&mut g, (500.0, 330.0), (530.0, 335.0), 2.0);
        let before = g.clone();
        assert!(erase(&mut g, &systems).is_empty());
        assert_eq!(g, before);
    }

    #[test]
    fn lib_10_wedge_kinds_and_unit_size() {
        let (mut g, systems) = page();
        assert_eq!(unit_size(&systems), Some(U));
        assert_eq!(unit_size(&[]), None);
        assert!(erase(&mut g.clone(), &[]).is_empty());
        line(&mut g, (100.0, 400.0), (400.0, 405.0), 2.0);
        let found = erase(&mut g, &systems);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, WedgeKind::Line);
    }
}
