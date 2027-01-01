//! PERF-04: a song from Apple Music as the recording a score follows
//! (docs/spikes/recording-sync.md, phase C). iPhone and iPad only.
//!
//! Apple Music is protected: the app never gets the sound. The system's
//! player (`MPMusicPlayerController.applicationQueuePlayer`) plays the song
//! beside our mixer, and this module keeps the two in step:
//!
//! * The singer picks the song with the system's media picker. Only its
//!   store id, title, artist and length are kept (in `<stem>.track.json`).
//! * [`Follower`] (pure, tested on every platform) decides ten times a
//!   second what to do: start or pause the player with the engine, make the
//!   engine wait until the song really sounds, move the player when the
//!   singer jumps in the score, and otherwise move the engine to the
//!   player, because the recording is the clock.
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
    /// The album, to tell recordings of the same piece apart when choosing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub album: String,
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
    /// The count-in is sounding: the music has not begun.
    pub counting: bool,
    /// The engine waits for the song (`Act::Hold`): it says it plays, but
    /// its clock stands still and it is silent.
    pub held: bool,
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
    /// Make the engine wait for the song (true) or go on (false).
    Hold(bool),
}

/// The engine may be this far from the recording before it is moved.
pub const DRIFT_SEC: f64 = 0.08;
/// A change of position larger than this in one step is a jump by the
/// singer (a seek, a loop), not drift.
pub const JUMP_SEC: f64 = 0.5;
/// After asking the player to start, give it this long to get going (it
/// may have to fetch the song) before asking again.
pub const START_WAIT_SEC: f64 = 3.0;
/// The engine waits this long for the song. After that the parts play
/// without it (no network, no subscription), and join it if it comes.
pub const GIVE_UP_SEC: f64 = 10.0;
/// The player's clock has moved when it is this far past the last reading.
const MOVED_SEC: f64 = 0.01;

/// Keeps the system player and the engine in step. Call [`Follower::step`]
/// several times a second.
///
/// The start is the hard part: the player takes a moment to sound after it
/// is asked (tenths of a second, more when it must fetch the song). So the
/// engine is held until the player's clock really moves, and then goes on
/// from exactly where the song is. The song is the clock from there on.
#[derive(Debug, Default)]
pub struct Follower {
    /// Engine position at the last step while both were playing.
    last: Option<f64>,
    /// Seconds left before the player is asked to start again.
    wait: f64,
    /// Seconds the engine has been held for the player.
    held_for: f64,
    /// The player's time at the last step while the engine was held.
    ply_seen: Option<f64>,
    /// The player did not start in time: play on without it.
    gave_up: bool,
}

impl Follower {
    pub const fn new() -> Self {
        Follower {
            last: None,
            wait: 0.0,
            held_for: 0.0,
            ply_seen: None,
            gave_up: false,
        }
    }

