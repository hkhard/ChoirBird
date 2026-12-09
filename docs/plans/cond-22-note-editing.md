# COND-22: note editing in ConductorBird

Status: phases 1, 2 and 3 built (2026-12-08), with the Conductor menu and
row. See "What was built" at the end. Owner's decisions (2026-12-08):

1. Phase 1 is enough for the first version.
2. A corrected score replaces the members' copy; their annotations stay.
3. A member's own corrections are overwritten by the conductor's next
   version (members may still correct; option (a)).
4. Keys: choose a keymap in Settings (MuseScore, Sibelius, Dorico, Finale
   style presets), MuseScore by default.
5. Corrections wait until the conductor presses "Send to the choir".

Also asked (2026-12-08): the conductor's special tools are oblique and
hidden. ConductorBird needs a clear **Conductor** menu (menu bar) and a
**conductor button row** that appears where it applies (the setlist page,
and the reader while reading and playing) instead of tools tucked into
chips and menus. See "Conductor tools made visible" below.

## Why

Most choir scores come into the library as PDFs, and the notes are read
from them on the device (homr, LIB-10). The reader makes mistakes: a
wrong pitch, a wrong rhythm, a missed meter change (I bröllopsgården reads
at 36 % because of 7/8, 5/4 and 15/16). Each mistake is a wrong note in
every singer's practice playback and practice track.

The conductor is the one person who knows the piece and sits at a computer
with a mouse and keyboard. If the conductor fixes the notes once, the whole
choir should hear the right notes after the next fetch.

## Today

- **"Correct notes"** (LIB-06, `read.correct`, both editions): in the
  notation view of your own scores, tap a note and then press Up, Down or
  Make a rest.
  - Core: `cantor_score::edit::edit_note` with `NoteEdit::{Step, Set,
    Rest}`. It is a text-level edit, so only the addressed `<note>`
    changes and everything else in the file stays as it was.
  - The first version is kept in `Documents/.originals`.
  - Rhythms, accidentals, ties, adding or deleting notes, lyrics and time
    signatures cannot be edited. There is no undo apart from the original
    copy.
- **Sets with corrected scores:** when the conductor publishes again, a
  member's device gets the corrected file **as a new score "Title (2)"**,
  because `import_bundle_with` reuses a score only when its bytes are
  identical. The set points at the new copy. The member's annotations, mixer
  settings and practice tracks stay on the old copy, and the library fills up
  with duplicates. This must be fixed before corrections can reach members.
- **PDF bar map:** the cursor on the PDF comes from the measure map
  (`measures.json`, LIB-15). It matches bars by number, so editing notes
  inside a bar keeps the map valid. Adding or deleting bars would break it.

## Requirement (proposed COND-22, P1)

In ConductorBird the conductor can correct the notes of a score with mouse
and keyboard: pitch, accidental, duration, dots, rests, ties, and (phase 3)
inserting and deleting notes, lyrics and time signatures. Bars whose notes
do not add up to the time signature are flagged. Every change can be undone.
A corrected score, published in a set, replaces the old copy on the members'
devices at their next fetch. Their annotations and settings are kept.

## Design

### Core (`crates/score`, platform-free)

- Extend `edit.rs` with new kinds of `NoteEdit`, all still text-level edits
  that change only the addressed elements:
  - `Accidental(alter)` (sharp, flat, natural, double), written as
    `<alter>` plus `<accidental>`.
  - `Duration { kind, dots }`: recomputes `<duration>` from the part's
    `<divisions>` and rewrites `<type>` and `<dot/>`. Each chord note gets
    the same duration.
  - `Tie(bool)`: writes `<tie>` and `<tied>` on this note and the next one
    of the same pitch.
  - Phase 3: `InsertAfter(Pitch | Rest, duration)`, `Delete`,
    `Lyric(verse, text, syllabic)`, `Time(beats, beat_type)` from a given bar.
- `bar_check(xml) -> Vec<BarIssue>`: for each part and bar, the
  sum of the notes against the time signature (too short, too long), per
  voice, skipping pickup bars (implicit) and cadenza bars.
- All note times still come from `cantor_timeline::Timemap`. After an edit
  the app reopens the score, which builds a new Timemap. Nothing computes
  times on its own.
- An edit never adds or removes a bar in phases 1 and 2, so the PDF bar map
  stays valid.

### Undo

- An undo stack in the app per opened score: the document before each
  edit (scores are small, about 100 KB to 1 MB of XML; keep the last 100).
  Cmd+Z and Shift+Cmd+Z, plus buttons.
- "Back to the original" restores the copy in `.originals` (already kept).

### Editor UI (ConductorBird, desktop)

- **Edit notes** in the reader opens a side-by-side view: the original
  PDF on the left, the engraved notation on the right, both following the
  selected bar. Mistakes are found by comparing with the original. (The
  PDF is the truth.)
- **Selection:** click a note, or move with the keyboard: ←/→ moves to
  the previous or next note, Alt+↑/↓ moves to the part above or below, and
  Cmd+←/→ moves by bar. The selected note is played (it can be turned
  off). A status line reads "Bar 12 · Alto · D5 quarter note", and an
  `aria-live` region speaks it.
