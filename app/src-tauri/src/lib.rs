//! Cantor demo app backend: score library, playback engine, mixer commands.
//!
//! The UI (Svelte + Verovio) asks for the score list, opens a score (gets its
//! MusicXML for engraving plus the mixer channels and measure times), and
//! drives transport and mixer. Audio runs in Rust: cpal output stream ->
//! `cantor_audio::Engine` (rustysynth + GeneralUser GS).

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple_convert;
// The follower is tested everywhere; iPhone, iPad and the Mac use it.
#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
mod apple_music;
// The copy logic is tested everywhere; only Android uses it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android_assets;
#[cfg(target_os = "android")]
mod android_pdf;
mod audio;
mod choir;
mod convert;
mod exposure;
mod folder;
mod guard;
#[cfg(all(
    feature = "homr",
    any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_os = "windows"
    )
))]
mod homr_recognizer;
mod m4a;
mod menu_lang;
mod msix_check;
mod p2p;
#[cfg(target_os = "android")]
mod push_android;
#[cfg(target_os = "ios")]
mod push_ios;
mod register;
mod remote;
mod scan;
#[cfg_attr(not(feature = "homr"), allow(dead_code))]
mod scan_clean;
#[cfg(target_os = "ios")]
mod scrolltop_ios;
mod share;
mod shared_settings;
mod space;
mod update;
#[cfg(all(feature = "homr", target_os = "windows"))]
mod windows_pdf;

use cantor_audio::{Engine, Preset, SoundFontSynth};
use cantor_timeline::channels::{choir_from_title, plan_channels_for, Choir};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Manager, State};

/// Where the scores and SoundFont live: bundled demo scores (read-only) and
/// the user's library (files received from the share sheet, Files or the
/// import button). On iOS the user library is the app's Documents folder, so
/// it also shows in the Files app under "On My iPad > Cantor".
#[derive(Clone)]
struct Paths {
    scores: PathBuf,
    user: PathBuf,
    soundfont: PathBuf,
}

impl Paths {
    /// Library folders by index (the `dir` part of a score id).
    fn dirs(&self) -> [&std::path::Path; 2] {
        [self.scores.as_path(), self.user.as_path()]
    }

    /// Resolve a score id `"<dir>:<stem>"`.
    fn entry(&self, id: &str) -> Result<cantor_library::import::LibraryEntry, String> {
        let (d, stem) = id.split_once(':').ok_or("bad score id")?;
        let d: usize = d.parse().map_err(|_| "bad score id")?;
        let dir = self.dirs().get(d).copied().ok_or("bad score id")?;
        let mut e = cantor_library::import::list_library(&[dir])
            .into_iter()
            .find(|e| e.stem == stem)
            .ok_or_else(|| format!("{stem}: finns inte i biblioteket"))?;
        // A bundled score's backing track lives in the user folder (the
        // bundle is read-only): `<stem>.track.<ext>` there belongs to it.
        if d == 0 && e.track_file.is_none() {
            if let Ok(rd) = std::fs::read_dir(&self.user) {
                for f in rd.flatten() {
                    let n = f.file_name().to_string_lossy().to_string();
                    if let Some((st, ext)) = n.rsplit_once('.') {
                        if st == format!("{stem}.track")
                            && cantor_library::import::TRACK_EXT
                                .contains(&ext.to_lowercase().as_str())
                        {
                            e.track_file = Some(n);
                        }
                    }
                }
            }
        }
        Ok(e)
    }

    /// Directory a score's track (and track settings) live in.
    fn track_dir(&self, id: &str, e: &cantor_library::import::LibraryEntry) -> PathBuf {
        if id.starts_with("1:") {
            e.dir.clone()
        } else {
            self.user.clone()
        }
    }
}

/// Files the share sheet / "Open in" delivered (copied into Documents/Inbox),
/// and score files dropped into Documents via the Files app that need
/// unpacking (.4sc, .4ss): import them into the user library. Originals are
/// moved to Documents/.imported, never deleted.
fn sweep_incoming(paths: &Paths) -> Vec<String> {
    let mut added = Vec::new();
    let done = paths.user.join(".imported");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(paths.user.join("Inbox")) {
        candidates.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_file()));
    }
    if let Ok(rd) = std::fs::read_dir(&paths.user) {
        candidates.extend(rd.flatten().map(|e| e.path()).filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| {
                    x.eq_ignore_ascii_case("4sc")
                        || x.eq_ignore_ascii_case("4ss")
                        || x.eq_ignore_ascii_case(cantor_library::bundle::BUNDLE_EXT)
                        || x.eq_ignore_ascii_case(cantor_library::backup::BACKUP_EXT)
                })
        }));
    }
    for path in candidates {
        added.extend(import_path(paths, &path));
        let _ = std::fs::create_dir_all(&done);
        if let Some(name) = path.file_name() {
            let _ = std::fs::rename(&path, done.join(name));
        }
    }
    added
}

/// Import one file into the user library; returns the new score ids.
fn import_path(paths: &Paths, path: &std::path::Path) -> Vec<String> {
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(cantor_library::backup::BACKUP_EXT))
    {
        // DATA-03: a backup received from Files/AirDrop is never restored
        // silently (it replaces the library); it waits in Documents/Backups
        // and the library screen offers to restore it.
        let dir = paths.user.join("Backups");
        let _ = std::fs::create_dir_all(&dir);
        if let Some(n) = path.file_name() {
            let _ = std::fs::copy(path, dir.join(n));
        }
        return Vec::new();
    }
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(cantor_library::bundle::BUNDLE_EXT))
    {
        // SET-02: a shared setlist bundle (scores, annotations, mixes).
        let Ok(bytes) = std::fs::read(path) else {
            return Vec::new();
        };
        let mut st = store(paths);
        // COND-02/03: signed by a joined conductor, it gets its origin.
        return match choir::import_received_bundle(paths, &mut st, &bytes) {
            Ok(b) => {
                if let Err(e) = st.save() {
                    log::warn!("bundle store save: {e:?}");
                }
                // SET-04: the library opens this set and shows its
                // instructions next time it looks (take_received_set).
                let marker = paths.user.join(".incoming");
                let _ = std::fs::create_dir_all(&marker);
                let _ = std::fs::write(marker.join(RECEIVED_SET), &b.setlist_id);
                b.score_ids
            }
            Err(e) => {
                log::warn!("bundle import: {e}");
                Vec::new()
            }
        };
    }
    let ids = import_path_inner(paths, path);
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("4ss"))
    {
        if let Ok(bytes) = std::fs::read(path) {
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            setlist_from_4ss(paths, &name, &bytes, &ids);
            // Keep the original for fields not imported yet (see
            // docs/forscore-samples-needed.md).
            let keep = paths.user.join(cantor_library::import::ORIGINALS_DIR);
            let _ = std::fs::create_dir_all(&keep);
            let _ = std::fs::write(keep.join(format!("{}.4ss", file_safe(&name))), &bytes);
        }
    }
    ids
}

/// LIB-08: a forScore setlist also becomes a Cantor setlist, in the same
/// order, pointing at the scores just imported from it.
fn setlist_from_4ss(paths: &Paths, name: &str, bytes: &[u8], ids: &[String]) {
    let Ok(set) = cantor_library::forscore::parse_4ss(bytes) else {
        return;
    };
    let titles = set.items.iter().filter_map(|it| match it.entry {
        cantor_library::forscore::SetlistEntry::Score(_) => Some(it.title.clone()),
        _ => None,
    });
    let imported: Vec<(String, String)> = titles.zip(ids.iter().cloned()).collect();
    let sl = cantor_library::store::setlist_from_forscore(name, &set, &imported);
    let mut st = cantor_library::store::Store::open(&paths.user);
    st.put_setlist(sl);
    if let Err(e) = st.save() {
        log::warn!("setlist save: {e:?}");
    }
}

fn import_path_inner(paths: &Paths, path: &std::path::Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        log::warn!("import: cannot read {}", path.display());
        return Vec::new();
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match cantor_library::import::import_file(&paths.user, &name, &bytes) {
        Ok(items) => items.into_iter().map(|i| format!("1:{}", i.stem)).collect(),
        Err(e) => {
            log::warn!("import {name}: {e}");
            Vec::new()
        }
    }
}

fn store(paths: &Paths) -> cantor_library::store::Store {
    cantor_library::store::Store::open(&paths.user)
}

fn save_store(st: &cantor_library::store::Store) -> Result<(), String> {
    st.save().map_err(|e| format!("{e:?}"))
}

#[derive(Serialize)]
struct LibraryData {
    metadata: std::collections::BTreeMap<String, cantor_library::store::Metadata>,
    setlists: Vec<cantor_library::store::Setlist>,
    home: cantor_library::store::HomeView,
    /// One-time hints already dismissed (first run).
    hints: Vec<String>,
}

/// Metadata (LIB-03) and setlists (SET-01) for the library screen.
#[tauri::command]
fn library_data(paths: State<'_, Paths>) -> LibraryData {
    let mut st = store(&paths);
    // LIB-03: fill empty metadata from each MusicXML file's own header
    // (title, composer, arranger, lyricist) once; user edits win.
    let mut changed = false;
    for (d, dir) in paths.dirs().iter().enumerate() {
        for e in cantor_library::import::list_library(&[dir]) {
            changed |= st.seed_metadata(&format!("{d}:{}", e.stem), &e.header);
        }
    }
    if changed {
        let _ = save_store(&st);
    }
    LibraryData {
        metadata: st.all_metadata().clone(),
        setlists: st.setlists_ordered().into_iter().cloned().collect(),
        home: st.home_view().clone(),
        hints: st.hints_seen(),
    }
}

#[tauri::command]
fn set_metadata(
    id: String,
    metadata: cantor_library::store::Metadata,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    let mut st = store(&paths);
    st.set_metadata(&id, metadata);
    save_store(&st)
}

/// SET-04: file (in `.incoming`, never synced or backed up) naming the
/// setlist of the last received `.cantorset`.
const RECEIVED_SET: &str = "received-set";

/// SET-04: the setlist id of a just-received set, once (then forgotten).
#[tauri::command]
fn take_received_set(paths: State<'_, Paths>) -> Option<String> {
    let f = paths.user.join(".incoming").join(RECEIVED_SET);
    let id = std::fs::read_to_string(&f).ok()?;
    let _ = std::fs::remove_file(&f);
    Some(id.trim().to_string()).filter(|s| !s.is_empty())
}

/// SET-04: directory of a score's practice tracks (one file per part).
fn practice_dir(paths: &Paths, id: &str) -> PathBuf {
    paths
        .user
        .join(cantor_library::bundle::PRACTICE_DIR)
        .join(cantor_library::bundle::safe_id(id))
}

/// SET-04: `(part, file name)` of a score's practice tracks, by part.
fn practice_tracks(paths: &Paths, id: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(practice_dir(paths, id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let (stem, ext) = n.rsplit_once('.')?;
            (!stem.starts_with('.')
                && ["m4a", "wav", "mp3", "aac"].contains(&ext.to_lowercase().as_str()))
            .then(|| (stem.to_string(), n.clone()))
        })
        .collect();
    v.sort();
    v
}

#[derive(Serialize)]
struct PracticeInfo {
    part: String,
    /// Path for the `cantor://` scheme: `practice/<safe id>/<file>`.
    url: String,
}

/// SET-03: a score's instructions, the member and their part, and the
/// practice tracks that came with it (SET-04).
#[derive(Serialize)]
struct InstructionsData {
    text: String,
    parts: Vec<cantor_library::store::PartHint>,
    member: String,
    member_part: Option<String>,
    practice: Vec<PracticeInfo>,
    /// COND-01: the set's rehearsal notes for this score plus whole-set
    /// notes (newest first), when opened from a set.
    notes: Vec<cantor_library::store::RehearsalNote>,
}

#[tauri::command]
fn score_instructions(
    id: String,
    set: Option<String>,
    paths: State<'_, Paths>,
) -> InstructionsData {
    let st = store(&paths);
    let set = set.filter(|s| st.setlist(s).is_some());
    let sl = set.as_deref().and_then(|s| st.setlist(s));
    // COND-02: in ChoirBird only a verified conductor's content shows: the
    // set's own when it came from one, else (own sets) the library-wide
    // instructions of a score that is in a verified set.
    let set_ok = sl.is_some_and(|sl| choir::is_conductor() || sl.origin.is_some());
    let visible = set_ok || choir::conductor_content_visible(&st, &id);
    let ins = if visible {
        st.resolved_instructions(set.as_deref(), &id)
            .cloned()
            .unwrap_or_default()
    } else {
        Default::default()
    };
    let notes = match sl {
        Some(sl) if set_ok => sl.notes_for(&id).into_iter().cloned().collect(),
        _ => Vec::new(),
    };
    let safe = cantor_library::bundle::safe_id(&id);
    InstructionsData {
        member_part: if visible {
            st.member_part_in(set.as_deref(), &id).map(str::to_string)
        } else {
            None
        },
        notes,
        member: st.member().to_string(),
        text: ins.text,
        parts: ins.parts,
        practice: practice_tracks(&paths, &id)
            .into_iter()
            .map(|(part, f)| PracticeInfo {
                part,
                url: format!("practice/{safe}/{f}"),
            })
            .collect(),
    }
}

/// SET-03: save (or clear, when empty) a score's instructions and hints:
/// for that set when opened from one, else the library-wide ones.
#[tauri::command]
fn set_instructions(
    id: String,
    set: Option<String>,
    instructions: cantor_library::store::ScoreInstructions,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    // COND-02: instructions are written in ConductorBird only.
    if !choir::is_conductor() {
        return Err("instructions are written in ConductorBird".into());
    }
    let mut st = store(&paths);
    match set {
        Some(s) => {
            let mut sl = st.setlist(&s).cloned().ok_or("listan finns inte")?;
            sl.set_score_instructions(&id, instructions);
            st.put_setlist(sl);
        }
        None => st.set_instructions(&id, instructions),
    }
    save_store(&st)
}

/// SET-03: who uses this library ("" = nobody); picks their part.
#[tauri::command]
fn set_member(name: String, paths: State<'_, Paths>) -> Result<(), String> {
    let mut st = store(&paths);
    st.set_member(&name);
    save_store(&st)
}

/// LIB-04: search titles, composers, tags, genres; returns score ids.
#[tauri::command]
fn search_scores(query: String, paths: State<'_, Paths>) -> Vec<String> {
    let entries: Vec<(String, String)> = paths
        .dirs()
        .iter()
        .enumerate()
        .flat_map(|(d, dir)| {
            cantor_library::import::list_library(&[dir])
                .into_iter()
                .map(move |e| (format!("{d}:{}", e.stem), e.title))
        })
        .collect();
    store(&paths).search(&query, &entries)
}

/// Create (no id) or replace a setlist; returns its id.
#[tauri::command]
fn save_setlist(
    setlist: Option<cantor_library::store::Setlist>,
    name: Option<String>,
    paths: State<'_, Paths>,
) -> Result<String, String> {
    let mut st = store(&paths);
    let id = match setlist {
        Some(mut sl) => {
            let id = sl.id.clone();
            let old = st.setlist(&id).cloned().unwrap_or_default();
            // SET-03: per-score instructions are written by
            // set_instructions only; the UI does not send them.
            sl.score_instructions = old.score_instructions.clone();
            // COND-02: ChoirBird cannot write or forge conductor content:
            // instructions, rehearsal notes and origin stay as stored.
            if !choir::is_conductor() {
                sl.instructions = old.instructions;
                sl.rehearsal = old.rehearsal;
                sl.origin = old.origin;
            }
            st.put_setlist(sl);
            id
        }
        None => st.create_setlist(name.as_deref().unwrap_or("Ny lista")),
    };
    save_store(&st)?;
    Ok(id)
}

/// SET-01: delete a setlist; with `delete_scores`, also delete the user's
/// scores that no other setlist has ([`setlist_own_scores`]).
#[tauri::command]
fn delete_setlist(
    id: String,
    delete_scores: Option<bool>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    delete_setlist_in(&paths, &id, delete_scores.unwrap_or(false))
}

fn delete_setlist_in(paths: &Paths, id: &str, delete_scores: bool) -> Result<(), String> {
    let own: Vec<String> = if delete_scores {
        setlist_own_scores_in(paths, id)
            .into_iter()
            .map(|s| s.file)
            .collect()
    } else {
        Vec::new()
    };
    let mut st = store(paths);
    st.delete_setlist(id);
    save_store(&st)?;
    for f in own {
        delete_score_in(paths, &f)?;
    }
    Ok(())
}

#[derive(Serialize)]
struct OwnScore {
    file: String,
    title: String,
}

/// SET-01: the user's scores in setlist `id` that no other setlist has (the
/// ones deleting the list may also delete). Bundled and missing scores are
/// left out.
#[tauri::command]
fn setlist_own_scores(id: String, paths: State<'_, Paths>) -> Vec<OwnScore> {
    setlist_own_scores_in(&paths, &id)
}

fn setlist_own_scores_in(paths: &Paths, id: &str) -> Vec<OwnScore> {
    let st = store(paths);
    st.scores_only_in_setlist(id)
        .into_iter()
        .filter(|f| f.starts_with("1:"))
        .filter_map(|f| {
            let e = paths.entry(&f).ok()?;
            let title = st
                .metadata(&f)
                .map(|m| m.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or(e.title);
            Some(OwnScore { file: f, title })
        })
        .collect()
}

/// HELP-03: open the app's Help Book in the Mac's Help Viewer. False when
/// there is none (a development run, Windows); the caller then opens the
/// in-app help instead.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn show_help_book() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSBundle, NSString};
        let named = NSBundle::mainBundle()
            .objectForInfoDictionaryKey(&NSString::from_str("CFBundleHelpBookName"))
            .is_some();
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return false;
        };
        if !named {
            return false;
        }
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        // SAFETY: showHelp: takes any sender, nil included.
        unsafe { app.showHelp(None) };
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// COND-22/23: the Conductor menu: id (`cond-<action>`), label, shortcut.
/// The choir actions (members, the member register, sending, the rehearsal
/// code) are in it too, not as buttons in the window. A `None` label is a
/// separator.
#[cfg_attr(
    not(all(any(target_os = "macos", target_os = "windows"), feature = "conductor")),
    allow(dead_code)
)]
const CONDUCTOR_MENU: &[(&str, Option<&str>, Option<&str>)] = &[
    ("cond-edit-notes", Some("Edit Notes"), Some("CmdOrCtrl+E")),
    ("cond-staves", Some("Staves and Arrangement…"), None),
    (
        "cond-instructions",
        Some("Instructions"),
        Some("CmdOrCtrl+I"),
    ),
    ("cond-rehearsal", Some("New Rehearsal Note"), None),
    ("", None, None),
    (
        "cond-choir",
        Some("Choir and Members…"),
        Some("CmdOrCtrl+Shift+K"),
    ),
    (
        "cond-members",
        Some("Member Register…"),
        Some("CmdOrCtrl+Shift+M"),
    ),
    ("cond-groups", Some("Groups and Roles…"), None),
    (
        "cond-publish",
        Some("Send to the Choir…"),
        Some("CmdOrCtrl+Shift+S"),
    ),
    ("cond-code", Some("Show Rehearsal Code"), None),
    ("cond-choirs", Some("Manage Choirs…"), None),
    ("", None, None),
    ("cond-settings", Some("Conductor Settings…"), None),
];

#[cfg(all(any(target_os = "macos", target_os = "windows"), feature = "conductor"))]
struct ConductorMenu(std::sync::Mutex<Vec<tauri::menu::MenuItem<tauri::Wry>>>);

/// COND-22: enable the Conductor menu items that apply where the user is
/// (`enabled`: actions such as `"edit-notes"`); the rest are greyed out.
#[tauri::command]
fn conductor_menu(app: tauri::AppHandle, enabled: Vec<String>) {
    #[cfg(all(any(target_os = "macos", target_os = "windows"), feature = "conductor"))]
    if let Some(m) = app.try_state::<ConductorMenu>() {
        for item in m.0.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            let id = item.id().as_ref().trim_start_matches("cond-").to_string();
            let _ = item.set_enabled(enabled.contains(&id));
        }
    }
    let _ = (&app, &enabled);
}

/// iOS: the page is running, so its web view exists: let a tap on the status
/// bar scroll the visible pane to the top (`scrolltop_ios`). Elsewhere a no-op.
#[tauri::command]
fn scroll_top_ready(window: tauri::WebviewWindow) {
    #[cfg(target_os = "ios")]
    {
        let _ = window.with_webview(|pv| {
            scrolltop_ios::install(pv.inner() as *mut objc2::runtime::AnyObject)
        });
    }
    #[cfg(not(target_os = "ios"))]
    let _ = window;
}

/// SET-01: rename a setlist.
#[tauri::command]
fn rename_setlist(id: String, name: String, paths: State<'_, Paths>) -> Result<(), String> {
    rename_setlist_in(&paths, &id, &name)
}

fn rename_setlist_in(paths: &Paths, id: &str, name: &str) -> Result<(), String> {
    let mut st = store(paths);
    if !st.rename_setlist(id, name) {
        return Err("the setlist needs a name".into());
    }
    save_store(&st)
}

/// Settings remembered per score (mixer, my part, tempo, view, presets,
/// transposition, hidden parts).
#[tauri::command]
fn score_settings(id: String, paths: State<'_, Paths>) -> cantor_library::store::ScoreSettings {
    store(&paths).settings(&id).cloned().unwrap_or_default()
}

#[tauri::command]
fn save_score_settings(
    id: String,
    settings: cantor_library::store::ScoreSettings,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    let mut st = store(&paths);
    keep_mixer_settings(&mut st, &id, settings);
    save_store(&st)
}

/// The reader saves the mixer with the settings it read when the score was
/// opened. The instruments (PLAY-09) have their own commands and may have
/// changed since, so the stored ones stay.
fn keep_mixer_settings(
    st: &mut cantor_library::store::Store,
    id: &str,
    mut settings: cantor_library::store::ScoreSettings,
) {
    if let Some(old) = st.settings(id) {
        settings.programs = old.programs.clone();
        settings.voice_set = old.voice_set.clone();
    }
    st.set_settings(id, settings);
}

/// PERF-03: give the starting note of one part, or all parts as a chord.
#[tauri::command]
fn pitch_pipe(channel: Option<usize>, player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| e.pitch_pipe(channel, 1.6))
}

#[derive(Default)]
struct Player {
    engine: Option<Arc<Mutex<Engine<SoundFontSynth>>>>,
    stream: Option<audio::Output>,
    /// Channel labels of the open score, for presets.
    channels: usize,
    /// What is needed to render the open score offline (export).
    render: Option<RenderSource>,
}

/// The open score, kept so exports can render with fresh engines.
struct RenderSource {
    title: String,
    /// Score id, so part exports also become its practice tracks (SET-04).
    id: String,
    timemap: cantor_timeline::Timemap,
    plan: cantor_timeline::channels::ChannelPlan,
    /// PLAY-09: each channel's instrument without an own choice.
    defaults: Vec<u8>,
    /// The backing track, so exports include it.
    backing: Option<cantor_audio::BackingTrack>,
}

impl RenderSource {
    /// PLAY-09: play channel `index` as `program`, or as its default with
    /// `None`. Returns the instrument it now has. Exports follow too.
    fn choose_program(&mut self, index: usize, program: Option<u8>) -> Option<u8> {
        let p = program.or_else(|| self.defaults.get(index).copied())?;
        self.plan.channels.get_mut(index)?.program = p;
        Some(p)
    }
}

type Shared = Mutex<Player>;

#[derive(Serialize)]
struct ScoreEntry {
    /// Score id `"<dir>:<stem>"` (0 = bundled, 1 = user library).
    file: String,
    title: String,
    /// Has MusicXML: plays.
    playable: bool,
    /// Has the original PDF.
    pdf: bool,
    /// In the user's own library (imported), not a bundled demo.
    user: bool,
}