    /// `dt`: seconds since the last step. `offset`: the song's second at
    /// score second 0. `length`: the song's length (0: unknown).
    pub fn step(&mut self, dt: f64, eng: Eng, ply: Ply, offset: f64, length: f64) -> Vec<Act> {
        let want = eng.position + offset;
        let in_song = want >= 0.0 && (length <= 0.0 || want < length);
        if !eng.playing || !in_song || eng.counting {
            // Paused, counting in, before the song begins or after its end:
            // the song is silent and the engine is not kept waiting.
            self.last = None;
            self.wait = 0.0;
            self.held_for = 0.0;
            self.ply_seen = None;
            if !eng.playing {
                self.gave_up = false;
            }
            let mut acts = Vec::new();
            if eng.held {
                acts.push(Act::Hold(false));
            }
            if ply.playing {
                acts.push(Act::Pause);
            }
            return acts;
        }
        if eng.held {
            // Waiting for the song to sound.
            let moved = self
                .ply_seen
                .is_some_and(|seen| ply.time > seen + MOVED_SEC);
            self.ply_seen = ply.playing.then_some(ply.time);
            if ply.playing && moved {
                if (ply.time - want).abs() > JUMP_SEC * 4.0 {
                    // It plays, but somewhere else (its old place): move it.
                    self.ply_seen = None;
                    return vec![Act::SeekPlayer(want)];
                }
                // It sounds: the engine goes on from where the song is.
                let to = (ply.time - offset).max(0.0);
                self.last = Some(to);
                self.held_for = 0.0;
                self.ply_seen = None;
                let mut acts = Vec::new();
                if (ply.rate - eng.tempo).abs() > 0.01 {
                    acts.push(Act::Rate(eng.tempo));
                }
                acts.push(Act::SeekEngine(to));
                acts.push(Act::Hold(false));
                return acts;
            }
            self.held_for += dt;
            if self.held_for > GIVE_UP_SEC {
                self.gave_up = true;
                self.held_for = 0.0;
                return vec![Act::Hold(false)];
            }
            self.wait -= dt;
            if self.wait > 0.0 {
                return vec![];
            }
            self.wait = START_WAIT_SEC;
            return vec![Act::PlayAt(want)];
        }
        if !ply.playing {
            self.last = None;
            if self.gave_up {
                return vec![];
            }
            // The song is to sound and does not: wait for it.
            self.held_for = 0.0;
            self.ply_seen = None;
            self.wait = START_WAIT_SEC;
            return vec![Act::Hold(true), Act::PlayAt(want)];
        }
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

/// What both Apple players share: the song of the open score, and the step
/// that keeps the player and the engine together.
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod live {
    use super::{Act, Current, Eng, Follower, Ply};
    use crate::remote::SharedEngine;
    use std::sync::Mutex;

    /// The song of the open score (None: no Apple Music song).
    static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

    pub fn has_current() -> bool {
        crate::guard::lock(&CURRENT).is_some()
    }

    pub fn set_current(c: Option<Current>) {
        *crate::guard::lock(&CURRENT) = c;
    }

    /// The singer set another start in the recording.
    pub fn set_offset(offset_sec: f64) {
        if let Some(c) = crate::guard::lock(&CURRENT).as_mut() {
            c.offset_sec = offset_sec;
        }
    }

    /// Play was pressed. With a song for this score the engine waits from
    /// the first sample, so that not even a tenth of a second of the parts
    /// is heard before the song. The follower lets it go (`Act::Hold`).
    /// Not with a count-in: the clicks come first, and the follower holds
    /// the engine when they are done.
    pub fn on_play<S: cantor_audio::Synth>(engine: &mut cantor_audio::Engine<S>) {
        if has_current() && !engine.count_in() {
            engine.set_hold(true);
        }
    }

    /// A player of Apple Music songs: MediaPlayer on iPhone and iPad,
    /// MusicKit on the Mac.
    pub trait Player {
        /// Put the song with this catalogue id in the player.
        fn load(&self, store_id: &str);
        fn state(&self) -> Ply;
        fn play_at(&self, second: f64);
        fn pause(&self);
        fn seek(&self, second: f64);
        fn rate(&self, rate: f64);
    }

    pub struct Live {
        /// The store id the player's queue holds.
        loaded: Option<String>,
        follower: Follower,
    }

    impl Live {
        pub const fn new() -> Self {
            Live {
                loaded: None,
                follower: Follower::new(),
            }
        }
    }

    /// One step: load the song if it changed, read both sides, and do what
    /// the follower says.
    pub fn tick<P: Player>(live: &mut Live, p: &P, engines: &SharedEngine, dt: f64) {
        let current = crate::guard::lock(&CURRENT).clone();
        let Some(cur) = current else {
            if live.loaded.take().is_some() {
                p.pause();
                live.follower = Follower::default();
                // An engine that waited for the song goes on without it.
                if let Some(engine) = crate::guard::lock(engines).clone() {
                    crate::guard::lock(&engine).set_hold(false);
                }
            }
            return;
        };
        if live.loaded.as_deref() != Some(cur.song.store_id.as_str()) {
            p.load(&cur.song.store_id);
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
                counting: e.counting_in(),
                held: e.is_held(),
            }
        };
        let acts = live
            .follower
            .step(dt, eng, p.state(), cur.offset_sec, cur.song.duration_sec);
        for act in acts {
            match act {
                Act::PlayAt(t) => p.play_at(t),
                Act::Pause => p.pause(),
                Act::SeekPlayer(t) => p.seek(t),
                Act::SeekEngine(s) => crate::guard::lock(&engine).seek(s),
                Act::Rate(r) => p.rate(r),
                Act::Hold(on) => crate::guard::lock(&engine).set_hold(on),
            }
        }
    }
}

#[cfg(target_os = "ios")]
mod imp {
    use super::{live, Ply, Song};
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
                        album: String::new(),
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

    thread_local! {
        static LIVE: RefCell<live::Live> = const { RefCell::new(live::Live::new()) };
    }

    fn player() -> Retained<MPMusicPlayerController> {
        unsafe { Retained::into_super(MPMusicPlayerController::applicationQueuePlayer()) }
    }

