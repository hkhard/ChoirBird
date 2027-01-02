# Playing a score along with the real recording (investigation, 2027-01-01)

Status 2027-01-01: the product owner answered (own file first, Apple Music
as an option in the app, the bar marks may be shared) and then asked for
Apple Music at once. Built: phase A (bar marks by tapping, for a file) and
phase C (a song from Apple Music on iPhone and iPad, through MediaPlayer's
`applicationQueuePlayer` instead of MusicKit for Swift, so no Swift and no
developer token). Phase B is built in a simpler form than planned below:
the score's beats and note starts are laid over the onsets of the recording
from one tapped bar (`crates/audio/src/beat.rs`), not pitch profiles with
time warping. It is tested on synthetic recordings only; the measurement on
5 real recordings asked for below is still to do.
Phase C has not run on a device: see `docs/IMPLEMENTATION_PLAN.md` for what
is not verified. The text below is the investigation as it was written.

## The wish

Open a score (example: "Uptown funk", 3 parts, 101 bars in 4/4, 3 repeat or
ending marks) and hear the actual performance from Spotify or Apple Music
in the background, through the mixer, with the cursor and the parts in step
with it.

## What the app has today (PERF-04)

- `crates/audio/src/backing.rs`: decodes WAV, FLAC, MP3 and AAC, plays the
  clip on its own mixer channel, and time-stretches it without pitch change.
- A track has one offset against the score clock and page-turn markers
  (`TrackPanel.svelte`).
- So a recording in strict tempo already works once the offset and the
  score tempo are right. A recording that breathes (rubato, a live take, a
  fermata) drifts, because there is no bar-to-time map.

## What the streaming services allow

| | Spotify | Apple Music (MusicKit) |
|---|---|---|
| Raw audio to our mixer | No | No (DRM) |
| Our volume, mute, solo, time-stretch | No | No (rate can be set, volume cannot) |
| Play and seek from our app | Yes, Premium only | Yes, subscribers only |
| Read the play position | Yes | Yes (`playbackTime`) |
| Showing a score in time with it | Forbidden: Developer Policy III.6 (no synchronizing recordings with visual media) | Not forbidden in the same words; needs a legal read of the MusicKit terms and guideline 4.5.2 |
| Playing our parts on top | Forbidden: Developer Policy III.7 (no mixing or overlapping with other audio) | Technically possible (two audio sources on the device); same legal read |
| Reach | New apps: 5 users until Spotify grants more | Every subscriber, but Apple devices only |
| Offline (DATA-01) | No | No |

Sources: Spotify Developer Policy (https://developer.spotify.com/policy),
Apple MusicKit documentation
(https://developer.apple.com/documentation/musickit/musicplayer) and the
MusicKit developer forum.

Conclusion:

- **Spotify is out.** Both things the feature does are named as forbidden.
- **Apple Music can only be a remote control.** The recording would play
  beside our mixer, not through it. The cursor could follow its clock. It
  would work on iPhone, iPad and Mac only, needs the network and a
  subscription, and needs a native Swift plugin.
- **Only a file the singer has on the device can go through the mixer.**
  That path exists.

## The real gap: alignment

Whatever the source, the score needs to know when each bar sounds in the
recording. Today there is one number (the offset). The plan is a list of
anchors, `(bar, beat) -> seconds in the recording`, with straight lines
between them.

By the architecture rule, this belongs in `cantor_timeline`: a recording
map beside the `Timemap`, so that every consumer (cursor, page turns, the
parts, loops) asks the same clock. No other code computes times.

Repeats are handled by the `Timemap` already (it unrolls them), so anchors
are set on the played order of bars, not the printed one. A recording with
a different form from the score (an extra chorus, a cut) cannot be aligned;
the app should say so instead of drifting.

## Plan

### Phase A: anchors by tapping (small)

1. `cantor_timeline`: `RecordingMap` (anchors, score time to track time and
   back, strictly increasing, tests named `perf_04_…`).
2. Engine: when a track has a map, the recording is the master clock at
   tempo 1, and the parts follow it bar by bar. With the tempo control the
   recording is stretched as today and the map is scaled.
3. UI, in the track panel: "Tap along". The recording plays, the singer
   taps once per bar (or only where the tempo changes), and can nudge an
   anchor afterwards. Two anchors (first and last bar) are enough for a
   steady pop recording such as this one.
4. The map is stored with the track in the score's settings and travels
   with a folder choir, so a conductor can do it once for everyone. The
   audio file itself is never shared by the app.

Checks: a synthetic clip with a known tempo curve, where the cursor's bar
is within 50 ms of the true bar at every anchor and within 100 ms between
them; the UI harness step taps anchors and reads the playing bar.

### Phase B: find the anchors automatically (medium)

1. Render the score to a pitch-class profile per frame (from the
   `Timemap`, no audio needed), compute the same from the recording, and
   align the two with dynamic time warping. All on the device.
2. Output is the same anchor list as phase A, shown for review, editable
   by tapping.
3. Measure before keeping: the share of bars within 100 ms on at least 5
   recordings we may use for tests (own recordings or public domain).
   Keep it only if that share is above 90 %.

Risk: an arrangement for 3 voices and a full-band recording share harmony
but not texture, so this may need the tap anchors as a starting guess.

### Phase C: Apple Music as the source (large, optional)

Only after a legal read of the MusicKit terms. A Swift plugin plays the
song with `ApplicationMusicPlayer`; the score follows its `playbackTime`
through the same `RecordingMap`. No mixer strip, no solo or mute of the
recording, no tempo change we can rely on, and the measured start lag
(a few hundred ms) must be calibrated. Not for Windows or Android.

## Recommendation

Build phase A, then measure phase B. Leave phase C until A and B are in
use and someone has read the MusicKit terms. Do not build for Spotify.
(Looked at again 2027-01-02, with an Android path that needs no Spotify
agreement: `docs/spikes/spotify.md`.)

For the singer this means: buy or otherwise own the track as a file, add
it as the score's backing track, tap along once. Then it plays through the
mixer with its own volume, with the cursor, the page turns and the parts
in step, and it can be slowed down without changing pitch.

## Not verified

- The MusicKit rows are from Apple's documentation and forum posts, not
  from a test on a device.
- No legal reading of either service's terms has been done by a lawyer.
- "Uptown funk" was only counted (parts, bars, repeats); it was not
  aligned with any recording.

## Questions for the product owner

1. Is "a file you own, aligned by tapping, then automatically" an
   acceptable first version, with Apple Music as a later option?
2. May a conductor share the anchor map (not the audio) with the choir?