/// PLAY-09: the instrument of each voice. In order: the instrument chosen for
/// this channel of this score, else the score's voice set, else the default
/// voice set for the choir type (mixed/male/female, from the user's choice,
/// the title, or which voices the score has). Returns the choir type and
/// each channel's instrument without an own choice.
fn apply_instruments(
    paths: &Paths,
    file: &str,
    plan: &mut cantor_timeline::channels::ChannelPlan,
    choir: Option<Choir>,
) -> (&'static str, Vec<u8>) {
    use cantor_timeline::channels::Role;
    let st = store(paths);
    let settings = st.settings(file).cloned().unwrap_or_default();
    let roles: Vec<Role> = plan.channels.iter().map(|c| c.role).collect();
    let choir_key = match choir {
        Some(Choir::Male) => "male",
        Some(Choir::Female) => "female",
        Some(Choir::Mixed) => "mixed",
        None => {
            let has = |r: Role| roles.contains(&r);
            if has(Role::Soprano) && (has(Role::Tenor) || has(Role::Bass)) {
                "mixed"
            } else if has(Role::Tenor) || has(Role::Bass) {
                "male"
            } else if has(Role::Soprano) || has(Role::Alto) {
                "female"
            } else {
                "mixed"
            }
        }
    };
    let set = settings
        .voice_set
        .as_deref()
        .and_then(|id| st.voice_sets().into_iter().find(|v| v.id == id))
        .or_else(|| st.default_voice_set(choir_key));
    let mut defaults = Vec::with_capacity(plan.channels.len());
    for (i, c) in plan.channels.iter_mut().enumerate() {
        let key = match c.role {
            Role::Soprano => "soprano",
            Role::Alto => "alto",
            Role::Tenor => "tenor",
            Role::Bass => "bass",
            Role::Voice => "voice",
            Role::Piano => "piano",
            Role::Instrument => "instrument",
        };
        if let Some(p) = set.as_ref().and_then(|v| v.program_for(key, c.number)) {
            c.program = p;
        }
        defaults.push(c.program);
        if let Some(Some(p)) = settings
            .programs
            .get(i)
            .filter(|p| p.is_none_or(|p| p < 128))
        {
            c.program = *p;
        }
    }
    (choir_key, defaults)
}

/// PLAY-09: change one voice's instrument now (also while playing) and
/// remember it for this score. `None` forgets the choice, and the voice goes
/// back to its voice set's instrument. Returns the instrument it now has.
#[tauri::command]
fn set_instrument(
    file: String,
    index: usize,
    program: Option<u8>,
    paths: State<'_, Paths>,
    player: State<'_, Shared>,
) -> Result<Option<u8>, String> {
    let program = program.filter(|p| *p < 128);
    let mut st = store(&paths);
    let s = st.settings_mut(&file);
    if s.programs.len() <= index {
        s.programs.resize(index + 1, None);
    }
    s.programs[index] = program;
    save_store(&st)?;
    let now = guard::lock(&player)
        .render
        .as_mut()
        .filter(|r| r.id == file)
        .and_then(|r| r.choose_program(index, program));
    if let Some(p) = now {
        with_engine(&player, |e| {
            e.set_program(index, p);
        })?;
    }
    Ok(now)
}

/// PLAY-09: all voice sets (built-in and own) and the default per choir type.
#[derive(Serialize)]
struct VoiceSets {
    sets: Vec<cantor_library::store::VoiceSet>,
    defaults: std::collections::BTreeMap<String, String>,
}

#[tauri::command]
fn voice_sets(paths: State<'_, Paths>) -> VoiceSets {
    let st = store(&paths);
    let defaults = ["mixed", "male", "female"]
        .iter()
        .filter_map(|c| st.default_voice_set(c).map(|v| (c.to_string(), v.id)))
        .collect();
    VoiceSets {
        sets: st.voice_sets(),
        defaults,
    }
}

/// PLAY-09: use a voice set for this score (clears per-voice choices), or,
/// with `default_for`, make it the default for a choir type.
#[tauri::command]
fn apply_voice_set(
    file: Option<String>,
    id: String,
    default_for: Option<String>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    let mut st = store(&paths);
    if !st.voice_sets().iter().any(|v| v.id == id) {
        return Err(format!("unknown voice set {id}"));
    }
    if let Some(c) = default_for {
        st.set_default_voice_set(&c, &id);
    }
    if let Some(f) = file {
        let s = st.settings_mut(&f);
        s.voice_set = Some(id);
        s.programs.clear();
    }
    save_store(&st)
}

/// PLAY-09: save the current instruments of an open score as an own voice
/// set (one program per role, from its first line of each role).
#[tauri::command]
fn save_voice_set(
    set: cantor_library::store::VoiceSet,
    paths: State<'_, Paths>,
) -> Result<String, String> {
    let mut st = store(&paths);
    let id = st.save_voice_set(set);
    save_store(&st)?;
    Ok(id)
}

#[tauri::command]
fn remove_voice_set(id: String, paths: State<'_, Paths>) -> Result<(), String> {
    let mut st = store(&paths);
    st.remove_voice_set(&id);
    save_store(&st)
}

/// General MIDI instruments (0-based program, English name) for pickers.
#[tauri::command]
fn instruments() -> Vec<(u8, &'static str)> {
    (0..128u8).map(|p| (p, gm_full_name(p))).collect()
}

#[derive(Serialize)]
struct ChannelInfo {
    label: String,
    role: String,
    /// Divisi number within its role (1, 2 ...), 0 when the role has one line.
    number: u8,
    program: u8,
    /// PLAY-09: the instrument it has without an own choice.
    default_program: u8,
    instrument: String,
    pan: f32,
}

#[derive(Serialize)]
struct Opened {
    title: String,
    /// Plain MusicXML for Verovio.
    musicxml: String,
    channels: Vec<ChannelInfo>,
    /// Start time in seconds of each played measure, with the written
    /// measure index it comes from (repeats unfolded).
    measures: Vec<(f64, usize)>,
    duration: f64,
    choir: String,
    /// PLAY-09: choir type the instruments were chosen for ("mixed",
    /// "male", "female"; detected from the voices when `choir` is "auto").
    voice_choir: String,
    sample_rate: u32,
    /// Original PDF next to the score (`<name>.pdf`), if any: the page the
    /// singer reads. Fetched through the `cantor` URI scheme.
    pdf_url: Option<String>,
    /// Box of each written measure on the PDF pages (LIB-05), when it was
    /// recognised with the same measure count as the MusicXML.
    measure_boxes: Option<Vec<serde_json::Value>>,
    /// Has transposing instruments (`<transpose>`): offer the concert pitch toggle.
    has_transposing: bool,
    /// PERF-04 backing track settings, when the score has a recording.
    track: Option<TrackInfo>,
    /// PERF-04: a song from Apple Music that came with a set and waits for
    /// the singer's yes (`apple_music_accept`).
    offered_song: Option<apple_music::Song>,
}

/// PERF-04: settings of a score's backing track, kept in `<stem>.track.json`.
#[derive(Serialize, serde::Deserialize, Clone, Default)]
struct TrackInfo {
    /// Track second at score second 0 (the recording's lead-in).
    #[serde(default)]
    offset_sec: f64,
    /// Page turns on the track timeline: `(track second, page)`.
    #[serde(default)]
    markers: Vec<(f64, u32)>,
    /// Length of the recording in seconds (filled when opened).
    #[serde(default)]
    duration_sec: f64,
    /// Bar anchors `(played bar index, track second)`: where bars start in
    /// the recording. With anchors the score follows the recording and
    /// `offset_sec` comes from them (see [`follow_recording`]).
    #[serde(default)]
    anchors: Vec<(usize, f64)>,
    /// A song from Apple Music as the recording (iPhone and iPad; used when
    /// the score has no recording as a file). See `apple_music.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    apple: Option<apple_music::Song>,
    /// The song came with a set from the conductor and the singer has not
    /// said yes to it: it is shown as an offer and not played. (A singer
    /// without Apple Music would else wait for a song that never starts.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    offered: bool,
}

/// The most bar marks and page turns taken from a received set.
const RECEIVED_MARKS: usize = 4000;

/// PERF-04: what a set tells the singers about a score's recording: the
/// song from Apple Music, where the music starts in it and the bar marks
/// (so also the tempo). `None`: nothing worth sending. A recording that is
/// a file is not sent (it is the conductor's own), but its marks are.
fn recording_to_share(info: &TrackInfo) -> Option<String> {
    if info.apple.is_none() && info.anchors.is_empty() && info.offset_sec == 0.0 {
        return None;
    }
    serde_json::to_string(&TrackInfo {
        offered: false,
        ..info.clone()
    })
    .ok()
}

/// PERF-04: the recording settings to keep when a set brings `incoming`
/// (JSON from `recording_to_share`, from anyone: checked here). `None`:
/// keep what the singer has.
///
/// * The singer's own recording stays: a file of their own, or another song
///   they chose themselves.
/// * A song comes in as an offer, unless the singer already uses that song:
///   then the conductor's new start and tempo simply apply.
fn received_recording(
    existing: Option<&TrackInfo>,
    has_file: bool,
    incoming: &str,
) -> Option<TrackInfo> {
    let mut inc: TrackInfo = serde_json::from_str(incoming).ok()?;
    // A catalogue id is digits (letters in some stores); nothing else.
    inc.apple = inc.apple.filter(|s| {
        !s.store_id.is_empty()
            && s.store_id.len() <= 64
            && s.store_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            && s.duration_sec.is_finite()
    });
    if let Some(s) = inc.apple.as_mut() {
        for t in [&mut s.title, &mut s.artist, &mut s.album] {
            *t = t.chars().filter(|c| !c.is_control()).take(300).collect();
        }
    }
    if !inc.offset_sec.is_finite() || !inc.duration_sec.is_finite() {
        return None;
    }
    inc.anchors.retain(|a| a.1.is_finite());
    inc.anchors.truncate(RECEIVED_MARKS);
    // The same order as marks set here (`set_track_info`).
    inc.anchors.sort_by_key(|a| a.0);
    inc.markers.retain(|m| m.0.is_finite());
    inc.markers.truncate(RECEIVED_MARKS);
    inc.markers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mine = existing.filter(|e| !e.offered);
    let same_song = |e: &TrackInfo| matches!((&e.apple, &inc.apple), (Some(a), Some(b)) if a.store_id == b.store_id);
    if has_file || mine.is_some_and(|e| e.apple.is_some() && !same_song(e)) {
        return None;
    }
    inc.offered = inc.apple.is_some() && !mine.is_some_and(same_song);
    Some(inc)
}

/// PERF-04: write the recording settings that came with a set (`score id,
/// JSON`), following `received_recording`.
pub(crate) fn take_received_recordings(paths: &Paths, recordings: &[(String, String)]) {
    for (id, json) in recordings {
        let Ok(e) = paths.entry(id) else { continue };
        let path = paths
            .track_dir(id, &e)
            .join(format!("{}.track.json", e.stem));
        let existing: Option<TrackInfo> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(info) = received_recording(existing.as_ref(), e.track_file.is_some(), json) {
            if let Err(err) = save_track_info(paths, id, &e, &info) {
                log::warn!("received recording for {id}: {err}");
            }
        }
    }
}

/// Where a score's `<stem>.track.json` is written.
fn save_track_info(
    paths: &Paths,
    file: &str,
    e: &cantor_library::import::LibraryEntry,
    info: &TrackInfo,
) -> Result<(), String> {
    let dir = if file.starts_with("1:") {
        e.dir.clone()
    } else {
        paths.user.clone()
    };
    cantor_library::import::write_atomic(
        &dir.join(format!("{}.track.json", e.stem)),
        &serde_json::to_vec_pretty(info).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

/// PERF-04: can a song from Apple Music be the recording here?
#[tauri::command]
fn apple_music_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        apple_music::available()
    }
    #[cfg(not(target_os = "macos"))]
    {
        cfg!(target_os = "ios")
    }
}

/// PERF-04: how a song is chosen here: `picker` (the system's, iPhone and
/// iPad), `search` (our own, the Mac has no picker), or not at all.
#[tauri::command]
fn apple_music_mode() -> Option<&'static str> {
    if !apple_music_available() {
        None
    } else if cfg!(target_os = "macos") {
        Some("search")
    } else {
        Some("picker")
    }
}

/// PERF-04: the song becomes the score's recording. The bar marks and the
/// start of an earlier recording go.
fn choose_song(paths: &Paths, file: &str, song: &apple_music::Song) -> Result<(), String> {
    let e = paths.entry(file)?;
    let mut info = load_track_info(paths, file, &e);
    info.apple = Some(song.clone());
    info.offered = false;
    info.anchors.clear();
    info.offset_sec = 0.0;
    info.duration_sec = song.duration_sec;
    save_track_info(paths, file, &e, &info)
}

/// PERF-04, the Mac: songs in the Apple Music catalogue that match `term`
/// (the Mac has no system song picker). The system asks for access the
/// first time. Errors the UI knows: `apple-music-denied`,
/// `apple-music-not-set-up`.
#[tauri::command]
async fn apple_music_search(term: String) -> Result<Vec<apple_music::Song>, String> {
    #[cfg(target_os = "macos")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            if !apple_music::authorize() {
                return Err("apple-music-denied".to_string());
            }
            apple_music::search(term.trim())
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = term;
        Err("apple-music-unsupported".into())
    }
}

/// PERF-04, the Mac: a song found by `apple_music_search` becomes the
/// score's recording. The Mac must be able to play it first
/// (`apple-music-cannot-play`): a song that stays silent is worse than a
/// refusal with a reason.
#[tauri::command]
async fn apple_music_choose(
    file: String,
    song: apple_music::Song,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    if !apple_music_available() || song.store_id.is_empty() {
        return Err("apple-music-unsupported".into());
    }
    #[cfg(target_os = "macos")]
    {
        let id = song.store_id.clone();
        let ready = tauri::async_runtime::spawn_blocking(move || apple_music::can_play(&id))
            .await
            .map_err(|e| e.to_string())?;
        if !ready {
            return Err("apple-music-cannot-play".into());
        }
    }
    choose_song(&paths, &file, &song)
}

/// PERF-04: let the singer choose a song from Apple Music as the score's
/// recording. `None`: cancelled. The bar marks of an earlier recording go.
#[tauri::command]
async fn apple_music_pick(
    file: String,
    app: tauri::AppHandle,
) -> Result<Option<apple_music::Song>, String> {
    #[cfg(target_os = "ios")]
    {
        let (atx, arx) = std::sync::mpsc::channel();
        apple_music::authorize(atx);
        let allowed = tauri::async_runtime::spawn_blocking(move || arx.recv().unwrap_or(false))
            .await
            .map_err(|e| e.to_string())?;
        if !allowed {
            return Err("apple-music-denied".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (etx, erx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = etx.send(apple_music::present(tx));
        })
        .map_err(|e| e.to_string())?;
        erx.recv().map_err(|e| e.to_string())??;
        let picked: apple_music::Picked =
            tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or(Ok(None)))
                .await
                .map_err(|e| e.to_string())?;
        let Some(song) = picked? else {
            return Ok(None);
        };
        choose_song(&app.state::<Paths>(), &file, &song)?;
        Ok(Some(song))
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (&file, &app);
        Err("apple-music-unsupported".into())
    }
}

/// PERF-04: the singer says yes to (or no to: `use_it` false) the song
/// that came with a set. Yes asks for access to Apple Music where that is
/// needed, and on the Mac checks that the song can be played.
#[tauri::command]
async fn apple_music_accept(
    file: String,
    use_it: bool,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let paths = app.state::<Paths>();
    let e = paths.entry(&file)?;
    let mut info = load_track_info(&paths, &file, &e);
    if !info.offered {
        return Ok(());
    }
    if !use_it {
        return save_track_info(&paths, &file, &e, &TrackInfo::default());
    }
    let Some(song) = info.apple.clone() else {
        return Err("apple-music-unsupported".into());
    };
    if !apple_music_available() {
        return Err("apple-music-unsupported".into());
    }
    #[cfg(target_os = "ios")]
    {
        let (atx, arx) = std::sync::mpsc::channel();
        apple_music::authorize(atx);
        let allowed = tauri::async_runtime::spawn_blocking(move || arx.recv().unwrap_or(false))
            .await
            .map_err(|e| e.to_string())?;
        if !allowed {
            return Err("apple-music-denied".into());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let id = song.store_id.clone();
        let ready = tauri::async_runtime::spawn_blocking(move || {
            if !apple_music::authorize() {
                return Err("apple-music-denied".to_string());
            }
            Ok(apple_music::can_play(&id))
        })
        .await
        .map_err(|e| e.to_string())??;
        if !ready {
            return Err("apple-music-cannot-play".into());
        }
    }
    let _ = &song;
    info.offered = false;
    save_track_info(&paths, &file, &e, &info)
}

/// PERF-04: the score no longer follows a song from Apple Music.
#[tauri::command]
fn apple_music_remove(file: String, paths: State<'_, Paths>) -> Result<(), String> {
    let e = paths.entry(&file)?;
    let mut info = load_track_info(&paths, &file, &e);
    info.apple = None;
    info.anchors.clear();
    info.offset_sec = 0.0;
    apple_music::set_current(None);
    save_track_info(&paths, &file, &e, &info)
}

/// PERF-04: where the bars of a score start in a recording, found by
/// listening from one known bar (`start`: played bar index and its second
/// in the recording). Gives a mark for that bar and every later one, and
/// how clearly a tempo was heard; `None` when none was. The beats and note
/// starts come from the timemap; `cantor_audio::beat` finds them in the
/// sound.
fn find_bars(
    tm: &cantor_timeline::Timemap,
    clip: &cantor_audio::AudioClip,
    start: (usize, f64),
) -> Option<(Vec<(usize, f64)>, f64)> {
    let all = tm.beat_times();
    // The played bar of every beat.
    let mut visit = 0usize;
    let mut bar_of = Vec::with_capacity(all.len());
    for (i, b) in all.iter().enumerate() {
        if b.1 && i > 0 {
            visit += 1;
        }
        bar_of.push(visit);
    }
    let first = bar_of.iter().position(|v| *v == start.0)?;
    let beats: Vec<f64> = all[first..].iter().map(|b| b.0).collect();
    let mut notes: Vec<f64> = tm
        .notes
        .iter()
        .map(|n| n.sec_on)
        .filter(|s| *s >= beats[0])
        .collect();
    notes.sort_by(f64::total_cmp);
    let moments = cantor_audio::beat::score_moments(&beats, &notes);
    let env = cantor_audio::beat::onset_envelope(clip);
    let fit = cantor_audio::beat::follow_beats(&env, &moments, start.1)?;
    let mut marks = Vec::new();
    for (i, b) in all.iter().enumerate().skip(first) {
        if i > first && !b.1 {
            continue;
        }
        let at = moments.partition_point(|m| m.0 < b.0 - 1e-9);
        marks.push((bar_of[i], *fit.times.get(at)?));
    }
    Some((marks, fit.confidence))
}

/// What `find_track_bars` answers.
#[derive(Serialize)]
struct FoundBars {
    anchors: Vec<(usize, f64)>,
    /// How clearly a tempo was heard (2.5 is the least that is accepted).
    confidence: f64,
}

/// PERF-04: find the bars of the score in its recording by listening, from
/// one known bar. Nothing is saved: the UI shows the result and saves it
/// with `set_track_info`. Fails with `no-beat` when no tempo can be heard.
#[tauri::command]
async fn find_track_bars(
    file: String,
    visit: usize,
    track_sec: f64,
    app: tauri::AppHandle,
) -> Result<FoundBars, String> {
    let (score_path, track_path) = {
        let paths = app.state::<Paths>();
        let e = paths.entry(&file)?;
        let score = e.score_file.clone().ok_or("no notes in this score")?;
        let track = e.track_file.clone().ok_or("no recording")?;
        (e.dir.join(score), paths.track_dir(&file, &e).join(track))
    };
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&score_path).map_err(|e| e.to_string())?;
        let score = cantor_score::parse_score_file(&bytes).map_err(|e| e.to_string())?;
        let tm = cantor_timeline::build_timemap(&score);
        // 22 kHz is plenty for where sounds begin, and quick to read.
        let clip = cantor_audio::decode_file(&track_path, 22_050)?;
        let (anchors, confidence) = find_bars(&tm, &clip, (visit, track_sec)).ok_or("no-beat")?;
        Ok(FoundBars {
            anchors,
            confidence,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// PERF-04: the score clock in step with the recording's bar anchors, and
/// the track settings with the offset that goes with it. All the time math
/// is `Timemap::following`.
fn follow_recording(
    tm: cantor_timeline::Timemap,
    info: &TrackInfo,
) -> (cantor_timeline::Timemap, TrackInfo) {
    let anchors: Vec<cantor_timeline::Anchor> = info
        .anchors
        .iter()
        .map(|&(visit, track_sec)| cantor_timeline::Anchor { visit, track_sec })
        .collect();
    match tm.following(&anchors) {
        Some((tm, offset_sec)) => (
            tm,
            TrackInfo {
                offset_sec,
                ..info.clone()
            },
        ),
        None => (tm, info.clone()),
    }
}

fn load_track_info(
    paths: &Paths,
    id: &str,
    entry: &cantor_library::import::LibraryEntry,
) -> TrackInfo {
    std::fs::read(
        paths
            .track_dir(id, entry)
            .join(format!("{}.track.json", entry.stem)),
    )
    .ok()
    .and_then(|b| serde_json::from_slice(&b).ok())
    .unwrap_or_default()
}

/// Build the engine for an opened score: synth, score channels, and the
/// backing track as an extra channel. Returns the mixer channels, the
/// duration and the sample rate.
#[allow(clippy::too_many_arguments)]
fn start_engine(
    paths: &Paths,
    player: &State<'_, Shared>,
    remote_slot: &State<'_, remote::SharedEngine>,
    entry: &cantor_library::import::LibraryEntry,
    tm: &cantor_timeline::Timemap,
    plan: &cantor_timeline::channels::ChannelPlan,
    track: Option<&String>,
    info: &TrackInfo,
    track_dir: &std::path::Path,
) -> Result<(Vec<ChannelInfo>, f64, u32), String> {
    let mut p = guard::lock(player);
    // Stop the old stream before opening a new one.
    p.stream = None;
    let sr = audio::output_sample_rate().unwrap_or(48_000);
    let synth = SoundFontSynth::open(&paths.soundfont, sr)?;
    let mut engine = Engine::new(synth, tm, plan, sr);
    let mut channels: Vec<ChannelInfo> = plan
        .channels
        .iter()
        .map(|c| ChannelInfo {
            label: c.label.clone(),
            role: format!("{:?}", c.role),
            number: c.number,
            program: c.program,
            default_program: c.program,
            instrument: gm_full_name(c.program).to_string(),
            pan: c.pan,
        })
        .collect();
    let mut backing = None;
    if let Some(t) = track {
        match cantor_audio::decode_file(&track_dir.join(t), sr) {
            Ok(clip) => {
                let bt = cantor_audio::BackingTrack::new(clip)
                    .with_offset(info.offset_sec)
                    .with_markers(
                        info.markers
                            .iter()
                            .map(|&(at_sec, page)| cantor_audio::TurnMarker { at_sec, page })
                            .collect(),
                    );
                backing = Some(bt.clone());
                engine.set_backing_track(bt);
                channels.push(ChannelInfo {
                    label: cantor_audio::BACKING_TRACK_LABEL.into(),
                    role: "Track".into(),
                    number: 0,
                    program: 0,
                    default_program: 0,
                    instrument: t
                        .rsplit_once('.')
                        .map(|(_, e)| e.to_uppercase())
                        .unwrap_or_default(),
                    pan: 0.0,
                });
            }
            Err(e) => log::warn!("backing track {t}: {e}"),
        }
    }
    let duration = engine.duration();
    let engine = Arc::new(Mutex::new(engine));
    p.stream = Some(audio::Output::start(engine.clone())?);
    *guard::lock(remote_slot) = Some(engine.clone());
    p.engine = Some(engine);
    p.channels = channels.len();
    p.render = Some(RenderSource {
        id: String::new(),
        title: entry.title.clone(),
        timemap: tm.clone(),
        plan: plan.clone(),
        defaults: Vec::new(),
        backing,
    });
    Ok((channels, duration, sr))
}

#[derive(Serialize)]
struct Status {
    playing: bool,
    position: f64,
    duration: f64,
    tempo: f64,
    /// PERF-04: position on the backing track (seconds), when there is one.
    track_position: Option<f64>,
    /// PERF-04: page-turn markers that fired since the last poll (pages).
    turns: Vec<u32>,
}

/// The 128 General MIDI instrument names (program 0-based).
const GM_NAMES: [&str; 128] = [
    "Acoustic Grand Piano",
    "Bright Acoustic Piano",
    "Electric Grand Piano",
    "Honky-tonk Piano",
    "Electric Piano 1",
    "Electric Piano 2",
    "Harpsichord",
    "Clavinet",
    "Celesta",
    "Glockenspiel",
    "Music Box",
    "Vibraphone",
    "Marimba",
    "Xylophone",
    "Tubular Bells",
    "Dulcimer",
    "Drawbar Organ",
    "Percussive Organ",
    "Rock Organ",
    "Church Organ",
    "Reed Organ",
    "Accordion",
    "Harmonica",
    "Tango Accordion",
    "Acoustic Guitar (nylon)",
    "Acoustic Guitar (steel)",
    "Electric Guitar (jazz)",
    "Electric Guitar (clean)",
    "Electric Guitar (muted)",
    "Overdriven Guitar",
    "Distortion Guitar",
    "Guitar Harmonics",
    "Acoustic Bass",
    "Electric Bass (finger)",
    "Electric Bass (pick)",
    "Fretless Bass",
    "Slap Bass 1",
    "Slap Bass 2",
    "Synth Bass 1",
    "Synth Bass 2",
    "Violin",
    "Viola",
    "Cello",
    "Contrabass",
    "Tremolo Strings",
    "Pizzicato Strings",
    "Orchestral Harp",
    "Timpani",
    "String Ensemble 1",
    "String Ensemble 2",
    "Synth Strings 1",
    "Synth Strings 2",
    "Choir Aahs",
    "Voice Oohs",
    "Synth Voice",
    "Orchestra Hit",
    "Trumpet",
    "Trombone",
    "Tuba",
    "Muted Trumpet",
    "French Horn",
    "Brass Section",
    "Synth Brass 1",
    "Synth Brass 2",
    "Soprano Sax",
    "Alto Sax",
    "Tenor Sax",
    "Baritone Sax",
    "Oboe",
    "English Horn",
    "Bassoon",
    "Clarinet",
    "Piccolo",
    "Flute",
    "Recorder",
    "Pan Flute",
    "Blown Bottle",
    "Shakuhachi",
    "Whistle",
    "Ocarina",
    "Lead 1 (square)",
    "Lead 2 (sawtooth)",
    "Lead 3 (calliope)",
    "Lead 4 (chiff)",
    "Lead 5 (charang)",
    "Lead 6 (voice)",
    "Lead 7 (fifths)",
    "Lead 8 (bass + lead)",
    "Pad 1 (new age)",
    "Pad 2 (warm)",
    "Pad 3 (polysynth)",
    "Pad 4 (choir)",
    "Pad 5 (bowed)",
    "Pad 6 (metallic)",
    "Pad 7 (halo)",
    "Pad 8 (sweep)",
    "FX 1 (rain)",
    "FX 2 (soundtrack)",
    "FX 3 (crystal)",
    "FX 4 (atmosphere)",
    "FX 5 (brightness)",
    "FX 6 (goblins)",
    "FX 7 (echoes)",
    "FX 8 (sci-fi)",
    "Sitar",
    "Banjo",
    "Shamisen",
    "Koto",
    "Kalimba",
    "Bagpipe",
    "Fiddle",
    "Shanai",
    "Tinkle Bell",
    "Agogo",
    "Steel Drums",
    "Woodblock",
    "Taiko Drum",
    "Melodic Tom",
    "Synth Drum",
    "Reverse Cymbal",
    "Guitar Fret Noise",
    "Breath Noise",
    "Seashore",
    "Bird Tweet",
    "Telephone Ring",
    "Helicopter",
    "Applause",
    "Gunshot",
];

fn gm_full_name(p: u8) -> &'static str {
    GM_NAMES[(p as usize).min(127)]
}

#[tauri::command]
fn list_scores(paths: State<'_, Paths>) -> Result<Vec<ScoreEntry>, String> {
    sweep_incoming(&paths);
    let st = store(&paths);
    let mut out = Vec::new();
    for (d, dir) in paths.dirs().iter().enumerate() {
        for e in cantor_library::import::list_library(&[dir]) {
            let file = format!("{d}:{}", e.stem);
            let title = st
                .metadata(&file)
                .map(|m| m.title.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or(e.title);
            out.push(ScoreEntry {
                file,
                title,
                playable: e.score_file.is_some(),
                pdf: e.pdf_file.is_some(),
                user: d == 1,
            });
        }
    }
    // The user's own order (dragged on the library screen), then by title.
    let order = st.in_score_order(
        out.iter()
            .map(|e| (e.file.clone(), e.title.clone()))
            .collect(),
    );
    let mut by_id: std::collections::HashMap<String, ScoreEntry> =
        out.into_iter().map(|e| (e.file.clone(), e)).collect();
    Ok(order
        .into_iter()
        .filter_map(|(id, _)| by_id.remove(&id))
        .collect())
}

/// URL path of a score's original PDF (for the cantor:// scheme), if any.
#[tauri::command]
fn pdf_url_of(file: String, paths: State<'_, Paths>) -> Result<Option<String>, String> {
    let entry = paths.entry(&file)?;
    let dir_index = file.split(':').next().unwrap_or("0").to_string();
    Ok(entry.pdf_file.as_ref().map(|f| format!("{dir_index}/{f}")))
}

/// LIB-03 from the page: recognise the text on a rendered first page (PNG
/// from pdf.js) on the device (Apple Vision, Swedish + English) and read
/// title, composer, arranger and lyricist from it. Runs off the main thread.
#[tauri::command]
async fn read_title_page(
    png: Vec<u8>,
    paths: State<'_, Paths>,
) -> Result<cantor_ocr::TitlePage, String> {
    let user = paths.user.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let t = std::time::Instant::now();
        let lines = cantor_ocr::recognize(&png, &["sv-SE", "en-US"]).map_err(|e| e.to_string())?;
        let ms = t.elapsed().as_millis();
        let m = cantor_ocr::guess_metadata(&lines);
        // Timing and result in Documents/.perf.log (read off the iPad).
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(user.join(".perf.log"))
        {
            use std::io::Write;
            let _ = writeln!(
                f,
                "ocr title page\t{ms} ms\t{} lines\t{:?}",
                lines.len(),
                m.title
            );
        }
        Ok(m)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// LIB-04: remember what the library opens on (grouping + selected tab).
#[tauri::command]
fn set_home_view(
    view: cantor_library::store::HomeView,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    let mut st = store(&paths);
    st.set_home_view(view);
    save_store(&st)
}

/// First run: remember that a one-time hint was dismissed.
#[tauri::command]
fn mark_hint_seen(id: String, paths: State<'_, Paths>) -> Result<(), String> {
    let mut st = store(&paths);
    st.mark_hint_seen(&id);
    save_store(&st)
}

/// LIB-10: the background converter (PDF -> notes on the device). Events go
/// to the UI as `convert` and a finished job posts a local notification.
fn start_converter(app: tauri::AppHandle) -> Option<convert::Converter> {
    #[cfg(all(
        feature = "homr",
        any(
            target_os = "ios",
            target_os = "macos",
            target_os = "android",
            target_os = "windows"
        )
    ))]
    {
        use tauri::{Emitter, Manager};
        // The iOS bundle puts resources under ChoirBird.app/assets; Android
        // copies them out of the APK into app data (android_assets.rs).
        #[cfg(not(target_os = "android"))]
        let res = app.path().resource_dir().ok()?;
        #[cfg(target_os = "android")]
        let res = app.path().app_data_dir().ok()?.join("bundled");
        let models = [
            res.join("resources/homr"),
            res.join("assets/resources/homr"),
        ]
        .into_iter()
        .find(|d| d.exists())?;
        let cache = app.path().app_cache_dir().ok()?.join("coreml");
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        let pages = apple_convert::CgPdfPages::default();
        #[cfg(target_os = "android")]
        let pages = android_pdf::AndroidPdfPages {
            app: app.clone(),
            tmp: app.path().app_cache_dir().ok()?.join("pdfpages"),
        };
        #[cfg(target_os = "windows")]
        let pages = windows_pdf::WinPdfPages::default();
        let h = app.clone();
        return Some(convert::Converter::start(
            move || homr_recognizer::HomrRecognizer::load(&models, &cache),
            pages,
            move |ev| {
                // Once per finished job: never for progress, never twice.
                if let convert::JobEvent::Done { id, title, .. } = &ev {
                    let lang_sv = h
                        .state::<UiLang>()
                        .0
                        .load(std::sync::atomic::Ordering::Relaxed);
                    let (t, b) = if lang_sv {
                        (
                            format!("{title} är klar"),
                            "Noterna är inlästa. Öppna stycket och spela.".to_string(),
                        )
                    } else {
                        (
                            format!("{title} is ready"),
                            "The notes are read. Open the piece and play.".to_string(),
                        )
                    };
                    #[cfg(any(target_os = "ios", target_os = "macos"))]
                    apple_convert::notify(id, &t, &b);
                    // Android and Windows: the notice in the app is enough.
                    #[cfg(any(target_os = "android", target_os = "windows"))]
                    let _ = (id, t, b);
                }
                selftest_log(&h, &ev);
                if let convert::JobEvent::Done { id, .. } = &ev {
                    let after = display_title(&h.state::<Paths>(), id);
                    selftest_log(
                        &h,
                        &convert::JobEvent::Failed {
                            id: id.clone(),
                            title: "selftest after".into(),
                            error: format!("title after: {after:?}"),
                        },
                    );
                }
                let _ = h.emit("convert", ev);
            },
        ));
    }
    #[allow(unreachable_code)]
    {
        let _ = app;
        None
    }
}

/// Written bars in playback order as 1-based runs, e.g. "1-6 3-5 7-11".
fn bar_runs(order: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &i in order {
        match runs.last_mut() {
            Some((_, e)) if *e + 1 == i => *e = i,
            _ => runs.push((i, i)),
        }
    }
    runs.iter()
        .map(|&(a, b)| {
            if a == b {
                format!("{}", a + 1)
            } else {
                format!("{}-{}", a + 1, b + 1)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// LIB-10 device check: launched with CHOIRBIRD_CONVERT_SELFTEST=<score id>
/// (only `xcrun devicectl ... launch --environment-variables` can set it),
/// the app converts that score at start and logs every event with its time
/// and the process's peak memory to Documents/convert-selftest.log.
#[cfg(all(
    feature = "homr",
    any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_os = "windows"
    )
))]
fn selftest_log(app: &tauri::AppHandle, ev: &convert::JobEvent) {
    use std::io::Write;
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    if std::env::var_os("CHOIRBIRD_CONVERT_SELFTEST").is_none() {
        return;
    }
    let t = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f32();
    let peak = peak_memory_mb();
    let user = app.state::<Paths>().user.clone();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(user.join("convert-selftest.log"))
    {
        let _ = writeln!(f, "{t:.1}s peak {peak} MB {ev:?}");
    }
}

/// The title the library shows for `id` (as `list_scores` picks it).
#[cfg(all(
    feature = "homr",
    any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_os = "windows"
    )
))]
fn display_title(paths: &Paths, id: &str) -> Option<String> {
    let e = paths.entry(id).ok()?;
    let st = store(paths);
    Some(
        st.metadata(id)
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or(e.title),
    )
}

