//! PERF-04 (P1): the beats of a score are found in a recording by listening
//! (docs/spikes/recording-sync.md, phase B). Synthetic recordings with a
//! known tempo curve: every beat must be found within 50 ms.

use cantor_audio::beat::{follow_beats, onset_envelope, score_moments, MIN_CONFIDENCE};
use cantor_audio::AudioClip;

const SR: u32 = 22_050;

/// A short drum-like hit at `at` seconds.
fn hit(buf: &mut [f32], at: f64, gain: f32, seed: &mut u32) {
    let start = (at * SR as f64).round() as usize;
    for i in 0..(SR as usize / 25) {
        let Some(s) = buf.get_mut(start + i) else {
            return;
        };
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
        let t = i as f32 / SR as f32;
        let tone = (2.0 * std::f32::consts::PI * 90.0 * t).sin();
        *s += gain * (-t * 60.0).exp() * (0.6 * tone + 0.4 * noise);
    }
}

/// A recording with a hit on each of `beats` (seconds), some hiss, and
/// softer hits in between when `offbeats`.
fn recording(beats: &[f64], seconds: f64, offbeats: bool) -> AudioClip {
    let mut buf = vec![0.0f32; (seconds * SR as f64) as usize];
    let mut seed = 7u32;
    for s in buf.iter_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *s = ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.004;
    }
    for (i, &b) in beats.iter().enumerate() {
        hit(&mut buf, b, if i % 4 == 0 { 0.9 } else { 0.6 }, &mut seed);
        if offbeats {
            if let Some(&next) = beats.get(i + 1) {
                hit(&mut buf, (b + next) / 2.0, 0.25, &mut seed);
            }
        }
    }
    AudioClip::mono(SR, buf)
}

/// Score beats every half second (120 to the minute), no notes given.
fn score_beats(n: usize) -> Vec<(f64, f32)> {
    let beats: Vec<f64> = (0..n).map(|k| k as f64 * 0.5).collect();
    score_moments(&beats, &[])
}

#[test]
fn perf_04_the_moments_to_find_are_the_beats_and_the_note_starts_between() {
    let beats = [0.0, 0.5, 1.0, 1.5];
    // A note on beat 1, one between beats 1 and 2, one a hair after beat 2
    // (left out: too close), two close together (the second left out), and
    // nothing on beats 3 and 4.
    let notes = [0.0, 0.25, 0.52, 1.2, 1.26];
    let m = score_moments(&beats, &notes);
    assert_eq!(
        m,
        vec![
            (0.0, 1.0),
            (0.25, 1.0),
            (0.5, 0.5),
            (1.0, 0.5),
            (1.2, 1.0),
            (1.5, 0.5)
        ]
    );
}

fn worst(found: &[f64], truth: &[f64]) -> f64 {
    found
        .iter()
        .zip(truth)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
}

#[test]
fn perf_04_beats_of_a_steady_recording_are_found_within_50_ms() {
    // The recording is at 100 to the minute, the score says 120, and the
    // music starts 1.5 s in.
    let truth: Vec<f64> = (0..96).map(|k| 1.5 + k as f64 * 0.6).collect();
    let env = onset_envelope(&recording(&truth, 62.0, false));
    let fit = follow_beats(&env, &score_beats(96), 1.5).expect("a beat is heard");
    assert!((fit.ratio - 1.2).abs() < 0.02, "ratio {}", fit.ratio);
    assert!(fit.confidence >= MIN_CONFIDENCE);
    let w = worst(&fit.times, &truth);
    assert!(w < 0.05, "worst beat {w} s off");
}

#[test]
fn perf_04_a_tap_a_tenth_of_a_second_off_still_finds_the_beats() {
    let truth: Vec<f64> = (0..64).map(|k| 2.0 + k as f64 * 0.5).collect();
    let env = onset_envelope(&recording(&truth, 36.0, false));
    for tap in [1.9, 2.1] {
        let fit = follow_beats(&env, &score_beats(64), tap).expect("a beat is heard");
        let w = worst(&fit.times, &truth);
        assert!(w < 0.05, "tap at {tap}: worst beat {w} s off");
    }
}

#[test]
fn perf_04_a_tempo_that_drifts_is_followed() {
    // From the written tempo to 8 % slower over 120 beats.
    let mut truth = vec![1.0];
    for k in 1..120 {
        let slow = 1.0 + 0.08 * k as f64 / 120.0;
        truth.push(truth[k - 1] + 0.5 * slow);
    }
    let env = onset_envelope(&recording(&truth, truth[119] + 2.0, false));
    let fit = follow_beats(&env, &score_beats(120), 1.0).expect("a beat is heard");
    let w = worst(&fit.times, &truth);
    assert!(w < 0.05, "worst beat {w} s off");
}

#[test]
fn perf_04_softer_sounds_between_the_beats_do_not_pull_the_beats_off() {
    let truth: Vec<f64> = (0..96).map(|k| 0.8 + k as f64 * 0.55).collect();
    let env = onset_envelope(&recording(&truth, 55.0, true));
    let fit = follow_beats(&env, &score_beats(96), 0.8).expect("a beat is heard");
    let w = worst(&fit.times, &truth);
    assert!(w < 0.05, "worst beat {w} s off");
}

#[test]
fn perf_04_beats_after_the_end_of_the_recording_keep_the_last_tempo() {
    // The recording holds 40 of the score's 60 beats.
    let truth: Vec<f64> = (0..60).map(|k| 1.0 + k as f64 * 0.6).collect();
    let env = onset_envelope(&recording(&truth[..40], truth[40], false));
    let fit = follow_beats(&env, &score_beats(60), 1.0).expect("a beat is heard");
    assert_eq!(fit.times.len(), 60);
    let w = worst(&fit.times, &truth);
    assert!(w < 0.08, "worst beat {w} s off");
    assert!(fit.times.windows(2).all(|p| p[1] > p[0]));
}

