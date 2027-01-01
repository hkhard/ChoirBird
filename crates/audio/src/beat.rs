//! PERF-04: find where the beats of a score fall in a recording, by
//! listening (docs/spikes/recording-sync.md, phase B).
//!
//! The score says how many beats there are and how long each is at the
//! written tempo; the recording says where sounds begin. [`follow_beats`]
//! puts the two together:
//!
//! 1. [`onset_envelope`]: how much new sound starts in every 10 ms of the
//!    recording (rise of the log energy, whole band plus the bass).
//! 2. The tempo of the recording against the score (one factor), found by
//!    laying the score's first beats over the envelope at many factors.
//! 3. A dynamic programme (after D. Ellis, "Beat Tracking by Dynamic
//!    Programming", 2007) that chooses one moment for every beat: on a
//!    strong onset when there is one, and never far from the expected
//!    distance to the beat before, so the tempo may drift but not jump.
//!
//! It needs to know where one bar starts (the singer taps it once, or the
//! recording starts on bar 1): the beat alone cannot tell an intro of four
//! bars from one of eight.
//!
//! The result is seconds in the recording for the beats it was given. The
//! caller turns the downbeats into bar marks for `Timemap::following`; no
//! score time is computed here.

use crate::backing::AudioClip;

/// Envelope frames per second.
pub const ENVELOPE_HZ: f64 = 100.0;

/// How much new sound starts in each 10 ms frame: never negative, scaled so
/// that its standard deviation is 1 (all zeros for silence).
pub fn onset_envelope(clip: &AudioClip) -> Vec<f32> {
    let sr = clip.sample_rate as f64;
    let frames = (clip.duration_sec() * ENVELOPE_HZ).floor() as usize;
    if sr <= 0.0 || frames < 2 {
        return Vec::new();
    }
    // One-pole low-pass at about 150 Hz: the bass drum and the bass.
    let k = (1.0 - (-2.0 * std::f64::consts::PI * 150.0 / sr).exp()) as f32;
    let mut low = 0.0f32;
    let (mut full, mut bass) = (vec![0.0f64; frames], vec![0.0f64; frames]);
    for (f, (e_full, e_bass)) in full.iter_mut().zip(bass.iter_mut()).enumerate() {
        let a = (f as f64 / ENVELOPE_HZ * sr) as usize;
        let b = (((f + 1) as f64 / ENVELOPE_HZ * sr) as usize).min(clip.frames());
        for i in a..b {
            let x = 0.5 * (clip.left[i] + clip.right[i]);
            low += k * (x - low);
            *e_full += (x * x) as f64;
            *e_bass += (low * low) as f64;
        }
        let n = (b - a).max(1) as f64;
        *e_full /= n;
        *e_bass /= n;
    }
    // The rise of the log energy from one frame to the next.
    let rise = |e: &[f64]| -> Vec<f64> {
        let floor = e.iter().cloned().fold(0.0, f64::max) * 1e-4 + 1e-12;
        let mut out = vec![0.0; e.len()];
        for i in 1..e.len() {
            out[i] = ((e[i] + floor).ln() - (e[i - 1] + floor).ln()).max(0.0);
        }
        out
    };
    let (rf, rb) = (rise(&full), rise(&bass));
    let mut env: Vec<f64> = rf.iter().zip(&rb).map(|(a, b)| a + b).collect();
    let mean = env.iter().sum::<f64>() / env.len() as f64;
    let var = env.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / env.len() as f64;
    let std = var.sqrt();
    if std < 1e-9 {
        return vec![0.0; frames];
    }
    for v in &mut env {
        *v /= std;
    }
    env.into_iter().map(|v| v as f32).collect()
}

/// The score's moments found in a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatFit {
    /// Second of the recording for each moment given, in the same order.
    pub times: Vec<f64>,
    /// Recording seconds per score second (above 1: the recording is slower
    /// than the written tempo).
    pub ratio: f64,
    /// How much one tempo stands out: the onsets gathered at the tempo
    /// found, against what most other tempos gather. Below
    /// [`MIN_CONFIDENCE`] nothing is returned.
    pub confidence: f64,
}

/// A fit is kept when the tempo found gathers this much more sound than
/// most others (hiss and scattered sounds give 1 to 2, music with a beat
/// 3 and more).
pub const MIN_CONFIDENCE: f64 = 2.5;

/// Ellis's "tightness": how hard it is to leave the expected distance.
const TIGHTNESS: f64 = 100.0;

/// Moments closer than this to the one before are left out (in score
/// seconds): the envelope has 10 ms steps, too coarse for them.
const MIN_GAP_SEC: f64 = 0.12;

