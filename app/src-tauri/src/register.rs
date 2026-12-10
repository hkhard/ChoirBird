//! COND-23: ConductorBird's member register: the commands over
//! `cantor_choir::register`. The register lives in the library
//! (`Members/`), so it is on this computer, in the private library folder
//! the conductor syncs, and in backups; never on the clearinghouse.

use crate::Paths;
use cantor_choir::register::{self, Group, Person};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Tells every window (the register and any person windows) that the
/// register changed, so each shows the files as they are now.
fn changed(app: &AppHandle) {
    let _ = app.emit("register-changed", ());
}

fn need_conductor() -> Result<(), String> {
    if crate::choir::is_conductor() {
        Ok(())
    } else {
        Err("only in ConductorBird".into())
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[tauri::command]
pub fn register_list(paths: State<'_, Paths>) -> Result<Vec<Person>, String> {
    need_conductor()?;
    Ok(register::list(&paths.user))
}

#[tauri::command]
pub fn register_save(
    person: Person,
    paths: State<'_, Paths>,
    app: AppHandle,
) -> Result<Person, String> {
    need_conductor()?;
    let saved = register::save(&paths.user, person, now())?;
    changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn register_delete(id: String, paths: State<'_, Paths>, app: AppHandle) -> Result<(), String> {
    need_conductor()?;
    register::delete(&paths.user, &id)?;
    changed(&app);
    Ok(())
}

/// The window label for a person: `person-<id>`, or a fresh one for a new
/// person. Ids are hex, so the label is always a valid window label.
pub fn person_window_label(id: &str, nonce: u64) -> String {
    if id.is_empty() {
        format!("person-new-{nonce}")
    } else {
        format!(
            "person-{}",
            id.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        )
    }
}

/// The page a person window loads: the app with `?person=` (and the choir
/// a new person starts in).
pub fn person_window_url(id: &str, choir: &str) -> String {
    let enc = |s: &str| {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect::<String>()
    };
    if id.is_empty() {
        format!("index.html?person=new&choir={}", enc(choir))
    } else {
        format!("index.html?person={}", enc(id))
    }
}

/// Opens a person in a window of their own, independent of the main
/// window: it can be moved anywhere, beside other people, onto another
/// screen. Opening someone already open brings their window to the front.
/// `id` '' is a new person, in choir `choir`. Async: building a window
/// inside a synchronous command waits on the main thread, which is busy
/// running the command (a deadlock).
#[tauri::command]
pub async fn register_open_window(
    id: String,
    choir: String,
    title: String,
    app: AppHandle,
) -> Result<(), String> {
    need_conductor()?;
    #[cfg(desktop)]
    {
        use tauri::Manager;
        let label = person_window_label(&id, now_nanos());
        if let Some(w) = app.get_webview_window(&label) {
            let _ = w.unminimize();
            let _ = w.show();
            return w.set_focus().map_err(|e| e.to_string());
        }
        let w = tauri::WebviewWindowBuilder::new(
            &app,
            label,
            tauri::WebviewUrl::App(person_window_url(&id, &choir).into()),
        )
        .title(title)
        .inner_size(860.0, 720.0)
        .min_inner_size(420.0, 360.0)
        .resizable(true)
        .build()
        .map_err(|e| e.to_string())?;
        // Windows and Linux give every new window the app's menu bar; a
        // person window is a form, with no File or Conductor menu of its
        // own (on a Mac the menu bar is the app's, at the top).
        #[cfg(not(target_os = "macos"))]
        w.remove_menu().map_err(|e| e.to_string())?;
        let _ = w;
        Ok(())
    }
    #[cfg(mobile)]
    {
        let _ = (id, choir, title, app);
        Err("one window only on this device".into())
    }
}

#[cfg(desktop)]
fn now_nanos() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Closes the person window that asks (after Save, Cancel or Delete).
#[tauri::command]
pub fn register_close_window(window: tauri::WebviewWindow) -> Result<(), String> {
    if !window.label().starts_with("person-") {
        return Err("not a person window".into());
    }
    window.destroy().map_err(|e| e.to_string())
}

/// Sets a person window's title (their name, as it is typed).
#[tauri::command]
pub fn register_window_title(title: String, window: tauri::WebviewWindow) -> Result<(), String> {
    if !window.label().starts_with("person-") {
        return Ok(());
    }
    #[cfg(desktop)]
    return window.set_title(&title).map_err(|e| e.to_string());
    #[cfg(mobile)]
    {
        let _ = title;
        Ok(())
    }
}

/// What an import did.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub duplicates: usize,
    pub nameless: usize,
    pub unknown: Vec<String>,
    /// Impossible dates, moved into the notes as written.
    pub bad_dates: usize,
}

/// Import a CSV file's people into choir `choir`, leaving out those already
/// there.
pub(crate) fn import_file(
    lib: &std::path::Path,
    file: &std::path::Path,
    choir: &str,
    now: u64,
) -> Result<Imported, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("register: {e}"))?;
    if bytes.len() > 20 << 20 {
        return Err("register: the file is too big".into());
    }
    let rows = if cantor_choir::xlsx::is_xlsx(&bytes) {
        cantor_choir::xlsx::read_first_sheet(&bytes)?
    } else {
        register::parse_csv(&register::decode_text(&bytes))
    };
    let found =
        register::import_rows_with(&rows, choir, &register::list(lib), &register::groups(lib))?;
    let added = found.people.len();
    for g in found.groups {
        register::save_group(lib, g, now)?;
    }
    for p in found.people {
        register::save(lib, p, now)?;
    }
    Ok(Imported {
        added,
        duplicates: found.duplicates,
        nameless: found.nameless,
        unknown: found.unknown,
        bad_dates: found.bad_dates,
    })
}

