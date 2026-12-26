//! homr `brace_dot_detection`, `MultiStaff` (grand staffs) and
//! `system_repair`, ported from homr 0.7.1 (AGPL-3.0, Copyright the homr
//! contributors). homr compares staffs by identity, so staffs live in an
//! arena and systems hold indices into it.
use super::model::{np_median, py_round, Staff};
use crate::boxes::{self, geom, AngledBox};
use crate::Gray;
use std::collections::{HashMap, HashSet};

const LINES: usize = 5;

/// The staffs of a page; merges add new staffs at the end.
pub struct Arena(pub Vec<Staff>);

impl Arena {
    fn merge(&mut self, a: usize, b: usize) -> usize {
        let m = self.0[a].merge(&self.0[b]);
        self.0.push(m);
        self.0.len() - 1
    }
    fn push(&mut self, s: Staff) -> usize {
        self.0.push(s);
        self.0.len() - 1
    }
    fn g(&self, i: usize) -> bool {
        self.0[i].is_grandstaff
    }
}

/// A homr `MultiStaff`: staff indices sorted by min_y, and its connections.
#[derive(Debug, Clone)]
pub struct Row {
    pub staffs: Vec<usize>,
    pub connections: Vec<AngledBox>,
}

impl Row {
    fn new(ar: &Arena, mut staffs: Vec<usize>, connections: Vec<AngledBox>) -> Row {
        staffs.sort_by(|&a, &b| ar.0[a].min_y.partial_cmp(&ar.0[b].min_y).unwrap());
        Row {
            staffs,
            connections,
        }
    }
    fn merge(&self, ar: &Arena, o: &Row) -> Row {
        let mut st: Vec<usize> = Vec::new();
        for &s in self.staffs.iter().chain(&o.staffs) {
            if !st.contains(&s) {
                st.push(s);
            }
        }
        let mut cn: Vec<AngledBox> = Vec::new();
        for c in self.connections.iter().chain(&o.connections) {
            if !cn.contains(c) {
                cn.push(c.clone());
            }
        }
        Row::new(ar, st, cn)
    }
}

// ---------------------------------------------------------------- braces

/// homr `prepare_brace_dot_image`.
pub fn prepare_brace_dot_image(symbols: &Gray, staff: &Gray) -> Gray {
    let mut d = symbols.clone();
    for (o, &s) in d.data.iter_mut().zip(&staff.data) {
        *o = o.saturating_sub(s);
    }
    let e = boxes::morph::erode(&d, &boxes::morph::ellipse(1, 5));
    boxes::morph::dilate(&e, &boxes::morph::ellipse(5, 35))
}

fn trim_to_core_span(s: &AngledBox) -> AngledBox {
    let (x, y, w, h) = geom::bounding_rect(&s.contours);
    if h <= 0 || w <= 0 {
        return s.clone();
    }
    let mut mask = Gray::new(w as usize, h as usize);
    let shifted: Vec<_> = s.contours.iter().map(|p| (p.0 - x, p.1 - y)).collect();
    geom::fill_poly(&mut mask, &[shifted], 255);
    let rows: Vec<usize> = (0..h as usize)
        .map(|r| {
            mask.data[r * w as usize..(r + 1) * w as usize]
                .iter()
                .filter(|&&v| v > 0)
                .count()
        })
        .collect();
    let max_w = *rows.iter().max().unwrap();
    if max_w == 0 {
        return s.clone();
    }
    let core: Vec<usize> = (0..rows.len())
        .filter(|&r| rows[r] as f64 >= max_w as f64 * 0.5)
        .collect();
    if core.is_empty() {
        return s.clone();
    }
    let cmin = y as i64 + core[0] as i64;
    let cmax = y as i64 + *core.last().unwrap() as i64 + 1;
    let ch = cmax - cmin;
    if ch <= 0 {
        return s.clone();
    }
    let r = geom::RotRect {
        cx: s.rect.cx,
        cy: (cmin + cmax) as f64 / 2.0,
        w: s.rect.w,
        h: ch as f64,
        angle: s.rect.angle,
    };
    AngledBox::rotated(r, s.contours.clone(), s.debug_id)
}

fn filter_tall(brace: Vec<AngledBox>, ar: &Arena, staffs: &[usize]) -> Vec<AngledBox> {
    let rough = ar.0[staffs[0]].average_unit_size;
    brace
        .into_iter()
        .filter(|s| s.rect.h > 2.0 * rough && s.rect.w < 3.0 * rough && s.rect.w >= 5.0)
        .filter(|s| {
            let mut best = staffs[0];
            let mut bd = f64::INFINITY;
            for &st in staffs {
                let d = ar.0[st].y_distance_to(s.center());
                if d < bd {
                    bd = d;
                    best = st;
                }
            }
            s.rect.h > 4.0 * ar.0[best].average_unit_size
        })
        .collect()
}