/// Peak resident memory of this process in MB (ru_maxrss is bytes on Apple,
/// kilobytes on Linux and Android).
#[cfg(all(
    feature = "homr",
    any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_os = "windows"
    )
))]
fn peak_memory_mb() -> u64 {
    #[cfg(target_os = "windows")]
    return 0; // not measured there
    #[cfg(not(target_os = "windows"))]
    {
        let mut u = std::mem::MaybeUninit::<libc::rusage>::zeroed();
        // SAFETY: getrusage fills the struct; RUSAGE_SELF is always valid.
        let u = unsafe {
            libc::getrusage(libc::RUSAGE_SELF, u.as_mut_ptr());
            u.assume_init()
        };
        let unit = if cfg!(target_os = "android") {
            1024
        } else {
            1024 * 1024
        };
        u.ru_maxrss as u64 / unit
    }
}

/// LIB-10: read the notes of a PDF-only score on the device, in the
/// background. Returns at once; progress and the result arrive as `convert`
/// events. Errors only when this build has no note recognition.
#[tauri::command]
fn convert_score(
    file: String,
    paths: State<'_, Paths>,
    conv: State<'_, Option<convert::Converter>>,
) -> Result<(), String> {
    let Some(c) = conv.inner() else {
        return Err("on-device note recognition is not in this build".into());
    };
    if !file.starts_with("1:") {
        return Err("only scores in your own library can be converted".into());
    }
    let e = paths.entry(&file)?;
    let pdf = e.pdf_file.as_ref().ok_or("this score has no PDF")?;
    if e.score_file.is_some() {
        return Err("this score already has notes".into());
    }
    c.submit(convert::Job {
        id: file.clone(),
        title: e.title.clone(),
        pdf: e.dir.join(pdf),
    });
    Ok(())
}

/// The UI's language (true = Swedish), for texts the backend shows itself
/// (notifications). Set by the UI at start and when the language changes.
#[derive(Default)]
struct UiLang(std::sync::atomic::AtomicBool);

#[tauri::command]
fn set_ui_lang(lang: String, ui: State<'_, UiLang>, app: tauri::AppHandle) {
    ui.0.store(lang == "sv", std::sync::atomic::Ordering::Relaxed);
    // NFR-10: the menu bar follows the page's language.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if let Some(m) = app.try_state::<menu_lang::MenuTexts>() {
        m.apply(lang == "sv");
    }
    let _ = &app;
}

/// LIB-10: is on-device note recognition in this build, and what is queued.
#[tauri::command]
fn convert_status(conv: State<'_, Option<convert::Converter>>) -> (bool, Vec<String>) {
    match conv.inner() {
        Some(c) => (true, guard::lock(&c.busy).clone()),
        None => (false, Vec::new()),
    }
}

/// Settings > "Show Getting started": show these hints again.
#[tauri::command]
fn forget_hints(ids: Vec<String>, paths: State<'_, Paths>) -> Result<(), String> {
    let mut st = store(&paths);
    for id in ids {
        st.forget_hint(&id);
    }
    save_store(&st)
}

/// Save the manual order of the library (score ids) or of the setlist tabs.
#[tauri::command]
fn set_order(kind: String, ids: Vec<String>, paths: State<'_, Paths>) -> Result<(), String> {
    let mut st = store(&paths);
    match kind.as_str() {
        "scores" => st.set_score_order(ids),
        "setlists" => st.set_setlist_order(ids),
        _ => return Err(format!("unknown order {kind}")),
    }
    save_store(&st)
}

/// LIB-12: whether this device can scan sheet music with the camera.
#[tauri::command]
fn scan_available(app: tauri::AppHandle) -> bool {
    scan::available(&app)
}

/// LIB-12: show the system document scanner; the pages become one PDF score
/// named `name`. Returns the new score id, or None if the user cancelled.
#[tauri::command]
async fn scan_document(name: String, app: tauri::AppHandle) -> Result<Option<String>, String> {
    let a = app.clone();
    let pages = tauri::async_runtime::spawn_blocking(move || scan::scan(&a))
        .await
        .map_err(|e| e.to_string())??;
    let Some(pages) = pages else {
        return Ok(None);
    };
    let paths = app.state::<Paths>();
    let item = cantor_library::scan::save_scan(&paths.user, &name, &pages)?;
    log::info!("scan: {} page(s) saved as {}", pages.len(), item.stem);
    let id = format!("1:{}", item.stem);
    // Like a shared file: App opens a single new score at once, even if the
    // library view was rebuilt while the scanner was in front (Android).
    use tauri::Emitter;
    let _ = app.emit("library-changed", vec![id.clone()]);
    Ok(Some(id))
}

/// The file bytes of an `import_bytes` call: raw bytes (iOS, desktop) or,
/// on Android where Tauri only passes JSON, `{"data": "<base64>"}`.
fn import_body(body: &tauri::ipc::InvokeBody) -> Result<Vec<u8>, String> {
    match body {
        tauri::ipc::InvokeBody::Raw(b) => Ok(b.clone()),
        tauri::ipc::InvokeBody::Json(v) => v
            .get("data")
            .and_then(|d| d.as_str())
            .and_then(scan::base64_decode)
            .ok_or_else(|| "expected the file's bytes".into()),
    }
}

#[cfg(test)]
mod lib_01_import_body {
    use super::*;

    #[test]
    fn lib_01_import_takes_raw_bytes_or_base64_json_on_android() {
        let raw = tauri::ipc::InvokeBody::Raw(b"%PDF-1.4".to_vec());
        assert_eq!(import_body(&raw).unwrap(), b"%PDF-1.4");
        // Android: Tauri turns every body into JSON.
        let json = tauri::ipc::InvokeBody::Json(serde_json::json!({ "data": "JVBERi0xLjQ=" }));
        assert_eq!(import_body(&json).unwrap(), b"%PDF-1.4");
        let bad = tauri::ipc::InvokeBody::Json(serde_json::json!({ "x": 1 }));
        assert!(import_body(&bad).is_err());
    }
}

/// Import a file picked in the app (raw bytes, name in the `x-name` header).
#[tauri::command]
fn import_bytes(
    request: tauri::ipc::Request<'_>,
    paths: State<'_, Paths>,
) -> Result<Vec<String>, String> {
    let name = request
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or("missing file name")?;
    let bytes = import_body(request.body())?;
    let bytes = bytes.as_slice();
    let lower = name.to_lowercase();
    // DATA-04: a setlist or bundle is written twice (parked, then imported).
    let size = bytes.len() as u64;
    let need = if lower.ends_with(".4ss")
        || lower.ends_with(&format!(".{}", cantor_library::bundle::BUNDLE_EXT))
    {
        cantor_library::room::for_set(size)
    } else {
        cantor_library::room::for_import(size)
    };
    cantor_library::room::check(need, space::free(&paths.user))?;
    if lower.ends_with(&format!(".{}", cantor_library::backup::BACKUP_EXT)) {
        // Parked in Documents/Backups; the library screen asks before restoring.
        let dir = paths.user.join("Backups");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(file_safe(&name)), bytes).map_err(|e| e.to_string())?;
        return Ok(Vec::new());
    }
    if lower.ends_with(".4ss")
        || lower.ends_with(&format!(".{}", cantor_library::bundle::BUNDLE_EXT))
    {
        // Setlists (forScore .4ss, Cantor bundles) also create a setlist.
        let tmp = paths.user.join(".incoming");
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let path = tmp.join(file_safe(&name));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        let ids = import_path(&paths, &path);
        let _ = std::fs::remove_file(&path);
        if ids.is_empty() {
            return Err(format!("{name}: kunde inte läsas"));
        }
        return Ok(ids);
    }
    let items = cantor_library::import::import_file(&paths.user, &name, bytes)?;
    Ok(items.into_iter().map(|i| format!("1:{}", i.stem)).collect())
}

/// Export rehearsal audio (PLAY-11): `"mix"` renders what you hear (mixer,
/// tempo); `"parts"` renders one file per voice, each with that voice loud and
/// the others at -12 dB (the "My part" preset), so every singer gets a
/// learning track. Files go to Documents/Export (visible in Files) and the
/// share sheet opens. Returns the file names.
#[tauri::command]
async fn export_audio(
    what: String,
    format: Option<String>,
    app: tauri::AppHandle,
) -> Result<Vec<String>, String> {
    // PLAY-11: AAC (.m4a, small, the default) or 16-bit WAV.
    let ext = if format.as_deref() == Some("wav") {
        "wav"
    } else {
        "m4a"
    };
    let (jobs, out_dir, practice) = {
        let paths = app.state::<Paths>();
        let player = app.state::<Shared>();
        let p = guard::lock(&player);
        let src = p.render.as_ref().ok_or("no score open")?;
        // SET-04: learning tracks at normal tempo of a library score are
        // kept as its practice tracks, so a shared set carries them.
        let mut practice: Vec<(String, String)> = Vec::new();
        let engine = p.engine.as_ref().ok_or("no score open")?;
        let live = guard::lock(engine);
        let tempo = live.tempo_scale();
        let mix: Vec<(f32, bool, bool)> = (0..p.channels)
            .map(|i| {
                let m = live.mixer();
                (m.volume_db(i), m.muted(i), m.soloed(i))
            })
            .collect();
        let safe = |s: &str| {
            s.chars()
                .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
                .collect::<String>()
        };
        let tempo_tag = if (tempo - 1.0).abs() > 1e-6 {
            format!(" {}%", (tempo * 100.0).round())
        } else {
            String::new()
        };
        let mut jobs: Vec<(String, Option<usize>)> = Vec::new();
        if what == "parts" {
            for (i, c) in src.plan.channels.iter().enumerate() {
                if c.role.is_vocal() {
                    let name = format!(
                        "{} - {}{}.{ext}",
                        safe(&src.title),
                        safe(&c.label),
                        tempo_tag
                    );
                    if tempo_tag.is_empty() && !src.id.is_empty() {
                        practice.push((name.clone(), format!("{}.{ext}", safe(&c.label))));
                    }
                    jobs.push((name, Some(i)));
                }
            }
        } else {
            jobs.push((format!("{}{}.{ext}", safe(&src.title), tempo_tag), None));
        }
        let out_dir = paths.user.join("Export");
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let render = (
            src.timemap.clone(),
            src.plan.clone(),
            paths.soundfont.clone(),
            tempo,
            mix,
            src.backing.clone(),
        );
        let pdir = (!practice.is_empty()).then(|| practice_dir(&paths, &src.id));
        (
            jobs.into_iter()
                .map(|j| (j, render.clone()))
                .collect::<Vec<_>>(),
            out_dir,
            pdir.map(|d| (d, practice)),
        )
    };
    // Render off the UI thread; each job gets its own synth and engine.
    let out = out_dir.clone();
    let names = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for ((name, part), (tm, plan, sf, tempo, mix, backing)) in jobs {
            let sr = 44_100;
            let synth = SoundFontSynth::open(&sf, sr)?;
            let mut e = Engine::new(synth, &tm, &plan, sr);
            if let Some(mut bt) = backing {
                // The live track was decoded at the device rate; match the export.
                if bt.clip.sample_rate != sr {
                    bt.clip = std::sync::Arc::new(bt.clip.resampled(sr));
                }
                e.set_backing_track(bt);
            }
            e.set_tempo_scale(tempo);
            match part {
                Some(i) => e.mixer_mut().apply(Preset::MyPart(i)),
                None => {
                    for (i, &(db, mute, solo)) in mix.iter().enumerate() {
                        let m = e.mixer_mut();
                        m.set_volume_db(i, db);
                        m.set_mute(i, mute);
                        m.set_solo(i, solo);
                    }
                }
            }
            let wav = cantor_audio::export_wav(&mut e, 2.0);
            if name.ends_with(".m4a") {
                let (pcm, rate) = m4a::wav_pcm(&wav).ok_or("render produced no audio")?;
                m4a::write_m4a(&out.join(&name), &pcm, rate)?;
            } else {
                std::fs::write(out.join(&name), wav).map_err(|e| e.to_string())?;
            }
            names.push(name);
        }
        Ok(names)
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some((dir, list)) = practice {
        // Replace the score's practice tracks with this export.
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_ok() {
            for (from, to) in list {
                if let Err(e) = std::fs::copy(out_dir.join(&from), dir.join(&to)) {
                    log::warn!("practice track {to}: {e}");
                }
            }
        }
    }
    let files: Vec<PathBuf> = names.iter().map(|n| out_dir.join(n)).collect();
    share_on_main(&app, files)?;
    Ok(names)
}

/// DATA-03: back up the whole library (scores, notes, setlists, mixes) to
/// Documents/Export/Cantor <date>.cantorbackup and open the share sheet so it
/// can go to iCloud Drive, AirDrop or a computer. Returns the file name.
#[tauri::command]
async fn backup_library(app: tauri::AppHandle) -> Result<String, String> {
    let paths = app.state::<Paths>();
    let user = paths.user.clone();
    let out_dir = user.join("Export");
    let (name, path) =
        tauri::async_runtime::spawn_blocking(move || -> Result<(String, PathBuf), String> {
            let bytes = cantor_library::backup::backup(&user)?;
            std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let name = format!(
                "ChoirBird {}.{}",
                ymd(secs),
                cantor_library::backup::BACKUP_EXT
            );
            let path = out_dir.join(&name);
            std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            Ok((name, path))
        })
        .await
        .map_err(|e| e.to_string())??;
    // Android: files in the app are deleted with it, so the backup goes
    // where the user chooses. "" if they cancelled.
    #[cfg(target_os = "android")]
    {
        let (a, n) = (app.clone(), name.clone());
        let saved = tauri::async_runtime::spawn_blocking(move || {
            scan::save_file(&a, &path, &n, "application/octet-stream")
        })
        .await
        .map_err(|e| e.to_string())??;
        return Ok(if saved { name } else { String::new() });
    }
    #[allow(unreachable_code)]
    {
        share_on_main(&app, vec![path])?;
        Ok(name)
    }
}