/// The moments of a score to look for in a recording: every beat, and every
/// note start between the beats. A moment with a note counts fully, a beat
/// on which nothing starts in the score counts half (the recording may well
/// have a sound there). Both lists are score seconds, rising. Every beat is
/// kept, so a beat's place in the result is found by its time.
pub fn score_moments(beats: &[f64], note_starts: &[f64]) -> Vec<(f64, f32)> {
    let near = |list: &[f64], t: f64, d: f64| {
        let i = list.partition_point(|x| *x < t - d);
        list.get(i).is_some_and(|x| (*x - t).abs() <= d)
    };
    let mut out: Vec<(f64, f32)> = beats
        .iter()
        .map(|&b| {
            (
                b,
                if near(note_starts, b, 0.005) {
                    1.0
                } else {
                    0.5
                },
            )
        })
        .collect();
    let mut last = f64::MIN;
    for &n in note_starts {
        // Not on or beside a beat, and not beside the note kept before.
        if near(beats, n, MIN_GAP_SEC) || n - last < MIN_GAP_SEC {
            continue;
        }
        out.push((n, 1.0));
        last = n;
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|b, a| b.0 - a.0 < 1e-9);
    out
}

fn smooth(env: &[f32]) -> Vec<f32> {
    // A bell of about +-30 ms, so a beat a little off still counts.
    const W: [f32; 7] = [0.05, 0.12, 0.2, 0.26, 0.2, 0.12, 0.05];
    let n = env.len() as isize;
    (0..n)
        .map(|i| {
            W.iter()
                .enumerate()
                .map(|(j, w)| {
                    let at = i + j as isize - 3;
                    if at < 0 || at >= n {
                        0.0
                    } else {
                        w * env[at as usize]
                    }
                })
                .sum()
        })
        .collect()
}