/// homr `_get_connections_between_staffs` (bar line and clef connections are
/// always empty: homr only adds notes to staffs).
fn connections(ar: &Arena, s1: usize, s2: usize, brace: &[AngledBox]) -> Vec<AngledBox> {
    let (a, b) = (&ar.0[s1], &ar.0[s2]);
    let tol = py_round(a.average_unit_size * 2.0);
    brace
        .iter()
        .filter(|s| {
            let th = s.make_box_thicker(tol);
            match (a.get_at(s.rect.cx), b.get_at(s.rect.cx)) {
                (Some(p1), Some(p2)) => {
                    th.is_overlapping(&p1.to_bounding_box())
                        && th.is_overlapping(&p2.to_bounding_box())
                }
                _ => false,
            }
        })
        .cloned()
        .collect()
}

fn score_pair(
    ar: &Arena,
    sym: &AngledBox,
    up: usize,
    lo: usize,
    above: Option<usize>,
    below: Option<usize>,
) -> f64 {
    let (u, l) = (&ar.0[up], &ar.0[lo]);
    let unit = np_median(&[u.average_unit_size, l.average_unit_size]);
    let xthr = 5.0 * unit;
    let ythr = 0.5 * sym.rect.h;
    let smin = sym.rect.cy - sym.rect.h / 2.0;
    let smax = sym.rect.cy + sym.rect.h / 2.0;
    if let Some(a) = above {
        if smin < (ar.0[a].max_y + u.min_y) / 2.0 {
            return 0.0;
        }
    }
    if let Some(b) = below {
        if smax > (l.max_y + ar.0[b].min_y) / 2.0 {
            return 0.0;
        }
    }
    let sx = sym.rect.cx;
    let xd = (u.min_x - sx).abs().min((l.min_x - sx).abs());
    let yo = smax.min(l.max_y) - smin.max(u.min_y);
    if !(xd < xthr && yo > ythr && yo > xd) {
        return 0.0;
    }
    let union = smax.max(l.max_y) - smin.min(u.min_y);
    let iou = if union > 0.0 { yo / union } else { 0.0 };
    iou - xd / xthr
}

fn create_grandstaffs(ar: &mut Arena, row: Row, brace: &[AngledBox]) -> Row {
    let n = row.staffs.len();
    if n < 2 || brace.is_empty() {
        return row;
    }
    let mut pairs: Vec<(usize, f64)> = Vec::new();
    for i in 0..n - 1 {
        let above = if i > 0 { Some(row.staffs[i - 1]) } else { None };
        let below = row.staffs.get(i + 2).copied();
        let best = brace
            .iter()
            .map(|s| score_pair(ar, s, row.staffs[i], row.staffs[i + 1], above, below))
            .fold(f64::NEG_INFINITY, f64::max);
        if best > 0.0 {
            pairs.push((i, best));
        }
    }
    // sorted(..., reverse=True) is stable: equal scores keep their order
    let mut sorted = pairs.clone();
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let mut used: HashSet<usize> = HashSet::new();
    let mut sel: Vec<usize> = Vec::new();
    for (i, _) in sorted {
        if used.contains(&i) || used.contains(&(i + 1)) {
            continue;
        }
        sel.push(i);
        used.insert(i);
        used.insert(i + 1);
    }
    if sel.is_empty() {
        return row;
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if sel.iter().any(|&p| p == i || p + 1 == i) {
            out.push(ar.merge(row.staffs[i], row.staffs[i + 1]));
            i += 2;
            continue;
        }
        out.push(row.staffs[i]);
        i += 1;
    }
    Row::new(ar, out, row.connections)
}

/// homr `find_braces_brackets_and_grand_staff_lines`.
pub fn find_braces(ar: &mut Arena, staffs: &[usize], brace: Vec<AngledBox>) -> Vec<Row> {
    let brace: Vec<AngledBox> = brace.iter().map(trim_to_core_span).collect();
    let brace = filter_tall(brace, ar, staffs);
    let mut result: Vec<Row> = Vec::new();
    for (i, &s) in staffs.iter().enumerate() {
        let mut nb = Vec::new();
        if i > 0 {
            nb.push(staffs[i - 1]);
        }
        if i + 1 < staffs.len() {
            nb.push(staffs[i + 1]);
        }
        let mut any = false;
        for n in nb {
            let c = connections(ar, s, n, &brace);
            if !c.is_empty() {
                result.push(Row::new(ar, vec![s, n], c));
                any = true;
            }
        }
        if !any {
            result.push(Row::new(ar, vec![s], Vec::new()));
        }
    }
    // _merge_multi_staff_if_they_share_a_staff
    let mut merged: Vec<Row> = Vec::new();
    for r in result {
        let pos = merged
            .iter()
            .position(|e| e.staffs.iter().any(|s| r.staffs.contains(s)));
        match pos {
            Some(p) => {
                let e = merged.remove(p);
                let m = e.merge(ar, &r);
                merged.push(m);
            }
            None => merged.push(r),
        }
    }
    merged
        .into_iter()
        .map(|r| create_grandstaffs(ar, r, &brace))
        .collect()
}