- **Keys** (similar to MuseScore, which many conductors know):
  - Pitch: ↑/↓ moves a step in the key. Shift+↑/↓ moves a semitone and
    sets the accidental. Cmd+↑/↓ moves an octave. A to G sets the nearest
    pitch with that name.
  - Duration: 1 to 7 (64th to whole note) and `.` for a dot.
  - Rests and ties: 0 or R makes a rest, T ties to the next note, and
    Delete makes a rest (in phase 3, Delete removes the note).
- **Palette** for the mouse: durations, dot, accidentals, rest, tie,
  undo, redo. Every button has a name and its shortcut in the tooltip.
- **Bar check:** bars that do not add up get a coral outline. A "3 bars
  do not add up" chip jumps to the next one.
- **Saving:** each edit is saved at once (as now). A changed duration can
  leave the bar too short or too long; the bar check shows it until it is
  fixed. A published setlist whose scores changed since it was sent shows
  "Notes corrected, send again" on its page. Publishing stays a deliberate action, so the
  conductor can fix ten notes before sending.

### Reaching the members

- **Manifest:** each score in a `.cantorset` gets a stable `key` (the
  conductor's score id, signed with the set) and a `rev` (the sha256 of
  its MusicXML). Old bundles have neither and import as today.
- **Import (`import_bundle_with`):** a score with an origin whose `key`
  matches a score already received from the same choir is **replaced in
  place**. The file is overwritten, and the id, annotations, metadata,
  mixer settings and set membership are kept. Practice tracks built from
  the old notes are marked stale.
- **Member's own corrections:** see decision 3.
- The PDF is never changed, so annotations on the PDF keep their place.
  Annotations on the notation are anchored to bars, which keep their
  numbers.
- **P2P and server (COND-20):** nothing new. The set's bundle is a new
  version with a new blake3 hash, as with any publish.

### ChoirBird

- It keeps today's simple "Correct notes" for the member's own scores.
- Decision 3 decides whether members may correct a score the conductor
  sent.

## Conductor tools made visible

- **Menu bar "Conductor"** (Mac and Windows, ConductorBird only):
  Edit notes (Cmd+E), Staves and arrangement, Instructions, Rehearsal
  note, Send to the choir (Cmd+Shift+S), Choir and members, Settings.
  Items are greyed out where they do not apply (no score open, no
  setlist). The menu sends an event; the page does the action.
- **Conductor row:** a coral-edged row under the reader's top bar and on
  the setlist page, with the same actions as named buttons. In the reader
  it stays while playing (the conductor corrects what they hear). It slides
  in with a transform, and not at all with reduced motion.
- **Keymap setting:** Settings > Notes: MuseScore, Sibelius, Dorico or
  Finale. Each is a table from key chord to editor action, shown as a
  cheat sheet in the editor (?).

## Phases

1. **Editor (ConductorBird):** the core edits (accidental, duration, dot,
   tie, rest), `bar_check`, undo, the side-by-side view, keyboard,
   palette and status line.
   - Tests: `cond_22_*` core tests per edit (only the addressed elements
     change, other bytes are kept, the Timemap stays valid), a bar check on
     fixtures including the I bröllopsgården pattern, a harness scenario
     with a11y 0 findings.
2. **Corrections reach members:** the manifest's `key`/`rev`,
   replace-in-place import, "Notes corrected, send again".
   - Tests: an app test where a corrected score replaces the old one with
     annotations and settings kept and no "(2)"; an old bundle without a key
     still imports; a harness scenario.
3. **More edits:** insert and delete notes, lyrics, and time signature
   changes (the I bröllopsgården case). Time changes need a check that the
   PDF bar map still lines up.

Rough size: phase 1 is the bulk (core edits plus the editor UI), phase 2 is
small to medium, and phase 3 is medium.

## Not in scope

- Adding or removing bars, layout, dynamics, articulations, slurs, chord
  symbols, transposing the whole score (playback already transposes).
- Editing on iPad or iPhone. ConductorBird is desktop only. The touch editor
  in ChoirBird stays as it is.
- Re-reading only one page or bar with homr.

## Decisions for the owner

1. **First version scope:** phase 1 as above (pitch, accidentals,
   durations, rests, ties, bar check, undo, side by side with the PDF)? Or
   must lyrics or time signatures come in the first version too?
2. **Corrections reach members** by replacing the old copy in place
   (annotations and settings kept), at the next fetch after the conductor
   sends again. OK?
3. **A member who corrected a conductor's score themselves:** (a) the
   conductor's new version wins and the member's edits are gone,
   (b) the member's copy is kept and they are told a newer version exists,
   or (c) members cannot correct conductor-sent scores at all (like
   instructions, COND-02). Proposal: (c), with (a) as what happens to edits
   already made.
4. **Keys:** MuseScore-like shortcuts as above, or something else you are
   used to (Sibelius, Dorico, Finale)?
5. **Sending:** a corrected score waits for "Send to the choir" (proposal),
   or should it go out automatically at the next background sync?

## What was built (2026-12-08)

