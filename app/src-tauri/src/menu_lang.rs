//! NFR-10: the native menu bar (Mac and Windows) in the UI's language.
//!
//! The menus are built in English (Tauri's default menu plus the Conductor
//! menu). When the page tells the backend its language (`set_ui_lang`),
//! every item gets its Swedish text from [`sv`], or its English text back.
//! An item with no entry keeps its text, so a new one shows up in the test
//! below rather than silently in English.

/// The Swedish text of an English menu label, as macOS and Windows word it
/// in Swedish ("Arkiv", "Klistra in"). `&` mnemonics are ignored.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub fn sv(en: &str) -> Option<String> {
    let plain = en.replace('&', "");
    let plain = plain.trim();
    // "About ConductorBird", "Hide ConductorBird", "Quit ConductorBird".
    for (pre, sv_pre) in [("About ", "Om "), ("Hide ", "Göm "), ("Quit ", "Avsluta ")] {
        if let Some(app) = plain.strip_prefix(pre) {
            if app.contains("Bird") {
                return Some(format!("{sv_pre}{app}"));
            }
        }
    }
    let s = match plain {
        // Menu titles.
        "File" => "Arkiv",
        "Edit" => "Redigera",
        "View" => "Visa",
        "Window" => "Fönster",
        "Help" => "Hjälp",
        "Conductor" => "Dirigent",
        // Tauri's default items.
        "About" => "Om",
        "Services" => "Tjänster",
        "Hide" => "Göm",
        "Hide Others" => "Göm övriga",
        "Show All" => "Visa alla",
        "Quit" => "Avsluta",
        "Exit" => "Avsluta",
        "Close" | "Close Window" => "Stäng fönster",
        "Undo" => "Ångra",
        "Redo" => "Gör om",
        "Cut" => "Klipp ut",
        "Copy" => "Kopiera",
        "Paste" => "Klistra in",
        "Paste and Match Style" => "Klistra in och matcha stil",
        "Delete" => "Radera",
        "Select All" => "Markera allt",
        "Minimize" => "Minimera",
        "Maximize" => "Maximera",
        "Zoom" => "Zooma",
        "Toggle Full Screen" | "Fullscreen" => "Helskärm",
        "Bring All to Front" => "Lägg alla överst",
        // ConductorBird's own.
        "Settings…" => "Inställningar…",
        "Check for Updates…" => "Sök efter uppdateringar…",
        "ConductorBird Help" => "ConductorBird Hjälp",
        "ChoirBird Help" => "ChoirBird Hjälp",
        "Show Introduction" => "Visa introduktionen",
        "Edit Notes" => "Redigera noter",
        "Staves and Arrangement…" => "Notsystem och arrangemang…",
        "Instructions" => "Instruktioner",
        "New Rehearsal Note" => "Ny repetitionsanteckning",
        "Choir and Members…" => "Kör och medlemmar…",
        "Member Register…" => "Medlemsregister…",
        "Groups and Roles…" => "Grupper och roller…",
        "Send to the Choir…" => "Skicka till kören…",
        "Show Rehearsal Code" => "Visa repetitionskoden",
        "Manage Choirs…" => "Hantera körer…",
        "Conductor Settings…" => "Dirigentinställningar…",
        _ => return None,
    };
    Some(s.to_string())
}

/// Every item of the menu bar with its English text, kept so the language
/// can switch both ways.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub struct MenuTexts(pub std::sync::Mutex<Vec<(tauri::menu::MenuItemKind<tauri::Wry>, String)>>);

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl MenuTexts {
    pub fn of(menu: &tauri::menu::Menu<tauri::Wry>) -> Self {
        fn walk(
            items: Vec<tauri::menu::MenuItemKind<tauri::Wry>>,
            out: &mut Vec<(tauri::menu::MenuItemKind<tauri::Wry>, String)>,
        ) {
            use tauri::menu::MenuItemKind as K;
            for it in items {
                let text = match &it {
                    K::MenuItem(i) => i.text().ok(),
                    K::Submenu(s) => {
                        if let Ok(sub) = s.items() {
                            walk(sub, out);
                        }
                        s.text().ok()
                    }
                    K::Predefined(p) => p.text().ok(),
                    K::Check(c) => c.text().ok(),
                    K::Icon(i) => i.text().ok(),
                };
                if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
                    out.push((it, t));
                }
            }
        }
        let mut out = Vec::new();
        walk(menu.items().unwrap_or_default(), &mut out);
        Self(std::sync::Mutex::new(out))
    }

    /// Swedish (`sv` true) or the English the menus were built with.
    pub fn apply(&self, sv_lang: bool) {
        use tauri::menu::MenuItemKind as K;
        for (it, en) in self.0.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            let text = if sv_lang {
                sv(en).unwrap_or_else(|| en.clone())
            } else {
                en.clone()
            };
            let _ = match it {
                K::MenuItem(i) => i.set_text(&text),
                K::Submenu(s) => s.set_text(&text),
                K::Predefined(p) => p.set_text(&text),
                K::Check(c) => c.set_text(&text),
                K::Icon(i) => i.set_text(&text),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sv;

    #[test]
    fn nfr_10_every_conductor_menu_item_has_swedish() {
        for (_, label, _) in crate::CONDUCTOR_MENU {
            if let Some(l) = label {
                assert!(sv(l).is_some(), "no Swedish for menu item {l:?}");
            }
        }
        for l in [
            "Conductor",
            "ChoirBird Help",
            "Settings…",
            "Check for Updates…",
            "ConductorBird Help",
            "Show Introduction",
        ] {
            assert!(sv(l).is_some(), "no Swedish for {l:?}");
        }
    }

    #[test]
    fn nfr_10_default_menu_labels_have_swedish() {
        assert_eq!(sv("File").as_deref(), Some("Arkiv"));
        assert_eq!(sv("&Copy").as_deref(), Some("Kopiera"));
        assert_eq!(sv("&Exit").as_deref(), Some("Avsluta"));
        assert_eq!(
            sv("Quit ConductorBird").as_deref(),
            Some("Avsluta ConductorBird")
        );
        assert_eq!(
            sv("About ConductorBird").as_deref(),
            Some("Om ConductorBird")
        );
        assert_eq!(sv("Something new"), None);
    }
}
