//! COND-23: the conductor's register of the people in their choirs.
//!
//! One JSON file per person under `<library>/Members/`. The files are plain
//! library files, so the conductor's private library folder (DATA-02)
//! carries them between their computers (last writer wins per person) and
//! backups (DATA-03) keep them. Nothing here ever goes to the clearinghouse,
//! into a setlist bundle or into a choir's shared folder: this is personal
//! data that only the conductor keeps. See `docs/plans/cond-23-member-register.md`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Folder in the library that holds the register.
pub const DIR: &str = "Members";

/// Whether someone sings now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Active,
    /// On leave for a while.
    Leave,
    /// Has left the choir (kept for the history, or until deleted).
    Former,
}

/// One person in one of the conductor's choirs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    /// 16 hex digits; also the file name.
    pub id: String,
    /// The choir's id (server or folder choir); empty: not in a choir yet.
    pub choir: String,
    pub name: String,
    /// A part code (`S1`, `A2`, `T1`, `B2`, `S`, `Bar` ...) or free text.
    pub part: String,
    pub phone: String,
    pub email: String,
    pub street: String,
    pub postcode: String,
    pub city: String,
    /// As typed (ideally `YYYY-MM-DD`).
    pub birthday: String,
    /// Member since, as typed (a year or a date).
    pub since: String,
    pub status: Status,
    pub notes: String,
    /// The member who joined in ChoirBird (clearinghouse member id), if linked.
    pub member_id: String,
    /// Unix seconds of the last save.
    pub updated: u64,
}

// ---------------------------------------------------------------- parts

/// The voice words this understands, longest first within each voice.
const VOICES: &[(&str, &str)] = &[
    ("sopranos", "S"),
    ("soprano", "S"),
    ("sopran", "S"),
    ("sop", "S"),
    ("mezzosoprano", "Mz"),
    ("mezzo", "Mz"),
    ("mz", "Mz"),
    ("altos", "A"),
    ("alto", "A"),
    ("alt", "A"),
    ("tenors", "T"),
    ("tenore", "T"),
    ("tenor", "T"),
    ("ten", "T"),
    ("baritone", "Bar"),
    ("baryton", "Bar"),
    ("bariton", "Bar"),
    ("bar", "Bar"),
    ("basses", "B"),
    ("bass", "B"),
    ("basso", "B"),
    ("bas", "B"),
];

