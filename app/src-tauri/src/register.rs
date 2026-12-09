//! COND-23: ConductorBird's member register: the commands over
//! `cantor_choir::register`. The register lives in the library
//! (`Members/`), so it is on this computer, in the private library folder
//! the conductor syncs, and in backups; never on the clearinghouse.

use crate::Paths;
use cantor_choir::register::{self, Person};
use serde::Serialize;
use tauri::State;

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
pub fn register_save(person: Person, paths: State<'_, Paths>) -> Result<Person, String> {
    need_conductor()?;
    register::save(&paths.user, person, now())
}

#[tauri::command]
pub fn register_delete(id: String, paths: State<'_, Paths>) -> Result<(), String> {
    need_conductor()?;
    register::delete(&paths.user, &id)
}

/// What an import did.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub duplicates: usize,
    pub nameless: usize,
    pub unknown: Vec<String>,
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
    let text = register::decode_text(&bytes);
    let found = register::import_csv(&text, choir, &register::list(lib))?;
    let added = found.people.len();
    for p in found.people {
        register::save(lib, p, now)?;
    }
    Ok(Imported {
        added,
        duplicates: found.duplicates,
        nameless: found.nameless,
        unknown: found.unknown,
    })
}

/// Import a CSV (Excel) file into choir `choir`. Without `path` a desktop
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
        "Medlemmar.csv"
    } else {
        "Members.csv"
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
    std::fs::write(&file, register::export_csv(&people, &lang))
        .map_err(|e| format!("register: {e}"))?;
    Ok(Some(file))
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
        .add_filter("CSV", &["csv", "txt"])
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
        // Not a score in the library.
        assert!(cantor_library::import::list_library(&[&lib]).is_empty());
        std::fs::remove_dir_all(lib).unwrap();
    }
}
