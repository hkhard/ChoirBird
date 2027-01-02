# Spotify as the recording (PERF-04): investigation

Investigated 2027-01-02 on the product owner's request: most Android users
have Spotify, not Apple Music. Can the score follow a Spotify song the way
it follows an Apple Music song, on Android and on iPhone and iPad? Reading
only: nothing was built or run. Background: `docs/spikes/recording-sync.md`.

## What the Apple Music path needs from a player

`app/src-tauri/src/apple_music.rs` drives any player through one small
trait (`Player`): `load(id)`, `state()` (time, rate, playing), `play_at`,
`pause`, `seek` and `rate`. The score follows the player's time through the
same `RecordingMap` as a file. A second player only has to fill in that
trait.

## Options

| | Option | Android | iPhone / iPad | Pick the song in our app | Tempo change | Blocker |
|---|---|---|---|---|---|---|
| A | Spotify's own SDK (App Remote: steers the Spotify app) | yes | yes | yes | no (podcasts only) | Spotify's rules and access tier, see below |
| B | Android's media session: follow whatever player is playing | yes | no such API | no (the singer starts it in Spotify) | no | Needs the "notification access" permission; not measured |
| C | Spotify's Android broadcasts (position and play state) | yes, read only | no | no | no | Off by default in Spotify; the singer must turn it on |
| D | The singer's own file (built, 1.2.13) | yes | yes | yes | yes | The singer must own the track as a file |
| E | Follow by microphone (listen to the room) | possible | possible | any source | no | Not built; speaker only, no headphones |

### A. Spotify's SDK

Technically it fits. The Android SDK's player API has play, pause, resume,
`seekTo(ms)` and a player state with `playbackPosition` in milliseconds,
`isPaused` and `playbackSpeed`; the iOS SDK mirrors it. So `load`, `state`,
`play_at`, `pause` and `seek` can be written. `rate` cannot: the only speed
call is `setPodcastPlaybackSpeed`. A Spotify song always plays at its own
tempo, so practising slower is out, and a recording at 115.5 against a score
at 116 has to be met by moving the parts' tempo, not the song's.

It also needs the Spotify app installed and signed in on the same device,
and Premium: Spotify's terms allow streaming through its platform only for
Premium subscribers.

The rules are the problem, not the code:

1. **Mixing with other audio is forbidden.** The Developer Terms (IV.3 in
   the numbering quoted on Spotify's forum) say Spotify content may not be
   mixed or overlapped "with any other audio content". Playing our parts on
   top of the song is exactly that.
2. **Synchronising with visual media is forbidden.** The Developer Policy
   says: "Do not synchronize any sound recordings with any visual media".
   It names film, video and slideshows "or similar content". A score with a
   moving cursor is not named; whether it is "similar" is Spotify's call.
3. **Access.** Since 2026-12-08 there are three tiers. Personal (the old
   Development Mode) serves the owner and five users added by hand, and the
   owner needs Premium. Business is open to any registered business after
   business verification and approval of the integration; the old demand
   for 250,000 monthly users is gone. New terms bind existing developers
   from 2027-01-07.

So a public ChoirBird with Spotify needs the firm (ROADMAP phase F) and an
approved Business application, and the application describes a use that
rule 1 forbids in plain words. Five users on the Personal tier is enough
for a private trial, not for a choir.

Apple's rules are looser here, which is why Apple Music was built: MusicKit
gives an in-app player with a rate, and its terms were accepted with the
risk written down in `recording-sync.md`.

### B. Android's media session (the realistic Android option)

Android lets an app that the user has given **notification access** list
the active media sessions (`MediaSessionManager.getActiveSessions` with an
enabled `NotificationListenerService`). Each session gives a
`MediaController`: play state, position with the time it was read, title
and artist, and transport controls (play, pause, `seekTo`).

- It works with Spotify, YouTube Music, Tidal or any other player, with no
  Spotify SDK, no Spotify account in our app and no developer agreement.
- The singer starts the song in Spotify (we can open a `spotify:` link kept
  with the score); ChoirBird then reads the position and makes the parts
  follow, and can pause and seek it.
- It fills `state`, `play_at` (seek, then play), `pause` and `seek`. No
  `load` by id beyond opening a link, and no `rate`.
- Costs: the permission screen is in system settings and reads as "allow
  ChoirBird to read all notifications", which is a hard ask and something
  Play review looks at; we would read media sessions only and say so.
- Unknown until measured: how true the reported position is on Spotify
  (the session reports a position and an update time; the delay to the
  speaker is not in it), and over Bluetooth.
- Rule 1 above is about Spotify's developer platform. This path does not
  use it, so we sign nothing with Spotify. A Spotify forum answer says
  Spotify still regards an app steering playback through Android's
  `MediaController` as a streaming app; that is an opinion without a
  contract behind it, but it shows where Spotify stands.

iPhone and iPad have nothing like this: an app cannot read another app's
playback position. On iOS, Spotify is option A or nothing.

### C. Spotify's broadcasts

The Spotify app for Android can send broadcasts with the track, play state
and position to any app. Spotify's page says the feature is off for new
users and cannot be turned on by another app ("Device Broadcast Status" in
Spotify's settings). Read only. Option B gives more with one permission.

### E. Follow by microphone

The bars of a recording are already found by listening (1.2.13). The same
matching on live microphone sound would follow any source: Spotify on a
speaker, a CD, a pianist. No service terms apply. It only works with the
music on a speaker, it is the largest piece of work here, and the result on
real choir recordings is not known.

## Recommendation

1. **Do not build on Spotify's SDK now** (Android or iOS). The terms forbid
   our use in plain words, and wide access needs a registered business.
2. **Android: try option B as a spike**, two days at most, on the Galaxy
   S10 with Spotify Premium: read the session, follow Uptown Funk, measure
   how far the cursor is from the beat at bars 1, 40 and 80. Keep it only
   if the error is steady (a fixed shift the singer can set, as with Apple
   Music) and within 100 ms after that. Name it for what it is: "Follow the
   music player on this phone".
3. **iOS: Spotify waits for the firm.** Then ask Spotify in writing whether
   a score that follows a song, with the parts sounding beside it, can be
   approved on the Business tier. Build only after a yes.
4. **Own file stays the path that works everywhere**, including slowing
   down.

## Not verified

- Nothing was run on a device. The SDK facts are from Spotify's published
  API pages; the Android facts from Android's documentation.
- The Developer Terms and Policy as updated 2026-12-08 were not read in
  full. The two clauses above are quoted from the Policy page and from
  Spotify's forum, and a December 2026 summary says both still stand;
  section numbers may have changed.
- No lawyer has read any of this (ROADMAP phase L).
- Play's review of the notification access permission for this use.
- Other services (Tidal, Deezer, YouTube Music) were not looked at one by
  one; option B would cover their Android apps without their SDKs.

Sources: developer.spotify.com (blog 2026-12-08, Web Playback SDK page,
Android media notifications), spotify.github.io/android-sdk (PlayerApi,
PlayerState), community.spotify.com, developer.android.com
(MediaSessionManager), TechCrunch 2026-02-06.