/// `YYYY-MM-DD` (UTC) for a Unix time, without a date crate.
fn ymd(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// DATA-03: restore a backup picked in the app (raw bytes). The current
/// library is moved aside into Documents/.before-restore-<time>, never deleted.
#[tauri::command]
fn restore_library(
    request: tauri::ipc::Request<'_>,
    paths: State<'_, Paths>,
) -> Result<usize, String> {
    let bytes = import_body(request.body())?;
    let bytes = bytes.as_slice();
    let r = cantor_library::backup::restore(&paths.user, bytes)?;
    Ok(r.files)
}

/// Backups waiting to be restored (received from Files, AirDrop, Open in).
#[tauri::command]
fn pending_backups(paths: State<'_, Paths>) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(paths.user.join("Backups"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(&format!(".{}", cantor_library::backup::BACKUP_EXT)))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Restore a waiting backup by name, or discard it (`discard: true`).
#[tauri::command]
fn restore_pending(name: String, discard: bool, paths: State<'_, Paths>) -> Result<usize, String> {
    let p = paths.user.join("Backups").join(file_safe(&name));
    if discard {
        return std::fs::remove_file(&p)
            .map(|_| 0)
            .map_err(|e| e.to_string());
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    let r = cantor_library::backup::restore(&paths.user, &bytes)?;
    let _ = std::fs::remove_file(&p);
    Ok(r.files)
}

/// NFR-03/04 probe: the UI reports a timing; the backend adds the process
/// memory footprint and writes both to the log (Console / devicectl).
#[tauri::command]
fn perf_mark(name: String, ms: f64, paths: State<'_, Paths>) -> serde_json::Value {
    let mem = resident_mb();
    log::info!("perf {name}: {ms:.0} ms, memory {mem:.0} MB");
    // Also appended to Documents/.perf.log, readable off the device.
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.user.join(".perf.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{name}\t{ms:.0} ms\t{mem:.0} MB");
    }
    serde_json::json!({ "name": name, "ms": ms, "memory_mb": mem })
}

/// NFR-03 device self-test: `Some(ms since the Rust side started)` when the
/// app was launched with CHOIRBIRD_PERF_SELFTEST=1 (devicectl/simctl), so
/// the UI runs `lib/perfrun.ts`; `None` for everyone else. (Measured from
/// `run()`, so the time iOS takes to load the binary is not included.)
#[tauri::command]
fn perf_selftest() -> Option<f64> {
    std::env::var_os("CHOIRBIRD_PERF_SELFTEST")?;
    Some(started_at().elapsed().as_secs_f64() * 1000.0)
}

fn started_at() -> &'static std::time::Instant {
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T.get_or_init(std::time::Instant::now)
}

/// NFR-02 device soak (see `CHOIRBIRD_SOAK_SELFTEST` in `run`): play a score
/// for `minutes` on the real audio output and log, once a minute, how far
/// the audio clock (frames the device pulled through the engine) has moved
/// against the wall clock, and the memory footprint.
fn soak(h: tauri::AppHandle, spec: &str) {
    use std::io::Write;
    let (id, minutes) = match spec.rsplit_once(':') {
        Some((a, m)) if m.parse::<u64>().is_ok() && a.contains(':') => {
            (a.to_string(), m.parse().unwrap())
        }
        _ => (spec.to_string(), 120u64),
    };
    let log_path = h.state::<Paths>().user.join("soak.log");
    let line = |s: String| {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = writeln!(f, "{s}");
        }
    };
    // Let the UI settle first, so its start-up does not count.
    std::thread::sleep(std::time::Duration::from_secs(5));
    let opened = open_score(
        id.clone(),
        None,
        None,
        None,
        h.state::<Paths>(),
        h.state::<Shared>(),
        h.state::<remote::SharedEngine>(),
    );
    let opened = match opened {
        Ok(o) => o,
        Err(e) => return line(format!("soak {id}: open failed: {e}")),
    };
    let engine = match guard::lock(&h.state::<Shared>()).engine.clone() {
        Some(e) => e,
        None => return line(format!("soak {id}: no engine")),
    };
    let (f0, rate) = {
        let mut e = guard::lock(&engine);
        e.seek(0.0);
        e.play();
        (e.frames_rendered(), e.sample_rate())
    };
    let t0 = std::time::Instant::now();
    let m0 = resident_mb();
    line(format!(
        "soak {id} \"{}\" for {minutes} min at {rate} Hz; {} channels, {:.1} s per play; start memory {m0:.0} MB",
        opened.title,
        opened.channels.len(),
        opened.duration
    ));
    line("min\twall_s\taudio_s\tdrift_ms\tmem_MB\tplays\tplaying".into());
    let mut plays = 1u32;
    let mut next_log = 60u64;
    while t0.elapsed().as_secs() < minutes * 60 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let (frames, playing) = {
            let mut e = guard::lock(&engine);
            if e.finished() {
                // Start again: a choir member practising the piece on repeat.
                e.seek(0.0);
                e.play();
                plays += 1;
            }
            (e.frames_rendered(), e.is_playing())
        };
        let wall = t0.elapsed().as_secs_f64();
        if wall as u64 >= next_log {
            next_log += 60;
            let audio = (frames - f0) as f64 / rate as f64;
            line(format!(
                "{}\t{wall:.3}\t{audio:.3}\t{:.1}\t{:.0}\t{plays}\t{playing}",
                wall as u64 / 60,
                (audio - wall) * 1000.0,
                resident_mb()
            ));
        }
    }
    let frames = guard::lock(&engine).frames_rendered();
    let wall = t0.elapsed().as_secs_f64();
    let audio = (frames - f0) as f64 / rate as f64;
    guard::lock(&engine).pause();
    line(format!(
        "done: wall {wall:.3} s, audio {audio:.3} s, drift {:.1} ms ({:.2} ppm), memory {m0:.0} -> {:.0} MB, {plays} plays",
        (audio - wall) * 1000.0,
        (audio - wall) / wall * 1e6,
        resident_mb()
    ));
}

/// Physical memory footprint of this process in MB (what iOS uses for its
/// memory limit), via the Mach task_info call.
#[cfg(any(target_os = "ios", target_os = "macos"))]
fn resident_mb() -> f64 {
    #[repr(C)]
    #[derive(Default)]
    struct TaskVmInfo {
        virtual_size: u64,
        region_count: i32,
        page_size: i32,
        resident_size: u64,
        resident_size_peak: u64,
        device: u64,
        device_peak: u64,
        internal: u64,
        internal_peak: u64,
        external: u64,
        external_peak: u64,
        reusable: u64,
        reusable_peak: u64,
        purgeable_volatile_pmap: u64,
        purgeable_volatile_resident: u64,
        purgeable_volatile_virtual: u64,
        compressed: u64,
        compressed_peak: u64,
        compressed_lifetime: u64,
        phys_footprint: u64,
    }
    extern "C" {
        fn mach_task_self() -> u32;
        fn task_info(task: u32, flavor: i32, info: *mut TaskVmInfo, count: *mut u32) -> i32;
    }
    const TASK_VM_INFO: i32 = 22;
    let mut info = TaskVmInfo::default();
    let mut count = (std::mem::size_of::<TaskVmInfo>() / 4) as u32;
    // SAFETY: task_info writes at most `count` 32-bit words into `info`.
    let r = unsafe { task_info(mach_task_self(), TASK_VM_INFO, &mut info, &mut count) };
    if r == 0 {
        info.phys_footprint as f64 / 1_048_576.0
    } else {
        0.0
    }
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
fn resident_mb() -> f64 {
    0.0
}

/// LIB-06, COND-22: what an edit string from the UI asks for.
/// `"up"`/`"down"` (a step in the key), `"rest"`, and for the conductor's
/// editor `"step:<n>"`, `"acc:<alter>"`, `"dur:<type>:<dots>"`,
/// `"tie:1"`/`"tie:0"`, `"set:<step>:<alter>:<octave>"`.
fn note_edit_of(edit: &str) -> Result<cantor_score::NoteEdit, String> {
    use cantor_score::NoteEdit as E;
    let bad = || format!("unknown edit {edit}");
    let num = |s: &str| s.parse::<i32>().map_err(|_| bad());
    let pitch = |step: &str, alter: &str, octave: &str| -> Result<cantor_score::Pitch, String> {
        let step = match step {
            "C" => cantor_score::Step::C,
            "D" => cantor_score::Step::D,
            "E" => cantor_score::Step::E,
            "F" => cantor_score::Step::F,
            "G" => cantor_score::Step::G,
            "A" => cantor_score::Step::A,
            "B" => cantor_score::Step::B,
            _ => return Err(bad()),
        };
        Ok(cantor_score::Pitch {
            step,
            alter: num(alter)?,
            octave: num(octave)?,
        })
    };
    let kind = |k: &str| cantor_score::NoteType::from_name(k).ok_or_else(bad);
    let dots = |d: &str| d.parse::<u8>().ok().filter(|d| *d <= 2).ok_or_else(bad);
    let small = |n: &str| n.parse::<u8>().map_err(|_| bad());
    let f: Vec<&str> = edit.split(':').collect();
    Ok(match f.as_slice() {
        ["up"] => E::Step(1),
        ["down"] => E::Step(-1),
        ["rest"] => E::Rest,
        ["del"] => E::Delete,
        ["step", n] => E::Step(num(n)?),
        ["acc", a] if (-2..=2).contains(&num(a)?) => E::Accidental(num(a)?),
        ["dur", k, d] => E::Duration {
            kind: kind(k)?,
            dots: dots(d)?,
        },
        ["tie", on] => E::Tie(*on == "1"),
        ["set", step, alter, octave] => E::Set(pitch(step, alter, octave)?),
        ["chord", step, alter, octave] => E::ChordAdd(pitch(step, alter, octave)?),
        ["ins", "rest", k, d] => E::Insert {
            pitch: None,
            kind: kind(k)?,
            dots: dots(d)?,
        },
        ["ins", step, alter, octave, k, d] => E::Insert {
            pitch: Some(pitch(step, alter, octave)?),
            kind: kind(k)?,
            dots: dots(d)?,
        },
        ["time", b, t] => E::Time {
            beats: small(b)?,
            beat_type: small(t)?,
        },
        _ => return Err(bad()),
    })
}

/// COND-22: the versions before each note edit, per score, for undo and
/// redo while the app runs (the last 100).
#[derive(Default)]
struct NoteUndo(Mutex<std::collections::HashMap<String, UndoRedo>>);

/// Earlier versions (undo) and undone ones (redo) of a score's MusicXML.
type UndoRedo = (Vec<Vec<u8>>, Vec<Vec<u8>>);

/// The MusicXML of a user's score: (entry dir, file name, bytes).
fn user_score_xml(paths: &Paths, file: &str) -> Result<(PathBuf, String, Vec<u8>), String> {
    if !file.starts_with("1:") {
        return Err("bundled scores are read-only; import a copy to correct it".into());
    }
    let e = paths.entry(file)?;
    let name = e.score_file.ok_or("no MusicXML to correct")?;
    let bytes = std::fs::read(e.dir.join(&name)).map_err(|e| e.to_string())?;
    Ok((e.dir, name, bytes))
}

/// Save corrected MusicXML as plain `.musicxml` beside the score (an .mxl
/// is replaced by it). The very first version is kept in `.originals`.
fn save_score_xml(
    dir: &std::path::Path,
    name: &str,
    before: &[u8],
    out: &[u8],
) -> Result<(), String> {
    let (stem, _) = name.rsplit_once('.').unwrap_or((name, "musicxml"));
    let keep = dir.join(".originals");
    std::fs::create_dir_all(&keep).map_err(|e| e.to_string())?;
    let orig = keep.join(name);
    if !orig.exists() {
        std::fs::write(&orig, before).map_err(|e| e.to_string())?;
    }
    let target = dir.join(format!("{stem}.musicxml"));
    let tmp = target.with_extension("musicxml.tmp");
    std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    if target != dir.join(name) {
        let _ = std::fs::remove_file(dir.join(name));
    }
    Ok(())
}

/// LIB-06: correct one note of a user's score (OMR mistakes) and save it.
/// `edit`: see [`note_edit_of`]. The original is kept once in
/// Documents/.originals so the uncorrected file is never lost; each edit
/// can be undone (COND-22).
#[tauri::command]
fn correct_note(
    file: String,
    part: usize,
    measure: usize,
    note: usize,
    edit: String,
    paths: State<'_, Paths>,
    undo: State<'_, NoteUndo>,
) -> Result<(), String> {
    let op = note_edit_of(&edit)?;
    change_notes(&file, &paths, &undo, |xml| {
        cantor_score::edit_note(xml, part, measure, note, op).map_err(|e| e.to_string())
    })
}

/// Change the notes of a user score with `f`, save them, and keep the
/// version before for undo (COND-22).
fn change_notes(
    file: &str,
    paths: &Paths,
    undo: &NoteUndo,
    f: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    let (dir, name, bytes) = user_score_xml(paths, file)?;
    let xml =
        String::from_utf8_lossy(&cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?)
            .into_owned();
    let out = f(&xml)?;
    save_score_xml(&dir, &name, &bytes, out.as_bytes())?;
    let mut u = undo.0.lock().unwrap_or_else(|e| e.into_inner());
    let (back, fwd) = u.entry(file.to_string()).or_default();
    back.push(xml.into_bytes());
    if back.len() > 100 {
        back.remove(0);
    }
    fwd.clear();
    Ok(())
}

/// COND-22 phase 3: set (empty `text`: remove) lyric `verse` of a note;
/// `syllabic` is single, begin, middle or end.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn note_lyric(
    file: String,
    part: usize,
    measure: usize,
    note: usize,
    verse: u8,
    text: String,
    syllabic: Option<String>,
    paths: State<'_, Paths>,
    undo: State<'_, NoteUndo>,
) -> Result<(), String> {
    change_notes(&file, &paths, &undo, |xml| {
        cantor_score::edit_lyric(xml, part, measure, note, verse, &text, syllabic.as_deref())
            .map_err(|e| e.to_string())
    })
}

/// COND-22: undo (`redo` false) or redo the last note edit of `file`.
/// False when there is nothing to undo or redo.
#[tauri::command]
fn note_undo(
    file: String,
    redo: bool,
    paths: State<'_, Paths>,
    undo: State<'_, NoteUndo>,
) -> Result<bool, String> {
    let mut u = undo.0.lock().unwrap_or_else(|e| e.into_inner());
    let (back, fwd) = u.entry(file.clone()).or_default();
    let (from, to) = if redo { (fwd, back) } else { (back, fwd) };
    let Some(xml) = from.pop() else {
        return Ok(false);
    };
    let (dir, name, bytes) = user_score_xml(&paths, &file)?;
    let now = cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?;
    save_score_xml(&dir, &name, &bytes, &xml)?;
    to.push(now.to_vec());
    Ok(true)
}

/// COND-22: put the score's notes back as they were before the first
/// correction (the copy in `.originals`). Can be undone.
#[tauri::command]
fn note_original(
    file: String,
    paths: State<'_, Paths>,
    undo: State<'_, NoteUndo>,
) -> Result<bool, String> {
    let (dir, name, bytes) = user_score_xml(&paths, &file)?;
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name);
    let orig = ["musicxml", "mxl", "xml"]
        .iter()
        .map(|x| dir.join(".originals").join(format!("{stem}.{x}")))
        .find(|p| p.exists());
    let Some(orig) = orig else { return Ok(false) };
    let o = std::fs::read(&orig).map_err(|e| e.to_string())?;
    let xml = cantor_score::musicxml_bytes(&o).map_err(|e| e.to_string())?;
    let now = cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?;
    save_score_xml(&dir, &name, &bytes, &xml)?;
    let mut u = undo.0.lock().unwrap_or_else(|e| e.into_inner());
    let (back, fwd) = u.entry(file).or_default();
    back.push(now.to_vec());
    fwd.clear();
    Ok(true)
}

/// COND-22: a bar whose notes do not add up to the time signature.
#[derive(serde::Serialize, Debug, PartialEq)]
struct BarProblem {
    part: usize,
    measure: usize,
    number: String,
    voice: String,
    staff: u32,
    have: u32,
    want: u32,
}

/// COND-22: the bars of a score whose notes do not add up.
#[tauri::command]
fn bar_check(file: String, paths: State<'_, Paths>) -> Result<Vec<BarProblem>, String> {
    let e = paths.entry(&file)?;
    let Some(name) = e.score_file else {
        return Ok(Vec::new());
    };
    let bytes = std::fs::read(e.dir.join(&name)).map_err(|e| e.to_string())?;
    let xml = cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?;
    let xml = String::from_utf8_lossy(&xml);
    Ok(cantor_score::bar_check(&xml)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|b| BarProblem {
            part: b.part,
            measure: b.measure,
            number: b.number,
            voice: b.voice,
            staff: b.staff,
            have: b.have,
            want: b.want,
        })
        .collect())
}

/// LIB-10: a bar that note reading may have got wrong, for the user to check.
#[derive(serde::Serialize, Debug, PartialEq)]
struct BarToCheck {
    measure: usize,
    number: String,
    /// The parts in doubt, from 0.
    parts: Vec<usize>,
    /// The staves in doubt, from 0 at the top of the score.
    staves: Vec<usize>,
}

/// LIB-10: the bars still to check, first to last.
#[tauri::command]
fn bar_doubts(file: String, paths: State<'_, Paths>) -> Result<Vec<BarToCheck>, String> {
    let e = paths.entry(&file)?;
    e.score_file
        .map_or(Ok(Vec::new()), |name| bar_doubts_in(&e.dir, &e.stem, &name))
}

fn bar_doubts_in(dir: &std::path::Path, stem: &str, name: &str) -> Result<Vec<BarToCheck>, String> {
    let doubts = convert::read_doubts(&convert::doubts_path(dir, stem));
    if doubts.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(dir.join(name)).map_err(|e| e.to_string())?;
    let score = cantor_score::parse_score_file(&bytes).map_err(|e| e.to_string())?;
    let xml = cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?;
    let staves = cantor_score::staves_per_part(&String::from_utf8_lossy(&xml))?;
    let part_of: Vec<usize> = staves
        .iter()
        .enumerate()
        .flat_map(|(p, &n)| std::iter::repeat_n(p, n as usize))
        .collect();
    let mut out: Vec<BarToCheck> = Vec::new();
    for d in doubts {
        let part = part_of.get(d.staff).copied().unwrap_or(0);
        // The notes may have been replaced by a shorter piece since.
        let Some(m) = score
            .parts
            .get(part)
            .and_then(|p| p.measures.get(d.measure))
        else {
            continue;
        };
        match out.last_mut().filter(|b| b.measure == d.measure) {
            Some(b) => {
                if !b.parts.contains(&part) {
                    b.parts.push(part);
                }
                b.staves.push(d.staff);
            }
            None => out.push(BarToCheck {
                measure: d.measure,
                number: m.number.clone(),
                parts: vec![part],
                staves: vec![d.staff],
            }),
        }
    }
    Ok(out)
}

/// LIB-10: the user has checked a bar. False when it was not to be checked.
#[tauri::command]
fn bar_checked(file: String, measure: usize, paths: State<'_, Paths>) -> Result<bool, String> {
    let e = paths.entry(&file)?;
    Ok(bar_checked_in(&e.dir, &e.stem, measure))
}

fn bar_checked_in(dir: &std::path::Path, stem: &str, measure: usize) -> bool {
    let path = convert::doubts_path(dir, stem);
    let mut doubts = convert::read_doubts(&path);
    let before = doubts.len();
    doubts.retain(|d| d.measure != measure);
    if doubts.len() == before {
        return false;
    }
    convert::save_doubts(&path, &doubts);
    true
}

/// LIB-13: one staff, for the "What are these staves?" dialog.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct StaffDto {
    /// Clef sign: "G", "F", "C", "percussion".
    pub clef: String,
    pub clef_octave: i32,
}

/// LIB-13: what one staff becomes (see `cantor_score::StaffRole`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct StaffRoleDto {
    pub name: String,
    pub program: Option<u8>,
    pub octave_down: bool,
    /// The UI's choice id ("song", "piano", "guitar", "soprano", ...), kept
    /// so the dialog shows it again.
    #[serde(default)]
    pub kind: String,
}

#[derive(serde::Serialize, serde::Deserialize, Default, Debug)]
pub struct StaffLayoutDto {
    pub staves: Vec<StaffDto>,
    /// The layout chosen earlier, if any: one role per staff.
    pub roles: Option<Vec<StaffRoleDto>>,
    /// The preset chosen earlier ("song_piano", ..., "custom").
    pub preset: Option<String>,
    /// LIB-14: the systems (lines) of the score as read.
    #[serde(default)]
    pub systems: Vec<SystemDto>,
    /// LIB-14: choices made per system.
    #[serde(default)]
    pub choices: Vec<SystemChoiceDto>,
    /// LIB-14: what each system is now (choices over the layout); empty
    /// before a layout is chosen.
    #[serde(default)]
    pub per_system: Vec<Vec<StaffRoleDto>>,
    /// LIB-14: false for a score received in a set (no reading of our own).
    #[serde(default)]
    pub editable: bool,
}

/// LIB-14: one system (line of music).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct SystemDto {
    pub first_measure: usize,
    pub measures: usize,
    pub clefs: Vec<StaffDto>,
}

/// LIB-14: what the staves of one system are, from there on or `only`
/// for that system.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct SystemChoiceDto {
    pub system: usize,
    #[serde(default)]
    pub only: bool,
    #[serde(default)]
    pub preset: String,
    pub roles: Vec<StaffRoleDto>,
}

/// LIB-14: the saved arrangement of a score (`.originals/<stem>.arrangement.json`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ArrangementDto {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub choices: Vec<SystemChoiceDto>,
    /// Came with a received set (SET-02): applied, not changed here.
    #[serde(default)]
    pub received: bool,
}

fn one() -> u32 {
    1
}

/// The score as recognised, before any staff layout: kept in `.originals`
/// so the layout can be chosen again.
fn staves_source(dir: &std::path::Path, stem: &str) -> std::path::PathBuf {
    dir.join(".originals")
        .join(format!("{stem}.staves-source.musicxml"))
}

fn staves_choice(dir: &std::path::Path, stem: &str) -> std::path::PathBuf {
    dir.join(".originals").join(format!("{stem}.staves.json"))
}

/// LIB-14: the arrangement per system; kept when the score is read again.
pub(crate) fn arrangement_file(dir: &std::path::Path, stem: &str) -> std::path::PathBuf {
    dir.join(".originals")
        .join(format!("{stem}.arrangement.json"))
}

/// LIB-14: our own arrangement, else the one a received set brought
/// (`<stem>.arrangement.json` beside the score, SET-02), marked received.
fn read_arrangement(dir: &std::path::Path, stem: &str) -> ArrangementDto {
    let read = |p: std::path::PathBuf| -> Option<ArrangementDto> {
        serde_json::from_slice(&std::fs::read(p).ok()?).ok()
    };
    read(arrangement_file(dir, stem))
        .or_else(|| {
            read(dir.join(format!("{stem}.arrangement.json"))).map(|a| ArrangementDto {
                received: true,
                ..a
            })
        })
        .unwrap_or_default()
}

fn to_role(r: &StaffRoleDto) -> cantor_score::StaffRole {
    cantor_score::StaffRole {
        name: r.name.clone(),
        program: r.program,
        octave_down: r.octave_down,
    }
}

fn score_stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn read_xml(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(
        String::from_utf8_lossy(&cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?)
            .into_owned(),
    )
}

/// LIB-13: the staves of a score (as first recognised) and the layout
/// chosen for them so far.
fn staff_layout_in(dir: &std::path::Path, name: &str) -> Result<StaffLayoutDto, String> {
    let stem = score_stem(name);
    let src = staves_source(dir, stem);
    let cur = dir.join(name);
    let xml = read_xml(if src.exists() { &src } else { &cur })?;
    let staves = cantor_score::staves(&xml)?
        .into_iter()
        .map(|s| StaffDto {
            clef: s.clef,
            clef_octave: s.clef_octave,
        })
        .collect();
    let saved: Option<(String, Vec<StaffRoleDto>)> = std::fs::read(staves_choice(dir, stem))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let sys = cantor_score::systems(&xml)?;
    let arr = read_arrangement(dir, stem);
    let per_system = match &saved {
        Some((_, base)) => {
            let ch: Vec<cantor_score::SystemChoice<StaffRoleDto>> = arr
                .choices
                .iter()
                .map(|c| cantor_score::SystemChoice {
                    system: c.system,
                    only: c.only,
                    roles: c.roles.clone(),
                })
                .collect();
            cantor_score::resolve_arrangement(&sys, base, &ch)
        }
        None => Vec::new(),
    };
    // A received score has its arrangement but no reading of our own.
    let editable = !arr.received;
    Ok(StaffLayoutDto {
        staves,
        preset: saved.as_ref().map(|s| s.0.clone()),
        roles: saved.map(|s| s.1),
        systems: sys
            .into_iter()
            .map(|s| SystemDto {
                first_measure: s.first_measure,
                measures: s.measures,
                clefs: s
                    .clefs
                    .into_iter()
                    .map(|(clef, clef_octave)| StaffDto { clef, clef_octave })
                    .collect(),
            })
            .collect(),
        choices: arr.choices,
        per_system,
        editable,
    })
}