    /// The system's application queue player (main thread only).
    struct System;

    impl live::Player for System {
        fn load(&self, store_id: &str) {
            let p = player();
            unsafe {
                let ids = NSArray::from_retained_slice(&[NSString::from_str(store_id)]);
                p.setQueueWithStoreIDs(&ids);
                p.prepareToPlay();
            }
        }
        fn state(&self) -> Ply {
            let p = player();
            unsafe {
                Ply {
                    playing: p.playbackState() == MPMusicPlaybackState::Playing,
                    time: p.currentPlaybackTime(),
                    rate: p.currentPlaybackRate() as f64,
                }
            }
        }
        fn play_at(&self, second: f64) {
            let p = player();
            unsafe {
                p.setCurrentPlaybackTime(second);
                p.play();
            }
        }
        fn pause(&self) {
            unsafe { player().pause() }
        }
        fn seek(&self, second: f64) {
            unsafe { player().setCurrentPlaybackTime(second) }
        }
        fn rate(&self, rate: f64) {
            unsafe { player().setCurrentPlaybackRate(rate as f32) }
        }
    }

    /// Start the thread that keeps the player in step (once, at launch). It
    /// does nothing while no score has an Apple Music song. The player is
    /// used on the main thread.
    pub fn start(app: tauri::AppHandle) {
        std::thread::spawn(move || {
            // Ten times a second: the start is as exact as this step.
            let step = std::time::Duration::from_millis(100);
            let mut idle = true;
            loop {
                std::thread::sleep(step);
                let has = live::has_current();
                // One more step after the song is gone, to pause the player.
                if !has && idle {
                    continue;
                }
                idle = !has;
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let engines = handle.state::<SharedEngine>();
                    LIVE.with(|l| {
                        live::tick(&mut l.borrow_mut(), &System, &engines, step.as_secs_f64())
                    });
                });
            }
        });
    }
}

/// The Mac: MusicKit's player through the Swift bridge (swift/MusicBridge).
#[cfg(target_os = "macos")]
mod imp {
    use super::{live, Ply, Song};
    use crate::remote::SharedEngine;
    use std::ffi::{c_char, CStr, CString};
    use tauri::Manager;

    extern "C" {
        fn cb_music_available() -> bool;
        fn cb_music_authorize() -> i32;
        fn cb_music_search(term: *const c_char) -> *mut c_char;
        fn cb_music_free(p: *mut c_char);
        fn cb_music_load(id: *const c_char) -> i32;
        fn cb_music_state(playing: *mut bool, time: *mut f64, rate: *mut f64);
        fn cb_music_play_at(second: f64);
        fn cb_music_pause();
        fn cb_music_seek(second: f64);
        fn cb_music_rate(rate: f64);
    }

    /// MusicKit's player exists on this macOS (14 and later).
    pub fn available() -> bool {
        unsafe { cb_music_available() }
    }

    /// Ask for access to Apple Music (the system asks the first time).
    /// Waits for the answer: not for the main thread.
    pub fn authorize() -> bool {
        unsafe { cb_music_authorize() == 1 }
    }

