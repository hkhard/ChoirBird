//! ChoirBird and ConductorBird for Mac (DESK-01, COND-25), given out from
//! nikielhard.se outside the App Store, update themselves.
//!
//! 1. At start (at most once a day) or from ConductorBird > Check for
//!    Updates…, `update_check` asks the clearinghouse
//!    (`/v1/update/conductorbird/darwin/<arch>/<version>`) for a newer build.
//!    Only the version number and the Mac's kind leave the computer.
//! 2. The page asks the user: Update now, Later, or Skip this version.
//!    Nothing is downloaded before that.
//! 3. `update_install` downloads the build from nikielhard.se, checks its
//!    minisign signature (bound to the announced version) against
//!    [`PUBKEY`], replaces the app and restarts it.
//!
//! iOS, Android, Windows (the stores update those) and debug builds never
//! check: the commands answer "nothing" there.

// Only the Mac builds use the helpers below outside the tests.
#![cfg_attr(
    not(all(target_os = "macos", feature = "self-update")),
    allow(dead_code)
)]

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The public half of the update signing key. The private half stays on the
/// release Mac (`~/.tauri/conductorbird-updater.key`, password in the
/// Keychain; see docs/mac-release.md).
pub const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDlBNkVBREQ2MjU2MTJDNjMKUldSakxHRWwxcTF1bXU1V0hhWGJzN0dOcGVzUVVtS01lKzFGcU9JM1kyTk02d2l5VVY2NVVYYVAK";

/// An automatic check at most this often.
const DAY: u64 = 24 * 60 * 60;

/// What the computer remembers between checks.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct UpdateState {
    /// Unix seconds of the last automatic check.
    #[serde(default)]
    pub last_check: u64,
    /// The version the user chose to skip.
    #[serde(default)]
    pub skipped: Option<String>,
}

pub fn load_state(p: &Path) -> UpdateState {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_state(p: &Path, s: &UpdateState) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let b = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(p, b).map_err(|e| e.to_string())
}

/// An automatic check runs when a day has passed since the last one (or the
/// clock went backwards); a manual one always runs.
pub fn due(s: &UpdateState, now: u64, manual: bool) -> bool {
    manual || now < s.last_check || now - s.last_check >= DAY
}

/// Whether to ask about `version`: always when the user asked, else unless
/// it is the version they skipped (a newer one is asked about again).
pub fn offer(s: &UpdateState, version: &str, manual: bool) -> bool {
    manual || s.skipped.as_deref() != Some(version)
}

/// The app's name in the update URL: each edition has its own releases.
pub fn app_slug() -> &'static str {
    if cfg!(feature = "conductor") {
        "conductorbird"
    } else {
        "choirbird"
    }
}

/// The update URL; Tauri fills in `{{target}}`, `{{arch}}` and
/// `{{current_version}}`. The notes come in the page's language.
pub fn endpoint(server: &str, app: &str, lang: &str) -> String {
    let lang = if lang == "sv" { "sv" } else { "en" };
    format!(
        "{}/v1/update/{app}/{{{{target}}}}/{{{{arch}}}}/{{{{current_version}}}}?lang={lang}",
        server.trim_end_matches('/')
    )
}

/// What the page shows when there is a newer version.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct UpdateOffer {
    pub version: String,
    pub current: String,
    pub notes: String,
}

/// Download progress for the page (`update-progress` events).
#[derive(Serialize, Clone, Debug)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(all(target_os = "macos", feature = "self-update"))]
mod mac {
    use super::*;
    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_updater::{Update, UpdaterExt};

    /// The update found by the last check, kept until the user answers.
    #[derive(Default)]
    pub struct Pending(pub std::sync::Mutex<Option<Update>>);

    pub fn state_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
        app.path()
            .app_local_data_dir()
            .map(|d| d.join("update.json"))
            .map_err(|e| e.to_string())
    }

    pub async fn check(
        app: AppHandle,
        manual: bool,
        lang: String,
    ) -> Result<Option<UpdateOffer>, String> {
        let p = state_path(&app)?;
        let mut st = load_state(&p);
        let t = now();
        if !due(&st, t, manual) {
            return Ok(None);
        }
        if !manual {
            st.last_check = t;
            save_state(&p, &st)?;
        }
        let url = endpoint(&crate::choir::default_server(), app_slug(), &lang)
            .parse()
            .map_err(|e: url::ParseError| e.to_string())?;
        let found = app
            .updater_builder()
            .endpoints(vec![url])
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string())?
            .check()
            .await;
        let found = match found {
            Ok(f) => f,
            // A failed automatic check stays quiet; it tries again tomorrow.
            Err(e) if !manual => {
                log::warn!("update check: {e}");
                return Ok(None);
            }
            Err(e) => return Err(e.to_string()),
        };
        let Some(u) = found else { return Ok(None) };
        if !offer(&st, &u.version, manual) {
            return Ok(None);
        }
        let o = UpdateOffer {
            version: u.version.clone(),
            current: u.current_version.clone(),
            notes: u.body.clone().unwrap_or_default(),
        };
        *app.state::<Pending>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(u);
        Ok(Some(o))
    }

    pub async fn install(app: AppHandle) -> Result<(), String> {
        let u = app
            .state::<Pending>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or("check for updates first")?;
        let mut downloaded = 0u64;
        let h = app.clone();
        u.download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = h.emit("update-progress", UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
        app.restart()
    }
}

#[cfg(all(target_os = "macos", feature = "self-update"))]
pub use mac::Pending;

