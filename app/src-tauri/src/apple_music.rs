//! PERF-04: a song from Apple Music as the recording a score follows
//! (docs/spikes/recording-sync.md, phase C). iPhone and iPad only.
//!
//! Apple Music is protected: the app never gets the sound. The system's
//! player (`MPMusicPlayerController.applicationQueuePlayer`) plays the song
//! beside our mixer, and this module keeps the two in step:
//!
//! * The singer picks the song with the system's media picker. Only its
//!   store id, title, artist and length are kept (in `<stem>.track.json`).
//! * [`Follower`] (pure, tested on every platform) decides four times a
//!   second what to do: start or pause the player with the engine, move the
//!   player when the singer jumps in the score, and otherwise move the
//!   engine to the player, because the recording is the clock.
//! * The bar marks (`Timemap::following`) are the same as for a file.
//!
//! The app itself makes no network call: the system player streams the
//! song, and needs the singer's Apple Music subscription.

use serde::{Deserialize, Serialize};

/// The song chosen for a score.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Song {
    /// Apple Music catalogue id: the same on every device, so a shared
    /// folder can carry it. Each singer plays it from their own subscription.
    pub store_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub duration_sec: f64,
}

/// What the engine is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eng {
    pub playing: bool,
    /// Score seconds.
    pub position: f64,
    pub tempo: f64,
}

/// What the system player is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ply {
    pub playing: bool,
    /// Seconds into the song.
    pub time: f64,
    pub rate: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Start the player at this second of the song.
    PlayAt(f64),
    Pause,
    /// The singer jumped in the score: move the player there.
    SeekPlayer(f64),
    /// The engine drifted from the recording: move the engine.
    SeekEngine(f64),
    /// Play the song at the engine's tempo.
    Rate(f64),
}

/// The engine may be this far from the recording before it is moved.
pub const DRIFT_SEC: f64 = 0.08;
/// A change of position larger than this in one step is a jump by the
/// singer (a seek, a loop), not drift.
pub const JUMP_SEC: f64 = 0.5;
/// After asking the player to start, give it this long to get going (it
/// may have to fetch the song) before asking again.
pub const START_WAIT_SEC: f64 = 3.0;

/// Keeps the system player and the engine in step. Call [`Follower::step`]
/// a few times a second.
#[derive(Debug, Default)]
pub struct Follower {
    /// Engine position at the last step while both were playing.
    last: Option<f64>,
    /// Seconds left to wait for the player to start.
    wait: f64,
    /// Engine position at the last step while it said it was playing.
    seen: Option<f64>,
}

impl Follower {
    /// `dt`: seconds since the last step. `offset`: the song's second at
    /// score second 0. `length`: the song's length (0: unknown).
    pub fn step(&mut self, dt: f64, eng: Eng, ply: Ply, offset: f64, length: f64) -> Vec<Act> {
        let want = eng.position + offset;
        let in_song = want >= 0.0 && (length <= 0.0 || want < length);
        // During the count-in the engine says it plays but stands still:
        // the song waits until the score really moves.
        let moving = self.seen.is_some_and(|s| (eng.position - s).abs() > 1e-6);
        self.seen = eng.playing.then_some(eng.position);
        if !eng.playing || !in_song || !moving {
            // Paused, counting in, before the song begins or after its end.
            self.last = None;
            self.wait = 0.0;
            return if ply.playing {
                vec![Act::Pause]
            } else {
                vec![]
            };
        }
        if !ply.playing {
            self.last = None;
            self.wait -= dt;
            if self.wait > 0.0 {
                return vec![];
            }
            self.wait = START_WAIT_SEC;
            return vec![Act::PlayAt(want)];
        }
        self.wait = 0.0;
        let mut acts = Vec::new();
        if (ply.rate - eng.tempo).abs() > 0.01 {
            acts.push(Act::Rate(eng.tempo));
        }
        let jumped = self
            .last
            .is_some_and(|last| (eng.position - (last + dt * eng.tempo)).abs() > JUMP_SEC);
        if jumped {
            acts.push(Act::SeekPlayer(want));
            self.last = Some(eng.position);
        } else if (ply.time - want).abs() > DRIFT_SEC {
            let to = (ply.time - offset).max(0.0);
            acts.push(Act::SeekEngine(to));
            self.last = Some(to);
        } else {
            self.last = Some(eng.position);
        }
        acts
    }
}

/// The song and its place against the score, for the open score.
#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub song: Song,
    pub offset_sec: f64,
}

