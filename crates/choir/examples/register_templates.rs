//! COND-23: write the member register's import templates (Excel and CSV,
//! Swedish and English) into a folder:
//! `cargo run -p cantor-choir --example register_templates -- docs/templates`.

use cantor_choir::register;
use cantor_choir::xlsx::{self, Sheet};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&dir).expect("folder");
    for (lang, base, sheet, help_name) in [
        ("sv", "Medlemsmall", "Medlemmar", "Så fyller du i"),
        ("en", "Member template", "Members", "How to fill it in"),
    ] {
        let (rows, help) = register::template(lang);
        let widths = [
            28.0, 9.0, 16.0, 28.0, 24.0, 11.0, 16.0, 13.0, 14.0, 10.0, 32.0, 40.0,
        ];
        let book = xlsx::write(&[
            Sheet {
                name: sheet,
                rows: &rows,
                widths: &widths,
            },
            Sheet {
                name: help_name,
                rows: &help,
                widths: &[24.0, 100.0],
            },
        ]);
        std::fs::write(dir.join(format!("{base}.xlsx")), book).expect("write");
        std::fs::write(dir.join(format!("{base}.csv")), register::rows_csv(&rows)).expect("write");
        println!("{}", dir.join(base).display());
    }
}