// ---------------------------------------------------------------- repair

type Layout = Vec<bool>;

fn layout(ar: &Arena, r: &Row) -> Layout {
    r.staffs.iter().map(|&s| ar.g(s)).collect()
}

fn flatten(rows: &[Row]) -> Vec<usize> {
    rows.iter().flat_map(|r| r.staffs.iter().copied()).collect()
}

fn is_uniform(ar: &Arena, rows: &[Row]) -> bool {
    let set: HashSet<Layout> = rows.iter().map(|r| layout(ar, r)).collect();
    set.len() == 1
}

/// An insertion-ordered counter, like Python's `Counter`.
#[derive(Default, Clone)]
struct Counter {
    keys: Vec<Layout>,
    n: HashMap<Layout, usize>,
}

impl Counter {
    fn add(&mut self, k: Layout) {
        if !self.n.contains_key(&k) {
            self.keys.push(k.clone());
        }
        *self.n.entry(k).or_insert(0) += 1;
    }
    fn get(&self, k: &Layout) -> usize {
        self.n.get(k).copied().unwrap_or(0)
    }
    fn most_common(&self) -> Option<Layout> {
        let max = self.keys.iter().map(|k| self.n[k]).max()?;
        let top: Vec<&Layout> = self.keys.iter().filter(|k| self.n[*k] == max).collect();
        if top.len() > 1 {
            None
        } else {
            Some(top[0].clone())
        }
    }
}

fn vertical_gap(ar: &Arena, up: usize, lo: usize) -> Option<f64> {
    let mut pts: HashMap<i64, &super::model::Point> = HashMap::new();
    for p in &ar.0[up].grid {
        pts.insert(py_round(p.x) as i64, p);
    }
    let gaps: Vec<f64> = ar.0[lo]
        .grid
        .iter()
        .filter_map(|p| {
            pts.get(&(py_round(p.x) as i64))
                .map(|u| p.y[0] - u.y[u.y.len() - 1])
        })
        .collect();
    if gaps.is_empty() {
        None
    } else {
        Some(np_median(&gaps))
    }
}

fn possible_grandstaffs(
    ar: &Arena,
    rows: &[Row],
    strict: bool,
    guess_lone: bool,
) -> HashSet<(usize, usize)> {
    let flat = flatten(rows);
    let mut system_of: HashMap<usize, usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        for &s in &r.staffs {
            system_of.insert(s, i);
        }
    }
    let mut gg = Vec::new();
    for &s in &flat {
        if ar.g(s) {
            for p in &ar.0[s].grid {
                if p.y.len() == 2 * LINES {
                    gg.push(
                        (p.y[LINES] - p.y[LINES - 1]) * (LINES - 1) as f64
                            / (p.y[LINES - 1] - p.y[0]),
                    );
                }
            }
        }
    }
    let max_gap = if gg.is_empty() {
        f64::INFINITY
    } else {
        1.5 * np_median(&gg)
    };
    let pairs: Vec<(usize, usize)> = flat.windows(2).map(|w| (w[0], w[1])).collect();
    let measured: Vec<Option<f64>> = pairs.iter().map(|&(u, l)| vertical_gap(ar, u, l)).collect();
    let gaps: Vec<f64> = measured
        .iter()
        .zip(&pairs)
        .map(|(g, &(u, l))| g.unwrap_or(ar.0[l].min_y - ar.0[u].max_y))
        .collect();
    let mut result = HashSet::new();
    for (i, &(u, l)) in pairs.iter().enumerate() {
        let unit = ar.0[u].average_unit_size.min(ar.0[l].average_unit_size);
        let gap = match measured[i] {
            Some(g) if !(ar.g(u) || ar.g(l)) && g <= max_gap * unit => g,
            _ => continue,
        };
        let nb: Vec<f64> = [i as i64 - 1, i as i64 + 1]
            .iter()
            .filter(|&&j| {
                j >= 0
                    && (j as usize) < gaps.len()
                    && !ar.g(flat[j as usize])
                    && !ar.g(flat[j as usize + 1])
            })
            .map(|&j| gaps[j as usize])
            .collect();
        let connected = system_of[&u] == system_of[&l];
        let lone = [u, l].iter().all(|s| rows[system_of[s]].staffs.len() == 1);
        let guess = !strict && (guess_lone || !lone);
        if guess || connected || nb.iter().all(|&n| gap < 0.8 * n) {
            result.insert((u, l));
        }
    }
    result
}

fn fit_to_layout(
    ar: &mut Arena,
    staffs: &[usize],
    lay: &Layout,
    gs: &HashSet<(usize, usize)>,
) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    for &isg in lay {
        if i < staffs.len() && ar.g(staffs[i]) == isg {
            out.push(staffs[i]);
            i += 1;
        } else if isg
            && i + 1 < staffs.len()
            && !ar.g(staffs[i])
            && !ar.g(staffs[i + 1])
            && gs.contains(&(staffs[i], staffs[i + 1]))
        {
            out.push(ar.merge(staffs[i], staffs[i + 1]));
            i += 2;
        } else {
            return None;
        }
    }
    if i == staffs.len() {
        Some(out)
    } else {
        None
    }
}