#[cfg(target_os = "ios")]
mod imp {
    use super::{Act, Current, Eng, Follower, Ply, Song};
    use crate::remote::SharedEngine;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
    use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::{NSArray, NSString};
    use objc2_media_player::{
        MPMediaItemCollection, MPMediaLibrary, MPMediaLibraryAuthorizationStatus, MPMediaPlayback,
        MPMusicPlaybackState, MPMusicPlayerController,
    };
    use objc2_ui_kit::{UIApplication, UIViewController};
    use std::cell::RefCell;
    use std::sync::mpsc::Sender;
    use std::sync::Mutex;
    use tauri::Manager;

    /// What the picker answers: the song, nothing (cancelled), or why not.
    pub type Picked = Result<Option<Song>, String>;

    pub struct Ivars {
        reply: RefCell<Option<Sender<Picked>>>,
    }

    fn dismiss(picker: &AnyObject) {
        let none: Option<&block2::DynBlock<dyn Fn()>> = None;
        unsafe {
            let _: () = msg_send![picker, dismissViewControllerAnimated: true, completion: none];
        }
    }

    define_class!(
        // MPMediaPickerControllerDelegate (the binding has no trait for it:
        // the picker asks with respondsToSelector).
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "CantorMediaPickerDelegate"]
        #[ivars = Ivars]
        pub struct PickerDelegate;

        unsafe impl NSObjectProtocol for PickerDelegate {}

        impl PickerDelegate {
            #[unsafe(method(mediaPicker:didPickMediaItems:))]
            fn picked(&self, picker: &AnyObject, items: &MPMediaItemCollection) {
                let song = unsafe {
                    items.items().firstObject().map(|item| Song {
                        store_id: item.playbackStoreID().to_string(),
                        title: item.title().map(|s| s.to_string()).unwrap_or_default(),
                        artist: item.artist().map(|s| s.to_string()).unwrap_or_default(),
                        duration_sec: item.playbackDuration(),
                    })
                };
                dismiss(picker);
                let answer = match song {
                    // A song copied in from a computer has no catalogue id
                    // and cannot be played by id.
                    Some(s) if s.store_id.is_empty() || s.store_id == "0" => {
                        Err("not-apple-music".to_string())
                    }
                    other => Ok(other),
                };
                if let Some(tx) = self.ivars().reply.borrow_mut().take() {
                    let _ = tx.send(answer);
                }
            }

