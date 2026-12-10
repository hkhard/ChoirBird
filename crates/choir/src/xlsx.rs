//! COND-23: just enough of Excel's `.xlsx` format for the member register:
//! write a workbook of text sheets (the import template, an export) and
//! read the first sheet of one back as rows of text.
//!
//! Everything is written as text with the "@" (text) format on the columns,
//! so a phone number keeps its leading zero and a date stays as typed.
//! Reading understands shared strings, inline strings, numbers and dates
//! (a date cell becomes `YYYY-MM-DD`).

use std::io::{Cursor, Read, Write};

use quick_xml::events::Event;
use quick_xml::Reader;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// The biggest workbook we read (zipped and per part, unzipped).
const MAX: u64 = 20 << 20;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML 1.0 has no other control characters.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// "A", "B", ... "Z", "AA" ... for column `i` (0-based).
fn col_name(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// Column index (0-based) of a cell reference like "C7".
fn col_of(r: &str) -> Option<usize> {
    let mut n = 0usize;
    let mut any = false;
    for b in r.bytes().take_while(u8::is_ascii_alphabetic) {
        n = n * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
        any = true;
    }
    any.then(|| n - 1)
}

/// One sheet: its tab name, rows of text, and the width of each column in
/// characters.
pub struct Sheet<'a> {
    pub name: &'a str,
    pub rows: &'a [Vec<String>],
    pub widths: &'a [f32],
}

fn sheet_xml(s: &Sheet) -> String {
    let mut x = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{MAIN}"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/>"#
    );
    let ncols = s.rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    x.push_str("<cols>");
    for i in 0..ncols {
        let w = s.widths.get(i).copied().unwrap_or(14.0);
        x.push_str(&format!(
            r#"<col min="{n}" max="{n}" width="{w}" customWidth="1" style="2"/>"#,
            n = i + 1
        ));
    }
    x.push_str("</cols><sheetData>");
    for (ri, row) in s.rows.iter().enumerate() {
        x.push_str(&format!(r#"<row r="{}">"#, ri + 1));
        for (ci, cell) in row.iter().enumerate() {
            // The heading row bold; every cell text (style 2: "@").
            let style = if ri == 0 { 1 } else { 2 };
            x.push_str(&format!(
                r#"<c r="{}{}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                col_name(ci),
                ri + 1,
                esc(cell)
            ));
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    x
}

/// A workbook with these sheets, as the bytes of an `.xlsx` file.
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    let n = sheets.len();
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    let mut book = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{MAIN}" xmlns:r="{REL}"><sheets>"#
    );
    let mut rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL}">"#
    );
    for (i, s) in sheets.iter().enumerate() {
        let k = i + 1;
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{k}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        // Tab names: at most 31 characters, none of []:*?/\
        let name: String = s
            .name
            .chars()
            .filter(|c| !"[]:*?/\\".contains(*c))
            .take(31)
            .collect();
        book.push_str(&format!(
            r#"<sheet name="{}" sheetId="{k}" r:id="rId{k}"/>"#,
            esc(&name)
        ));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{k}" Type="{REL}/worksheet" Target="worksheets/sheet{k}.xml"/>"#
        ));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    rels.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="{REL}/styles" Target="styles.xml"/></Relationships>"#,
        n + 1
    ));
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    // Styles: 0 normal, 1 bold heading (text), 2 text ("@", number format 49).
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="{MAIN}"><fonts count="2"><font><sz val="12"/><name val="Calibri"/></font><font><b/><sz val="12"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="49" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1" applyNumberFormat="1"/><xf numFmtId="49" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#
    );
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, body: &str| {
        zw.start_file(name, opts).expect("zip");
        zw.write_all(body.as_bytes()).expect("zip");
    };
    put("[Content_Types].xml", &types);
    put("_rels/.rels", &root);
    put("xl/workbook.xml", &book);
    put("xl/_rels/workbook.xml.rels", &rels);
    put("xl/styles.xml", &styles);
    for (i, s) in sheets.iter().enumerate() {
        put(&format!("xl/worksheets/sheet{}.xml", i + 1), &sheet_xml(s));
    }
    zw.finish().expect("zip").into_inner()
}

/// Whether these bytes look like an `.xlsx` (a zip) rather than a CSV.
pub fn is_xlsx(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

fn part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.take(MAX).read_to_string(&mut s).ok()?;
    Some(s)
}

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key || a.key.local_name().as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// The local name of an element (without its namespace prefix).
fn local(e: &[u8]) -> &[u8] {
    match e.iter().position(|&b| b == b':') {
        Some(i) => &e[i + 1..],
        None => e,
    }
}