    /// Songs in the Apple Music catalogue that match `term`. Waits for the
    /// answer: not for the main thread.
    pub fn search(term: &str) -> Result<Vec<Song>, String> {
        let term = CString::new(term).map_err(|e| e.to_string())?;
        let answer = unsafe {
            let p = cb_music_search(term.as_ptr());
            if p.is_null() {
                return Err("no answer".into());
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            cb_music_free(p);
            s
        };
        super::parse_search(&answer)
    }

    /// Whether this Mac can play the song: it is put in the player and got
    /// ready. Not when the Mac is not signed in to Apple Music, has no
    /// subscription or is not authorised for the account; MusicKit does not
    /// say which. Waits for the answer: not for the main thread.
    pub fn can_play(store_id: &str) -> bool {
        match CString::new(store_id) {
            Ok(id) => unsafe { cb_music_load(id.as_ptr()) == 1 },
            Err(_) => false,
        }
    }

    /// MusicKit's application player. The bridge moves every call to the
    /// main thread itself, so this is used from the stepping thread.
    struct Kit;

    impl live::Player for Kit {
        fn load(&self, store_id: &str) {
            if let Ok(id) = CString::new(store_id) {
                unsafe { cb_music_load(id.as_ptr()) };
            }
        }
        fn state(&self) -> Ply {
            let (mut playing, mut time, mut rate) = (false, 0.0f64, 1.0f64);
            unsafe { cb_music_state(&mut playing, &mut time, &mut rate) };
            Ply {
                playing,
                time,
                rate,
            }
        }
        fn play_at(&self, second: f64) {
            unsafe { cb_music_play_at(second) }
        }
        fn pause(&self) {
            unsafe { cb_music_pause() }
        }
        fn seek(&self, second: f64) {
            unsafe { cb_music_seek(second) }
        }
        fn rate(&self, rate: f64) {
            unsafe { cb_music_rate(rate) }
        }
    }

    /// Start the thread that keeps the player in step (once, at launch). It
    /// does nothing while no score has an Apple Music song.
    pub fn start(app: tauri::AppHandle) {
        if !available() {
            return;
        }
        std::thread::spawn(move || {
            let step = std::time::Duration::from_millis(100);
            let mut state = live::Live::new();
            let mut idle = true;
            loop {
                std::thread::sleep(step);
                let has = live::has_current();
                if !has && idle {
                    continue;
                }
                idle = !has;
                let engines = app.state::<SharedEngine>();
                live::tick(&mut state, &Kit, &engines, step.as_secs_f64());
            }
        });
    }
}

#[cfg(target_os = "macos")]
pub use imp::{authorize, available, can_play, search, start};
#[cfg(target_os = "ios")]
pub use imp::{authorize, present, start, Picked};
#[cfg(any(target_os = "ios", target_os = "macos"))]
pub use live::{on_play, set_current, set_offset};

/// Other platforms have no Apple Music player: nothing to keep in step.
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub fn set_current(_c: Option<Current>) {}
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub fn set_offset(_offset_sec: f64) {}
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub fn on_play<S: cantor_audio::Synth>(_engine: &mut cantor_audio::Engine<S>) {}

/// What a catalogue search answers (the Swift bridge's JSON): the songs, or
/// why not. A song without a catalogue id cannot be played and is left out.
pub fn parse_search(json: &str) -> Result<Vec<Song>, String> {
    #[derive(Deserialize)]
    struct Answer {
        ok: Option<Vec<Song>>,
        err: Option<String>,
    }
    let a: Answer = serde_json::from_str(json).map_err(|e| e.to_string())?;
    match (a.ok, a.err) {
        (Some(songs), _) => Ok(songs
            .into_iter()
            .filter(|s| !s.store_id.is_empty())
            .collect()),
        (None, Some(e)) if e.contains("developerToken") => Err("apple-music-not-set-up".into()),
        (None, Some(e)) => Err(e),
        (None, None) => Err("no answer".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 0.1;
    fn eng(playing: bool, position: f64) -> Eng {
        Eng {
            playing,
            position,
            tempo: 1.0,
            counting: false,
            held: false,
        }
    }
    fn held(position: f64) -> Eng {
        Eng {
            held: true,
            ..eng(true, position)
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
    fn perf_04_apple_music_and_the_parts_begin_together() {
        let mut f = Follower::default();
        // Nothing plays: nothing to do.
        assert_eq!(
            f.step(STEP, eng(false, 3.0), ply(false, 0.0), 2.0, 200.0),
            vec![]
        );
        // Play is pressed at score second 3: the engine is made to wait and
        // the song is started at 3 + 2.
        assert_eq!(
            f.step(STEP, eng(true, 3.0), ply(false, 0.0), 2.0, 200.0),
            vec![Act::Hold(true), Act::PlayAt(5.0)]
        );
        // The player is getting the song: nothing sounds, nobody is asked again.
        for _ in 0..4 {
            assert_eq!(f.step(STEP, held(3.0), ply(false, 0.0), 2.0, 200.0), vec![]);
        }
        // It says it plays, but its clock has not moved yet: still waiting.
        assert_eq!(f.step(STEP, held(3.0), ply(true, 5.0), 2.0, 200.0), vec![]);
        // Now the song sounds, at 5.07: the parts go on from 3.07, with it.
        assert_eq!(
            f.step(STEP, held(3.0), ply(true, 5.07), 2.0, 200.0),
            vec![Act::SeekEngine(5.07 - 2.0), Act::Hold(false)]
        );
        // From there they agree: nothing to do.
        assert_eq!(
            f.step(STEP, eng(true, 3.17), ply(true, 5.17), 2.0, 200.0),
            vec![]
        );
        // The score pauses: so does the song.
        assert_eq!(
            f.step(STEP, eng(false, 7.0), ply(true, 9.0), 2.0, 200.0),
            vec![Act::Pause]
        );
    }

    #[test]
    fn perf_04_apple_music_is_asked_again_and_then_the_parts_play_alone() {
        let mut f = Follower::default();
        assert_eq!(
            f.step(STEP, eng(true, 0.0), ply(false, 0.0), 0.0, 200.0),
            vec![Act::Hold(true), Act::PlayAt(0.0)]
        );
        // No song comes (no network): it is asked again every 3 s, and after
        // 10 s the parts play without it.
        let mut asked = 0;
        let mut let_go = None;
        for i in 0..120 {
            for act in f.step(STEP, held(0.0), ply(false, 0.0), 0.0, 200.0) {
                match act {
                    Act::PlayAt(_) => asked += 1,
                    Act::Hold(false) => let_go = Some(i),
                    other => panic!("{other:?}"),
                }
            }
            if let_go.is_some() {
                break;
            }
        }
        assert_eq!(asked, 3);
        let at = let_go.expect("the engine is let go") as f64 * STEP;
        assert!((9.9..=10.2).contains(&at), "let go after {at} s");
        // The parts play on; the engine is not made to wait again ...
        assert_eq!(
            f.step(STEP, eng(true, 0.1), ply(false, 0.0), 0.0, 200.0),
            vec![]
        );
        // ... and if the song comes after all, the parts join it.
        assert_eq!(
            f.step(STEP, eng(true, 4.0), ply(true, 1.0), 0.0, 200.0),
            vec![Act::SeekEngine(1.0)]
        );
        // A pause and a new start tries the song again.
        f.step(STEP, eng(false, 1.0), ply(true, 1.0), 0.0, 200.0);
        assert_eq!(
            f.step(STEP, eng(true, 1.0), ply(false, 1.0), 0.0, 200.0),
            vec![Act::Hold(true), Act::PlayAt(1.0)]
        );
    }

    #[test]
    fn perf_04_apple_music_pause_while_waiting_lets_the_engine_go() {
        let mut f = Follower::default();
        f.step(STEP, eng(true, 0.0), ply(false, 0.0), 0.0, 200.0);
        // The singer pauses before the song has started.
        let stopped = Eng {
            playing: false,
            held: true,
            ..eng(false, 0.0)
        };
        assert_eq!(
            f.step(STEP, stopped, ply(false, 0.0), 0.0, 200.0),
            vec![Act::Hold(false)]
        );
        // The song started just then: it is stopped too.
        assert_eq!(
            f.step(STEP, eng(false, 0.0), ply(true, 0.1), 0.0, 200.0),
            vec![Act::Pause]
        );
    }

    #[test]
    fn perf_04_apple_music_that_plays_from_its_old_place_is_moved_first() {
        let mut f = Follower::default();
        f.step(STEP, eng(true, 10.0), ply(false, 80.0), 2.0, 200.0);
        // The player went on from where it was last time (80 s), not from 12.
        assert_eq!(
            f.step(STEP, held(10.0), ply(true, 80.0), 2.0, 200.0),
            vec![]
        );
        assert_eq!(
            f.step(STEP, held(10.0), ply(true, 80.1), 2.0, 200.0),
            vec![Act::SeekPlayer(12.0)]
        );
        // Once it is there and moving, the parts go on with it.
        assert_eq!(
            f.step(STEP, held(10.0), ply(true, 12.0), 2.0, 200.0),
            vec![]
        );
        assert_eq!(
            f.step(STEP, held(10.0), ply(true, 12.1), 2.0, 200.0),
            vec![Act::SeekEngine(12.1 - 2.0), Act::Hold(false)]
        );
    }

    #[test]
    fn perf_04_apple_music_is_the_clock_the_engine_follows() {
        let mut f = Follower::default();
        // In step within the bound: leave both alone.
        assert_eq!(
            f.step(STEP, eng(true, 10.0), ply(true, 12.05), 2.0, 200.0),
            vec![]
        );
        // The song fell 0.25 s behind (it had to fetch more): the engine is
        // moved back to it.
        assert_eq!(
            f.step(STEP, eng(true, 10.1), ply(true, 11.85), 2.0, 200.0),
            vec![Act::SeekEngine(9.85)]
        );
        // From there on they agree again.
        assert_eq!(
            f.step(STEP, eng(true, 9.95), ply(true, 11.95), 2.0, 200.0),
            vec![]
        );
    }

    #[test]
    fn perf_04_apple_music_jumps_when_the_singer_jumps() {
        let mut f = Follower::default();
        assert_eq!(
            f.step(STEP, eng(true, 10.0), ply(true, 12.0), 2.0, 200.0),
            vec![]
        );
        // The singer taps a bar 30 s on: the song goes there, the engine stays.
        assert_eq!(
            f.step(STEP, eng(true, 40.0), ply(true, 12.1), 2.0, 200.0),
            vec![Act::SeekPlayer(42.0)]
        );
        // The player has not landed exactly: that is not a second jump, and
        // the recording is the clock again.
        assert_eq!(
            f.step(STEP, eng(true, 40.1), ply(true, 42.0), 2.0, 200.0),
            vec![Act::SeekEngine(40.0)]
        );
    }

    #[test]
    fn perf_04_apple_music_plays_at_the_tempo_of_the_score() {
        let mut f = Follower::default();
        let slow = Eng {
            tempo: 0.8,
            ..eng(true, 10.0)
        };
        assert_eq!(
            f.step(STEP, slow, ply(true, 12.0), 2.0, 200.0),
            vec![Act::Rate(0.8)]
        );
        // At the right rate, and 0.08 s of score later: nothing to do.
        let next = Eng {
            position: 10.08,
            ..slow
        };
        let at_rate = Ply {
            playing: true,
            time: 12.08,
            rate: 0.8,
        };
        assert_eq!(f.step(STEP, next, at_rate, 2.0, 200.0), vec![]);
        // A start at a slower tempo sets the rate as the parts go on.
        let mut f = Follower::default();
        f.step(STEP, slow, ply(false, 0.0), 2.0, 200.0);
        let waiting = Eng { held: true, ..slow };
        f.step(STEP, waiting, ply(true, 12.0), 2.0, 200.0);
        assert_eq!(
            f.step(STEP, waiting, ply(true, 12.1), 2.0, 200.0),
            vec![
                Act::Rate(0.8),
                Act::SeekEngine(12.1 - 2.0),
                Act::Hold(false)
            ]
        );
    }

    #[test]
    fn perf_04_apple_music_is_silent_outside_the_song() {
        let mut f = Follower::default();
        // The score starts 4 s before the recording does (offset -4): the
        // parts play alone, and are not made to wait.
        assert_eq!(
            f.step(STEP, eng(true, 1.0), ply(false, 0.0), -4.0, 200.0),
            vec![]
        );
        // An engine held at Play (see `on_play`) is let go there.
        assert_eq!(
            f.step(STEP, held(1.0), ply(false, 0.0), -4.0, 200.0),
            vec![Act::Hold(false)]
        );
        assert_eq!(
            f.step(STEP, eng(true, 4.0), ply(false, 0.0), -4.0, 200.0),
            vec![Act::Hold(true), Act::PlayAt(0.0)]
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
        let counting = Eng {
            counting: true,
            ..eng(true, 0.0)
        };
        // A bar of count-in: the clicks sound, the song does not.
        for _ in 0..20 {
            assert_eq!(f.step(STEP, counting, ply(false, 0.0), 1.0, 200.0), vec![]);
        }
        // The music is to begin: the engine waits for the song from bar 1.
        assert_eq!(
            f.step(STEP, eng(true, 0.05), ply(false, 0.0), 1.0, 200.0),
            vec![Act::Hold(true), Act::PlayAt(1.05)]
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

    #[test]
    fn perf_04_apple_music_search_answers_are_read() {
        let songs = parse_search(
            r#"{"ok":[{"store_id":"1440818588","title":"Lacrimosa","artist":"Choir","album":"Requiem","duration_sec":188.5},
                     {"store_id":"","title":"No id","artist":"","album":"","duration_sec":0}]}"#,
        )
        .unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Lacrimosa");
        assert_eq!(songs[0].album, "Requiem");
        assert_eq!(songs[0].duration_sec, 188.5);
        // MusicKit is not turned on for the app id: a message the UI knows.
        assert_eq!(
            parse_search(r#"{"err":".developerTokenRequestFailed"}"#),
            Err("apple-music-not-set-up".to_string())
        );
        assert_eq!(
            parse_search(r#"{"err":"offline"}"#),
            Err("offline".to_string())
        );
        assert!(parse_search("nonsense").is_err());
        // A song stored before albums were kept still reads, and a song
        // without an album is written without the field.
        let old: Song = serde_json::from_str(r#"{"store_id":"1"}"#).unwrap();
        assert!(!serde_json::to_string(&old).unwrap().contains("album"));
    }
}