            #[unsafe(method(mediaPickerDidCancel:))]
            fn cancelled(&self, picker: &AnyObject) {
                dismiss(picker);
                if let Some(tx) = self.ivars().reply.borrow_mut().take() {
                    let _ = tx.send(Ok(None));
                }
            }
        }
    );

    thread_local! {
        // The picker holds its delegate weakly: keep it alive here.
        static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
    }

    /// Ask for access to the music library (the system asks the singer the
    /// first time), then answer on `reply`.
    pub fn authorize(reply: Sender<bool>) {
        let block = block2::RcBlock::new(move |status: MPMediaLibraryAuthorizationStatus| {
            let _ = reply.send(status == MPMediaLibraryAuthorizationStatus::Authorized);
        });
        unsafe { MPMediaLibrary::requestAuthorization(&block) };
    }

    /// Show the system's media picker (songs, also those in the cloud).
    pub fn present(reply: Sender<Picked>) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("picker must run on the main thread")?;
        let delegate: Retained<PickerDelegate> = {
            let this = mtm.alloc::<PickerDelegate>().set_ivars(Ivars {
                reply: RefCell::new(Some(reply)),
            });
            unsafe { msg_send![super(this), init] }
        };
        let class = AnyClass::get(c"MPMediaPickerController").ok_or("no media picker")?;
        let picker: Retained<UIViewController> = unsafe {
            let alloc: objc2::rc::Allocated<UIViewController> = msg_send![class, alloc];
            // MPMediaTypeMusic = 1.
            let picker: Retained<UIViewController> = msg_send![alloc, initWithMediaTypes: 1usize];
            let _: () = msg_send![&*picker, setShowsCloudItems: true];
            let _: () = msg_send![&*picker, setAllowsPickingMultipleItems: false];
            let _: () = msg_send![&*picker, setDelegate: &*delegate];
            picker
        };
        let app = UIApplication::sharedApplication(mtm);
        #[allow(deprecated)]
        let window = app.keyWindow().ok_or("no window")?;
        let mut top = window.rootViewController().ok_or("no view controller")?;
        while let Some(next) = top.presentedViewController() {
            top = next;
        }
        top.presentViewController_animated_completion(&picker, true, None);
        DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
        Ok(())
    }

    /// The song of the open score (None: no Apple Music song).
    static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

    pub fn set_current(c: Option<Current>) {
        *crate::guard::lock(&CURRENT) = c;
    }

    /// The singer typed another start in the recording.
    pub fn set_offset(offset_sec: f64) {
        if let Some(c) = crate::guard::lock(&CURRENT).as_mut() {
            c.offset_sec = offset_sec;
        }
    }

    struct Live {
        /// The store id the player's queue holds.
        loaded: Option<String>,
        follower: Follower,
    }

    thread_local! {
        static LIVE: RefCell<Live> = const {
            RefCell::new(Live { loaded: None, follower: Follower { last: None, wait: 0.0, seen: None } })
        };
    }

    fn player() -> Retained<MPMusicPlayerController> {
        unsafe { Retained::into_super(MPMusicPlayerController::applicationQueuePlayer()) }
    }

    /// One step on the main thread: load the song if it changed, read both
    /// sides, and do what the follower says.
    fn tick(engines: &SharedEngine, dt: f64) {
        let current = crate::guard::lock(&CURRENT).clone();
        LIVE.with(|live| {
            let mut live = live.borrow_mut();
            let Some(cur) = current else {
                if live.loaded.take().is_some() {
                    unsafe { player().pause() };
                    live.follower = Follower::default();
                }
                return;
            };
            let p = player();
            if live.loaded.as_deref() != Some(cur.song.store_id.as_str()) {
                unsafe {
                    let ids =
                        NSArray::from_retained_slice(&[NSString::from_str(&cur.song.store_id)]);
                    p.setQueueWithStoreIDs(&ids);
                    p.prepareToPlay();
                }
                live.loaded = Some(cur.song.store_id.clone());
                live.follower = Follower::default();
            }
            let Some(engine) = crate::guard::lock(engines).clone() else {
                return;
            };
            let eng = {
                let e = crate::guard::lock(&engine);
                Eng {
                    playing: e.is_playing(),
                    position: e.position(),
                    tempo: e.tempo_scale(),
                }
            };
            let ply = unsafe {
                Ply {
                    playing: p.playbackState() == MPMusicPlaybackState::Playing,
                    time: p.currentPlaybackTime(),
                    rate: p.currentPlaybackRate() as f64,
                }
            };
            let acts = live
                .follower
                .step(dt, eng, ply, cur.offset_sec, cur.song.duration_sec);
            for act in acts {
                unsafe {
                    match act {
                        Act::PlayAt(t) => {
                            p.setCurrentPlaybackTime(t);
                            p.play();
                        }
                        Act::Pause => p.pause(),
                        Act::SeekPlayer(t) => p.setCurrentPlaybackTime(t),
                        Act::SeekEngine(s) => crate::guard::lock(&engine).seek(s),
                        Act::Rate(r) => p.setCurrentPlaybackRate(r as f32),
                    }
                }
            }
        });
    }

    /// Start the thread that keeps the player in step (once, at launch). It
    /// does nothing while no score has an Apple Music song.
    pub fn start(app: tauri::AppHandle) {
        std::thread::spawn(move || {
            let step = std::time::Duration::from_millis(250);
            let mut idle = true;
            loop {
                std::thread::sleep(step);
                let has = crate::guard::lock(&CURRENT).is_some();
                // One more step after the song is gone, to pause the player.
                if !has && idle {
                    continue;
                }
                idle = !has;
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let engines = handle.state::<SharedEngine>();
                    tick(&engines, step.as_secs_f64());
                });
            }
        });
    }
}

#[cfg(target_os = "ios")]
pub use imp::{authorize, present, set_current, set_offset, start, Picked};

