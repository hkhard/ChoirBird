//! MusicXML/MXL parse, model, transpose.
//!
//! Time inside the model is in ticks at a fixed [`PPQ`] (ticks per quarter note),
//! normalised from each file's `<divisions>`, so downstream crates never see
//! file-specific divisions.

mod dom;
mod edit;
mod edit2;
mod edit3;
mod layout;
mod model;
mod parse;
mod staves;
mod transpose;
mod write;

pub use edit::{edit_note, NoteEdit};
pub use edit2::{bar_check, BarIssue};
pub use edit3::edit_lyric;
pub use layout::{layout_measure_boxes, LayoutBox};
pub use model::{
    Articulation, Degree, DegreeKind, Event, EventKind, Harmony, Header, Lyric, Measure,
    Navigation, NoteType, Part, Pitch, Score, Step, Swing, Syllabic, Tick, PPQ,
};
pub use parse::{
    musicxml_bytes, parse_musicxml, parse_mxl, parse_score_file, read_header, ParseError,
};
pub use staves::{
    apply_arrangement, apply_staff_layout, fit_read_score, resolve_arrangement, staves,
    staves_per_part, systems, StaffInfo, StaffRole, SystemChoice, SystemInfo,
};
pub use transpose::{
    musicxml_concert_pitch, musicxml_for_instrument, musicxml_transposed, transposed_fifths,
    InstrumentKey,
};
pub use write::write_musicxml;