/// LIB-13: rewrite the score with one part per group of staves. Always
/// starts from the score as recognised, so it can be changed again.
fn set_staff_layout_in(
    dir: &std::path::Path,
    name: &str,
    preset: &str,
    roles: &[StaffRoleDto],
) -> Result<String, String> {
    let stem = score_stem(name);
    let src = staves_source(dir, stem);
    let path = dir.join(name);
    if !src.exists() {
        std::fs::create_dir_all(dir.join(".originals")).map_err(|e| e.to_string())?;
        std::fs::write(&src, read_xml(&path)?).map_err(|e| e.to_string())?;
    }
    let xml = read_xml(&src)?;
    let r: Vec<cantor_score::StaffRole> = roles.iter().map(to_role).collect();
    // LIB-14: the choices per system still hold over a new layout.
    let choices: Vec<cantor_score::SystemChoice> = read_arrangement(dir, stem)
        .choices
        .iter()
        .map(|c| cantor_score::SystemChoice {
            system: c.system,
            only: c.only,
            roles: c.roles.iter().map(to_role).collect(),
        })
        .collect();
    let out = cantor_score::apply_arrangement(&xml, &r, &choices)?;
    let target = dir.join(format!("{stem}.musicxml"));
    let tmp = target.with_extension("musicxml.tmp");
    std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    if target != path {
        let _ = std::fs::remove_file(&path);
    }
    let choice = serde_json::to_vec(&(preset, roles)).map_err(|e| e.to_string())?;
    std::fs::write(staves_choice(dir, stem), choice).map_err(|e| e.to_string())?;
    Ok(target
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default())
}