fn tokens(s: &str) -> Vec<String> {
    // Split on anything that is not a letter or digit, and between letters
    // and digits ("S1" -> "s", "1").
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut digit = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            let d = ch.is_ascii_digit();
            if !cur.is_empty() && d != digit {
                out.push(std::mem::take(&mut cur));
            }
            digit = d;
            cur.extend(ch.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn number_of(t: &str) -> Option<u8> {
    match t {
        "1" | "i" | "first" | "1st" | "första" | "forsta" => Some(1),
        "2" | "ii" | "second" | "2nd" | "andra" => Some(2),
        "3" | "iii" | "third" | "3rd" | "tredje" => Some(3),
        _ => None,
    }
}

/// A part as typed or imported, as a short code: "Sopran 1" -> `S1`,
/// "1:a alt" -> `A1`, "Tenor II" -> `T2`, "2nd bass" -> `B2`, "Alto" -> `A`,
/// "s2" -> `S2`. Anything it does not understand comes back trimmed, as typed.
pub fn normalize_part(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    let toks = tokens(s);
    // A whole voice word first ("1:a alt": the "a" is the ordinal).
    let mut voice = toks
        .iter()
        .find_map(|t| VOICES.iter().find(|(w, _)| w == t).map(|(_, c)| *c));
    if voice.is_none() {
        let single: Vec<&str> = toks
            .iter()
            .filter_map(|t| match t.as_str() {
                "s" => Some("S"),
                "a" => Some("A"),
                "t" => Some("T"),
                "b" => Some("B"),
                _ => None,
            })
            .collect();
        if single.len() == 1 {
            voice = Some(single[0]);
        }
    }
    let Some(v) = voice else {
        return s.to_string();
    };
    // Every token must be understood, or it is something else ("Alt-sax").
    let known = |t: &String| {
        VOICES.iter().any(|(w, _)| w == t)
            || number_of(t).is_some()
            || matches!(t.as_str(), "s" | "a" | "t" | "b" | "e" | "st" | "nd")
    };
    if !toks.iter().all(known) {
        return s.to_string();
    }
    match toks.iter().find_map(|t| number_of(t)) {
        Some(n) => format!("{v}{n}"),
        None => v.to_string(),
    }
}

/// Sort key of a part: sopranos, mezzos, altos, tenors, baritones, basses,
/// then anything else (alphabetically), then no part.
pub fn part_rank(part: &str) -> (u8, u8, String) {
    let p = part.trim();
    if p.is_empty() {
        return (9, 0, String::new());
    }
    let (letters, digits): (String, String) = p.chars().partition(|c| !c.is_ascii_digit());
    let num = digits.parse::<u8>().unwrap_or(0);
    let group = match letters.as_str() {
        "S" => 0,
        "Mz" => 1,
        "A" => 2,
        "T" => 3,
        "Bar" => 4,
        "B" => 5,
        _ => return (6, 0, p.to_lowercase()),
    };
    (group, num, String::new())
}

/// How many active people sing each part, in part order.
pub fn counts(people: &[Person]) -> Vec<(String, usize)> {
    let mut m: std::collections::BTreeMap<((u8, u8, String), String), usize> = Default::default();
    for p in people.iter().filter(|p| p.status == Status::Active) {
        *m.entry((part_rank(&p.part), p.part.trim().to_string()))
            .or_default() += 1;
    }
    m.into_iter().map(|((_, part), n)| (part, n)).collect()
}

fn sort(people: &mut [Person]) {
    people.sort_by(|a, b| {
        (part_rank(&a.part), a.name.to_lowercase(), &a.id).cmp(&(
            part_rank(&b.part),
            b.name.to_lowercase(),
            &b.id,
        ))
    });
}

// -------------------------------------------------------------- storage

fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn new_id() -> Result<String, String> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn file(lib: &Path, id: &str) -> PathBuf {
    lib.join(DIR).join(format!("{id}.json"))
}

/// Everyone in the register, in part order then by name.
pub fn list(lib: &Path) -> Vec<Person> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(lib.join(DIR)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            let Ok(bytes) = std::fs::read(e.path()) else {
                continue;
            };
            if let Ok(mut p) = serde_json::from_slice::<Person>(&bytes) {
                p.id = id.to_string();
                out.push(p);
            }
        }
    }
    sort(&mut out);
    out
}

fn clean(mut p: Person) -> Person {
    for f in [
        &mut p.choir,
        &mut p.name,
        &mut p.phone,
        &mut p.email,
        &mut p.street,
        &mut p.postcode,
        &mut p.city,
        &mut p.birthday,
        &mut p.since,
        &mut p.member_id,
    ] {
        *f = f.trim().to_string();
    }
    p.notes = p.notes.trim_end().to_string();
    p.part = normalize_part(&p.part);
    p
}

/// Save one person (new when `id` is empty). Returns what was stored.
pub fn save(lib: &Path, p: Person, now: u64) -> Result<Person, String> {
    let mut p = clean(p);
    if p.name.is_empty() {
        return Err("register: a name is needed".into());
    }
    if p.id.is_empty() {
        p.id = new_id()?;
    } else if !valid_id(&p.id) {
        return Err(format!("register: bad id {}", p.id));
    }
    p.updated = now;
    let dir = lib.join(DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("register: {e}"))?;
    let path = file(lib, &p.id);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| format!("register: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("register: {e}"))?;
    Ok(p)
}

/// Remove one person. Removing someone not there is not an error.
pub fn delete(lib: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err(format!("register: bad id {id}"));
    }
    match std::fs::remove_file(file(lib, id)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("register: {e}")),
    }
}

// ------------------------------------------------------------------ CSV