/// COND-25: the update plugin, on ConductorBird for Mac in release builds.
#[cfg(all(target_os = "macos", feature = "self-update"))]
pub fn install_plugin(app: &tauri::App) -> tauri::Result<()> {
    use tauri::Manager;
    app.handle()
        .plugin(tauri_plugin_updater::Builder::new().pubkey(PUBKEY).build())?;
    app.manage(Pending::default());
    Ok(())
}

/// Whether this build updates itself (the page shows the menu item and
/// checks at start only then).
pub fn enabled() -> bool {
    cfg!(all(
        target_os = "macos",
        feature = "self-update",
        not(debug_assertions)
    )) || std::env::var("CONDUCTORBIRD_UPDATE_DEBUG").is_ok_and(|v| v == "1")
        && cfg!(all(target_os = "macos", feature = "self-update"))
}

/// COND-25: is there a newer ConductorBird? `manual`: from the menu (always
/// checks, also offers a skipped version, reports errors).
#[tauri::command]
pub async fn update_check(
    app: tauri::AppHandle,
    manual: bool,
    lang: String,
) -> Result<Option<UpdateOffer>, String> {
    if !enabled() {
        let _ = (&app, manual, &lang);
        return Ok(None);
    }
    #[cfg(all(target_os = "macos", feature = "self-update"))]
    {
        mac::check(app, manual, lang).await
    }
    #[cfg(not(all(target_os = "macos", feature = "self-update")))]
    Ok(None)
}

/// COND-25: the user chose "Skip this version".
#[tauri::command]
pub fn update_skip(app: tauri::AppHandle, version: String) -> Result<(), String> {
    #[cfg(all(target_os = "macos", feature = "self-update"))]
    {
        let p = mac::state_path(&app)?;
        let mut st = load_state(&p);
        st.skipped = Some(version);
        save_state(&p, &st)
    }
    #[cfg(not(all(target_os = "macos", feature = "self-update")))]
    {
        let _ = (app, version);
        Ok(())
    }
}

/// COND-25: the user chose "Update now": download, check, install, restart.
#[tauri::command]
pub async fn update_install(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(all(target_os = "macos", feature = "self-update"))]
    {
        mac::install(app).await
    }
    #[cfg(not(all(target_os = "macos", feature = "self-update")))]
    {
        let _ = app;
        Err("this build does not update itself".into())
    }
}

/// COND-25: does this build update itself (shows Check for Updates…).
#[tauri::command]
pub fn update_enabled() -> bool {
    enabled()
}

#[cfg(test)]
mod cond_25 {
    use super::*;

    #[test]
    fn cond_25_automatic_check_at_most_once_a_day_manual_always() {
        let s = UpdateState {
            last_check: 1_000_000,
            skipped: None,
        };
        assert!(!due(&s, 1_000_000 + DAY - 1, false));
        assert!(due(&s, 1_000_000 + DAY, false));
        assert!(due(&s, 1_000_001, true));
        // A clock set back does not stop checks for good.
        assert!(due(&s, 5, false));
        assert!(due(&UpdateState::default(), now(), false));
    }

    #[test]
    fn cond_25_a_skipped_version_is_not_asked_again_a_newer_one_is() {
        let s = UpdateState {
            last_check: 0,
            skipped: Some("0.1.300".into()),
        };
        assert!(!offer(&s, "0.1.300", false));
        assert!(offer(&s, "0.1.301", false));
        // From the menu the user asked, so it is offered anyway.
        assert!(offer(&s, "0.1.300", true));
    }

    #[test]
    fn cond_25_endpoint_names_the_app_and_language_for_tauri_to_fill() {
        assert_eq!(
            endpoint("https://ch.example/", "conductorbird", "sv"),
            "https://ch.example/v1/update/conductorbird/{{target}}/{{arch}}/{{current_version}}?lang=sv"
        );
        assert!(endpoint("https://ch.example", "choirbird", "de")
            .ends_with("/v1/update/choirbird/{{target}}/{{arch}}/{{current_version}}?lang=en"));
    }

    #[test]
    fn desk_01_choirbird_for_mac_asks_for_its_own_releases() {
        let want = if cfg!(feature = "conductor") {
            "conductorbird"
        } else {
            "choirbird"
        };
        assert_eq!(app_slug(), want);
    }

    #[test]
    fn cond_25_state_survives_a_restart_and_a_broken_file_starts_fresh() {
        let d = std::env::temp_dir().join(format!("cantor-cond25-{}", std::process::id()));
        let p = d.join("sub").join("update.json");
        let s = UpdateState {
            last_check: 42,
            skipped: Some("0.2.0".into()),
        };
        save_state(&p, &s).unwrap();
        assert_eq!(load_state(&p), s);
        std::fs::write(&p, b"not json").unwrap();
        assert_eq!(load_state(&p), UpdateState::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cond_25_the_public_key_is_a_minisign_key() {
        use base64::Engine;
        let k = base64::engine::general_purpose::STANDARD
            .decode(PUBKEY)
            .unwrap();
        let k = String::from_utf8(k).unwrap();
        assert!(k.starts_with("untrusted comment: minisign public key"));
        // The plugin reads the same key from the Mac config (both editions),
        // and refuses a signature that is not bound to the announced
        // version.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.macos.conf.json")).unwrap();
        let u = &conf["plugins"]["updater"];
        assert_eq!(u["pubkey"], PUBKEY);
        assert_eq!(u["requireSignedVersion"], true);
    }

    #[test]
    fn cond_25_choirbird_and_debug_builds_do_not_update_themselves() {
        // Tests are debug builds: never on, unless the debug switch is set
        // on ConductorBird for Mac.
        if std::env::var("CONDUCTORBIRD_UPDATE_DEBUG").is_err() {
            assert!(!enabled());
        }
    }
}