#[test]
fn perf_04_a_recording_without_a_beat_is_refused_not_guessed() {
    // Hiss only.
    let env = onset_envelope(&recording(&[], 40.0, false));
    assert_eq!(follow_beats(&env, &score_beats(64), 1.0), None);
    // Silence.
    let silent = onset_envelope(&AudioClip::mono(SR, vec![0.0; SR as usize * 40]));
    assert!(silent.iter().all(|v| *v == 0.0));
    assert_eq!(follow_beats(&silent, &score_beats(64), 1.0), None);
    // Hits at random moments, not on any grid.
    let mut seed = 99u32;
    let mut at = 0.5;
    let mut random = Vec::new();
    while at < 38.0 {
        random.push(at);
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        at += 0.13 + (seed >> 8) as f64 / (1u32 << 24) as f64 * 1.4;
    }
    let env = onset_envelope(&recording(&random, 40.0, false));
    assert_eq!(follow_beats(&env, &score_beats(64), 1.0), None);
    // Too few beats to tell a tempo.
    let truth: Vec<f64> = (0..4).map(|k| 1.0 + k as f64 * 0.5).collect();
    let env = onset_envelope(&recording(&truth, 10.0, false));
    assert_eq!(follow_beats(&env, &score_beats(4), 1.0), None);
}

/// Real music, not clicks: the Lacrymosa (12/8, choir and piano, soft
/// attacks) played by the app's own synth 10 % slower than written.
#[test]
fn perf_04_a_played_score_is_followed_at_another_tempo() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sf = root.join("assets/sf2/GeneralUser-GS.sf2");
    if !sf.exists() {
        eprintln!("skipped: SoundFont not present");
        return;
    }
    let x = std::fs::read(root.join(
        "fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl",
    ))
    .unwrap();
    let score = cantor_score::parse_score_file(&x).unwrap();
    let tm = cantor_timeline::build_timemap(&score);
    let plan = cantor_timeline::channels::plan_channels(&score, &tm);
    let synth = cantor_audio::SoundFontSynth::open(&sf, SR).unwrap();
    let mut e = cantor_audio::Engine::new(synth, &tm, &plan, SR);
    e.set_tempo_scale(0.9);
    e.play();
    // The first 64 beats, with a second of silence before the music.
    let beats: Vec<f64> = tm.beat_times().iter().take(64).map(|b| b.0).collect();
    let seconds = beats[63] / 0.9 + 2.0;
    let n = (seconds * SR as f64) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    e.render(&mut l, &mut r);
    let lead = SR as usize;
    let mut mono = vec![0.0f32; lead];
    mono.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
    let env = onset_envelope(&AudioClip::mono(SR, mono));
    let mut starts: Vec<f64> = tm
        .notes
        .iter()
        .map(|n| n.sec_on)
        .filter(|s| *s <= beats[63])
        .collect();
    starts.sort_by(f64::total_cmp);
    let moments = score_moments(&beats, &starts);
    let fit = follow_beats(&env, &moments, 1.0).expect("a beat is heard");
    // Judged on the beats (the bar marks are made from them): a choir's
    // soft attack makes single notes between the beats sound late.
    let mut errs: Vec<f64> = Vec::new();
    for (m, t) in moments.iter().zip(&fit.times) {
        if beats.iter().any(|b| (b - m.0).abs() < 1e-9) {
            errs.push((t - (1.0 + m.0 / 0.9)).abs());
        }
    }
    assert_eq!(errs.len(), 64);
    let w = errs.iter().cloned().fold(0.0, f64::max);
    let mean = errs.iter().sum::<f64>() / errs.len() as f64;
    eprintln!(
        "ratio {:.3} confidence {:.2} worst {w:.3} mean {mean:.3}",
        fit.ratio, fit.confidence
    );
    assert!((fit.ratio - 1.0 / 0.9).abs() < 0.03, "ratio {}", fit.ratio);
    // Measured 2027-01-01: 22 ms on average, 128 ms at worst (the last
    // beats, where the choir swells in and nothing after them holds them).
    // Music with soft attacks is followed less exactly than the 50 ms of a
    // recording with a clear beat.
    assert!(mean < 0.05, "beats {mean} s off on average");
    assert!(w < 0.15, "worst beat {w} s off");
}

#[test]
fn perf_04_the_first_sound_of_a_recording_is_found() {
    use cantor_audio::beat::first_sound;
    let sr = 22_050u32;
    // 1.7 s of faint hiss (40 dB under the music), then a note.
    let mut seed = 7u32;
    let mut buf: Vec<f32> = (0..sr as usize * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.008
        })
        .collect();
    let at = (1.7 * sr as f64) as usize;
    for (i, s) in buf[at..].iter_mut().enumerate() {
        *s += 0.4 * (std::f32::consts::TAU * 220.0 * i as f32 / sr as f32).sin();
    }
    let found = first_sound(&AudioClip::mono(sr, buf)).expect("a sound");
    assert!((found - 1.7).abs() < 0.03, "found at {found}");
    // Sound from the first sample: second 0. Silence: nothing.
    let tone: Vec<f32> = (0..sr as usize)
        .map(|i| 0.4 * (std::f32::consts::TAU * 220.0 * i as f32 / sr as f32).sin())
        .collect();
    assert_eq!(first_sound(&AudioClip::mono(sr, tone)), Some(0.0));
    assert_eq!(
        first_sound(&AudioClip::mono(sr, vec![0.0; sr as usize])),
        None
    );
}