/// Other platforms have no Apple Music player: nothing to keep in step.
#[cfg(not(target_os = "ios"))]
pub fn set_current(_c: Option<Current>) {}
#[cfg(not(target_os = "ios"))]
pub fn set_offset(_offset_sec: f64) {}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 0.25;
    /// A follower that has already seen the engine move (past any count-in).
    fn moving() -> Follower {
        Follower {
            seen: Some(-1.0),
            ..Default::default()
        }
    }
    fn eng(playing: bool, position: f64) -> Eng {
        Eng {
            playing,
            position,
            tempo: 1.0,
        }
    }
    fn ply(playing: bool, time: f64) -> Ply {
        Ply {
            playing,
            time,
            rate: 1.0,
        }
    }

    #[test]
    fn perf_04_apple_music_starts_and_pauses_with_the_score() {
        let mut f = Follower::default();
        // Nothing plays: nothing to do.
        assert_eq!(
            f.step(STEP, eng(false, 3.0), ply(false, 0.0), 2.0, 200.0),
            vec![]
        );
        // Play is pressed: the song waits for the score to move (count-in).
        assert_eq!(
            f.step(STEP, eng(true, 3.0), ply(false, 0.0), 2.0, 200.0),
            vec![]
        );
        // The score moves, at second 3.1: the song starts at 3.1 + 2.
        assert_eq!(
            f.step(STEP, eng(true, 3.1), ply(false, 0.0), 2.0, 200.0),
            vec![Act::PlayAt(5.1)]
        );
        // The player is still getting the song: it is not asked again ...
        assert_eq!(
            f.step(STEP, eng(true, 3.25), ply(false, 0.0), 2.0, 200.0),
            vec![]
        );
        // ... until it has had its time.
        let mut asked = 0;
        for i in 0..12 {
            let pos = 3.5 + i as f64 * STEP;
            asked += f
                .step(STEP, eng(true, pos), ply(false, 0.0), 2.0, 200.0)
                .len();
        }
        assert_eq!(asked, 1);
        // The score pauses: so does the song.
        assert_eq!(
            f.step(STEP, eng(false, 7.0), ply(true, 9.0), 2.0, 200.0),
            vec![Act::Pause]
        );
    }

    #[test]
    fn perf_04_apple_music_is_the_clock_the_engine_follows() {
        let mut f = moving();
        // In step within the bound: leave both alone.
        assert_eq!(
            f.step(STEP, eng(true, 10.0), ply(true, 12.05), 2.0, 200.0),
            vec![]
        );
        // The player started late (it had to fetch the song): the engine is
        // 0.4 s ahead of the recording and is moved back to it.
        assert_eq!(
            f.step(STEP, eng(true, 10.25), ply(true, 11.85), 2.0, 200.0),
            vec![Act::SeekEngine(9.85)]
        );
        // From there on they agree again.
        assert_eq!(
            f.step(STEP, eng(true, 10.1), ply(true, 12.1), 2.0, 200.0),
            vec![]
        );
    }

    #[test]
    fn perf_04_apple_music_jumps_when_the_singer_jumps() {
        let mut f = moving();
        assert_eq!(
            f.step(STEP, eng(true, 10.0), ply(true, 12.0), 2.0, 200.0),
            vec![]
        );
        // The singer taps a bar 30 s on: the song goes there, the engine stays.
        assert_eq!(
            f.step(STEP, eng(true, 40.0), ply(true, 12.25), 2.0, 200.0),
            vec![Act::SeekPlayer(42.0)]
        );
        // The player has not landed yet: that is not a second jump, and the
        // recording is the clock again.
        assert_eq!(
            f.step(STEP, eng(true, 40.25), ply(true, 42.0), 2.0, 200.0),
            vec![Act::SeekEngine(40.0)]
        );
    }

    #[test]
    fn perf_04_apple_music_plays_at_the_tempo_of_the_score() {
        let mut f = moving();
        let slow = Eng {
            playing: true,
            position: 10.0,
            tempo: 0.8,
        };
        assert_eq!(
            f.step(STEP, slow, ply(true, 12.0), 2.0, 200.0),
            vec![Act::Rate(0.8)]
        );
        // At the right rate, and 0.2 s of score later: nothing to do.
        let next = Eng {
            position: 10.2,
            ..slow
        };
        let at_rate = Ply {
            playing: true,
            time: 12.2,
            rate: 0.8,
        };
        assert_eq!(f.step(STEP, next, at_rate, 2.0, 200.0), vec![]);
    }

    #[test]
    fn perf_04_apple_music_is_silent_outside_the_song() {
        let mut f = moving();
        // The score starts 4 s before the recording does (offset -4).
        assert_eq!(
            f.step(STEP, eng(true, 1.0), ply(false, 0.0), -4.0, 200.0),
            vec![]
        );
        assert_eq!(
            f.step(STEP, eng(true, 4.0), ply(false, 0.0), -4.0, 200.0),
            vec![Act::PlayAt(0.0)]
        );
        // Past the end of the song the player is stopped, not restarted.
        assert_eq!(
            f.step(STEP, eng(true, 205.0), ply(true, 199.9), -4.0, 200.0),
            vec![Act::Pause]
        );
        assert_eq!(
            f.step(STEP, eng(true, 206.0), ply(false, 0.0), -4.0, 200.0),
            vec![]
        );
    }

    #[test]
    fn perf_04_apple_music_waits_through_the_count_in() {
        let mut f = Follower::default();
        // A bar of count-in: the engine says it plays, at second 0, for 2 s.
        for _ in 0..8 {
            assert_eq!(
                f.step(STEP, eng(true, 0.0), ply(false, 0.0), 1.0, 200.0),
                vec![]
            );
        }
        // The music begins: so does the song, at its own start of bar 1.
        assert_eq!(
            f.step(STEP, eng(true, 0.2), ply(false, 0.0), 1.0, 200.0),
            vec![Act::PlayAt(1.2)]
        );
    }

    #[test]
    fn perf_04_apple_music_song_is_stored_by_its_catalogue_id() {
        let s: Song = serde_json::from_str(r#"{"store_id":"1440818588"}"#).unwrap();
        assert_eq!(s.store_id, "1440818588");
        assert_eq!(s.title, "");
        let back: Song = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