fn fit_neighbors(
    ar: &mut Arena,
    rows: &[Row],
    start: usize,
    lay: &Layout,
    gs: &HashSet<(usize, usize)>,
) -> Option<(Vec<usize>, usize)> {
    for end in start + 1..=rows.len() {
        let group = flatten(&rows[start..end]);
        if group.len() > 2 * lay.len() {
            return None;
        }
        if !lay.iter().any(|&b| b) && group.len() == end - start && end - start > 1 {
            continue;
        }
        if let Some(f) = fit_to_layout(ar, &group, lay, gs) {
            return Some((f, end));
        }
    }
    None
}

/// ChoirBird: whether a system detected with a brace or bracket stays whole
/// in the repair although its layout is not the page's (see [`repair`]).
fn keeps_connected_system(ar: &Arena, row: &Row, lay: &Layout) -> bool {
    row.staffs.len() > 1
        && !row.connections.is_empty()
        && !layout(ar, row).iter().any(|&g| g)
        && !lay.iter().any(|&g| g)
}

fn repair(ar: &mut Arena, rows: &[Row], lay: &Layout, strict: bool, guess_lone: bool) -> Vec<Row> {
    let gs = possible_grandstaffs(ar, rows, strict, guess_lone);
    let mut result = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let rl = layout(ar, &rows[i]);
        if &rl == lay {
            result.push(rows[i].clone());
            i += 1;
            continue;
        }
        // ChoirBird: a system of single staffs joined by a brace or bracket on
        // the page is a real system, even if its layout differs from the
        // page's common one (a choir piece going from one solo line to S, T,
        // B). homr 0.7.1 split it into single staffs here when the page's
        // layout was one single staff, and then read the page as one part.
        // Splitting stays for systems holding repeats of a layout with grand
        // staffs (e.g. two voice + piano systems a crease joined).
        if keeps_connected_system(ar, &rows[i], lay) {
            result.push(rows[i].clone());
            i += 1;
            continue;
        }
        let row = &rows[i].staffs;
        let repeats = row.len() / lay.len();
        if repeats > 1 && rl == lay.repeat(repeats) {
            for k in (0..row.len()).step_by(lay.len()) {
                let end = (k + lay.len()).min(row.len());
                result.push(Row::new(ar, row[k..end].to_vec(), Vec::new()));
            }
            i += 1;
            continue;
        }
        match fit_neighbors(ar, rows, i, lay, &gs) {
            None => {
                result.push(rows[i].clone());
                i += 1;
            }
            Some((f, end)) => {
                result.push(Row::new(ar, f, Vec::new()));
                i = end;
            }
        }
    }
    result
}

fn repair_score(ar: &mut Arena, rows: &[Row], lay: &Layout) -> f64 {
    let mut system_of: HashMap<usize, usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        for &s in &r.staffs {
            system_of.insert(s, i);
        }
    }
    let mut score = 0.0;
    let ng = lay.iter().filter(|&&b| b).count();
    for row in repair(ar, rows, lay, true, true) {
        if &layout(ar, &row) != lay {
            continue;
        }
        let set: HashSet<usize> = row.staffs.iter().copied().collect();
        let contradicts = row.staffs.iter().any(|s| match system_of.get(s) {
            None => true,
            Some(&src) => !rows[src].staffs.iter().all(|x| set.contains(x)),
        });
        score += (row.staffs.len() + ng) as f64 * if contradicts { 0.5 } else { 1.0 };
    }
    score
}

fn mixed_layouts(ar: &Arena, rows: &[Row]) -> Counter {
    let mut c = Counter::default();
    for r in rows {
        let l = layout(ar, r);
        if l.iter().collect::<HashSet<_>>().len() > 1 {
            c.add(l);
        }
    }
    for w in rows.windows(2) {
        let mut p = layout(ar, &w[0]);
        p.extend(layout(ar, &w[1]));
        if p == [false, true] || p == [true, false] {
            c.add(p);
        }
    }
    c
}

fn shown_by_mixed(ar: &Arena, rows: &[Row], lay: &Layout) -> bool {
    let m = mixed_layouts(ar, rows);
    m.most_common().as_ref() == Some(lay) && m.get(lay) > 1
}

fn common_layout(ar: &mut Arena, rows: &[Row]) -> Option<Layout> {
    let mixed = mixed_layouts(ar, rows);
    if let Some(l) = mixed.most_common() {
        if mixed.get(&l) > 1 {
            return Some(l);
        }
    }
    let mut counts = Counter::default();
    for r in rows {
        counts.add(layout(ar, r));
    }
    let mut all: Vec<Layout> = counts.keys.iter().chain(&mixed.keys).cloned().collect();
    all.sort();
    all.dedup();
    let cands: Vec<Layout> = all
        .into_iter()
        .filter(|l| !(l.len() > 1 && l.iter().all(|&b| b) && counts.get(l) < 2))
        .collect();
    let mut best: Option<(f64, usize, Layout)> = None;
    for l in cands {
        let s = repair_score(ar, rows, &l);
        let c = counts.get(&l);
        let better = match &best {
            None => true,
            Some((bs, bc, _)) => s > *bs || (s == *bs && c > *bc),
        };
        if better {
            best = Some((s, c, l));
        }
    }
    best.map(|b| b.2)
}