/// Import an Excel workbook (`.xlsx`) or a CSV file into choir `choir`. Without `path` a desktop
/// asks for the file; `None` back when the user cancels.
#[tauri::command]
pub async fn register_import(
    path: Option<String>,
    choir: String,
    app: tauri::AppHandle,
) -> Result<Option<Imported>, String> {
    use tauri::Manager;
    need_conductor()?;
    let file = match path {
        Some(p) => p,
        None => match pick_csv(&app).await {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let lib = app.state::<Paths>().user.clone();
    tauri::async_runtime::spawn_blocking(move || {
        import_file(&lib, std::path::Path::new(&file), &choir, now()).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Write the register (of choir `choir`, or everyone when empty) as a CSV
/// that Excel opens. Without `path` a desktop asks where; returns where it
/// was written, `None` when the user cancels.
#[tauri::command]
pub async fn register_export(
    choir: String,
    lang: String,
    path: Option<String>,
    app: tauri::AppHandle,
) -> Result<Option<String>, String> {
    use tauri::Manager;
    need_conductor()?;
    let name = if lang == "sv" {
        "Medlemmar.xlsx"
    } else {
        "Members.xlsx"
    };
    let file = match path {
        Some(p) => p,
        None => match save_csv(&app, name).await {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let lib = app.state::<Paths>().user.clone();
    let people: Vec<Person> = register::list(&lib)
        .into_iter()
        .filter(|p| choir.is_empty() || p.choir == choir)
        .collect();
    let rows = register::export_rows_with(&people, &register::groups(&lib), &lang);
    std::fs::write(&file, table_bytes(&file, &rows, None, &lang))
        .map_err(|e| format!("register: {e}"))?;
    Ok(Some(file))
}

/// Rows as the bytes of `file`: an Excel workbook for `.xlsx` (with the
/// help sheet when given), else a CSV that Excel opens.
fn table_bytes(
    file: &str,
    rows: &[Vec<String>],
    help: Option<&[Vec<String>]>,
    lang: &str,
) -> Vec<u8> {
    use cantor_choir::xlsx::{self, Sheet};
    if !file.to_lowercase().ends_with(".xlsx") {
        return register::rows_csv(rows).into_bytes();
    }
    let sv = lang == "sv";
    let widths = [
        28.0, 9.0, 16.0, 28.0, 24.0, 11.0, 16.0, 13.0, 14.0, 10.0, 32.0, 40.0,
    ];
    let mut sheets = vec![Sheet {
        name: if sv { "Medlemmar" } else { "Members" },
        rows,
        widths: &widths,
    }];
    if let Some(help) = help {
        sheets.push(Sheet {
            name: if sv {
                "Så fyller du i"
            } else {
                "How to fill it in"
            },
            rows: help,
            widths: &[24.0, 100.0],
        });
    }
    xlsx::write(&sheets)
}

/// COND-23: save the import template (an Excel workbook, or a CSV when the
/// name ends in .csv) where the conductor chooses. `None` when cancelled.
#[tauri::command]
pub async fn register_template(
    lang: String,
    path: Option<String>,
    app: tauri::AppHandle,
) -> Result<Option<String>, String> {
    need_conductor()?;
    let name = if lang == "sv" {
        "Medlemsmall.xlsx"
    } else {
        "Member template.xlsx"
    };
    let file = match path {
        Some(p) => p,
        None => match save_csv(&app, name).await {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let (rows, help) = register::template(&lang);
    std::fs::write(&file, table_bytes(&file, &rows, Some(&help), &lang))
        .map_err(|e| format!("register: {e}"))?;
    Ok(Some(file))
}

/// What adding the app's members did.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct FromApp {
    pub added: usize,
    pub linked: usize,
}

/// Save the people `from_app` found.
pub(crate) fn add_from_app(
    lib: &std::path::Path,
    members: &[cantor_choir::client::MemberInfo],
    choir: &str,
    now: u64,
) -> Result<FromApp, String> {
    let (added, linked) = register::from_app(members, choir, &register::list(lib));
    let n = FromApp {
        added: added.len(),
        linked: linked.len(),
    };
    for p in added.into_iter().chain(linked) {
        register::save(lib, p, now)?;
    }
    Ok(n)
}

/// COND-23: put the people who joined choir `choir` in ChoirBird into the
/// register (name and part; the rest is the conductor's to fill in).
#[tauri::command]
pub async fn register_from_app(choir: String, app: tauri::AppHandle) -> Result<FromApp, String> {
    use tauri::Manager;
    need_conductor()?;
    let roster = crate::choir::conductor_roster(choir.clone(), app.clone()).await?;
    let lib = app.state::<Paths>().user.clone();
    tauri::async_runtime::spawn_blocking(move || add_from_app(&lib, &roster.members, &choir, now()))
        .await
        .map_err(|e| e.to_string())?
}

/// COND-23: the groups (board, committees ...) of every choir.
#[tauri::command]
pub fn register_groups(paths: State<'_, Paths>) -> Result<Vec<Group>, String> {
    need_conductor()?;
    Ok(register::groups(&paths.user))
}

#[tauri::command]
pub fn register_save_group(
    group: Group,
    paths: State<'_, Paths>,
    app: AppHandle,
) -> Result<Group, String> {
    need_conductor()?;
    let g = register::save_group(&paths.user, group, now())?;
    changed(&app);
    Ok(g)
}

/// Remove a group and everyone's place in it; how many people were in it.
#[tauri::command]
pub fn register_delete_group(
    id: String,
    paths: State<'_, Paths>,
    app: AppHandle,
) -> Result<usize, String> {
    need_conductor()?;
    let n = register::delete_group(&paths.user, &id, now())?;
    changed(&app);
    Ok(n)
}

/// Add the usual groups (board, committees ...) that choir `choir` does
/// not have yet (by name). Returns the groups added.
#[tauri::command]
pub fn register_add_suggested_groups(
    choir: String,
    lang: String,
    paths: State<'_, Paths>,
) -> Result<Vec<Group>, String> {
    need_conductor()?;
    add_suggested(&paths.user, &choir, &lang, now())
}

pub(crate) fn add_suggested(
    lib: &std::path::Path,
    choir: &str,
    lang: &str,
    now: u64,
) -> Result<Vec<Group>, String> {
    let have = register::groups(lib);
    let mut out = Vec::new();
    for g in register::suggested_groups(choir, lang) {
        if !have
            .iter()
            .any(|h| h.choir == choir && h.name.to_lowercase() == g.name.to_lowercase())
        {
            out.push(register::save_group(lib, g, now)?);
        }
    }
    Ok(out)
}

/// `mailto:` with these people in Bcc (empty: nobody has an address).
#[tauri::command]
pub fn register_mailto(ids: Vec<String>, paths: State<'_, Paths>) -> Result<String, String> {
    need_conductor()?;
    let people: Vec<Person> = register::list(&paths.user)
        .into_iter()
        .filter(|p| ids.contains(&p.id))
        .collect();
    Ok(register::mailto_bcc(&people))
}

#[cfg(desktop)]
async fn pick_csv(app: &tauri::AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .add_filter("Excel / CSV", &["xlsx", "csv", "txt"])
        .pick_file(move |p| {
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

#[cfg(not(desktop))]
async fn pick_csv(_app: &tauri::AppHandle) -> Option<String> {
    None
}

#[cfg(desktop)]
async fn save_csv(app: &tauri::AppHandle, name: &str) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .add_filter("Excel", &["xlsx"])
        .add_filter("CSV", &["csv"])
        .set_file_name(name)
        .save_file(move |p| {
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

#[cfg(not(desktop))]
async fn save_csv(_app: &tauri::AppHandle, _name: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod cond_23_app {
    use super::*;

    #[test]
    fn cond_23_importing_the_same_excel_file_twice_adds_people_once() {
        let lib = std::env::temp_dir().join(format!("cond23-app-{}", now()));
        std::fs::create_dir_all(&lib).unwrap();
        let file = lib.join("list.csv");
        // Windows-1252, as Excel's "CSV (semicolon separated)".
        std::fs::write(
            &file,
            b"Namn;St\xe4mma;Telefon\nJ\xf6rgen \xc5s;Tenor 2;070-1\nAnna Ek;S1;\n",
        )
        .unwrap();
        let r = import_file(&lib, &file, "c1", 5).unwrap();
        assert_eq!((r.added, r.duplicates), (2, 0));
        let r = import_file(&lib, &file, "c1", 6).unwrap();
        assert_eq!((r.added, r.duplicates), (0, 2));
        let people = register::list(&lib);
        assert_eq!(people.len(), 2);
        assert_eq!(
            (people[0].name.as_str(), people[0].part.as_str()),
            ("Anna Ek", "S1")
        );
        assert_eq!(
            (people[1].name.as_str(), people[1].part.as_str()),
            ("Jörgen Ås", "T2")
        );
        // The same people from the Excel template, filled in: no more.
        let (mut rows, help) = register::template("sv");
        rows.push(
            ["Anna Ek", "S1", "", "", "", "", "", "", "", "", ""]
                .map(String::from)
                .to_vec(),
        );
        let x = lib.join("Medlemsmall.xlsx");
        std::fs::write(&x, table_bytes("a.xlsx", &rows, Some(&help), "sv")).unwrap();
        let r = import_file(&lib, &x, "c1", 7).unwrap();
        assert_eq!((r.added, r.duplicates), (0, 1));
        // A groups column makes the groups; suggested ones are added once.
        std::fs::write(
            &file,
            "Namn;Grupper och roller\nAnna Ek;Styrelse (Kassör)\nDan Ny;Styrelse (Ordförande), Festkommitté\n",
        )
        .unwrap();
        let r = import_file(&lib, &file, "c1", 8).unwrap();
        assert_eq!((r.added, r.duplicates), (1, 1));
        let gs = register::groups(&lib);
        assert_eq!(
            gs.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            ["Festkommitté", "Styrelse"]
        );
        let added = add_suggested(&lib, "c1", "sv", 9).unwrap();
        assert!(!added
            .iter()
            .any(|g| g.name == "Styrelse" || g.name == "Festkommitté"));
        assert!(added.iter().any(|g| g.name == "Valberedning"));
        assert!(add_suggested(&lib, "c1", "sv", 10).unwrap().is_empty());
        // Not a score in the library.
        assert!(cantor_library::import::list_library(&[&lib]).is_empty());
        std::fs::remove_dir_all(lib).unwrap();
    }
}

#[cfg(test)]
mod cond_23_from_app {
    use super::*;

    #[test]
    fn cond_23_the_choirs_app_members_go_into_the_register_once() {
        let lib = std::env::temp_dir().join(format!("cond23-app2-{}", now()));
        std::fs::create_dir_all(&lib).unwrap();
        let m = |id: &str, name: &str, part: &str| cantor_choir::client::MemberInfo {
            member_id: id.into(),
            name: name.into(),
            part: part.into(),
            device_name: "iPhone".into(),
            joined: String::new(),
            revoked: false,
            via: None,
        };
        let roster = [
            m("m1", "Testare Ett", "S1"),
            m("m2", "Testare Två", "Bas 2"),
        ];
        let r = add_from_app(&lib, &roster, "sune", 1).unwrap();
        assert_eq!((r.added, r.linked), (2, 0));
        assert_eq!(
            add_from_app(&lib, &roster, "sune", 2).unwrap(),
            FromApp {
                added: 0,
                linked: 0
            }
        );
        let people = register::list(&lib);
        assert_eq!(people.len(), 2);
        assert!(people
            .iter()
            .all(|p| p.choir == "sune" && !p.member_id.is_empty()));
        assert_eq!(people[1].part, "B2");
        std::fs::remove_dir_all(lib).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cond_23_a_person_window_is_labelled_by_the_person_and_loads_them() {
        assert_eq!(
            person_window_label("00000000000000a1", 7),
            "person-00000000000000a1"
        );
        // Anything that is not a letter or digit is left out of a label.
        assert_eq!(person_window_label("ab/../c d", 7), "person-abcd");
        // A new person gets a window of their own each time.
        assert_eq!(person_window_label("", 7), "person-new-7");
        assert_ne!(person_window_label("", 7), person_window_label("", 8));
        assert_eq!(
            person_window_url("00000000000000a1", "ch1"),
            "index.html?person=00000000000000a1"
        );
        assert_eq!(
            person_window_url("", "Kör & co"),
            "index.html?person=new&choir=K%C3%B6r%20%26%20co"
        );
    }
}