/// Every `<t>` text in each `<si>` (shared strings), rich runs joined.
fn shared_strings(xml: &str) -> Vec<String> {
    let mut r = Reader::from_str(xml);
    let mut out = Vec::new();
    let (mut cur, mut in_t, mut in_si) = (String::new(), false, false);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match local(e.name().as_ref()) {
                b"si" => {
                    in_si = true;
                    cur.clear();
                }
                b"t" => in_t = true,
                // Phonetic hints are not part of the text.
                b"rPh" => in_t = false,
                _ => {}
            },
            Ok(Event::Empty(e)) if local(e.name().as_ref()) == b"si" => out.push(String::new()),
            Ok(Event::Text(t)) if in_t && in_si => {
                cur.push_str(&t.unescape().map(|c| c.into_owned()).unwrap_or_default())
            }
            Ok(Event::End(e)) => match local(e.name().as_ref()) {
                b"t" => in_t = false,
                b"si" => {
                    in_si = false;
                    out.push(std::mem::take(&mut cur));
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// The style indexes (`s` on a cell) that show a date.
fn date_styles(xml: &str) -> Vec<bool> {
    let mut r = Reader::from_str(xml);
    let mut custom: Vec<(u32, bool)> = Vec::new();
    let mut out = Vec::new();
    let mut in_xfs = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match local(e.name().as_ref()) {
                b"numFmt" => {
                    let id = attr(&e, b"numFmtId").and_then(|v| v.parse().ok());
                    let code = attr(&e, b"formatCode").unwrap_or_default().to_lowercase();
                    // Leave out quoted text and [colours] before looking.
                    let mut bare = String::new();
                    let (mut q, mut b) = (false, false);
                    for c in code.chars() {
                        match c {
                            '"' => q = !q,
                            '[' => b = true,
                            ']' => b = false,
                            c if !q && !b => bare.push(c),
                            _ => {}
                        }
                    }
                    if let Some(id) = id {
                        custom.push((id, bare.contains('y') || bare.contains('d')));
                    }
                }
                b"cellXfs" => in_xfs = true,
                b"xf" if in_xfs => {
                    let id: u32 = attr(&e, b"numFmtId")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    let date = (14..=22).contains(&id)
                        || (45..=47).contains(&id)
                        || custom.iter().any(|&(c, d)| c == id && d);
                    out.push(date);
                }
                _ => {}
            },
            Ok(Event::End(e)) if local(e.name().as_ref()) == b"cellXfs" => in_xfs = false,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// Excel's day number (1900 system) as `YYYY-MM-DD`.
fn date_of(serial: f64) -> Option<String> {
    if !(1.0..2_958_466.0).contains(&serial) {
        return None;
    }
    // Days since 1970-01-01; Excel's day 25569 is 1970-01-01 (counting its
    // made-up 1900-02-29, which is why day 0 is 1899-12-30).
    let days = serial.floor() as i64 - 25_569;
    // Civil date from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// A number as Excel shows it in a general cell: no ".0", no exponent for
/// whole numbers like phone numbers.
fn number(v: &str) -> String {
    match v.parse::<f64>() {
        Ok(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", n as i64),
        Ok(n) => format!("{n}"),
        Err(_) => v.to_string(),
    }
}

/// The first sheet of an `.xlsx` workbook as rows of text (empty cells as
/// "", trailing empty rows left out).
pub fn read_first_sheet(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    if bytes.len() as u64 > MAX {
        return Err("register: the file is too big".into());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| "register: not an Excel workbook".to_string())?;
    let book = part(&mut zip, "xl/workbook.xml")
        .ok_or_else(|| "register: not an Excel workbook".to_string())?;
    // The first <sheet>'s relationship id, then its file.
    let mut first = None;
    let mut r = Reader::from_str(&book);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if local(e.name().as_ref()) == b"sheet" => {
                first = attr(&e, b"id");
                break;
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    let mut target = "worksheets/sheet1.xml".to_string();
    if let (Some(id), Some(rels)) = (first, part(&mut zip, "xl/_rels/workbook.xml.rels")) {
        let mut r = Reader::from_str(&rels);
        loop {
            match r.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e))
                    if local(e.name().as_ref()) == b"Relationship"
                        && attr(&e, b"Id").as_deref() == Some(&id) =>
                {
                    if let Some(t) = attr(&e, b"Target") {
                        target = t;
                    }
                    break;
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    let path = match target.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => format!("xl/{target}"),
    };
    let sheet =
        part(&mut zip, &path).ok_or_else(|| "register: the workbook has no sheet".to_string())?;
    let strings = part(&mut zip, "xl/sharedStrings.xml")
        .map(|s| shared_strings(&s))
        .unwrap_or_default();
    let dates = part(&mut zip, "xl/styles.xml")
        .map(|s| date_styles(&s))
        .unwrap_or_default();

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let (mut col, mut kind, mut style) = (0usize, String::new(), 0usize);
    let (mut val, mut in_v, mut in_t) = (String::new(), false, false);
    let mut r = Reader::from_str(&sheet);
    let finish = |row: &mut Vec<String>, col: usize, kind: &str, style: usize, val: &str| {
        let v = match kind {
            "s" => val
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| strings.get(i).cloned())
                .unwrap_or_default(),
            "inlineStr" | "str" | "e" => val.to_string(),
            "b" => if val.trim() == "1" { "TRUE" } else { "FALSE" }.to_string(),
            _ if val.is_empty() => String::new(),
            _ if dates.get(style).copied().unwrap_or(false) => val
                .parse::<f64>()
                .ok()
                .and_then(date_of)
                .unwrap_or_else(|| number(val)),
            _ => number(val),
        };
        if col < 16_384 {
            if row.len() <= col {
                row.resize(col + 1, String::new());
            }
            row[col] = v;
        }
    };
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match local(e.name().as_ref()) {
                b"row" => {
                    row = Vec::new();
                    if let Some(n) = attr(&e, b"r").and_then(|v| v.parse::<usize>().ok()) {
                        // Leave room for rows Excel left out (empty ones).
                        while rows.len() + 1 < n && rows.len() < 1_000_000 {
                            rows.push(Vec::new());
                        }
                    }
                }
                b"c" => {
                    col = attr(&e, b"r").and_then(|v| col_of(&v)).unwrap_or(row.len());
                    kind = attr(&e, b"t").unwrap_or_default();
                    style = attr(&e, b"s").and_then(|v| v.parse().ok()).unwrap_or(0);
                    val.clear();
                }
                b"v" => in_v = true,
                b"t" => in_t = true,
                b"rPh" => in_t = false,
                _ => {}
            },
            Ok(Event::Empty(e)) if local(e.name().as_ref()) == b"row" => rows.push(Vec::new()),
            Ok(Event::Text(t)) if in_v || in_t => {
                val.push_str(&t.unescape().map(|c| c.into_owned()).unwrap_or_default())
            }
            Ok(Event::End(e)) => match local(e.name().as_ref()) {
                b"v" => in_v = false,
                b"t" => in_t = false,
                b"c" => finish(&mut row, col, &kind, style, &val),
                b"row" => rows.push(std::mem::take(&mut row)),
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("register: the workbook is damaged ({e})")),
            _ => {}
        }
    }
    while rows
        .last()
        .is_some_and(|r| r.iter().all(|c| c.trim().is_empty()))
    {
        rows.pop();
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(v: &[&[&str]]) -> Vec<Vec<String>> {
        v.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    #[test]
    fn cond_23_an_xlsx_written_reads_back_the_same_text() {
        let data = rows(&[
            &["Namn", "Stämma", "Telefon"],
            &["Åsa Öberg & co <x>", "S1", "070-111 22 33"],
            &["", "", "0701112233"],
        ]);
        let bytes = write(&[Sheet {
            name: "Medlemmar",
            rows: &data,
            widths: &[24.0],
        }]);
        assert!(is_xlsx(&bytes));
        assert_eq!(read_first_sheet(&bytes).unwrap(), data);
        // The same input gives the same bytes (no clock inside).
        assert_eq!(
            bytes,
            write(&[Sheet {
                name: "Medlemmar",
                rows: &data,
                widths: &[24.0]
            }])
        );
    }

    #[test]
    fn cond_23_excel_shared_strings_numbers_and_dates_read_as_text() {
        // What Excel itself saves: shared strings, a number for a phone
        // typed without a leading zero, a date cell and a gap.
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="D1" t="s"><v>2</v></c></row>
<row r="3"><c r="A3" t="s"><v>3</v></c><c r="B3"><v>701112233</v></c><c r="D3" s="1"><v>29342</v></c></row>
</sheetData></worksheet>"#;
        let ss = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>Namn</t></si><si><t>Telefon</t></si><si><t>Födelsedag</t></si><si><r><t>Bo </t></r><r><rPr><b/></rPr><t>Ström</t></r></si></sst>"#;
        let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd"/></numFmts><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="164"/></cellXfs></styleSheet>"#;
        let book = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Blad1" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="x" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        for (n, b) in [
            ("xl/workbook.xml", book),
            ("xl/_rels/workbook.xml.rels", rels),
            ("xl/worksheets/sheet1.xml", sheet),
            ("xl/sharedStrings.xml", ss),
            ("xl/styles.xml", styles),
        ] {
            zw.start_file(n, o).unwrap();
            zw.write_all(b.as_bytes()).unwrap();
        }
        let bytes = zw.finish().unwrap().into_inner();
        assert_eq!(
            read_first_sheet(&bytes).unwrap(),
            rows(&[
                &["Namn", "Telefon", "", "Födelsedag"],
                &[],
                &["Bo Ström", "701112233", "", "1980-05-01"],
            ])
        );
    }

    #[test]
    fn cond_23_not_a_workbook_is_an_error() {
        assert!(read_first_sheet(b"Namn;Telefon\r\n").is_err());
        assert!(!is_xlsx(b"Namn;Telefon"));
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(27), "AB");
        assert_eq!(col_of("AB12"), Some(27));
        assert_eq!(date_of(1.0).as_deref(), Some("1899-12-31"));
    }
}