/// A text file's bytes as text: UTF-8 (with or without BOM), else Windows-1252,
/// which is what Excel's "CSV (semicolon separated)" writes on a Swedish
/// Windows or Mac (å, ä, ö are single bytes there).
pub fn decode_text(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => HIGH[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// Rows and cells of a CSV text. The separator is guessed from the first
/// line (semicolon as Excel writes it in Sweden, comma or tab); a leading
/// BOM is dropped; quoted cells may hold separators, quotes and newlines.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let count = |c: char| {
        let mut q = false;
        first
            .chars()
            .filter(|&x| {
                if x == '"' {
                    q = !q;
                }
                !q && x == c
            })
            .count()
    };
    let sep = [';', ',', '\t']
        .into_iter()
        .max_by_key(|&c| (count(c), c == ';'))
        .unwrap_or(';');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut q = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if q {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    q = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' {
            q = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    First,
    Last,
    Part,
    Phone,
    Email,
    Street,
    Postcode,
    City,
    Birthday,
    Since,
    Status,
    Notes,
}

fn column(header: &str) -> Option<Col> {
    let h: String = header
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    Some(match h.as_str() {
        "namn" | "name" | "fullname" | "fullständigtnamn" | "medlem" | "member" => Col::Name,
        "förnamn" | "fornamn" | "firstname" | "givenname" | "tilltalsnamn" => Col::First,
        "efternamn" | "lastname" | "surname" | "familyname" => Col::Last,
        "stämma" | "stamma" | "part" | "voice" | "voicepart" | "röst" | "rost" | "röstläge" => {
            Col::Part
        }
        "telefon" | "tel" | "telefonnummer" | "mobil" | "mobilnummer" | "mobiltelefon"
        | "phone" | "phonenumber" | "mobile" | "cell" | "cellphone" => Col::Phone,
        "epost" | "epostadress" | "email" | "emailaddress" | "emailadress" | "mail"
        | "mailadress" => Col::Email,
        "adress" | "gatuadress" | "address" | "street" | "streetaddress" | "utdelningsadress" => {
            Col::Street
        }
        "postnummer" | "postnr" | "zip" | "zipcode" | "postcode" | "postalcode" => Col::Postcode,
        "ort" | "postort" | "stad" | "city" | "town" => Col::City,
        "födelsedag" | "fodelsedag" | "födelsedatum" | "fodelsedatum" | "född" | "birthday"
        | "dateofbirth" | "born" => Col::Birthday,
        "medlemsedan" | "medlemsen" | "membersince" | "joined" | "startår" | "start" => Col::Since,
        "status" => Col::Status,
        "anteckning" | "anteckningar" | "kommentar" | "kommentarer" | "övrigt" | "notes"
        | "note" | "comment" | "comments" => Col::Notes,
        _ => return None,
    })
}

fn status_of(s: &str) -> Status {
    let s = s.trim().to_lowercase();
    if [
        "vilande",
        "tjänstledig",
        "ledig",
        "paus",
        "leave",
        "on leave",
        "paused",
    ]
    .iter()
    .any(|w| s.starts_with(w))
    {
        Status::Leave
    } else if [
        "slutat",
        "avslutad",
        "före detta",
        "f.d.",
        "former",
        "left",
        "inactive",
        "inaktiv",
    ]
    .iter()
    .any(|w| s.starts_with(w))
    {
        Status::Former
    } else {
        Status::Active
    }
}

fn digits(phone: &str) -> String {
    let d: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
    match d.strip_prefix("46") {
        Some(rest) if phone.trim_start().starts_with('+') || d.len() > 10 => format!("0{rest}"),
        _ => d,
    }
}

/// Whether `a` and `b` are the same person in the same choir: same name and
/// the same email or phone (or neither has either).
pub fn same_person(a: &Person, b: &Person) -> bool {
    if a.choir != b.choir || a.name.trim().to_lowercase() != b.name.trim().to_lowercase() {
        return false;
    }
    let (ea, eb) = (a.email.trim().to_lowercase(), b.email.trim().to_lowercase());
    let (pa, pb) = (digits(&a.phone), digits(&b.phone));
    if !ea.is_empty() && ea == eb || !pa.is_empty() && pa == pb {
        return true;
    }
    ea.is_empty() && eb.is_empty() && pa.is_empty() && pb.is_empty()
}

/// What [`import_csv`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Import {
    /// New people to save (no id yet).
    pub people: Vec<Person>,
    /// Rows already in the register (or twice in the file).
    pub duplicates: usize,
    /// Rows without a name.
    pub nameless: usize,
    /// Column headings it did not understand (their cells go nowhere).
    pub unknown: Vec<String>,
}

/// Read a CSV (from Excel or another register) for choir `choir`. The first
/// row names the columns, in Swedish or English. People already in
/// `existing` are left out.
pub fn import_csv(text: &str, choir: &str, existing: &[Person]) -> Result<Import, String> {
    import_rows(&parse_csv(text), choir, existing)
}