fn drop_single_at_end(ar: &Arena, rows: Vec<Row>, lay: &Layout) -> Vec<Row> {
    let single: Vec<usize> = (0..rows.len())
        .filter(|&i| layout(ar, &rows[i]) == [false])
        .collect();
    let only_g = !lay.contains(&false);
    if !only_g || single != [rows.len() - 1] || rows.len() < 3 {
        return rows;
    }
    let mut rows = rows;
    rows.pop();
    rows
}

fn periodic_core(ar: &Arena, flat: &[usize]) -> Option<(usize, usize, usize)> {
    let lay: Vec<bool> = flat.iter().map(|&s| ar.g(s)).collect();
    let n = lay.len();
    let mut best: Option<(usize, usize, usize, usize)> = None;
    for period in 1..=n / 2 {
        for ft in 0..=period {
            for bt in 0..=period {
                if ft + bt > n {
                    continue;
                }
                let core = &lay[ft..n - bt];
                if core.len() < 2 * period || !core.len().is_multiple_of(period) {
                    continue;
                }
                if !core.chunks(period).all(|c| c == &core[..period]) {
                    continue;
                }
                let cand = (ft + bt, period, ft, bt);
                if best.is_none_or(|b| (cand.0, cand.1) < (b.0, b.1)) {
                    best = Some(cand);
                }
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

fn regroup_by_pattern(ar: &Arena, rows: &[Row]) -> Option<Vec<Row>> {
    let flat = flatten(rows);
    let (period, ft, bt) = periodic_core(ar, &flat)?;
    let end = flat.len() - bt;
    let pattern: HashSet<bool> = flat[ft..ft + period].iter().map(|&s| ar.g(s)).collect();
    let trimmed = ft > 0 || bt > 0;
    let nothing_grouped = rows.iter().all(|r| r.staffs.len() == 1);
    if pattern.len() != 2 || (trimmed && !nothing_grouped) {
        return None;
    }
    let mut out: Vec<Row> = flat[..ft]
        .iter()
        .map(|&s| Row::new(ar, vec![s], Vec::new()))
        .collect();
    for i in (ft..end).step_by(period) {
        out.push(Row::new(ar, flat[i..i + period].to_vec(), Vec::new()));
    }
    out.extend(
        flat[end..]
            .iter()
            .map(|&s| Row::new(ar, vec![s], Vec::new())),
    );
    Some(out)
}

fn convert_to_layout(ar: &mut Arena, row: &Row, lay: &Layout) -> Option<Row> {
    if &layout(ar, row) == lay {
        return Some(row.clone());
    }
    let mut singles = Vec::new();
    for &s in &row.staffs {
        if ar.g(s) {
            let (u, l) = ar.0[s].split()?;
            singles.push(ar.push(u));
            singles.push(ar.push(l));
        } else {
            singles.push(s);
        }
    }
    let mut it = singles.into_iter();
    let mut out = Vec::new();
    for &isg in lay {
        let mut s = it.next()?;
        if isg {
            let lo = it.next()?;
            vertical_gap(ar, s, lo)?;
            s = ar.merge(s, lo);
        }
        out.push(s);
    }
    Some(Row::new(ar, out, row.connections.clone()))
}

fn unify_grand_staffs(ar: &mut Arena, rows: Vec<Row>) -> Vec<Row> {
    let per: HashSet<usize> = rows
        .iter()
        .map(|r| r.staffs.iter().map(|&s| if ar.g(s) { 2 } else { 1 }).sum())
        .collect();
    if per.len() != 1 {
        return rows;
    }
    let mut c = Counter::default();
    for r in &rows {
        c.add(layout(ar, r));
    }
    let lay = match c.most_common() {
        None => return rows,
        Some(l) => l,
    };
    let mut out = Vec::new();
    for r in &rows {
        match convert_to_layout(ar, r, &lay) {
            None => return rows,
            Some(x) => out.push(x),
        }
    }
    out
}

/// homr `repair_systems`.
pub fn repair_systems(ar: &mut Arena, rows: Vec<Row>) -> Vec<Row> {
    let rows = unify_grand_staffs(ar, rows);

    if is_uniform(ar, &rows) && rows[0].staffs.len() > 1 {
        return rows;
    }
    let lay = common_layout(ar, &rows);
    let repaired = match &lay {
        None => rows.clone(),
        Some(l) => {
            let gl = shown_by_mixed(ar, &rows, l);
            repair(ar, &rows, l, false, gl)
        }
    };
    if !is_uniform(ar, &repaired) {
        if let Some(r) = regroup_by_pattern(ar, &rows) {
            // ChoirBird: unless the regrouping cuts through a system kept
            // whole above (a regrouping only ever joins rows or keeps them).
            let kept = lay.as_ref().map_or(Vec::new(), |l| {
                rows.iter()
                    .filter(|r| keeps_connected_system(ar, r, l))
                    .cloned()
                    .collect::<Vec<_>>()
            });
            let cuts = kept.iter().any(|k| {
                !r.iter()
                    .any(|g| k.staffs.iter().all(|s| g.staffs.contains(s)))
            });
            if !cuts {
                return r;
            }
        }
    }
    match lay {
        None => repaired,
        Some(l) => drop_single_at_end(ar, repaired, &l),
    }
}

/// ChoirBird: join rows with an unbroken start line down their left end. On
/// 22 real pages the line covered at least 0.91 of the way inside a system
/// and at most 0.37 between two systems.
pub fn join_lined_rows(ar: &Arena, rows: Vec<Row>, line: impl Fn(&Row, &Row) -> f64) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for r in rows {
        match out.last_mut() {
            Some(last) if line(last, &r) > 0.85 => *last = last.merge(ar, &r),
            _ => out.push(r),
        }
    }
    out
}

/// ChoirBird: one system printed as two rows. A choir bracket above a piano
/// brace whose joining line was missed comes out as two rows that would
/// play one after the other ("Have Yourself a Merry Little Christmas",
/// page 1: piano alone, then TTBB and piano). Neighbouring rows are one
/// system when their bar lines stand at the same places and they are closer
/// together than the rows around them. Different systems almost never share
/// every bar line position *and* sit closer than the page's system gap.
/// `lines` tells how much of the start line is seen after each row: a part of
/// it (punched holes break it) counts like bar lines at the same places.
pub fn join_aligned_rows(
    ar: &Arena,
    rows: Vec<Row>,
    bar_lines: &[AngledBox],
    lines: &[f64],
    unit: f64,
) -> Vec<Row> {
    if rows.len() < 3 {
        return rows;
    }
    let span = |r: &Row| {
        let top = r
            .staffs
            .iter()
            .map(|&s| ar.0[s].min_y)
            .fold(f64::MAX, f64::min);
        let bottom = r
            .staffs
            .iter()
            .map(|&s| ar.0[s].max_y)
            .fold(f64::MIN, f64::max);
        (top, bottom)
    };
    let bars = |r: &Row| {
        let (top, bottom) = span(r);
        let mut xs: Vec<f64> = bar_lines
            .iter()
            .filter(|b| b.rect.cy >= top - unit && b.rect.cy <= bottom + unit)
            .map(|b| b.rect.cx)
            .collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        xs.dedup_by(|a, b| (*a - *b).abs() < unit);
        xs
    };
    let aligned = |a: &[f64], b: &[f64]| {
        let hit = a
            .iter()
            .filter(|x| b.iter().any(|y| (*x - y).abs() <= 1.5 * unit))
            .count();
        let most = a.len().max(b.len());
        hit >= 2 && hit as f64 >= 0.75 * most as f64
    };
    let spans: Vec<(f64, f64)> = rows.iter().map(span).collect();
    let gap = |i: usize| spans[i + 1].0 - spans[i].1;
    let xs: Vec<Vec<f64>> = rows.iter().map(bars).collect();
    let units: Vec<usize> = rows.iter().map(|r| staves(ar, r)).collect();
    // Rows i..=j are one system: aligned, and closer than the rows around.
    let one_system = |i: usize, j: usize| {
        let around = [i.checked_sub(1), (j + 1 < rows.len()).then_some(j)]
            .into_iter()
            .flatten()
            .map(gap)
            .fold(f64::MAX, f64::min);
        // Three rows or more only when they make up a system as large as
        // another one on the page: solo lines can have equal bars too.
        let sum: usize = units[i..=j].iter().sum();
        let like = |k: usize| !(i..=j).contains(&k) && units[k] == sum;
        around < f64::MAX
            && (i..j)
                .all(|k| (lines[k] > 0.25 || aligned(&xs[k], &xs[k + 1])) && gap(k) < 0.8 * around)
            && (j == i + 1 || (0..rows.len()).any(like))
    };
    let mut out: Vec<Row> = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let end = (i + 1..rows.len()).rev().find(|&j| one_system(i, j));
        let mut row = rows[i].clone();
        for r in &rows[i + 1..=end.unwrap_or(i)] {
            row = row.merge(ar, r);
        }
        out.push(row);
        i = end.unwrap_or(i) + 1;
    }
    out
}

/// Staves in a row, a grand staff counting two.
fn staves(ar: &Arena, r: &Row) -> usize {
    r.staffs.iter().map(|&s| if ar.g(s) { 2 } else { 1 }).sum()
}

/// ChoirBird: two voices read as a grand staff in one system but apart in the
/// largest one. No part can follow through the page then, so a system keeps
/// only as many grand staffs as the largest has (the lowest: the piano).
pub fn split_uneven_grand_staffs(ar: &mut Arena, rows: Vec<Row>) -> Vec<Row> {
    let Some(largest) = rows.iter().max_by_key(|r| (staves(ar, r), r.staffs.len())) else {
        return rows;
    };
    let lay = layout(ar, largest);
    if lay.len() < 3 {
        return rows;
    }
    let most = lay.iter().filter(|&&g| g).count();
    rows.into_iter()
        .map(|r| {
            let grand = layout(ar, &r).iter().filter(|&&g| g).count();
            let mut extra = grand.saturating_sub(most);
            let mut out = Vec::new();
            for &s in &r.staffs {
                if extra > 0 && ar.g(s) {
                    if let Some((u, l)) = ar.0[s].split() {
                        extra -= 1;
                        out.extend([ar.push(u), ar.push(l)]);
                        continue;
                    }
                }
                out.push(s);
            }
            Row::new(ar, out, r.connections)
        })
        .collect()
}

#[cfg(test)]
mod lib_06_layout_changes {
    use super::super::model::Point;
    use super::*;

    /// A single 5-line staff at `y0` with a line gap of 20 px, x 0..1000.
    fn staff(y0: f64) -> Staff {
        let grid = (0..=10)
            .map(|i| {
                Point::new(
                    i as f64 * 100.0,
                    (0..5).map(|k| y0 + 20.0 * k as f64).collect(),
                    0.0,
                )
            })
            .collect();
        Staff::new(grid)
    }

    fn bracket(ar: &Arena, a: usize, b: usize) -> AngledBox {
        let top = ar.0[a].min_y as i64;
        let bottom = ar.0[b].max_y as i64;
        AngledBox::axis(-20, top, -10, bottom, Vec::new(), -2)
    }

    fn shape(ar: &Arena, rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                r.staffs
                    .iter()
                    .map(|&s| if ar.g(s) { 'G' } else { 's' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn lib_06_bracketed_system_after_solo_lines_is_kept() {
        // Abide with me, page 1: three solo lines (S), then S, T, B joined by a
        // bracket, then T and B as a grand staff. homr's repair took the single
        // staff as the page layout and split the bracketed system apart.
        let mut ar = Arena(vec![staff(500.0), staff(800.0), staff(1100.0)]);
        let rows = vec![
            Row::new(&ar, vec![0], vec![]),
            Row::new(&ar, vec![1], vec![]),
            Row::new(&ar, vec![2], vec![]),
        ];
        let (s1, s2, s3) = (
            ar.push(staff(1400.0)),
            ar.push(staff(1620.0)),
            ar.push(staff(1840.0)),
        );
        let c = bracket(&ar, s1, s3);
        let mut rows = rows;
        rows.push(Row::new(&ar, vec![s1, s2, s3], vec![c]));
        let (u, l) = (ar.push(staff(2100.0)), ar.push(staff(2320.0)));
        let g = ar.merge(u, l);
        rows.push(Row::new(&ar, vec![g], vec![]));
        let out = repair_systems(&mut ar, rows);
        assert_eq!(shape(&ar, &out), ["s", "s", "s", "sss", "G"]);
    }

    #[test]
    fn lib_06_system_without_connection_is_still_repaired() {
        // homr's repair still applies where no brace or bracket was found: a
        // stray 3-staff group with no connection is split to the page layout.
        let mut ar = Arena(vec![
            staff(500.0),
            staff(800.0),
            staff(1100.0),
            staff(1400.0),
            staff(1700.0),
        ]);
        let rows = vec![
            Row::new(&ar, vec![0], vec![]),
            Row::new(&ar, vec![1], vec![]),
            Row::new(&ar, vec![2, 3, 4], vec![]),
        ];
        let out = repair_systems(&mut ar, rows);
        assert_eq!(shape(&ar, &out), ["s", "s", "s", "s", "s"]);
    }

    fn bars_at(ar: &Arena, r: &Row, xs: &[i64]) -> Vec<AngledBox> {
        let top = r
            .staffs
            .iter()
            .map(|&s| ar.0[s].min_y)
            .fold(f64::MAX, f64::min) as i64;
        let bottom = r
            .staffs
            .iter()
            .map(|&s| ar.0[s].max_y)
            .fold(f64::MIN, f64::max) as i64;
        xs.iter()
            .map(|&x| AngledBox::axis(x - 2, top, x + 2, bottom, Vec::new(), -1))
            .collect()
    }

    /// Two piano systems, then choir and piano of one system as two rows
    /// (the line joining them missed): their bar lines line up and they sit
    /// closer than the systems do, so they become one system.
    #[test]
    fn lib_06_choir_and_piano_rows_of_one_system_are_joined() {
        let mut ar = Arena(vec![]);
        let mut grand = |y: f64| {
            let (u, l) = (ar.push(staff(y)), ar.push(staff(y + 150.0)));
            ar.merge(u, l)
        };
        let g: Vec<usize> = vec![grand(0.0), grand(500.0), grand(1000.0), grand(1350.0)];
        let rows: Vec<Row> = g.iter().map(|&s| Row::new(&ar, vec![s], vec![])).collect();
        let mut bl = bars_at(&ar, &rows[0], &[300, 700, 1000]);
        bl.extend(bars_at(&ar, &rows[1], &[420, 760, 1000]));
        bl.extend(bars_at(&ar, &rows[2], &[250, 600, 1000]));
        bl.extend(bars_at(&ar, &rows[3], &[251, 599, 1000]));
        let out = join_aligned_rows(&ar, rows.clone(), &bl, &[0.0; 3], 10.0);
        assert_eq!(shape(&ar, &out), ["G", "G", "GG"]);
        // The same rows evenly spaced are separate systems.
        let mut ar2 = Arena(vec![]);
        let mut grand2 = |y: f64| {
            let (u, l) = (ar2.push(staff(y)), ar2.push(staff(y + 150.0)));
            ar2.merge(u, l)
        };
        let g2: Vec<usize> = vec![grand2(0.0), grand2(500.0), grand2(1000.0), grand2(1500.0)];
        let rows2: Vec<Row> = g2
            .iter()
            .map(|&s| Row::new(&ar2, vec![s], vec![]))
            .collect();
        let mut bl2 = bars_at(&ar2, &rows2[2], &[250, 600, 1000]);
        bl2.extend(bars_at(&ar2, &rows2[3], &[250, 600, 1000]));
        let out2 = join_aligned_rows(&ar2, rows2, &bl2, &[0.26; 3], 10.0);
        assert_eq!(out2.len(), 4, "hymn with equal bars is not joined");
    }

    /// A solo, T, B and piano score with punched holes through the braces
    /// (Stad i ljus, page 2): the second system came out as three rows, and
    /// T and B as a grand staff in the first system only.
    #[test]
    fn lib_10_a_system_in_three_rows_is_joined_and_laid_out_like_the_other() {
        let mut ar = Arena(vec![]);
        let mut at = |y: f64| ar.push(staff(y));
        let ids: Vec<usize> = [
            0., 180., 360., 540., 700., 1300., 1480., 1660., 1840., 2000.,
        ]
        .into_iter()
        .map(&mut at)
        .collect();
        let tb = ar.merge(ids[1], ids[2]);
        let piano = ar.merge(ids[3], ids[4]);
        let piano2 = ar.merge(ids[8], ids[9]);
        let rows = vec![
            Row::new(&ar, vec![ids[0], tb, piano], vec![]),
            Row::new(&ar, vec![ids[5]], vec![]),
            Row::new(&ar, vec![ids[6]], vec![]),
            Row::new(&ar, vec![ids[7], piano2], vec![]),
        ];
        let mut bl = bars_at(&ar, &rows[0], &[300, 700, 1000]);
        // The bar lines of T were not found; half its start line was.
        for r in [&rows[1], &rows[3]] {
            bl.extend(bars_at(&ar, r, &[250, 600, 1000]));
        }
        let out = join_aligned_rows(&ar, rows.clone(), &bl, &[0.02, 0.27, 0.64], 10.0);
        assert_eq!(shape(&ar, &out), ["sGG", "sssG"]);
        let out = split_uneven_grand_staffs(&mut ar, out);
        assert_eq!(shape(&ar, &out), ["sssG", "sssG"]);
        // Three solo lines with equal bars after a larger page stay apart.
        let solo = rows[1..3].to_vec();
        let mut few = vec![rows[0].clone()];
        few.extend(solo);
        few.push(Row::new(&ar, vec![ids[7]], vec![]));
        assert_eq!(
            join_aligned_rows(&ar, few, &bl, &[0.0, 0.27, 0.27], 10.0).len(),
            4
        );
    }

    #[test]
    fn lib_10_the_start_line_joins_rows_and_only_the_piano_stays_grand() {
        // Two tenors read as a grand staff above the piano, then TTBB and
        // piano: only the piano stays a grand staff.
        let mut ar = Arena(vec![]);
        let ids: Vec<usize> = (0..10).map(|i| ar.push(staff(i as f64 * 200.0))).collect();
        let tt = ar.merge(ids[0], ids[1]);
        let (p1, p2) = (ar.merge(ids[2], ids[3]), ar.merge(ids[8], ids[9]));
        let rows = vec![
            Row::new(&ar, vec![tt], vec![]),
            Row::new(&ar, vec![p1], vec![]),
            Row::new(&ar, vec![ids[4], ids[5], ids[6], ids[7], p2], vec![]),
        ];
        let out = join_lined_rows(&ar, rows, |a, _| if a.staffs == [tt] { 1.0 } else { 0.1 });
        assert_eq!(shape(&ar, &out), ["GG", "ssssG"]);
        let out = split_uneven_grand_staffs(&mut ar, out);
        assert_eq!(shape(&ar, &out), ["ssG", "ssssG"]);
    }
}
