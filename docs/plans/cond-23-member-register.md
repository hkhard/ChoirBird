# COND-23: the choir's member register in ConductorBird

Status: built (2026-12-09), not yet in a release. Product owner request: "a choir members
roster and database for information about our members, including
addresses, phone numbers etc and of course what parts they're singing
(T1, B2, S1, A2 ...)".

## What it is

A register of the people in the conductor's choirs, kept by the conductor:

- **Who:** name, part, phone, email, street address, postcode, city,
  birthday, member since, status (active, on leave, former), free notes.
- **Part:** the usual codes S1, S2, A1, A2, T1, T2, B1, B2 (also S, A, T,
  B, and anything else typed, e.g. Bar). Names typed or imported as
  "Sopran 1", "1:a alt", "Tenor II", "Bass 2", "Alto" become codes.
  The register sorts and groups by part (sopranos first, then altos,
  tenors, basses, others) and shows how many sing each part.
- **Choir:** each entry belongs to one of the conductor's choirs (server
  or folder choir), or to none yet. Someone in two choirs is two entries
  (their part can differ).
- **App link:** an entry can be linked to a member who joined the choir in
  ChoirBird (the clearinghouse roster). ConductorBird suggests the link by
  name. The register then shows who has the app and who has not.
- **Import and export:** a CSV file in Excel's Swedish form (semicolon,
  UTF-8 with BOM), Swedish or English column names. Most choirs already have
  their list in Excel. Import adds rows that are not there yet (same name
  and same email or phone = already there) and reports what it skipped.
- **Email a part:** "Email these" opens the mail app with the shown people
  in Bcc (a `mailto:` link, as invitations do). Nothing is sent by
  ConductorBird.

## Where the data lives (privacy)

Personal data, so the rules are strict:

1. **Only on the conductor's own computers.** One file per person,
   `<library>/Members/<id>.json`. Never to the clearinghouse, never in a
   setlist bundle, never to members' phones, never in a choir's shared
   folder.
2. **Several computers:** the files travel with the conductor's private
   library folder (DATA-02, COND-19 step 2), like scores. One file per person
   means an edit on one computer and another edit on the other merge per
   person (last writer wins per person). A delete is a delete everywhere.
3. **Backups** (DATA-03) include the register.
4. ChoirBird ignores the folder (the library lists only top-level score
   files), so a conductor who also syncs an iPad sees nothing extra.
5. The conductor is the one responsible for the data (GDPR controller).
   Export gives a person their data on request; delete removes it.

## Code

| Part | Where |
|---|---|
| Person, parts, CSV, storage | `crates/choir/src/register.rs` |
| Commands `register_*` (ConductorBird only) | `app/src-tauri/src/register.rs` |
| The register window | `app/ui/src/lib/Members.svelte` |
| Feed | Import `.xlsx` or CSV; Excel template (`.xlsx` or `.csv`) with a help sheet; add the choir's ChoirBird members from the roster. |
| Groups | Configurable per choir (board, party committee ...), each with ordered roles; one role per person per group; `Members/Groups/<id>.json`, one file per group. |
| Menu | Conductor > Member Register… (Cmd+Shift+M). Product owner: choir actions live in the Conductor menu, not as buttons in the window. |

## Tests

- `cond_23_part_names_become_codes`, `cond_23_parts_sort_soprano_alto_tenor_bass_then_others`,
  `cond_23_counts_only_active_people_per_part`, `cond_23_save_list_edit_delete_one_file_per_person`,
  `cond_23_a_swedish_excel_csv_imports_and_skips_duplicates`, `cond_23_an_excel_file_in_windows_1252_reads_as_swedish`,
  `cond_23_export_reads_back_the_same`, `cond_23_mail_to_a_part_puts_everyone_in_bcc_once`,
  `cond_23_the_register_is_not_a_score` (choir crate).
- `cond_23_a_person_edited_on_two_computers_merges_per_person` (sync crate).
- `cond_23_importing_the_same_excel_file_twice_adds_people_once` (app).
- Harness `cond_23 the choir is in the Conductor menu …`; a11y screen `conductor-register`.

## Not verified

- A real Excel file from a choir (only files written like Excel's were tried).
- The native Conductor menu by hand in the installed app on Windows.

## Not in this step

- Sending a changed part to the member's ChoirBird (the clearinghouse
  knows a part per member; changing it there is a later step).
- Attendance, fees, rehearsal groups.
- vCard export.