/// LIB-14: save the choices per system and rewrite the score. Needs a
/// layout (LIB-13) to fall back on; an empty list resets to it.
fn set_arrangement_in(
    dir: &std::path::Path,
    name: &str,
    choices: &[SystemChoiceDto],
) -> Result<String, String> {
    let stem = score_stem(name);
    if read_arrangement(dir, stem).received {
        return Err("this arrangement came with the set and is read-only".into());
    }
    let (preset, roles): (String, Vec<StaffRoleDto>) = std::fs::read(staves_choice(dir, stem))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("choose the staves first")?;
    std::fs::create_dir_all(dir.join(".originals")).map_err(|e| e.to_string())?;
    let arr = ArrangementDto {
        version: 1,
        choices: choices.to_vec(),
        received: false,
    };
    std::fs::write(
        arrangement_file(dir, stem),
        serde_json::to_vec(&arr).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    set_staff_layout_in(dir, name, &preset, &roles)
}

#[tauri::command]
fn set_arrangement(
    file: String,
    choices: Vec<SystemChoiceDto>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    if !file.starts_with("1:") {
        return Err("bundled scores are read-only; import a copy to change it".into());
    }
    let e = paths.entry(&file)?;
    let name = e.score_file.ok_or("this score has no notes yet")?;
    set_arrangement_in(&e.dir, &name, &choices).map(|_| ())
}

#[tauri::command]
fn staff_layout(file: String, paths: State<'_, Paths>) -> Result<StaffLayoutDto, String> {
    let e = paths.entry(&file)?;
    let name = e.score_file.ok_or("this score has no notes yet")?;
    staff_layout_in(&e.dir, &name)
}

#[tauri::command]
fn set_staff_layout(
    file: String,
    preset: String,
    roles: Vec<StaffRoleDto>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    if !file.starts_with("1:") {
        return Err("bundled scores are read-only; import a copy to change it".into());
    }
    let e = paths.entry(&file)?;
    let name = e.score_file.ok_or("this score has no notes yet")?;
    set_staff_layout_in(&e.dir, &name, &preset, &roles).map(|_| ())
}

/// PERF-04: attach a recording (raw bytes, name in `x-name`) to a score as
/// its backing track, `<stem>.track.<ext>`. Replaces an earlier track.
#[tauri::command]
fn attach_track(request: tauri::ipc::Request<'_>, paths: State<'_, Paths>) -> Result<(), String> {
    let h = |k: &str| {
        request
            .headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(percent_decode)
    };
    let file = h("x-score").ok_or("missing score")?;
    let name = h("x-name").ok_or("missing file name")?;
    let bytes = import_body(request.body())?;
    let bytes = bytes.as_slice();
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default();
    if !cantor_library::import::TRACK_EXT.contains(&ext.as_str()) {
        return Err(format!(
            "{name}: ChoirBird plays M4A, MP3, WAV, FLAC and AIFF recordings"
        ));
    }
    // Check it decodes before keeping it.
    cantor_audio::decode_audio(bytes, Some(&ext), 44_100).map_err(|e| format!("{name}: {e}"))?;
    let e = paths.entry(&file)?;
    // Bundled scores: the track goes to the user folder under the same name,
    // so it still belongs to the score (later folders win in the listing).
    let dir = if file.starts_with("1:") {
        e.dir.clone()
    } else {
        paths.user.clone()
    };
    if let Some(old) = &e.track_file {
        let _ = std::fs::remove_file(e.dir.join(old));
    }
    std::fs::write(dir.join(format!("{}.track.{ext}", e.stem)), bytes)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// PERF-04: remove a score's backing track (and its settings).
#[tauri::command]
fn remove_track(file: String, paths: State<'_, Paths>) -> Result<(), String> {
    let e = paths.entry(&file)?;
    let dir = paths.track_dir(&file, &e);
    if let Some(t) = &e.track_file {
        std::fs::remove_file(dir.join(t)).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(dir.join(format!("{}.track.json", e.stem)));
    Ok(())
}

/// PERF-04: save offset and page-turn markers, and apply them live.
#[tauri::command]
fn set_track_info(
    file: String,
    offset_sec: f64,
    markers: Vec<(f64, u32)>,
    anchors: Option<Vec<(usize, f64)>>,
    paths: State<'_, Paths>,
    player: State<'_, Shared>,
) -> Result<(), String> {
    let e = paths.entry(&file)?;
    let mut info = load_track_info(&paths, &file, &e);
    info.offset_sec = offset_sec;
    // Bar anchors take effect when the score is opened again (they change
    // the score clock); `None` keeps them.
    if let Some(mut a) = anchors {
        a.retain(|x| x.1.is_finite());
        a.sort_by_key(|x| x.0);
        info.anchors = a;
    }
    info.markers = markers.clone();
    info.markers.sort_by(|a, b| a.0.total_cmp(&b.0));
    save_track_info(&paths, &file, &e, &info)?;
    apple_music::set_offset(offset_sec);
    let _ = with_engine(&player, |eng| {
        eng.set_backing_offset(offset_sec);
        eng.set_turn_markers(
            markers
                .iter()
                .map(|&(at_sec, page)| cantor_audio::TurnMarker { at_sec, page })
                .collect(),
        );
    });
    Ok(())
}

/// DATA-02: this device's stable id for the sync log (created once).
/// This library's sync device id, if it has one (`create`: make one).
pub(crate) fn device_id_at(library: &std::path::Path, create: bool) -> Option<String> {
    let p = library.join(".sync").join("device-id");
    if let Ok(s) = std::fs::read_to_string(&p) {
        let s = s.trim().to_string();
        if cantor_sync::valid_device_id(&s) {
            return Some(s);
        }
    }
    create.then(|| {
        device_id(&Paths {
            user: library.to_path_buf(),
            scores: PathBuf::new(),
            soundfont: PathBuf::new(),
        })
    })
}

fn device_id(paths: &Paths) -> String {
    let p = paths.user.join(".sync").join("device-id");
    if let Ok(s) = std::fs::read_to_string(&p) {
        let s = s.trim().to_string();
        if cantor_sync::valid_device_id(&s) {
            return s;
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let id = format!("dev-{:x}-{:x}", secs, std::process::id());
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&paths.user));
    let _ = std::fs::write(&p, &id);
    id
}

/// COND-19: the system's folder dialog (Mac, Windows). None when cancelled.
#[cfg(desktop)]
pub(crate) async fn pick_folder(app: &tauri::AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .ok()
        .flatten()?;
    picked
        .into_path()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// The chosen sync folder, if any (resolved from its bookmark).
pub(crate) fn sync_folder(paths: &Paths) -> Option<PathBuf> {
    let b = std::fs::read(folder::bookmark_path(&paths.user)).ok()?;
    folder::resolve(&b)
}

#[derive(Serialize)]
struct SyncStatus {
    folder: Option<String>,
    sent: usize,
    received: usize,
    changed: usize,
    pending: usize,
}

/// DATA-02: sync the library with the chosen folder now. Returns what
/// happened; `folder: None` when no folder is chosen.
#[tauri::command]
async fn sync_now(app: tauri::AppHandle) -> Result<SyncStatus, String> {
    let paths = app.state::<Paths>();
    let Some(shared) = sync_folder(&paths) else {
        return Ok(SyncStatus {
            folder: None,
            sent: 0,
            received: 0,
            changed: 0,
            pending: 0,
        });
    };
    let user = paths.user.clone();
    let id = device_id(&paths);
    let name = shared.file_name().map(|n| n.to_string_lossy().to_string());
    let r = tauri::async_runtime::spawn_blocking(move || {
        let r = cantor_sync::SyncFolder::open(&shared, &id)?.sync(&user)?;
        // COND-19: the conductor's shared settings, then the account's
        // server choirs (a choir made on another computer shows here).
        match shared_settings::exchange(&user, &shared, &id) {
            Ok(changed) if !changed.is_empty() => log::info!("shared settings: {changed:?}"),
            Ok(_) => {}
            Err(e) => log::warn!("shared settings: {e}"),
        }
        choir::refresh_server_choirs(&user);
        Ok::<_, String>(r)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(SyncStatus {
        folder: name,
        sent: r.sent,
        received: r.received,
        changed: r.files_written
            + r.files_removed
            + r.docs_written
            + r.docs_removed
            + usize::from(r.store_written),
        pending: r.pending,
    })
}

/// DATA-02: choose the sync folder (iOS: the Files folder picker; desktop:
/// a path argument). Returns the folder name.
#[tauri::command]
async fn choose_sync_folder(
    path: Option<String>,
    app: tauri::AppHandle,
) -> Result<Option<String>, String> {
    let paths = app.state::<Paths>();
    let bookmark: Option<Vec<u8>> = {
        #[cfg(target_os = "ios")]
        {
            let _ = &path;
            let (tx, rx) = std::sync::mpsc::channel();
            let (etx, erx) = std::sync::mpsc::channel();
            app.run_on_main_thread(move || {
                let _ = etx.send(folder::present(tx));
            })
            .map_err(|e| e.to_string())?;
            erx.recv().map_err(|e| e.to_string())??;
            tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
                .await
                .map_err(|e| e.to_string())?
        }
        #[cfg(not(target_os = "ios"))]
        {
            match path {
                Some(p) => Some(p.into_bytes()),
                // COND-19: no path given on a desktop: ask with a dialog.
                #[cfg(desktop)]
                None => pick_folder(&app).await.map(|p| p.into_bytes()),
                #[cfg(not(desktop))]
                None => None,
            }
        }
    };
    let Some(b) = bookmark else {
        return Ok(None);
    };
    // COND-19: never a choir's shared folder, nor one holding it or in it.
    if let Some(dir) = folder::resolve(&b) {
        choir::apart_from_choirs(&paths, &dir)?;
    }
    let bp = folder::bookmark_path(&paths.user);
    std::fs::create_dir_all(bp.parent().unwrap_or(&paths.user)).map_err(|e| e.to_string())?;
    std::fs::write(&bp, &b).map_err(|e| e.to_string())?;
    Ok(sync_folder(&paths).and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())))
}

/// DATA-02: stop syncing (the shared folder is left as it is).
#[tauri::command]
fn forget_sync_folder(paths: State<'_, Paths>) -> Result<(), String> {
    let _ = std::fs::remove_file(folder::bookmark_path(&paths.user));
    Ok(())
}

/// Name of the chosen sync folder, if any.
#[tauri::command]
fn sync_folder_name(paths: State<'_, Paths>) -> Option<String> {
    sync_folder(&paths).and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
}

/// Open the share sheet for files (on the UI thread, as UIKit requires).
fn share_on_main(app: &tauri::AppHandle, files: Vec<PathBuf>) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(share::share_files(&files));
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

fn file_safe(s: &str) -> String {
    s.chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect()
}

fn read_annotations(paths: &Paths, id: &str) -> Option<cantor_annotations::Document> {
    std::fs::read_to_string(annotations_path(paths, id))
        .ok()
        .and_then(|s| cantor_annotations::Document::from_json(&s).ok())
}

/// Page count of a PDF (`/Type /Page` objects), enough to check that a PDF
/// and a MusicXML layout describe the same engraving.
fn pdf_page_count(bytes: &[u8]) -> Option<u32> {
    let pat = b"/Type";
    let mut n = 0u32;
    let mut i = 0;
    while let Some(pos) = bytes[i..].windows(pat.len()).position(|w| w == pat) {
        let rest = &bytes[i + pos + pat.len()..];
        let rest = &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
        if rest.starts_with(b"/Page") && !rest.starts_with(b"/Pages") {
            n += 1;
        }
        i += pos + pat.len();
    }
    (n > 0).then_some(n)
}

/// LIB-05: measure boxes on the score's PDF. A `<stem>.measures.json` (from
/// OMR, or written by hand) wins. Otherwise, when the PDF was engraved from
/// the same MusicXML (MuseScore and other notation programs write page
/// layout into the file), the boxes are computed from that layout, if the
/// page counts agree, and cached next to the score.
fn measure_map(e: &cantor_library::import::LibraryEntry) -> Option<Vec<serde_json::Value>> {
    let path = e.dir.join(format!("{}.measures.json", e.stem));
    if let Some(v) = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
    {
        return Some(v);
    }
    let score = std::fs::read(e.dir.join(e.score_file.as_ref()?)).ok()?;
    let pdf = std::fs::read(e.dir.join(e.pdf_file.as_ref()?)).ok()?;
    let boxes = cantor_score::layout_measure_boxes(&score)?;
    let last_page = boxes.iter().map(|b| b.page).max()?;
    if pdf_page_count(&pdf) != Some(last_page) {
        return None;
    }
    let v: Vec<serde_json::Value> = boxes
        .iter()
        .map(|b| serde_json::json!({ "page": b.page, "x": b.x, "y": b.y, "w": b.w, "h": b.h, "source": "layout" }))
        .collect();
    // Cache in the user's library only (bundled scores are read-only).
    let _ =
        cantor_library::import::write_atomic(&path, &serde_json::to_vec(&v).unwrap_or_default());
    Some(v)
}

/// The PDF of a score with its annotations drawn in (ANN-05), or the plain
/// PDF when there are none.
fn annotated_pdf(paths: &Paths, id: &str) -> Result<Option<Vec<u8>>, String> {
    let e = paths.entry(id)?;
    let Some(pdf) = &e.pdf_file else {
        return Ok(None);
    };
    let bytes = std::fs::read(e.dir.join(pdf)).map_err(|e| e.to_string())?;
    // Bar-anchored notes (drawn on the notation or the page) go where the
    // PDF measure map puts their bar (ANN-04/05).
    let map: Vec<cantor_annotations::Rect> = measure_map(&e)
        .map(|v| {
            v.iter()
                .map(|b| {
                    let g = |k: &str| b.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    cantor_annotations::Rect {
                        page: g("page") as u32,
                        x: g("x"),
                        y: g("y"),
                        w: g("w"),
                        h: g("h"),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(match read_annotations(paths, id) {
        Some(doc) if !doc.items.is_empty() => {
            cantor_annotations::annotate_pdf_with_layout(&bytes, &doc, &|m| map.get(m).copied())?
        }
        _ => bytes,
    }))
}

/// Export and share: `"pdf"` the annotated PDF (ANN-05), `"4sc"` a forScore
/// score (LIB-09) of the score `id`; `"setlist"` a Cantor bundle with scores,
/// annotations and mixes (SET-02) or `"4ss"` a forScore setlist (LIB-09) of
/// the setlist `id`. Files go to Documents/Export. Returns the file name.
#[tauri::command]
async fn export_item(kind: String, id: String, app: tauri::AppHandle) -> Result<String, String> {
    let paths = app.state::<Paths>();
    let out_dir = paths.user.join("Export");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let title_of = |sid: &str| -> String {
        let st = store(&paths);
        st.metadata(sid)
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .or_else(|| paths.entry(sid).ok().map(|e| e.title))
            .unwrap_or_else(|| sid.to_string())
    };
    let (name, bytes) = match kind.as_str() {
        "pdf" | "4sc" => {
            let pdf = annotated_pdf(&paths, &id)?.ok_or("stycket har ingen PDF")?;
            let title = title_of(&id);
            if kind == "pdf" {
                (format!("{}.pdf", file_safe(&title)), pdf)
            } else {
                (
                    format!("{}.4sc", file_safe(&title)),
                    cantor_library::forscore::write_4sc(&title, &pdf),
                )
            }
        }
        "setlist" | "4ss" => {
            let st = store(&paths);
            let sl = st.setlist(&id).ok_or("listan finns inte")?.clone();
            let ids: Vec<String> = sl
                .items
                .iter()
                .filter_map(|it| match it {
                    cantor_library::store::SetItem::Score { score, .. } => Some(score.clone()),
                    _ => None,
                })
                .collect();
            if kind == "4ss" {
                let mut items = Vec::new();
                for sid in &ids {
                    if let Some(pdf) = annotated_pdf(&paths, sid)? {
                        items.push((title_of(sid), pdf));
                    }
                }
                (
                    format!("{}.4ss", file_safe(&sl.name)),
                    cantor_library::forscore::write_4ss(&sl.name, &items),
                )
            } else {
                setlist_bundle(&paths, &id)?
            }
        }
        _ => return Err(format!("unknown export {kind}")),
    };
    let path = out_dir.join(&name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    share_on_main(&app, vec![path])?;
    Ok(name)
}

/// SET-02/04, COND-06: a setlist as a `.cantorset` (file name, bytes): its
/// scores' files, annotations, metadata, settings, instructions and
/// practice tracks.
fn setlist_bundle(paths: &Paths, id: &str) -> Result<(String, Vec<u8>), String> {
    let st = store(paths);
    let sl = st.setlist(id).ok_or("listan finns inte")?.clone();
    let title_of = |sid: &str| -> String {
        st.metadata(sid)
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .or_else(|| paths.entry(sid).ok().map(|e| e.title))
            .unwrap_or_else(|| sid.to_string())
    };
    let ids: Vec<String> = sl
        .items
        .iter()
        .filter_map(|it| match it {
            cantor_library::store::SetItem::Score { score, .. } => Some(score.clone()),
            _ => None,
        })
        .collect();
    let mut scores = Vec::new();
    for sid in &ids {
        let Ok(e) = paths.entry(sid) else { continue };
        let mut files = Vec::new();
        let measures = format!("{}.measures.json", e.stem);
        for f in [e.score_file.clone(), e.pdf_file.clone(), Some(measures)]
            .into_iter()
            .flatten()
        {
            if let Ok(b) = std::fs::read(e.dir.join(&f)) {
                files.push((f, b));
            }
        }
        // LIB-14: the arrangement per system goes with the set.
        let arr = read_arrangement(&e.dir, &e.stem);
        if !arr.choices.is_empty() {
            if let Ok(b) = serde_json::to_vec(&arr) {
                files.push((format!("{}.arrangement.json", e.stem), b));
            }
        }
        scores.push(cantor_library::bundle::BundleScore {
            id: sid.clone(),
            title: title_of(sid),
            files,
            annotations_json: std::fs::read_to_string(annotations_path(paths, sid)).ok(),
            metadata: st.metadata(sid).cloned(),
            settings: st.settings(sid).cloned(),
            // SET-03/04: instructions, hints and practice tracks.
            instructions: st.instructions(sid).cloned(),
            // PERF-04: the song, its start and the tempo go with the set.
            recording: recording_to_share(&load_track_info(paths, sid, &e)),
            practice: practice_tracks(paths, sid)
                .into_iter()
                .filter_map(|(part, f)| {
                    let b = std::fs::read(practice_dir(paths, sid).join(&f)).ok()?;
                    Some((part, f, b))
                })
                .collect(),
        });
    }
    Ok((
        format!(
            "{}.{}",
            file_safe(&sl.name),
            cantor_library::bundle::BUNDLE_EXT
        ),
        cantor_library::bundle::export_bundle(&sl, &scores)?,
    ))
}

/// Annotations of the open score (ANN-01..04), edited through the crate's
/// undoable [`cantor_annotations::Editor`] and saved after every change to
/// `Documents/Annotations/<dir>_<stem>.json` (bundled scores are read-only,
/// so annotations always live in the user folder).
#[derive(Default)]
struct Annotations {
    open: Option<(PathBuf, cantor_annotations::Editor)>,
}

fn annotations_path(paths: &Paths, file: &str) -> PathBuf {
    let safe: String = file
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_().".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    paths.user.join("Annotations").join(format!("{safe}.json"))
}

/// Load (or create) the annotation document for a score.
#[tauri::command]
fn annotations_open(
    file: String,
    paths: State<'_, Paths>,
    ann: State<'_, Mutex<Annotations>>,
) -> Result<cantor_annotations::Document, String> {
    let path = annotations_path(&paths, &file);
    let doc = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| cantor_annotations::Document::from_json(&s).ok())
        .unwrap_or_default();
    let out = doc.clone();
    guard::lock(&ann).open = Some((path, cantor_annotations::Editor::new(doc)));
    Ok(out)
}

/// Apply an edit (`"undo"`/`"redo"` or a command) and return the document.
#[tauri::command]
fn annotations_edit(
    action: String,
    command: Option<cantor_annotations::Command>,
    ann: State<'_, Mutex<Annotations>>,
) -> Result<cantor_annotations::Document, String> {
    let mut a = guard::lock(&ann);
    let (path, ed) = a.open.as_mut().ok_or("no annotations open")?;
    match action.as_str() {
        "undo" => {
            ed.undo();
        }
        "redo" => {
            ed.redo();
        }
        _ => {
            let cmd = command.ok_or("missing command")?;
            ed.apply(cmd).map_err(|e| format!("{e:?}"))?;
        }
    }
    let doc = ed.document().clone();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    cantor_library::import::write_atomic(
        path,
        doc.to_json().map_err(|e| e.to_string())?.as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    Ok(doc)
}

/// Remove an imported score (all its files) from the user library.
/// LIB-05: pairs of a MusicXML-only and a PDF-only score in the user's
/// library that look like the same piece (same title, or the title printed
/// on the PDF's first page). Returned as score ids `(score, pdf)`.
#[tauri::command]
fn pair_suggestions(paths: State<'_, Paths>) -> Vec<(String, String)> {
    let dir = &paths.user;
    let entries = cantor_library::import::list_library(&[dir.as_path()]);
    let cands: Vec<cantor_library::import::Candidate> = entries
        .iter()
        .map(|e| {
            let pdf_text = match (&e.pdf_file, &e.score_file) {
                (Some(p), None) => std::fs::read(e.dir.join(p))
                    .ok()
                    .and_then(|b| cantor_annotations::pdf_info(&b))
                    .map(|i| format!("{} {}", i.title, i.first_page_text))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            cantor_library::import::Candidate {
                stem: e.stem.clone(),
                title: e.title.clone(),
                playable: e.score_file.is_some(),
                pdf: e.pdf_file.is_some(),
                pdf_text,
            }
        })
        .collect();
    let st = store(&paths);
    let dismissed = st.dismissed_pairs();
    cantor_library::import::pair_suggestions(&cands)
        .into_iter()
        .map(|(a, b)| (format!("1:{a}"), format!("1:{b}")))
        .filter(|p| !dismissed.contains(&format!("{}|{}", p.0, p.1)))
        .collect()
}

/// Combine a PDF-only score into a MusicXML score (LIB-05), or remember
/// that the user said no (`dismiss`). The PDF's annotations, metadata and
/// setlist entries move to the combined score.
#[tauri::command]
fn combine_scores(
    score: String,
    pdf: String,
    dismiss: Option<bool>,
    paths: State<'_, Paths>,
) -> Result<(), String> {
    combine_in(&paths, score, pdf, dismiss.unwrap_or(false))
}

/// [`combine_scores`] without Tauri state. Works for any MusicXML-only and
/// PDF-only pair the user picks (Info > "Combine with"), also after they
/// answered "No, they differ" to the suggestion.
fn combine_in(paths: &Paths, score: String, pdf: String, dismiss: bool) -> Result<(), String> {
    let mut st = store(paths);
    if dismiss {
        st.dismiss_pair(&format!("{score}|{pdf}"));
        return save_store(&st);
    }
    let (Some(s), Some(p)) = (score.strip_prefix("1:"), pdf.strip_prefix("1:")) else {
        return Err("only scores in your own library can be combined".into());
    };
    cantor_library::import::combine(&paths.user, s, p)?;
    // Annotations made on the PDF while it stood alone stay with it.
    let (from, to) = (
        annotations_path(paths, &pdf),
        annotations_path(paths, &score),
    );
    if from.exists() && !to.exists() {
        let _ = std::fs::rename(from, to);
    }
    // Metadata typed on the PDF fills what the score lacks; setlists that
    // pointed at the PDF now point at the score.
    if let Some(pm) = st.metadata(&pdf).cloned() {
        let mut m = st.metadata(&score).cloned().unwrap_or_default();
        for (slot, v) in [
            (&mut m.composer, &pm.composer),
            (&mut m.arranger, &pm.arranger),
            (&mut m.genre, &pm.genre),
            (&mut m.key, &pm.key),
        ] {
            if slot.is_empty() {
                *slot = v.clone();
            }
        }
        for t in pm.tags {
            if !m.tags.contains(&t) {
                m.tags.push(t);
            }
        }
        m.rating = m.rating.or(pm.rating);
        m.difficulty = m.difficulty.or(pm.difficulty);
        st.set_metadata(&score, m);
    }
    st.rename_score_id(&pdf, &score);
    save_store(&st)
}

#[tauri::command]
fn delete_score(file: String, paths: State<'_, Paths>) -> Result<(), String> {
    delete_score_in(&paths, &file)
}

fn delete_score_in(paths: &Paths, file: &str) -> Result<(), String> {
    if !file.starts_with("1:") {
        return Err("bundled scores cannot be removed".into());
    }
    let e = paths.entry(file)?;
    for f in [
        e.score_file,
        e.pdf_file,
        Some(format!("{}.measures.json", e.stem)),
        Some(format!("{}.mscz", e.stem)),
    ]
    .into_iter()
    .flatten()
    {
        let _ = std::fs::remove_file(e.dir.join(f));
    }
    let _ = std::fs::remove_file(
        e.dir
            .join(cantor_library::import::ORIGINALS_DIR)
            .join(format!("{}.4sc", e.stem)),
    );
    let _ = std::fs::remove_file(convert::doubts_path(&e.dir, &e.stem));
    let _ = std::fs::remove_file(annotations_path(paths, file));
    let _ = std::fs::remove_dir_all(practice_dir(paths, file));
    // Setlists keep a placeholder with the title (SET-01).
    let mut st = store(paths);
    st.remove_score(file, &e.title);
    save_store(&st)
}

#[tauri::command]
fn open_score(
    file: String,
    choir: Option<String>,
    transpose: Option<i32>,
    concert: Option<bool>,
    paths: State<'_, Paths>,
    player: State<'_, Shared>,
    remote_slot: State<'_, remote::SharedEngine>,
) -> Result<Opened, String> {
    let entry = paths.entry(&file)?;
    let dir_index = file.split(':').next().unwrap_or("0").to_string();
    let pdf_url = entry.pdf_file.as_ref().map(|f| format!("{dir_index}/{f}"));
    let track_info = load_track_info(&paths, &file, &entry);
    // Set again below when this score follows a song from Apple Music.
    apple_music::set_current(None);
    let Some(score_file) = entry.score_file.clone() else {
        // PDF only (e.g. a forScore .4sc): readable; plays its backing track
        // if one was added (PERF-04), no notes until converted.
        if let Some(track) = &entry.track_file {
            let tm = cantor_timeline::Timemap::default();
            let plan = cantor_timeline::channels::ChannelPlan::default();
            let (channels, duration, sr) = start_engine(
                &paths,
                &player,
                &remote_slot,
                &entry,
                &tm,
                &plan,
                Some(track),
                &track_info,
                &paths.track_dir(&file, &entry),
            )?;
            return Ok(Opened {
                title: entry.title,
                musicxml: String::new(),
                channels,
                measures: Vec::new(),
                duration,
                choir: "auto".into(),
                voice_choir: "mixed".into(),
                sample_rate: sr,
                pdf_url,
                measure_boxes: None,
                has_transposing: false,
                track: Some(track_info),
                offered_song: None,
            });
        }
        let mut p = guard::lock(&player);
        p.stream = None;
        p.engine = None;
        p.channels = 0;
        p.render = None;
        *guard::lock(&remote_slot) = None;
        return Ok(Opened {
            title: entry.title,
            musicxml: String::new(),
            channels: Vec::new(),
            measures: Vec::new(),
            duration: 0.0,
            choir: "auto".into(),
            voice_choir: "mixed".into(),
            sample_rate: 0,
            pdf_url,
            measure_boxes: None,
            has_transposing: false,
            track: None,
            offered_song: None,
        });
    };
    let bytes = std::fs::read(entry.dir.join(&score_file)).map_err(|e| e.to_string())?;
    let mut score = cantor_score::parse_score_file(&bytes).map_err(|e| e.to_string())?;
    // OMR files: drop OCR text that is not lyrics (dynamics, credits) and
    // chord symbols made from misread text before showing them.
    let mut musicxml = cantor_lyrics::clean_omr_musicxml(&String::from_utf8_lossy(
        &cantor_score::musicxml_bytes(&bytes).map_err(|e| e.to_string())?,
    ));
    // VIEW-05: transposing instruments shown at concert pitch on request
    // (sound is concert pitch either way).
    let has_transposing = musicxml.contains("<transpose");
    if concert.unwrap_or(false) && has_transposing {
        if let Ok(x) = cantor_score::musicxml_concert_pitch(&musicxml) {
            musicxml = x;
        }
    }
    // VIEW-05: transpose both what sounds and what is shown.
    let transpose = transpose.unwrap_or(0).clamp(-12, 12);
    if transpose != 0 {
        score = score.transposed(transpose);
        if let Ok(x) = cantor_score::musicxml_transposed(&musicxml, transpose) {
            musicxml = x;
        }
    }
    let tm = cantor_timeline::build_timemap(&score);
    // PERF-04: with bar anchors the score follows the recording. A file
    // comes before a song from Apple Music, and a song that came with a set
    // is not played before the singer has said yes to it.
    let song_here = match (&entry.track_file, &track_info.apple) {
        (None, Some(song)) if apple_music_available() => Some(song.clone()),
        _ => None,
    };
    let (apple, offered_song) = if track_info.offered {
        (None, song_here)
    } else {
        (song_here, None)
    };
    let (tm, track_info) = if entry.track_file.is_some() || apple.is_some() {
        follow_recording(tm, &track_info)
    } else {
        (tm, track_info)
    };
    apple_music::set_current(apple.clone().map(|song| apple_music::Current {
        song,
        offset_sec: track_info.offset_sec,
    }));
    let title = entry.title.clone();
    let choir = match choir.as_deref() {
        Some("male") => Some(Choir::Male),
        Some("female") => Some(Choir::Female),
        Some("mixed") => Some(Choir::Mixed),
        _ => choir_from_title(&title),
    };
    let mut plan = plan_channels_for(&score, &tm, choir);
    // The choir type actually used (also when detected from the voices),
    // so the UI offers the right voice sets and defaults.
    let (voice_choir, defaults) = apply_instruments(&paths, &file, &mut plan, choir);

    let (mut channels, duration, sr) = start_engine(
        &paths,
        &player,
        &remote_slot,
        &entry,
        &tm,
        &plan,
        entry.track_file.as_ref(),
        &track_info,
        &paths.track_dir(&file, &entry),
    )?;

    let measures = tm
        .measure_starts
        .iter()
        .zip(&tm.measure_order)
        .map(|(&t, &m)| (tm.seconds_at(t), m))
        .collect();
    let choir_name = match choir {
        Some(Choir::Male) => "male",
        Some(Choir::Female) => "female",
        Some(Choir::Mixed) => "mixed",
        None => "auto",
    };
    let measure_boxes = measure_map(&entry).filter(|b| b.len() == score.measure_count());
    if let Some(r) = guard::lock(&player).render.as_mut() {
        r.id = file.clone();
        r.defaults = defaults.clone();
    }
    for (c, d) in channels.iter_mut().zip(defaults) {
        c.default_program = d;
    }
    Ok(Opened {
        pdf_url,
        measure_boxes,
        has_transposing,
        title,
        musicxml,
        channels,
        measures,
        duration,
        choir: choir_name.into(),
        voice_choir: voice_choir.into(),
        sample_rate: sr,
        track: (entry.track_file.is_some() || apple.is_some()).then(|| TrackInfo {
            // Only the recording in use is told to the UI.
            apple: apple.clone(),
            ..track_info.clone()
        }),
        offered_song,
    })
}

fn with_engine<T>(
    player: &State<'_, Shared>,
    f: impl FnOnce(&mut Engine<SoundFontSynth>) -> T,
) -> Result<T, String> {
    let p = guard::lock(player);
    let e = p.engine.as_ref().ok_or("no score open")?;
    let mut e = guard::lock(e);
    Ok(f(&mut e))
}

#[tauri::command]
fn play(player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| {
        if e.finished() {
            e.seek(0.0);
        }
        // With a song from Apple Music the parts wait for it to sound.
        apple_music::on_play(e);
        e.play()
    })
}

/// PERF-04: silence the parts and the click (or bring them back), so that
/// the recording is heard alone while the singer says where the music
/// starts in it.
#[tauri::command]
fn set_parts_silent(on: bool, player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| e.set_parts_silent(on))
}

/// PERF-04: a guess at the start in the recording (the recording's second
/// at score second 0): its first sound is taken to be the first note of
/// the score. Saves nothing; the singer checks it by ear. Fails with
/// `no-sound` for a silent recording.
#[tauri::command]
async fn find_track_start(file: String, app: tauri::AppHandle) -> Result<f64, String> {
    let (score_path, track_path) = {
        let paths = app.state::<Paths>();
        let e = paths.entry(&file)?;
        let track = e.track_file.clone().ok_or("no recording")?;
        (
            e.score_file.clone().map(|s| e.dir.join(s)),
            paths.track_dir(&file, &e).join(track),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        let clip = cantor_audio::decode_file(&track_path, 22_050)?;
        let first = cantor_audio::beat::first_sound(&clip).ok_or("no-sound")?;
        let first_note = score_path.map(|p| first_note_sec(&p)).unwrap_or(0.0);
        Ok(((first - first_note) * 100.0).round() / 100.0)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Seconds of rests before the first note of a score file (0 when it
/// cannot be read or has no notes).
fn first_note_sec(score: &std::path::Path) -> f64 {
    std::fs::read(score)
        .ok()
        .and_then(|b| cantor_score::parse_score_file(&b).ok())
        .map(|s| cantor_timeline::build_timemap(&s))
        .and_then(|tm| tm.notes.iter().map(|n| n.sec_on).min_by(f64::total_cmp))
        .unwrap_or(0.0)
}

/// The printed tempo of a score and where each played bar starts at it
/// (seconds from the start of the score, with no recording followed).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct PrintedBars {
    /// Quarter notes per minute at the start of the score.
    bpm: f64,
    starts: Vec<f64>,
}

fn printed_bars(score: &std::path::Path) -> Option<PrintedBars> {
    let tm = std::fs::read(score)
        .ok()
        .and_then(|b| cantor_score::parse_score_file(&b).ok())
        .map(|s| cantor_timeline::build_timemap(&s))?;
    Some(PrintedBars {
        bpm: tm
            .tempos
            .first()
            .map_or(cantor_timeline::DEFAULT_TEMPO, |t| t.1),
        starts: tm
            .measure_starts
            .iter()
            .map(|&t| tm.seconds_at(t))
            .collect(),
    })
}

/// The fewest bars a tempo is fitted over.
const FIT_BARS: usize = 8;

/// PERF-04: the two bar marks that make the score run at `bpm` (the tempo
/// of the recording, in the unit of the printed tempo) when its music
/// starts `start_sec` into the recording: bar 1, and the bar three quarters
/// in. A score with tempo changes keeps their proportions
/// (`Timemap::following`). `None`: no such tempo, or too few bars.
fn tempo_marks(bars: &PrintedBars, start_sec: f64, bpm: f64) -> Option<Vec<(usize, f64)>> {
    if !(bpm.is_finite() && bpm > 0.0 && start_sec.is_finite()) || bars.starts.len() < FIT_BARS {
        return None;
    }
    let late = bars.starts.len() * 3 / 4;
    let span = (bars.starts[late] - bars.starts[0]) * bars.bpm / bpm;
    Some(vec![
        (0, start_sec + bars.starts[0]),
        (late, start_sec + bars.starts[0] + span),
    ])
}

/// PERF-04: the printed tempo and bar times of a score, for the panel that
/// shows and sets the tempo of the recording.
#[tauri::command]
fn score_bars(file: String, paths: State<'_, Paths>) -> Result<PrintedBars, String> {
    let e = paths.entry(&file)?;
    e.score_file
        .as_ref()
        .and_then(|s| printed_bars(&e.dir.join(s)))
        .ok_or_else(|| "no-score".to_string())
}

/// PERF-04: the bar marks for a recording whose tempo the singer typed
/// (`tempo_marks`). Saves nothing. `no-tempo`: not a tempo, or too few bars.
#[tauri::command]
fn track_tempo_marks(
    file: String,
    start_sec: f64,
    bpm: f64,
    paths: State<'_, Paths>,
) -> Result<Vec<(usize, f64)>, String> {
    let e = paths.entry(&file)?;
    e.score_file
        .as_ref()
        .and_then(|s| printed_bars(&e.dir.join(s)))
        .and_then(|bars| tempo_marks(&bars, start_sec, bpm))
        .ok_or_else(|| "no-tempo".to_string())
}

/// PERF-04: the singer taps when the first note sounds; the start of the
/// score is this much before it.
#[tauri::command]
fn score_first_note(file: String, paths: State<'_, Paths>) -> Result<f64, String> {
    let e = paths.entry(&file)?;
    Ok(e.score_file
        .as_ref()
        .map(|s| first_note_sec(&e.dir.join(s)))
        .unwrap_or(0.0))
}

#[tauri::command]
fn pause(player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| e.pause())
}

#[tauri::command]
fn seek(seconds: f64, player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| e.seek(seconds))
}

#[tauri::command]
fn set_tempo(scale: f64, player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| e.set_tempo_scale(scale))
}

/// A-B loop over written measures `a..=b` (0-based), or off (PLAY-07).
#[tauri::command]
fn set_loop(a: Option<usize>, b: Option<usize>, player: State<'_, Shared>) -> Result<(), String> {
    with_engine(&player, |e| {
        e.set_loop(a.zip(b));
        if let Some((start, end)) = e.loop_range() {
            let pos = e.position();
            if pos < start || pos >= end {
                e.seek(start);
            }
        }
    })
}

/// Metronome click and count-in (PLAY-06).
#[tauri::command]
fn set_click(
    metronome: Option<bool>,
    count_in: Option<bool>,
    player: State<'_, Shared>,
) -> Result<(), String> {
    with_engine(&player, |e| {
        if let Some(m) = metronome {
            e.set_metronome(m);
        }
        if let Some(c) = count_in {
            e.set_count_in(c);
        }
    })
}

/// NFR-01 probe: the real output buffer and the platform's reported output
/// delay, as seen by the audio callback (see `audio::Latency`).
#[tauri::command]
fn audio_latency(player: State<'_, Shared>) -> Result<audio::Latency, String> {
    let sr = with_engine(&player, |e| e.sample_rate())?;
    Ok(audio::latency(sr))
}

#[tauri::command]
fn status(player: State<'_, Shared>) -> Result<Status, String> {
    let title = player
        .lock()
        .unwrap()
        .render
        .as_ref()
        .map(|r| r.title.clone())
        .unwrap_or_default();
    let st = with_engine(&player, |e| Status {
        playing: e.is_playing(),
        position: e.position(),
        duration: e.duration(),
        tempo: e.tempo_scale(),
        track_position: e.backing_channel().map(|_| e.track_position()),
        turns: e
            .take_fired_markers()
            .into_iter()
            .map(|(m, _)| m.page)
            .collect(),
    })?;
    // Lock screen card, refreshed about once a second while polled.
    thread_local!(static LAST: std::cell::Cell<(bool, i64)> = const { std::cell::Cell::new((false, -1)) });
    let key = (st.playing, st.position.floor() as i64);
    if LAST.with(|l| l.replace(key)) != key {
        remote::now_playing(&title, st.duration, st.position, st.playing);
    }
    Ok(st)
}

#[tauri::command]
fn set_channel(
    index: usize,
    volume_db: Option<f32>,
    mute: Option<bool>,
    solo: Option<bool>,
    player: State<'_, Shared>,
) -> Result<(), String> {
    with_engine(&player, |e| {
        let m = e.mixer_mut();
        if let Some(v) = volume_db {
            m.set_volume_db(index, v);
        }
        if let Some(v) = mute {
            m.set_mute(index, v);
        }
        if let Some(v) = solo {
            m.set_solo(index, v);
        }
    })
}

#[derive(Serialize)]
struct Strip {
    volume_db: f32,
    mute: bool,
    solo: bool,
}

#[tauri::command]
fn apply_preset(
    preset: String,
    index: Option<usize>,
    player: State<'_, Shared>,
) -> Result<Vec<Strip>, String> {
    let n = guard::lock(&player).channels;
    with_engine(&player, |e| {
        let p = match (preset.as_str(), index) {
            ("my_part", Some(i)) => Preset::MyPart(i),
            ("without_me", Some(i)) => Preset::WithoutMe(i),
            _ => Preset::Balanced,
        };
        let m = e.mixer_mut();
        m.apply(p);
        (0..n)
            .map(|i| Strip {
                volume_db: m.volume_db(i),
                mute: m.muted(i),
                solo: m.soloed(i),
            })
            .collect()
    })
}

/// Minimal %XX decoding for file names in cantor:// URLs.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resource_paths(app: &tauri::App) -> Paths {
    let res = app
        .path()
        .resource_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    // Android: resources are APK assets; copy them out once per version
    // into app data and read them from there (android_assets.rs).
    #[cfg(target_os = "android")]
    let res = app
        .path()
        .app_data_dir()
        .map(|d| d.join("bundled"))
        .unwrap_or(res);
    let pick = |rel: &str, dev: &str| {
        // Android: always app_data/bundled (filled right after, see
        // extract_android_assets).
        if cfg!(target_os = "android") {
            return res.join(rel);
        }
        // Desktop bundles put resources under resource_dir; the iOS bundle
        // puts them under Cantor.app/assets.
        for base in [res.clone(), res.join("assets")] {
            let r = base.join(rel);
            if r.exists() {
                return r;
            }
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dev)
    };
    // iOS: Documents (visible in Files). Elsewhere: the app data folder.
    #[cfg(target_os = "ios")]
    let user = app.path().document_dir();
    #[cfg(not(target_os = "ios"))]
    let user = app.path().app_data_dir().map(|d| d.join("library"));
    let user = user.unwrap_or_else(|_| PathBuf::from("library"));
    let _ = std::fs::create_dir_all(&user);
    Paths {
        user,
        scores: pick("resources/scores", "resources/scores"),
        soundfont: pick(
            "resources/GeneralUser-GS.sf2",
            "../../assets/sf2/GeneralUser-GS.sf2",
        ),
    }
}

/// Android: the bundled resources are APK assets (the homr models in a Play
/// asset pack); copy them out into `app_data/bundled` once per build
/// (android_assets.rs). Called after `Paths` is managed, so commands the web
/// view sends meanwhile do not panic; the models take a few seconds.
#[cfg(target_os = "android")]
fn extract_android_assets(app: &tauri::App) {
    let Ok(dest) = app.path().app_data_dir().map(|d| d.join("bundled")) else {
        return;
    };
    match android_assets::apk::Apk::open() {
        Some(apk) => {
            let v = app.package_info().version.to_string();
            match android_assets::extract(
                &apk,
                &dest,
                &v,
                // resources/homr only exists in builds with the homr models;
                // a missing folder copies nothing.
                &["resources/scores", "resources/homr"],
                &["resources/GeneralUser-GS.sf2"],
            ) {
                Ok(n) => log::info!("android assets: {n} file(s) copied to {}", dest.display()),
                Err(e) => log::error!("android assets: {e}"),
            }
        }
        None => log::error!("android assets: no AssetManager"),
    }
}

/// LIB-10: Android's PDF page renderer (`PdfPlugin.kt`); nothing elsewhere.
fn android_pdf_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    #[cfg(target_os = "android")]
    return android_pdf::plugin();
    #[cfg(not(target_os = "android"))]
    tauri::plugin::Builder::new("choirbird-pdf").build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    started_at();
    tauri::Builder::default()
        .plugin(scan::plugin())
        .plugin(android_pdf_plugin())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            // COND-19: native folder dialog on Mac and Windows.
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_dialog::init())?;
            // COND-25 / DESK-01: the Mac apps update themselves (after asking).
            #[cfg(all(target_os = "macos", feature = "self-update"))]
            update::install_plugin(app)?;
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let paths = resource_paths(app);
            log::info!(
                "scores {} soundfont {}",
                paths.scores.display(),
                paths.soundfont.display()
            );
            // COND-20: the peer-to-peer node serves this device's sets
            // while the app is open.
            // COND-19: replace what an older library sync copied out of
            // this computer: the p2p key now (before the node starts), the
            // signing key and rehearsal secrets over the network.
            exposure::detect(&paths);
            {
                let (h, p) = (app.handle().clone(), paths.clone());
                tauri::async_runtime::spawn_blocking(move || {
                    use tauri::Emitter;
                    match exposure::repair(&p, &choir::Http) {
                        Ok(Some(_)) => {
                            let _ = h.emit("exposure", ());
                        }
                        Ok(None) => {}
                        Err(e) => log::warn!("exposure repair: {e}"),
                    }
                    // COND-19: choirs made on another computer.
                    choir::refresh_server_choirs(&p.user);
                });
            }
            app.manage(p2p::P2p);
            p2p::start(app.handle(), paths.user.clone());
            // COND-20: a silent push wakes the app to serve sets.
            #[cfg(target_os = "ios")]
            push_ios::install();
            // A tap on the status bar scrolls the visible pane to the top.
            #[cfg(target_os = "ios")]
            for w in tauri::Manager::webview_windows(app).into_values() {
                let _ = w.with_webview(|pv| {
                    scrolltop_ios::install(pv.inner() as *mut objc2::runtime::AnyObject)
                });
            }
            app.manage(paths);
            // Android: copy the bundled files out of the APK (the homr models
            // take seconds) only now that `Paths` is managed: the web view
            // already sends commands, and they must find it.
            #[cfg(target_os = "android")]
            extract_android_assets(app);
            app.manage(Shared::default());
            app.manage(NoteUndo::default());
            app.manage(Mutex::new(Annotations::default()));
            let slot: remote::SharedEngine = Default::default();
            remote::install(slot.clone());
            app.manage(slot);
            // PERF-04: keeps a song from Apple Music in step with the score.
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            apple_music::start(app.handle().clone());
            app.manage(UiLang::default());
            // COND-05: `choirbird://join?…` from the clearinghouse join page.
            app.manage(choir::PendingLink::default());
            {
                use tauri::Emitter;
                use tauri_plugin_deep_link::DeepLinkExt;
                let h = app.handle().clone();
                let take = move |urls: Vec<String>| {
                    for u in urls {
                        if let Some(l) = choir::offer_link(&h.state::<choir::PendingLink>(), &u) {
                            let _ = h.emit("choir-link", l);
                        }
                    }
                };
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    take(urls.iter().map(|u| u.to_string()).collect());
                }
                app.deep_link()
                    .on_open_url(move |e| take(e.urls().iter().map(|u| u.to_string()).collect()));
            }
            app.manage(start_converter(app.handle().clone()));
            // COND-12: on a Mac, ConductorBird's Settings live where every
            // Mac app has them: the app-name menu, "Settings…" with Cmd+,.
            // COND-18: on Windows, first in the File menu, with Ctrl+,.
            // DESK-01: ChoirBird on a Mac or Windows PC gets the same menu
            // bar without the conductor's parts (Settings, Conductor menu).
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            {
                #[cfg(feature = "conductor")]
                use tauri::menu::PredefinedMenuItem;
                use tauri::menu::{Menu, MenuItemBuilder, MenuItemKind};
                use tauri::Emitter;
                let h = app.handle();
                let menu = Menu::default(h)?;
                #[cfg(feature = "conductor")]
                {
                    let settings = MenuItemBuilder::with_id("settings", "Settings…")
                        .accelerator("CmdOrCtrl+,")
                        .build(h)?;
                    // Mac: after "About ConductorBird" and its separator.
                    // Windows: at the top of File.
                    let at = if cfg!(target_os = "macos") { 2 } else { 0 };
                    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.first() {
                        first.insert(&settings, at)?;
                        first.insert(&PredefinedMenuItem::separator(h)?, at + 1)?;
                    }
                    // COND-22: the conductor's tools in one clear menu. Items
                    // that do not apply where the user is are greyed out by
                    // `conductor_menu`; a chosen item goes to the page as a
                    // `conductor-action` event.
                    let mut items = Vec::new();
                    let conductor = tauri::menu::Submenu::new(h, "Conductor", true)?;
                    for (id, label, keys) in CONDUCTOR_MENU {
                        let Some(label) = label else {
                            conductor.append(&PredefinedMenuItem::separator(h)?)?;
                            continue;
                        };
                        let mut b = MenuItemBuilder::with_id(*id, *label).enabled(false);
                        if let Some(k) = keys {
                            b = b.accelerator(*k);
                        }
                        let item = b.build(h)?;
                        conductor.append(&item)?;
                        items.push(item);
                    }
                    // After Edit (Mac: app, File, Edit; Windows: File, Edit).
                    let at = if cfg!(target_os = "macos") { 3 } else { 2 };
                    menu.insert(&conductor, at.min(menu.items()?.len()))?;
                    app.manage(ConductorMenu(std::sync::Mutex::new(items)));
                }
                // COND-25 / DESK-01: "Check for Updates…" under "About
                // ChoirBird" / "About ConductorBird", where Mac apps put it.
                if cfg!(target_os = "macos") && update::enabled() {
                    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.first() {
                        first.insert(
                            &MenuItemBuilder::with_id("check-updates", "Check for Updates…")
                                .build(h)?,
                            1,
                        )?;
                    }
                }
                // HELP-01/03: Help > ConductorBird Help (ChoirBird Help; Cmd+?
                // on a Mac, F1 on Windows) and Help > Show Introduction.
                if let Some(MenuItemKind::Submenu(help)) = menu.get(tauri::menu::HELP_SUBMENU_ID) {
                    let keys = if cfg!(target_os = "macos") {
                        "Cmd+Shift+/"
                    } else {
                        "F1"
                    };
                    let book = if cfg!(feature = "conductor") {
                        "ConductorBird Help"
                    } else {
                        "ChoirBird Help"
                    };
                    help.insert(
                        &MenuItemBuilder::with_id("help-book", book)
                            .accelerator(keys)
                            .build(h)?,
                        0,
                    )?;
                    help.insert(
                        &MenuItemBuilder::with_id("help-tour", "Show Introduction").build(h)?,
                        1,
                    )?;
                }
                app.manage(menu_lang::MenuTexts::of(&menu));
                app.set_menu(menu)?;
                app.on_menu_event(|h, e| {
                    if e.id() == "help-book" {
                        if !show_help_book() {
                            let _ = h.emit("open-help", ());
                        }
                    } else if e.id() == "help-tour" {
                        let _ = h.emit("show-tour", ());
                    } else if e.id() == "settings" {
                        let _ = h.emit("open-settings", ());
                    } else if e.id() == "check-updates" {
                        let _ = h.emit("check-updates", ());
                    } else if e.id().as_ref().starts_with("cond-") {
                        let _ = h.emit(
                            "conductor-action",
                            e.id().as_ref().trim_start_matches("cond-"),
                        );
                    }
                });
            }
            // NFR-02 soak on a device: launched with
            // CHOIRBIRD_SOAK_SELFTEST=<score id>[:<minutes>] (default 120),
            // the app opens the score through the real command, plays it
            // over and over on the real audio output, and appends one line a
            // minute to Documents/soak.log: wall seconds, seconds of audio
            // the device clock asked for (frames rendered / rate), their
            // difference, memory footprint, plays so far. Only
            // `devicectl`/`simctl launch` set it.
            if let Ok(spec) = std::env::var("CHOIRBIRD_SOAK_SELFTEST") {
                let h = app.handle().clone();
                std::thread::spawn(move || soak(h, &spec));
            }
            // PLAY-02 check on a simulator or device: launched with
            // CHOIRBIRD_PLAYORDER_SELFTEST=<score id>, the app writes the
            // playback order of that score's bars (1-based, runs) to
            // Documents/playorder.txt. Only `simctl launch`/`devicectl` set it.
            if let Ok(id) = std::env::var("CHOIRBIRD_PLAYORDER_SELFTEST") {
                let paths = app.state::<Paths>();
                let line = paths
                    .entry(&id)
                    .and_then(|e| {
                        let f = e.score_file.ok_or("no score file")?;
                        let bytes = std::fs::read(e.dir.join(f)).map_err(|e| e.to_string())?;
                        cantor_score::parse_score_file(&bytes).map_err(|e| e.to_string())
                    })
                    .map(|score| bar_runs(&cantor_timeline::build_timemap(&score).measure_order))
                    .unwrap_or_else(|e| format!("error: {e}"));
                let _ = std::fs::write(paths.user.join("playorder.txt"), format!("{id}: {line}\n"));
            }
            #[cfg(all(
                feature = "homr",
                any(
                    target_os = "ios",
                    target_os = "macos",
                    target_os = "android",
                    target_os = "windows"
                )
            ))]
            if let Ok(want) = std::env::var("CHOIRBIRD_CONVERT_SELFTEST") {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    // "pdf-only": import what is waiting in Documents (.4sc),
                    // then convert every PDF-only score of the user's own.
                    let paths = h.state::<Paths>();
                    let imported = sweep_incoming(&paths);
                    let ids: Vec<String> = if want == "pdf-only" {
                        cantor_library::import::list_library(&[paths.user.as_path()])
                            .into_iter()
                            .filter(|e| e.score_file.is_none() && e.pdf_file.is_some())
                            .map(|e| format!("1:{}", e.stem))
                            .collect()
                    } else {
                        vec![want]
                    };
                    for id in ids {
                        let note = format!(
                            "imported {imported:?}; before: {:?}",
                            display_title(&paths, &id)
                        );
                        let r = convert_score(
                            id.clone(),
                            h.state::<Paths>(),
                            h.state::<Option<convert::Converter>>(),
                        );
                        selftest_log(
                            &h,
                            &convert::JobEvent::Failed {
                                id,
                                title: "selftest start".into(),
                                error: format!("{note}; submit {r:?}"),
                            },
                        );
                    }
                });
            }
            Ok(())
        })
        .register_uri_scheme_protocol("cantor", |ctx, req| {
            // cantor://localhost/<dir>%2F<file>.pdf -> bytes of a library PDF.
            // On Android the web view can ask before setup has finished
            // copying the bundled files (the homr models take seconds):
            // answer "not yet" instead of panicking.
            let Some(paths) = ctx.app_handle().try_state::<Paths>() else {
                return tauri::http::Response::builder()
                    .status(503)
                    .body(Vec::new())
                    .unwrap();
            };
            let path = percent_decode(req.uri().path().trim_start_matches('/'));
            // SET-04: practice/<safe id>/<file>: a practice track.
            if let Some(rest) = path.strip_prefix("practice/") {
                let audio = rest.split_once('/').and_then(|(d, name)| {
                    let ok = [d, name].iter().all(|p| {
                        !p.is_empty()
                            && !p.contains('/')
                            && !p.contains("..")
                            && !p.starts_with('.')
                    });
                    let ext = name.rsplit_once('.')?.1.to_lowercase();
                    let mime = match ext.as_str() {
                        "m4a" | "aac" => "audio/mp4",
                        "mp3" => "audio/mpeg",
                        "wav" => "audio/wav",
                        _ => return None,
                    };
                    ok.then(|| {
                        (
                            paths
                                .user
                                .join(cantor_library::bundle::PRACTICE_DIR)
                                .join(d)
                                .join(name),
                            mime,
                        )
                    })
                });
                return match audio.and_then(|(f, m)| Some((std::fs::read(f).ok()?, m))) {
                    Some((bytes, mime)) => tauri::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes)
                        .unwrap(),
                    None => tauri::http::Response::builder()
                        .status(404)
                        .body(Vec::new())
                        .unwrap(),
                };
            }
            let file = path.split_once('/').and_then(|(d, name)| {
                let dir = paths.dirs().get(d.parse::<usize>().ok()?).copied()?;
                let ok = !name.contains('/') && !name.contains("..") && name.ends_with(".pdf");
                ok.then(|| dir.join(name))
            });
            match file.and_then(|f| std::fs::read(f).ok()) {
                Some(bytes) => tauri::http::Response::builder()
                    .header("Content-Type", "application/pdf")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(bytes)
                    .unwrap(),
                None => tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .invoke_handler(guarded(tauri::generate_handler![
            list_scores,
            open_score,
            play,
            pause,
            seek,
            set_tempo,
            set_loop,
            set_click,
            status,
            set_channel,
            apply_preset,
            import_bytes,
            delete_score,
            export_audio,
            annotations_open,
            annotations_edit,
            library_data,
            set_metadata,
            search_scores,
            save_setlist,
            delete_setlist,
            rename_setlist,
            scroll_top_ready,
            conductor_menu,
            update::update_check,
            update::update_skip,
            update::update_install,
            update::update_enabled,
            note_undo,
            note_original,
            bar_check,
            bar_doubts,
            bar_checked,
            setlist_own_scores,
            score_settings,
            save_score_settings,
            pitch_pipe,
            export_item,
            backup_library,
            restore_library,
            pending_backups,
            restore_pending,
            perf_mark,
            perf_selftest,
            audio_latency,
            scan_available,
            scan_document,
            correct_note,
            note_lyric,
            attach_track,
            remove_track,
            set_track_info,
            find_track_bars,
            find_track_start,
            set_parts_silent,
            score_first_note,
            score_bars,
            track_tempo_marks,
            apple_music_available,
            apple_music_pick,
            apple_music_search,
            apple_music_mode,
            apple_music_choose,
            apple_music_accept,
            apple_music_remove,
            sync_now,
            choose_sync_folder,
            exposure::exposure_take,
            forget_sync_folder,
            sync_folder_name,
            set_order,
            set_home_view,
            mark_hint_seen,
            forget_hints,
            convert_score,
            staff_layout,
            set_staff_layout,
            set_arrangement,
            convert_status,
            set_ui_lang,
            score_instructions,
            set_instructions,
            set_member,
            take_received_set,
            set_instrument,
            voice_sets,
            apply_voice_set,
            save_voice_set,
            remove_voice_set,
            instruments,
            pair_suggestions,
            combine_scores,
            pdf_url_of,
            read_title_page,
            choir::edition,
            choir::choir_memberships,
            choir::choir_parse_link,
            choir::choir_join,
            choir::choir_pending_link,
            choir::choir_join_folder,
            choir::choir_pick_folder,
            choir::conductor_set_name,
            choir::conductor_create_local_choir,
            choir::choir_leave,
            choir::choir_set_folder,
            choir::choir_sync,
            choir::conductor_info,
            choir::conductor_register,
            choir::conductor_sign_in_start,
            choir::conductor_sign_in_finish,
            choir::conductor_sign_in_link,
            choir::conductor_sign_out,
            choir::conductor_devices,
            choir::conductor_revoke_device,
            choir::conductor_seats,
            choir::conductor_add_admin,
            choir::conductor_remove_admin,
            choir::conductor_purchase,
            choir::conductor_plan,
            choir::conductor_checkout,
            choir::conductor_billing_portal,
            choir::conductor_cancel,
            choir::conductor_transfer_code,
            choir::conductor_take_transfer,
            choir::open_url,
            choir::conductor_settings,
            choir::conductor_delete_choir,
            choir::conductor_save_settings,
            choir::choir_parse_pass,
            choir::choir_pass_join,
            choir::conductor_create_choir,
            choir::conductor_rehearsal_code,
            choir::conductor_roster,
            register::register_list,
            register::register_save,
            register::register_open_window,
            register::register_close_window,
            register::register_window_title,
            register::register_delete,
            register::register_import,
            register::register_export,
            register::register_mailto,
            register::register_template,
            register::register_from_app,
            register::register_groups,
            register::register_save_group,
            register::register_delete_group,
            register::register_add_suggested_groups,
            choir::conductor_suggest_password,
            choir::conductor_invite,
            choir::conductor_revoke,
            choir::conductor_delete_invite,
            choir::conductor_set_folder,
            choir::conductor_publish,
            choir::conductor_is_published,
            choir::conductor_notes_changed,
            choir::conductor_set_renamed,
            choir::conductor_unpublish,
            choir::conductor_open_mail
        ]))
        .build(tauri::generate_context!())
        .expect("error while building ChoirBird")
        .run(|app, event| {
            // Files shared to Cantor ("Open in…", AirDrop, Files): iOS copies
            // them to Documents/Inbox and hands us their URLs.
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            if let tauri::RunEvent::Opened { urls } = &event {
                use tauri::Emitter;
                let paths = app.state::<Paths>();
                let mut ids = Vec::new();
                for u in urls {
                    if let Ok(p) = u.to_file_path() {
                        ids.extend(import_path(&paths, &p));
                        if p.parent().is_some_and(|d| d.ends_with("Inbox")) {
                            let done = paths.user.join(".imported");
                            let _ = std::fs::create_dir_all(&done);
                            if let Some(n) = p.file_name() {
                                let _ = std::fs::rename(&p, done.join(n));
                            }
                        }
                    }
                }
                ids.extend(sweep_incoming(&paths));
                let _ = app.emit("library-changed", ids);
            }
            let _ = (app, event);
        });
}

#[cfg(test)]
mod data_02_app {
    use super::*;

    fn paths(name: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("cantor-app-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Paths {
            scores: d.join("bundled"),
            user: d,
            soundfont: PathBuf::new(),
        }
    }

    #[test]
    fn data_02_two_devices_share_a_folder_through_the_app_settings() {
        let shared = std::env::temp_dir().join(format!("cantor-app-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&shared);
        std::fs::create_dir_all(&shared).unwrap();
        let (a, b) = (paths("a"), paths("b"));
        // Device ids are stable and distinct.
        let ida = device_id(&a);
        assert_eq!(device_id(&a), ida);
        assert_ne!(device_id(&b), ida);
        // Desktop "bookmark" = the path; both devices choose the same folder.
        for p in [&a, &b] {
            let bp = folder::bookmark_path(&p.user);
            std::fs::create_dir_all(bp.parent().unwrap()).unwrap();
            std::fs::write(&bp, shared.to_string_lossy().as_bytes()).unwrap();
            assert_eq!(sync_folder(p).as_deref(), Some(shared.as_path()));
        }
        // A score imported on A arrives on B, with its metadata.
        std::fs::write(a.user.join("Olaf.pdf"), b"%PDF-1.4 olaf").unwrap();
        let mut st = store(&a);
        st.set_metadata(
            "1:Olaf",
            cantor_library::store::Metadata {
                title: "Olaf Trygvason".into(),
                ..Default::default()
            },
        );
        st.save().unwrap();
        let sync = |p: &Paths| {
            cantor_sync::SyncFolder::open(&sync_folder(p).unwrap(), &device_id(p))
                .unwrap()
                .sync(&p.user)
                .unwrap()
        };
        sync(&a);
        sync(&b);
        assert_eq!(
            std::fs::read(b.user.join("Olaf.pdf")).unwrap(),
            b"%PDF-1.4 olaf"
        );
        assert_eq!(
            store(&b).metadata("1:Olaf").unwrap().title,
            "Olaf Trygvason"
        );
        // The library hash matches; sync state and the device id are not library content.
        assert_eq!(
            cantor_library::backup::library_hash(&a.user).unwrap(),
            cantor_library::backup::library_hash(&b.user).unwrap()
        );
    }
}

#[cfg(test)]
mod lib_14_app {
    use super::*;

    /// Two systems of one bar on a treble and a bass staff.
    const TWO_SYSTEMS: &str = r#"<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves><time><beats>2</beats><beat-type>4</beat-type></time><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>F</sign><line>4</line></clef></attributes><note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><voice>1</voice><staff>1</staff></note><backup><duration>2</duration></backup><note><pitch><step>C</step><octave>3</octave></pitch><duration>2</duration><voice>5</voice><staff>2</staff></note></measure><measure number="2"><print new-system="yes"/><note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><staff>1</staff></note><backup><duration>2</duration></backup><note><pitch><step>D</step><octave>3</octave></pitch><duration>2</duration><voice>5</voice><staff>2</staff></note></measure></part></score-partwise>"#;

    fn role(kind: &str, name: &str, program: Option<u8>) -> StaffRoleDto {
        StaffRoleDto {
            name: name.into(),
            program,
            octave_down: false,
            kind: kind.into(),
        }
    }
    fn piano() -> Vec<StaffRoleDto> {
        vec![
            role("piano", "Piano", Some(0)),
            role("piano", "Piano", Some(0)),
        ]
    }
    fn choir() -> Vec<StaffRoleDto> {
        vec![role("women", "Women", None), role("men", "Men", None)]
    }
    fn part_names(d: &std::path::Path) -> Vec<String> {
        let sc =
            cantor_score::parse_musicxml(&std::fs::read(d.join("EP.musicxml")).unwrap()).unwrap();
        sc.parts.iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn lib_14_arrangement_is_saved_survives_reconvert_and_resets() {
        let d = std::env::temp_dir().join(format!("cantor-l14-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("EP.musicxml"), TWO_SYSTEMS).unwrap();
        // Needs a layout first.
        let ch = vec![SystemChoiceDto {
            system: 1,
            only: false,
            preset: "choir2".into(),
            roles: choir(),
        }];
        assert!(set_arrangement_in(&d, "EP.musicxml", &ch).is_err());
        set_staff_layout_in(&d, "EP.musicxml", "piano", &piano()).unwrap();
        set_arrangement_in(&d, "EP.musicxml", &ch).unwrap();
        assert_eq!(part_names(&d), vec!["Piano", "Women", "Men"]);
        let l = staff_layout_in(&d, "EP.musicxml").unwrap();
        assert_eq!(l.systems.len(), 2);
        assert_eq!(l.systems[1].first_measure, 1);
        assert_eq!(l.choices, ch);
        assert_eq!(l.per_system, vec![piano(), choir()]);
        assert!(l.editable);
        // Read again (as convert.rs does): layout gone, arrangement kept.
        let o = d.join(".originals");
        std::fs::remove_file(o.join("EP.staves-source.musicxml")).unwrap();
        std::fs::remove_file(o.join("EP.staves.json")).unwrap();
        std::fs::write(d.join("EP.musicxml"), TWO_SYSTEMS).unwrap();
        set_staff_layout_in(&d, "EP.musicxml", "piano", &piano()).unwrap();
        assert_eq!(part_names(&d), vec!["Piano", "Women", "Men"]);
        // Reset to automatic: the whole-score layout again.
        set_arrangement_in(&d, "EP.musicxml", &[]).unwrap();
        assert_eq!(part_names(&d), vec!["Piano"]);
        // Old data (no version, no `only`) still loads.
        std::fs::write(
            o.join("EP.arrangement.json"),
            r#"{"choices":[{"system":1,"roles":[]}]}"#,
        )
        .unwrap();
        assert_eq!(read_arrangement(&d, "EP").choices.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lib_14_received_arrangement_is_read_only() {
        let d = std::env::temp_dir().join(format!("cantor-l14r-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("EP.musicxml"), TWO_SYSTEMS).unwrap();
        std::fs::write(
            d.join("EP.arrangement.json"),
            r#"{"version":1,"choices":[{"system":1,"roles":[]}]}"#,
        )
        .unwrap();
        let l = staff_layout_in(&d, "EP.musicxml").unwrap();
        assert!(!l.editable);
        assert_eq!(l.choices.len(), 1);
        assert!(set_arrangement_in(&d, "EP.musicxml", &[]).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod lib_13_app {
    use super::*;

    const TWO_TREBLES: &str = r#"<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>G</sign><line>2</line></clef><time><beats>2</beats><beat-type>4</beat-type></time></attributes><note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><staff>1</staff></note><backup><duration>2</duration></backup><note><pitch><step>F</step><octave>4</octave></pitch><duration>2</duration><voice>5</voice><staff>2</staff></note></measure></part></score-partwise>"#;

    fn role(kind: &str, name: &str, program: Option<u8>, down: bool) -> StaffRoleDto {
        StaffRoleDto {
            name: name.into(),
            program,
            octave_down: down,
            kind: kind.into(),
        }
    }

    #[test]
    fn lib_13_layout_is_saved_and_can_be_chosen_again() {
        let d = std::env::temp_dir().join(format!("cantor-l13-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("EP.musicxml"), TWO_TREBLES).unwrap();
        let l = staff_layout_in(&d, "EP.musicxml").unwrap();
        assert_eq!(l.staves.len(), 2);
        assert!(l.roles.is_none());
        // Song + guitar: two parts.
        let sg = [
            role("song", "Sång", None, false),
            role("guitar", "Gitarr", Some(24), true),
        ];
        set_staff_layout_in(&d, "EP.musicxml", "song_guitar", &sg).unwrap();
        let sc =
            cantor_score::parse_musicxml(&std::fs::read(d.join("EP.musicxml")).unwrap()).unwrap();
        assert_eq!(sc.parts.len(), 2);
        assert_eq!(sc.parts[1].measures[0].transpose, -12);
        let l = staff_layout_in(&d, "EP.musicxml").unwrap();
        assert_eq!(l.staves.len(), 2, "staves as recognised");
        assert_eq!(l.preset.as_deref(), Some("song_guitar"));
        assert_eq!(l.roles.as_deref(), Some(&sg[..]));
        // Changed to piano: one part again, from the recognised score.
        let pn = [
            role("piano", "Piano", Some(0), false),
            role("piano", "Piano", Some(0), false),
        ];
        set_staff_layout_in(&d, "EP.musicxml", "piano", &pn).unwrap();
        let sc =
            cantor_score::parse_musicxml(&std::fs::read(d.join("EP.musicxml")).unwrap()).unwrap();
        assert_eq!(sc.parts.len(), 1);
        assert_eq!(sc.parts[0].measures[0].transpose, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The real EP 69 reading (private, not in git):
    /// `CHOIRBIRD_EP69=<homr musicxml> cargo test --lib lib_13_real -- --ignored`
    #[test]
    #[ignore]
    fn lib_13_real_ep69_song_and_guitar() {
        let src = std::env::var("CHOIRBIRD_EP69").unwrap();
        let d = std::env::temp_dir().join(format!("cantor-l13r-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::copy(src, d.join("EP.musicxml")).unwrap();
        let before =
            cantor_score::parse_musicxml(&std::fs::read(d.join("EP.musicxml")).unwrap()).unwrap();
        let sg = [
            role("song", "Sång", None, false),
            role("guitar", "Gitarr", Some(24), true),
        ];
        set_staff_layout_in(&d, "EP.musicxml", "song_guitar", &sg).unwrap();
        let bytes = std::fs::read(d.join("EP.musicxml")).unwrap();
        let sc = cantor_score::parse_musicxml(&bytes).unwrap();
        let count = |s: &cantor_score::Score| {
            s.parts
                .iter()
                .flat_map(|p| &p.measures)
                .map(|m| m.events.iter().filter(|e| e.kind.midi().is_some()).count())
                .sum::<usize>()
        };
        eprintln!(
            "parts {} bars {} notes {} -> {}",
            sc.parts.len(),
            sc.parts[0].measures.len(),
            count(&before),
            count(&sc)
        );
        assert_eq!(sc.parts.len(), 2);
        assert_eq!(count(&before), count(&sc), "no note lost");
        assert_eq!(sc.parts[0].measures.len(), before.parts[0].measures.len());
        if let Ok(out) = std::env::var("CHOIRBIRD_EP69_OUT") {
            std::fs::write(out, bytes).unwrap();
        }
    }
}

#[cfg(test)]
mod lib_05_app {
    use super::*;

    fn fixture(p: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/../../fixtures/scores/{p}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn lib_05_pdf_cursor_from_musicxml_layout_cached_and_guarded() {
        let d = std::env::temp_dir().join(format!("cantor-l5-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("lacrymosa.mxl"),
            fixture("mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl"),
        )
        .unwrap();
        std::fs::write(
            d.join("lacrymosa.pdf"),
            fixture("mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf"),
        )
        .unwrap();
        let e = cantor_library::import::list_library(&[d.as_path()]).remove(0);
        let map = measure_map(&e).expect("boxes from the layout");
        assert_eq!(map.len(), 30);
        assert_eq!(map[0]["page"], 1);
        assert_eq!(map[29]["page"], 5);
        // Cached as the measure map file; a later open reads it.
        assert!(d.join("lacrymosa.measures.json").exists());
        // A PDF with another page count is a different engraving: no map.
        // (A minimal two-page PDF; Lacrymosa's has five.)
        std::fs::remove_file(d.join("lacrymosa.measures.json")).unwrap();
        std::fs::write(
            d.join("lacrymosa.pdf"),
            b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
              2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj\n\
              3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >> endobj\n\
              4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >> endobj\n\
              trailer << /Root 1 0 R >>\n%%EOF\n",
        )
        .unwrap();
        assert_eq!(
            pdf_page_count(&std::fs::read(d.join("lacrymosa.pdf")).unwrap()),
            Some(2)
        );
        let e = cantor_library::import::list_library(&[d.as_path()]).remove(0);
        assert!(measure_map(&e).is_none());
        assert!(!d.join("lacrymosa.measures.json").exists());
    }
    #[test]
    fn lib_05_combine_by_hand_after_answering_no() {
        let d = std::env::temp_dir().join(format!("cantor-l5c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let paths = Paths {
            scores: d.join("bundled"),
            user: d.clone(),
            soundfont: d.join("x.sf2"),
        };
        std::fs::write(
            d.join("lacrymosa.mxl"),
            fixture("mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl"),
        )
        .unwrap();
        std::fs::write(
            d.join("scan-77.pdf"),
            fixture("mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf"),
        )
        .unwrap();
        // "No, they differ": remembered, not suggested again.
        combine_in(&paths, "1:lacrymosa".into(), "1:scan-77".into(), true).unwrap();
        assert!(store(&paths)
            .dismissed_pairs()
            .contains("1:lacrymosa|1:scan-77"));
        // Later the user combines them by hand: it still works, and the PDF
        // entry is gone from the library.
        combine_in(&paths, "1:lacrymosa".into(), "1:scan-77".into(), false).unwrap();
        assert!(d.join("lacrymosa.pdf").exists());
        assert!(!d.join("scan-77.pdf").exists());
        let lib = cantor_library::import::list_library(&[d.as_path()]);
        assert_eq!(lib.len(), 1);
        assert!(lib[0].pdf_file.is_some() && lib[0].score_file.is_some());
        // A score that already has a PDF cannot take another one.
        std::fs::write(
            d.join("other.pdf"),
            fixture("mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf"),
        )
        .unwrap();
        assert!(combine_in(&paths, "1:lacrymosa".into(), "1:other".into(), false).is_err());
        assert!(d.join("other.pdf").exists());
    }
}

#[cfg(test)]
mod play_09_app {
    use super::*;

    #[test]
    fn play_09_instrument_order_own_choice_then_voice_set_then_default() {
        let d = std::env::temp_dir().join(format!("cantor-p9-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let paths = Paths {
            scores: d.clone(),
            user: d.clone(),
            soundfont: d.join("x.sf2"),
        };
        let x = std::fs::read(format!(
            "{}/../../fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let score = cantor_score::parse_score_file(&x).unwrap();
        let tm = cantor_timeline::build_timemap(&score);
        let plan0 = plan_channels_for(&score, &tm, None);
        let role = |p: &cantor_timeline::channels::ChannelPlan,
                    r: cantor_timeline::channels::Role| {
            p.channels.iter().position(|c| c.role == r).unwrap()
        };
        // Default (no choices): the classic set, detected as a mixed choir.
        let mut plan = plan0.clone();
        assert_eq!(apply_instruments(&paths, "1:l", &mut plan, None).0, "mixed");
        let bass = role(&plan, cantor_timeline::channels::Role::Bass);
        assert_eq!(plan.channels[bass].program, 42);
        // Default set for mixed choirs = organ: bass on organ (GM 20, 0-based).
        let mut st = store(&paths);
        st.set_default_voice_set("mixed", "organ");
        st.save().unwrap();
        let mut plan = plan0.clone();
        apply_instruments(&paths, "1:l", &mut plan, None);
        assert_eq!(plan.channels[bass].program, 20);
        // The score's own set wins over the default.
        let mut st = store(&paths);
        st.settings_mut("1:l").voice_set = Some("choir-aahs".into());
        st.save().unwrap();
        let mut plan = plan0.clone();
        apply_instruments(&paths, "1:l", &mut plan, None);
        assert!(plan
            .channels
            .iter()
            .filter(|c| c.role.is_vocal())
            .all(|c| c.program == 52));
        // A voice's own choice wins over everything.
        let mut st = store(&paths);
        let s = st.settings_mut("1:l");
        s.programs = vec![None; bass + 1];
        s.programs[bass] = Some(71);
        st.save().unwrap();
        let mut plan = plan0.clone();
        let (_, defaults) = apply_instruments(&paths, "1:l", &mut plan, None);
        assert_eq!(plan.channels[bass].program, 71);
        // Without its own choice it is the set's instrument, at once and in
        // exports (they render from this plan).
        assert_eq!(defaults[bass], 52);
        let mut src = RenderSource {
            title: String::new(),
            id: "1:l".into(),
            timemap: tm.clone(),
            plan: plan.clone(),
            defaults,
            backing: None,
        };
        assert_eq!(src.choose_program(bass, Some(19)), Some(19));
        assert_eq!(src.plan.channels[bass].program, 19);
        assert_eq!(src.choose_program(bass, None), Some(52));
        assert_eq!(src.plan.channels[bass].program, 52);
        assert_eq!(src.choose_program(99, None), None);
        // The piano part is left alone by choir sets.
        let piano = role(&plan, cantor_timeline::channels::Role::Piano);
        assert_eq!(plan.channels[piano].program, plan0.channels[piano].program);
    }
}

#[cfg(test)]
mod play_09_saved {
    #[test]
    fn play_09_saving_the_mixer_keeps_the_chosen_instruments() {
        let d = std::env::temp_dir().join(format!("cantor-p9s-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let paths = crate::Paths {
            scores: d.clone(),
            user: d.clone(),
            soundfont: d.join("x.sf2"),
        };
        let mut st = crate::store(&paths);
        // The reader read the settings, then an instrument and a set were chosen.
        let mut read = st.settings_mut("1:l").clone();
        st.settings_mut("1:l").programs = vec![None, Some(71)];
        st.settings_mut("1:l").voice_set = Some("organ".into());
        read.tempo_percent = 80.0;
        crate::keep_mixer_settings(&mut st, "1:l", read);
        let s = st.settings("1:l").unwrap();
        assert_eq!(s.tempo_percent, 80.0);
        assert_eq!(s.programs, vec![None, Some(71)]);
        assert_eq!(s.voice_set.as_deref(), Some("organ"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// NFR-13: wrap the command handler so a panic in any command rejects its
/// promise with a readable message instead of aborting the app. Async
/// commands do their heavy work in `spawn_blocking`, whose panics already
/// come back as `Err` through `.await.map_err`.
fn guarded<R: tauri::Runtime>(
    h: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let resolver = invoke.resolver.clone();
        guard::catch(|| h(invoke), true, move |m| resolver.reject(m))
    }
}

#[cfg(test)]
mod set_01_app {
    use super::*;

    fn paths(name: &str) -> Paths {
        let d = std::env::temp_dir().join(format!("cantor-set01-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("bundled")).unwrap();
        Paths {
            scores: d.join("bundled"),
            user: d,
            soundfont: PathBuf::new(),
        }
    }

    fn add(st: &mut cantor_library::store::Store, list: &str, score: &str) {
        st.setlist_mut(list)
            .unwrap()
            .items
            .push(cantor_library::store::SetItem::Score {
                score: score.into(),
                start_page: None,
                note: String::new(),
            });
    }

    #[test]
    fn set_01_rename_and_delete_a_setlist_with_only_its_own_scores() {
        let p = paths("own");
        for f in ["Only.pdf", "Shared.pdf"] {
            std::fs::write(p.user.join(f), b"%PDF-1.4").unwrap();
        }
        std::fs::write(p.scores.join("Demo.pdf"), b"%PDF-1.4").unwrap();
        let mut st = store(&p);
        let a = st.create_setlist("A");
        let b = st.create_setlist("B");
        for s in ["1:Only", "1:Shared", "0:Demo"] {
            add(&mut st, &a, s);
        }
        add(&mut st, &b, "1:Shared");
        st.save().unwrap();

        rename_setlist_in(&p, &a, "Vårkonsert").unwrap();
        assert_eq!(store(&p).setlist(&a).unwrap().name, "Vårkonsert");
        assert!(rename_setlist_in(&p, &a, "  ").is_err());

        // Offered: only the user's scores no other list has (never bundled).
        let own = setlist_own_scores_in(&p, &a);
        assert_eq!(
            own.iter().map(|s| s.file.as_str()).collect::<Vec<_>>(),
            ["1:Only"]
        );
        assert_eq!(own[0].title, "Only");

        // Delete the list together with its own scores.
        delete_setlist_in(&p, &a, true).unwrap();
        let st = store(&p);
        assert!(st.setlist(&a).is_none());
        assert!(
            !p.user.join("Only.pdf").exists(),
            "its own score is deleted"
        );
        assert!(
            p.user.join("Shared.pdf").exists(),
            "a score in list B stays"
        );
        assert!(p.scores.join("Demo.pdf").exists(), "bundled scores stay");
        assert_eq!(st.setlist(&b).unwrap().items.len(), 1);

        // Without delete_scores, files stay.
        let mut st = store(&p);
        let d = st.create_setlist("D");
        add(&mut st, &d, "1:Shared");
        st.save().unwrap();
        delete_setlist_in(&p, &d, false).unwrap();
        assert!(p.user.join("Shared.pdf").exists());
        assert!(store(&p).setlist(&d).is_none());
    }

    /// The UI's exact JSON (`api.ts`: `{ id, deleteScores }`, `{ id, name }`)
    /// through Tauri's real argument parsing, as the iOS and Android web
    /// views send it.
    #[test]
    fn set_01_the_ui_json_reaches_the_commands() {
        use tauri::ipc::{CallbackFn, InvokeBody};
        use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
        let p = paths("ipc");
        std::fs::write(p.user.join("Only.pdf"), b"%PDF-1.4").unwrap();
        let mut st = store(&p);
        let a = st.create_setlist("A");
        add(&mut st, &a, "1:Only");
        st.save().unwrap();
        let user = p.user.clone();
        let app = mock_builder()
            .manage(p)
            .invoke_handler(tauri::generate_handler![
                rename_setlist,
                setlist_own_scores,
                delete_setlist
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let call = |cmd: &str, body: serde_json::Value| {
            get_ipc_response(
                &w,
                tauri::webview::InvokeRequest {
                    cmd: cmd.into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::Json(body),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.to_string(),
                },
            )
        };
        call(
            "rename_setlist",
            serde_json::json!({ "id": a, "name": "Ny" }),
        )
        .unwrap();
        assert_eq!(
            cantor_library::store::Store::open(&user)
                .setlist(&a)
                .unwrap()
                .name,
            "Ny"
        );
        let own = call("setlist_own_scores", serde_json::json!({ "id": a }))
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap();
        assert_eq!(
            own,
            serde_json::json!([{ "file": "1:Only", "title": "Only" }])
        );
        // Tauri expects camelCase: a snake_case key would be ignored and
        // the scores kept, so this proves the name the UI uses matters.
        let b = {
            let mut st = cantor_library::store::Store::open(&user);
            let b = st.create_setlist("B");
            add(&mut st, &b, "1:Only");
            st.save().unwrap();
            b
        };
        call(
            "delete_setlist",
            serde_json::json!({ "id": b, "delete_scores": true }),
        )
        .unwrap();
        assert!(user.join("Only.pdf").exists());
        call(
            "delete_setlist",
            serde_json::json!({ "id": a, "deleteScores": true }),
        )
        .unwrap();
        assert!(
            !user.join("Only.pdf").exists(),
            "deleteScores reached the command"
        );
        let st = cantor_library::store::Store::open(&user);
        assert!(st.setlist(&a).is_none());
    }
}

#[cfg(test)]
mod cond_22_app {
    use super::*;
    use cantor_score::NoteEdit as E;

    #[test]
    fn cond_22_editor_edit_strings_map_to_note_edits() {
        assert_eq!(note_edit_of("up").unwrap(), E::Step(1));
        assert_eq!(note_edit_of("down").unwrap(), E::Step(-1));
        assert_eq!(note_edit_of("step:-7").unwrap(), E::Step(-7));
        assert_eq!(note_edit_of("rest").unwrap(), E::Rest);
        assert_eq!(note_edit_of("acc:-1").unwrap(), E::Accidental(-1));
        assert_eq!(
            note_edit_of("dur:eighth:1").unwrap(),
            E::Duration {
                kind: cantor_score::NoteType::Eighth,
                dots: 1
            }
        );
        assert_eq!(note_edit_of("tie:1").unwrap(), E::Tie(true));
        assert_eq!(note_edit_of("tie:0").unwrap(), E::Tie(false));
        assert_eq!(
            note_edit_of("set:F:1:5").unwrap(),
            E::Set(cantor_score::Pitch {
                step: cantor_score::Step::F,
                alter: 1,
                octave: 5
            })
        );
        let a4 = cantor_score::Pitch {
            step: cantor_score::Step::A,
            alter: 0,
            octave: 4,
        };
        assert_eq!(note_edit_of("del").unwrap(), E::Delete);
        assert_eq!(note_edit_of("chord:A:0:4").unwrap(), E::ChordAdd(a4));
        assert_eq!(
            note_edit_of("ins:A:0:4:half:1").unwrap(),
            E::Insert {
                pitch: Some(a4),
                kind: cantor_score::NoteType::Half,
                dots: 1
            }
        );
        assert_eq!(
            note_edit_of("ins:rest:quarter:0").unwrap(),
            E::Insert {
                pitch: None,
                kind: cantor_score::NoteType::Quarter,
                dots: 0
            }
        );
        assert_eq!(
            note_edit_of("time:3:4").unwrap(),
            E::Time {
                beats: 3,
                beat_type: 4
            }
        );
        for bad in [
            "",
            "ins:A:0:4:half",
            "time:3",
            "time:x:4",
            "chord:H:0:4",
            "acc:3",
            "dur:quaver:0",
            "dur:eighth:3",
            "set:H:0:4",
            "step:x",
            "jump",
        ] {
            assert!(note_edit_of(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn lib_10_bars_in_doubt_are_listed_by_bar_and_go_when_checked() {
        use convert::BarDoubt;
        let d = std::env::temp_dir().join(format!("cantor-l10d-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let bar = |n: u32| {
            format!(r#"<measure number="{n}"><note><rest/><duration>4</duration></note></measure>"#)
        };
        let xml = format!(
            r#"<score-partwise><part-list><score-part id="A"><part-name>S</part-name></score-part><score-part id="B"><part-name>P</part-name></score-part></part-list><part id="A">{0}{1}</part><part id="B"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves></attributes><note><rest/><duration>4</duration></note></measure>{1}</part></score-partwise>"#,
            bar(1),
            bar(2)
        );
        std::fs::write(d.join("EP.musicxml"), xml).unwrap();
        let list = || bar_doubts_in(&d, "EP", "EP.musicxml").unwrap();
        assert_eq!(list(), []);
        // Staves 1 and 2 are the piano's. Bar 9 is not in the score.
        let at = |measure, staff| BarDoubt { measure, staff };
        let path = convert::doubts_path(&d, "EP");
        convert::save_doubts(&path, &[at(0, 0), at(1, 0), at(1, 1), at(1, 2), at(9, 0)]);
        let check = |measure: usize, parts: &[usize], staves: &[usize]| BarToCheck {
            measure,
            number: (measure + 1).to_string(),
            parts: parts.to_vec(),
            staves: staves.to_vec(),
        };
        assert_eq!(
            list(),
            [check(0, &[0], &[0]), check(1, &[0, 1], &[0, 1, 2])]
        );
        assert!(bar_checked_in(&d, "EP", 1));
        assert!(!bar_checked_in(&d, "EP", 1));
        assert_eq!(list(), [check(0, &[0], &[0])]);
        assert!(bar_checked_in(&d, "EP", 0) && bar_checked_in(&d, "EP", 9));
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cond_22_saving_keeps_the_first_original_and_replaces_an_mxl() {
        let dir = std::env::temp_dir().join(format!("c22save-{}", cantor_library::store::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Ave.mxl"), b"first").unwrap();
        save_score_xml(&dir, "Ave.mxl", b"first", b"<second/>").unwrap();
        save_score_xml(&dir, "Ave.musicxml", b"<second/>", b"<third/>").unwrap();
        assert!(!dir.join("Ave.mxl").exists());
        assert_eq!(
            std::fs::read(dir.join("Ave.musicxml")).unwrap(),
            b"<third/>"
        );
        assert_eq!(
            std::fs::read(dir.join(".originals/Ave.mxl")).unwrap(),
            b"first"
        );
    }
}

#[cfg(test)]
mod nfr_14 {
    /// NFR-14: one version number for every build of both editions on every
    /// platform, kept in tauri.conf.json (the App Store / TestFlight
    /// number). The edition configs must not override it, and the Windows
    /// package takes it as is.
    #[test]
    fn nfr_14_one_version_for_every_edition_and_platform() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let v = conf["version"].as_str().unwrap();
        let parts: Vec<&str> = v.split('.').collect();
        assert_eq!(parts.len(), 3, "{v}");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()), "{v}");
        for extra in [
            include_str!("../tauri.conductor.conf.json"),
            include_str!("../tauri.homr.conf.json"),
        ] {
            let e: serde_json::Value = serde_json::from_str(extra).unwrap();
            assert!(e.get("version").is_none());
        }
        let msix = include_str!("../../../tools/msix/pack.ps1");
        assert!(!msix.contains("GITHUB_RUN_NUMBER"));
        assert!(msix.contains("$($v[0]).$($v[1]).$($v[2]).0"));
    }

    #[test]
    fn perf_04_a_typed_tempo_of_the_recording_becomes_two_bar_marks() {
        use crate::{follow_recording, printed_bars, tempo_marks, TrackInfo};
        let path = format!(
            "{}/../../fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl",
            env!("CARGO_MANIFEST_DIR")
        );
        let bars = printed_bars(std::path::Path::new(&path)).unwrap();
        let tm = cantor_timeline::build_timemap(
            &cantor_score::parse_score_file(&std::fs::read(&path).unwrap()).unwrap(),
        );
        // The printed tempo and where each played bar starts at it.
        assert!((bars.bpm - tm.tempos[0].1).abs() < 1e-9);
        assert_eq!(bars.starts.len(), tm.measure_starts.len());
        assert_eq!(bars.starts[0], 0.0);
        assert!(bars.starts.windows(2).all(|w| w[1] > w[0]));
        // A recording 2 % slower than printed, whose music starts at 1.5 s.
        let typed = bars.bpm * 0.98;
        let marks = tempo_marks(&bars, 1.5, typed).unwrap();
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0], (0, 1.5));
        assert_eq!(marks[1].0, bars.starts.len() * 3 / 4);
        // The score then runs at the typed tempo all the way through.
        let info = TrackInfo {
            anchors: marks,
            ..Default::default()
        };
        let (bent, info) = follow_recording(tm.clone(), &info);
        assert!((info.offset_sec - 1.5).abs() < 1e-6);
        assert!(
            (bent.tempos[0].1 - typed).abs() < 0.01,
            "{}",
            bent.tempos[0].1
        );
        let last = tm.measure_starts.len() - 1;
        let (was, now) = (
            tm.seconds_at(tm.measure_starts[last]),
            bent.seconds_at(bent.measure_starts[last]),
        );
        assert!((now - was / 0.98).abs() < 0.02, "{now} {was}");
        // Nonsense is refused: no tempo, and a score too short to fit.
        assert!(tempo_marks(&bars, 0.0, 0.0).is_none());
        assert!(tempo_marks(&bars, 0.0, f64::NAN).is_none());
        let short = crate::PrintedBars {
            bpm: 100.0,
            starts: vec![0.0, 2.4, 4.8],
        };
        assert!(tempo_marks(&short, 0.0, 90.0).is_none());
    }

    #[test]
    fn perf_04_a_received_song_is_an_offer_until_the_singer_takes_it() {
        use crate::{apple_music::Song, received_recording, recording_to_share, TrackInfo};
        let song = |id: &str| Song {
            store_id: id.into(),
            title: "Uptown Funk".into(),
            artist: "Mark Ronson".into(),
            album: String::new(),
            duration_sec: 269.7,
        };
        // Nothing set: nothing is sent.
        assert!(recording_to_share(&TrackInfo::default()).is_none());
        let conductor = TrackInfo {
            offset_sec: 0.35,
            anchors: vec![(0, 0.35), (96, 200.7)],
            apple: Some(song("1440818588")),
            ..Default::default()
        };
        let sent = recording_to_share(&conductor).unwrap();
        assert!(!sent.contains("offered"));
        // A singer with nothing gets the song as an offer, with the marks.
        let got = received_recording(None, false, &sent).unwrap();
        assert!(got.offered);
        assert_eq!(got.anchors, conductor.anchors);
        assert_eq!(got.apple, conductor.apple);
        // Still an offer when a new version comes before they said yes.
        assert!(
            received_recording(Some(&got), false, &sent)
                .unwrap()
                .offered
        );
        // They took it: the conductor's corrected tempo then simply applies.
        let taken = TrackInfo {
            offered: false,
            ..got.clone()
        };
        let corrected = recording_to_share(&TrackInfo {
            anchors: vec![(0, 0.35), (96, 199.67)],
            ..conductor.clone()
        })
        .unwrap();
        let now = received_recording(Some(&taken), false, &corrected).unwrap();
        assert!(!now.offered);
        assert_eq!(now.anchors[1], (96, 199.67));
        // Their own recording stays: another song they chose, or a file.
        let own = TrackInfo {
            apple: Some(song("999")),
            ..Default::default()
        };
        assert!(received_recording(Some(&own), false, &sent).is_none());
        assert!(received_recording(None, true, &sent).is_none());
        // Marks without a song (the conductor's recording is a file) are
        // not an offer: there is nothing to say yes to.
        let marks = recording_to_share(&TrackInfo {
            apple: None,
            ..conductor.clone()
        })
        .unwrap();
        assert!(!received_recording(None, false, &marks).unwrap().offered);
        // From anyone: a song id that is not an id is dropped, and what is
        // not the settings at all is refused.
        let bad = sent.replace("1440818588", "../../etc");
        assert!(received_recording(None, false, &bad)
            .unwrap()
            .apple
            .is_none());
        assert!(received_recording(None, false, "[1,2]").is_none());
        assert!(received_recording(None, false, r#"{"offset_sec":1e999}"#).is_none());
    }

    #[test]
    fn perf_04_saved_bar_marks_set_the_offset_and_the_score_clock() {
        use crate::{follow_recording, TrackInfo};
        let x = std::fs::read(format!(
            "{}/../../fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let tm = cantor_timeline::build_timemap(&cantor_score::parse_score_file(&x).unwrap());
        // No marks: the clock and the typed offset stand.
        let plain = TrackInfo {
            offset_sec: 1.5,
            ..Default::default()
        };
        let (same, info) = follow_recording(tm.clone(), &plain);
        assert_eq!(same, tm);
        assert_eq!(info.offset_sec, 1.5);
        // Marks as they are stored (an old file has none: serde default).
        let old: TrackInfo = serde_json::from_str(r#"{"offset_sec":2.0,"markers":[]}"#).unwrap();
        assert!(old.anchors.is_empty());
        let marked: TrackInfo =
            serde_json::from_str(r#"{"offset_sec":9.0,"anchors":[[0,4.0],[8,44.0]]}"#).unwrap();
        let (bent, info) = follow_recording(tm.clone(), &marked);
        // Bar 1 at second 4 and bar 9 at second 44 of the recording.
        let on_track = |visit: usize| bent.seconds_at(bent.measure_starts[visit]) + info.offset_sec;
        assert!((on_track(0) - 4.0).abs() < 1e-6);
        assert!((on_track(8) - 44.0).abs() < 1e-6);
        assert_eq!(info.anchors, marked.anchors);
        assert_eq!(bent.measure_starts, tm.measure_starts);
    }

    #[test]
    fn perf_04_bars_are_found_in_a_recording_by_listening() {
        use crate::find_bars;
        let x = std::fs::read(format!(
            "{}/../../fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.mxl",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let tm = cantor_timeline::build_timemap(&cantor_score::parse_score_file(&x).unwrap());
        // A recording of the first 12 bars: a hit on every beat, 10 % slower
        // than written, with 2 s before the music.
        let sr = 22_050u32;
        let beats = tm.beat_times();
        let bars: Vec<usize> = beats
            .iter()
            .enumerate()
            .filter(|(_, b)| b.1)
            .map(|(i, _)| i)
            .collect();
        let heard = &beats[..bars[12]];
        let place = |score_sec: f64| 2.0 + score_sec / 0.9;
        let mut buf = vec![0.0f32; ((place(heard.last().unwrap().0) + 2.0) * sr as f64) as usize];
        for b in heard {
            let at = (place(b.0) * sr as f64).round() as usize;
            for i in 0..sr as usize / 25 {
                let t = i as f32 / sr as f32;
                buf[at + i] +=
                    0.7 * (-t * 60.0).exp() * (2.0 * std::f32::consts::PI * 90.0 * t).sin();
            }
        }
        let clip = cantor_audio::AudioClip::mono(sr, buf);
        // The singer tapped bar 3 (played bar index 2), a little late.
        let tap = place(beats[bars[2]].0) + 0.06;
        let (marks, confidence) = find_bars(&tm, &clip, (2, tap)).expect("a tempo is heard");
        assert!(confidence >= cantor_audio::beat::MIN_CONFIDENCE);
        // One mark for bar 3 and for every bar after it, in order.
        assert_eq!(marks[0].0, 2);
        assert_eq!(marks.len(), tm.measure_starts.len() - 2);
        assert!(marks
            .windows(2)
            .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 > w[0].1));
        // The bars that sound are within 50 ms of where they are.
        for &(visit, at) in marks.iter().take(9) {
            let truth = place(beats[bars[visit]].0);
            assert!((at - truth).abs() < 0.05, "bar {visit} at {at}, is {truth}");
        }
        // A bar that is not in the score, and a recording of nothing.
        assert!(find_bars(&tm, &clip, (9999, 2.0)).is_none());
        let silence = cantor_audio::AudioClip::mono(sr, vec![0.0; sr as usize * 30]);
        assert!(find_bars(&tm, &silence, (0, 2.0)).is_none());
    }
}