/// Where the score's beats fall in the recording.
///
/// * `env`: [`onset_envelope`] of the recording.
/// * `moments`: what to find, from [`score_moments`]: score seconds
///   (rising) and how much each counts. The first one is the moment whose
///   place in the recording is known.
/// * `start_sec`: the recording's second of that first moment (a tap: it
///   may be a tenth of a second off).
///
/// `None` when there are too few moments, the recording ends before a fifth
/// of them, or no tempo can be heard.
pub fn follow_beats(env: &[f32], moments: &[(f64, f32)], start_sec: f64) -> Option<BeatFit> {
    if moments.len() < 8 || env.len() < 200 || moments.windows(2).any(|w| w[1].0 <= w[0].0) {
        return None;
    }
    let hz = ENVELOPE_HZ;
    let soft = smooth(env);
    let at = |e: &[f32], sec: f64| -> f64 {
        let f = (sec * hz).round();
        if f < 0.0 || f as usize >= e.len() {
            0.0
        } else {
            e[f as usize] as f64
        }
    };
    let rel: Vec<f64> = moments.iter().map(|m| m.0 - moments[0].0).collect();
    let weight: Vec<f64> = moments.iter().map(|m| m.1 as f64).collect();

    // 1. The tempo factor: lay the first moments over the envelope (the
    //    first 20 s of the score: later ones blur when the tempo drifts).
    let head = rel
        .partition_point(|s| *s <= 20.0)
        .clamp(16.min(rel.len()), rel.len());
    let mut best = (f64::MIN, 1.0, 0.0);
    let mut sums: Vec<f64> = Vec::new();
    let mut a = 0.6f64;
    while a <= 1.67 {
        let mut top = 0.0f64;
        for shift in -5..=5 {
            let t0 = start_sec + shift as f64 * 0.02;
            let sum: f64 = rel[..head]
                .iter()
                .zip(&weight)
                .map(|(s, w)| w * at(&soft, t0 + a * s))
                .sum();
            top = top.max(sum);
            // The recording is more likely near the written tempo than at
            // half or double of it.
            let score = sum * (-(a.ln().powi(2)) / (2.0 * 0.35f64.powi(2))).exp();
            if score > best.0 {
                best = (score, a, t0);
            }
        }
        sums.push(top);
        a *= 1.0025;
    }
    let (_, ratio, t0) = best;
    // Is there a tempo at all? With a beat, the right factor gathers far
    // more onsets than most others do.
    let peak = sums.iter().cloned().fold(0.0, f64::max);
    sums.sort_by(f64::total_cmp);
    let median = sums[sums.len() / 2];
    let contrast = if median > 1e-9 { peak / median } else { 0.0 };
    if contrast < MIN_CONFIDENCE {
        return None;
    }

    // Beats past the end of the recording are placed by the tempo, not heard.
    let length = env.len() as f64 / hz;
    let heard = rel
        .iter()
        .take_while(|s| t0 + ratio * **s < length - 0.5)
        .count();
    if heard < 8 || heard * 5 < rel.len() {
        return None;
    }

    // 2. One frame for every heard beat.
    struct Row {
        first: usize,
        score: Vec<f64>,
        from: Vec<usize>,
    }
    let mut rows: Vec<Row> = Vec::with_capacity(heard);
    for k in 0..heard {
        let expect = t0 + ratio * rel[k];
        // The tempo may drift 3 % from the factor found on the first beats.
        let slack = (0.15 + 0.03 * ratio * rel[k]).min(4.0);
        let lo = ((expect - slack) * hz).floor().max(0.0) as usize;
        let hi = (((expect + slack) * hz).ceil() as usize).min(env.len() - 1);
        if lo > hi {
            return None;
        }
        let mut row = Row {
            first: lo,
            score: vec![f64::MIN; hi - lo + 1],
            from: vec![0; hi - lo + 1],
        };
        if k == 0 {
            for (i, s) in row.score.iter_mut().enumerate() {
                let off = (lo + i) as f64 / hz - t0;
                *s = weight[0] * env[lo + i] as f64 - (off / 0.1).powi(2);
            }
        } else {
            let gap = ratio * (rel[k] - rel[k - 1]) * hz;
            let prev = &rows[k - 1];
            for i in 0..row.score.len() {
                let f = lo + i;
                let from_lo = (f as f64 - gap * 1.4).ceil().max(prev.first as f64) as usize;
                let from_hi = ((f as f64 - gap * 0.7).floor() as isize)
                    .min((prev.first + prev.score.len()) as isize - 1);
                let mut top = (f64::MIN, 0usize);
                let mut g = from_lo as isize;
                while g <= from_hi {
                    let p = prev.score[g as usize - prev.first];
                    if p > f64::MIN {
                        let d = ((f as f64 - g as f64) / gap).ln();
                        let v = p - TIGHTNESS * d * d;
                        if v > top.0 {
                            top = (v, g as usize);
                        }
                    }
                    g += 1;
                }
                if top.0 > f64::MIN {
                    row.score[i] = top.0 + weight[k] * env[f] as f64;
                    row.from[i] = top.1;
                }
            }
        }
        rows.push(row);
    }
    let last = rows.last()?;
    let (mut frame, top) =
        last.score
            .iter()
            .enumerate()
            .fold((0usize, f64::MIN), |acc, (i, &s)| {
                if s > acc.1 {
                    (last.first + i, s)
                } else {
                    acc
                }
            });
    if top == f64::MIN {
        return None;
    }
    let mut frames = vec![0usize; heard];
    for k in (0..heard).rev() {
        frames[k] = frame;
        if k > 0 {
            frame = rows[k].from[frame - rows[k].first];
        }
    }

    // (No second check here: the programme finds sounds to stand on in any
    // recording, so only the tempo test above says whether there is a beat.)

    // An onset shows as a rise into its frame: the sound began at the
    // frame's start. Then even out single moments that landed on a late or
    // wrong sound: each takes the median of how far its neighbours within
    // 1.5 s of the score are from the plain tempo. That keeps the drift.
    let raw: Vec<f64> = frames.iter().map(|&f| f as f64 / hz).collect();
    let dev: Vec<f64> = (0..heard).map(|k| raw[k] - (t0 + ratio * rel[k])).collect();
    let mut times: Vec<f64> = (0..heard)
        .map(|k| {
            let a = rel[..heard].partition_point(|s| *s < rel[k] - 1.5);
            let b = rel[..heard].partition_point(|s| *s <= rel[k] + 1.5);
            let mut near: Vec<f64> = dev[a..b].to_vec();
            near.sort_by(f64::total_cmp);
            t0 + ratio * rel[k] + near[near.len() / 2]
        })
        .collect();
    // A median can put two close moments in the wrong order: never.
    for k in 1..heard {
        if times[k] <= times[k - 1] {
            times[k] = times[k - 1] + 0.001;
        }
    }
    // The beats after the end of the recording follow the last tempo heard.
    let tail = {
        let a = heard.saturating_sub(9);
        (times[heard - 1] - times[a]) / (rel[heard - 1] - rel[a])
    };
    for k in heard..rel.len() {
        times.push(times[heard - 1] + tail * (rel[k] - rel[heard - 1]));
    }
    Some(BeatFit {
        times,
        ratio,
        confidence: contrast,
    })
}

/// PERF-04: the second where the music begins in a recording: the first
/// 10 ms frame that is louder than a tenth (20 dB under) of the recording's
/// loudest frame, which the silence or hiss before the music is not. `None`
/// for a silent recording. A spoken introduction or applause is sound too:
/// the singer checks the result by ear.
pub fn first_sound(clip: &AudioClip) -> Option<f64> {
    let sr = clip.sample_rate as f64;
    let step = (sr / ENVELOPE_HZ).round() as usize;
    if step == 0 || clip.frames() < step {
        return None;
    }
    let rms: Vec<f64> = (0..clip.frames() / step)
        .map(|f| {
            let sum: f64 = (f * step..(f + 1) * step)
                .map(|i| {
                    let x = 0.5 * (clip.left[i] + clip.right[i]) as f64;
                    x * x
                })
                .sum();
            (sum / step as f64).sqrt()
        })
        .collect();
    let peak = rms.iter().cloned().fold(0.0, f64::max);
    if peak < 1e-5 {
        return None;
    }
    let first = rms.iter().position(|r| *r > peak * 0.1)?;
    Some(first as f64 * step as f64 / sr)
}