- **Core** (`crates/score`, worker commit 285557f): `NoteEdit::Accidental`,
  `NoteEdit::Duration { kind, dots }` (whole chord; divisions and tuplets),
  `NoteEdit::Tie(bool)` (across bars), `bar_check`. 12 `cond_22_*` tests.
- **Members** (`crates/library`, a194c30): bundles carry each score's
  sender id (`key`); the store maps choir/key to the local id; a new version
  overwrites that score's files, keeps the member's annotations and mixer
  settings, never touches a member's own score of the same title. Tests:
  `cond_22_corrected_score_replaces_the_received_copy_in_place`,
  `cond_22_member_annotations_and_settings_survive_a_corrected_version`,
  `cond_22_scores_carry_the_conductors_key_and_others_are_not_touched`.
- **App backend:** `correct_note` takes the new edit strings
  (`note_edit_of`), an undo/redo stack per score (`note_undo`, last 100),
  `note_original`, `bar_check`, `conductor_notes_changed` (scores changed
  after the set's version time), and the keymap in `ConductorSettings`.
  The **Conductor** menu (Mac and Windows) with `conductor_menu` greying out
  what does not apply. Tests: `cond_22_editor_edit_strings_map_to_note_edits`,
  `cond_22_saving_keeps_the_first_original_and_replaces_an_mxl`,
  `cond_22_a_corrected_score_marks_its_published_setlist`.
- **UI:** `ConductorRow.svelte` on the setlist page (Send, Instructions,
  New rehearsal note, Choir and members; "Notes were corrected since the
  setlist was sent") and in the reader (Edit notes, Staves, Instructions,
  Send this set). The editor: PDF beside the notes, palette, status line
  (`aria-live`), keys from `lib/keymaps.ts`, cheat sheet, bar-check chip,
  "As it was". Settings › General: "Keys for editing notes". Parts hidden
  for reading show while editing (a hidden Soprano made the selection
  vanish), and the selected note's page stays in view after an edit.
  Harness `cond_22 …`; a11y screens `conductor-edit`, `conductor-setlist`.
- **An edit no longer redraws the screen** (b94565c): the new notes are
  engraved off screen and swapped in; the PDF beside, page, panels and
  mixer stay. The harness checks the panes are the same elements after an
  edit and that no "Opening" overlay shows.
- **Phase 3** (core d1f17e3, `crates/score/src/edit3.rs`):
  `NoteEdit::Insert { pitch, kind, dots }` (after the selected chord, same
  voice and staff), `ChordAdd(Pitch)`, `Delete` (a chord head hands over;
  ties into and out of it are removed), `Time { beats, beat_type }` (that
  bar of every part; no bars are added, so the PDF bar map holds) and
  `edit_lyric(xml, part, measure, note, verse, text, syllabic)`.
  App: edit strings `ins:…`, `chord:…`, `del`, `time:b:t`, command
  `note_lyric` (undoable like the rest). Keys in every preset:
  Shift+A–G adds that note above to the chord, Mod+Shift+A–G inserts a
  note after, Mod+Backspace/Delete removes (plain Delete still makes a
  rest, as in those programs), Mod+L lyrics (Dorico also Shift+L);
  time signature: Sibelius T, Dorico Shift+M, all: the "Time" button.
  Palette: + Note, + Third, Remove, Lyrics, Time. Lyrics are typed note by
  note: Space or Enter goes on (rests skipped), "-" joins the syllables
  (begin/middle/end), typing replaces a misread syllable; verses 1 to 5.
  Tests: 12 `cond_22_*` in `crates/score/tests/cond_22_phase3.rs`,
  including `cond_22_phase3_edits_on_a_four_voice_chorale` on
  `fixtures/musicxml/satb_chorale_24.musicxml` (results parse, the bar
  check flags exactly the bar the edit broke); the results engraved with
  Verovio by hand without errors (note count +1 insert/chord, -1 delete);
  `cond_22_editor_edit_strings_map_to_note_edits` covers the new strings;
  the harness step drives insert, chord, remove, lyrics (La- cry: begin,
  end) and a 3/4 change.
- **Divider between the scan and the notes** (2026-12-09, owner request):
  a window splitter (`role=separator`) that can be dragged until the scan
  is gone; it stays at the edge to bring it back. Arrow keys on it (Shift:
  larger steps), Home hides the scan, End gives it 85%, Enter or a double
  click hides and shows it. The panes follow the pointer live (one layout
  change per frame); the notation SVG scales with its pane and is
  re-engraved when the pointer rests, the scan redraws at its new size
  (owner, 2026-12-09: a handle-only drag felt wrong). Remembered in
  `choirbird.splitPdf`. Harness: drag to hidden (the scan pane shrinks
  during the drag, divider still visible), keys
  do not move the selected note, Enter/End/double click.

Not verified: on the Mac app itself (menu bar, real files, real Verovio
selection after a real edit), Windows, VoiceOver, the four keymaps against
the real programs (they follow those programs' main keys, from memory),
a member receiving a corrected score on a device. The undo stack lives
only while the app runs. Phase 3 not tried in the Mac app on a real
scanned score; the "same keys as the programs" for insert, chord, lyrics
and time are from memory.