/// [`import_csv`] for rows already read (a CSV or the first sheet of an
/// Excel workbook, see [`crate::xlsx`]).
pub fn import_rows(
    rows: &[Vec<String>],
    choir: &str,
    existing: &[Person],
) -> Result<Import, String> {
    let rows: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .collect();
    let Some((head, body)) = rows.split_first() else {
        return Err("register: the file is empty".into());
    };
    let cols: Vec<Option<Col>> = head.iter().map(|h| column(h)).collect();
    if !cols
        .iter()
        .any(|c| matches!(c, Some(Col::Name | Col::First | Col::Last)))
    {
        return Err("register: no name column".into());
    }
    let mut out = Import {
        unknown: head
            .iter()
            .zip(&cols)
            .filter(|(h, c)| c.is_none() && !h.trim().is_empty())
            .map(|(h, _)| h.trim().to_string())
            .collect(),
        ..Default::default()
    };
    for r in body.iter() {
        let mut p = Person {
            choir: choir.to_string(),
            ..Default::default()
        };
        let (mut first, mut last) = (String::new(), String::new());
        for (cell, col) in r.iter().zip(&cols) {
            let v = cell.trim().to_string();
            match col {
                Some(Col::Name) => p.name = v,
                Some(Col::First) => first = v,
                Some(Col::Last) => last = v,
                Some(Col::Part) => p.part = v,
                Some(Col::Phone) => p.phone = v,
                Some(Col::Email) => p.email = v,
                Some(Col::Street) => p.street = v,
                Some(Col::Postcode) => p.postcode = v,
                Some(Col::City) => p.city = v,
                Some(Col::Birthday) => p.birthday = v,
                Some(Col::Since) => p.since = v,
                Some(Col::Status) => p.status = status_of(&v),
                Some(Col::Notes) => p.notes = cell.trim().to_string(),
                None => {}
            }
        }
        if p.name.is_empty() {
            p.name = format!("{first} {last}").trim().to_string();
        }
        let p = clean(p);
        if p.name == EXAMPLE_SV || p.name == EXAMPLE_EN {
            continue;
        }
        if p.name.is_empty() {
            out.nameless += 1;
        } else if existing
            .iter()
            .chain(&out.people)
            .any(|e| same_person(e, &p))
        {
            out.duplicates += 1;
        } else {
            out.people.push(p);
        }
    }
    Ok(out)
}

