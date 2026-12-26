//! Ours, not homr's: an open book scanned or photographed as one wide page.
//! homr reads across the fold, so the left and right staves get mixed. We find
//! the fold from the staves and read each side as a page of its own.
use crate::{boxes, preprocess, segnet, staffs, Error, Models, System};

/// One side of an open book: its image, and where it sits on the page
/// (fractions of the page width).
pub struct Side {
    pub png: Vec<u8>,
    pub x0: f64,
    pub x1: f64,
}

/// The x of the fold, when the staves stand in two columns: at least two on
/// each side, about equally wide, none across the fold. A gap before a coda
/// does not count, because the systems above it span the page.
fn fold(systems: &[System], width: f64) -> Option<f64> {
    let mut staves: Vec<(f64, f64)> = systems
        .iter()
        .flat_map(|s| s.staffs.iter().map(|t| (t.min_x, t.max_x)))
        .collect();
    staves.sort_by(|a, b| a.0.total_cmp(&b.0));
    let typical = |v: &[(f64, f64)]| {
        let mut w: Vec<f64> = v.iter().map(|s| s.1 - s.0).collect();
        w.sort_by(f64::total_cmp);
        w[w.len() / 2]
    };
    (2..staves.len().saturating_sub(1)).find_map(|k| {
        let (left, right) = staves.split_at(k);
        let end = left.iter().map(|s| s.1).fold(f64::MIN, f64::max);
        let start = right[0].0;
        let x = (end + start) / 2.0;
        let (a, b) = (typical(left), typical(right));
        let two_pages = end < start && a.min(b) > 0.25 * width && a.min(b) > 0.7 * a.max(b);
        (two_pages && (0.35..0.65).contains(&(x / width))).then_some(x)
    })
}

/// The two sides of an open book, or None for an ordinary page. Only wide
/// pages are looked at, so a portrait page costs nothing.
pub fn sides(models: &mut Models, png: &[u8]) -> Result<Option<[Side; 2]>, Error> {
    let page = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| Error::Image(e.to_string()))?;
    let (w, h) = (page.width(), page.height());
    if (w as f64) < 1.15 * h as f64 {
        return Ok(None);
    }
    let pre = preprocess::preprocess_png(png)?;
    let pred = boxes::filter_predictions(segnet::segment(models, &pre.image)?);
    let systems = match staffs::detect(&pred, &pre.image) {
        Err(Error::NoStaffs) => return Ok(None),
        other => other?,
    };
    let Some(x) = fold(&systems, pre.image.width as f64) else {
        return Ok(None);
    };
    let cut = pre.to_page(x, 0.0).0.round() as u32;
    let side = |from: u32, to: u32| {
        let mut out = std::io::Cursor::new(Vec::new());
        page.crop_imm(from, 0, to - from, h)
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| Error::Image(e.to_string()))?;
        Ok::<_, Error>(Side {
            png: out.into_inner(),
            x0: from as f64 / w as f64,
            x1: to as f64 / w as f64,
        })
    };
    Ok(Some([side(0, cut)?, side(cut, w)?]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Staff;

    fn page(staves: &[(f64, f64)]) -> Vec<System> {
        vec![System {
            staffs: staves
                .iter()
                .map(|&(min_x, max_x)| Staff {
                    grandstaff: false,
                    min_x,
                    max_x,
                    min_y: 0.0,
                    max_y: 0.0,
                    grid: vec![],
                })
                .collect(),
        }]
    }

    #[test]
    fn lib_10_an_open_book_is_cut_at_the_fold() {
        // Staves are not in reading order, and the first ones are indented.
        let p = page(&[(180., 900.), (1000., 1800.), (140., 900.), (1010., 1800.)]);
        assert_eq!(fold(&p, 1920.0), Some(950.0));
    }

    #[test]
    fn lib_10_one_wide_page_is_not_cut() {
        let full = page(&[(100., 1800.), (100., 1800.), (100., 1800.), (100., 1800.)]);
        assert_eq!(fold(&full, 1920.0), None);
        // A coda after a gap: the systems above cross the middle.
        let coda = page(&[
            (100., 1800.),
            (100., 1800.),
            (100., 900.),
            (100., 900.),
            (1000., 1800.),
            (1000., 1800.),
        ]);
        assert_eq!(fold(&coda, 1920.0), None);
        // Too little to tell.
        assert_eq!(fold(&page(&[(100., 900.), (1000., 1800.)]), 1920.0), None);
        assert_eq!(fold(&[], 1920.0), None);
    }
}
