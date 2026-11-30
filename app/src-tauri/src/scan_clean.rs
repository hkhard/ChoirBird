//! LIB-10: clean a rendered page before note recognition. Old photocopied
//! scans (grey paper, broken thin lines, dust) read badly; three plain steps
//! fix most of it:
//!
//! 1. Otsu threshold: pure black ink on pure white paper.
//! 2. Remove specks: 4-connected ink blobs smaller than `speck` pixels.
//! 3. Thicken ink by one pixel (2x2 minimum), which closes broken staff
//!    lines, stems and note heads.
//!
//! Measured on EP 69 (a bad scan, 300 dpi) against a MIDI of the piece: the
//! melody went from 85 % to 99 % of the notes right. On the clean Lacrymosa
//! print the results stayed the same or got better (docs/IMPLEMENTATION_PLAN.md).
//! Platform-free and cheap (a few passes over the image).

/// Clean a page image (any format `image` reads; PNG in practice) and return
/// a grey PNG. `speck` is the blob size in pixels removed as dust (12 at
/// 300 dpi).
pub fn clean_png(png: &[u8], speck: usize) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(png)
        .map_err(|e| e.to_string())?
        .to_luma8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let out = clean(img.as_raw(), w, h, speck);
    let mut buf = Vec::new();
    image::GrayImage::from_raw(w as u32, h as u32, out)
        .ok_or("bad image size")?
        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

/// The three steps on grey pixels (0 black .. 255 white), row by row.
pub fn clean(grey: &[u8], w: usize, h: usize, speck: usize) -> Vec<u8> {
    let t = otsu(grey);
    let mut ink: Vec<bool> = grey.iter().map(|&g| g <= t).collect();
    despeckle(&mut ink, w, h, speck);
    // 2x2 minimum of the image = ink grows one pixel right and down.
    let mut out = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let on = ink[i]
                || (x > 0 && ink[i - 1])
                || (y > 0 && ink[i - w])
                || (x > 0 && y > 0 && ink[i - w - 1]);
            if on {
                out[i] = 0;
            }
        }
    }
    out
}

/// Otsu's threshold: pixels `<= t` are ink.
pub fn otsu(grey: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &g in grey {
        hist[g as usize] += 1;
    }
    let total = grey.len() as f64;
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let (mut w0, mut sum0, mut best, mut t) = (0f64, 0f64, -1f64, 127u8);
    for (i, &c) in hist.iter().enumerate() {
        w0 += c as f64;
        if w0 == 0.0 {
            continue;
        }
        let w1 = total - w0;
        if w1 == 0.0 {
            break;
        }
        sum0 += i as f64 * c as f64;
        let (m0, m1) = (sum0 / w0, (sum - sum0) / w1);
        let between = w0 * w1 * (m0 - m1) * (m0 - m1);
        if between > best {
            best = between;
            t = i as u8;
        }
    }
    t
}

/// Clear 4-connected ink blobs with fewer than `min` pixels.
fn despeckle(ink: &mut [bool], w: usize, h: usize, min: usize) {
    let mut seen = vec![false; ink.len()];
    let mut stack = Vec::new();
    let mut blob = Vec::new();
    for start in 0..ink.len() {
        if !ink[start] || seen[start] {
            continue;
        }
        blob.clear();
        stack.push(start);
        seen[start] = true;
        while let Some(i) = stack.pop() {
            blob.push(i);
            let (x, y) = (i % w, i / w);
            let mut go = |j: usize| {
                if ink[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < w {
                go(i + 1);
            }
            if y > 0 {
                go(i - w);
            }
            if y + 1 < h {
                go(i + w);
            }
        }
        if blob.len() < min {
            for &i in &blob {
                ink[i] = false;
            }
        }
    }
}

#[cfg(test)]
mod lib_10_clean {
    use super::*;

    #[test]
    fn lib_10_otsu_splits_grey_paper_from_grey_ink() {
        // Washed-out scan: paper 200, ink 90.
        let mut px = vec![200u8; 1000];
        px[..200].fill(90);
        let t = otsu(&px);
        assert!((90..200).contains(&t), "threshold {t}");
    }

    #[test]
    fn lib_10_clean_removes_dust_keeps_and_thickens_music() {
        let (w, h) = (40, 20);
        let mut px = vec![210u8; w * h];
        // A staff line, one pixel thin, broken at x = 20.
        for x in 2..38 {
            if x != 20 {
                px[5 * w + x] = 60;
            }
        }
        // Dust: two pixels.
        px[15 * w + 10] = 70;
        px[15 * w + 11] = 70;
        let out = clean(&px, w, h, 12);
        let ink = |x: usize, y: usize| out[y * w + x] == 0;
        assert!(!ink(10, 15) && !ink(11, 15) && !ink(12, 16), "dust left");
        // The line stays and is now two pixels thick.
        assert!(ink(10, 5) && ink(10, 6));
        // The one-pixel gap is closed (ink grows one pixel right).
        assert!(ink(20, 5), "gap not closed");
        // Paper is pure white.
        assert_eq!(out[0], 255);
    }

    #[test]
    fn lib_10_clean_png_round_trips() {
        let img =
            image::GrayImage::from_fn(30, 10, |x, _| image::Luma([if x < 15 { 40 } else { 220 }]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let out = image::load_from_memory(&clean_png(&png, 12).unwrap())
            .unwrap()
            .to_luma8();
        assert_eq!(out.dimensions(), (30, 10));
        assert_eq!(out.get_pixel(5, 5).0[0], 0);
        assert_eq!(out.get_pixel(25, 5).0[0], 255);
    }

    /// Write a cleaned copy of a page for a manual homr run:
    /// `CLEAN_IN=p.png CLEAN_OUT=c.png cargo test --lib dump_clean -- --ignored`
    #[test]
    #[ignore]
    fn dump_clean() {
        let i = std::env::var("CLEAN_IN").unwrap();
        let o = std::env::var("CLEAN_OUT").unwrap();
        std::fs::write(o, clean_png(&std::fs::read(i).unwrap(), 12).unwrap()).unwrap();
    }
}