fn csv_cell(s: &str) -> String {
    if s.contains([';', ',', '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The column headings of an export and of the import template, in `lang`
/// ("sv" or English). [`import_rows`] understands them all.
pub fn headings(lang: &str) -> [&'static str; 11] {
    if lang == "sv" {
        [
            "Namn",
            "Stämma",
            "Telefon",
            "E-post",
            "Adress",
            "Postnummer",
            "Ort",
            "Födelsedag",
            "Medlem sedan",
            "Status",
            "Anteckningar",
        ]
    } else {
        [
            "Name",
            "Part",
            "Phone",
            "Email",
            "Address",
            "Postcode",
            "City",
            "Birthday",
            "Member since",
            "Status",
            "Notes",
        ]
    }
}

/// The register as rows (headings first), sorted by part and name.
pub fn export_rows(people: &[Person], lang: &str) -> Vec<Vec<String>> {
    let sv = lang == "sv";
    let status = |s: Status| match (s, sv) {
        (Status::Active, true) => "Aktiv",
        (Status::Leave, true) => "Vilande",
        (Status::Former, true) => "Slutat",
        (Status::Active, false) => "Active",
        (Status::Leave, false) => "On leave",
        (Status::Former, false) => "Former",
    };
    let mut rows = vec![headings(lang).map(String::from).to_vec()];
    let mut people = people.to_vec();
    sort(&mut people);
    for p in &people {
        rows.push(
            [
                p.name.as_str(),
                &p.part,
                &p.phone,
                &p.email,
                &p.street,
                &p.postcode,
                &p.city,
                &p.birthday,
                &p.since,
                status(p.status),
                &p.notes,
            ]
            .map(String::from)
            .to_vec(),
        );
    }
    rows
}

/// Rows as a CSV that Excel opens directly (BOM, semicolons, CRLF).
pub fn rows_csv(rows: &[Vec<String>]) -> String {
    let mut out = String::from("\u{feff}");
    for r in rows {
        out.push_str(&r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    out
}

/// The register as a CSV that Excel opens directly (BOM, semicolons, CRLF),
/// with headings in `lang` ("sv" or English).
pub fn export_csv(people: &[Person], lang: &str) -> String {
    rows_csv(&export_rows(people, lang))
}

/// The import template: the headings, one made-up example row to show the
/// form (its name says to delete it, and [`import_rows`] skips it), and on
/// a second sheet how to fill it in.
pub fn template(lang: &str) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let sv = lang == "sv";
    let example: [&str; 11] = if sv {
        [
            EXAMPLE_SV,
            "S1",
            "070-123 45 67",
            "anna@example.com",
            "Storgatan 1",
            "123 45",
            "Staden",
            "1980-05-01",
            "2015",
            "Aktiv",
            "",
        ]
    } else {
        [
            EXAMPLE_EN,
            "S1",
            "070-123 45 67",
            "anna@example.com",
            "1 High Street",
            "123 45",
            "Town",
            "1980-05-01",
            "2015",
            "Active",
            "",
        ]
    };
    let sheet = vec![
        headings(lang).map(String::from).to_vec(),
        example.map(String::from).to_vec(),
    ];
    let help: &[(&str, &str)] = if sv {
        &[
            ("Kolumn", "Så fyller du i"),
            ("Namn", "Förnamn och efternamn. Det enda som måste finnas. Du kan också ha två kolumner, Förnamn och Efternamn."),
            ("Stämma", "S1, S2, A1, A2, T1, T2, B1, B2 (eller S, A, T, B, Bar). \"Sopran 1\", \"1:a alt\" och \"Tenor II\" går också bra."),
            ("Telefon", "Som du vill skriva det, till exempel 070-123 45 67."),
            ("E-post", "Används när du mejlar en stämma eller hela kören (i Hemlig kopia)."),
            ("Adress, Postnummer, Ort", "Frivilligt."),
            ("Födelsedag", "ÅÅÅÅ-MM-DD, till exempel 1980-05-01."),
            ("Medlem sedan", "Ett år eller ett datum."),
            ("Status", "Aktiv, Vilande eller Slutat. Tomt betyder Aktiv."),
            ("Anteckningar", "Vad som helst."),
            ("", ""),
            ("Exempelraden", "Ta bort raden med exemplet, eller låt den vara: den läses inte in."),
            ("Spara", "Spara som Excel-arbetsbok (.xlsx) eller CSV. Öppna sedan Medlemsregistret i ConductorBird och välj Importera."),
            ("Integritet", "Registret finns bara på dina datorer och i din privata biblioteksmapp. Det skickas aldrig till servern eller till körmedlemmarna."),
        ]
    } else {
        &[
            ("Column", "How to fill it in"),
            ("Name", "First and last name. The only thing that must be there. You can also have two columns, First name and Last name."),
            ("Part", "S1, S2, A1, A2, T1, T2, B1, B2 (or S, A, T, B, Bar). \"Soprano 1\", \"1st alto\" and \"Tenor II\" work too."),
            ("Phone", "As you like to write it, for example 070-123 45 67."),
            ("Email", "Used when you email a part or the whole choir (in Bcc)."),
            ("Address, Postcode, City", "Optional."),
            ("Birthday", "YYYY-MM-DD, for example 1980-05-01."),
            ("Member since", "A year or a date."),
            ("Status", "Active, On leave or Former. Empty means Active."),
            ("Notes", "Anything."),
            ("", ""),
            ("The example row", "Delete the example row, or leave it: it is not imported."),
            ("Saving", "Save as an Excel workbook (.xlsx) or as CSV. Then open the Member Register in ConductorBird and choose Import."),
            ("Privacy", "The register is only on your computers and in your private library folder. It is never sent to the server or to the choir members."),
        ]
    };
    let help = help
        .iter()
        .map(|(a, b)| vec![a.to_string(), b.to_string()])
        .collect();
    (sheet, help)
}

/// The template's example person; [`import_rows`] leaves this row out.
pub const EXAMPLE_SV: &str = "Anna Exempel (ta bort raden)";
pub const EXAMPLE_EN: &str = "Anna Example (delete this row)";

/// People who joined in ChoirBird (the choir's roster) for the register of
/// choir `choir`: those not already in it as new people (name, part, the
/// member link), and those already in it by name but not yet linked as
/// links. Removed members are left out.
pub fn from_app(
    members: &[crate::client::MemberInfo],
    choir: &str,
    existing: &[Person],
) -> (Vec<Person>, Vec<Person>) {
    let (mut added, mut linked): (Vec<Person>, Vec<Person>) = (Vec::new(), Vec::new());
    for m in members
        .iter()
        .filter(|m| !m.revoked && !m.name.trim().is_empty())
    {
        let here = |p: &&Person| p.choir == choir;
        if existing
            .iter()
            .chain(&linked)
            .filter(here)
            .any(|p| p.member_id == m.member_id)
        {
            continue;
        }
        let name = m.name.trim().to_lowercase();
        if let Some(p) = existing
            .iter()
            .filter(here)
            .find(|p| p.member_id.is_empty() && p.name.trim().to_lowercase() == name)
        {
            let mut p = p.clone();
            p.member_id = m.member_id.clone();
            if p.part.is_empty() {
                p.part = normalize_part(&m.part);
            }
            linked.push(p);
        } else if !added.iter().any(|p| p.member_id == m.member_id) {
            added.push(Person {
                choir: choir.to_string(),
                name: m.name.trim().to_string(),
                part: normalize_part(&m.part),
                member_id: m.member_id.clone(),
                ..Default::default()
            });
        }
    }
    (added, linked)
}

/// `mailto:` for the people given (Bcc, so they do not see each other's
/// addresses). Empty when nobody has an email address.
pub fn mailto_bcc(people: &[Person]) -> String {
    let mut seen = std::collections::BTreeSet::new();
    let to: Vec<String> = people
        .iter()
        .map(|p| p.email.trim().to_string())
        .filter(|e| e.contains('@') && seen.insert(e.to_lowercase()))
        .collect();
    if to.is_empty() {
        return String::new();
    }
    format!("mailto:?bcc={}", crate::client::uri_encode(&to.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("cond23-{}", new_id().unwrap()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn person(name: &str, part: &str) -> Person {
        Person {
            name: name.into(),
            part: part.into(),
            choir: "c1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn cond_23_part_names_become_codes() {
        for (typed, code) in [
            ("S1", "S1"),
            ("s2", "S2"),
            ("Sopran 1", "S1"),
            ("1:a sopran", "S1"),
            ("1:a alt", "A1"),
            ("Alt 2", "A2"),
            ("Alto", "A"),
            ("A2", "A2"),
            ("Tenor II", "T2"),
            ("tenor 1", "T1"),
            ("2nd bass", "B2"),
            ("Bas 2", "B2"),
            ("B1", "B1"),
            ("Andra bas", "B2"),
            ("Baryton", "Bar"),
            ("Mezzo", "Mz"),
            ("T", "T"),
            ("", ""),
            ("  Piano ", "Piano"),
            ("Alt-sax", "Alt-sax"),
        ] {
            assert_eq!(normalize_part(typed), code, "{typed}");
        }
    }

    #[test]
    fn cond_23_parts_sort_soprano_alto_tenor_bass_then_others() {
        let mut ps: Vec<Person> = ["B2", "", "T1", "Piano", "A1", "S2", "B1", "S1", "Bar", "A"]
            .iter()
            .enumerate()
            .map(|(i, p)| person(&format!("n{i}"), p))
            .collect();
        sort(&mut ps);
        let order: Vec<&str> = ps.iter().map(|p| p.part.as_str()).collect();
        assert_eq!(
            order,
            ["S1", "S2", "A", "A1", "T1", "Bar", "B1", "B2", "Piano", ""]
        );
    }

    #[test]
    fn cond_23_counts_only_active_people_per_part() {
        let mut gone = person("x", "S1");
        gone.status = Status::Former;
        let ps = vec![
            person("a", "S1"),
            person("b", "S1"),
            person("c", "A2"),
            gone,
        ];
        assert_eq!(counts(&ps), vec![("S1".into(), 2), ("A2".into(), 1)]);
    }

    #[test]
    fn cond_23_save_list_edit_delete_one_file_per_person() {
        let lib = tmp();
        let a = save(&lib, person(" Anna Ek ", "Sopran 1"), 10).unwrap();
        assert_eq!(a.name, "Anna Ek");
        assert_eq!(a.part, "S1");
        assert!(valid_id(&a.id));
        assert!(lib.join(DIR).join(format!("{}.json", a.id)).is_file());
        let b = save(&lib, person("Bo Ström", "B2"), 11).unwrap();
        assert_eq!(
            list(&lib).iter().map(|p| &p.name).collect::<Vec<_>>(),
            ["Anna Ek", "Bo Ström"]
        );
        // Edit keeps the id and the file.
        let mut a2 = a.clone();
        a2.phone = "070-123 45 67".into();
        let a2 = save(&lib, a2, 12).unwrap();
        assert_eq!(a2.id, a.id);
        assert_eq!(a2.updated, 12);
        assert_eq!(std::fs::read_dir(lib.join(DIR)).unwrap().count(), 2);
        delete(&lib, &b.id).unwrap();
        delete(&lib, &b.id).unwrap();
        assert_eq!(list(&lib), vec![a2]);
        assert!(save(&lib, person("  ", "S1"), 1).is_err());
        let mut bad = person("x", "S1");
        bad.id = "../../etc".into();
        assert!(save(&lib, bad, 1).is_err());
        assert!(delete(&lib, "../x").is_err());
        std::fs::remove_dir_all(lib).unwrap();
    }

    #[test]
    fn cond_23_a_swedish_excel_csv_imports_and_skips_duplicates() {
        // As Excel saves "CSV UTF-8" in Sweden: BOM, semicolons, CRLF,
        // first and last name apart, a quoted cell with a semicolon.
        let csv = "\u{feff}Förnamn;Efternamn;Stämma;Mobil;E-post;Gatuadress;Postnr;Ort;Medlem sedan;Status;Kommentar;Skostorlek\r\n\
                   Anna;Ek;1:a sopran;070-111 22 33;anna@example.se;Storgatan 1;123 45;Lund;2019;Aktiv;\"Allergi; nötter\";38\r\n\
                   Bo;Ström;Bas 2;+46 70 222 33 44;;\"Lilla vägen 2\";;Malmö;;Vilande;;44\r\n\
                   ;;Alt;;;;;;;;;\r\n\
                   Anna;Ek;S1;;ANNA@example.se;;;;;;;\r\n\
                   Cecilia;Ås;alt 2;;;;;;;slutat;;\r\n";
        let existing = vec![Person {
            phone: "0702223344".into(),
            ..person("Bo Ström", "B2")
        }];
        let r = import_csv(csv, "c1", &existing).unwrap();
        assert_eq!(r.nameless, 1);
        assert_eq!(
            r.duplicates, 2,
            "Bo is in the register, Anna twice in the file"
        );
        assert_eq!(r.unknown, vec!["Skostorlek".to_string()]);
        let names: Vec<&str> = r.people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Anna Ek", "Cecilia Ås"]);
        let a = &r.people[0];
        assert_eq!(
            (a.part.as_str(), a.phone.as_str(), a.city.as_str()),
            ("S1", "070-111 22 33", "Lund")
        );
        assert_eq!(
            (a.postcode.as_str(), a.since.as_str(), a.notes.as_str()),
            ("123 45", "2019", "Allergi; nötter")
        );
        assert_eq!(a.choir, "c1");
        assert_eq!(r.people[1].status, Status::Former);
        assert_eq!(r.people[1].part, "A2");
        // A comma file with English headings works too.
        let en = "Name,Part,Email\n\"Ek, Anna\",Alto,a@x.se\n";
        let r = import_csv(en, "c1", &[]).unwrap();
        assert_eq!(
            (r.people[0].name.as_str(), r.people[0].part.as_str()),
            ("Ek, Anna", "A")
        );
        assert!(import_csv("Skostorlek;Färg\n38;röd\n", "c1", &[]).is_err());
        assert!(import_csv("", "c1", &[]).is_err());
    }

    #[test]
    fn cond_23_an_excel_file_in_windows_1252_reads_as_swedish() {
        // "Namn;Ort\nJörgen Ås;Växjö – C" as Excel writes it without UTF-8.
        let bytes = b"Namn;Ort\nJ\xf6rgen \xc5s;V\xe4xj\xf6 \x96 C\n";
        assert_eq!(decode_text(bytes), "Namn;Ort\nJörgen Ås;Växjö – C\n");
        assert_eq!(decode_text("åäö".as_bytes()), "åäö");
        let r = import_csv(&decode_text(bytes), "c1", &[]).unwrap();
        assert_eq!(r.people[0].city, "Växjö – C");
    }

    #[test]
    fn cond_23_export_reads_back_the_same() {
        let mut a = person("Anna Ek", "S1");
        a.phone = "070-111 22 33".into();
        a.email = "anna@example.se".into();
        a.street = "Storgatan 1".into();
        a.notes = "Allergi; \"nötter\"\nandra raden".into();
        a.status = Status::Leave;
        let b = person("Bo Ström", "B2");
        for lang in ["sv", "en"] {
            let csv = export_csv(&[b.clone(), a.clone()], lang);
            assert!(csv.starts_with('\u{feff}'));
            assert!(csv.contains("\r\n"));
            let back = import_csv(&csv, "c1", &[]).unwrap();
            assert_eq!(
                back.people,
                vec![clean(a.clone()), clean(b.clone())],
                "{lang}"
            );
            assert!(back.unknown.is_empty(), "{lang}: {:?}", back.unknown);
        }
        assert!(export_csv(&[a], "sv").starts_with("\u{feff}Namn;Stämma;"));
    }

    #[test]
    fn cond_23_mail_to_a_part_puts_everyone_in_bcc_once() {
        let mut a = person("a", "A1");
        a.email = "a@x.se".into();
        let mut b = person("b", "A1");
        b.email = "A@x.se".into();
        let mut c = person("c", "A2");
        c.email = "c+kör@x.se".into();
        let m = mailto_bcc(&[a, b, c, person("d", "A2")]);
        assert!(m.starts_with("mailto:?bcc="), "{m}");
        assert!(m.contains("a%40x.se"));
        assert!(!m.contains("A%40x.se"));
        assert!(m.contains("c%2Bk%C3%B6r%40x.se"), "{m}");
        assert_eq!(mailto_bcc(&[person("x", "S")]), "");
    }

    #[test]
    fn cond_23_the_template_imports_nothing_until_filled_in() {
        for lang in ["sv", "en"] {
            let (sheet, help) = template(lang);
            assert_eq!(sheet[0], headings(lang).map(String::from).to_vec());
            assert!(help.len() > 5);
            // Untouched: only the example row, which is left out.
            let got = import_rows(&sheet, "c1", &[]).unwrap();
            assert!(got.people.is_empty() && got.unknown.is_empty(), "{got:?}");
            // As an xlsx and as a CSV, with one person typed in.
            let mut filled = sheet.clone();
            filled.push(
                ["Bo Ström", "Bas 2", "070-1", "", "", "", "", "", "", "", ""]
                    .map(String::from)
                    .to_vec(),
            );
            let x = crate::xlsx::write(&[crate::xlsx::Sheet {
                name: "M",
                rows: &filled,
                widths: &[],
            }]);
            let from_x =
                import_rows(&crate::xlsx::read_first_sheet(&x).unwrap(), "c1", &[]).unwrap();
            let from_csv = import_csv(&rows_csv(&filled), "c1", &[]).unwrap();
            assert_eq!(from_x.people, from_csv.people);
            assert_eq!(from_x.people.len(), 1);
            assert_eq!(from_x.people[0].part, "B2");
        }
    }

    #[test]
    fn cond_23_people_who_joined_in_the_app_are_added_once_and_linked_by_name() {
        let m = |id: &str, name: &str, part: &str, revoked: bool| crate::client::MemberInfo {
            member_id: id.into(),
            name: name.into(),
            part: part.into(),
            device_name: String::new(),
            joined: String::new(),
            revoked,
            via: None,
        };
        let roster = [
            m("m1", "Anna Ek", "Sopran 1", false),
            m("m2", "Bo Ström", "B2", false),
            m("m3", "Gone", "T1", true),
            m("m1", "Anna Ek", "S1", false),
        ];
        // Bo is already in the register (typed in) but not linked.
        let mut bo = person("bo ström", "");
        bo.id = "0000000000000001".into();
        let other_choir = Person {
            choir: "c2".into(),
            ..person("Anna Ek", "S1")
        };
        let (added, linked) = from_app(&roster, "c1", &[bo.clone(), other_choir]);
        assert_eq!(added.len(), 1);
        assert_eq!(
            (added[0].name.as_str(), added[0].part.as_str()),
            ("Anna Ek", "S1")
        );
        assert_eq!(added[0].member_id, "m1");
        assert_eq!(added[0].choir, "c1");
        assert_eq!(linked.len(), 1);
        assert_eq!(
            (
                linked[0].id.as_str(),
                linked[0].member_id.as_str(),
                linked[0].part.as_str()
            ),
            ("0000000000000001", "m2", "B2")
        );
        // Again, after saving: nothing more.
        let mut all = vec![added[0].clone(), linked[0].clone()];
        all[0].id = "0000000000000002".into();
        assert_eq!(from_app(&roster, "c1", &all), (vec![], vec![]));
    }

    #[test]
    fn cond_23_the_register_is_not_a_score() {
        // The library lists only top-level score files, so Members/ is not
        // a score in ChoirBird or ConductorBird.
        let lib = tmp();
        save(&lib, person("Anna Ek", "S1"), 1).unwrap();
        assert!(cantor_library::import::list_library(&[&lib]).is_empty());
        std::fs::remove_dir_all(lib).unwrap();
    }
}
